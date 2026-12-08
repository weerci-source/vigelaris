"""Tests for route ownership and activation without changing real routes."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import routing


class RoutingTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        self.enterContext(patch.multiple(routing, STATE_DIR=root, STATE_FILE=root / "session.json"))
        self.device = Mock()
        self.device.routes.return_value = ("wifi-uuid", set())
        self.enterContext(patch.object(routing, "Wifi", return_value=self.device))
        self.enterContext(patch.object(routing, "destinations", return_value=(
            {"account.xiaomi.com": {"192.0.2.3"}}, {"192.0.2.3"}, {"192.0.2.4"},
        )))
        self.command = self.enterContext(patch.object(routing, "command"))
        self.ip = self.enterContext(patch.object(routing, "ip", side_effect=lambda *args: (
            [{"dev": "wlan0", "gateway": "192.0.2.1"}] if args[-1] == "default" else []
        )))
        self.wait = self.enterContext(patch.object(routing, "wait_routes"))

    def test_watchdog_is_armed_before_routes_change(self):
        applied = []

        def update(state, remove=False):
            applied.append(state.copy())
            self.assertEqual(self.command.call_args.args[0], "systemd-run")
            self.assertEqual(routing.load()["pending"], state["pending"])

        self.device.update.side_effect = update
        routing.enable("wlan0", "wg0")
        self.assertEqual(len(applied), 1)
        self.assertNotIn("pending", routing.load())
        self.assertEqual(self.command.call_args.args[:3], ("systemctl", "--user", "stop"))

    def test_wrong_interface_after_apply_causes_rollback(self):
        self.wait.side_effect = [None, RuntimeError("wrong route")]
        with self.assertRaisesRegex(RuntimeError, "wrong route"):
            routing.enable("wlan0", "wg0")
        self.assertEqual(self.device.update.call_count, 2)
        self.assertTrue(self.device.update.call_args.kwargs["remove"])
        self.assertIsNone(routing.load())

    def test_stale_watchdog_cannot_remove_a_verified_session(self):
        state = {"wifi": "wlan0", "vpn": "wg0", "uuid": "wifi-uuid",
                 "gateway": "192.0.2.1", "addresses": ["192.0.2.3"]}
        routing.save(state)
        with patch("sys.argv", ["routing.py", "rollback", "--transaction", "older"]):
            routing.main()
        with patch("sys.argv", ["routing.py", "rollback"]):
            routing.main()
        self.device.update.assert_not_called()
        self.assertEqual(routing.load(), state)

    def test_legacy_adoption_records_state_without_reapplying(self):
        source = routing.STATE_DIR / "legacy.json"
        source.write_text('{"uuid":"wifi-uuid","gateway":"192.0.2.1","addresses":["192.0.2.3"]}')
        self.device.routes.return_value = ("wifi-uuid", {("192.0.2.3", 32, "192.0.2.1", routing.METRIC, routing.MAIN_TABLE)})
        routing.adopt(source, "wlan0", "wg0")
        self.device.update.assert_not_called()
        self.assertEqual(routing.load()["addresses"], ["192.0.2.3"])

    def test_unrelated_kernel_route_with_same_metric_is_ignored(self):
        self.ip.side_effect = None
        self.ip.return_value = [
            {"dst": "192.0.2.3", "gateway": "192.0.2.1", "metric": routing.METRIC, "dev": "wlan0"},
            {"dst": "192.0.2.5", "gateway": "192.0.2.1", "metric": routing.METRIC, "dev": "wlan0"},
        ]
        state = {"wifi": "wlan0", "gateway": "192.0.2.1", "addresses": ["192.0.2.3"]}
        self.assertEqual(routing.installed_routes(state), {("192.0.2.3", 32, "192.0.2.1", routing.METRIC, routing.MAIN_TABLE)})


if __name__ == "__main__":
    unittest.main()
