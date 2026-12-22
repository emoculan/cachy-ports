# Port Doctor — Deep Technical Analysis and CachyOS / KDE Plasma 6 Port Assessment

- **Repository analyzed:** `/tmp/opencode/research/omarchy-port-doctor`
- **Revision:** `baa13451bfc27d59e8c831c217852279a20901aa` (`main`, shallow single-commit checkout; commit subject: `fix: require private UniFi credential files (#4)`)
- **Plugin identity/version:** `kb2uka.port-doctor`, `0.2.0`, author `KB2UKA`, MIT (`manifest.json:3-8`, `LICENSE:1-21`, `port_doctor/__init__.py:3`)
- **Analysis date:** 2026-12-18
- **Citation convention:** all `path:line` references are relative to the repository root above.
- **Scope/method:** every tracked text file was read (48 tracked files total); no source file was modified. Python tests were run; the native QML UI harness was inspected statically because its Omarchy/Quickshell host dependencies are absent from this analysis machine.

## 0. Executive summary

- Port Doctor is an on-demand Omarchy bar widget: a Quickshell/QML front end over a Python standard-library scanner. The Python layer is host-independent and passes its entire test suite: **126 tests, 2.447 s, OK** on Python 3.14.10.
- The plugin is read-only and privacy-oriented: targets come from local interfaces, only RFC1918/CGNAT/link-local IPv4 is touched, probes are bare TCP connects, names come from PTR/mDNS, no results are persisted, and optional UniFi access uses a private mode-0600 credential file plus read-only HTTPS.
- Only two QML files depend on Omarchy Shell APIs: `Panel.qml` (deeply: `Panel`, `BarIconButton`, `FloatingWindow`, `setting()`, `Style`, `bar`, `opened/open/close/toggle`, Quickshell `Process`/`StdioCollector`) and `AppView.qml` (one `qs.Commons` import and one `Style.font.family` default). All presentational views, tables, cards, map, and palette use only `QtQuick`, `QtQuick.Controls`, and `Palette.js`.
- The backend files (`port_doctor/*.py`, `port-doctor.py`) are portable as-is to CachyOS/Plasma 6, subject to Linux/procfs/sysfs, `/usr/bin/ip`, and `/usr/bin/python3` (3.11+) availability. The QML views are mostly reusable near-verbatim; the shell host layer, settings, window/icon wrapper, process runner, and Nerd Font provisioning must be replaced/shimmed.
- There are several confirmed parity defects/dead areas independent of the port: incorrect Nerd Font codepoints (for example the NAS icon uses `md-keyboard_backspace`), dead properties/parameters (`newIps`, `onlineOnly`, `compact`, `hostsTotal`, `NAME_THREADS`), incomplete rail mode, four header tabs versus eight sidebar pages, inconsistent search scope, lost row selection on the Devices page, and a QML PlainText hygiene test that only scans `Panel.qml`.

---

## 1. User-facing features and screens

### 1.1 Shell and window entry point

- **Bar widget:** a `BarIconButton` with Nerd Font glyph `U+F0317` (`md-lan`), `bar: root.bar`, `active` when there are any host rows (including retained offline rows) or a scan is running, and an `onPressed(buttonCode)` handler (`Panel.qml:241-256`). Left/other click toggles the window; `Qt.RightButton` triggers an immediate LAN rescan (`Panel.qml:252-255`).
- **Tooltip:** the only explicit tooltip in the repo is the host-supplied `BarIconButton.tooltipText`. Its three states are: `Port Doctor · scanning <cidr or "network">…`, `Port Doctor · scan failed`, and `Port Doctor · <online hosts> hosts · <open ports> open ports` (`Panel.qml:247-251`). No internal QML `ToolTip` objects exist.
- **Window:** a host-provided `FloatingWindow` titled `Port Doctor`, initial `1280×820`, minimum `1080×680`, background `#0b0f14`, visibility bound to the host `Panel.opened` state; closing the native window sends `root.close()` (`Panel.qml:258-267`, `AppView.qml:49`). An `AppView` fills the window and receives all data as bound properties (`Panel.qml:268-292`).
- **Plugin metadata:** manifest `schemaVersion: 1`, kind `bar-widget`, `activation: on-demand`, entry point `Panel.qml`, default section `right`, alias list, `allowMultiple: false`, and one persisted plugin setting `scanIntervalSec` (integer, min 30, max 3600, step 30, default 300) (`manifest.json:1-28`). Display name/category/description are at `manifest.json:14-19`.
- **Debug/test hook:** `Panel.setPage(page)` directly sets `AppView.page` (`Panel.qml:295-298`); the native UI harness uses `plugin.open()`, `plugin.close()`, and `plugin.setPage(...)` (`tests/ui/native-parse.sh:134-146`).

### 1.2 Navigation, header, sidebar, and global controls

- **Sidebar (`Sidebar.qml`):**
  - Brand glyph `U+F0437` (`md-radar`) in accent orange; title `Port Doctor` and tagline `See Your Network Clearly` unless in rail mode (`Sidebar.qml:34-67`).
  - Eight navigation entries with 38 px row height: `Network Map` (`U+F0317`), `Devices` (`U+F0379`), `Open Ports` (`U+F0528`), `Services` (`U+F004B`), `This Machine` (or the real `selfName` when known; `U+F0322`), `Vulnerabilities` (`U+F0499`), `History` (`U+F02DA`), `Settings` (`U+F0493`) (`Sidebar.qml:23-32`, `71-143`). Selected row has raised background, accent glyph, 2 px left accent strip, 90 ms color transition; hover uses `P.hover`; clicking emits `navigate(page)` (`Sidebar.qml:78-142`).
  - Pinned bottom scan area: `SCAN PROFILE` card (46 px high; toggles between `Standard Scan` / “Common ports, fast” and `Quick Scan` / “Discovery ports only, fastest” on every click, via `profileSelected`), `LAST SCAN` label with green `StatusDot` and `scanning…` or relative age, and a 34 px orange `Scan Network` button with scan glyph `U+F040A` (`Sidebar.qml:145-283`). Clicking the button is ignored while scanning; opacity becomes 0.6 while scanning (`Sidebar.qml:245-280`). Profile and last-scan label are hidden in rail mode (`Sidebar.qml:154`, `165`, `218`); the scan button itself remains visible (`Sidebar.qml:245`).
  - `compact` is computed and passed (`AppView.qml:119`) but never consumed in `Sidebar.qml` (only declared at `Sidebar.qml:15`).
- **Top bar (`TopBar.qml`, 104 px tall = 56 px identity/search row + 48 px tabs row; `TopBar.qml:34,40,164`):**
  - Identity/status: CIDR or `no network` at 15 px mono DemiBold; subtitle `<online> hosts · <open ports> open ports` plus ` · <networkCount> networks` when more than one distinct non-empty controller network label exists, plus `scanning…` or relative scan age (`TopBar.qml:42-67`, `AppView.qml:90-106`, `143-148`). `hostsTotal` is passed (`AppView.qml:144`) but not rendered (`TopBar.qml:11`).
  - Search field: 32 px high, rounded 6 px, width `min(300, max(180, 28% of header width))`; magnifier glyph `U+F0349`; placeholder `Search devices, IPs, or services…` when empty and unfocused; border turns accent on focus (`TopBar.qml:69-114`). Text changes flow to `AppView.searchText` (`TopBar.qml:101`, `AppView.qml:151-152`).
  - Refresh button: 32×32 bordered square with `U+F0450`; rotates continuously (1000 ms, infinite) and accent-colored while scanning; click calls `rescanRequested` only when not scanning (`TopBar.qml:116-158`).
  - Four tabs only: `Topology`, `Devices`, `Open Ports`, `Services` (`TopBar.qml:27-32`, `161-212`). The other four pages are reachable only from the sidebar. Active tab uses accent text/DemiBold and a 2 px bottom accent bar; color transition 90 ms.
  - Topology-only `Map / List / Table` segmented chips (`U+F034D`, `U+F0279`, `U+F04BA`), each 28 px high, width `label + 30`, square corners, selected `P.accentSoft` fill with accent border (`TopBar.qml:214-271`).
- **Scan progress:** a 2 px line under the header when `scanning`, with a 28%-width accent runner translating left↔right indefinitely at 1100 ms per leg with `InOutQuad` (`AppView.qml:164-182`).
- **Keyboard shortcuts (`AppView.qml:48-58`):**
  - `Escape` → `closeRequested` → `Panel.close()`.
  - `Ctrl+F` → focus the search `TextInput`.
  - `Ctrl+R` → LAN rescan request.
  - No app-level shortcuts for page navigation, machine refresh, profile switching, or closing search; `TextInput` handles ordinary text editing keys.

### 1.3 Screens

#### Network Map / Topology (`TopologyView.qml`, page id `topology`, sidebar label `Network Map`)

- Receives search-filtered hosts and has three modes (`TopologyView.qml:10-28`, `AppView.qml:188-202`). Despite the `onlineOnly` property, it is never read; `mapHosts` always filters `hosts[i].online` (`TopologyView.qml:13,23-28`).
- **Map mode (default):**
  - Gateway node centered and 64 px; self node placed below center at `cy + min(0.30*h, 150)` and also 64 px; non-gateway local hosts on one ring, or two alternating rings when more than 10 local devices; remote-network hosts on an outer ellipse (`TopologyView.qml:44-91`). Node circles are 52 px (64 px for gateway/self), colored by selected/hover/state, gateway border accent; device-type glyph 44% of node size; 7 px green `StatusDot`; label block is 116 px wide with IP at 10 px mono, host label at 11 px sans, remote network label at 9 px blue (`TopologyView.qml:150-247`).
  - Labels: self uses `selfName` or `This machine`; otherwise hostname (with `.local` stripped), else `Gateway` for gateway, else vendor (`TopologyView.qml:30-36`).
  - Canvas draws curved links from the gateway (or self as fallback hub when no gateway) to every node; remote links dashed `[4,4]` except hot links, selected or hovered links teal 1.6 px, self links accent 0.45 alpha, remote links blue 0.5 alpha, ordinary links `#3c5268` at 0.55 alpha (`TopologyView.qml:112-148`). Hover/selection repaint links (`TopologyView.qml:95`, `249-253`).
  - Clicking a node emits `hostSelected(ip)`, updating `AppView.selectedIp`; selected node/card/table row uses raised fill and blue border/text emphasis (`TopologyView.qml:171-175,238-245`, `AppView.qml:40,201`). Clicking a node does not open a detail panel or change pages.
  - Empty message depends on `scanFailed` / `scanning`: `The network scan did not complete.`, `Listening for hosts…`, or `Nothing on the map yet.` (`TopologyView.qml:255-265`).
  - The bottom portion is a compact `DeviceTable` titled `Devices on Your Network` with all search-filtered hosts, including offline rows (`TopologyView.qml:268-290`).
- **List mode:** vertically flickable `Flow` of 168×118 device cards (`TopologyView.qml:294-386`). Shows 30 px type glyph (accent when ports exist), IP at 10 px mono, name at 12 px (or `Unknown device`), and `<N> open` plus ` · <network>` for remote hosts; selected card raised fill/blue border; only online hosts (`mapHosts`) appear; no empty-state text in this mode.
- **Table mode:** full-height `DeviceTable` with margins 16, `title: ""`, all search-filtered hosts (`TopologyView.qml:388-400`).
- **`newIps`** is passed from `Panel` → `AppView` → `TopologyView` (`Panel.qml:35,200,282`; `AppView.qml:24,198`) but is never rendered or read.

#### Devices (`DevicesView.qml`, page id `devices`)

- A full-height `DeviceTable` with margins 18 and title `Devices on Your Network` (`DevicesView.qml:12-21`).
- `DeviceTable.qml` features:
  - Title row (26 px): title at 15 px DemiBold, total `hosts.length + " devices"`, and four filter chips (`All`, `Online`, `Offline`, `With Open Ports`) with counts; chip height 24, radius 12; selected accentSoft/accent; filtering is client-side (`DeviceTable.qml:86-158`, `29-39`, `56-67`). Counts/title reflect the incoming search-filtered list, not the filtered subset.
  - Network filter row appears only when more than one distinct non-empty host network is present; chips `All Networks` plus each network name, in a wrapping `Flow`; selected uses blue tint `P.alpha(P.blue, 0.16)` (`DeviceTable.qml:41-54`, `160-212`). If a rescan removes the currently selected network, the filter resets to All Networks (`DeviceTable.qml:21-27`).
  - Six columns with fractional widths summing to 1.00: IP (0.16), Device Name (0.22), Vendor (0.14), Open Ports (0.24), Last Seen (0.11), Status (0.13) (`DeviceTable.qml:69-76`). Header is 34 px, labels 10 px bold uppercase with 0.8 letter spacing (`DeviceTable.qml:214-249`).
  - Rows are 42 px, `opacity 0.55` when offline (`DeviceTable.qml:282-288`). Each row shows a 14 px type icon, IP (12 px mono), display name (12 px Medium; self name, hostname stripped of `.local`, `Gateway`, or blank), vendor (12 px secondary; shows `Private` when vendor is blank and `macPrivate` is true), up to four `PortBadge`s then `+N`, or `—` for none, relative last-seen text, and status dot plus `Online`/`Offline` (`DeviceTable.qml:78-84`, `290-411`, `PortBadge.qml:6-29`).
  - Clicking a row toggles an expanded detail strip showing optional MAC, `type <type>`, optional latency in ms, optional `network <name>`, and discovery provenance (`via` mapping: `unifi` → `reported by controller`, `neigh` → `seen in neighbor table`, `self` → `this machine`, `route` → `the default gateway`, otherwise `answered probes`), followed by all open-port badges in a wrapping `Flow` (`DeviceTable.qml:413-477`). Row click also emits `hostSelected(ip)`.
  - Empty filtered state: `No devices match this view.` (`DeviceTable.qml:481-491`). Flickable with `ScrollBar.AsNeeded` (`DeviceTable.qml:251-263`).
  - On the Devices page, `DevicesView` does not pass `selectedIp` into its `DeviceTable` (`DevicesView.qml:12-21`), so a row clicked there emits selection to `AppView` but does not receive the selected highlight back. On the Topology page's table/compact table, `selectedIp` is passed (`TopologyView.qml:287,398`).

#### Open Ports (`PortsView.qml`, page id `ports`)

- Receives only online hosts after search filtering (`AppView.qml:213-218`).
- Flattens every host port into one row per `host:port`, sorted ascending by port; fields port, service, class, proto, ip, name (hostname or vendor), online (`PortsView.qml:11-25`).
- Layout: header `Open Ports` 15 px DemiBold plus `<n> listening services found`; five columns (PORT 0.10, SERVICE 0.18, CLASS 0.14, HOST 0.34, DEVICE 0.24), 34 px header, 36 px rows; service name colored with `P.classColor(klass)`; device name strips `.local`; port badge; hover row highlight with 80 ms transition (`PortsView.qml:27-183`). No click action; `proto`/`online` values are carried but not displayed. Empty state: `No open ports found yet. Run a scan.` (`PortsView.qml:171-181`).

