# NOTICE

`cachy-ports` started as a CachyOS KDE Plasma 6 / Wayland port of two Omarchy
Shell plugins and evolved in `v0.5.0` (`docs/decisions/ADR-005-kde-first-suite.md`)
into a native KDE-first Rust + Qt6 QML network and port management suite.

## Vendored upstream sources (pinned)

| Component | Upstream | Commit | Version | License |
|---|---|---|---|---|
| Port Doctor | `Kb2uka/omarchy-port-doctor` | `baa13451bfc27d59e8c831c217852279a20901aa` | 0.2.0 | MIT |
| Ports | `RohitKaushal7/omarchy-ports` | `0a6e7c5da15a8915f43be47b6497ae5c3387decf` | 0.2.1 | MIT |
| Omarchy shell compat | `basecamp/omarchy` (`shell/` subset) | `b7e2b6069b5c3aba1d474ce1a6b86db57fb2612e` | — | MIT |

The pinned copies live under `vendor/` byte-for-byte as fetched and are
checksummed in `vendor/SHA256SUMS` (`scripts/verify-upstream` verifies them
before packaging).

## License texts

- `vendor/upstream/omarchy-port-doctor/LICENSE`
- `vendor/upstream/omarchy-ports/LICENSE`
- `vendor/omarchy-shell-compat/LICENSE`
- `LICENSE` (this project's MIT license)

## Changes from upstream

- **Native Rust backend, D-Bus & KRunner daemon (`backend/src/`):** replaces
  upstream Python backends (`bin/ports.py`, `port_doctor/`), CLI and helper
  wrapper with one multi-call Rust binary (`cachy-ports` / `cachy-ports-helper`)
  using `libc`, `serde`, `serde_json`, `ureq` (`rustls` + `platform-verifier`),
  and `zbus 5` (tokio-free). Uses Linux `NETLINK_SOCK_DIAG`, `NETLINK_ROUTE`,
  `getifaddrs`, inode-filtered `/proc` + `/proc/<pid>/cgroup` systemd unit
  attribution, `pidfd` syscalls, non-blocking `poll()` LAN probing, direct
  Unix-socket HTTP/1.1 for Docker/Podman/Distrobox and Tailscale LocalAPI,
  pluggable `NetworkSource` providers (UniFi, Tailscale, Pi-hole, AdGuard Home,
  OpenWrt/OPNsense/MikroTik), user `rules.json`, optional read-only firewall
  checks, `org.cachy.Ports1` + `org.kde.krunner1` D-Bus services, and developer
  CLI commands (`ls`, `who`, `free`, `watch`, `rules`, `completions`).
- **Native Qt6 C++ QML bridge (`src/qml_plugin/`):** provides
  `org.cachy.ports.bridge 1.0` (`CachyNativeProcess` over `QProcess` and async
  `CachyDbusClient` over `QtDBus`), retiring the deprecated `plasma5support`
  dependency and eliminating shell execution from the Plasma applet.
- **Ports applet (`src/ports/package/`):** keeps upstream `lib/ScanQueue.qml`
  and `lib/dockerHost.js` byte-for-byte; replaces Quickshell seams with
  `PlasmoidItem` + virtualized `ListView` `CachyPopup`, quick scope filters,
  inline detail drawer, systemd user unit stop, `Follow Plasma` theme option,
  and Port Doctor launch bridge. Right click passes through to Plasma's native
  applet context menu (`Refresh` + `Open Port Doctor`); middle click rescans.
- **Port Doctor host & QML (`src/cachy_port_doctor/`):** PySide6 + QtQuick host
  with `KStatusNotifierItem` tray, `QLocalServer` single-instance activation
  (`--page` / `--search`), live `HostConfig` settings, virtualized `ListView`
  tables, column sorting, JSON/CSV export, Topology Device Inspector + `NEW`
  badges, inline process/container/unit actions, scan history diffs, and
  optional KDE desktop notifications (`org.freedesktop.Notifications`).
- **Compat QML (`src/qml/qs/`):** adapted Omarchy subset supporting both pinned
  Omarchy dark tokens (`themeMode: "omarchy"`) and reactive KDE Plasma colors
  (`themeMode: "plasma"` via `Kirigami.Theme`).
