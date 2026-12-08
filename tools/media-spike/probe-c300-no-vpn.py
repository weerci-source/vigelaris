"""One-camera go2rtc diagnostic to run manually with the PC VPN off."""

import argparse
from datetime import datetime
from http.client import HTTPException
from io import BytesIO
import ipaddress
from itertools import pairwise
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from time import monotonic
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import build_opener, HTTPRedirectHandler, ProxyHandler


ROOT = Path(__file__).resolve().parents[2]
REPORT_DIR = ROOT / "local-config" / "c300-probes"
XIAOMI_HOSTS = ("account.xiaomi.com", "sts.api.io.mi.com", "ru.api.io.mi.com")
MAX_FRAME_BYTES = 8 * 1024 * 1024


class ProbeError(RuntimeError):
    pass


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


HTTP = build_opener(ProxyHandler({}), NoRedirect())


def ip_json(*args):
    result = subprocess.run(["ip", "-j", "-4", *args], capture_output=True, timeout=5)
    if result.returncode:
        raise ProbeError("Не удалось прочитать таблицу маршрутов через ip.")
    return json.loads(result.stdout)


def interfaces(host):
    addresses = {entry[4][0] for entry in socket.getaddrinfo(
        host, 443, socket.AF_INET, socket.SOCK_STREAM
    )}
    return {ip_json("route", "get", address)[0]["dev"] for address in addresses}


def check_routes(camera, vpn, report):
    links = ip_json("link", "show")
    if any(link["ifname"] == vpn and "UP" in link.get("flags", []) for link in links):
        raise ProbeError(f"VPN-интерфейс {vpn} активен. Выключи VPN и запусти скрипт повторно.")

    route, *_ = ip_json("route", "get", str(camera))
    device = route.get("dev")
    if not device or device == "lo" or "gateway" in route or "prefsrc" not in route:
        raise ProbeError("ПК не видит камеру через прямой локальный маршрут.")
    report(f"Маршрут к камере: {device}. Интерфейс VPN {vpn} неактивен.")
    test_hosts = (*XIAOMI_HOSTS, "github.com")
    for host in test_hosts:
        devices = interfaces(host)
        report(f"Маршрут IPv4 к {host}: {', '.join(sorted(devices))}")
        if devices != {device}:
            raise ProbeError(f"Контрольный запрос к {host} не идёт через {device}.")
    return route["prefsrc"]


def check_xiaomi(report):
    url = "https://account.xiaomi.com/pass/serviceLogin?_json=true&sid=xiaomiio"
    try:
        with HTTP.open(url, timeout=8) as response:
            report(f"Публичный сервер входа Xiaomi: HTTP {response.status}.")
    except HTTPError as error:
        report(f"Публичный сервер входа Xiaomi ответил: HTTP {error.code}.")
        error.close()
    except (URLError, TimeoutError):
        report("Публичный сервер входа Xiaomi: соединение не установлено за время проверки.")


def fetch_frame(stream, report):
    return fetch_mp4("frame", {"src": stream, "timeout": "15s"},
                     MAX_FRAME_BYTES, "Первый кадр", report)


def fetch_clip(stream, seconds, report):
    return fetch_mp4("stream", {"src": stream, "duration": seconds, "video": "h265"},
                     24 * 1024 * 1024, "Фрагмент", report)


def record_clip(stream, seconds, path, report):
    with path.open("wb") as file:
        return download_mp4(
            "stream", {"src": stream, "duration": seconds, "video": "h265"},
            64 * 1024 * 1024, "Запись", file, report,
            idle_timeout=12, total_timeout=seconds + 20,
        )


def fetch_mp4(endpoint, params, limit, label, report):
    output = BytesIO()
    if download_mp4(endpoint, params, limit, label, output, report):
        return output.getvalue()
    return None