#### Services (`ServicesView.qml`, page id `services`)

- Receives online search-filtered hosts (`AppView.qml:220-225`).
- Aggregates open ports by service name into cards, tracking unique host IPs and unique ports per service; groups sorted descending by host count, then service name; each group records service, port service class, hosts, ports (`ServicesView.qml:11-34`).
- Header `Services` 15 px DemiBold + `<n> distinct services on the network`; wrapping `Flow` of cards with width `min(330, max(240, flowWidth/3 - 10))`, height 92; each card shows 8×8 class-color square, service 13 px DemiBold, class 10 px muted, `<n> host(s) · port(s) <joined unique ports>`, and up to five host IPs then `+N` (`ServicesView.qml:36-168`). No click actions, no explicit empty message (just 0 count and blank area).

#### This Machine (`MachineView.qml`, page id `machine`, sidebar label = real hostname when known)

- Receives `hostname`, `identity` (AppView passes the LAN identity if it has a hostname, else the machine identity; `AppView.qml:227-238`, `274-275`), listeners, connections, machine scan timestamp, failure flag; refresh button emits `refreshRequested` (`MachineView.qml:8-16`).
- Header: real hostname (or identity label or `This machine`) at 15 px DemiBold; `manufacturer · model` at 11 px muted; `live · <age>` or `socket read failed` in red; 26×26 refresh button with `U+F0450` (`MachineView.qml:53-116`).
- Three stat tiles (width `(parent.width-20)/3`, height 64): `LISTENING` = listener count (accent), `TALKING` = connection count (text), `LAN PEERS` = distinct remote IPs whose `remoteKind === "lan"` (teal) (`MachineView.qml:18-26`, `118-164`).
- Traffic-mix bar: 6 px stacked bar plus legend showing only non-zero kinds in order `lan` (teal), `private` (blue), `internet` (secondary), `loopback` (muted), `unknown` (muted), with count and fraction (`MachineView.qml:28-46`, `166-218`).
- Two equal side-by-side tables (`width (parent.width-14)/2`, internal margin 12; `MachineView.qml:220-463`):
  - `LISTENING · <n>`: each 34 px row shows port (52 px mono bold), service (80 px, class-colored), process or `system` (elided), and LAN scope label `LAN` when `scope === "all interfaces"` else `local`; hover only. Backend `proto`, `bind`, and `pid` are not displayed (`MachineView.qml:261-331`).
  - `TALKING TO · <n>`: each 34 px row shows kind color square, process or `system` (92 px), `remoteName` if present (`.local` stripped) else `remoteIp`, plus `:<remotePort>`, first four characters of state, and uppercase kind (`MachineView.qml:370-459`). Hover only; no sorting/filtering/click actions.
- The machine payload is refreshed by `Panel` every 2.5 s while the whole window is open, regardless of which page is visible (`Panel.qml:118-124`); manual refresh is available even when no machine scan is running (`MachineView.qml:108-114`, `Panel.qml:57-59`).
- Failure text appears only in this header (`socket read failed`); if `machineFailed` is set, the last successful listeners/connections remain on screen (`Panel.qml:217-234`).

#### Vulnerabilities / WatchView (`WatchView.qml`, page id `watch`, sidebar label `Vulnerabilities`)

- Receives **all online hosts** (`AppView.qml:240-246`), not search-filtered hosts and not offline hosts.
- Header `Vulnerabilities` + `<n> observations`; blue disclaimer banner: `Connect-scan observations only, not a CVE audit. Evidence is the answering port.` (`WatchView.qml:72-110`).
- Findings are derived only from open ports with fixed watch rules (`WatchView.qml:20-65`), in `else if` precedence per port:
  - Ports 23 or 2323 → review, title `Telnet is plaintext`, service forced `telnet`.
  - Port 21 → review, `FTP is plaintext`, service forced `ftp`.
  - Ports 3306, 5432, 6379, 27017 → review, `Database reachable from the LAN`, service from scan.
  - Ports 5900/5901 → review, `VNC remote desktop reachable`, service forced `vnc`.
  - Port 3389 → note, `Remote Desktop reachable from the LAN`, service forced `rdp`.
  - Port 9100 → note, `Raw printer port open`, service forced `jetdirect`.
  - Port 1883 → note, `MQTT broker reachable`, service forced `mqtt`.
  - Ports 8080, 8000, 3000, 5000, 8888, 8081 → note, `Web admin or dev server`, service from scan.
  - Port 53 on a non-gateway → note, `DNS resolver on a non-gateway host`, service forced `dns`.
- Each finding carries title, detail/evidence string, host label, IP, port, service, severity; sorted review before note (stable within severity in modern JS), rendered as 54 px cards with 8×8 square and accent/blue border by severity, left column 42% width with title and `<host> · <ip> · port <port>`, detail at 50% width (`WatchView.qml:121-193`). Selecting/filtering does not highlight correlated hosts. Empty state: `Nothing stands out in the latest scan.\nOpen ports exist, but none match the watch rules.` (`WatchView.qml:195-206`).

#### History (`HistoryView.qml`, page id `history`)

- Receives the session-only `history` array (`AppView.qml:248-253`). Header `History` + `kept in memory for this session` (`HistoryView.qml:16-34`).
- Table columns: TIME 0.30, PROFILE 0.18, HOSTS 0.16, OPEN PORTS 0.18, DURATION 0.18 (`HistoryView.qml:36-62`). Each 34 px row shows ISO timestamp with `T` replaced by space and sliced to 19 chars, `Quick`/`Standard`, `hostsUp`, `openPorts` in accent, and `scanMs / 1000` one decimal + ` s` (`HistoryView.qml:64-159`). Hover only; no click/clear/export. Empty message: `No scans recorded yet this session.` (`HistoryView.qml:146-156`).
- Populated only after a successful LAN scan: new entry `{at, profile, hostsUp, openPorts, scanMs}` unshifted and capped at 30 entries (`Panel.qml:205-215`). In memory only; resets with the shell.

#### Settings (`SettingsView.qml`, page id `settings`)

- Margins 22, spacing 16, heading `Settings` 20 px DemiBold (`SettingsView.qml:19-31`).
- **Scan profile:** two 220×52 cards (`Standard Scan` — “Common ports, fast”; `Quick Scan` — “Discovery ports only, fastest”); selection accentSoft/accent; click emits `profileSelected` (`SettingsView.qml:33-88`). Changing profile does not itself start a scan; the next scan uses the selected profile (`Panel.qml:49-55`).
- **Rescan interval:** explanatory text only; says it is a plugin setting editable in bar-widget settings, default 5 minutes (`SettingsView.qml:92-108`). Actual setting lives under `scanIntervalSec` (`manifest.json:21-25`, `Panel.qml:19-22`).
- **UniFi status/instructions:** dynamic text based on `controller`: undefined → no scan yet; configured with error → `Configured at <host> but the last read failed: <error>`; configured without error → `Connected to <host> · site <site> · <N> clients reported`; unconfigured with error → `A config file was found but ignored: <error>`; otherwise instructions to create `~/.config/port-doctor/unifi.env` with `UNIFI_HOST`/`UNIFI_API_KEY` (`SettingsView.qml:112-143`). Error text is red (`SettingsView.qml:139`).
- **Privacy:** states all learned data stays in window memory, no uploads, no restart history, bare TCP connects to private LAN, DNS PTR/mDNS naming, and read-only HTTPS/API key only to the private controller address (`SettingsView.qml:147-163`).
- Footer: `Port Doctor 0.2.0 · kb2uka.port-doctor` (`SettingsView.qml:165-171`).

### 1.4 Search, filters, rescan, and state interactions

- **Search:** `AppView.visibleHosts` matches a lowercase substring across `ip`, `hostname`, `vendor`, `type`, `network`, and each port's numeric port and service string (`AppView.qml:60-75`). It does not include MAC, port class, `via`, or controller VLAN.
- **Where search applies:** Topology map/list/table, Devices, Open Ports, Services. It does **not** filter Machine, Vulnerabilities (`WatchView` gets all online hosts), History, or Settings (`AppView.qml:188-263`). Search text persists across page changes and is shared by Devices and Topology.
- **Table filters:** status filter (`all`, `online`, `offline`, `ports`) and network filter are local to each `DeviceTable` instance (`DeviceTable.qml:18-19,56-67`). Topology map's compact table and Devices page table are separate instances, so their filter selections are not shared; table mode is another instance. A network filter resets when that network disappears from the current host list (`DeviceTable.qml:21-27`). No status/network filter is applied to the map, list, Ports, Services, or Watch.
- **Rescan triggers:** bar right-click (`Panel.qml:252-253`), sidebar Scan button (`Sidebar.qml:275-281`), top refresh button (`TopBar.qml:150-156`), `Ctrl+R` (`AppView.qml:54-57`), and the poll timer (`Panel.qml:110-116`). All call `rescanLan()`, which refuses to overlap a running LAN process (`Panel.qml:49-55`). Machine rescan is triggered every 2.5 s while the window is open, plus the Machine refresh button (`Panel.qml:118-124`, `Panel.qml:57-59`).
- **Scan state:** `scanning` is simply `lanProcess.running`; buttons ignore clicks while scanning; header shows `scanning…`; spinner/progress line animate; tooltip shows scanning state (`Panel.qml:45`, `TopBar.qml:60-62`, `138-147`, `AppView.qml:164-182`, `Sidebar.qml:250,266`).
- **Failure behavior:** if LAN JSON parse fails, `hosts` missing, or `payload.error` is truthy, `lanFailed` becomes true and `applyLan` returns without replacing the previous good view (`Panel.qml:126-137`). `applyMachine` similarly keeps the last good machine snapshot (`Panel.qml:217-234`). `lanFailed` surfaces in the bar tooltip and map empty message only; there is no settings/header error banner. Watchdogs set failure and kill the Python process after 16 s (LAN) or 5 s (machine) (`Panel.qml:75-108`).
- **UniFi integration (optional):** credential file, endpoints, merge behavior, remote map orbit, network filter chips, and `reported by controller` provenance are detailed in sections 2 and 1.5.

### 1.5 Optional UniFi whole-network integration

- **Configuration:** user-created `~/.config/port-doctor/unifi.env`, legacy `~/.config/unifi/env`, or `$PORT_DOCTOR_UNIFI_CONFIG` override (`unifi.py:44`, `157-163`; `README.md:56-97`). Keys: `UNIFI_HOST`, `UNIFI_API_KEY`, optional `UNIFI_SITE` (default `default`), optional `UNIFI_VERIFY_TLS` (verification defaults on; `0`/`false`/`no` disables) (`unifi.py:10-21`, `172-184`).
- **File security:** regular file, owned by effective user, no group/other permission bits (0600/0400), opened with `O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC`, `fstat` checked before any bytes are read from that same descriptor; symlinks, directories, FIFOs, foreign-owned or group/world-accessible files are rejected with sanitized errors; absent files are skipped; a later private file can still be used; missing files do not set an error (`unifi.py:92-148`, `151-193`; `SECURITY.md:40-49`). File is never created/written/chmodded (`SECURITY.md:46-48`).
- **Host restriction:** `UNIFI_HOST` must be a private IPv4 literal accepted by `net.scannable`, but explicitly excluding link-local, unspecified, and loopback (`unifi.py:76-89`). Hostnames are rejected. This check is repeated in `controller_census` before the key is attached to a request (`unifi.py:289-299`).
- **HTTP behavior:** HTTPS GET to `/proxy/network/api/s/<site>/stat/sta` and `/rest/networkconf` with header `X-API-KEY`; URL-quoted site truncated to 32 chars; proxies disabled via empty `ProxyHandler`; redirects refused by `_NoRedirect`; TLS context verifies by default; optional explicit opt-out sets `check_hostname=False` and `CERT_NONE`; response read capped at 2 MiB + 1; errors sanitized so the API key/body never appears; HTTP error response closed (`unifi.py:196-225`, `300-343`).
- **Whole census timeout:** `controller_census` default timeout 2.5 s; scanner calls it on a daemon thread with budget `min(3.0, max(0, deadline - now - 7.0))`, only if budget > 0.25 s, and abandons it at budget; second network-label request gets only the remaining timeout and its failure is non-fatal to clients (`scan.py:329-370`, `unifi.py:274-325`).
- **Data normalization/caps:** stat/sta list capped at first 4096 entries, valid scannable IPv4 only, duplicates first-wins, up to 512 clients; fields cleaned/capped to 63 chars, MAC lowercased/validated, VLAN 0–4094 else null; networkconf list capped at 256, subnets normalized/masked, VLAN 0–4094 else 0; `network_for_ip` first matching subnet (`unifi.py:228-271`, `327-359`).
- **Merge into scan:** controller clients are added to `client_by_ip`; local-subnet controller clients not otherwise alive are added to alive and marked `unifi`; remote clients (outside local target window) are added up to `MAX_REMOTE_HOSTS = 128`; each remote client is discovery-probed only for the five discovery ports, and only responders get the full port table; filtered remote hosts remain presence-only (`scan.py:371-420`). Controller clients can seed names, MACs, network labels, VLANs; local hosts without controller network get subnet-derived labels via `network_for_ip` (`scan.py:454-492`). Output `controller.clients` counts accepted scannable/deduplicated clients (`scan.py:499-505`).
- **UI effect:** remote hosts get `remoteNet: true`, network names, VLAN, `via: "unifi"`; topology places them on an outer orbit with dashed routed links; DeviceTable network chips appear when >1 network; expanded row shows `reported by controller`; Settings reports controller state/errors (`TopologyView.qml:74-83,137-143,223-235`; `DeviceTable.qml:160-212,448-454`; `SettingsView.qml:112-143`).
- **Passive mode:** if no scannable non-link-local private IPv4 interface is selected, no controller call, no probes, no PTR/mDNS queries are sent; only scannable non-FAILED neighbor-table rows are returned, capped at 1024 by `net.neighbors()` (`scan.py:287-311,447-453`; `SECURITY.md:13-16,49`).

### 1.6 Privacy and security rules stated/implemented

