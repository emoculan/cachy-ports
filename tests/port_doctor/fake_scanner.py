#!/usr/bin/python3 -I
"""Deterministic stand-in for the Port Doctor scanner, used by host tests.

Mirrors the CLI contract of upstream port-doctor.py:
    port-doctor.py lan | lan-quick | machine
and the payload shapes produced by port_doctor.scanner / port_doctor.machine.
Override the payloads with FAKE_SCANNER_* files when a test needs variants.
"""
import json
import os
import sys
import time
from pathlib import Path


def _override(name, default):
    path = os.environ.get(name)
    if path and Path(path).is_file():
        return Path(path).read_text(encoding="utf-8")
    return default


LAN = {
    "version": 1,
    "mode": "lan",
    "scannedAt": "2026-12-18T12:00:00+00:00",
    "a": None,
    "error": None,
    "profile": "standard",
    "identity": {"hostname": "cachy-lab", "label": "cachy-lab", "mac": "aa:bb:cc:dd:ee:ff"},
    "network": {"cidr": "192.168.1.0/24", "selfIp": "192.168.1.10", "gateway": "192.168.1.1"},
    "controller": {"model": "test-controller"},
    "stats": {"hostsUp": 2, "openPorts": 3, "scanMs": 12},
    "hosts": [
        {
            "ip": "192.168.1.1", "hostname": "router", "mac": "00:11:22:33:44:55",
            "vendor": "TestNet", "type": "router", "isGateway": True, "isSelf": False,
            "via": "scan", "online": True, "network": "lan", "ports": [
                {"port": 80, "service": "http", "class": "web", "protocol": "tcp"},
                {"port": 443, "service": "https", "class": "web", "protocol": "tcp"},
            ],
        },
        {
            "ip": "192.168.1.10", "hostname": "cachy-lab", "mac": "aa:bb:cc:dd:ee:ff",
            "vendor": "Test", "type": "laptop", "isSelf": True, "isGateway": False,
            "via": "self", "online": True, "network": "lan", "ports": [
                {"port": 22, "service": "ssh", "class": "remote", "protocol": "tcp"},
            ],
        },
    ],
}

MACHINE = {
    "version": 1,
    "mode": "machine",
    "scannedAt": "2026-12-18T12:00:01+00:00",
    "error": None,
    "hostname": "cachy-lab",
    "identity": {"hostname": "cachy-lab", "label": "cachy-lab", "mac": "aa:bb:cc:dd:ee:ff"},
    "stats": {"listeners": 1, "connections": 1},
    "listeners": [
        {"ip": "0.0.0.0", "port": 8080, "proto": "tcp", "family": "ipv4",
         "pid": 4242, "process": "python3", "user": "demo", "service": "http-alt"},
    ],
    "connections": [
        {"localIp": "192.168.1.10", "localPort": 50000, "remoteIp": "1.1.1.1",
         "remotePort": 443, "state": "established", "proto": "tcp", "pid": 4242,
         "process": "python3", "user": "demo"},
    ],
}


def main(argv):
    mode = argv[1] if len(argv) > 1 else "lan"
    delay_file = os.environ.get("FAKE_SCANNER_DELAY_FILE")
    if delay_file and Path(delay_file).is_file():
        try:
            time.sleep(float(Path(delay_file).read_text().strip()))
        except ValueError:
            pass
    if mode in ("lan", "lan-quick"):
        text = _override("FAKE_SCANNER_LAN", json.dumps(LAN))
    elif mode == "machine":
        text = _override("FAKE_SCANNER_MACHINE", json.dumps(MACHINE))
    else:
        print(f"unknown mode {mode}", file=sys.stderr)
        return 2
    sys.stdout.write(text)
    sys.stdout.flush()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
