"""Check CS2 delivery and record go2rtc video with a temporary INPUT rule."""

import argparse
from concurrent.futures import FIRST_COMPLETED, Future, ThreadPoolExecutor, wait
from contextlib import contextmanager
import importlib.util
import ipaddress
import json
from http.client import HTTPException
from pathlib import Path
import re
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Event, Lock
from time import monotonic
from urllib.error import HTTPError, URLError
from urllib.parse import parse_qs, urlencode, urlsplit
from uuid import UUID, uuid4

IPTABLES = "/usr/sbin/iptables"
SYSTEMD_RUN = "/usr/bin/systemd-run"
SYSTEMCTL = "/usr/bin/systemctl"
LAN_SEARCH = bytes((0xF1, 0x30, 0, 0))
PROBE_ERRORS = (OSError, ValueError, KeyError, RuntimeError, subprocess.SubprocessError)


def report_line(message):
    print(message, flush=True)


def sudo(*args):
    result = subprocess.run(
        ["sudo", "-n", *args], text=True, capture_output=True, timeout=8
    )
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or f"Команда завершилась с кодом {result.returncode}.")
    return result.stdout


def camera_route(camera):
    run = subprocess.run(
        ["ip", "-j", "-4", "route", "get", str(camera)],
        capture_output=True, check=True, timeout=5,
    )
    route, *_ = json.loads(run.stdout)
    if not route.get("dev") or route.get("dev") == "lo" or "gateway" in route or "prefsrc" not in route:
        raise RuntimeError("Нужен прямой IPv4-маршрут к выбранной камере.")
    return route["dev"], route["prefsrc"]


def new_rule(camera, local_address, interface_name, port, tag):
    return [
        "-i", interface_name, "-s", f"{camera}/32", "-d", f"{local_address}/32",
        "-p", "udp", "--dport", str(port),
        "-m", "comment", "--comment", tag, "-j", "ACCEPT",
    ]


def packet_count(tag):
    rows = sudo(IPTABLES, "-w", "2", "-n", "-v", "-x", "-L", "INPUT")
    for line in rows.splitlines():
        if f"/* {tag} */" in line:
            return int(line.split()[0])
    return None


@contextmanager
def temporary_exception(rule, tag, rollback_seconds=45, report=report_line):
    unit = tag + "-rollback"
    remove = [IPTABLES, "-w", "2", "-D", "INPUT", *rule]
    # The independent timer owns this exact rule even if the script is interrupted.
    sudo(SYSTEMD_RUN, "--collect", "--unit=" + unit, f"--on-active={rollback_seconds}s",
         "--timer-property=AccuracySec=1s", *remove)
    try:
        sudo(IPTABLES, "-w", "2", "-I", "INPUT", "1", *rule)
        report(f"Временное правило добавлено. Резервный откат через {rollback_seconds} с.")
        yield
    finally:
        try:
            if packet_count(tag) is not None:
                sudo(*remove)
            if packet_count(tag) is not None:
                raise RuntimeError("Не удалось подтвердить удаление правила.")
        except (RuntimeError, ValueError, subprocess.SubprocessError) as error:
            raise RuntimeError(f"Немедленный откат не подтверждён. Таймер оставлен активным. {error}") from None

        report("Откат проверен: временное правило удалено.")
        try:
            sudo(SYSTEMCTL, "stop", unit + ".timer")
        except (RuntimeError, subprocess.SubprocessError):
            # A late watchdog can only attempt to remove the already absent tagged rule.
            pass


def check_reply(client, camera):
    client.sendto(LAN_SEARCH, (str(camera), 32108))
    deadline = monotonic() + 3
    received = 0
    while (time_left := deadline - monotonic()) > 0:
        client.settimeout(time_left)
        try:
            data, peer = client.recvfrom(1024)
        except TimeoutError:
            break
        if peer[0] == str(camera):
            received += 1
            if len(data) >= 16 and data[:2] == bytes((0xF1, 0x41)):
                return "получен ожидаемый ответ CS2"
    return f"пакетов от камеры в сокете: {received}, ожидаемого ответа CS2 нет"