def download_mp4(endpoint, params, limit, label, output, report, *,
                 idle_timeout=40, total_timeout=40):
    query = urlencode(params)
    started = monotonic()
    try:
        with HTTP.open(
            f"http://127.0.0.1:1984/api/{endpoint}.mp4?{query}", timeout=idle_timeout
        ) as response:
            header = response.read(8)
            if header[4:8] != b"ftyp":
                report(f"{label}: ответ не прошёл проверку формата MP4.")
                return None
            first_byte = monotonic()
            size = len(header)
            output.write(header)
            while True:
                chunk = response.read1(min(128 * 1024, limit - size + 1))
                if monotonic() - started > total_timeout:
                    report(f"{label}: исчерпано время получения MP4.")
                    return None
                if not chunk:
                    if response.length:
                        report(f"{label}: локальный go2rtc прервал передачу MP4.")
                        return None
                    break
                size += len(chunk)
                if size > limit:
                    report(f"{label}: превышено ограничение размера MP4.")
                    return None
                output.write(chunk)
    except HTTPError as error:
        with error:
            body = error.read(8192).decode(errors="replace").lower()
        reason = "ошибка шлюза"
        if error.code == 404:
            reason = "тестовый поток отсутствует в go2rtc"
        elif "read udp" in body:
            reason = "тайм-аут чтения UDP (CS2)"
        elif "deadline exceeded" in body or "timeout" in body:
            reason = "тайм-аут при открытии потока"
        elapsed = monotonic() - started
        report(f"{label}: HTTP {error.code}, {reason}, {elapsed:.2f} с.")
        return None
    except (URLError, TimeoutError, HTTPException, ConnectionError):
        report(f"{label}: локальный go2rtc не ответил вовремя или прервал передачу MP4.")
        return None

    done = monotonic()
    report(f"{label} — получено {size} байт MP4 за {done - started:.2f} с.")
    return first_byte, done


def check_cs2(camera, local_address, report):
    """Send only the LAN-search message used by go2rtc to the selected camera."""
    deadline = monotonic() + 3
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
        client.bind((local_address, 0))
        client.sendto(bytes((0xF1, 0x30, 0, 0)), (str(camera), 32108))
        while (remaining := deadline - monotonic()) > 0:
            client.settimeout(remaining)
            try:
                payload, peer = client.recvfrom(1024)
            except TimeoutError:
                break
            if peer[0] == str(camera) and len(payload) >= 16 and payload[1] == 0x41:
                report("CS2 LAN: камера ответила на UDP-обнаружение.")
                return
    report("CS2 LAN: ожидаемый UDP-ответ от камеры не получен.")


def decode_frame(frame, report, *, min_frames=1):
    with tempfile.TemporaryDirectory(prefix="vigelaris-c300-frame-") as directory:
        path = Path(directory) / "keyframe.mp4"
        path.write_bytes(frame)
        return decode_file(path, report, min_frames=min_frames)


