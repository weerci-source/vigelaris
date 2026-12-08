"""Manage the temporary Xiaomi IPv4 routes on a NetworkManager Wi-Fi connection."""

import argparse
from contextlib import contextmanager
import fcntl
import ipaddress
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
from time import monotonic, sleep
from uuid import uuid4

DOMAINS = ("account.xiaomi.com", "sts.api.io.mi.com", "ru.api.io.mi.com")
CONTROL = "github.com"
METRIC = 37321
MAIN_TABLE = 254
STATE_OVERRIDE = os.environ.get("VIGELARIS_ROUTING_STATE_DIR")
STATE_DIR = Path(STATE_OVERRIDE) if STATE_OVERRIDE else Path(__file__).resolve().parents[2] / "local-config" / "xiaomi-routing"
STATE_FILE = STATE_DIR / "session.json"


def command(*args, timeout=8):
    result = subprocess.run(args, text=True, capture_output=True, timeout=timeout)
    if result.returncode:
        raise RuntimeError(f"{args[0]}: {result.stderr.strip() or 'команда завершилась с ошибкой'}")
    return result.stdout


def ip(*args):
    return json.loads(command("ip", "-j", "-4", *args))


def lookup(addresses):
    return {ip("route", "get", address)[0].get("dev") for address in addresses}


def resolve(host):
    return {entry[4][0] for entry in socket.getaddrinfo(host, 443, socket.AF_INET, socket.SOCK_STREAM)}


def destinations():
    domains = {host: resolve(host) for host in DOMAINS}
    addresses = set().union(*domains.values())
    if not addresses or len(addresses) > 24 or any(not ipaddress.IPv4Address(a).is_global for a in addresses):
        raise RuntimeError("DNS вернул неожиданный набор публичных адресов Xiaomi.")
    control = resolve(CONTROL)
    if not control or control & addresses:
        raise RuntimeError("Адрес контрольного сайта совпадает с адресом Xiaomi.")
    return domains, addresses, control


def wait_routes(addresses, expected):
    end = monotonic() + 6
    while True:
        devices = lookup(addresses)
        if devices == {expected}:
            return
        if monotonic() >= end:
            raise RuntimeError(f"Ожидался маршрут через {expected}. Сейчас: {', '.join(sorted(devices))}.")
        sleep(0.25)


def signatures(state):
    return {(address, 32, state["gateway"], METRIC, MAIN_TABLE) for address in state["addresses"]}


class Wifi:
    def __init__(self, interface):
        import gi

        gi.require_version("NM", "1.0")
        from gi.repository import GLib, NM

        self.nm = NM
        self.glib = GLib
        self.client = NM.Client.new(None)
        self.device = self.client.get_device_by_iface(interface)
        if self.device is None or self.device.get_state() != NM.DeviceState.ACTIVATED:
            raise RuntimeError(f"Интерфейс {interface} должен быть подключён через NetworkManager.")

    def snapshot(self):
        connection, version = self.device.get_applied_connection(0, None)
        return connection, version

    @staticmethod
    def fingerprint(route):
        table = route.get_attribute("table")
        return (route.get_dest(), route.get_prefix(), route.get_next_hop(),
                route.get_metric(), table.unpack() if table is not None else None)

    def routes(self):
        connection, _ = self.snapshot()
        setting = connection.get_setting_ip4_config()
        return connection.get_uuid(), {
            self.fingerprint(setting.get_route(i)) for i in range(setting.get_num_routes())
        }

    def update(self, state, remove=False):
        for attempt in range(3):
            current, version = self.snapshot()
            if current.get_uuid() != state["uuid"]:
                if remove:
                    return
                raise RuntimeError("Активное подключение изменилось.")

            working = self.nm.SimpleConnection.new_clone(current)
            setting = working.get_setting_ip4_config()
            existing = [self.fingerprint(setting.get_route(i)) for i in range(setting.get_num_routes())]
            target = signatures(state)
            if remove:
                if not target.intersection(existing):
                    return
                for index in reversed(range(len(existing))):
                    if existing[index] in target:
                        setting.remove_route(index)
            else:
                if any(address in state["addresses"] and prefix == 32 for address, prefix, _, _, _ in existing):
                    raise RuntimeError("Для адресов Xiaomi уже есть маршруты вне управления утилиты.")
                for address in state["addresses"]:
                    route = self.nm.IPRoute.new(socket.AF_INET, address, 32, state["gateway"], METRIC)
                    route.set_attribute("table", self.glib.Variant("u", MAIN_TABLE))
                    if not setting.add_route(route):
                        raise RuntimeError("NetworkManager не принял IPv4-маршрут.")
            try:
                if self.device.reapply(working, version, 1, None):
                    return
            except self.glib.Error:
                if attempt == 2:
                    raise
            sleep(0.25)
        raise RuntimeError("NetworkManager не применил изменения.")