def load_capture():
    path = Path(__file__).with_name("probe-c300-udp.py")
    spec = importlib.util.spec_from_file_location("c300_udp", path)
    capture = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(capture)
    return capture


def check_stream(media, stream, camera):
    query = urlencode({"src": stream})
    try:
        with media.HTTP.open(f"http://127.0.0.1:1984/api/streams?{query}", timeout=5) as response:
            data = json.loads(response.read(512 * 1024))
    except (URLError, TimeoutError, ValueError):
        raise RuntimeError("Тестовый поток не читается из локального go2rtc.") from None
    producers = data.get("producers", [])
    if len(producers) != 1:
        raise RuntimeError("Для теста требуется поток с одним источником C300.")
    source = urlsplit(producers[0].get("url", ""))
    if (source.scheme != "xiaomi" or source.hostname != str(camera)
            or parse_qs(source.query).get("model") != ["xiaomi.camera.c01a01"]):
        raise RuntimeError("Поток не соответствует выбранной C300.")


def go2rtc_pid(protocol, port):
    sockets = sudo("/usr/bin/ss", "-H", "-n", "-a", "-p", protocol, f"sport = :{port}")
    pids = set(re.findall(r'"go2rtc",pid=(\d+)', sockets))
    return next(iter(pids)) if len(pids) == 1 else None


def outgoing_port(header, local_address, camera):
    match = re.search(
        r"\bIP\s+" + re.escape(local_address) + r"\.(\d+)\s+>\s+"
        + re.escape(str(camera)) + r"\.32108:",
        header,
    )
    return int(match.group(1)) if match else None


def capture_command(camera, local_address, interface_name, timeout):
    return [
        "sudo", "-n", "/usr/bin/timeout", f"{timeout}s", "/usr/bin/tcpdump",
        "-i", interface_name, "-p", "-n", "-q", "-l", "-t", "-s", "42", "-c", "1",
        "ip", "and", "udp", "and", "src", "host", local_address,
        "and", "dst", "host", str(camera), "and", "dst", "port", "32108",
    ]


def confirmed_udp_port(header, local_address, camera, pid):
    port = outgoing_port(header, local_address, camera)
    if port is None or not 1 <= port <= 65535:
        raise RuntimeError("Новый UDP-запрос go2rtc к камере не обнаружен. Правило не добавлено.")
    if go2rtc_pid("-u", port) != pid:
        raise RuntimeError("Не подтверждён активный UDP-порт запроса go2rtc. Правило не добавлено.")
    return port


def hold_watch_stream(media, stream, duration, ready, stop):
    query = urlencode({"src": stream, "duration": duration + 5, "video": "h265"})
    fragments = 0
    video_bytes = 0
    try:
        with media.HTTP.open(f"http://127.0.0.1:1984/api/stream.mp4?{query}", timeout=10) as response:
            first = True
            while not stop.is_set():
                header = response.read(8)
                if not header:
                    return
                size = int.from_bytes(header[:4], "big")
                kind = header[4:]
                if len(header) != 8 or not 8 <= size <= 32 * 1024 * 1024 or (first and kind != b"ftyp"):
                    raise RuntimeError("Шлюз вернул некорректный блок MP4.")
                first = False
                remaining = size - 8
                while remaining and not stop.is_set():
                    chunk = response.read1(min(128 * 1024, remaining))
                    if not chunk:
                        raise RuntimeError("Шлюз завершил передачу внутри блока MP4.")
                    remaining -= len(chunk)
                if kind == b"mdat" and size > 8 and not remaining:
                    fragments += 1
                    video_bytes += size - 8
                    if not ready.done():
                        ready.set_result(None)
    except HTTPError as error:
        error.close()
        raise RuntimeError(f"Шлюз отклонил запрос просмотра (HTTP {error.code}).") from None
    except (URLError, TimeoutError, HTTPException, ConnectionError):
        if not stop.is_set():
            raise RuntimeError("Шлюз не вернул видео вовремя или прервал передачу.") from None
    finally:
        report_line(f"go2rtc: получено блоков видеоданных MP4 — {fragments}, байт — {video_bytes}.")


