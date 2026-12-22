# Ports popup render manifest (v0.5.0)

Offscreen golden screenshots of the Ports popup (`CachyPanel` + `CachyPopup` over
the virtualized `ListView` and native Qt6 C++ bridge `org.cachy.ports.bridge`)
rendered by `tests/ports/render/render_ports.py` with `tests/ports/render/render_ports.qml`.
Generated 2026-12-22 with PySide6 6.12.1 (offscreen) and `JetBrainsMono Nerd Font`.

## Regenerate

From the repository root (after building `target/qml`):

```sh
QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 python3 -B tests/ports/render/render_ports.py
```

The script prepends `src/qml` and `target/qml` to `QML_IMPORT_PATH` and exits `0`
only when all 11 states pass assertions with zero QML or Qt warnings.

Recorded run result: **exit 0**, **11/11 screenshots**, **no QML/Qt warnings**.

## Screenshots

| PNG | State | Dimensions |
| --- | --- | --- |
| `ports-popup-fixed.png` | Canonical 5-listener fixture, scope chips + Doctor button, no cursor | 520 × 526 |
| `ports-popup-cursor.png` | Keyboard cursor on `:3000 node` with 5 action buttons (`open/copy/terminate/kill/info`) | 520 × 526 |
| `ports-popup-confirm.png` | Confirm dialog open for stopping container `db` (`:5432`), `selectedIndex 0` (Cancel) | 520 × 526 |
| `ports-popup-empty.png` | Scanned, zero listeners (`Nothing is listening.`) | 520 × 157 |
| `ports-popup-scanning.png` | Not yet scanned (`Scanning…`) | 520 × 155 |
| `ports-popup-error.png` | `scanError` `Scan exploded <b>here</b>` rendered literally (`Text.PlainText`) | 520 × 159 |
| `ports-popup-hidden.png` | All 5 listeners hidden by settings | 520 × 157 |
| `ports-popup-filter.png` | Query `node` with header counts and rows filtered | 520 × 264 |
| `ports-popup-overflow.png` | 35 listeners, virtualized `ListView` capped at 430 px with reserved scrollbar, card 615 px (≤ 680) | 520 × 615 |
| `ports-popup-overflow-cursor.png` | 17 realistic systemd/service processes with active 5-button row, dynamic trailing width, and reserved scrollbar | 520 × 615 |
| `ports-popup-compact-widget.png` | Resized 360 × 320 desktop widget with shrunk `ListView`, wrapped footer, and zero overflow | 360 × 320 |

## Font verification

`JetBrainsMono Nerd Font` (`/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf`)
is installed on this host and verified by `tests/test_font_coverage.py` (all MDI
icon glyphs render natively without tofu fallback).