@contextmanager
def locked_state():
    STATE_DIR.mkdir(mode=0o700, parents=True, exist_ok=True)
    metadata = STATE_DIR.lstat()
    if STATE_DIR.is_symlink() or metadata.st_uid != os.getuid() or metadata.st_mode & 0o077:
        raise RuntimeError("Каталог состояния должен принадлежать пользователю и иметь права 0700.")
    with (STATE_DIR / "lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def load():
    return json.loads(STATE_FILE.read_text()) if STATE_FILE.exists() else None


def save(state):
    temporary = STATE_DIR / "session.pending"
    temporary.write_text(json.dumps(state), encoding="utf-8")
    temporary.replace(STATE_FILE)


def installed_routes(state):
    installed = set()
    for row in ip("route", "show", "table", "main"):
        if row.get("metric") == METRIC and row.get("dev") == state["wifi"]:
            address, _, prefix = row.get("dst", "default").partition("/")
            installed.add((address, int(prefix or 32), row.get("gateway"), METRIC, MAIN_TABLE))
    return installed & signatures(state)


def cleanup(state):
    try:
        device = Wifi(state["wifi"])
    except RuntimeError:
        if installed_routes(state):
            raise
    else:
        device.update(state, remove=True)

    end = monotonic() + 6
    while installed_routes(state):
        if monotonic() >= end:
            raise RuntimeError("В таблице ядра остались маршруты Xiaomi. Повтори «Отключить».")
        sleep(0.25)
    STATE_FILE.unlink(missing_ok=True)


def enable(wifi, vpn):
    old = load()
    if old:
        if installed_routes(old) or old.get("pending"):
            raise RuntimeError("Маршруты уже настроены. Для обновления адресов отключи и включи их снова.")
        cleanup(old)

    _, addresses, control = destinations()
    wait_routes(addresses | control, vpn)
    defaults = [r["gateway"] for r in ip("route", "show", "table", "main", "default")
                if r.get("dev") == wifi and "gateway" in r]
    if len(defaults) != 1:
        raise RuntimeError(f"Не найден однозначный шлюз для {wifi}.")
    device = Wifi(wifi)
    connection, routes = device.routes()
    if any(address in addresses and prefix == 32 for address, prefix, _, _, _ in routes):
        raise RuntimeError("Для Xiaomi уже добавлены внешние маршруты.")
    if any(r.get("dst", "").split("/")[0] in addresses for r in ip("route", "show", "table", "main")):
        raise RuntimeError("В основной таблице уже есть маршрут к одному из адресов Xiaomi.")

    state = {"wifi": wifi, "vpn": vpn, "uuid": connection, "gateway": defaults[0],
             "addresses": sorted(addresses), "pending": uuid4().hex}
    unit = "vigelaris-xiaomi-rollback-" + state["pending"]
    save(state)
    try:
        command("systemd-run", "--user", "--collect", "--unit=" + unit, "--on-active=90s",
                "--timer-property=AccuracySec=1s", f"--setenv=VIGELARIS_ROUTING_STATE_DIR={STATE_DIR}",
                "/usr/bin/python3", "-B", str(Path(__file__).resolve()),
                "rollback", "--transaction", state["pending"])
    except Exception:
        STATE_FILE.unlink()
        raise

    try:
        device.update(state)
        wait_routes(addresses, wifi)
        wait_routes(control, vpn)
        _, refreshed, _ = destinations()
        wait_routes(refreshed, wifi)
        wait_routes(control, vpn)
        state.pop("pending")
        save(state)
    except BaseException:
        cleanup(state)
        raise

    try:
        command("systemctl", "--user", "stop", unit + ".timer")
    except (RuntimeError, subprocess.SubprocessError):
        # If it fires, the callback sees a verified session and does nothing.
        pass
    print(f"Включено. Адресов Xiaomi через {wifi}: {len(addresses)}. {CONTROL} через {vpn}.")


def status():
    domains, _, control = destinations()
    for host, addresses in domains.items():
        print(f"{host} · IPv4: {len(addresses)} · {', '.join(sorted(lookup(addresses)))}")
    print(f"{CONTROL} · контроль IPv4 · {', '.join(sorted(lookup(control)))}")
    state = load()
    if state:
        print(f"Маршруты под управлением утилиты: {len(installed_routes(state))} из {len(state['addresses'])}.")
    else:
        print("У утилиты нет сохранённого состояния для отката.")


def adopt(path, wifi, vpn):
    if load():
        raise RuntimeError("У утилиты уже есть состояние маршрутов.")
    old = json.loads(path.read_text())
    _, addresses, control = destinations()
    if set(old["addresses"]) != addresses:
        raise RuntimeError("Сохранённые адреса не совпали с актуальным DNS.")
    state = {"wifi": wifi, "vpn": vpn, "uuid": old["uuid"], "gateway": old["gateway"],
             "addresses": sorted(addresses)}
    connection, routes = Wifi(wifi).routes()
    if connection != state["uuid"] or not signatures(state) <= routes:
        raise RuntimeError("В активном Wi-Fi нет ожидаемых маршрутов для переноса.")
    wait_routes(addresses, wifi)
    wait_routes(control, vpn)
    save(state)
    print("Текущие маршруты приняты под управление. Сеть не менялась.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("status", "enable", "disable", "adopt", "rollback"))
    parser.add_argument("--wifi", default="wlan0")
    parser.add_argument("--vpn", default="wg0")
    parser.add_argument("--from-session", type=Path)
    parser.add_argument("--transaction")
    args = parser.parse_args()
    if args.wifi == args.vpn:
        parser.error("Интерфейсы Wi‑Fi и VPN должны различаться.")
    os.umask(0o077)
    with locked_state():
        if args.action == "status":
            status()
        elif args.action == "enable":
            enable(args.wifi, args.vpn)
        elif args.action == "adopt":
            if args.from_session is None:
                parser.error("Для adopt нужен --from-session.")
            adopt(args.from_session, args.wifi, args.vpn)
        else:
            state = load()
            if args.action == "rollback" and (not args.transaction or not state or state.get("pending") != args.transaction):
                return
            if state:
                cleanup(state)
                print("Маршруты Xiaomi, добавленные утилитой, сняты.")
            else:
                print("У утилиты нет активных маршрутов для снятия.")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        sys.exit(f"Ошибка: {error}")