- Read-only observation; no root/sudo/setuid/capabilities/services/timers/package install/download/writes; all state in panel memory (`SECURITY.md:58-60`; `port-doctor.py:6`; `Panel.qml:24-43,295-298`). No telemetry/persistence/export.
- Targets derived from own interfaces, never free-text; `net.scannable` allowlist is only `10/8`, `172.16/12`, `192.168/16`, `100.64/10`, `169.254/16` (`net.py:154-173`), re-checked before every connect (`scan.py:41-42`), prefixes wider than /24 collapsed to local /24, max 256 probe targets (`net.py:13-16,176-194`). Link-local-only hosts stay passive (`scan.py:274-281`).
- Bare TCP `connect_ex` only, no payload/banner/raw sockets (`scan.py:35-57`); one small mDNS PTR question per nameless host to `224.0.0.251:5353`, answers strictly bounded (`names.py:1-20,107-157`, `SECURITY.md:50-57`); PTR DNS uses the system resolver and is the stated privacy caveat (`SECURITY.md:72-83`).
- Python invoked via absolute `/usr/bin/python3 -I -B` with only fixed subcommands `lan|lan-quick|machine` (no free-text args) (`Panel.qml:51-52`, `64`, `89`; `scanner.py:82-89`); `port-doctor.py` also uses isolated shebang and disables bytecode (`port-doctor.py:1-7`).
- Subprocess output read incrementally with cap and deadline (`net.py:19-65`); all thread pools, connect timeouts, host/remote/port/line/proc/fd/name limits bounded (`scan.py:20-32`, `machine.py:18-25`, `names.py:15-20`, `unifi.py:39-45`); panel watchdogs kill over-deadline scans (`Panel.qml:75-108`).
- Network-derived strings rendered as `Text.PlainText` throughout QML (confirmed all raw `Text` blocks; packaging test only checks `Panel.qml` at `tests/test_packaging.py:111-121`). Backend fields are `str.strip`, printable-filtered, and length-capped (`identity.py:14-24`, `unifi.py:39-52`, `machine.py:163-167`, `scan.py:105,136`, names length checks).
- Limits stated: connect scan sees only curated 52-port table (not all 65535), filtered hosts can be invisible, process attribution limited to current UID, system-owned sockets show without process names (`services.py:9-62`; `SECURITY.md:85-90`; `machine.py:117-171`).

---

## 2. Architecture, QML contracts, and Python backend

### 2.1 QML/JS and support file inventory

| File | Role | Key dependencies/citations |
|---|---|---|
| `Panel.qml` | Plugin entry (`Panel`), data model/state, LAN/machine Python `Process` orchestration, timers, watchdogs, parse/merge/history, `BarIconButton` + `FloatingWindow`, `setPage` debug hook | 299 lines; host imports and types (`1-13`, `241-293`); state/functions (`24-59`, `126-234`) |
| `AppView.qml` | Window chrome layout (sidebar + main column), header/page router, search/filter computed properties, keyboard shortcuts, scan progress, signals to host/children | 267 lines; `Style.font.family` default (`3`, `13`); state/signals (`15-40`, `48-58`, `60-106`); layout/router (`108-266`) |
| `TopBar.qml` | Header CIDR/stats, search field, refresh button, four tabs, topology Map/List/Table chips | 273 lines; `1-2`; model (`27-32`); controls (`69-271`) |
| `Sidebar.qml` | Brand/tagline, 8-item nav rail, profile toggle, last scan, Scan Network button | 284 lines; `1-2`; nav model (`23-32`); controls (`34-283`) |
| `TopologyView.qml` | Gateway-centered topology map (Canvas links + positioned nodes), list cards, full table mode, compact embedded table | 401 lines; `1-3`; geometry/layout (`38-95`); map/list/table (`97-401`) |
| `DeviceTable.qml` | Reusable search-fed host table with status/network filters, column layout, row expansion, selection callback | 494 lines; `1-3`; filter/columns (`18-76`); rows/details (`251-493`) |
| `DevicesView.qml` | Full-height Devices page wrapping `DeviceTable` | 22 lines; `12-21` |
| `PortsView.qml` | Flat sorted host:port inventory view | 185 lines; `1-3`; flatten/sort (`11-25`); layout (`27-183`) |
| `ServicesView.qml` | Service-to-host/port aggregation cards | 169 lines; `1-3`; aggregation (`11-34`); cards (`70-166`) |
| `MachineView.qml` | This Machine header/stats/traffic mix/listeners/connections | 465 lines; `1-3`; computed (`18-46`); layout (`48-464`) |
| `WatchView.qml` | Exposure observations from open-port watch rules | 210 lines; `1-3`; rules (`20-65`); layout (`67-209`) |
| `HistoryView.qml` | In-memory session scan table | 160 lines; `1-3`; columns/table (`36-158`) |
| `SettingsView.qml` | Profile picker, rescan-interval note, UniFi status/help, privacy text/version | 173 lines; `1-2`; controller status (`14-17`, `112-143`); layout (`19-171`) |
| `DeviceIcon.qml` | Maps host `type` to one Nerd Font glyph (`Text` with `NativeRendering`) | 39 lines; type→glyph switch (`20-38`); render settings (`12-18`) |
| `StatusDot.qml` | 7×7 online/offline dot | 11 lines; `4-10` |
| `PortBadge.qml` | Small port pill; known service accent, unknown muted | 30 lines; `6-29` |
| `Palette.js` | Static palette, service-class colors, alpha helper, relative age formatter | 68 lines; `.pragma library` (`1`); colors (`6-21`); functions (`27-67`) |
| `manifest.json` | Omarchy plugin metadata, bar widget entry, setting schema | 28 lines; `1-28` |
| `port-doctor.py` | Executable CLI shim; `-I` shebang; adds plugin dir to `sys.path`, imports `scanner.main` | 11 lines; `1-11` |
| `port_doctor/__init__.py`, `__main__.py` | Version `0.2.0`; `python -m port_doctor` entry | `__init__.py:1-3`; `__main__.py:1-4` |
| `port_doctor/scanner.py` | CLI arg validation and payload envelope composition | 95 lines; `22-94` |
| `port_doctor/scan.py` | Bounded LAN discovery/probe/name/controller orchestration and host assembly | 516 lines; constants (`20-32`); `scan_lan` (`242-516`) |
| `port_doctor/net.py` | Read-only `ip -j -4` subprocess wrappers, allowlist, network window | 194 lines; `10-16`, `19-74`, `77-194` |
| `port_doctor/machine.py` | `/proc/net` socket parsing, UID process attribution, peer classification, name lookups | 315 lines; caps (`18-25`); snapshot (`238-315`) |
| `port_doctor/services.py` | Fixed 52-port TCP table, classes, discovery subset, UDP service names | 93 lines; `8-93` |
| `port_doctor/classify.py` | Evidence-based device typing heuristics and DMI chassis read | 112 lines; `12-112` |
| `port_doctor/identity.py` | Kernel hostname + DMI/devicetree model/manufacturer identity | 60 lines; `14-60` |
| `port_doctor/names.py` | Bounded mDNS PTR query/parse codec | 157 lines; `15-20`, `69-157` |
| `port_doctor/unifi.py` | Private config loader, HTTPS census client, normalization, network matching | 359 lines; `39-46`, `151-193`, `274-359` |
| `tests/*`, `tests/ui/*` | Python unit suites and Omarchy/Quickshell native fixture harness | see section 4 |

### 2.2 QML state, properties, signals, and data flow

- **`Panel.qml` state:** `lanProcess`/`machineProcess` running state; `hostsAll` (online + offline baseline), `lastSeen` (ip → ISO string), `hostCache` (ip → full record), `lanNetwork`, `lanStats`, `lanIdentity`, `controllerInfo`, `lanScannedAt`, `lanFailed`, `profile` (`"standard"` default, not persisted), `history` (max 30), `newIps`; `listeners`, `connections`, `machineStats`, `machineScannedAt`, `machineFailed`, `machineHostname`, `machineIdentity` (`Panel.qml:24-43`). Computed: `scanning` = `lanProcess.running`, `onlineCount` = `lanStats.hostsUp || 0`, `openPorts` = `lanStats.openPorts || 0` (`Panel.qml:45-47`). Host font comes from `bar.fontFamily` when `bar` exists else `Style.font.family` (`Panel.qml:13`).
- **`Panel.applyLan` flow (`Panel.qml:126-215`):** `JSON.parse` → require object with `hosts` and no `error` → update `scannedAt`, `network`, `stats`, `identity`, `controller` → mark incoming hosts online and stamp `lastSeen`/`hostCache` → detect new IPs only if a prior baseline existed (`hadBaseline`) → retain missing known hosts as offline rows with prior identity/network/via, reset `latencyMs:null` and `ports:[]`, drop entries unseen for >2 hours → numeric IPv4 sort → publish `newIps`, `hostsAll`, reassign `lastSeen`/`hostCache` (same object references for QML change notification) → append bounded history. Failed payload returns before mutating displayed data.
- **`Panel.applyMachine` flow (`Panel.qml:217-234`):** parse JSON → require `listeners` and no `error` → replace `machineScannedAt`, `machineHostname`, `machineIdentity`, `machineStats`, `listeners`, `connections`; failures keep previous snapshot and set `machineFailed`.
- **Host-to-AppView properties (`Panel.qml:268-292`):** passes `hostsAll`, `network`, `identity` (LAN identity if it has a non-empty hostname, else machine identity), `controller`, `scannedAt`, `scanning`, `scanFailed`, `profile`, `history`, `newIps`, `listeners`, `connections`, `machineHostname`, `machineScannedAt`, `machineFailed`; listens for `profileSelected`, `rescanRequested`, `rescanMachineRequested`, `closeRequested`.
- **`AppView` presentation state and computed values (`AppView.qml:13-40`, `42-106`):** `page` default `topology`; `topoMode` default `map`; `searchText`; `selectedIp`; `selfName` = `identity.label || identity.hostname || machineHostname || ""`; `visibleHosts` (search filter over all hosts), `onlineHosts`, `onlineVisibleHosts`, `totalOpenPorts` (sum ports of online hosts), `networkCount` = max 1 or distinct non-empty `network` labels among all hosts. Signals declared: `rescanRequested`, `rescanMachineRequested`, `closeRequested`, `profileSelected(string)` (`AppView.qml:32-35`).
- **Page routing / props (`AppView.qml:184-264`):** Topology gets `visibleHosts`, network, selfName, scanning, scanFailed, newIps, mode, selectedIp; Devices gets `visibleHosts`, selfName; Ports/Services get `onlineVisibleHosts`; Machine gets machine data and `hostname`/`identity`; Watch gets `onlineHosts` and network; History gets `history`; Settings gets profile, network, controller.
- **Child signals:** TopBar `searchEdited(string)`, `topoModeSelected(string)`, `navigate(string)`, `rescanRequested` (`TopBar.qml:20-23`); Sidebar `navigate(string)`, `profileSelected(string)`, `scanRequested` (`Sidebar.qml:19-21`); DeviceTable/TopologyView/DevicesView `hostSelected(string)` (`DeviceTable.qml:16`, `TopologyView.qml:21`, `DevicesView.qml:10`); MachineView `refreshRequested` (`MachineView.qml:16`); SettingsView `profileSelected(string)` (`SettingsView.qml:12`).
- **Data flow:** panel timers/user actions → `Panel.rescanLan`/`rescanMachine` → spawn Python (`Process`) → stdout entire JSON captured by `StdioCollector` (`waitForEnd:true`) → `applyLan`/`applyMachine` parse and update QML properties → `AppView` derived filters pass plain JS arrays/objects to views. stderr goes to `console.warn` when non-empty; process exit code is not checked by QML (`Panel.qml:61-98`). All data lives in QML/Python process memory only.

### 2.3 Python module responsibilities

- **`scanner.py`**: CLI entry for `lan`, `lan-quick`, `machine`; validates exactly one allowed arg (exit 2 otherwise); `lan_payload` includes ISO local timezone timestamp, identity, optional quick port list (`DISCOVERY_PORTS`), result of `scan_lan`, self-hostname backfill from identity, profile; catches any exception into `error` string truncated to 200 chars and emits a complete fallback shape so QML never sees a traceback (`scanner.py:18-51`, `82-94`). `machine_payload` derives scannable `lan_cidrs` from `net.interfaces()` using `net.network_window`, passes them to `machine_snapshot`, catches exceptions into complete fallback (`scanner.py:54-79`).
- **`scan.py`**: LAN scan core. `connect_ms` returns `("open"|"closed"|"filtered", ms)`, treating `ECONNREFUSED` as alive evidence, rechecking allowlist (`35-57`). `_probe_many` uses `ThreadPoolExecutor(128)`, submits pairs with remaining timeout bounded by shared deadline, drops filtered, ignores worker exceptions, cancels stranded work, waits for in-flight cleanup (`60-87`). `_names_for` uses daemon threads (up to 192 IPs) for `socket.gethostbyaddr`, strips trailing dot, drops names >63 chars, joins up to deadline (`90-121`). `resolve_names` runs PTR first with `NAME_DEADLINE=1.5 s` sub-budget, then mDNS for missing names if time remains (`124-138`). `_COMMON_OUIS` is a baked-in cosmetic OUI map (not IEEE registry lookup) (`141-229`). `_alive_from_neigh` treats states REACHABLE/STALE/DELAY/PERMANENT as alive (`232-239`). `scan_lan` injects all dependencies for tests, selects interface by rank `(prefixlen>=30, iface != primary_default_route_dev, prefixlen)`, prefer non-point-to-point, default-route interface, wider prefix; reads neighbor table pre/post scan; runs optional controller on daemon thread within budget; seeds gateway/self/neighbors/controller clients; runs discovery (5 ports for unseeded targets), remote discovery (5 ports for controller remote hosts), then remaining port table for alive hosts; records minimum latency; resolves names only in active mode; merges neighbor MACs and controller MACs/names/networks; classifies type; builds sorted host list and stats (`242-516`).
- **`net.py`**: `/usr/bin/ip -j -4` wrapper. `_run_capped` uses `subprocess.Popen` with `stdin=DEVNULL`, `stderr=DEVNULL`, incremental `select`/`read1` under 3.0 s timeout and 4 MiB cap, kills on overflow/timeout/nonzero; `_ip_json` parses UTF-8 JSON (`10-74`). Parsers: `interfaces` (`ip -j -4 addr show`; up, non-loopback; max 64 interfaces, 8 addr entries each; IPv4 and prefix 0–32; name 32 chars), `default_gateways` (`route show default`; max 8; valid IPv4 gateway; dev 32 chars), `neighbors` (`neigh show`; max 1024; lowercase MAC 17 chars, dev 32, first state upper 16) (`77-151`). `scannable` allowlist and `network_window` collapse/truncation (`154-194`).
- **`machine.py`**: `/proc/net/{tcp,tcp6,udp,udp6}` parser (max 65,536 lines/file; hex IPv4 byte reversal, IPv6 32-bit word reversal, IPv4-mapped unwrapping; state mapping; UDP bound/connected; local/remote endpoint port validation) (`18-114`). `socket_owners` walks `/proc` entries (max 8,192) owned by euid, lists at most 2,048 fds per process, reads symlink targets `socket:[inode]`, reads `/proc/<pid>/comm` max 64 chars, first-PID-wins map (`117-171`). `_scope` maps unspecified/loopback/specific/unknown; `_remote_kind` maps loopback/local CIDR/private-or-link-local-or-CGNAT/internet (`174-202`). `_resolve_names` daemon-thread PTR for at most 24 remote IPs with 2.0 s deadline (`205-235`). `machine_snapshot` caps listeners 256 and connections 512 (preserving truncation counts), sorts listeners by `(port, proto)` and connections LAN-first/process/IP/port, classifies TLS state sockets, attaches remote names, returns hostname/stats (`238-315`).
- **`services.py`**: fixed 52-entry TCP port→`(service, class)` map (classes `remote`, `web`, `file`, `print`, `media`, `iot`, `db`, `mail`, `infra`); discovery ports `[443, 80, 22, 445, 53]`; `ALL_PORTS` sorted; `describe`; UDP service names for machine view; `describe_socket` maps UDP known to class `infra` and unknown to protocol name/`unknown` (`8-93`).
- **`classify.py`**: evidence-only device typing; gateway → `router`; self → DMI chassis type (`laptop`/`desktop`/`computer`); hostname tokens for routers/laptops/desktops/phone/tablet/cameras/consoles/NAS/TV/IoT/printer; port-evidence rules (554 camera without PC services, 9100 printer, 1883/8883/5683 IoT, 445+548+5000/5001 NAS, vendor+8009/7000/8060 TV, Microsoft OUI without Windows ports console); vendor fallback computer/unknown (`12-112`).
- **`identity.py`**: read kernel hostname, `/sys/class/dmi/id/product_name` (with ARM devicetree model fallback), `sys_vendor`; strip junk OEM placeholders; printable-only, 63-char cap; label = hostname or model or `This machine` (`14-60`).
- **`names.py`**: mDNS PTR codec; one-question QU query; compression-pointer parsing depth max 24; parse at most 64 questions / 128 answers, type 12 PTR only, names max 63; `mdns_reverse_names` handles at most 64 IPs, caps window to 1.2 s, binds 5353+multicast if available with ephemeral fallback, socket timeout 0.15, max 512 received packets, max packet 9,000 bytes (`15-157`).
- **`unifi.py`**: config file security and env parsing (`_parse_env` handles `#` comments whole-line, optional `export`, matching quotes, max 64 lines; `_read_private_file` max 4,096 bytes; `_credential_fd_error`; `load_config` path order/fallback/errors), host validation (`_valid_host`), bounded HTTPS client (`_NoRedirect`, `_get_json` with 2 MiB+1 cap, no proxies, TLS context, X-API-KEY header, sanitized exceptions), normalizers (`_client`, `_network`), `controller_census` (whole-census timeout, first request failure → error, second failure → no network labels, caps, dedup), `network_for_ip` (`39-359`).
- **Entry shims:** `port_doctor.py` shebang `/usr/bin/python3 -I`, `sys.dont_write_bytecode=True`, inserts its directory on `sys.path`, calls `scanner.main` (`port-doctor.py:1-11`). `port_doctor/__main__.py` supports `python -m port_doctor` (`1-4`).

