"""Small GTK window for the Xiaomi routing utility."""

from pathlib import Path
import subprocess
import sys
from threading import Thread

try:
    import gi

    gi.require_version("Gtk", "3.0")
    from gi.repository import GLib, Gtk
except (ImportError, ValueError):
    sys.exit("Для окна нужны Python GI и GTK 3. Для терминала используй routing.py.")

SCRIPT = Path(__file__).with_name("routing.py")


class RoutingWindow(Gtk.Window):
    def __init__(self):
        super().__init__(title="Маршрутизация Xiaomi")
        self.set_default_size(540, 330)
        self.set_border_width(18)
        self.connect("destroy", Gtk.main_quit)
        self.connect("delete-event", lambda *_: self.busy)
        self.busy = False

        layout = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        self.add(layout)

        explanation = Gtk.Label(
            label="Xiaomi через Wi‑Fi, остальной IPv4-трафик по текущим правилам VPN.",
            xalign=0,
        )
        explanation.set_line_wrap(True)
        layout.pack_start(explanation, False, False, 0)
        settings = Gtk.Grid(column_spacing=12, row_spacing=8)
        layout.pack_start(settings, False, False, 0)

        self.wifi = self.add_field(settings, 0, "Интерфейс _Wi‑Fi", "wlan0")
        self.vpn = self.add_field(settings, 1, "Интерфейс _VPN", "wg0")

        buttons = Gtk.Box(spacing=8)
        layout.pack_start(buttons, False, False, 0)
        self.buttons = []
        for action, text in (("status", "Проверить"), ("enable", "Включить"), ("disable", "Отключить")):
            button = Gtk.Button(label=text)
            button.connect("clicked", lambda _, value=action: self.run(value))
            buttons.pack_start(button, False, False, 0)
            self.buttons.append(button)
        self.buttons[1].get_style_context().add_class("suggested-action")

        self.output = Gtk.TextView()
        self.output.set_editable(False)
        self.output.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.output.get_accessible().set_name("Результат проверки маршрутов")
        scroll = Gtk.ScrolledWindow()
        scroll.set_shadow_type(Gtk.ShadowType.IN)
        scroll.add(self.output)
        layout.pack_start(scroll, True, True, 0)

    @staticmethod
    def add_field(grid, row, name, value):
        label = Gtk.Label(label=name, use_underline=True, xalign=0)
        entry = Gtk.Entry(text=value)
        label.set_mnemonic_widget(entry)
        grid.attach(label, 0, row, 1, 1)
        grid.attach(entry, 1, row, 1, 1)
        return entry

    def run(self, action):
        self.busy = True
        for widget in [*self.buttons, self.wifi, self.vpn]:
            widget.set_sensitive(False)
        self.output.get_buffer().set_text("Проверка…")
        args = [sys.executable, "-B", str(SCRIPT), action,
                "--wifi", self.wifi.get_text().strip(), "--vpn", self.vpn.get_text().strip()]

        def execute():
            try:
                result = subprocess.run(args, text=True, capture_output=True)
                output = result.stdout if result.returncode == 0 else result.stderr
            except OSError as error:
                output = str(error)
            GLib.idle_add(self.finish, output.strip() or "Нет результата.")

        Thread(target=execute, daemon=True).start()

    def finish(self, text):
        self.output.get_buffer().set_text(text)
        for widget in [*self.buttons, self.wifi, self.vpn]:
            widget.set_sensitive(True)
        self.busy = False
        return GLib.SOURCE_REMOVE


def main():
    initialized, _ = Gtk.init_check()
    if not initialized:
        sys.exit("GTK не удалось открыть графическую сессию. Из терминала доступна команда routing.py status.")
    window = RoutingWindow()
    window.show_all()
    window.run("status")
    Gtk.main()


if __name__ == "__main__":
    main()
