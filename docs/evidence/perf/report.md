# Performance parity measurements (T18)

Machine: current CachyOS host, Qt 6 / Plasma 6, `QT_QPA_PLATFORM=offscreen`;
runs use temp dirs only and report medians (5 runs) unless noted.

## Ports scanner (native Rust vs upstream Python)

- Native Rust (`cachy-ports scan --ignore=53,631,5353 --no-docker`): median **33.5 ms** (min 29.4, max 57.8), 8719 stdout bytes, rc [0].
- Upstream Python (`bin/ports.py scan --ignore=53,631,5353 --no-docker`): median **96.4 ms** (min 92.0, max 138.3), 7998 stdout bytes, rc [0].
- Python via Rust helper wrapper (`--helper ports.py`): median **88.9 ms** (min 86.1, max 99.9), 7998 stdout bytes, rc [0].
- Native Rust speedup over upstream Python: **2.9×**; listeners 19, warnings 0.

Native Rust queries Linux `NETLINK_SOCK_DIAG` and `/proc` directly with zero `python3` or `ss` child processes.

## Wrapper bounds (synthetic helpers)

- Over-cap flood (40 × 64 KiB > 2 MiB): stopped in **20.2 ms**, rc 1, stdout `{"error":"The scan printed too much output, so it was stopped."}`.
- Deadline (30 s sleeper, `--timeout 0.25`): stopped in **261.9 ms**, rc 124, stdout `{"error":"The scan took too long, so it was stopped."}`.

## Ports popup with 512 listeners

- Engine load + apply + offscreen grab: **808.5 ms** wall;
QML load 73.4 ms, `applyScan` 72.0 ms;
grab 440×615 png saved=True, warnings=[].
Peak RSS: **117644 KiB**.

## Port Doctor offscreen host smoke

- Default 2-host fixture: **1173.6 ms** wall, rc 0, hostsAll 2, peak RSS 118576 KiB.
- Synthetic 384-host fixture: **1234.6 ms** wall, rc 0, hostsAll 384, onlineCount 384, peak RSS 203772 KiB.
- Warnings: none.

Upstream Quickshell is not installed on this host, so side-by-side upstream QML
frame timings are not available; the backends above are byte-identical pinned copies
(see `vendor/SHA256SUMS`), which is the parity anchor for computation cost.