def decode_file(path, report, *, min_frames=1, expected_seconds=None):
    try:
        import gi

        gi.require_version("Gst", "1.0")
        gi.require_version("GstPbutils", "1.0")
        from gi.repository import GLib, Gst, GstPbutils
    except (ImportError, ValueError):
        report("Декодирование: Python GI с GStreamer недоступны.")
        return False

    Gst.init(None)
    try:
        info = GstPbutils.Discoverer.new(5 * Gst.SECOND).discover_uri(path.as_uri())
        tracks = info.get_video_streams()
        if len(tracks) == 1:
            track = tracks[0]
            codec = track.get_caps().get_structure(0).get_name()
            report(f"Видеодорожка: {codec}, {track.get_width()}×{track.get_height()}.")
    except GLib.Error:
        report("GStreamer Discoverer не смог прочитать параметры видеодорожки.")

    try:
        pipeline = Gst.parse_launch(
            "filesrc name=input ! qtdemux ! decodebin ! "
            "video/x-raw ! fakesink name=decoded signal-handoffs=true sync=false"
        )
    except GLib.Error:
        report("Декодирование: конвейер GStreamer недоступен.")
        return False

    pipeline.get_by_name("input").set_property("location", str(path))
    decoded = []
    pipeline.get_by_name("decoded").connect("handoff", lambda _, buffer, pad: decoded.append(buffer.pts))
    try:
        pipeline.set_state(Gst.State.PLAYING)
        message = pipeline.get_bus().timed_pop_filtered(
            (60 if expected_seconds else 8) * Gst.SECOND, Gst.MessageType.ERROR | Gst.MessageType.EOS
        )
        if message is not None and message.type == Gst.MessageType.EOS and len(decoded) >= min_frames:
            report(f"Декодировано кадров: {len(decoded)}.")
            timestamps = [pts for pts in decoded if pts != Gst.CLOCK_TIME_NONE]
            span = 0
            if len(timestamps) > 1:
                span = (max(timestamps) - min(timestamps)) / Gst.SECOND
                report(f"Интервал между первым и последним кадром: {span:.2f} с.")
            if expected_seconds is None:
                return True
            return check_recording_timestamps(timestamps, len(decoded), span,
                                              expected_seconds, Gst.SECOND, report)
        report(f"Декодирование не подтверждено. Получено кадров: {len(decoded)}.")
        return False
    finally:
        pipeline.set_state(Gst.State.NULL)


def check_recording_timestamps(timestamps, frame_count, span, expected_seconds, ticks_per_second, report):
    steps = [(right - left) / ticks_per_second for left, right in pairwise(timestamps)]
    missing = frame_count - len(timestamps)
    non_increasing = sum(step <= 0 for step in steps)
    gaps = sum(step > 0.5 for step in steps)
    report(f"Максимальный интервал между соседними кадрами: {max(steps, default=0):.3f} с.")
    report(f"Интервалов более 0,5 с: {gaps}. Без PTS: {missing}. "
           f"Повторов или обратного хода PTS: {non_increasing}.")
    if span < expected_seconds - 5:
        report(f"Интервал записи короче {expected_seconds - 5} с.")
        return False
    return missing == 0 and non_increasing == 0 and gaps == 0


def main():
    parser = argparse.ArgumentParser(description="Проверка одной C300 через локальный go2rtc без VPN.")
    parser.add_argument("--camera", type=ipaddress.IPv4Address, required=True, help="Локальный IPv4 камеры")
    parser.add_argument("--stream", default="c300-hall-test", help="Имя добавленного потока go2rtc")
    parser.add_argument("--vpn", default="wg0", help="Интерфейс VPN, обычно wg0")
    args = parser.parse_args()
    if not args.camera.is_private or args.camera.is_loopback or args.camera.is_unspecified:
        parser.error("--camera требует локальный IPv4 выбранной камеры.")

    os.umask(0o077)
    REPORT_DIR.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", prefix="no-vpn-", suffix=".txt", dir=REPORT_DIR, delete=False
    ) as file:
        def report(message):
            print(message, flush=True)
            print(message, file=file, flush=True)

        print(f"Отчёт: {file.name}", flush=True)
        report(f"Контрольный тест C300 без VPN · {datetime.now().astimezone().isoformat(timespec='seconds')}")
        try:
            local_address = check_routes(args.camera, args.vpn, report)
            check_xiaomi(report)
            frame = fetch_frame(args.stream, report)
            if frame is None:
                check_cs2(args.camera, local_address, report)
                report("Итог: первый кадр не получен.")
                return 1
            if decode_frame(frame, report):
                report("Итог: живой кадр получен и декодирован.")
                return 0
            report("Итог: шлюз вернул MP4, декодирование не подтверждено.")
            return 1
        except ProbeError as error:
            report(f"Проверка остановлена. {error}")
            return 2
        except (OSError, ValueError, KeyError, IndexError, subprocess.SubprocessError) as error:
            report(f"Проверка не завершилась. Тип локальной ошибки: {type(error).__name__}.")
            return 2


if __name__ == "__main__":
    sys.exit(main())
