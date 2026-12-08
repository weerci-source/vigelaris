import contextlib
import importlib.util
import io
from pathlib import Path
import unittest
from unittest.mock import Mock, patch


spec = importlib.util.spec_from_file_location("c300_ufw", Path(__file__).with_name("c300-ufw.py"))
ufw = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ufw)


class C300UfwTest(unittest.TestCase):
    def setUp(self):
        self.camera = "192.168.1.74"
        self.rule = ufw.ufw_rule(self.camera, "192.168.1.94", "wlan0", "32768\t60999")
        self.probe = Mock(IPTABLES="/usr/sbin/iptables")
        self.media = self.probe.load_capture.return_value.load_probe.return_value
        self.media.fetch_frame.return_value = b"mp4"

    def manage(self, output, frame=b"mp4", delete=False):
        self.probe.sudo.side_effect = output
        self.media.fetch_frame.return_value = frame
        with patch.object(ufw.subprocess, "run") as run, contextlib.redirect_stdout(io.StringIO()):
            ufw.manage(self.probe, self.camera, "hall", self.rule, delete)
            run.assert_called_once_with(["sudo", "-v"], check=True, timeout=90)

    def test_rule_limits_input_to_camera_interface_host_and_ports(self):
        self.assertEqual(self.rule, (
            "allow", "in", "on", "wlan0", "proto", "udp",
            "from", self.camera, "to", "192.168.1.94", "port", "32768:60999",
            "comment", "vigelaris-c300-192.168.1.74",
        ))
        for camera, interface, ports in (("8.8.8.8", "wlan0", "32768 60999"),
                                         (self.camera, "lo", "32768 60999"),
                                         (self.camera, "wlan0", "1 65535")):
            with self.assertRaises(ValueError):
                ufw.ufw_rule(camera, "192.168.1.94", interface, ports)

    def test_verified_rule_is_retained_and_repeat_does_not_change_it(self):
        for reply in ("Rule inserted", "Skipping inserting existing rule"):
            self.probe.sudo.reset_mock()
            self.manage(["Status: active\n", "", reply])
            self.assertEqual(self.probe.sudo.call_count, 3)
            self.assertEqual(self.probe.sudo.call_args.args[3:], ("insert", "1", *self.rule))

    def test_failed_camera_check_removes_the_new_rule_only(self):
        with self.assertRaisesRegex(RuntimeError, "не вернул кадр"):
            self.manage(["Status: active\n", "", "Rule inserted", "Rule deleted"], frame=None)
        self.assertEqual(self.probe.sudo.call_args.args[3:], ("delete", *self.rule))

    def test_temporary_access_stops_persistent_setup_before_firewall_change(self):
        with self.assertRaisesRegex(RuntimeError, "временный доступ"):
            self.manage(["Status: active\n", "vigelaris-c300-watch-test"])
        self.media.fetch_frame.assert_not_called()
        self.assertEqual(self.probe.sudo.call_count, 2)


if __name__ == "__main__":
    unittest.main()
