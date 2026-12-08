"""Count only UDP headers for one go2rtc probe with local sudo confirmation."""

import argparse
import importlib.util
import ipaddress
from pathlib import Path
import re
import selectors
import subprocess
import sys
from time import monotonic


def load_probe():
    source = Path(__file__).with_name("probe-c300-no-vpn.py")
    spec = importlib.util.spec_from_file_location("c300_probe", source)
    probe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(probe)
    return probe


def packet_counts(headers, camera, local_address):
    endpoint = r"(\d+\.\d+\.\d+\.\d+)\.(\d+)"
    udp_header = re.compile(r"\bIP\s+" + endpoint + r"\s+>\s+" + endpoint + r":(.*)")
    length = re.compile(r"\bUDP, length (\d+)\b")

    outbound = 0
    cs2_ports = []
    inbound = []
    for row in headers:
        match = udp_header.search(row)
        if not match:
            continue
        source, source_port, destination, destination_port, summary = match.groups()
        if source == local_address and destination == str(camera):
            outbound += 1
            if destination_port == "32108":
                cs2_ports.append(source_port)
        if source == str(camera):
            size = length.search(summary)
            inbound.append((destination, destination_port, int(size.group(1)) if size else None))

    replies = [size for destination, port, size in inbound
               if destination == local_address and port in cs2_ports]
    return outbound, len(cs2_ports), len(inbound), replies


def wait_for_capture(process):
    deadline = monotonic() + 5
    with selectors.DefaultSelector() as selector:
        selector.register(process.stderr, selectors.EVENT_READ)
        output = bytearray()
        while (remaining := deadline - monotonic()) > 0 and selector.select(remaining):
            chunk = process.stderr.buffer.read1(4096)
            if not chunk:
                return False
            output.extend(chunk)
            lines = output.split(b"\n")
            for line in lines[:-1]:
                if b"listening on" in line:
                    return b"EN10MB" in line
            output = lines[-1]
    return False


def main():
    parser = argparse.ArgumentParser(description="Счётчик UDP-заголовков выбранной C300.")
    parser.add_argument("--camera", type=ipaddress.IPv4Address, required=True)
    parser.add_argument("--stream", default="c300-hall-test")
    args = parser.parse_args()
    if not args.camera.is_private or args.camera.is_loopback or args.camera.is_unspecified:
        parser.error("--camera требует локальный IPv4 выбранной камеры.")

    probe = load_probe()
    route, *_ = probe.ip_json("route", "get", str(args.camera))
    device = route.get("dev")
    if not device or device == "lo" or "gateway" in route or "prefsrc" not in route:
        raise RuntimeError("Выбранная камера должна находиться в локальной сети.")

    print("Подтверди sudo в этом терминале, если появится запрос.", flush=True)
    subprocess.run(["sudo", "-v"], check=True)
    command = [
        "sudo", "-n", "/usr/bin/timeout", "12s", "/usr/bin/tcpdump",
        "-i", device, "-p", "-n", "-q", "-l", "-t", "-s", "42", "-c", "40",
        "ip", "and", "udp", "and", "host", str(args.camera),
    ]
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
        if not wait_for_capture(process):
            raise RuntimeError("Захват заголовков Ethernet не начался. Запрос кадра пропущен.")
        print(f"Захват запущен на {device}. Выводятся только счётчики.", flush=True)
        frame = probe.fetch_frame(args.stream, lambda message: print(message, flush=True))
        headers = process.stdout.read().splitlines()

    outbound, cs2, inbound, replies = packet_counts(headers, args.camera, route["prefsrc"])
    print(f"UDP от ПК к камере: {outbound}; из них на порт CS2 32108: {cs2}.")
    print(f"UDP от камеры к ПК: {inbound}.")
    lengths = ", ".join(str(size) if size is not None else "не определена" for size in replies)
    print(f"UDP на порт запроса CS2: {len(replies)}. Длины по UDP-заголовку: {lengths or 'нет'}.")
    if frame is not None:
        probe.decode_frame(frame, print)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"Проверка остановлена. {error}")
