# CachyOS (KDE Plasma 6.8.4 Wayland) target-environment assessment

Date: 2026-12-18
Scope: read-only assessment; no packages installed/removed, no system config changed. Only files under `/tmp/opencode/research/analysis/` were created. Probe sources/logs/images are retained in `/tmp/opencode/research/analysis/probes/`.
Note: the host locale is `tr_TR.UTF-8`; `LC_ALL=C pacman ...` was used for machine-readable package metadata.

## Executive summary

- **A KDE-native target is fully buildable and testable with what is already installed**: Qt 6.12.1, PySide6 6.12.1 (`pyside6` package), `kpackagetool6`, `plasma-workspace` 6.8.4, `libplasma`/`plasma5support`/Kirigami 6.33, `plasmawindowed`, `qml6`, `qmltestrunner`/`qmllint` (under `/usr/lib/qt6/bin`), `ss`/`ip`, `spectacle`, PIL/numpy/tesseract, and a live Plasma Wayland session (`WAYLAND_DISPLAY=wayland-1`, KWin 6.8.4).
- **Verified working in this session**: offscreen QML and PySide6 rendering with window grabs; live-Wayland rendering and `QQuickWindow.grabWindow()`; Plasma applet packaging/load (`kpackagetool6` + `plasmawindowed --smoke-test`); `PlasmaCore.Dialog` as a separate window; `Plasma5Support.DataSource` executable engine for QML→command execution; `QSystemTrayIcon` and the Python `KStatusNotifierItem` binding with Plasma's StatusNotifierWatcher; `spectacle -b -n -f -o` background capture.
- **Not installed / would need installation later**: `quickshell` (official 0.3.2), `qt6-wayland` (package), `noctalia`, `python-pyqt6`, `pyside6-tools`, `plasma-sdk` (`plasmoidviewer`), `xorg-server-xvfb` (`xvfb-run`), `grim`, `slurp`, `wl-clipboard`, `wtype`, `ydotool`, `xdotool`, `python-pytest`, `cmake`, `extra-cmake-modules`, `namcap`, `devtools`.
- **Firm recommendation**: implement a shared Python/JSON backend + shared pure-QML UI, delivered as (1) a native Plasma 6 applet for the bar/port-list popup and (2) a standalone PySide6 Qt Quick full-window app. Keep Quickshell as an optional thin wrapper for Hyprland/Quickshell, not the KDE-default foundation. Details in section 7.

---

## 1. Installed packages/tools and repository availability

### Installed (relevant)

| Area | Installed packages / tools (versions) |
|---|---|
| Qt 6 | `qt6-base 6.12.1-2.1` (owns Qt Wayland client lib and `libqwayland.so`), `qt6-declarative 6.12.1-1.1`, `qt6-tools 6.12.1-1.1`, `qt6-svg 6.12.1-1.1`, `qt6-5compat 6.12.1-1.1`, `qt6-shadertools 6.12.1-1.1`, `qt6-websockets 6.12.1-1.1` |
| Qt binaries | `/usr/bin/qml6` → `/usr/lib/qt6/bin/qml` (`Qml Runtime 6.12.1`); `/usr/lib/qt6/bin/qmltestrunner`, `qmllint 6.12.1`, `qmlformat`, `qmlscene` exist but `/usr/lib/qt6/bin` is **not in `$PATH`**; `/usr/bin/qmake6`; `/usr/lib/qt6/bin/qml` etc. |
| KDE/Plasma | `plasma-workspace 6.8.4-1.1`, `plasma-desktop 6.8.4-1.1`, `libplasma 6.8.4-1.1`, `kwin 6.8.4-2.1` (reports KWin 6.8.4), `plasma5support 6.8.4-1.1`, `layer-shell-qt 6.8.4-1.1`, `kpackage 6.33.0-1.1` (`kpackagetool6`), `kstatusnotifieritem 6.33.0-1.1` (plus Python binding; optional dep `pyside6` installed), `kirigami 6.33.0-1.1`, `kirigami-addons 1.16.2-1.1`, `ki18n 6.33.0-1.1`, `ksvg 6.33.0-1.1` |
| Plasma tools | `/usr/bin/plasmawindowed` (from `plasma-workspace`), `/usr/bin/plasmashell` (6.8.4), `/usr/bin/kpackagetool6`; `/usr/bin/plasma-apply-colorscheme`, `plasma-apply-desktoptheme`, `plasma-apply-wallpaperimage`, `plasma-apply-lookandfeel`, `plasma-apply-cursortheme`; `/usr/bin/kbuildsycoca6`, `kreadconfig6`, `kwriteconfig6`, `plasma-interactiveconsole`; `/usr/bin/plasmoidviewer` absent |
| Python | `python 3.14.10-4` (`/usr/bin/python3`); **`pyside6 6.12.1-2.1`** installed (there is no `python-pyside6` package; `pyside6` provides `qt6-python-bindings`), `shiboken6 6.12.1-2.1`; PySide6 reports 6.12.1 from `/usr/lib/python3.14/site-packages/PySide6/__init__.py`; installed as dependency of `usd`. Submodules verified importable: `QtQuick`, `QtQml`, `QtQuickControls2`, `QtQuickTest`, `QtWidgets`, `QtDBus`, `QtWebEngine*`. `pyside6` package ships no `/usr/bin` CLI tools. |
| Python extras | `python-pillow 13.0.0-1` (PIL 13.0.0), `python-numpy 2.5.5-1.1` (numpy 2.5.5); `pytest` not importable; `pip` module absent; `uv` exists at `~/.local/bin/uv` |
| Capture/test | `spectacle 1:6.8.4-1.1`, `ffmpeg 2:9.1-4.1` (n 9.1), `tesseract` (`/usr/bin/tesseract`), `dbus 1.16.6-1.1` including `/usr/bin/dbus-run-session`; `xdg-desktop-portal 1.22.2-1.1`, `xdg-desktop-portal-kde 6.8.4-1.1` (running) |
| Network/utilities | `iproute2 7.3.0-1.1` (`ss` 7.3.0, `ip` 7.3.0), `xdg-open` (`/usr/bin/xdg-open`; default `text/html` handler `google-chrome.desktop`), `gdbus`/`busctl`/`dbus-monitor`/`qdbus6`, `jq`, `sqlite3`, `kscreen-doctor`, `kdialog`, `notify-send`, `glxinfo`/`eglinfo`/`vulkaninfo` |
| Packaging | `base-devel 1-2` meta installed (all listed dependencies present: `gcc 16.2.1+r501+g4c5507b1d4e9-2`, `make 4.4.1-3.1`, `git 2.56.1-2`, `binutils`, `fakeroot`, `pkgconf`, `patch`, `autoconf`, `automake`, `libtool`, `debugedit`, etc.), `makepkg (pacman) 7.1.0`, `updpkgsums`, `paru 2.2.1-1`, `yay 13.1.0-2`, `pacman-contrib 1.13.1-1.2` |