def check_vigelaris_video(media, name, port):
    base = f"http://127.0.0.1:{port}"
    try:
        with media.HTTP.open(base + "/api/v1/cameras", timeout=4) as response:
            cameras = json.loads(response.read(512 * 1024))["data"]
        matches = [item["id"] for item in cameras if item["name"] == name and item["capabilities"]["live_video"]]
        if len(matches) != 1:
            report_line("Vigelaris: выбранная карточка живого видео не найдена однозначно.")
            return
        camera_id = str(UUID(matches[0]))
        with media.HTTP.open(f"{base}/media/v1/preview/{camera_id}/live", timeout=6) as response:
            if response.read(8)[4:] != b"ftyp":
                report_line("Vigelaris: ответ не содержит начала MP4.")
                return
    except HTTPError as error:
        with error:
            report_line(f"Vigelaris: медиамаршрут вернул HTTP {error.code}.")
        return
    except (OSError, ValueError, KeyError, TypeError, HTTPException):
        report_line("Vigelaris: локальный медиамаршрут не подтвердил выдачу видео.")
        return
    report_line("Vigelaris: медиамаршрут отдаёт MP4.")


def watch_video(camera, local_address, interface_name, stream, duration, app_camera=None, app_port=4317):
    capture = load_capture()
    media = capture.load_probe()
    check_stream(media, stream, camera)
    pid = go2rtc_pid("-t", 1984)
    if pid is None:
        raise RuntimeError("Не удалось однозначно определить процесс локального go2rtc.")

    ready = Future()
    stop = Event()
    command = capture_command(camera, local_address, interface_name, timeout=9)
    with ThreadPoolExecutor(max_workers=1) as executor:
        try:
            with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
                if not capture.wait_for_capture(process):
                    raise RuntimeError("Захват заголовков Ethernet не начался.")
                active = executor.submit(hold_watch_stream, media, stream, duration, ready, stop)
                header = process.stdout.readline()
                if not header and active.done():
                    active.result()
                port = confirmed_udp_port(header, local_address, camera, pid)

            tag = "vigelaris-c300-watch-" + uuid4().hex[:12]
            with temporary_exception(new_rule(camera, local_address, interface_name, port, tag), tag, duration + 5):
                deadline = monotonic() + duration
                try:
                    finished, _ = wait((ready, active), timeout=min(12, duration), return_when=FIRST_COMPLETED)
                    if active in finished:
                        active.result()
                        raise RuntimeError("Поток go2rtc завершился до открытия просмотра.")
                    if ready not in finished:
                        raise RuntimeError("Поток go2rtc не прислал видеоданные MP4 вовремя.")
                    if app_camera:
                        check_vigelaris_video(media, app_camera, app_port)
                    report_line("Камера передаёт MP4. Нажми «Открыть» или «Повторить» в Vigelaris.")
                    report_line("Ctrl+C завершит просмотр раньше.")
                    try:
                        active.result(timeout=max(0, deadline - monotonic()))
                    except TimeoutError:
                        pass
                except KeyboardInterrupt:
                    pass
                stop.set()
                count = packet_count(tag)
                report_line(f"Попаданий во временное правило: {count if count is not None else 'правило отсутствует'}.")
        finally:
            stop.set()
    return 0


