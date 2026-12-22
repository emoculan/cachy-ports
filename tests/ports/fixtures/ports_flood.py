#!/usr/bin/env python3
"""Print a valid scan payload padded far beyond a test's maxHelperChars."""
import json
import sys

if sys.argv[1:2] == ["scan"]:
    listeners = [{
        "key": "tcp:3000:pid:1", "proto": "tcp", "port": 3000,
        "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
        "url": "http://localhost:3000", "actions": ["open", "copy"],
        "owner": {"kind": "process", "name": "x" * 4000, "pid": 1, "owned": True,
                  "verified": True, "start": 1, "startedAt": 1, "command": "x", "cwd": "/"},
    }]
    print(json.dumps({"scannedAt": 1700000000, "warnings": [], "listeners": listeners}))
else:
    print(json.dumps({"ok": True, "padding": "y" * 4000}))
