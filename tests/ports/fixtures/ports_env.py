#!/usr/bin/env python3
"""Print the complete environment as JSON (used by helper bridge tests)."""
import json
import os
import sys

if len(sys.argv) > 1 and sys.argv[1] == "argv":
    print(json.dumps(sys.argv[2:]))
else:
    print(json.dumps(dict(os.environ), sort_keys=True))
