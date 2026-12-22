# Port Doctor render manifest (v0.5.0)

Offscreen golden screenshots of the CachyOS Port Doctor frontend
(`CachyPortDoctor.qml` / `AppView.qml` + all 8 pages and 3 topology modes)
rendered by `tests/port_doctor/render/render_doctor.py` against
`tests/port_doctor/fake_scanner.py`.
Generated 2026-12-22 with PySide6 6.12.1 (offscreen) and `JetBrainsMono Nerd Font` (unified Ports widget charcoal + 0 px sharp Omarchy design language).

## Regenerate

From the repository root:

```sh
QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 \
  /usr/bin/python3 -B tests/port_doctor/render/render_doctor.py
```

All user config/XDG/runtime paths are redirected to a `TemporaryDirectory`.
Recorded run result: **exit 0**, **10/10 screenshots**, **no QML/Qt warnings**.

## Screenshots

| PNG | State | Dimensions |
| --- | --- | --- |
| `port-doctor-topology-map.png` | Page `topology`, `topoMode "map"`: single-row TopBar, gateway/self map, virtualized sortable device table | 1280 × 820 |
| `port-doctor-topology-list.png` | Page `topology`, `topoMode "list"`: device cards | 1280 × 820 |
| `port-doctor-topology-table.png` | Page `topology`, `topoMode "table"`: full-width sortable device table (`IP ADDRESS ▲`) | 1280 × 820 |
| `port-doctor-devices.png` | Page `devices`: full virtualized device table with filter chips | 1280 × 820 |
| `port-doctor-ports.png` | Page `ports`: 6-column sortable Open Ports table (`PORT ▲`, `SERVICE`, `APPLICATION`, `CLASS`, `HOST`, `DEVICE`) + `Localhost` toggle | 1280 × 820 |
| `port-doctor-services.png` | Page `services`: clickable service cards (filtering Open Ports) | 1280 × 820 |
| `port-doctor-machine.png` | Page `machine`: stat tiles, traffic mix, virtualized Listening & Talking panels | 1280 × 820 |
| `port-doctor-watch.png` | Page `watch`: Vulnerabilities view + `rules.json` integration | 1280 × 820 |
| `port-doctor-history.png` | Page `history`: session history with `CHANGES` diff column | 1280 × 820 |
| `port-doctor-settings.png` | Page `settings`: scan profile, live `scanIntervalSec` presets, Theme/Alerts/Firewall toggles, Network Sources + `Test Connections`, `rules.json` & v0.5.0 footer | 1280 × 820 |

## Font verification

`JetBrainsMono Nerd Font` (`/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf`)
and `Noto Sans` are installed and verified by `tests/test_font_coverage.py`. All
corrected MDI glyphs (`F0200`, `F003B`, `F04F1`, `F0437`, `F048D`) render natively.
