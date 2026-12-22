#!/usr/bin/env python3
"""Deterministic ports.py stand-in for the Ports panel QML tests.

Scan returns a listener set that exercises every row shape (owned process,
read-only process, container, guessed system socket, UDP overlay, LAN scope).
signal/stop accept only the arguments the panel is expected to send.
"""
import json
import sys

SCANNED_AT = 1700000000
CONTAINER_ID = "a" * 64

LISTENERS = [
    {
        "key": "tcp:22:pid:None", "proto": "tcp", "port": 22,
        "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
        "url": "http://localhost:22", "actions": ["open", "copy"],
        "owner": {"kind": "unknown", "guess": "SSH", "guessFrom": "port"},
    },
    {
        "key": "tcp:3000:pid:101", "proto": "tcp", "port": 3000,
        "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
        "url": "http://localhost:3000",
        "actions": ["open", "copy", "terminate", "kill"],
        "owner": {
            "kind": "process", "name": "node", "pid": 101, "owned": True,
            "verified": True, "start": 1699900000, "startedAt": 1699900000,
            "command": "node server.js", "cwd": "/home/test/proj",
        },
    },
    {
        "key": "tcp:5432:container:" + CONTAINER_ID, "proto": "tcp", "port": 5432,
        "addresses": ["0.0.0.0"], "interfaces": [], "scope": "network",
        "url": "http://localhost:5432", "actions": ["open", "copy", "stop"],
        "owner": {
            "kind": "container", "name": "db", "id": CONTAINER_ID,
            "image": "postgres:16", "project": "app", "service": "db",
            "containerPort": 5432, "startedAt": 1699800000,
        },
    },
    {
        "key": "tcp:6379:pid:None", "proto": "tcp", "port": 6379,
        "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
        "url": "http://localhost:6379", "actions": ["open", "copy"],
        "owner": {"kind": "unknown", "guess": "Redis", "guessFrom": "port"},
    },
    {
        "key": "tcp:8080:pid:102", "proto": "tcp", "port": 8080,
        "addresses": ["0.0.0.0", "::"], "interfaces": [], "scope": "network",
        "url": "http://localhost:8080",
        "actions": ["open", "copy", "terminate", "kill"],
        "owner": {
            "kind": "process", "name": "python3", "pid": 102, "owned": True,
            "verified": True, "start": 1699900001, "startedAt": 1699900001,
            "command": "python3 -m http.server 8080", "cwd": "/",
        },
    },
    {
        "key": "tcp:9999:pid:200", "proto": "tcp", "port": 9999,
        "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
        "url": "http://localhost:9999", "actions": ["open", "copy"],
        "owner": {
            "kind": "process", "name": "old", "pid": 200, "owned": False,
            "verified": False, "start": 0, "startedAt": 1699700000,
            "command": "old-bin", "cwd": "/opt/old",
        },
    },
    {
        "key": "tcp:41641:pid:None", "proto": "tcp", "port": 41641,
        "addresses": ["100.64.0.5"], "interfaces": ["tailscale0"], "scope": "overlay",
        "url": "http://localhost:41641", "actions": ["open", "copy"],
        "owner": {"kind": "unknown", "guess": "Tailscale", "guessFrom": "interface"},
    },
    {
        "key": "udp:51820:pid:103", "proto": "udp", "port": 51820,
        "addresses": ["100.90.0.14"], "interfaces": ["wg0"], "scope": "overlay",
        "actions": ["terminate", "kill"],
        "owner": {
            "kind": "process", "name": "wg", "pid": 103, "owned": True,
            "verified": True, "start": 1699900002, "startedAt": 1699900002,
            "command": "wg-quick up wg0", "cwd": "/etc/wireguard",
        },
    },
]


def option(args, name):
    try:
        index = args.index(name)
    except ValueError:
        return None
    return args[index + 1] if index + 1 < len(args) else None


def main():
    argv = sys.argv[1:]
    command = argv[0] if argv else ""
    if command == "scan":
        print(json.dumps({"scannedAt": SCANNED_AT, "warnings": [], "listeners": LISTENERS}))
        return 0
    if command == "signal":
        pid = option(argv, "--pid")
        start = option(argv, "--start")
        sig = option(argv, "--signal")
        if pid == "101" and start == "1699900000" and sig in ("term", "kill"):
            print(json.dumps({"ok": True}))
            return 0
        if pid == "102" and start == "1699900001" and sig == "term":
            print(json.dumps({"ok": True}))
            return 0
        if pid == "103" and start == "1699900002" and sig in ("term", "kill"):
            print(json.dumps({"ok": True}))
            return 0
        print(json.dumps({"ok": False, "error": "unexpected signal args: " + " ".join(argv)}))
        return 1
    if command == "stop":
        cid = option(argv, "--container")
        if cid == CONTAINER_ID:
            print(json.dumps({"ok": True}))
            return 0
        print(json.dumps({"ok": False, "error": "unexpected stop args: " + " ".join(argv)}))
        return 1
    print(json.dumps({"error": "unknown command"}))
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