### 2.4 External commands, files, sockets, and dependencies

- **Python runtime:** standard library only; packaging test enforces only allowed stdlib imports and `port_doctor` (`tests/test_packaging.py:98-109`). README requires Python 3.11+ and `iproute2` (`README.md:109-113`). Tested here on Python 3.14.10.
- **External executable:** `/usr/bin/ip` invoked as `ip -j -4 addr show`, `ip -j -4 route show default`, `ip -j -4 neigh show` (`net.py:10`, `67-69`, `79`, `109`, `130`).
- **Files read:** `/proc/net/tcp`, `/proc/net/tcp6`, `/proc/net/udp`, `/proc/net/udp6`; `/proc/<pid>/stat` metadata via `os.stat`, `/proc/<pid>/fd` symlinks, `/proc/<pid>/comm` (`machine.py:15`, `117-171`, `247-250`); `/sys/class/dmi/id/product_name`, `/sys/class/dmi/id/sys_vendor`, `/sys/class/dmi/id/chassis_type`, `/sys/firmware/devicetree/base/model` (`identity.py:46-53`, `classify.py:12-18`); optional UniFi config files (`unifi.py:44`, `157-163`).
- **Network endpoints/sockets:** bare TCP connects to host IPv4 + fixed ports via `socket(AF_INET, SOCK_STREAM)` (`scan.py:44-57`); UDP mDNS to `224.0.0.251:5353` (`names.py:15-16`, `121-154`); system resolver PTR via `socket.gethostbyaddr` (`scan.py:100-107`, `machine.py:216-223`); optional HTTPS to validated private controller IP (`unifi.py:204-225`).
- **Files writes:** none by design; `-B`/`dont_write_bytecode` prevents `.pyc` when invoked through intended launcher; no state files/temp files/cache (`SECURITY.md:58-60`, `port-doctor.py:6`).

### 2.5 Exact JSON payload schemas exchanged with QML

All output is one compact JSON object on stdout (`scanner.py:94`). QML checks the envelope error/required collection fields (`Panel.qml:126-142`, `217-234`).

**LAN payload — `mode: "lan"` (`scanner.py:22-51`; `scan.py:497-515`)**

| Field | Schema / values |
|---|---|
| `version` | number, `1` |
| `mode` | `"lan"` |
| `scannedAt` | ISO-8601 local timezone string with seconds (`scanner.py:18-19`) |
| `error` | `null` or string (truncated 200 chars) |
| `profile` | `"standard"` or `"quick"` |
| `identity` | `{hostname: string, model: string, manufacturer: string, label: string}` (`identity.py:55-60`; fallback `{"hostname":"","model":"","manufacturer":"","label":"This machine"}` `scanner.py:38-40`) |
| `network` | `{cidr: string, ifname: string, selfIp: string, gateway: string, truncated: bool, passiveOnly: bool, note: string}` (`scan.py:289-291`, `316-320`); error fallback has `cidr/ifname/selfIp/gateway=""`, `truncated:false`, `passiveOnly:true`, `note:"scan failed"` (`scanner.py:41-43`) |
| `controller` | `{configured: bool, host: string, site: string, clients: number, error: string|null}` (`scan.py:499-505`); error fallback `configured:false, host:"", site:"", clients:0, error:null` (`scanner.py:44-45`) |
| `hosts` | array of Host objects, sorted by IPv4 octets (`scan.py:456-457`); max 384 active rows (≤256 local targets + ≤128 remote) plus no extra offline rows in payload |
| `stats` | `{targets: int, hostsUp: int, openPorts: int, scanMs: int, discoveryMs: int, controllerMs: int, deadlineHit: bool}` (`scan.py:507-515`) |

**Host object in `hosts` (`scan.py:478-494`)**

| Field | Schema / semantics |
|---|---|
| `ip` | IPv4 string |
| `hostname` | PTR/mDNS name, else controller name, else `""`; self-hostname backfilled from identity by `scanner.lan_payload` (`scanner.py:28-35`); max 63 for resolved/controller names |
| `mac` | lowercase MAC from neighbor table or controller, else `""` (`scan.py:469`) |
| `macPrivate` | bool; locally administered MAC bit (`scan.py:470-473`) |
| `vendor` | string from baked-in OUI map or `""` (`scan.py:224-229,483`) |
| `isSelf` | bool (`scan.py:484`) |
| `isGateway` | bool (`scan.py:485`) |
| `via` | `"unifi" \| "scan" \| "neigh" \| "self" \| "route"` (`scan.py:428-440`) |
| `latencyMs` | number rounded to 1 decimal or `null` (`scan.py:424-427,442`) |
| `ports` | array of `{port: int, proto: "tcp", service: string, class: string}`, sorted by port (from `sorted(states.items())` at `scan.py:443-445`), only `state == "open"`, capped `MAX_PORTS_PER_HOST=64` (`scan.py:26,443-445`, `services.py:72-77`); quick profile only includes open ports among `DISCOVERY_PORTS` (`scanner.py:26-27`) |
| `network` | controller client network label or subnet-derived controller network name, else `""` (`scan.py:474-477`) |
| `vlan` | int `0..4094` or `null` (`scan.py:474-477`, `unifi.py:242-252`) |
| `remoteNet` | bool: true when local target set non-empty and IP is outside it (`scan.py:491`) |
| `type` | device type from `classify.classify`: `router`, `laptop`, `desktop`, `computer`, `nas`, `raspberry-pi`, `printer`, `camera`, `tv`, `phone`, `tablet`, `console`, `iot`, `unknown` (`scan.py:493`, `classify.py:40-112`) |

**Machine payload — `mode: "machine"` (`scanner.py:54-79`; `machine.py:305-314`)**

| Field | Schema / values |
|---|---|
| `version` | number, `1` |
| `mode` | `"machine"` |
| `scannedAt` | ISO-8601 local timezone string |
| `error` | `null` or string ≤200 chars |
| `identity` | same 4-field identity object; error fallback same placeholder object (`scanner.py:58,71-73`) |
| `hostname` | kernel hostname, max 63 chars (`machine.py:306`); error fallback `""` (`scanner.py:74`) |
| `listeners` | array of Listener objects, sorted `(port, proto)`, capped 256 (`machine.py:289,294-297`) |
| `connections` | array of Connection objects, sorted LAN-first then process/IP/port, capped 512 (`machine.py:290-297`) |
| `stats` | `{listeners: int, connections: int, truncatedListeners: int, truncatedConnections: int}` (`machine.py:309-314`; error fallback zeros `scanner.py:77-78`) |

**Listener object (`machine.py:267-275`)**: `{proto: "tcp"|"tcp6"|"udp"|"udp6", port: int, bind: string, scope: "all interfaces"|"loopback only"|"one interface"|"unknown", process: string (comm or ""), pid: int|null, service: string, class: string}`.

**Connection object (`machine.py:280-287`, `303`)**: `{proto: "tcp"|"tcp6"|"udp"|"udp6", state: string, localIp: string, localPort: int, remoteIp: string, remotePort: int, remoteKind: "lan"|"private"|"internet"|"loopback"|"unknown", process: string (comm or ""), pid: int|null, remoteName: string (PTR name or "")}`. TCP state strings are `established`, `syn-sent`, `syn-recv`, `fin-wait1`, `fin-wait2`, `time-wait`, `close`, `close-wait`, `last-ack`, `listening`, `closing`, or `state-<hex>`; UDP is `bound` or `connected`; TCP `close`/`time-wait` rows are omitted (`machine.py:27-32,85-91,267-287`).

**Internal UniFi census shape (input to `scan_lan`, not emitted directly) (`unifi.py:275-283`, `scan.py:299-300`)**: `{configured: bool, host: string, site: string, error: string|null, clients: [{ip, mac, name, network, vlan}], networks: [{name, vlan, subnet}]}`. `scan_lan` turns it into the final `controller` summary above. On a controller error, scanner synthesizes `{configured:true, host:"", site:"", error:<sanitized or "controller read exceeded its time budget">, clients:[], networks:[]}` or `{configured:false,...}` for falsy return (`scan.py:336-370`).

**QML intake assumptions:** LAN requires `payload.hosts`; machine requires `payload.listeners`; `payload.error` aborts update; missing `network/stats/identity/controller/connections` default to `{}`/`[]` (`Panel.qml:126-142`, `217-234`). `Host` fields default defensively in views (`|| ""`, `|| []`, `|| "unknown"`), but fields are expected to match the schema above.

### 2.6 Error handling, boundaries, and security architecture

- Backend exceptions are enclosed at CLI payload level with 200-char truncation (`scanner.py:36-49`, `69-78`); controller exceptions are normalized to fixed messages or budget string (`scan.py:342-355`, `unifi.py:310-319`); worker exceptions in probes are ignored per result (`scan.py:77-79`); resolver exceptions swallowed (`scan.py:101-104`, `machine.py:217-220`); read-only parsers degrade to empty lists on malformed input (`net.py:80-104`, `machine.py:62-97`).
- QML watchdogs explicitly guard stuck resolver/controller threads: panel `Timer` for LAN 16 s, machine 5 s; on trigger sets failure and calls `Process.signal(9)` (`Panel.qml:75-108`). Python deadline is 11 s (LAN) with bounded in-flight connect teardown adding at most 0.3 s (`scan.py:20-21`, `SECURITY.md:64-69`); machine has 2.0 s resolver deadline (`machine.py:25,205-235`).
- Backend timeout/bounds design is covered in section 7; security rules are covered in 1.6 and 3.2.

---

## 3. Host dependencies on Omarchy/Quickshell and shimming surface

### 3.1 Exact imports, types, properties, and APIs used

| Location | Import / host API | Actual use |
|---|---|---|
| `Panel.qml:1-6` | `QtQuick`, `Quickshell`, `Quickshell.Io`, `qs.Commons`, `qs.Ui`, `Palette.js` | Root/plugin shell and process layer |
| `Panel.qml:8-13` | `Panel` root, `moduleName`, `ipcTarget`, inherited `bar`, `bar.fontFamily`, `Style.font.family` | `moduleName: "kb2uka.port-doctor"`, `ipcTarget: "kb2uka.port-doctor"`; `fontFamily` picks `bar.fontFamily` when `bar` truthy else `Style.font.family` (`13`) |
| `Panel.qml:20-22` | `setting(key, default)` | `setting("scanIntervalSec", 300)`; numeric value finite and clamped 30–3600 else 300, multiplied to ms |
| `Panel.qml:61-98` | `Process` and `StdioCollector` from `Quickshell.Io` | `running`, `command`, `stdout: StdioCollector { waitForEnd: true; onStreamFinished: ... text }`, `stderr` collector, `onStreamFinished`; `lanProcess.signal(9)` / `machineProcess.signal(9)` kill (`82`, `106`) |
| `Panel.qml:120`, `254`, `261`, `266`, `291` | Host `Panel` lifecycle/state | `root.opened` (machine timer + FloatingWindow visibility), `root.toggle()` on bar left-click, `root.close()` on window close / AppView close |
| `Panel.qml:241-256` | `BarIconButton` | `anchors.fill`, `bar: root.bar`, `text: "\u{F0317}"`, `active`, `tooltipText`, `onPressed: function(buttonCode)`; compares `buttonCode === Qt.RightButton` |
| `Panel.qml:258-267` | `FloatingWindow` | `id`, `title`, `visible: root.opened`, `implicitWidth`, `implicitHeight`, `minimumSize: Qt.size(1080,680)`, `color: P.background`, `onVisibleChanged` |
| `Panel.qml:295-298` | External QML call hook | `setPage(page)` mutates `AppView.page`; used by UI test host |
| `AppView.qml:1-4`, `13` | `QtQuick`, `QtQuick.Controls`, `qs.Commons`, `Palette.js` | `Style.font.family` as default for `fontMono`; `Panel` always passes `root.fontFamily` so this is a fallback/default only (`Panel.qml:271`) |
| `AppView.qml:48-58` | `Keys` | Escape, Ctrl+F, Ctrl+R; `TextInput.forceActiveFocus()` through TopBar `focusSearch()` (`TopBar.qml:25`) |
| All other QML | `QtQuick`, `QtQuick.Controls`, local `Palette.js` | `Rectangle`, `Row`, `Column`, `Flow`, `Item`, `Flickable`, `Canvas`, `Repeater`, `Text`, `TextInput`, `MouseArea`, `ScrollBar`, `SequentialAnimation`, `NumberAnimation`, `RotationAnimation`, `Behavior`/`ColorAnimation`, `Timer`, `QtObject`; no QtQuick.Layouts, no Kirigami, no C++ plugins |
| `tests/ui/native-parse.sh:129-148` | `ShellRoot` test host | Wraps `Deck.Panel`, calls `plugin.open()`, `plugin.setPage(...)`, `plugin.close()`, `Qt.quit()` |
| `manifest.json` | Omarchy plugin manifest | bar-widget entry and settings schema |