`pacman -Qo`/`pacman -Qi` confirmations:
- `/usr/bin/qml6`, `/usr/lib/qt6/bin/qmltestrunner`, `/usr/lib/qt6/bin/qmllint` are owned by `qt6-declarative 6.12.1-1.1`.
- `/usr/lib/libQt6WaylandClient.so.6.12.1` and `/usr/lib/qt6/plugins/platforms/libqwayland.so` are owned by `qt6-base 6.12.1-2.1` (even though `qt6-wayland` package is not installed).
- `/usr/lib/qt6/plugins/wayland-shell-integration/liblayer-shell.so` is owned by `layer-shell-qt 6.8.4-1.1`.
- `kstatusnotifieritem` owns `/usr/lib/python3.14/site-packages/KStatusNotifierItem.cpython-314-x86_64-linux-gnu.so`.

### Package names that do **not** exist / differ in Plasma 6

- `plasma-framework`, `plasma-workspace-dev`, `kstatusnotifieritem-qt6`, `python-pyside6`, `qml6`, `xorg-xvfb`: not in sync DB (`LC_ALL=C pacman -Si ...`).
- Plasma 6 splits are `libplasma`, `plasma-workspace`, `kpackage`, `kstatusnotifieritem`, etc. Development headers/CMake configs are already included in packages such as `plasma-workspace` (`/usr/include/klookandfeel`, `/usr/include/kworkspace6`, `taskmanager` headers), `libplasma` (`/usr/include/Plasma`, `/usr/lib/cmake/KF6*`), and `/usr/include/KF6`. `Qt6Core/Quick/Qml/Widgets/DBus/WaylandClient` pkg-config reported `6.12.1`; KF6 headers and `KF6*` CMake dirs exist.

### Available in official repos / CachyOS repos / AUR (read-only queries)

Repos configured in `/etc/pacman.conf`: `cachyos-v3`, `cachyos-extra-v3`, `cachyos-core-v3`, `cachyos`, `core`, `extra`, `multilib`. CachyOS mirror URLs from `/etc/pacman.d/cachyos-mirrorlist` and `cachyos-v3-mirrorlist` look like `https://mirror.krfoss.org/cachyos/repo/$arch/$repo` and `https://at.cachyos.org/repo/$arch_v3/$repo`. Arch mirrors from `/etc/pacman.d/mirrorlist` (e.g. `https://mirror.verinomi.com/archlinux/$repo/os/$arch`). `.pacnew` files exist for all mirrorlists.

| Package / tool | CachyOS / Arch official | AUR | Installed? |
|---|---|---|---|
| `quickshell` | `cachyos-extra-v3/quickshell 0.3.2-1.1`; `extra/quickshell 0.3.2-1` | `quickshell-git 0.3.0.r0.g59e9c47-1` (18 votes, pop 0.44); many forks via AUR search | No |
| `noctalia` | `cachyos-extra-v3/noctalia 5.8.0-1.1`; `extra/noctalia 5.8.0-1` | `noctalia-git`, legacy packages | No |
| `noctalia-qs` | `cachyos/noctalia-qs 0.0.12-2` (provides `quickshell`, `quickshell-git`; conflicts `quickshell`, `quickshell-git`) | — | No |
| `qt6-wayland` | `cachyos-extra-v3/qt6-wayland 6.12.1-1.1`; `extra/qt6-wayland 6.12.1-1` | — | No |
| `pyside6` | `cachyos-extra-v3/pyside6 6.12.1-2.1`; `extra/pyside6 6.12.1-2` (depends `python qt6-base qt6-declarative shiboken6`) | — (AUR searches for `python-pyside6` show only `python-pyside6-fluent-widgets`) | **Yes 6.12.1-2.1** |
| `pyside6-tools` | `cachyos-extra-v3/pyside6-tools 6.12.1-2.1`; `extra/pyside6-tools 6.12.1-2` | `pyside6-tools-wrappers` | No (Arch file list includes `usr/bin/pyside6-designer`, `qml.py`, `project.py`, etc.; does not provide a `pyside6-qml` binary) |
| `python-pyqt6` | `extra/python-pyqt6 6.12.1-2` (depends `python-pyqt6-sip`, `qt6-base`; QML bindings need optional `qt6-declarative`) | `python-pyqt6-pre-release` | No |
| `python-pyqt6-webengine` | `extra/python-pyqt6-webengine 6.140.1-1` | — | No |
| `python-pytest` | `extra/python-pytest 1:9.2.0-1` | — | No |
| `plasma-sdk` (`plasmoidviewer`) | `cachyos-extra-v3/plasma-sdk 6.8.4-1.1`; `extra/plasma-sdk 6.8.4-1`; Arch file list confirms `usr/bin/plasmoidviewer`, `kqml`, `plasmaengineexplorer`, etc. | — | No |
| `xorg-server-xvfb` | `cachyos-extra-v3/xorg-server-xvfb 26.1.0-4.1`; `extra/xorg-server-xvfb 26.1.0-4`; Arch file list confirms `usr/bin/Xvfb` and `usr/bin/xvfb-run` | — | No |
| `grim` | `cachyos-extra-v3/grim 1.5.0-2.1`; `extra/grim 1.5.0-2` | — | No |
| `slurp` | `cachyos-extra-v3/slurp 1.5.0-2.1`; `extra/slurp 1.5.0-2` | — | No |
| `wl-clipboard` (`wl-copy`/`wl-paste`) | `cachyos-extra-v3/wl-clipboard 1:2.3.0-1.1`; `extra/wl-clipboard 1:2.3.0-1` | — | No |
| `wtype` | `cachyos-extra-v3/wtype 0.4-2.2`; `extra/wtype 0.4-2` | — | No |
| `ydotool` | `cachyos-extra-v3/ydotool 1.0.4-3.1`; `extra/ydotool 1.0.4-3` | — | No |
| `xdotool` | `extra/xdotool 4.20260303.1-1` | — | No |
| `wayshot` | not found by `pacman -Ss '^wayshot$'` | not checked in AUR | No |
| `namcap` | `extra/namcap 3.6.0-3` | — | No |
| `devtools` | `extra/devtools 1:1.5.3-1` | — | No |
| `cmake` / `extra-cmake-modules` | `cachyos-extra-v3/cmake 4.5.1-1.1` / `extra/cmake 4.5.1-1`; `extra/extra-cmake-modules 6.33.0-1` | — | No |
| `docker` | `cachyos-extra-v3/docker 1:29.10.2-1.1` (extra 1:29.10.2-1) | — | No |
| `quickshell` key runtime deps | `qt6-base`, `qt6-declarative`, `qt6-svg`, `qt6-wayland`, `wayland`, `libpipewire`, `libxcb`, `mesa`, `libdrm`, `polkit`, `pam`, `cpptrace`, `jemalloc`, `libglvnd`, `hicolor-icon-theme`; makedeps include `cli11`, `cmake`, `ninja`, `qt6-shadertools`, `spirv-tools`, `vulkan-headers`, `wayland-protocols` | | |

`quickshell` package page (Arch API): `pkgver 0.3.2`, files include `usr/bin/qs`, `usr/bin/quickshell`. AUR RPC `info` for `quickshell` itself returned only `quickshell-git`; official `extra` already carries 0.3.2.

