#!/usr/bin/env python3
"""Open the generated video probe in the Linux WebKitGTK engine."""

import argparse
from pathlib import Path
import sys

try:
    import gi

    gi.require_version("Gtk", "3.0")
    gi.require_version("WebKit2", "4.1")
    from gi.repository import Gtk, WebKit2
except (ImportError, ValueError):
    sys.exit("Требуются Python GI, GTK 3 и WebKitGTK 4.1 с introspection.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifact_directory", type=Path)
    args = parser.parse_args()
    probe = (args.artifact_directory / "probe.html").resolve()
    if not probe.is_file():
        parser.error("В указанном каталоге нет probe.html.")

    initialized, _ = Gtk.init_check()
    if not initialized:
        sys.exit("GTK не удалось открыть графическую сессию.")

    context = WebKit2.WebContext.new_ephemeral()
    view = WebKit2.WebView.new_with_context(context)
    view.load_uri(probe.as_uri())
    window = Gtk.Window(title="Vigelaris · WebKitGTK")
    window.set_default_size(700, 760)
    window.add(view)
    window.connect("destroy", Gtk.main_quit)
    window.show_all()
    Gtk.main()


if __name__ == "__main__":
    main()