- No `IpcHandler`/IPC route is declared in this repo; `ipcTarget` is only assigned on the Panel root (`Panel.qml:11`). Any host IPC wire-up is therefore external to the plugin.
- `Panel` and `BarIconButton`/`FloatingWindow` are inferred to come from `qs.Ui`/`qs.Commons`/Quickshell as host types; because the file imports all namespaces, the exact symbol-to-module mapping should be confirmed against the target Omarchy Shell version.
- `fontFamily` is used as `fontMono` throughout the window for IP addresses, ports, times, glyphs, and Nerd Font icons; `P.sans = "Noto Sans"` is hardcoded for sans-serif text (`Palette.js:23`, `AppView.qml:271`, `Panel.qml:13`).

### 3.2 What must be shimmed outside Omarchy Shell (Plasma 6 target)

1. **`Panel` root and lifecycle:** replace `Panel` with a Plasma 6 host wrapper (plasmoid/applet or standalone Qt Quick window + tray item) that provides `moduleName`/`ipcTarget` (or drops harmless metadata), `bar` (`fontFamily`), `opened`, `open()`, `close()`, `toggle()`, and the `setting()` lookup; QML bindings depend on `opened` changing for machine polling and window visibility (`Panel.qml:110-124`, `258-267`). Keep `setPage(page)` (or equivalent) if the native test harness is to be ported.
2. **Settings:** map `setting("scanIntervalSec", 300)` to KConfig/KConfigXT/config page; preserve type integer, default 300, min 30, max 3600, step 30 (`manifest.json:21-25`, `Panel.qml:19-22`), and reactively recompute `pollMs` if the setting changes. `profile` is currently volatile QML state, not a host setting (`Panel.qml:33`, `288`).
3. **Bar button/tooltip:** replace `BarIconButton` with a tray/panel icon element exposing `text` (Nerd Font glyph), `active`, `tooltipText` (QML `ToolTip` or Plasma tooltip), and left-click toggle vs right-click LAN rescan (`Panel.qml:241-256`). Map cursor/active semantics and ensure clicking the panel icon opens the window without stealing focus unexpectedly.
4. **Window:** replace `FloatingWindow` with Plasma 6 `PlasmaCore.Dialog` or a Qt Quick `Window`/Kirigami window; map `title`, `visible`, `implicitWidth:1280`, `implicitHeight:820`, `minimumSize:1080×680`, `color:#0b0f14`, and `onVisibleChanged` close behavior (`Panel.qml:258-267`). QtQuick `Window` uses `minimumWidth`/`minimumHeight` rather than `minimumSize`; a shim must translate. Wayland/layer-shell and focus behavior (panel popup vs independent window) needs a host decision.
5. **Process runner:** `Process` + `StdioCollector` are Quickshell.Io types with no drop-in QtQuick equivalent. Implement a small C++/QML service (e.g. `QProcess` wrapper emitting `finished(stdout, stderr, exitCode)`) or a host plugin exposing the same `running`/`command`/`stdout`/`stderr`/`signal` semantics. Preserve absolute command `/usr/bin/python3 -I -B <plugin-dir>/port-doctor.py lan|lan-quick|machine`, `waitForEnd`-style complete stdout collection, stderr logging, non-overlap guard, and 16 s/5 s kill watchdogs (`Panel.qml:49-108`). Also consider checking exit code/payload parse together; current QML ignores exit code.
6. **`qs.Commons` / `Style` in `AppView.qml`:** either shim `Style.font.family` to the bar’s mono/Nerd Font family or remove the `qs.Commons` import and change the default at `AppView.qml:13` to `"monospace"` (or a chosen font family); `fontMono` is always injected by `Panel.qml:271`.
7. **Path resolution:** `Panel.qml:17-18` computes `scannerPath` from `Qt.resolvedUrl("port-doctor.py")` by stripping leading `file://` then `decodeURIComponent`. Under a KPackage/qrc load where `resolvedUrl` is `qrc:/...`, this breaks (`QFile`/`QProcess` path needs translation), and installed `/usr/share/...` paths must be resolved. Keep backend files on disk as real files rather than qrc resources, or add a host-provided path property.
8. **Manifest/metadata and UI tests:** `manifest.json` is Omarchy-specific schema; translate to Plasma package metadata and KConfig schema. `tests/ui/native-parse.sh` copies `/usr/share/omarchy/shell/{Ui,Commons}`, runs `weston`, and invokes `quickshell -p`; those dependencies and `ShellRoot` must be replaced or supplied by a Quickshell-capable test environment (`tests/ui/native-parse.sh:1-6,128-182`; `tests/ui/native-run.py:8-27`).
9. **Nerd Font/Noto Sans provisioning:** choose and package/require a mono Nerd Font family for bar and UI glyphs; install/require `Noto Sans` for `P.sans`; decide fallback for missing glyphs. `fontMono` flows from `bar.fontFamily`/`Style.font.family`; child components default to literal `"monospace"` (`TopBar.qml:8`, `Sidebar.qml:10`, etc.; `DeviceIcon.qml:10,16`). `DeviceIcon` uses `Text.NativeRendering` (`DeviceIcon.qml:18`), so renderer differences may affect pixel parity.

### 3.3 Palette/theme and glyph handling

- `Palette.js` is a `.pragma library` JS file with static, dark-only variables; no theme/system color queries and no light/high-contrast variant. Values (`Palette.js:6-21`): background `#0b0f14`, sidebar `#080d12`, surface `#12181f`, raised `#1a222c`, hover `#161e27`, border `#1f2832`, borderStrong `#2b3744`, text `#e9edf2`, secondary `#8b98a5`, muted `#5f6b77`, accent `#e07a3a`, accentSoft `#3a2a1e`, teal `#3aa99a`, blue `#4a90c2`, green `#46a36e`, red `#c2554a`. `sans = "Noto Sans"` (`23`), `radius = 6` (`24`), unused `gap = 12` (`25`).
- `P.alpha(hex, a)` accepts a 6-digit hex string or an object with `.r/.g/.b` and returns `Qt.rgba`; `P.classColor(klass)` returns canvas-safe `Qt.rgba` values for `remote`, `web`, `media`, `file`, `print`, `iot`, `db`, `mail`, `infra`, default gray (`Palette.js:27-53`); `P.ageText(iso)` returns `never`, `just now`, `Ns ago`, `N minute(s) ago`, `N hour(s) ago` with no day/hour cap (`55-68`).
- Additional hard-coded colors outside Palette: scan button label/icon `#10151b` (`Sidebar.qml:259,267`), local map link `#3c5268` (`TopologyView.qml:142`), `StatusDot` online `#46a36e`/offline `#5f6b77` (`StatusDot.qml:10`), `DeviceIcon` default ink `#8b98a5` (`DeviceIcon.qml:8`). PortBadge uses `P.accentSoft`/`P.alpha(P.border,0.45)` (`PortBadge.qml:18`).
- **Glyph resolution (installed Nerd Font mapping; MDI codepoints are stable but verify target Nerd Fonts version):**

| Codepoint | Resolved MDI name | Use / comment | Location |
|---|---|---|---|
| `U+F0317` | `md-lan` | Panel bar icon; DeviceIcon `router`; Sidebar `Network Map` | `Panel.qml:245`, `DeviceIcon.qml:22`, `Sidebar.qml:24` |
| `U+F0349` | `md-magnify` | TopBar search | `TopBar.qml:86` |
| `U+F0450` | `md-refresh` | TopBar refresh; Machine refresh | `TopBar.qml:136`, `MachineView.qml:103` |
| `U+F034D` | `md-map` | Topology Map mode | `TopBar.qml:224` |
| `U+F0279` | `md-format_list_bulleted` | Topology List mode | `TopBar.qml:225` |
| `U+F04BA` | `md-sort` | Topology Table mode — **not `md-table` (`U+F04EB`)** | `TopBar.qml:226` |
| `U+F0379` | `md-monitor` | DeviceIcon desktop/computer; Sidebar Devices | `DeviceIcon.qml:24-25`, `Sidebar.qml:25` |
| `U+F030D` | `md-keyboard_backspace` | DeviceIcon `nas` — **comment says `server-network`; actual `md-server_network` is `U+F048D`** | `DeviceIcon.qml:26` |
| `U+F048B` | `md-server` | DeviceIcon server | `DeviceIcon.qml:27` |
| `U+F043F` | `md-raspberry_pi` | DeviceIcon raspberry-pi | `DeviceIcon.qml:28` |
| `U+F042A` | `md-printer` | DeviceIcon printer | `DeviceIcon.qml:29` |
| `U+F07AE` | `md-cctv` | DeviceIcon camera | `DeviceIcon.qml:30` |
| `U+F0502` | `md-television` | DeviceIcon tv | `DeviceIcon.qml:31` |
| `U+F011C` | `md-cellphone` | DeviceIcon phone | `DeviceIcon.qml:32` |
| `U+F04F6` | `md-tablet` | DeviceIcon tablet | `DeviceIcon.qml:33` |
| `U+F0297` | `md-gamepad_variant` | DeviceIcon console | `DeviceIcon.qml:34` |
| `U+F07D0` | `md-home_assistant` | DeviceIcon iot (comment `home-automation`) | `DeviceIcon.qml:35` |
| `U+F0FB0` | `md-devices` | DeviceIcon default | `DeviceIcon.qml:36` |
| `U+F0528` | `md-tooltip_text` | Sidebar Open Ports (semantic mismatch; check intended icon) | `Sidebar.qml:26` |
| `U+F004B` | `md-arrow_down_drop_circle_outline` | Sidebar Services (semantic mismatch) | `Sidebar.qml:27` |
| `U+F0322` | `md-laptop` | Sidebar This Machine; DeviceIcon laptop | `Sidebar.qml:28`, `DeviceIcon.qml:23` |
| `U+F0499` | `md-shield_outline` | Sidebar Vulnerabilities | `Sidebar.qml:29` |
| `U+F02DA` | `md-history` | Sidebar History | `Sidebar.qml:30` |
| `U+F0493` | `md-cog` | Sidebar Settings | `Sidebar.qml:31` |
| `U+F0437` | `md-radar` | Sidebar brand | `Sidebar.qml:41` |
| `U+F040A` | `md-play` | Sidebar Scan Network (semantic mismatch; looks like play, not scan) | `Sidebar.qml:258` |
| `U+21C5` | literal `⇅` | Sidebar scan profile toggle | `Sidebar.qml:202` |

Nerd Font mapping was confirmed using the locally installed `MesloLGLDZ Nerd Font Mono` glyph names; if the target CachyOS package ships a different/older Nerd Fonts release, verify all codepoints. The semantic mismatches (`U+F030D`, `U+F04BA`, `U+F0528`, `U+F004B`, `U+F040A`) are code-level parity issues, not merely font availability issues.

---

## 4. Test suite, coverage, and execution status

### 4.1 Test inventory (126 Python tests)

| Test file | Count | Coverage summary / key citations |
|---|---:|---|
| `tests/test_scan.py` | 21 | Fake-network LAN scan composition: host roles/ports/vendor/names, refused-still-alive, passive no-probe, deadline bound, gateway seeding, discovery answer merge/no re-probe, resolver regression, unscannable gateway, VPN vs LAN interface ranking, link-local passive, controller merge/remote labels/caps/sleeping local/filtered remote presence, passive no-controller, controller failure isolation, slow-controller budget, malformed MAC, falsy controller, thread-creation failure (`43-407`) |
| `tests/test_unifi.py` | 40 | Config parsing/absent/public/hostname/link-local/missing key/shared path; private-file security (0600/0400, group/other bits, symlinks including dangling, directory, FIFO nonblocking/fstat, foreign UID, no reads before validation, bounded config, descriptor replacement, FD closure, fallback precedence, override); census normalization, API-key header, error isolation, 512-client cap, 2 MiB response rejection, network lookup, malformed MAC, non-list data, host revalidation (`89-752`) |
| `tests/test_unifi_transport.py` | 7 | Real HTTP handler chain via in-memory transport: no credential forwarding on 301/302/303/307/308 redirects, env proxy ignored, TLS verification default/explicit opt-out/context values, API key absent from errors, HTTP 401 sanitized/closed (`18-131`) |
| `tests/test_machine.py` | 9 | Fabricated `/proc` tree: listener parsing/scope/ownership, machine payload LAN CIDRs, connection kinds/sort/names, empty proc, CLI machine smoke, invalid CLI modes, profiles, IPv4-mapped IPv6, CGNAT classification (`43-203`) |
| `tests/test_names.py` | 9 | mDNS name codec roundtrip, pointer, loop rejection, truncated label, PTR answer, unrelated answers, garbage, query shape, empty input (`23-70`) |
| `tests/test_net.py` | 8 | `ip -j` parsers, scannable allowlist, `/24`, wide prefix collapse, `/30`, `/32` windows (`35-102`) |
| `tests/test_identity.py` | 6 | DMI product/vendor, devicetree fallback, junk strings, label fallbacks, caps/printable, missing sysfs (`27-79`) |
| `tests/test_classify.py` | 6 | Gateway/self, vendor rules, hostname rules, port rules, RTSP exception, unknown stays unknown (`15-71`) |
| `tests/test_services.py` | 5 | Valid TCP range, known classes, discovery subset, sorted `ALL_PORTS`, known/unknown describe (`8-34`) |
| `tests/test_scanner.py` | 3 | LAN identity/self-hostname backfill, scan-error fallback shape, machine identity (`31-75`) |
| `tests/test_packaging.py` | 12 | No agent instruction files tracked/gitignored; manifest required keys/identity/entry point/default section/version parity/docs/preview; no `shell=True`/`os.system`/`os.popen`; stdlib-only import allowlist; QML `Panel.qml` PlainText check (`19-121`) |

### 4.2 Executed unit test command and result

Command, run from the repository root (with bytecode writing disabled to avoid touching the checkout):

```
PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s tests -p 'test_*.py' -v
```

- Python: `Python 3.14.10`
- Result: **`Ran 126 tests in 2.447s` — `OK`**
- Saved log from the run: `/tmp/opencode/port-doctor-unittest.log`
- Working tree after analysis: clean (`git status --short --untracked-files=all` returned no output); generated `__pycache__` files from ad-hoc checking were removed.
- No packages were installed; no network access was used by the tests (all network touches are injected/faked).

### 4.3 Native QML UI tests (`tests/ui/*`)