---

## 2. QML modules and headless/Wayland execution

### Installed QML modules (`/usr/lib/qt6/qml`, same tree under `/usr/lib64/qt6/qml`)

Key modules verified via `qmldir`:

- **QtQuick stack**: `QtQuick`, `QtQuick.Controls` (styles `Basic`, `Fusion`, `Material`, `Imagine`, `Universal`, `FluentWinUI3`, `Native`), `QtQuick.Layouts`, `QtQuick.Effects`, `QtQuick.Shapes`, `QtQuick.VectorImage`, `QtQuick.Window`, `QtQuick.Dialogs`, `QtQuick.Particles`, `QtQuick.Templates`, `QtQuick.Timeline`, `QtQuick.LocalStorage`, `QtQuick.Pdf`, `QtQuick.VirtualKeyboard`
- **Qt 6 / compat**: `QtQml` (`QtQml.Models`, `WorkerScript`, `XmlListModel`, `DesignSupport`), `QtTest`, `QtQuick3D`, `QtQuick3D.Effects`, `QtWebEngine`, `QtWebSockets`, `Qt5Compat.GraphicalEffects` (modern equivalent of `QtGraphicalEffects`; there is no top-level `QtGraphicalEffects` in Qt 6). `io.qt.*` modules do not exist here; `ls /usr/lib/qt6/qml` has no `io` directory (Qt 6.12 provides `Qt/labs/...` modules such as `Qt/labs/StyleKit`, `Qt/labs/settings`, `Qt/labs/platform`).
- **KDE QML modules** (`/usr/lib/qt6/qml/org/kde/...`): `org.kde.plasma.core`, `org.kde.plasma.components` (PlasmaComponents3, export 3.0), `org.kde.plasma.extras`, `org.kde.plasma.plasmoid`, `org.kde.plasma.plasma5support`, `org.kde.plasma.workspace.components`, `org.kde.plasma.networkmanagement`, `org.kde.plasma.private.*`, `org.kde.kirigami` (`controls`, `delegates`, `dialogs`, `forms`, `layouts`, `platform`, `primitives`, `templates`), `org.kde.ksvg`, `org.kde.layershell`, `org.kde.networkmanager`, `org.kde.notificationmanager`, `org.kde.kquickcontrolsaddons`, `org.kde.kquickcontrols`, `org.kde.kquickimageeditor`, `org.kde.config`, `org.kde.kitemmodels`, `org.kde.kwindowsystem`, `org.kde.kworkspace`, `org.kde.i18n`, `org.kde.ki18n`, `org.kde.kwin`, `org.kde.breeze`, `org.kde.desktop`, `org.kde.kquickcontrolsaddons`, `org.kde.kcmutils`, `org.kde.newstuff`, `org.kde.notification`, `org.kde.taskmanager`, `org.kde.quickcharts`, `org.kde.syntaxhighlighting`, `org.kde.sonnet`, etc.
- **Not present**: `org.kde.kstatusnotifieritem` QML module (KStatusNotifierItem is a C++/Python library, not QML); `QtGraphicalEffects` (use `Qt5Compat.GraphicalEffects`); `io.qt.*`.

All QML tests importing `org.kde.plasma.core`, `org.kde.plasma.components`, `org.kde.plasma.extras`, `org.kde.plasma.plasmoid`, `org.kde.kirigami`, `org.kde.ksvg` passed offscreen in `qmltestrunner` (`probes/qmltestrunner-plasma-imports.log`, exit 0).

### Offscreen/headless results (all passed)

- **qmltestrunner**: `QT_QPA_PLATFORM=offscreen /usr/lib/qt6/bin/qmltestrunner -input probes/tst_probe.qml` → `PASS` ×3, `EXIT=0` (`probes/qmltestrunner-offscreen.log`). JUnit XML output works: `-o probes/junit.xml,junitxml` exit 0, `<testsuite ... tests="3" failures="0" errors="0">`.
- **qml6 offscreen + grab**: `QT_QPA_PLATFORM=offscreen /usr/bin/qml6 probes/offscreen_grab.qml` (default and with `QSG_RHI_BACKEND=software`) → exit 0; `grabToImage().saveToFile()` wrote `probes/offscreen-qml.png` 240×140 RGB; PIL pixels confirmed expected colors `(30,58,95)` and `(243,156,18)`. `qml6 --verbose` prints `Qml Runtime 6.12.1` / loading messages.
- **PySide6 offscreen + grab**: `QT_QPA_PLATFORM=offscreen python3 probes/pyside_offscreen.py` → `PLATFORM offscreen`, `ERRORS []`, `GRAB True 260 160`, exit 0; PNG 260×160 RGB. Same with `QSG_RHI_BACKEND=software`.
- `qmltestrunner`/`qml6` do not need `xvfb-run`; **xvfb-run is not installed** (`NOBIN xvfb-run`, `NOBIN Xvfb`). `xorg-server-xvfb` (contains both per Arch file list) is available in repos.

### Real Wayland session test feasibility (verified feasible)

Session facts:
- `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:0`, `XDG_RUNTIME_DIR=/run/user/1000`, `XDG_SESSION_TYPE=wayland`, `XDG_CURRENT_DESKTOP=KDE`, `DESKTOP_SESSION=/usr/share/wayland-sessions/plasma.desktop`, `KDE_FULL_SESSION=true`, `KDE_SESSION_VERSION=6`.
- `loginctl show-session ...`: `Type=wayland`, `Desktop=KDE`, `State=active`; session started by `plasmalogin-helper ... startplasma-wayland`.
- KWin 6.8.4 Wayland: `kwin_wayland --version` → `kwin 6.8.4`; `qdbus6 org.kde.KWin /KWin supportInformation` → `Operation Mode: Wayland`, `Compositing Type: OpenGL ES`, `OpenGL vendor string: Intel`, one screen `eDP-1`, logical `1600x900` at `Scale: 1.2` (physical capture `1920x1080`).

