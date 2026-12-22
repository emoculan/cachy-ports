#!/usr/bin/env python3
"""Tests for the Rust cachy-ports CLI and shared JSON config store."""
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

PORTS_DEFAULTS = {
    "refreshIntervalSec": 5,
    "iconAlert": "Network",
    "ignoredPorts": "53,631,5353",
    "hiddenNames": "",
    "showSystem": True,
    "showGuesses": True,
    "includeDocker": True,
    "includeUdp": False,
    "confirmActions": True,
}


def find_bin() -> str:
    override = os.environ.get("CACHY_PORTS_BIN")
    if override and Path(override).is_file():
        return override
    for candidate in (
        ROOT / "target" / "release" / "cachy-ports",
        ROOT / "target" / "debug" / "cachy-ports",
    ):
        if candidate.is_file():
            return str(candidate)
    raise FileNotFoundError("cachy-ports Rust binary not found; run cargo build --release")


BIN = find_bin()


def run_cli(args, env_extra=None):
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
    return subprocess.run(
        [BIN, *args],
        capture_output=True, text=True, env=env, timeout=20,
    )


class CliTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="cachy-cli-")
        self.addCleanup(self.tmp.cleanup)
        self.cfg_dir = Path(self.tmp.name) / "cachy-ports"
        self.env = {
            "CACHY_PORTS_CONFIG_DIR": str(self.cfg_dir),
            "XDG_CONFIG_HOME": str(Path(self.tmp.name) / "config"),
        }
        self.cfg_dir.mkdir()
        (Path(self.tmp.name) / "config").mkdir()

    def cli(self, *args):
        return run_cli(args, self.env)

    def read_json(self):
        return json.loads((self.cfg_dir / "config.json").read_text())

    def test_version(self):
        result = self.cli("--version")
        self.assertEqual(result.returncode, 0)
        self.assertIn("cachy-ports", result.stdout)
        self.assertIn("0.5.0", result.stdout)

    def test_developer_cli_ls_who_rules_and_completions(self):
        import socket
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            sock.bind(("127.0.0.1", 0))
            sock.listen(1)
            port = sock.getsockname()[1]

            ls_json = self.cli("ls", "--no-docker", "--json")
            self.assertEqual(ls_json.returncode, 0, ls_json.stderr)
            ls_data = json.loads(ls_json.stdout)
            self.assertTrue(any(item["port"] == port for item in ls_data["listeners"]))

            who_res = self.cli("who", str(port), "--json")
            self.assertEqual(who_res.returncode, 0, who_res.stderr)
            who_data = json.loads(who_res.stdout)
            self.assertEqual(len(who_data), 1)
            self.assertEqual(who_data[0]["owner"]["pid"], os.getpid())
        finally:
            sock.close()

        for shell in ("bash", "zsh", "fish"):
            comp = self.cli("completions", shell)
            self.assertEqual(comp.returncode, 0, comp.stderr)
            self.assertIn("cachy-ports", comp.stdout)

        rules_val = self.cli("rules", "validate")
        self.assertEqual(rules_val.returncode, 0, rules_val.stderr)
        self.assertIn("OK:", rules_val.stdout)

    def test_free_terminates_owned_listener_end_to_end(self):
        script = (
            "import socket, sys, time; "
            "s = socket.socket(socket.AF_INET, socket.SOCK_STREAM); "
            "s.bind(('127.0.0.1', 0)); s.listen(1); "
            "port = s.getsockname()[1]; "
            "u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); "
            "u.bind(('127.0.0.1', port)); "
            "print(port, flush=True); time.sleep(30)"
        )
        child = subprocess.Popen(
            ["/usr/bin/python3", "-I", "-B", "-c", script],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            assert child.stdout is not None
            port = int(child.stdout.readline().strip())
            # Without --yes on non-interactive stdin, `free` must refuse without signaling.
            refused = self.cli("free", str(port), "--json")
            self.assertEqual(refused.returncode, 2, refused.stdout + refused.stderr)
            refused_payload = json.loads(refused.stdout)
            self.assertFalse(refused_payload["ok"], refused_payload)
            self.assertTrue(any("--yes" in e for e in refused_payload["errors"]), refused_payload)
            self.assertIsNone(child.poll(), "child must stay alive when --yes is omitted")

            # Child holds both TCP and UDP on `port`; `free` must deduplicate (pid, start)
            # so it signals once and returns ok=true with zero errors.
            res = self.cli("free", str(port), "--yes", "--json")
            self.assertEqual(res.returncode, 0, res.stderr)
            payload = json.loads(res.stdout)
            self.assertTrue(payload["ok"], payload)
            self.assertEqual(len(payload["actions"]), 1, payload)
            self.assertEqual(payload["errors"], [])
            child.wait(timeout=5)
            self.assertNotEqual(child.returncode, 0)
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
            if child.stdout:
                child.stdout.close()
            if child.stderr:
                child.stderr.close()

    def test_new_v05_settings_roundtrip(self):
        self.assertEqual(self.cli("get", "themeMode").stdout.strip(), "omarchy")
        self.assertEqual(self.cli("set", "themeMode", "plasma").stdout.strip(), "plasma")
        self.assertEqual(self.cli("set", "themeMode", "invalid").returncode, 2)
        self.assertEqual(self.cli("get", "notificationsEnabled").stdout.strip(), "false")
        self.assertEqual(self.cli("set", "notificationsEnabled", "true").stdout.strip(), "true")
        self.assertEqual(self.cli("get", "firewallCheck").stdout.strip(), "false")
        self.assertEqual(self.cli("set", "firewallCheck", "on").stdout.strip(), "true")
        self.assertEqual(self.cli("set", "preferredInterface", "wlan0").stdout.strip(), "wlan0")
        self.assertEqual(self.cli("get", "preferredInterface").stdout.strip(), "wlan0")
        self.assertEqual(self.cli("set", "dev.reuk.ports", "themeMode", "plasma").stdout.strip(), "plasma")

    def test_port_doctor_default_and_roundtrip(self):
        self.assertEqual(self.cli("get", "scanIntervalSec").stdout.strip(), "300")
        self.assertEqual(self.cli("get", "kb2uka.port-doctor", "scanIntervalSec").stdout.strip(), "300")
        self.assertEqual(self.cli("get", "kb2uka.port-doctor", "scanIntervalSec", "--json").stdout.strip(), "300")

        result = self.cli("set", "scanIntervalSec", "120")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), "120")
        self.assertEqual(self.read_json()["scanIntervalSec"], 120)
        self.assertEqual(self.read_json()["version"], 1)
        self.assertEqual(self.cli("get", "scanIntervalSec").stdout.strip(), "120")

        self.cli("set", "kb2uka.port-doctor", "scanIntervalSec", "300", "--json")
        self.assertEqual(self.read_json()["scanIntervalSec"], 300)

    def test_port_doctor_invalid_values_rejected(self):
        self.cli("set", "scanIntervalSec", "120")
        for value in ("29", "3601", "0", "-30", "abc", "true", "nan", "inf", ""):
            with self.subTest(value=value):
                result = self.cli("set", "scanIntervalSec", value)
                self.assertEqual(result.returncode, 2)
                self.assertIn("scanIntervalSec", result.stderr)
        self.assertEqual(self.cli("set", "scanIntervalSec", "30.4").stdout.strip(), "30")
        self.assertEqual(self.cli("set", "scanIntervalSec", "3599.6").stdout.strip(), "3600")
        self.assertEqual(
            self.cli("set", "scanIntervalSec", "60", "--json").stdout.strip(), "60")
        self.assertEqual(
            self.cli("set", "scanIntervalSec", '"60"', "--json").returncode, 2)
        self.assertEqual(self.cli("get", "unknownKey").returncode, 2)

    def test_ports_defaults(self):
        for key, expected in PORTS_DEFAULTS.items():
            with self.subTest(key=key):
                result = self.cli("get", "dev.reuk.ports", key)
                self.assertEqual(result.returncode, 0, result.stderr)
                if isinstance(expected, bool):
                    self.assertEqual(result.stdout.strip(), "true" if expected else "false")
                else:
                    self.assertEqual(result.stdout.strip(), str(expected))
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "iconAlert", "--json").stdout.strip(),
            '"Network"')
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "showSystem", "--json").stdout.strip(),
            "true")

    def test_ports_typed_roundtrip(self):
        cases = [
            ("refreshIntervalSec", "2", "2", 2),
            ("refreshIntervalSec", "120", "120", 120),
            ("refreshIntervalSec", "15", "15", 15),
            ("iconAlert", "Network and VPN", "Network and VPN", "Network and VPN"),
            ("iconAlert", "Never", "Never", "Never"),
            ("ignoredPorts", "53,631,8000-8010", "53,631,8000-8010", "53,631,8000-8010"),
            ("hiddenNames", "redis, tailscale", "redis, tailscale", "redis, tailscale"),
        ]
        for key, raw, expected_plain, expected_json in cases:
            with self.subTest(key=key, raw=raw):
                result = self.cli("set", "dev.reuk.ports", key, raw)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout.strip(), expected_plain)
                self.assertEqual(self.cli("get", "dev.reuk.ports", key).stdout.strip(), expected_plain)
                self.assertEqual(
                    json.loads(self.cli("get", "dev.reuk.ports", key, "--json").stdout),
                    expected_json)
        self.assertEqual(
            json.loads(self.cli("get", "dev.reuk.ports", "hiddenNames", "--json").stdout),
            "redis, tailscale")

    def test_ports_invalid_values_rejected(self):
        bad_cases = [
            ("refreshIntervalSec", "1"),
            ("refreshIntervalSec", "121"),
            ("refreshIntervalSec", "abc"),
            ("refreshIntervalSec", "5.5"),
            ("iconAlert", "network"),
            ("iconAlert", "Sometimes"),
        ]
        for key, raw in bad_cases:
            with self.subTest(key=key, raw=raw):
                result = self.cli("set", "dev.reuk.ports", key, raw)
                self.assertEqual(result.returncode, 2, result.stdout)
        # flag() semantics: unknown strings are on, only the four string false forms are off.
        self.assertEqual(
            self.cli("set", "dev.reuk.ports", "showSystem", "maybe?").stdout.strip(),
            "true")
        self.assertEqual(
            json.loads(self.cli("set", "dev.reuk.ports", "showSystem", '"maybe?"', "--json").stdout),
            True)

    def test_boolean_string_and_json_flag_compatibility(self):
        false_forms = ["false", "off", "no", "0", " FALSE ", "Off", "No"]
        for raw in false_forms:
            with self.subTest(raw=raw):
                result = self.cli("set", "dev.reuk.ports", "showGuesses", raw)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout.strip(), "false")
                self.assertIs(self.read_json()["plugins"]["dev.reuk.ports"]["showGuesses"], False)
                self.assertEqual(
                    json.loads(self.cli("get", "dev.reuk.ports", "showGuesses", "--json").stdout),
                    False)
        true_forms = ["true", "on", "yes", "1", "anything", ""]
        for raw in true_forms:
            with self.subTest(raw=raw):
                self.assertEqual(
                    self.cli("set", "dev.reuk.ports", "includeUdp", raw).stdout.strip(),
                    "true")
        for raw in ("true", "false", "off"):
            with self.subTest(json_raw=raw):
                out = self.cli("set", "dev.reuk.ports", "confirmActions", '"' + raw + '"', "--json")
                self.assertEqual(out.returncode, 0, out.stderr)
                self.assertEqual(
                    out.stdout.strip(), "false" if raw in ("false", "off") else "true")
        self.assertEqual(
            self.cli("set", "dev.reuk.ports", "confirmActions", "1", "--json").stdout.strip(),
            "true")
        self.assertEqual(
            self.cli("set", "dev.reuk.ports", "confirmActions", "0", "--json").stdout.strip(),
            "false")
        self.assertEqual(
            self.cli("set", "dev.reuk.ports", "confirmActions", "[1]", "--json").returncode, 2)
        self.assertEqual(
            self.cli("set", "dev.reuk.ports", "confirmActions", "1.5", "--json").returncode, 2)

    def test_unrelated_keys_preserved(self):
        (self.cfg_dir / "config.json").write_text(json.dumps({
            "version": 1, "custom": "keep", "scanIntervalSec": 300,
            "plugins": {"other": {"x": 1}},
        }))
        self.cli("set", "dev.reuk.ports", "refreshIntervalSec", "9")
        data = self.read_json()
        self.assertEqual(data["custom"], "keep")
        self.assertEqual(data["plugins"]["other"], {"x": 1})
        self.assertEqual(data["plugins"]["dev.reuk.ports"]["refreshIntervalSec"], 9)
        self.cli("set", "scanIntervalSec", "60")
        data = self.read_json()
        self.assertEqual(data["scanIntervalSec"], 60)
        self.assertEqual(data["custom"], "keep")

    def test_corrupt_or_out_of_range_file_gets_defaults(self):
        (self.cfg_dir / "config.json").write_text("{not json")
        self.assertEqual(self.cli("get", "scanIntervalSec").stdout.strip(), "300")
        self.assertEqual(self.cli("get", "dev.reuk.ports", "refreshIntervalSec").stdout.strip(), "5")
        (self.cfg_dir / "config.json").write_text(json.dumps({"scanIntervalSec": 5}))
        self.assertEqual(self.cli("get", "scanIntervalSec").stdout.strip(), "300")
        (self.cfg_dir / "config.json").write_text(json.dumps({
            "plugins": {"dev.reuk.ports": {"showSystem": "off", "refreshIntervalSec": 999}}
        }))
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "showSystem").stdout.strip(), "false")
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "refreshIntervalSec").stdout.strip(), "999")

    def test_get_prefers_effective_plasma_applet_general_value(self):
        self.cli("set", "dev.reuk.ports", "refreshIntervalSec", "9")
        self.cli("set", "dev.reuk.ports", "showSystem", "true")
        windowed = Path(self.tmp.name) / "config" / "plasmawindowedrc"
        windowed.write_text(
            "[Applets][4]\nplugin=org.cachy.ports\n\n"
            "[Applets][4][Configuration][General]\n"
            "refreshIntervalSec=33\nshowSystem=false\n"
        )
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "refreshIntervalSec").stdout.strip(), "33")
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "showSystem", "--json").stdout.strip(), "false")
        desktop = Path(self.tmp.name) / "config" / "plasma-org.kde.plasma.desktop-appletsrc"
        desktop.write_text(
            "[Containments][2]\nformfactor=2\n\n"
            "[Containments][2][Applets][7]\nplugin=org.cachy.ports\n\n"
            "[Containments][2][Applets][7][Configuration][General]\n"
            "refreshIntervalSec=44\n"
        )
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "refreshIntervalSec").stdout.strip(), "44")

    def test_get_ignores_unrelated_plasma_applets(self):
        self.cli("set", "dev.reuk.ports", "refreshIntervalSec", "9")
        self.cli("set", "dev.reuk.ports", "showSystem", "true")
        desktop = Path(self.tmp.name) / "config" / "plasma-org.kde.plasma.desktop-appletsrc"
        # Only an unrelated applet with colliding key names: must fall back to JSON.
        desktop.write_text(
            "[Containments][1][Applets][2]\nplugin=org.kde.plasma.digitalclock\n\n"
            "[Containments][1][Applets][2][Configuration][General]\n"
            "refreshIntervalSec=99\nshowSystem=false\n"
        )
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "refreshIntervalSec").stdout.strip(), "9")
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "showSystem").stdout.strip(), "true")

        # Unrelated applet listed before org.cachy.ports: must read org.cachy.ports.
        desktop.write_text(
            "[Containments][1][Applets][2]\nplugin=org.kde.plasma.digitalclock\n\n"
            "[Containments][1][Applets][2][Configuration][General]\n"
            "refreshIntervalSec=99\nshowSystem=false\n\n"
            "[Containments][1][Applets][5]\nplugin=org.cachy.ports\n\n"
            "[Containments][1][Applets][5][Configuration][General]\n"
            "refreshIntervalSec=21\nshowSystem=true\n"
        )
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "refreshIntervalSec").stdout.strip(), "21")
        self.assertEqual(
            self.cli("get", "dev.reuk.ports", "showSystem").stdout.strip(), "true")

    def test_plasma_applet_config_is_updated(self):
        windowed = Path(self.tmp.name) / "config" / "plasmawindowedrc"
        windowed.write_text(
            "[Applets][4]\n"
            "immutability=1\n"
            "plugin=org.cachy.ports\n"
            "\n"
            "[Applets][4][Configuration]\n"
            "geometry=2,2,128,128\n"
            "\n"
            "[Applets][4][Configuration][General]\n"
            "refreshIntervalSec=5\n"
            "showSystem=true\n"
            "\n"
            "[Applets][5]\n"
            "plugin=org.kde.plasma.digitalclock\n"
            "\n"
            "[Applets][5][Configuration][General]\n"
            "showSystem=true\n"
        )
        result = self.cli("set", "dev.reuk.ports", "showSystem", "off")
        self.assertEqual(result.returncode, 0, result.stderr)
        text = windowed.read_text()
        ours = text[text.index("[Applets][4][Configuration][General]"):text.index("[Applets][5]")]
        other = text[text.index("[Applets][5][Configuration][General]"):]
        self.assertIn("showSystem=false", ours)
        self.assertNotIn("showSystem=true", ours)
        self.assertIn("showSystem=true", other)

        desktop = Path(self.tmp.name) / "config" / "plasma-org.kde.plasma.desktop-appletsrc"
        desktop.write_text(
            "[Containments][2][Applets][7]\nplugin=org.cachy.ports\n\n"
            "[Containments][2][Applets][7][Configuration][General]\n"
            "iconAlert=Network\n\n"
            "[Containments][2][Applets][8]\nplugin=org.kde.plasma.digitalclock\n\n"
            "[Containments][2][Applets][8][Configuration][General]\n"
            "iconAlert=Never\n"
        )
        result = self.cli("set", "dev.reuk.ports", "iconAlert", "Network and VPN")
        self.assertEqual(result.returncode, 0, result.stderr)
        text = desktop.read_text()
        ours = text[text.index("[Containments][2][Applets][7][Configuration][General]"):text.index("[Containments][2][Applets][8]")]
        other = text[text.index("[Containments][2][Applets][8][Configuration][General]"):]
        self.assertIn("iconAlert=Network and VPN", ours)
        self.assertIn("iconAlert=Never", other)

    def test_scripts_honour_xdg_config_home(self):
        env_dir = Path(self.tmp.name) / "xdg"
        env = {"XDG_CONFIG_HOME": str(env_dir)}
        result = run_cli(["set", "dev.reuk.ports", "refreshIntervalSec", "12"], env)
        self.assertEqual(result.returncode, 0, result.stderr)
        saved = json.loads((env_dir / "cachy-ports" / "config.json").read_text())
        self.assertEqual(saved["plugins"]["dev.reuk.ports"]["refreshIntervalSec"], 12)

    def test_config_dir_override_wins_over_xdg(self):
        other = Path(self.tmp.name) / "other-cfg"
        env = {"CACHY_PORTS_CONFIG_DIR": str(other), "XDG_CONFIG_HOME": str(self.tmp.name)}
        result = run_cli(["set", "scanIntervalSec", "420"], env)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((other / "config.json").is_file())
        self.assertFalse((Path(self.tmp.name) / "cachy-ports" / "config.json").exists())


if __name__ == "__main__":
    unittest.main()