def request_video(camera, local_address, interface_name, stream, duration, record_path=None, report=report_line):
    capture = load_capture()
    media = capture.load_probe()
    check_stream(media, stream, camera)
    pid = go2rtc_pid("-t", 1984)
    if pid is None:
        raise RuntimeError("Не удалось однозначно определить процесс локального go2rtc.")

    rollback_seconds = duration + 45 if record_path is not None else 45
    request_timeout = rollback_seconds - 5 if record_path is not None else 42
    command = capture_command(camera, local_address, interface_name, timeout=9)
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
        if not capture.wait_for_capture(process):
            raise RuntimeError("Захват заголовков Ethernet не начался. Запрос видео пропущен.")
        with ThreadPoolExecutor(max_workers=1) as executor:
            if record_path is not None:
                pending = executor.submit(media.record_clip, stream, duration, record_path, report)
            elif duration is None:
                pending = executor.submit(media.fetch_frame, stream, report)
            else:
                pending = executor.submit(media.fetch_clip, stream, duration, report)
            port = confirmed_udp_port(process.stdout.readline(), local_address, camera, pid)
            if pending.done():
                raise RuntimeError("Запрос go2rtc уже завершился. Правило не добавлено.")

            tag = "vigelaris-c300-frame-" + uuid4().hex[:12]
            rule = new_rule(camera, local_address, interface_name, port, tag)
            with temporary_exception(rule, tag, rollback_seconds, report):
                result = pending.result(timeout=request_timeout)
                count = packet_count(tag)
                report(f"Попаданий во временное правило: {count if count is not None else 'правило отсутствует'}.")

    return media, result


def test_video(camera, local_address, interface_name, stream, duration):
    media, frame = request_video(camera, local_address, interface_name, stream, duration)
    target = "живой кадр C300" if duration is None else "фрагмент живого видео C300"
    minimum = 1 if duration is None else 2
    if frame is not None and media.decode_frame(frame, print, min_frames=minimum):
        print(f"Итог: {target} получен и декодирован.")
        return 0
    print(f"Итог: {target}, получение и декодирование не подтверждены.")
    return 1


def test_recording(camera, local_address, interface_name, stream, duration, report=report_line):
    report_dir = Path(__file__).resolve().parents[2] / "local-config" / "c300-probes"
    report_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="c300-record-", dir=report_dir) as directory:
        staging = Path(directory) / "recording.part"
        staging.touch(mode=0o600)
        media, window = request_video(camera, local_address, interface_name, stream, duration, staging, report)
        if window is not None and media.decode_file(staging, report, min_frames=2, expected_seconds=duration):
            final = report_dir / f"{Path(directory).name}.mp4"
            staging.rename(final)
            report(f"Запись: {final}")
            report("Итог: запись C300 сохранена и полностью декодирована.")
            return window
    report("Итог: длительная запись C300 не прошла проверку.")
    return None


def record_parallel(cameras, duration):
    lock = Lock()

    def record(camera, local_address, interface_name, stream):
        def report(message):
            with lock:
                report_line(f"[{stream}] {message}")

        try:
            return test_recording(camera, local_address, interface_name, stream, duration, report)
        except PROBE_ERRORS as error:
            report(f"Проверка остановлена. {error}")
            return None

    with ThreadPoolExecutor(max_workers=len(cameras)) as executor:
        jobs = [executor.submit(record, *camera) for camera in cameras]
        windows = [job.result() for job in jobs]
    verified = [window for window in windows if window is not None]
    report_line(f"Сохранено и проверено записей: {len(verified)} из {len(cameras)}.")
    if len(verified) != len(cameras):
        return 1

    overlap = max(0, min(end for _, end in verified) - max(start for start, _ in verified))
    report_line(f"Пересечение окон приёма MP4: {overlap:.2f} с.")
    return int(overlap <= 0)