Live tests:
- **PySide6 native Wayland**: `QT_QPA_PLATFORM=wayland python3 probes/pyside_wayland.py` → `PLATFORM wayland`, `ERRORS []`, `GRAB True 384 216 exposed True`, exit 0. Without `QT_QPA_PLATFORM`, Qt auto-selects `wayland`. `QT_QPA_PLATFORM=xcb` (XWayland) also works (`PLATFORM xcb`, `GRAB True 383 216 exposed True`). Logical 320×180 becomes 384×216 physical at DPR 1.2 (`QQuickWindow.grabWindow()` returns physical pixels).
- **qml6 native Wayland**: `timeout 12 /usr/bin/qml6 probes/wayland_grab.qml` → exit 0, `probes/wayland-qml6.png` 336×180 RGBA (window 280×150 at DPR 1.2). Logs: `probes/qml6-wayland.log`.
- **Kirigami ApplicationWindow**: works offscreen and live with `Kirigami.ApplicationWindow` + direct child content (`GRAB True 320 180` offscreen, `384 216` wayland; `probes/kirigami2-*.log`). Note: `page:` is not a property of Kirigami 6.33's `Kirigami.ApplicationWindow` (`Cannot assign to non-existent property "page"`; `org.kde.kirigami.controls.ApplicationWindow` exists as QML file).
- **PlasmaCore.Dialog**: via PySide6 `QQmlApplicationEngine` loading `probes/plasma_dialog_simple.qml`, both `QT_QPA_PLATFORM=offscreen` and live Wayland → `ROOTS [('QQuickWindow', True)]`, `VISIBLE True SIZE 328 188`, `GRAB True 328 188` (offscreen) and `GRAB True 394 226` (Wayland DPR 1.2), exit 0. (`probes/plasma-dialog-probe-*.log`). Caveat: standalone `qml6` with `PlasmaCore.Dialog` as root did not auto-exit in the probe (`EXIT=124`; no PNG), likely `qml6` runtime/timer handling; use PySide6 engine/`plasmawindowed` for Dialog testing. Also note `PlasmaCore.Dialog` default property is `mainItem` (a `QQuickItem*`); placing a `Timer` directly under `PlasmaCore.Dialog` causes `Cannot assign object of type "Timer" to property of type "QQuickItem*"`; wrap it inside `mainItem`.
- **GUI launch without blocking**: verified by `timeout`/background launch of PySide6, qml6, `plasmawindowed`; processes exit cleanly or are killed by `timeout`; no stray probe processes remain.
- **Screenshots**:
  - `spectacle -b -n -f -o probes/spectacle-live.png` → exit 0, `spectacle-live.log` empty, PNG 1920×1080 RGB, mean `[18.3, 23.8, 26.3]`, stddev `[22.6, 27.3, 28.5]` (non-black real desktop capture).
  - `org.freedesktop.portal.Screenshot` and `org.freedesktop.portal.ScreenCast` interfaces present on `org.freedesktop.portal.Desktop`; `org.freedesktop.impl.portal.desktop.kde` running (`xdg-desktop-portal-kde 6.8.4-1.1`).
  - `grim`, `slurp`, `wl-copy`, `wayshot`, `xdotool`, `ydotool`, `wtype` are not installed; `grim`/`slurp`/`wl-clipboard`/`wtype`/`ydotool`/`xdotool` are available in official/CachyOS repos. Clipboard testing can use Qt `QClipboard` in PySide6 without `wl-copy` (not explicitly tested here).

---

## 3. KDE Plasma 6 widget/applet feasibility

### Imports and structure

Verified imports in a minimal Plasma 6 applet and in offscreen QML tests:

```qml
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid          // PlasmoidItem
import org.kde.plasma.core as PlasmaCore // PlasmaCore.Types, PlasmaCore.Dialog
import org.kde.plasma.components as PlasmaComponents3 // Button, etc. (module org.kde.plasma.components export 3.0)
import org.kde.plasma.extras as PlasmaExtras // Heading, PlaceholderMessage, etc.
import org.kde.kirigami as Kirigami     // Theme, Units, Icon, etc.
import org.kde.ksvg as KSvg
```

Installed applets show the same pattern: `org.kde.plasma.systemmonitor/contents/ui/main.qml` imports `QtQuick`, `QtQuick.Layouts`, `QtQuick.Window`, `org.kde.plasma.core as PlasmaCore`, `org.kde.plasma.plasmoid`, `org.kde.kirigami as Kirigami`, `org.kde.ksysguard.sensors as Sensors`; `org.kde.kdeconnect/contents/ui/main.qml` imports `org.kde.config`, `org.kde.kdeconnect`, `org.kde.kquickcontrolsaddons`, `org.kde.plasma.core`, `org.kde.plasma.plasmoid`. `qmllint` on the minimal applet passed with exit 0.

### Plasma 6 metadata format and packaging

Installed system examples under `/usr/share/plasma/plasmoids/*/metadata.json` show Plasma 6 format:

```json
{
  "KPackageStructure": "Plasma/Applet",
  "KPlugin": {
    "Id": "org.example.probe",
    "Name": "Probe Applet",
    "Description": "Minimal Plasma 6 applet probe",
    "Version": "0.1.0",
    "License": "MIT",
    "Category": "System Information",
    "Icon": "network-wired",
    "Authors": [ { "Name": "Environment Probe" } ]
  },
  "X-Plasma-API-Minimum-Version": "6.0"
}
```

- Applet files: `metadata.json` + `contents/ui/main.qml` (default main script worked without `X-Plasma-MainScript`).
- Optional notification-area flags in `org.kde.kdeconnect/metadata.json`: `"X-Plasma-API": "declarativeappletscript"`, `"X-Plasma-MainScript": "ui/main.qml"`, `"X-Plasma-NotificationArea": "true"`, `"X-Plasma-NotificationAreaCategory": "Hardware"`. A panel-resident port-list widget should be a normal Plasma applet with compact/full representations; notification-area flags are only needed if it should also live inside the system tray.
- `kpackagetool6 --list-types` lists `Plasma/Applet` → `plasma/plasmoids/`. `kpackagetool6 --type Plasma/Applet --install probes/plasmoid-src` with `XDG_DATA_HOME=/tmp/...` installed to `/tmp/.../xdg/data/plasma/plasmoids/org.example.probe/` (exit 0); `kpackagetool6 --type Plasma/Applet --show org.example.probe` worked. `-g/--global` is for system-wide installs (`/usr/share/plasma/plasmoids`, suitable for packages); without `-g`, applets install to `~/.local/share/plasma/plasmoids/` (currently absent on this host). `--upgrade <path>` updates in place.

### Headless/live testing of a plasmoid

- `plasmawindowed --smoke-test <applet-id>` is a real smoke test:
  - `QT_QPA_PLATFORM=offscreen plasmawindowed --smoke-test org.kde.plasma.systemmonitor.net` → `EXIT=0` (empty log).
  - Custom `org.example.probe` → `EXIT=0` (`probes/plasmawindowed-good-smoke.log` empty).
  - Deliberately broken `org.example.badprobe` (undefined symbol in `main.qml`) → `EXIT=1` (`probes/plasmawindowed-bad-smoke.log` empty), so QML load failure is reflected in exit status. (The broken applet only fails at actual QML instantiation; package install itself still succeeds.)
- Live `XDG_DATA_HOME=... timeout 4 plasmawindowed org.example.probe` → stayed open (`EXIT=124` because timeout), empty error log. Live capture while running with `spectacle -b -n -f -o probes/plasmoid-live-screen.png` gave 1920×1080 PNG; cropped center `probes/plasmoid-live-crop.png` and `tesseract` OCR read `Probe Applet` from the rendered window. So `plasmawindowed` + `spectacle` + PIL/tesseract is a working visual verification path.
- `plasmawindowed --help` also offers `--statusnotifier` and `--p/-p shell-plugin`; `plasmawindowed --smoke-test` is the useful CI check.
- `plasmoidviewer` is not installed; `plasma-sdk 6.8.4-1.1` is available in `cachyos-extra-v3` (or `extra 6.8.4-1`) and Arch's file list confirms it provides `/usr/bin/plasmoidviewer`. `plasma-apply-*` binaries are theme/wallpaper switchers, not applet testers.