- `tests/ui/native-parse.sh` (182 lines) is a host-dependent integration smoke test, not a Python unit test. It copies `./*.qml` and `./*.js` into a temp harness, replaces `port-doctor.py` with a Python fixture stub emitting canned LAN (`8` hosts, `9` open ports, controller enabled) and machine (`3` listeners, `3` connections) payloads, copies `/usr/share/omarchy/shell/{Ui,Commons}`, writes a `ShellRoot` QML harness that wraps `Deck.Panel` and cycles through all pages on 400 ms timers (`open` at 500 ms, `devices` 1100, `ports` 1500, `services` 1900, `machine` 2300, `watch` 2700, `history` 3100, `settings` 3500, `topology` 3900, `close` 4300, `Qt.quit` 4600) (`tests/ui/native-parse.sh:19-148`). It launches headless `weston` (`1500×1000`, pixman renderer, kiosk shell) on Wayland, runs `QT_QPA_PLATFORM=wayland python3 tests/ui/native-run.py <harness> <log>` (`tests/ui/native-parse.sh:149-182`). `native-run.py` launches `quickshell -p <harness> --no-color`, enforces a 30 s exit deadline, fails on nonzero exit (`tests/ui/native-run.py:8-27`). The shell test asserts log contains `Configuration Loaded` and contains none of `ERROR|ReferenceError|TypeError|is not a type|Cannot assign|Required property` (`tests/ui/native-parse.sh:180-182`). Optional `WESTON_ROOT` path uses bwrap to overlay Weston libraries read-only (`153-169`).
- **Status here:** not run because this machine lacks the host stack: `quickshell`, `weston`, and `qs` are not on `PATH`, and `/usr/share/omarchy/shell` is absent. Running it would also create `.artifacts/feat_port_doctor` inside the repo, so it was left unexecuted to respect the no-modification constraint. Its fixture stub is valuable as a schema/golden example for a Plasma test harness (notably it includes port `11434` / class `dev`, which is not in the backend’s 52-port table).

### 4.4 Coverage gaps and test observations

- QML behavior has no automated assertions for layout, sizes, colors, interactions, keyboard shortcuts, selection, filters, search scope, error states, timer cadence, process killing, or glyph rendering; the UI test only detects QML load/runtime errors while cycling pages with fixture data.
- `test_packaging.py:111-121` claims to check every raw `Text` block but only reads `Panel.qml`; all current QML `Text` blocks do use `Text.PlainText` (verified by wider inspection), but the guard would miss future regressions in other files.
- No tests assert `NAME_THREADS` or `scan.py`'s thread count, passive-mode `ip` call count, actual worst-case probe counts, `panel` watchdog timeouts, `pollMs` clamping, or UI poll cadence.
- No tests cover the `WatchView` watch rules, `classColor`/Palette helpers, `applyLan` offline retention/2-hour expiry, history cap, search filtering, or `Panel` JSON parsing failure behavior.
- Backend tests monkey-patch module globals (`net.neighbors`, `scan.scan_lan`, etc.) and depend on Linux `/proc`/`ip` assumptions; they are fast (2.447 s total) and hermetic.

---

## 5. UI/UX parity surface

### 5.1 Window, breakpoints, and layout geometry

| Surface | Exact values | Citation |
|---|---|---|
| Window | Initial/implicit `1280×820`; minimum `1080×680`; title `Port Doctor`; background `#0b0f14` | `Panel.qml:258-265` |
| Main columns | Sidebar + 1 px border + content; sidebar width `56` when window `<940`, `168` when `<1160`, else `196`; `compact = width <1160`; `rail = width <940` | `AppView.qml:108-136` |
| Top bar | Total height `104` = `56` identity/search row + `48` tab row; 1 px separator below; scan progress line `2` when scanning | `TopBar.qml:34,40,164`, `AppView.qml:158-186` |
| Top bar search | Height `32`, radius `6`, width `min(300, max(180, width*0.28))`, x = `actions.left - 10`; icon `13 px`; text/placeholder `12 px`; text left inset `32` and width `parent.width-42` | `TopBar.qml:69-114` |
| Top bar actions | Refresh square `32×32`, radius `6`; right margin `14`, spacing `6`; icon `14 px`; rotates `1000 ms` | `TopBar.qml:116-158` |
| Top bar tabs | Row x `20`, spacing `22`, height `48`; label `13 px`; underline `2 px`; tab hit area `label implicitWidth × 48`; tabs only 4 pages | `TopBar.qml:161-212` |
| Topology mode chips | Height `28`, width `label implicitWidth + 30`, radius `0`, no spacing; glyph `12 px`, label `11 px`; right margin `16` | `TopBar.qml:214-271` |
| Sidebar | Brand y `22`, glyph `26 px` normal / `22 px` rail; brand text x `58`, title `17 px`, tagline `10 px`; divider y `84`; nav x `12`, y `96`, width `parent.width-24`, spacing `2`, row height `38`; glyph `16 px` width `20`, label `12 px` | `Sidebar.qml:34-143` |
| Sidebar bottom | x `12`, width `parent.width-24`, bottom margin `16`, spacing `10`; profile box height `46`; scan button height `34`; labels `SCAN PROFILE`/`LAST SCAN` `10 px` bold letterSpacing `1.1` | `Sidebar.qml:145-283` |
| Page margins | Devices `18`; Topology map bottom table `14` inside, Topology table mode `16`; Ports/Services/Machine/History/Watch `18`; Settings `22`; Devices title row height `26` | `DevicesView.qml:14`, `TopologyView.qml:281,392`, `PortsView.qml:29`, `ServicesView.qml:38`, `MachineView.qml:50`, `WatchView.qml:69`, `HistoryView.qml:13`, `SettingsView.qml:21` |
| DeviceTable | Title row `26`; status chips height `24`, radius `12`, padding `18`; network chips height `24`; header height `34`, radius `4`; data rows height `42`; expanded detail strip height = content + `16`, x `34`; empty message top padding `24`; columns `0.16/0.22/0.14/0.24/0.11/0.13` | `DeviceTable.qml:69-76,92,129-131,141,184-186,222,284,429-436,485` |
| Topology map | Map area height `max(320, parent.height*0.58)`; bottom table remainder minus `10`; node diameter `52` (`64` big gateway/self); label block width `116`, top offset `nodeSize+5`; status dot `7×7` at `width-14, y=2`; ring radii formulas | `TopologyView.qml:102-110,160-196`, `268-290`, `44-83` |
| Topology list | Flickable, Flow x `20`, y `16`, width `parent.width-40`, spacing `12`; cards `168×118`, radius `6`; icon `30 px`; name width `148` | `TopologyView.qml:294-386` |
| Open Ports | Column margins `18`, spacing `10`; header `34`; rows `36`; columns `0.10/0.18/0.14/0.34/0.24` | `PortsView.qml:27-29,52-79,97-103` |
| Services | Column margins `18`, spacing `10`; cards width `min(330, max(240, flowWidth/3 - 10))`, height `92`, Flow spacing `10`; inner x `12`, y `10`, spacing `5` | `ServicesView.qml:36-39,70-94` |
| Machine | Column margins `18`, spacing `14`; refresh `26×26`; tiles width `(width-20)/3`, height `64`; mix bar `6` high radius `3`; side-by-side tables spacing `14`, inner margins `12`, row height `34`, radius `4`; listener text widths `52`, `80`, `parent.width-52-80-120-30`; connection widths `92`, `parent.width-92-70-30-30`, state `30` | `MachineView.qml:48-51,93-99,119-137,173-176,222-240,274,306,390,398-435` |
| Watch | Column margins `18`, spacing `12`; disclaimer `30` high; finding card height `54`, radius `6`; left column `42%` width, detail `50%`; status square `8×8` | `WatchView.qml:67-70,92-98,129-190` |
| History | Column margins `18`, spacing `10`; header `34`; rows `34`; columns `0.30/0.18/0.16/0.18/0.18` | `HistoryView.qml:11-14,36-62,80-85` |
| Settings | Column margins `22`, spacing `16`; heading `20 px`; profile cards `220×52`; dividers width `parent.width-44` | `SettingsView.qml:19-55,90,110,145` |
| Reusable tiny elements | `PortBadge` padding `14` horizontal / `4` vertical, radius `4`, font `10 px`; `StatusDot` `7×7`; `DeviceIcon` default `22 px`, actual sizes `14/30/44% of node` | `PortBadge.qml:15-29`, `StatusDot.qml:7-10`, `DeviceIcon.qml:9,17`, `DeviceTable.qml:301-306`, `TopologyView.qml:177-184,328-334` |

### 5.2 Colors and typography

- **Palette/color tokens:** see section 3.3 for the exact palette and extra hard-coded colors. `Palette.js:6-21` is the single source for most colors; `P.accent` is reserved for selection/primary action per comment (`Palette.js:16`). Hover uses `P.hover`; hover borders use `P.borderStrong`; selected chips use accentSoft/accent (status/network chip uses blue tint for network). Offline rows use `opacity 0.55` (`DeviceTable.qml:287`); disabled scan button uses `opacity 0.6` (`Sidebar.qml:250`).
- **Service class colors (`Palette.js:40-52`, exact `Qt.rgba` floats):** remote `(0.357, 0.553, 0.937)`, web `(0.247, 0.663, 0.486)`, media `(0.608, 0.549, 1.0)`, file `(0.898, 0.753, 0.482)`, print `(0.604, 0.655, 0.690)`, iot `(0.949, 0.471, 0.624)`, db `(0.949, 0.631, 0.329)`, mail `(0.400, 0.761, 0.820)`, infra `(0.647, 0.706, 0.988)`, default `(0.62, 0.67, 0.72, 1)`.
- **Typography families:** sans `Noto Sans` everywhere via `P.sans`; mono `fontMono` = `bar.fontFamily`/`Style.font.family`, with literal `"monospace"` defaults in standalone components; Nerd Fonts expected for glyphs, with `DeviceIcon` setting `renderType: Text.NativeRendering`. No bundled fonts.
- **Size/weight tokens by use (exact pixel sizes; all `font.weight` are `Normal`, `Medium`, or `DemiBold`; some labels use `font.bold: true`):**
  - Headings: Settings main `20 px DemiBold` (`SettingsView.qml:24-30`); page/top bar/brand titles `15 px DemiBold` (`TopBar.qml:49-56`, `PortsView.qml:34-40`, `ServicesView.qml:43-49`, `MachineView.qml:56-66`, `WatchView.qml:74-80`, `HistoryView.qml:18-24`, `DeviceTable.qml:95-102`), brand `17 px DemiBold` (`Sidebar.qml:52-58`), section headings `13 px DemiBold` (`SettingsView.qml:33-39,92-98,112-118,147-153`, `ServicesView.qml:105-111`).
  - Body/UI: tabs `13 px`; sidebar nav `12 px` Medium when selected else Normal (`Sidebar.qml:123-131`); buttons/profile labels `12 px` Medium/DemiBold; device/summary/body `12 px` Medium (`DeviceTable.qml:319-329`); service card count/settings copy/body `12 px`; secondary `11 px`; micro labels/tables `10 px`; map remote network label `9 px` (`TopologyView.qml:223-235`); max text is stat tile value `22 px DemiBold` (`MachineView.qml:144-151`), Settings heading `20 px`.
  - Mono: IPs and ports mostly `10–12 px` (`DeviceTable.qml:308-315`, `TopologyView.qml:200-210`, `PortsView.qml:141-150`, `MachineView.qml:284-293`, `TopBar.qml:49-56`); sidebar glyphs `16 px`, brand `26/22`, TopBar icons `12–14 px`, map/DeviceIcon sizes as above; History timestamps/values `11 px`; Machine identification line `10 px`.
  - Uppercase section/table headers use `10 px bold` plus `letterSpacing 0.8` (tables) or `1.1` (sidebar labels, Settings tiles/table headers) (`DeviceTable.qml:234-245`, `PortsView.qml:64-75`, `HistoryView.qml:48-59`, `Sidebar.qml:153-161,220-228`, `MachineView.qml:242-250,351-358`).
- **Window sizes / scaling:** all layout uses raw pixel sizes (no `dp`/scale tokens beyond Qt device pixel ratio); fixed minimum `1080×680`. Qt Quick default scaling applies via environment/Plasma, but none of the QML uses Kirigami units.

### 5.3 Responsive behavior and motion

- **Responsive changes:** sidebar width switches at 940 and 1160 px; TopBar search width scales with header width; Topology map geometry recalculates on width/height/mode/hosts changes and scales ellipse radii; Services card width scales by `flowWidth/3 - 10`; DeviceTable network chips and Services/Watch/Ports content use `Flow`/elision; Flickables with `StopAtBounds` and `ScrollBar.AsNeeded` for overflow (`AppView.qml:112,136`, `TopBar.qml:75`, `TopologyView.qml:44-95,107-110`, `ServicesView.qml:82`, `DeviceTable.qml:160-171,251-263`, etc.). No `ListView` virtualization; all rows/cards are `Repeater` delegates.
- **Animations:**
  - Scan progress runner: `NumberAnimation` 1100 ms each direction, infinite, `Easing.InOutQuad` (`AppView.qml:175-180`).
  - Refresh glyph: `RotationAnimation` 0→360, 1000 ms, infinite, running while scanning; resets rotation to 0 on stop (`TopBar.qml:140-147`).
  - Color transitions on tab labels/sidebar rows/scan button: 90 ms; DeviceTable rows, PortsView rows, ServicesView cards, HistoryView rows: 80 ms; Topology node border color: 90 ms (`TopBar.qml:190`, `Sidebar.qml:92,251`, `DeviceTable.qml:288`, `PortsView.qml:102`, `ServicesView.qml:88`, `HistoryView.qml:85`, `TopologyView.qml:175`).
  - No easing/transition on window open/close, page switches, map node positions/selection scaling, or scrollbars; no explicit animation for filter changes.
- **Cursor/hover:** clickable elements use pointing-hand cursor except refresh/scan buttons switch to arrow while scanning (`TopBar.qml:154`, `Sidebar.qml:279`); many non-clickable rows/cards (Ports/Services/History/Machine/Watch/Map cards) enable hover backgrounds for affordance only. No focus ring/keyboard navigation beyond the search `TextInput` and Ctrl shortcuts.

---

## 6. Reuse assessment for a CachyOS / KDE Plasma 6 rebuild

### 6.1 Can be reused near-verbatim