def main():
    parser = argparse.ArgumentParser(description="Сравнить доставку UDP от выбранной C300.")
    parser.add_argument("--camera", type=ipaddress.IPv4Address, required=True)
    parser.add_argument("--stream", help="Имя потока go2rtc")
    parser.add_argument("--second-camera", type=ipaddress.IPv4Address, help="Адрес второй C300 для --record")
    parser.add_argument("--second-stream", help="Имя потока второй C300 для --record")
    parser.add_argument("--app-camera", help="Проверить медиамаршрут карточки с этим именем в режиме --watch")
    parser.add_argument("--app-port", type=int, choices=(4317, 4318),
                        help="4317 для dev-сервера, 4318 для настольной сборки")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--duration", type=int, metavar="СЕКУНДЫ",
                      help="Запросить фрагмент 2–15 с вместо одного кадра")
    mode.add_argument("--record", type=int, metavar="СЕКУНДЫ",
                      help="Записать и проверить фрагмент 30–90 с")
    mode.add_argument("--watch", type=int, metavar="СЕКУНДЫ",
                      help="Подготовить окно просмотра в Vigelaris на 15–90 с")
    args = parser.parse_args()
    if args.duration is not None and (not args.stream or not 2 <= args.duration <= 15):
        parser.error("--duration требует --stream и длительность от 2 до 15 секунд.")
    if args.record is not None and (not args.stream or not 30 <= args.record <= 90):
        parser.error("--record требует --stream и длительность от 30 до 90 секунд.")
    if args.watch is not None and (not args.stream or not 15 <= args.watch <= 90):
        parser.error("--watch требует --stream и длительность от 15 до 90 секунд.")
    if args.app_camera is not None and (args.watch is None or not args.app_camera.strip()):
        parser.error("--app-camera требует --watch и имя карточки.")
    if args.app_port is not None and args.app_camera is None:
        parser.error("--app-port требует --app-camera.")
    second = args.second_camera is not None or args.second_stream is not None
    if second and (args.record is None or not args.second_camera or not args.second_stream):
        parser.error("Для второй камеры укажи --record, --second-camera и --second-stream.")
    if second and (args.camera == args.second_camera or args.stream == args.second_stream):
        parser.error("Камеры и имена потоков должны различаться.")
    addresses = (args.camera, args.second_camera) if second else (args.camera,)
    if any(not address.is_private or address.is_loopback or address.is_unspecified for address in addresses):
        parser.error("Каждой камере требуется локальный IPv4.")

    interface_name, local_address = camera_route(args.camera)
    if second:
        second_interface, second_local = camera_route(args.second_camera)
        media = load_capture().load_probe()
        check_stream(media, args.stream, args.camera)
        check_stream(media, args.second_stream, args.second_camera)

    print("Подтверди sudo в этом терминале, если появится запрос.", flush=True)
    subprocess.run(["sudo", "-v"], check=True)
    if second:
        return record_parallel([
            (args.camera, local_address, interface_name, args.stream),
            (args.second_camera, second_local, second_interface, args.second_stream),
        ], args.record)
    if args.watch is not None:
        return watch_video(args.camera, local_address, interface_name, args.stream,
                           args.watch, args.app_camera, args.app_port or 4317)
    if args.record is not None:
        return int(test_recording(args.camera, local_address, interface_name, args.stream, args.record) is None)
    if args.stream:
        return test_video(args.camera, local_address, interface_name, args.stream, args.duration)

    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
        client.bind((local_address, 0))
        port = client.getsockname()[1]
        tag = "vigelaris-c300-" + uuid4().hex[:12]
        rule = new_rule(args.camera, local_address, interface_name, port, tag)
        print(f"До правила: {check_reply(client, args.camera)}.", flush=True)
        with temporary_exception(rule, tag):
            print(f"С правилом: {check_reply(client, args.camera)}.", flush=True)
            packets = packet_count(tag)
            print(f"Попаданий во временное правило: {packets if packets is not None else 'правило отсутствует'}.", flush=True)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except PROBE_ERRORS as error:
        sys.exit(f"Проверка остановлена. {error}")