### Separate window and Python backend from a Plasma widget

- **Separate window**: `PlasmaCore.Dialog` is exported by `org.kde.plasma.core` as QML type `PlasmaQuick::Dialog` (inherits `QQuickWindow`, default property `mainItem`, exports `org.kde.plasma.core/Dialog 2.0`…`2.14`, `WindowType` values include `Normal`, `Dock`, `DialogWindow`, `PopupMenu`, `Tooltip`, `Notification`, `AppletPopup`, properties `mainItem`, `visualParent`, `location`, `type`, `hideOnWindowDeactivate`, etc.). Verified working as a separate visible window both offscreen and live Wayland via PySide6 `QQmlApplicationEngine` (section 2). Standard QtQuick `Window` and `Kirigami.ApplicationWindow` also work. For a plasmoid, `PlasmaCore.Dialog` gives Plasma-managed window behavior/location; a plain `Window` is the fallback.
- **Python backend**: `org.kde.plasma.plasma5support` QML module + `/usr/lib/qt6/plugins/plasma5support/dataengine/plasma_engine_executable.so` are installed (`plasma5support 6.8.4-1.1`). Offscreen `qmltestrunner` test `probes/tst_exec_datasource.qml`:
  - `Plasma5Support.DataSource { engine: "executable"; connectedSources: ["sh -c 'echo probe_ok; echo err_line >&2'"] }`
  - Result: `DS_DATA {"objectName":"","sh -c 'echo probe_ok; echo err_line >&2'":{"exit code":0,"exit status":0,"stderr":"err_line\n","stdout":"probe_ok\n"}}`; test passed exit 0 (`probes/qmltestrunner-exec-datasource.log`).
  - So QML can run `/usr/bin/python3 /usr/lib/cachy-ports/backend.py --json` (or `ss`/`ip` directly) via the executable data engine and receive stdout/exit code as data. One-shot per connected source; poll by reconnecting on a QML `Timer` or use a helper process/daemon (DBus/QLocalSocket). A compiled C++ QML plugin is possible but requires `cmake` + `extra-cmake-modules` (not installed, available in repos), so pure QML + executable helper is lower friction.

### Standalone PySide6/Qt Quick tray app comparison (verified facts)

- **QSystemTrayIcon**: `PySide6.QtWidgets.QSystemTrayIcon` works on the live Plasma Wayland session:
  - `isSystemTrayAvailable()` → `True`, `supportsMessages()` → `True`; after `icon.show()`, `org.kde.StatusNotifierWatcher` registered a new `:1.522/StatusNotifierItem` entry (`probes/tray-clean.log`). Offscreen platform reports `trayAvailable False`.
  - Under Wayland, `icon.geometry()` returned `QRect(0, 0, 0, 0)` (`probes/tray-wayland.log`), so don't rely on it to anchor a Wayland popup.
- **KStatusNotifierItem Python binding** (`import KStatusNotifierItem`, installed by `kstatusnotifieritem 6.33.0-1.1`; `pyside6` optional dep installed):
  - Constructor: `KStatusNotifierItem(id, parent=..., iconName=..., title=...)`; has `setStatus`, `setCategory`, `setContextMenu`, `addAction`, `showMessage`, `setIconByName`/`setIconByPixmap`, `activateRequested`, `secondaryActivateRequested`, `contextMenu`, `scrollRequested`, `quitRequested`, etc.
  - Probe registered `:1.531/StatusNotifierItem`; DBus `org.kde.StatusNotifierItem.Activate(0,0)` call returned rc 0 and emitted `activateRequested(True, QPoint(0, 0))` (`probes/ksni-activate.log`). Good for tray click handling; `setContextMenu(QMenu)` uses native DBusMenu/Plasma tray menu anchoring (API present; not visually exercised in this probe).
- **PySide6 Qt Quick app**: `PySide6.QtQml.QQmlApplicationEngine`, `PySide6.QtQuick.QQuickView`/`QQuickWindow` verified offscreen and live Wayland; `PySide6.QtQuickTest` exposes `QUICK_TEST_MAIN` (Python QML test runner possible), and `QtDBus` imports.
- **Comparison**:

| Aspect | Plasma 6 applet | Standalone PySide6 + SNI tray |
|---|---|---|
| Panel/bar integration | Native panel widget; compact + popup; Plasma handles popup anchoring/theme/lifecycle | Lives in system tray only; no panel compact widget; click handling via SNI `activateRequested` verified; custom popup anchoring on Wayland needs care/PlasmaCore.Dialog/QMenu |
| Backend | Pure QML + `Plasma5Support.DataSource` executable helper, or daemon/DBus; no C++ needed | Python directly (subprocess/`ss`/`ip`); simplest logic and tests |
| Dependencies | Already installed: `libplasma`, `plasma5support`, `kirigami`, `python`, `iproute2` | Already installed: `pyside6`, `kstatusnotifieritem`, `python`, `iproute2`; `qt6-wayland` package not required now because QtWayland client works from `qt6-base` |
| Portability | KDE Plasma only (plus `plasmawindowed` dev host) | Plasma, X11/XWayland, Hyprland/Quickshell if SNI tray host exists; `QSystemTrayIcon`/KSNI tested only on Plasma here |
| Full-window app | Needs separate window (`PlasmaCore.Dialog`/`Window`) or separate executable | Natural (`QQmlApplicationEngine`/`QQuickView`); full-window works now |

---

## 4. Quickshell viability on KDE KWin 6.8.4