- **Python backend and its tests:** `port-doctor.py`, `port_doctor/*.py` are portable as-is on Linux with Python 3.11+, `/usr/bin/python3`, `/usr/bin/ip` (iproute2 with JSON support), `/proc`, `/sys/class/dmi/id`, and `/sys/firmware/devicetree/base` when applicable. They contain no Omarchy/Quickshell imports and were verified by all 126 unit tests. Keep the package layout intact because `port-doctor.py` adds its own directory to `sys.path` (`port-doctor.py:6-8`) and scans `port_doctor` imports. `tests/test_packaging.py` requires git metadata and repository files, so it applies to source checkouts more than installed Plasma packages.
- **Presentational QML (only QtQuick/QtQuick.Controls + Palette.js):** `Palette.js`, `DeviceIcon.qml`, `StatusDot.qml`, `PortBadge.qml`, `TopBar.qml`, `Sidebar.qml`, `DeviceTable.qml`, `DevicesView.qml`, `TopologyView.qml`, `PortsView.qml`, `ServicesView.qml`, `MachineView.qml`, `WatchView.qml`, `HistoryView.qml`, `SettingsView.qml`. They have no `qs.*` or Quickshell imports; put them in the same QML module directory and they should render/operate if QtQuick/QtQuick.Controls are available. (`QtQuick.Controls` is used for `ScrollBar` in several files; Plasma 6 uses Qt 6, so ensure the desired Controls style and QtQuick import versions.)
- **`AppView.qml`:** near-verbatim if `import qs.Commons` is removed and `property string fontMono: Style.font.family` is changed to `"monospace"` (or a host-injected font); `Panel` already passes `fontMono: root.fontFamily` (`AppView.qml:3,13`, `Panel.qml:271`). Its behavior and signals otherwise depend only on standard Qt Quick and the listed child components.

### 6.2 Needs a host shim or replacement

| Surface | Status | What a CachyOS/Plasma 6 port must provide |
|---|---|---|
| `Panel` root/lifecycle | Rewrite/shim | `moduleName`/`ipcTarget` optional; `bar` object with `fontFamily`; `opened` state; `open()/close()/toggle()`; `setting()`; tray icon lifecycle; `setPage` test hook (`Panel.qml:8-13,120,241-298`) |
| `qs.Commons` (`Style.font.family`, `setting`) | Shim | static mono/Nerd font family fallback and KConfig/config setting bridge; remove `Style` dependency from `AppView` if desired (`AppView.qml:3,13`, `Panel.qml:4,13,20`) |
| `qs.Ui` / `Quickshell.Io` (`Process`, `StdioCollector`) | Replace | C++/QML process runner with `QProcess`/equivalent; preserve command, full stdout collection, stderr warning, kill signal, non-overlap and 16 s/5 s watchdog semantics (`Panel.qml:61-108`) |
| `BarIconButton` | Replace | Panel/tray button with glyph `U+F0317`, active state, tooltip text, left toggle / right rescan (`Panel.qml:241-256`) |
| `FloatingWindow` | Replace | Window/popup with title, `visible`, `1280×820` implicit, `1080×680` minimum, background color, close-to-host behavior, Wayland focus (`Panel.qml:258-267`) |
| `manifest.json` / UI harness | Replace/adapt | Plasma metadata + KConfig schema; a Qt Quick test harness without Omarchy `ShellRoot`, `weston` assumption, or `/usr/share/omarchy/shell/{Ui,Commons}` copies (`manifest.json:1-28`; `tests/ui/native-parse.sh:1-6,128-182`) |
| `scannerPath` | Adapt | `Qt.resolvedUrl` + strip `file://` + `decodeURIComponent` only works for `file://` URLs; KPackage/qrc loads need a real installed path property (`Panel.qml:17-18`) |
| Nerd Font / Noto Sans | Provision/verify | Ensure installed mono Nerd Font family selected for `fontMono`/bar; `Noto Sans` for `P.sans`; bundle or declare package dependency; verify glyph mapping |

### 6.3 Tricky porting details (specific to this code)

- **Window/state coupling:** `FloatingWindow.visible` is bound to `root.opened`; `onVisibleChanged` calls `root.close()` if hidden while `opened`; the machine timer runs only while `opened`, while the LAN poll timer runs `running: true` always with `triggeredOnStart: true` (`Panel.qml:110-124,258-267`). A Plasma popup/window shim must preserve the distinction between “window open” and “host process running” and not accidentally make `opened` undefined/falsy (which would stop machine refresh) or always truthy (which would keep background polling).
- **Timers/background scanning:** LAN scan starts immediately at shell/plugin load (`triggeredOnStart: true`, `running: true`), every 300 s by default, even with no window open; machine spawns Python every 2.5 s while the window is open, even on non-machine pages (`Panel.qml:110-124`). For a Plasma applet, determine whether this background network polling should continue while the shell starts/panel hidden; strict parity says preserve, product expectations may differ.
- **Settings/profile:** `scanIntervalSec` is the only plugin setting and is host-provided (`manifest.json:21-25`, `Panel.qml:19-22`); `profile` is volatile and not persisted; Settings profile click changes immediate state but does not trigger a scan (`Panel.qml:288`, `SettingsView.qml:80-85`). A Plasma config page must not silently persist profile or alter clamp behavior. `setting()` is read in a binding; ensure config change emits a notify signal.
- **QML object identity quirks:** `applyLan` assigns `lastSeen = lastSeen` and `hostCache = hostCache` (`Panel.qml:202-203`) to trigger QML property change signals after mutating JS objects; rewriting state handling requires explicit change notification or signal-safe updates. `onNetworksPresentChanged` mutates filter binding (`DeviceTable.qml:23-27`).
- **Qt Quick Controls styling:** `ScrollBar` is used across views; Plasma 6’s Qt Quick Controls style may differ in width/handles/focus. Pin style or provide custom scrollbar for visual parity; QML imports lack version numbers and rely on runtime Qt 6 resolution.
- **`Qt.resolvedUrl` path:** ensure scanner invocation uses `/usr/bin/python3 -I -B` exactly (isolated mode ignores `PYTHONPATH` and writes no bytecode), and backend package files are installed adjacent to `port-doctor.py`. If packaging under `/usr/share/plasma/...` is read-only, `-B` is essential; the Python script works read-only (all config reads optional, no data writes).
- **Fonts/glyphs:** if the Plasma bar has no `bar.fontFamily`, fallback must supply a Nerd Font (the default literal `"monospace"` will show tofu for `U+Fxxxx` glyphs on systems without mapped Nerd Font fallback). Fix or consciously retain the wrong mappings (`U+F030D` NAS, `U+F04BA` Table, sidebar icons) depending on whether “1:1” means pixel copy or intended semantics. `DeviceIcon` `NativeRendering` may render differently across fontconfig/Qt versions.
- **Tooltip and bar interaction:** only the host bar button has a tooltip; Plasma’s panel icon tooltip must render the same three strings and not show a Qt Quick `ToolTip` popup on click. Right-click must be consumed for rescan and not open the applet context menu, or parity changes.
- **Keyboard shortcuts:** `AppView` relies on being the focused item (`focus: true`) with key propagation; Plasma 6 focus handling and global shortcuts may intercept Escape/Ctrl+F/Ctrl+R. If the window is a Plasma dialog, ensure keys reach `AppView` and Escape closes only when not editing text? Current code closes even when search has focus if event propagates; decide whether to preserve.
- **Dead code/parity bugs:** decide whether to port or fix `newIps`, `onlineOnly`, `compact`, `hostsTotal`, `selectedIp` loss on Devices, 8-vs-4 nav tabs, rail label overflow, search not filtering Watch/History/Machine, and the QML test gap. Fixing changes visual/logic parity; leaving them preserves existing quirks.

---

## 7. Performance characteristics and constraints

### 7.1 Hard bounds, timeouts, and caps

| Area | Constant / behavior | Citation |
|---|---|---|
| LAN connect timeout | `CONNECT_TIMEOUT = 0.3` s per connect, floor 0.05 in socket (`max(0.05, timeout)`) | `scan.py:20`, `46` |
| LAN absolute deadline | `SCAN_DEADLINE = 11.0` s wall-clock from start of `scan_lan` | `scan.py:21,257-258` |
| LAN thread pool | `THREADS = 128` max workers per probe phase; three sequential phases | `scan.py:23,60-87,389-420` |
| LAN PTR threads | `NAME_THREADS = 16` declared but **unused**; actual daemon threads = `min(len(ips), MAX_NAMES)`; `MAX_NAMES = 192` | `scan.py:24-25,112-113` |
| PTR budget | PTR sub-deadline `min(deadline, now + 1.5)`; join per thread `min(2.0, left)`; names ≤63 chars | `scan.py:22,28,105,109-136` |
| Ports/host limits | `MAX_PORTS_PER_HOST = 64` output cap; fixed port table currently 52 ports; discovery 5 ports | `scan.py:26,443-445`, `services.py:9-69` |
| Remote hosts cap | `MAX_REMOTE_HOSTS = 128` controller-only remote hosts | `scan.py:27,383-386` |
| Controller budget | `CONTROLLER_BUDGET = 3.0`, `SCAN_RESERVE = 7.0`; actual `min(3.0, max(0, deadline-now-7.0))`; only called if >0.25 s; daemon thread joined at budget | `scan.py:29-32,329-370` |
| Target window | Max 256 probe targets (`MAX_SCAN_HOSTS`) and prefix collapse floor `/24` | `net.py:13-16,176-194` |
| `ip` subprocess | 3.0 s per call, 4 MiB stdout cap; max 64 interfaces, 8 addrs/interface, 8 default routes, 1024 neighbors | `net.py:10-16,77-151` |
| mDNS | max 64 IPs, 1.2 s window, 512 packets, 9000-byte packet cap, 64 questions / 128 answers, pointer depth 24, name 63 | `names.py:15-20,80-95,107-157` |
| Machine proc | max 65,536 lines per `/proc/net` file; max 8,192 procs; max 2,048 fds per proc; `comm` max 64; `MAX_LISTENERS = 256`; `MAX_CONNECTIONS = 512`; remote names max 24, 2.0 s | `machine.py:18-25,70-72,137,152,166,205-235,294-297` |
| UniFi | config file read max 4,096 B, 64 lines, key max 128 chars, fields max 63, response max 2 MiB (+1), `MAX_CLIENTS = 512`, sta entries 4,096, networkconf 256, default census timeout 2.5 s, site segment 32 chars | `unifi.py:39-45,58,137,174,222-224,274-305,331-342` |
| QML LAN timer | Poll interval `setting("scanIntervalSec",300)` clamped 30–3600 s, default 300 s, `triggeredOnStart: true`, `repeat: true`, `running: true` | `Panel.qml:19-22,110-116`, `manifest.json:21-25` |
| QML machine timer | 2,500 ms, `repeat: true`, `running: root.opened`, `triggeredOnStart: true` | `Panel.qml:118-124` |
| QML watchdogs | LAN 16,000 ms → `lanFailed=true`, `signal(9)`; machine 5,000 ms → `machineFailed=true`, `signal(9)` | `Panel.qml:75-108` |
| QML state caps | History max 30 entries; offline host rows retained max 2 hours since last seen; one LAN and one machine process at a time | `Panel.qml:166-175,212-214`, `Panel.qml:49-59` |

### 7.2 Runtime/performance behavior and bottlenecks

- **Normal LAN scan path:** 3–4 `ip -j -4` subprocesses (interfaces, default gateways, pre-scan neighbor table, post-scan neighbor table) each with 3 s timeout; optional controller HTTPS up to 3 s; discovery probes for every non-alive target × 5 ports (up to ~254×5 = 1,270 connect attempts on `/24`), remote discovery probes for up to 128 remote hosts × 5, then remaining ports (52 total minus answered discovery ports) for every alive host; three sequential 128-worker pools. Probes settled as open/closed in discovery are not re-probed (`scan.py:388-420`). Gateway, self, and neighbor-seeded local hosts skip discovery and go straight to the remaining/full table. All phases share the 11 s deadline; `scan.py` wall-clock can include subprocess/controller/naming time in addition to probes, and `ThreadPoolExecutor` context/shutdown waits for in-flight workers bounded by one connect timeout (documented `SECURITY.md:64-69`). Panel watchdog gives ~5 s extra over the 11 s deadline.
- **Passive path:** no probes, controller call, or name resolution, but still runs `interfaces()`, `default_gateways()`, pre-scan `neighbors()` and post-scan `neighbors()` (local `ip` commands only) (`scan.py:251-311,447-453`). Passive host list is capped by `neighbors()` 1,024.
- **Naming cost:** PTR lookups can create up to 192 daemon threads per scan (despite `NAME_THREADS=16` constant), and mDNS waits up to 1.2 s after a 1.5 s PTR sub-budget; `ThreadPoolExecutor` probes run before naming; once deadline is near, naming short-circuits. Daemon threads can be abandoned at process exit, preventing hung resolvers from holding Python past the deadline (`scan.py:90-138`, `SECURITY.md:72-73`).
- **Machine refresh cost:** Every 2.5 s while window open, the panel spawns a Python process (`machine` mode), which runs `ip -j -4 addr show` (up to 3 s) plus reads up to four proc net files (up to 65,536 lines each), walks up to 8,192 `/proc` entries and 2,048 fds each, and launches up to 24 daemon DNS threads with 2 s budget (`Panel.qml:118-124`, `scanner.py:54-68`, `machine.py:117-235,238-315`). A 2.5 s cadence means up to dozens of IPC / process launches per minute; if a scan takes >2.5 s, `rescanMachine()` skips the tick while running.
- **LAN background cost:** default 300 s poll continues even with the window closed; `-I -B` Python startup plus `ip` calls and DNS/probe traffic occurs on every poll (`Panel.qml:110-116`). Lowering to 30 s increases scan frequency 10×.
- **Memory/file caps:** `history` fixed at 30; offline baseline entries expire after 2 h, but there is no hard count cap on unique IPs accumulated within that 2 h window (bounded in practice by max 384 online hosts per scan × scan count in 2 h; worst-case with 30 s polling can retain thousands of rows). `hostsAll` QML delegates are Repeaters, not virtualized: worst active host count up to 384 + offline baseline; DeviceTable/Ports/Services build JS arrays on every change and instantiate all delegates, which can cause UI work with many hosts/ports. Machine at cap creates 768 Row delegates (256 + 512). Offline rows retain identity but clear ports, reducing badges.
- **Controller cost:** UniFi requests run on a daemon thread within the 3 s budget; first request failure returns immediately with error, second failure still keeps client data; responses capped at 2 MiB; `_get_json` reads only cap+1 bytes (`unifi.py:217-225`). Proxy environment variables are ignored and redirects refused, so no proxy timeout/hop cost.
- **Process/kill semantics:** QML watchdogs kill the Python process with signal 9; stdout collector receives whatever was buffered; parse failure is treated as failure and old view retained (`Panel.qml:75-108,126-137,217-226`). QML does not check process exit status separately.

### 7.3 What performance/behavior parity tests would need to assert

