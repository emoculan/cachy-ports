#!/usr/bin/env python3
"""Echo the received argv in warnings[0] so QML tests can assert scan argv."""
import json
import sys

print(json.dumps({"scannedAt": 1700000000, "warnings": [json.dumps(sys.argv[1:])], "listeners": []}))