- **Availability**: not installed. Official `quickshell 0.3.2-1.1` in `cachyos-extra-v3` / `0.3.2-1` in `extra` (`/usr/bin/qs`, `/usr/bin/quickshell`); AUR `quickshell-git 0.3.0.r0.g59e9c47-1` plus various forks. `noctalia 5.8.0-1.1` (extra/CachyOS) and `noctalia-qs 0.0.12-2` (cachyos, conflicts `quickshell`/`quickshell-git`) are also not installed.
- **Dependencies**: runtime `cpptrace`, `jemalloc`, `libpipewire`, `libxcb`, `libdrm`, `mesa`, `libglvnd` (`libEGL`, `libOpenGL`), `pam`, `polkit`, `qt6-base`, `qt6-declarative`, `qt6-svg`, **`qt6-wayland`**, `wayland`, `hicolor-icon-theme`. `qt6-wayland` is not installed as a package (Arch's `qt6-wayland` package holds QtWayland QML modules/headers; CachyOS `qt6-base 6.12.1-2.1` already owns `libQt6WaylandClient.so` and `libqwayland.so`), so installing Quickshell would pull `qt6-wayland`. Build deps include `cli11`, `cmake`, `ninja`, `qt6-shadertools`, `spirv-tools`, `vulkan-headers`, `wayland-protocols`.
- **KWin protocol support (actual `wayland-info` on this session)**:
  - Present: `zwlr_layer_shell_v1` v5, `org_kde_plasma_shell` v8, `org_kde_plasma_window_management` v21, `org_kde_plasma_virtual_desktop_management` v4, `ext_data_control_manager_v1` v1, `org_kde_kwin_fake_input`, `zkde_screencast_unstable_v1`, `ext_background_effect_manager_v1`, `wp_pointer_warp_v1`, `wp_fractional_scale_manager_v1`, `xdg_wm_base`, `xdg_wm_dialog_v1`, `zwp_text_input_manager_v2/v3`, `wl_seat`, etc.
  - Not present in the protocol list: `ext_session_lock_v1`, `zwp_virtual_keyboard_manager_v1`, `zwlr_screencopy_manager_v1` (KWin uses `zkde_screencast_unstable_v1`/portal for screencast; screenshot via portal/spectacle works).
- **Known limitations on KWin** (from upstream docs/search, not runtime-tested because not installed):
  - Noctalia docs v5 KDE page: layer-shell bars/panels, dock, launcher, control center work; system tray works via Plasma StatusNotifier path; workspaces work via Plasma virtual desktops; taskbar/dock window tracking works only via a KWin script (degraded vs wlroots protocol); clipboard history and clipboard auto-paste are usually unavailable/degraded because stock KWin lacks some wlroots-style protocols (note: `ext_data_control_manager_v1` is present here, so some clipboard support may work, but upstream rates it degraded).
  - qylock README: Quickshell lockscreen is not supported on Plasma because KWin lacks `ext-session-lock-v1` (matches local `wayland-info`).
  - Hyprland-specific Quickshell APIs (`Quickshell.Hyprland`, Hyprland focus grab, Hyprland IPC/workspaces) do not apply on KWin; focus/keyboard/global shortcut behavior must be ported to KWin D-Bus/`KGlobalAccel`/KWin script equivalents.
  - Quickshell is a full shell toolkit; on KDE it runs alongside Plasma as a separate layer-shell shell/bar (or replaces the Plasma panel). For a single bar plugin, a native Plasma applet integrates without a second shell process.
- **Verdict**: Quickshell on KWin 6.8.4 is viable for layer-shell panels/windows (protocol present, package available) but requires installing `quickshell` + `qt6-wayland`, has degraded KWin integration for Hyprland-centric features, and is not needed for KDE-default parity. A port is reasonable as an optional target, ideally reusing the same JSON backend CLI and QML view components; test on Hyprland or after installing Quickshell (cannot be runtime-verified today without installing).

---

## 5. PE/UI verification options on this machine

| Capability | Status |
|---|---|
| Live graphical session | Active Plasma Wayland: `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:0` (XWayland), `XDG_SESSION_TYPE=wayland`, `loginctl` `Type=wayland`, `Desktop=KDE`, KWin 6.8.4 Wayland, `eDP-1` 1600×900 logical @ scale 1.2 (1920×1080 physical) |
| Non-blocking GUI launch | Works with background/`timeout`; PySide6, `qml6`, `plasmawindowed`, and `PlasmaCore.Dialog` windows were opened and cleaned up |
| QML test runner | `/usr/lib/qt6/bin/qmltestrunner` offscreen works; JUnit XML output works; `qmllint` works (both not in `$PATH`) |
| Window self-capture | `QQuickWindow.grabWindow()` / `grabToImage().saveToFile()` work offscreen and live Wayland (images in physical pixels; DPR 1.2 gives 384×216 for 320×180) |
| Desktop screenshot | `spectacle -b -n -f -o out.png` works live Wayland: exit 0, 1920×1080 RGB PNG non-black; `org.kde.Spectacle` DBus activatable; portal Screenshot/ScreenCast present |
| Image/OCR analysis | PIL 13.0.0 and numpy 2.5.5 import; `tesseract` installed (OCR read `Probe Applet` from a cropped live plasmoid capture); `ffmpeg` n 9.1 installed; ImageMagick `convert`/`compare` not installed |
| Input automation | `xdotool`, `ydotool`, `wtype` not installed (available in repos: xdotool `4.20260303.1-1`, ydotool `1.0.4-3.1`, wtype `0.4-2.2`); `/dev/input` exists; `org_kde_kwin_fake_input` protocol present; `wtype`/`ydotool` may need setup/permissions (not tested) |
| Clipboard tools | `wl-copy`/`wl-paste` not installed (`wl-clipboard 1:2.3.0-1.1` available); PySide6 `QClipboard`/`QtDBus` importable (Qt clipboard not explicitly tested) |
| Headless servers | `QT_QPA_PLATFORM=offscreen` works; `minimal`/`vnc` platform plugins exist under `/usr/lib/qt6/plugins/platforms/`; `Xvfb`/`xvfb-run` not installed but in `xorg-server-xvfb` repo package; `dbus-run-session` installed for isolated D-Bus |
| Python test | stdlib `unittest` works; `pytest` not installed (available `python-pytest 1:9.2.0-1`); `pip` absent; `uv` present |
| Docker | CLI not installed (available `docker 1:29.10.2-1.1`) |

---

## 6. CachyOS packaging expectations

- **Tooling present**: `makepkg (pacman) 7.1.0`, `updpkgsums`, `base-devel 1-2` meta and all its declared deps (gcc 16.2.1, make 4.4.1, git 2.56.1, binutils, fakeroot, pkgconf, patch, autoconf/automake/libtool, debugedit, sudo, etc.), `paru 2.2.1-1`, `yay 13.1.0-2`, `pacman-contrib 1.13.1-1.2` (`checkupdates`, `paccache`).
- **Tooling absent but available in repos**: `namcap` (`extra/namcap 3.6.0-3`), `devtools` (`extra/devtools 1:1.5.3-1`; provides `pkgctl`/`extra-x86_64-build`/`makechrootpkg`; `/usr/bin/extra-x86_64-build` currently missing), `cmake` (`cachyos-extra-v3 4.5.1-1.1` / `extra 4.5.1-1`), `extra-cmake-modules` (`extra 6.33.0-1`).
- **Repo layout**: `/etc/pacman.conf` orders CachyOS v3 repos (`cachyos-v3`, `cachyos-extra-v3`, `cachyos-core-v3`), then `cachyos`, then Arch `core`, `extra`, `multilib`. CachyOS uses x86_64-v3 optimized rebuilds of Arch packages (e.g. `qt6-base 6.12.1-2.1` in `cachyos-extra-v3` vs `6.12.1-2` in `extra`; `quickshell 0.3.2-1.1` vs `0.3.2-1`). Local `makepkg` packages target the local system; CachyOS repo packages typically carry `.1` pkgrel rebuilds for v3. Mirrorlists have `.pacnew` files (do not overwrite configs as part of app packaging).
- **PKGBUILD / licensing expectations**:
  - Both upstream plugins are MIT: set `license=('MIT')`; install the upstream MIT copyright/permission text under `/usr/share/licenses/$pkgname/LICENSE` (`licenses 20240728-1` installed), preserve SPDX/copyright headers in copied QML/Python files, and state modifications. Do not imply endorsement by upstream authors.
  - Pin sources: immutable release tarball or `git+https://.../repo.git#tag=vX.Y.Z`; `sha256sums` (use `updpkgsums`); no floating branch. Use `pkgver`/`pkgrel`, `arch=('any')` for pure QML/Python data packages (or x86_64 if compiled), explicit `depends`/`makedepends`/`checkdepends`, and run tests in `check()`.
  - **Install to `/usr`**: applet `/usr/share/plasma/plasmoids/<id>/`; shared QML module (optional) `/usr/lib/qt6/qml/<org>/<module>/`; Python backend `/usr/lib/cachy-ports/` or `/usr/share/cachy-ports/`; binaries `/usr/bin/cachy-ports` (and helper if any); desktop file `/usr/share/applications/`; icons `/usr/share/icons/hicolor/...`; licenses under `/usr/share/licenses/`. Do **not** ship files in `/home` or `/etc`; Plasma manages `~/.config/plasma-org.kde.plasma.desktop-appletsrc` (already exists, 6009 bytes).
  - **User/dev install**: `kpackagetool6 --type Plasma/Applet --install <dir>` / `--upgrade <dir>` writes to `~/.local/share/plasma/plasmoids/<id>/`; use temp `XDG_DATA_HOME`/`XDG_CONFIG_HOME`/`XDG_CACHE_HOME`/`XDG_STATE_HOME` for isolated tests (as done here; no `~/.local/share/plasma/plasmoids` exists yet).
  - **Runtime dependency notes**: applet needs `libplasma`, `plasma5support`, `kirigami`, `python`, `iproute2` (and `plasma-workspace` is installed as the shell; QML modules `org.kde.plasma.core/components/extras/plasmoid` come from `libplasma`); full-window app needs `pyside6`, `qt6-declarative`, `kirigami`, `python`, `iproute2`; SNI tray code needs `kstatusnotifieritem` (optional dep `pyside6` already installed). `pyside6` is currently installed only because `usd` requires it—declare it explicitly.
  - Avoid vendoring PySide6; no `pip install` at build time. `pyside6-tools` not required. A C++ QML plugin would add `cmake`/`extra-cmake-modules` build deps, avoidable with pure QML + helper.

---

## 7. Recommended target architecture

### Firm recommendation

For exact KDE-default parity on CachyOS, build **one shared core and two KDE-native frontends**:

1. **`cachy-ports-core` / shared code (no toolkit dependency in backend)**
   - `backend.py` using stdlib `subprocess` only (`ss -H -tulpn`, `ip -j addr`, `ip -j link`, etc.) with `--json` snapshot mode and action subcommands as needed. Parsing/state stays in Python; UI consumes JSON.
   - Shared pure-QML components (visual parity with the Omarchy plugins: port rows, protocol/state badges, address/process columns, compact summary, keyboard handling, theme tokens) installed once as a QML module under `/usr/lib/qt6/qml/org/<vendor>/ports/` with a `qmldir` (no compiled plugin) and imported by both frontends. Preserve MIT headers and attribution.
   - Why: avoids duplicating logic between applet and standalone window; PySide6 and QtQuick are already installed; `Plasma5Support.DataSource` executable engine verified to pass JSON stdout into QML.

2. **`cachy-ports` full-window app (standalone PySide6 + Qt Quick)**
   - `PySide6.QtQml.QQmlApplicationEngine` or `QQuickView` (both verified) hosting the shared full-window QML view; Python imports `backend.py` directly (no subprocess overhead for snapshot/actions); `.desktop` entry with `Exec=cachy-ports` and appropriate `Categories`/`Keywords`; optional CLI flags (e.g. `--json`, `--demo`) for tests.
   - Supports KDE Plasma Wayland (primary, verified), XWayland and other Wayland compositors; can also serve Hyprland/Quickshell users as the full-window app without Quickshell.
   - Optionally expose a SNI tray icon via `KStatusNotifierItem` (`kstatusnotifieritem` + PySide6 binding installed; activation signal verified) for quick reopen/quit. Keep tray `QMenu` actions simple; for the custom popup list itself, prefer the native Plasma applet below.

3. **`plasma6-applets-cachy-ports` native KDE Plasma 6 applet (bar/tray port-list popup)**
   - `metadata.json` (`KPackageStructure: "Plasma/Applet"`, `KPlugin.Id`, `Name`, `Description`, `Version`, `License: "MIT"`, `Category`, `Icon`, `Authors`, `X-Plasma-API-Minimum-Version: "6.0"`); `contents/ui/main.qml` using `PlasmoidItem` with compact representation (panel icon/count) and popup/full representation rendering the shared port list.
   - Backend: `Plasma5Support.DataSource { engine: "executable"; connectedSources: ["/usr/bin/python3 /usr/lib/cachy-ports/backend.py --json"] }` triggered on open/refresh (`Timer`/`PlasmaCore.DataSource` reconnect; verified data shape `data[source].stdout`/`exit code`). If a persistent event stream is needed, add a small PySide6 `QtDBus` or local-socket service; for a port list, periodic `ss` snapshots are sufficient.
   - Use `PlasmaCore.Dialog` only if a separate Plasma-styled window is needed beyond the applet's native popup; it was verified working offscreen and live Wayland. A button/action can launch the full-window app via `DataSource`/`Qt.openUrlExternally("cachy-ports")` or DBus activation if both are installed.
   - Install to `/usr/share/plasma/plasmoids/<id>/` in the package; during development use `kpackagetool6 --type Plasma/Applet --install` with isolated `XDG_*` dirs.

### Why this over the alternatives

| Option | Pros | Cons | Verdict |
|---|---|---|---|
| **Plasma applet + standalone PySide6 full-window (recommended)** | Native panel widget/popup anchoring, Plasma theme/Breeze/Kirigami integration; shared backend/QML; everything required is installed and verified; applet can be tested headlessly with `plasmawindowed --smoke-test` and live with `spectacle` | Two frontends/two packages (or split package); applet backend uses executable helper polling; full-window app is separate process | **Primary** |
| Standalone PySide6 full-window + KStatusNotifierItem/QSystemTrayIcon only | Single app; simplest; PySide6 6.12.1 + KSNI binding installed; SNI activation verified; portable to Hyprland/Quickshell if SNI tray host exists | Not a panel widget; lives in system tray; `QSystemTrayIcon.geometry()` is zero on Wayland, custom popup positioning is constrained; no compact panel representation configured by Plasma | Good fallback/secondary or if non-KDE parity is equally weighted |
| Pure QML Plasma applet (no Python; call `ss` in QML) | Zero Python runtime; exec DataSource works; one package | Parsing `ss`/`ip`/JSON, actions, tests duplicated/clunkier in JS; full-window app still needed; harder exact parity for complex logic | Acceptable only for tiny read-only port list; use shared Python helper |
| Quickshell port on KWin | Reuses upstream QML with minimal changes; layer-shell (`zwlr_layer_shell_v1` v5) works on KWin 6.8.4; official `quickshell 0.3.2` available; shared backend via `Quickshell.Io.Process` | Not installed; pulls `qt6-wayland`; runs as second shell/bar alongside plasmashell or replaces Plasma panel; Hyprland APIs/focus grab/global shortcuts degraded on KWin; no `ext-session-lock-v1`; taskbar needs KWin script; upstream rates clipboard/klipper behavior degraded | Optional third wrapper for Hyprland/Quickshell users; not KDE-default foundation |
| PyQt6 instead of PySide6 | Available (`python-pyqt6 6.12.1-2`, `python-pyqt6-webengine 6.140.1-1`) | Not installed; PySide6 already installed with QML modules and KStatusNotifierItem Python binding; no functional gain | Skip unless a specific PyQt-only dependency appears |
| C++ QML plugin for Plasma widget | Native performance/persistence | `cmake` + `extra-cmake-modules` not installed; more build/packaging surface; not needed because `Plasma5Support.DataSource` executable + Python CLI is verified | Avoid initially |

### Verification strategy (grounded in verified commands)

1. **Static checks**
   - `/usr/lib/qt6/bin/qmllint <all .qml>` (add `-I` if shared pure-QML module path needed); `python3 -m py_compile`/`unittest` for backend; optionally `ruff`/`pytest` only after installing `python-pytest` (`extra 1:9.2.0-1`; not installed now).
2. **Headless QML/UI tests (CI-safe)**
   - `QT_QPA_PLATFORM=offscreen /usr/lib/qt6/bin/qmltestrunner -input tests/qml -o evidence/qml-junit.xml,junitxml` (QtTest; passes offscreen today; JUnit XML verified).
   - Headless visual checks: `QT_QPA_PLATFORM=offscreen /usr/bin/qml6 render_probe.qml` with `grabToImage().saveToFile()` or PySide6 `QQuickView.grabWindow()` offscreen; compare pixels with PIL/numpy (scale is 1.0 offscreen). Test backend parsing against recorded `ss`/`ip` fixtures and against live `ss -H -tulpn` (note process names for other users require privileges; `sudo -n true` currently fails with password required, so design non-root fallback/optional elevation).
   - Avoid relying on `qml6` standalone with `PlasmaCore.Dialog` root for auto-exit; test Dialog via PySide6 engine or `plasmawindowed`.
3. **Plasma applet checks**
   - Install into temp XDG dirs: `XDG_DATA_HOME=... XDG_CONFIG_HOME=... XDG_CACHE_HOME=... kpackagetool6 --type Plasma/Applet --install <pkgdir>`; verify `kpackagetool6 --show <id>`.
   - `QT_QPA_PLATFORM=offscreen plasmawindowed --smoke-test <id>` must exit 0 (broken QML exits 1).
   - Live visual check: launch `plasmawindowed <id>` in background, capture with `spectacle -b -n -f -o shot.png` (exit 0, 1920×1080 verified), crop/compare with PIL/numpy or OCR with `tesseract`; terminate process (timeout/kill). `plasmoidviewer` is optional via installing `plasma-sdk`; `xvfb-run` optional via `xorg-server-xvfb` (neither installed).
4. **Full-window and tray checks**
   - Live Wayland smoke run with `timeout`/background; capture own window via `QQuickWindow.grabWindow()` (works live Wayland, returns physical pixels: account for `devicePixelRatio` 1.2 on this host—logical 320×180 → 384×216) and/or `spectacle`.
   - Tray checks: verify SNI registration and `org.kde.StatusNotifierItem.Activate` → `activateRequested` with the KStatusNotifierItem binding (probe logs confirm); verify `QSystemTrayIcon.isSystemTrayAvailable()` on live Plasma.
   - Use `dbus-run-session` for isolated D-Bus tests; avoid changing real Plasma applet config in tests (use temp `XDG_*` dirs).
5. **Compatibility matrix**
   - Primary: Plasma 6.8.4 Wayland (live session tested); secondary: XWayland/`QT_QPA_PLATFORM=xcb` (tested); offscreen CI (tested).
   - Hyprland/Quickshell: keep backend CLI + QML components portable; add a thin Quickshell wrapper only after installing `quickshell 0.3.2` + `qt6-wayland` (currently unavailable in this no-install assessment); expect KWin limitations listed in section 4, and validate on Hyprland or a test session before claiming parity.
6. **Evidence hygiene**
   - Save test logs/JUnit XML/PNG captures under the project's versioned evidence directory per project policy; do not commit secrets/personal data; keep probe artifacts out of repo root. Current assessment commands/probes are in this report and `/tmp/opencode/research/analysis/probes/`.

### Key risks / caveats

- `ss -p` as non-root shows process info only for the user's own processes (sample output shows `chrome` names, root-owned services unnamed); no passwordless sudo is configured (`sudo -n true` → password required). Handle missing process names gracefully or offer optional privileged helper.
- Quickshell KWin behavior is based on package metadata, KWin protocol advertisement, and upstream docs, not a live Quickshell run (not installed; assessment forbade installing).
- `pyside6` is installed only as a dependency of `usd`; packaging must declare it explicitly.
- `qt6-wayland` package is absent, though Qt's Wayland client platform plugin works from `qt6-base 6.12.1-2.1`; installing `quickshell` would add `qt6-wayland`.
- Wayland scale is 1.2 (1600×900 logical / 1920×1080 physical); pixel assertions must account for `devicePixelRatio` or normalize via logical-size rendering offscreen.
- No `org.kde.kstatusnotifieritem` QML module; use `KStatusNotifierItem` from Python/C++ or `QSystemTrayIcon` in PySide6; for a native Plasma panel applet use `PlasmoidItem` + `org.kde.plasma.core/components/extras`.
- `plasma-workspace-dev`, `plasma-framework`, `python-pyside6`, `qml6` are not package names in this CachyOS/Plasma 6 setup; use `plasma-workspace`/`libplasma` headers, `pyside6`, and `qt6-declarative` (`/usr/bin/qml6`, `/usr/lib/qt6/bin/qmltestrunner`).

---

### Probe artifact index (`/tmp/opencode/research/analysis/probes/`)

- Offscreen/headless: `tst_probe.qml`, `qmltestrunner-offscreen.log`, `junit.xml`; `offscreen_grab.qml`, `offscreen-qml.png`; `pyside_offscreen.py`, `pyside-offscreen.log`, `pyside-offscreen.png`
- Live Wayland: `pyside_wayland.py`, `pyside-wayland.log`, `pyside-wayland.png`, `pyside-xcb.log`; `wayland_grab.qml`, `qml6-wayland.log`, `wayland-qml6.png`; `spectacle-live.png`
- Plasma applet: `plasmoid-src/`, `plasmoid-bad/`, `kpackagetool-install.log`, `plasmawindowed-good-smoke.log`, `plasmawindowed-bad-smoke.log` (live desktop screenshots were omitted for privacy)
- Plasma modules/Dialog/DataSource: `tst_plasma_imports.qml`, `qmltestrunner-plasma-imports.log`; `plasma_dialog_probe.py`, `plasma-dialog-probe-*.log`, `plasma-dialog-*.png`; `tst_exec_datasource.qml`, `qmltestrunner-exec-datasource.log`; `kirigami_probe2.py`, `kirigami2-*.log`, `kirigami-*.png`
- SNI/tray: `tray_clean.py`/`tray-clean.log`, `tray-wayland.log`, `tray-watcher.log`; `ksni_activate.py`/`ksni-activate.log`, `ksni-probe.log`
