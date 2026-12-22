#!/usr/bin/env python3
"""Sleep past the panel's (shortened) deadline so aborts can be observed."""
import json
import sys
import time

if len(sys.argv) > 1 and sys.argv[1] == "scan":
    time.sleep(0.8)
    print(json.dumps({"scannedAt": 1700000000, "warnings": [], "listeners": []}))
else:
    time.sleep(0.8)
    print(json.dumps({"ok": True}))
