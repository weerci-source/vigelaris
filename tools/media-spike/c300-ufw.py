"""Prepare and verify a persistent UFW exception for a configured C300."""

import argparse
import importlib.util
import ipaddress
import re
import shlex
import subprocess
import sys
from pathlib import Path


UFW = "/usr/sbin/ufw"
UDP_RANGE = Path("/proc/sys/net/ipv4/ip_local_port_range")


def load_probe():
    path = Path(__file__).with_name("probe-c300-firewall.py")
    spec = importlib.util.spec_from_file_location("c300_firewall", path)
    probe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(probe)
    return probe


def ufw_rule(camera, local, interface, port_range):
    private_networks = tuple(map(ipaddress.IPv4Network, ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16")))
    addresses = (ipaddress.IPv4Address(camera), ipaddress.IPv4Address(local))
    if addresses[0] == addresses[1] or not all(
        any(address in network for network in private_networks) for address in addresses
    ):
        raise ValueError("Нужны разные частные IPv4-адреса камеры и компьютера.")
    if interface == "lo" or not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]{0,14}", interface):
        raise ValueError("Не удалось подтвердить имя локального интерфейса.")
    first, last = map(int, port_range.split())
    if not 1024 <= first <= last <= 65535:
        raise ValueError("Диапазон динамических портов выходит за пределы высоких UDP-портов.")
    ports = str(first) if first == last else f"{first}:{last}"
    return (
        "allow", "in", "on", interface, "proto", "udp",
        "from", str(camera), "to", str(local), "port", ports,
        "comment", f"vigelaris-c300-{camera}",
    )


def manage(probe, camera, stream, rule, delete):
    if not delete:
        media = probe.load_capture().load_probe()
        probe.check_stream(media, stream, camera)
    subprocess.run(["sudo", "-v"], check=True, timeout=90)

    def command(*args):
        return probe.sudo("/usr/bin/env", "LC_ALL=C", UFW, *args).strip()

    status = command("status")
    if "Status: active" not in status.splitlines():
        raise RuntimeError("UFW не активен. Правила не изменены.")
    if delete:
        print(command("delete", *rule))
        return

    rules = probe.sudo(probe.IPTABLES, "-w", "2", "-S", "INPUT")
    if "vigelaris-c300-" in rules:
        raise RuntimeError("Заверши временный доступ или запись C300 и повтори настройку.")

    outcome = command("insert", "1", *rule)
    print(outcome, flush=True)
    if outcome == "Skipping inserting existing rule":
        if not media.fetch_frame(stream, print):
            raise RuntimeError("Существующее правило оставлено. Шлюз не вернул кадр.")
        print("Кадр получен. Совпадающее правило уже существует.")
        return
    if outcome not in ("Rule inserted", "Rule added"):
        raise RuntimeError("Проверь результат команды в UFW перед повторной попыткой.")
    verified = False
    try:
        if not media.fetch_frame(stream, print):
            raise RuntimeError("Шлюз не вернул кадр после добавления правила.")
        verified = True
        print("Кадр получен. Правило сохранено в UFW.")
    finally:
        if not verified:
            print(command("delete", *rule), flush=True)


def main():
    parser = argparse.ArgumentParser(description="Доступ к сохранённой C300 через UFW на MX Linux.")
    parser.add_argument("--camera", type=ipaddress.IPv4Address, required=True)
    parser.add_argument("--stream", help="Имя настроенного потока go2rtc")
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--apply", action="store_true", help="Сохранить правило и проверить кадр")
    actions.add_argument("--remove", action="store_true", help="Удалить правило для текущего маршрута")
    args = parser.parse_args()
    if args.apply and (not args.stream or not re.fullmatch(r"[a-zA-Z0-9_-]{1,80}", args.stream)):
        parser.error("--apply требует --stream с именем потока go2rtc")

    probe = load_probe()
    try:
        interface, local = probe.camera_route(args.camera)
        rule = ufw_rule(args.camera, local, interface, UDP_RANGE.read_text())
        print("Добавление:", shlex.join(("sudo", UFW, "insert", "1", *rule)), flush=True)
        print("Удаление:", shlex.join(("sudo", UFW, "delete", *rule)), flush=True)
        if args.apply or args.remove:
            manage(probe, args.camera, args.stream, rule, args.remove)
        else:
            print("Предпросмотр. Правила UFW не изменены.")
        return 0
    except (*probe.PROBE_ERRORS, KeyboardInterrupt) as error:
        print(f"Настройка остановлена. {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
