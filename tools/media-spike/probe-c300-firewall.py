"""Check CS2 delivery or one go2rtc frame with a temporary INPUT rule."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import importlib.util
import ipaddress
import json
from pathlib import Path
import re
import socket
import subprocess
import sys
from time import monotonic
from urllib.error import URLError
from urllib.parse import parse_qs, urlencode, urlsplit
from uuid import uuid4

IPTABLES = "/usr/sbin/iptables"
SYSTEMD_RUN = "/usr/bin/systemd-run"
SYSTEMCTL = "/usr/bin/systemctl"
LAN_SEARCH = bytes((0xF1, 0x30, 0, 0))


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
def temporary_exception(rule, tag):
    unit = tag + "-rollback"
    remove = [IPTABLES, "-w", "2", "-D", "INPUT", *rule]
    # The independent timer owns this exact rule even if the script is interrupted.
    sudo(SYSTEMD_RUN, "--collect", "--unit=" + unit, "--on-active=45s",
         "--timer-property=AccuracySec=1s", *remove)
    try:
        sudo(IPTABLES, "-w", "2", "-I", "INPUT", "1", *rule)
        print("Временное правило добавлено. Резервный откат через 45 с.", flush=True)
        yield
    finally:
        try:
            if packet_count(tag) is not None:
                sudo(*remove)
            if packet_count(tag) is not None:
                raise RuntimeError("Не удалось подтвердить удаление правила.")
        except (RuntimeError, ValueError, subprocess.SubprocessError) as error:
            raise RuntimeError(f"Немедленный откат не подтверждён. Таймер оставлен активным. {error}") from None

        print("Откат проверен: временное правило удалено.", flush=True)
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


def test_video(camera, local_address, interface_name, stream, duration):
    capture = load_capture()
    media = capture.load_probe()
    check_stream(media, stream, camera)
    pid = go2rtc_pid("-t", 1984)
    if pid is None:
        raise RuntimeError("Не удалось однозначно определить процесс локального go2rtc.")

    command = [
        "sudo", "-n", "/usr/bin/timeout", "9s", "/usr/bin/tcpdump",
        "-i", interface_name, "-p", "-n", "-q", "-l", "-t", "-s", "42", "-c", "1",
        "ip", "and", "udp", "and", "src", "host", local_address,
        "and", "dst", "host", str(camera), "and", "dst", "port", "32108",
    ]
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
        if not capture.wait_for_capture(process):
            raise RuntimeError("Захват заголовков Ethernet не начался. Запрос кадра пропущен.")
        with ThreadPoolExecutor(max_workers=1) as executor:
            def report(message):
                print(message, flush=True)

            if duration is None:
                pending = executor.submit(media.fetch_frame, stream, report)
            else:
                pending = executor.submit(media.fetch_clip, stream, duration, report)
            port = outgoing_port(process.stdout.readline(), local_address, camera)
            if port is None or not 1 <= port <= 65535 or go2rtc_pid("-u", port) != pid or pending.done():
                raise RuntimeError("Не подтверждён активный UDP-порт запроса go2rtc. Правило не добавлено.")

            tag = "vigelaris-c300-frame-" + uuid4().hex[:12]
            rule = new_rule(camera, local_address, interface_name, port, tag)
            with temporary_exception(rule, tag):
                frame = pending.result(timeout=42)
                count = packet_count(tag)
                print(f"Попаданий во временное правило: {count if count is not None else 'правило отсутствует'}.", flush=True)

    target = "живой кадр C300" if duration is None else "фрагмент живого видео C300"
    minimum = 1 if duration is None else 2
    if frame is not None and media.decode_frame(frame, print, min_frames=minimum):
        print(f"Итог: {target} получен и декодирован.")
        return 0
    print(f"Итог: {target}, получение и декодирование не подтверждены.")
    return 1


def main():
    parser = argparse.ArgumentParser(description="Сравнить доставку UDP от выбранной C300.")
    parser.add_argument("--camera", type=ipaddress.IPv4Address, required=True)
    parser.add_argument("--stream", help="Имя потока go2rtc")
    parser.add_argument("--duration", type=int, metavar="СЕКУНДЫ",
                        help="Запросить фрагмент 2–15 с вместо одного кадра")
    args = parser.parse_args()
    if args.duration is not None and (not args.stream or not 2 <= args.duration <= 15):
        parser.error("--duration требует --stream и длительность от 2 до 15 секунд.")
    if not args.camera.is_private or args.camera.is_loopback or args.camera.is_unspecified:
        parser.error("--camera требует локальный IPv4 камеры.")

    interface_name, local_address = camera_route(args.camera)
    print("Подтверди sudo в этом терминале, если появится запрос.", flush=True)
    subprocess.run(["sudo", "-v"], check=True)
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
    except (OSError, ValueError, KeyError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"Проверка остановлена. {error}")
