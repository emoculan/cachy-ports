#!/bin/sh
# Run the pinned upstream backend test suites from vendor/ exactly as recorded
# in docs/evidence/upstream-*-unittest.log (126 + 109 tests).
set -eu
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
export PYTHONDONTWRITEBYTECODE=1
export QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-offscreen}"

cd "$ROOT/vendor/upstream/omarchy-port-doctor"
/usr/bin/python3 -B -m unittest discover -s tests -p 'test_*.py' -v

cd "$ROOT/vendor/upstream/omarchy-ports"
/usr/bin/python3 -B -m unittest discover -s tests -p 'test_*.py' -v