- **Time budgets:** injected slow connectors/receivers prove scan finishes within `SCAN_DEADLINE` + bounded in-flight cleanup; slow controller returns within its budget and reports `controller read exceeded its time budget`; PTR and mDNS respect sub-deadlines; no panel callback delayed beyond 16 s/5 s watchdog; verify actual wall-clock of `ip` calls still leaves probe reserve (currently `scan_lan` starts deadline before `net` calls, but `ip` calls individually can consume up to 3 s each).
- **Concurrency:** maximum simultaneous TCP connects ≤128, no probe submitted after deadline, discovery-answered ports not re-probed, remote filtered hosts probe only the 5 discovery ports, at most 256 local targets and 128 remote hosts; verify DNS thread count against intended design (currently up to 192 vs unused `NAME_THREADS=16` — decide expectation before asserting).
- **Polling/process cadence:** LAN poll interval clamps 30–3600 s, defaults 300, starts immediately; machine poll 2.5 s only while window open; at most one LAN and one machine process running; kill signals terminate child processes and leave no zombies; window close stops machine polling but LAN polling remains if preserving current behavior.
- **Memory/state caps:** history ≤30, offline expiry after 2 h, listeners ≤256/connections ≤512 with truncation counters, host/port/remote caps, config/response caps, and bounded growth under repeated scans/DHCP churn.
- **Security/privacy invariants:** passive mode sends zero probe packets, zero controller requests, zero PTR/mDNS queries (and should it still run local `ip` commands? assert what is allowed); every connect passes `net.scannable`; UniFi key never appears in output/errors; file descriptor leak tests pass; no filesystem writes (`-B`, no `.pyc`, no state/temp files); no shell invocation; QML all `Text.PlainText` across every file (not just `Panel.qml`).
- **UI parity tests:** exact initial/minimum window sizes, sidebar widths at 939/940/1159/1160 px, TopBar 104/56/48 heights, colors/palette tokens, typography, chip/card/node sizes, animation durations, keyboard shortcuts, search scope, filter counts/fallbacks, device row expansion, selection propagation across pages, and glyph rendering/font fallback. A real UI test should verify page switching via sidebar (all 8 pages), not just `setPage` error loading; use fixture payloads from `tests/ui/native-parse.sh:26-118`.

---

## 8. Risks, gotchas, and open questions for a 1:1 CachyOS port

### 8.1 Confirmed code-level discrepancies/gotchas visible in this revision

1. **Incorrect/misleading glyph codepoints:** NAS icon `U+F030D` resolves to `md-keyboard_backspace` (comment says server-network, actual `md-server_network` `U+F048D`); Table mode `U+F04BA` resolves to `md-sort` (actual `md-table` `U+F04EB`); Sidebar `U+F0528` is `md-tooltip_text` for Open Ports, `U+F004B` is `md-arrow_down_drop_circle_outline` for Services, `U+F040A` is `md-play` for Scan Network (`DeviceIcon.qml:26`, `TopBar.qml:226`, `Sidebar.qml:26-27,258`). Decide fix vs bug-for-bug parity.
2. **Unused/dead properties and parameters:** `newIps` (computed in Panel, passed, never read), `onlineOnly`, `Sidebar.compact`, `DeviceTable.compact`, `TopBar.hostsTotal`, `PortBadge.klass`, `Palette.gap`, `scan.NAME_THREADS` (actual thread count up to 192), and `MachineView`/backend fields not rendered (`proto`, `bind`, `pid`, `vlan`, `truncated*`). `MAX_PORTS_PER_HOST=64` exceeds the 52-port table (`scan.py:24-28,445`; `services.py:9-62`; `TopologyView.qml:13,18`; `Panel.qml:282`; `DeviceTable.qml:12`; `TopBar.qml:11`; `PortBadge.qml:10`; `Palette.js:25`).
3. **Navigation/selection inconsistencies:** header tabs cover 4 of 8 pages; clicking a Devices row emits selection but `DevicesView` doesn't pass `selectedIp` down, so highlight is lost there; search filters some pages but not Machine/Watch/History/Settings; Watch uses all online hosts even when filtered; `DeviceTable` title/count reflects incoming list rather than filtered view (`TopBar.qml:27-32`, `Sidebar.qml:23-32`, `DevicesView.qml:12-21`, `DeviceTable.qml:104-110,277-287`, `AppView.qml:60-75,188-263`).
4. **Responsive/rail partial implementation:** Sidebar `rail` only hides brand text/profile/last-scan, while nav labels and Scan button text still render with `rail` widths (`Sidebar.qml:35-45,48,72-143,154,165,218,245-282`); minimum window width 1080 means `<940` rail width is normally unreachable. `compact` sidebar width 168 still shows same labels; Designers should either preserve or fix.
5. **Search/focus interaction:** `Escape` is bound on `AppView` and may close the window while typing in search (text input not explicitly consuming Escape); `Ctrl+F`/`Ctrl+R` bubble only if child doesn't accept them. No clearing/highlighting of search matches.
6. **Failure-state parity:** `lanFailed` is not shown in TopBar/Settings or as a persistent page banner; only tooltip and map empty-state text. If a failed scan occurs after a successful one, the UI keeps stale data with no visible age/error indicator beyond `scan failed` tooltip. `machineFailed` only changes text in Machine header. Decide whether strict parity includes this silent stale state.
7. **`network_window` comment vs Python behavior:** docstring says `/31` and `/32` report no `hosts()` and fall back to interface address (`net.py:191-193`), but on modern Python (`IPv4Network.hosts()` for `/31`) `/31` returns two addresses; test only covers `/30` and `/32` (`tests/test_net.py:93-101`). Not security-critical, but affects expected target count.
8. **QML test guard scope:** `test_qml_text_is_plain` only inspects `Panel.qml`, not all presentational QML (`tests/test_packaging.py:111-121`); plain-text safety currently holds in all files by inspection, but future edits outside `Panel.qml` aren't guarded.
9. **Timer/process race at close:** closing the window does not kill an in-flight `lanProcess` or `machineProcess`; the machine timer stops only because `opened` becomes false, and LAN timer stays active. Window `onVisibleChanged` close condition depends on `root.opened` still being true (`Panel.qml:110-124,258-267`); a Plasma shim must preserve or intentionally change this lifecycle.
10. **Backend edge cases:**
    - LAN scan deadline starts before `ip` subprocess calls; each `ip` call can take 3 s (`net.py:12,19-65`; `scan.py:257-287`), so the dashboard may see failure/empty probes rather than a clean 11 s cap if `ip` hangs, though watchdog kills at 16 s. Consider measuring/renegotiating subprocess timeouts in a port.
    - Passive mode still spawns 4 `ip` commands, including two neighbor reads; that is local-only, not outbound traffic, but performance tests should know.
    - `NAMES`: mDNS socket creation/bind errors outside nested `try` can propagate (`names.py:121-132`); `resolve_names` mDNS errors would bubble to `scanner.lan_payload` error fallback (losing LAN results from that scan) rather than being swallowed.
    - `unifi.controller_census(config=...)` assumes config contains `site`, `apiKey`, `verifyTls`; `config["site"]` at `unifi.py:299`; internal `load_config` always supplies these, but test/custom callers must too.
    - Controller `error` strings are included in `controller` JSON and shown in Settings; they are sanitized for key/body leakage but include file paths (`unifi.py:92-102,185-192`) and local controller error messages, which is display-relevant privacy/layout info.
    - `identity._JUNK_MODELS` filters model placeholders but `manufacturer` (`sys_vendor`) is not junk-filtered; DMI strings with newline/control are cleaned (`identity.py:17-24,46-58`).
    - Process ownership only matches effective UID; sockets of other users appear with `process=""`/`pid:null`; `machine.py` reads `/proc/<pid>` and `/proc/net` without root, so attribution differs across multi-user or containerized Plasma sessions.
    - `ip -j` output schema depends on iproute2; `_IP=/usr/bin/ip` fixed path; distro/container packaging must ensure path and JSON support.

### 8.2 Port risks and gotchas

- **Host API version drift:** Omarchy Shell’s `Panel`/`BarIconButton`/`FloatingWindow`/`setting()`/`Style`/`Process`/`StdioCollector` APIs are not verified here because `/usr/share/omarchy/shell` is absent; importing old/new host QML versions may change property names, behavior of `opened`, tooltip rendering, or `signal()`. Pin/test against the exact target Omarchy Shell or replace with explicit own shims.
- **Process bridge/UI blocking:** Quickshell `Process` async behavior must be recreated carefully; running Python synchronously or parsing large stdout on the UI thread would regress responsiveness. `JSON.parse` of up to 384-host payloads happens on UI thread in `applyLan`; worst-case payload/JS merge time should be benchmarked. `StdioCollector waitForEnd` buffers whole stdout; keep this bounded.
- **Plasma popup vs app window:** `FloatingWindow` implies an independent floating window owned by the panel. A Plasma applet popup (`PlasmaCore.Dialog`) is layer-shell/popup with different focus, Escape, resize, and placement semantics; a separate `Window` needs a parent/tray relationship and compositor focus handling. Minimum 1080×680 may be too tall/wide for small screens/scaling; test on CachyOS Wayland sessions.
- **Tray/panel click mapping:** Plasma context menus and middle-click/scroll interactions can conflict with `Qt.RightButton` rescan and left toggle; tooltip content is host-rendered; ensure no double toggle due press+release handling.
- **Settings migration:** KConfig storage may differ from Omarchy plugin settings; existing `scanIntervalSec` values/defaults need mapping. Profile persistence and rescan-on-profile-change are currently absent; ensure intentional.
- **Packaging/security:** Python 3.11+ and iproute2 must be package dependencies; `/usr/bin/python3` hardcoded in QML; keep `-I -B` and no shell; keep backend files real (not qrc); restrict UniFi config paths and permissions identically; user must create mode-0600 file before key entry; `HOME` in Plasma environment must be set for `unifi.load_config`; `PORT_DOCTOR_UNIFI_CONFIG` environment injection depends on how the applet process is launched (environment may come from systemd/plasma session).
- **Fonts and visual parity:** plasma theme/font substitution can replace `"Noto Sans"` or mono fallback; Nerd Font glyphs can tofu or fall back to colored emoji fonts; `NativeRendering` and Qt 6 font metrics can subtly shift widths/elision. Bundle/test font availability; if using KDE font settings, note `fontMono` currently comes from bar font rather than system fixed-width settings.
- **Theme switching:** static dark palette will fight a light Plasma theme if used inside a Breeze widget with themed containers; decide whether to preserve dark instrument look or follow Kirigami color scheme. `QtQuick.Controls` default ScrollBar colors may be light-themed over dark UI unless styled.
- **Background scan power/network:** default LAN scan every 5 min continuously, optional 30 s; machine polling every 2.5 s while window open spawns Python + scans `/proc`; on laptops/large `/proc`/many connections this is continuous CPU/process churn and repeated DNS PTR lookups (privacy/network visible). Strict parity preserves it; consider exposing pause when window closed/profile.
- **Security parity tests needed in CachyOS CI:** run backend unittest suite, add passive-mode packet/mDNS/probe assertions, config permission/FD tests, and verify no `.pyc`/state writes under read-only `/usr/share`; verify `Text.PlainText` across all QML; ensure no secret/key in logs or Settings error text.

### 8.3 Open questions for a 1:1 CachyOS / Plasma 6 port

1. Is the target a **Plasma 6 native applet/popup** (`PlasmaCore.Dialog`/plasmoid) or a **standalone Qt Quick window plus tray icon**? This determines the exact replacements for `Panel`, `FloatingWindow`, `BarIconButton`, focus, layer-shell, and test harness.
2. Should “1:1” mean **bug-for-bug parity** (incorrect glyphs, dead properties such as `newIps`/`onlineOnly`/`compact`, search scope, Devices selection loss, rail overflow, 1080×680 minimum) or **intended behavior** with those defects corrected?
3. Is the static dark `Palette.js` theme required even under Plasma light/high-contrast themes, or should the port map to Breeze/Kirigami colors while preserving layout/typography?
4. Which **Nerd Font family** should ship/be required, and who owns the bar font (`bar.fontFamily` has no direct Plasma equivalent)? Is bundling icon font(s) acceptable, and should Noto Sans be a hard package dependency?
5. Should the LAN poll continue **in the background** when the window/tray is closed, and should machine polling run only while the window is open (current behavior)? Is 2.5 s Python process launch cadence acceptable on CachyOS, or should machine data be gathered in-process/streamed?
6. Should `scanIntervalSec` live in KConfig with the same 30–3600/step-30 bounds, and should `profile` become persisted or remain volatile (currently reset to `standard` on restart)?
7. How should **Python and backend files** be packaged on CachyOS (system package dependency vs bundled runtime, install under `/usr/share/...` read-only, `sys.path` path handling)? Is Python 3.11+ guaranteed by target CachyOS baseline (tested here on 3.14.10)?
8. Should the port preserve `scannedAt`/history memory-only semantics and the exact `FloatingWindow` close/watchdog behavior, including killing Python with signal 9 after 16 s/5 s? What should happen to in-flight child processes on Plasma panel restart/logout?
9. Does CachyOS target use **Wayland only**, and how should fractional scaling/window minimum sizes behave on small displays or multi-monitor mixed-DPI setups?
10. Should the optional UniFi config path/override remain exact (`~/.config/port-doctor/unifi.env`, legacy `~/.config/unifi/env`, `$PORT_DOCTOR_UNIFI_CONFIG`), and how are environment variables delivered in the Plasma session? Does the port retain `UNIFI_VERIFY_TLS=false` compatibility with the documented security warning?
11. Should we preserve or extend the **watch rules** and search/filter behavior (e.g., make Watch searchable, fix Devices selection, show truncation counts) as part of parity sign-off?
12. What is the acceptance bar for UI parity: static QML/unit/security tests only, or screenshot/rendering tests against a Plasma 6 Wayland session with the fixture payloads and real Nerd Font/Noto Sans fonts?

---

## Appendix A — Quick port checklist

- [ ] Keep `port_doctor/` + `port-doctor.py` untouched; wire `/usr/bin/python3 -I -B <real-path>/port-doctor.py lan|lan-quick|machine` through a `QProcess`-like QML service.
- [ ] Replace `Panel.qml` host surface: `Panel`/`setting()`/`Style`/`bar`/`opened`/`open`/`close`/`toggle`; implement `BarIconButton` and `FloatingWindow` equivalents (1280×820, min 1080×680).
- [ ] Remove `qs.Commons` + `Style.font.family` from `AppView.qml` or shim both; make `fontMono` explicit and ensure Nerd Font + Noto Sans installed.
- [ ] Reuse all other QML views and `Palette.js`; decide fixes for wrong glyphs/dead controls/search scope/rail mode/selection.
- [ ] Translate `manifest.json` setting `scanIntervalSec` to Plasma config (default 300, min 30, max 3600, step 30); preserve `profile` semantics.
- [ ] Keep file permissions/config checks and privacy behavior; test UniFi config/env overrides under Plasma environment.
- [ ] Port `tests/ui` to a Plasma/Qt Quick harness; extend QML tests for all 8 pages, search, filters, keyboard, sizing, and timers.
- [ ] Add regression tests for `NAME_THREADS`/thread bounds, passive local commands, watchdog kills, deadline behavior, and all-QML PlainText.
