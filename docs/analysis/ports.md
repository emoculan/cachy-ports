# Technical Analysis: `omarchy-ports` (`dev.reuk.ports` 0.2.1)

Analyzed repository: `/tmp/opencode/research/omarchy-ports` (read-only; no files changed).
Snapshot: commit `0a6e7c5da15a8915f43be47b6497ae5c3387decf` — `Release 0.2.1`, single grafted commit, working tree clean.
Scope: 15 files, 3,784 lines (`Panel.qml`, `lib/ScanQueue.qml`, `lib/dockerHost.js`, `bin/ports.py`, `manifest.json`, README, preview, tests).

**Citation note.** All `path:line` citations below are relative to the analyzed repository unless explicitly marked *external host reference*. To identify the exact Omarchy host contract behind the plugin's `qs.Ui`/`qs.Commons` usage, I consulted the public `omacom/omarchy` `quattro` branch (`shell/Ui/*.qml`, `shell/Commons/*.qml`); those files are not part of this repository and may drift. Facts taken only from the repository are cited to repo paths; host details are marked as external.

---

## Executive summary

- The plugin is a single-widget Omarchy/Quickshell bar plugin: a radar icon with a keyboard-driven popup listing listening TCP (optionally UDP) sockets grouped into **YOUR PROCESSES**, **CONTAINERS**, and **SYSTEM**, with reach scopes (`local`, `overlay`/VPN, `network`/LAN), guessed names for sockets `ss` cannot attribute, Docker container attribution/stop, and process terminate/kill via a hardened Python helper.
- Discovery and every mutating action live in `bin/ports.py`; QML only runs the helper on a timer/action, validates its JSON and action identity, renders the list, and handles UI/keyboard/confirmation (`Panel.qml:13-14`).
- The helper is a clean, mostly host-independent Linux component: Python 3.9+ standard library only, `ss`, optional local Docker CLI, `/proc`, pidfd signalling, output/time bounds, and strict env/Docker-host sanitization (`bin/ports.py:169-174`, `bin/ports.py:668-703`, `bin/ports.py:706-834`).
- Most of the difficulty in a CachyOS/KDE Plasma 6 port is the **host UI/runtime shell**: `Panel`, `BarIconButton`, `KeyboardPanel`, `PanelKeyCatcher`, `PanelHero`, `ConfirmDialog`, `CursorSurface`, `PanelActionButton`, `PanelToolTip`, `Style`/`Color`/`Util`/`Border` tokens, `Quickshell.Process`/`StdioCollector`/`execDetached`/`env`, and Omarchy settings persistence. The Python helper, `lib/ScanQueue.qml`, `lib/dockerHost.js`, and most pure JS view logic can be reused nearly verbatim.
- All 109 Python unittest cases pass on this machine in ~3.5 s, including the Qt 6 QML sub-tests (`qmltestrunner`: 15 passed, 0 failed). `omarchy` CLI is not installed here, so `omarchy plugin validate .` was not run.

---

## 1. User-facing features and interactions

### 1.1 Plugin identity and placement

- Manifest id `dev.reuk.ports`, name `Ports`, version `0.2.1`, author `reuk`, MIT, kind `bar-widget`, entry point `Panel.qml`, display name `Ports`, category `Network`, `allowMultiple: false`, default bar section `right` (`manifest.json:3-20`).
- Bar button is a single Nerd Font radar glyph (`U+F0437`) that toggles the popup on left/other click and refreshes on right click (`Panel.qml:93-100`, `Panel.qml:610-623`).
- On hover the host bar shows `barTooltip()` (`Panel.qml:330-336`, `Panel.qml:618`): error text if a scan error is active (`"Ports · <error>"`); before the first scan just `"Ports"`; otherwise `"Ports · N listening"` plus `" · N on the network"` when `networkCount > 0`. It does **not** include VPN-only count, hidden/system counts, warning text, or filter-derived counts.
- Root `moduleName`/`ipcTarget` are `dev.reuk.ports`; `manageIpc: false` because the shell routes summon/hide/toggle to bar widgets and per-monitor handlers would collide on one IPC target (`Panel.qml:27-31`).

### 1.2 Popup layout and grouping

- Popup contains a `PanelHero` titled `Ports` with meta summary, radar icon and trailing count of settings-visible listeners; a filter field; optional scan-error card; one status line; loading/empty text; a scrollable list of three sections; a shortcut footer; and a full-overlay confirmation dialog (`Panel.qml:625-874`).
- Sections and grouping:
  - **YOUR PROCESSES** (`yours`): listeners with `owner.kind === "process" && owner.owned` (`Panel.qml:190-192`, `Panel.qml:202-204`).
  - **CONTAINERS** (`containers`): `owner.kind === "container"` (`Panel.qml:193-195`).
  - **SYSTEM** (`others`): everything else — `owner.kind === "unknown"`, or a `process` with `owned: false` (other user, unverified/exited holder, or service manager) (`Panel.qml:196-198`, `bin/ports.py:341-357`, `bin/ports.py:428-429`).
  - `ordered = yours + containers + others` defines keyboard reading order across sections (`Panel.qml:199-200`).
- Each row shows a reach dot, port (`:port`), owner title, one metadata line, and either reach tag or action buttons at trailing edge (`Panel.qml:939-1078`).
  - Process title = process name from `ss`; meta = optional `UDP` prefix, shortened cwd (`~` for `$HOME`) unless `/`, `PID n`, and `read-only` if not owned (`Panel.qml:229-260`).
  - Container title = container name (leading `/` removed by helper); meta = `project/service` when both Compose labels exist, otherwise image; adds `→ :containerPort` when container port differs from host port (`Panel.qml:252-254`, `bin/ports.py:313-320`).
  - Unknown title = `Guess?` when `showGuesses` and a guess exists, otherwise `Unknown`; guessed titles are dim and not bold (`Panel.qml:238-242`, `Panel.qml:1005-1009`). Unknown meta = `"owner hidden · <addresses>"` (`Panel.qml:255-258`).
- IPv4 and IPv6 binds of the same port/protocol/owner are one row; different processes sharing a port number remain separate rows (`bin/ports.py:390-430`, tests `tests/test_ports.py:311-338`). Listener keys are `<proto>:<port>:pid:<pid|None>` or `<proto>:<port>:container:<id>` (`bin/ports.py:421`, `bin/ports.py:439-443`, `bin/ports.py:462`).
- Rows are sorted by `(port, proto)` by the helper (`bin/ports.py:472`); QML filters preserve that order.
- Tooltip for a row (hover only) includes:
  - Process: full command line, `Started … ago` or `Started just now`, verification/read-only explanation, addresses, optional interfaces, reach sentence (`Panel.qml:288-310`).
  - Container: image, start age, `Host :port → container :containerPort`, addresses/reach (`Panel.qml:296-300`, `Panel.qml:308-310`).
  - Unknown: `"Owned by root or another user, so the process is hidden."`, optional guess explanation (`"Bound to <ifaces>, so probably <guess>'s own."` or `"Port N is usually <guess>."`), addresses/reach (`Panel.qml:300-310`).
- Counts:
  - Hero count = `root.shown.length` (settings-visible before the filter), hidden until first scan completes (`Panel.qml:706-713`).
  - Section headers count filtered rows within each section (`Panel.qml:890-893`, `Panel.qml:922-933`).
  - Hero meta: `Scanning`; `Nothing listening`; `All hidden by settings`; or `N on the network` / `N VPN only` joined by ` · `, default `All local` (`Panel.qml:321-328`).
  - Footer shown whenever `ordered.length > 0`, even if only system rows are read-only: exact text `↵ open   c copy   x stop   K kill   / filter   r refresh` (`Panel.qml:849-859`).

### 1.3 Reach markers, scope and icon alert rules

- Scope is computed from every address in a row; the widest reach wins (`SCOPE_RANK`: local 0, overlay 1, network 2) (`bin/ports.py:167`, `bin/ports.py:467`).
- Classification (`bin/ports.py:217-232`):
  - `0.0.0.0`, `::`, `*` → `network` (wildcard).
  - IPv4-mapped IPv6 is unwrapped (`::ffff:127.0.0.1` → `local`, `::ffff:100.90.0.14` → `overlay`).
  - Loopback (`127.0.0.0/8`, `::1`) → `local`.
  - Overlay networks only: `100.64.0.0/10` (CGNAT used by Tailscale/NetBird) and `fd7a:115c:a1e0::/48` (Tailscale IPv6 ULA) → `overlay`.
  - Everything else, including invalid text, link-local/private LAN, and any other VPN address range → `network`.
- UI markers:
  - `network`: red/urgent 6×6 dot, trailing tag `LAN` in urgent bold caption letter-spacing 1.2 (`Panel.qml:262-266`, `Panel.qml:966-977`, `Panel.qml:1033-1045`).
  - `overlay`: grey dot (`Util.alpha(ink, 0.5)`), trailing tag `VPN` in dim bold caption (`Panel.qml:262-266`, `Panel.qml:974-976`, `Panel.qml:1038-1044`).
  - `local`: transparent dot, no tag (`Panel.qml:974-975`, `Panel.qml:262-266`).
- Reach sentences in tooltips: `reachable from the network`, `reachable from VPN peers`, `this machine only` (`Panel.qml:268-272`).
- Icon alerting (`Panel.qml:121-125`, `Panel.qml:124-125`, `Panel.qml:47-50`):
  - `iconAlert === "Never"` → never alert.
  - `iconAlert === "Network"` (default) → alert iff `networkCount > 0`.
  - `iconAlert === "Network and VPN"` → alert iff `networkCount > 0 || vpnCount > 0`.
  - Counts are over `root.shown` (after ignored ports, hidden names and `showSystem`; **not** affected by the filter box).
  - Bar icon sets `active: root.alerting`; hero icon switches color `urgent` vs `ink` with a 240 ms color animation (`Panel.qml:617`, `Panel.qml:697-703`).
- Warnings/errors and filter query do **not** alter alerting. If a later scan errors, old `listeners` remain and can keep alerting based on stale rows (`Panel.qml:159-184`).

### 1.4 Unnamed socket guesses and VPN-interface attribution

- As a normal user, `ss` omits process holders for sockets owned by root/others; those become `owner.kind = "unknown"` (`bin/ports.py:41-43`, `bin/ports.py:360-368`). No guess is shown unless `showGuesses` is true (`Panel.qml:238-242`, `Panel.qml:300-306`).
- Guess precedence (`bin/ports.py:360-368`):
  1. Interface-name match first (`interface_owner`, `bin/ports.py:250-255`).
  2. Otherwise well-known port table.
  3. Otherwise `guess: null`, title `Unknown`.
- Interface owner patterns (`bin/ports.py:160-165`, full-match on interface name from `ss %iface`, truncated to 64 chars at `bin/ports.py:247`):
  - `tailscale\d*` → `Tailscale`
  - `wt\d+` → `NetBird`
  - `zt\w+` → `ZeroTier`
  - `wg[\w.-]*` → `WireGuard`
- A socket bound to a VPN interface is guessed as that VPN even if its random port happens to be a well-known port; interface guess beats port guess (`tests/test_ports.py:398-423`). A named process on a VPN interface keeps its real process name (`tests/test_ports.py:432-435`).
- `WELL_KNOWN` contains **104 entries** (`bin/ports.py:44-153`): core network services (21, 22, 23, 25, 53, 67, 69, 80, 110, 111, 123, 137, 139, 143, 161, 389, 443, 445, 465, 514, 554, 587, 631, 636, 853, 873, 993, 995, 1080, 1194, 1900, 2049, 3128, 3389, 3478, 5353, 5355, 5900, 6000, 9050, 9051, 41641, 51820), desktop (1716 KDE Connect, 4713 PulseAudio, 5037 ADB, 24800 Barrier, 27036 Steam, 47990 Sunshine, 57621 Spotify Connect), media/self-hosted (1935, 6881, 7359, 7878, 8096, 8123, 8384, 8686, 8920, 8989, 9091, 9443, 9696, 10000, 19999, 21027, 22000, 25565, 32400), and databases/queues/infrastructure (1433, 1521, 1883, 2181, 2375, 2376, 2379, 3306, 4222, 4317, 4318, 5222, 5432, 5601, 5672, 5984, 6379, 6443, 6667, 7233, 8086, 8200, 8233, 8500, 8883, 9042, 9092, 9200, 9300, 9418, 10250, 11211, 11434, 15672, 27017). Development-server ports (e.g. 3000, 5173, 8080) are deliberately absent (`README.md:71-75`).
- `hiddenNames` matches only `owner.name`, `owner.service`, and (when `showGuesses` is on) `owner.guess`, case-insensitively as whole trimmed tokens, not substrings (`Panel.qml:54-57`, `Panel.qml:206-215`). Example in README: `hiddenNames "tailscale"` hides interface-guessed `Tailscale?` (`README.md:77-80`).
- If `showGuesses` is false, unknown rows display `Unknown`, tooltip omits guess lines, guess text is not searched by the filter, and guessed names are not matched by `hiddenNames` (`Panel.qml:210`, `Panel.qml:222`, `Panel.qml:240`, `Panel.qml:302-306`).

### 1.5 Docker containers: naming, listing, stopping

- Docker scanning is controlled by `includeDocker` (default true). If false, QML adds `--no-docker`; helper never invokes Docker (`Panel.qml:133-138`, `bin/ports.py:823-829`, `README.md:118`).
- Only running containers' **published** ports are included (`container_ports`, `bin/ports.py:304-336`); exposed-only ports (`null` bindings) are skipped (`tests/test_ports.py:72-92`, `tests/test_ports.py:226-237`).
- Container identity fields: full id, name with leading `/` stripped, image, Compose labels `com.docker.compose.project`/`com.docker.compose.service`, parsed `State.StartedAt`; text fields truncated at 512 chars (`bin/ports.py:313-320`, `bin/ports.py:194-196`). Empty `HostIp` defaults to `0.0.0.0` (`bin/ports.py:328-335`).
- Grouping replaces an anonymous root-owned host socket (e.g. `docker-proxy`) on the same proto/port with the container entry and merges addresses/interfaces; containers with no visible host socket are still listed from Docker's published bindings (`bin/ports.py:431-450`, tests `tests/test_ports.py:345-366`).
- Container row actions: `open`, `copy` when helper returned an HTTP URL (TCP only), plus `stop` always for containers (`bin/ports.py:455-460`). Stop is by container id, stops the whole container, requires Docker still reports `State.Running == true`, and runs `docker stop` with a 30 s deadline (`bin/ports.py:771-779`).
- QML validates container id as `^[0-9a-f]{12,64}$` before running helper (`Panel.qml:456-462`); helper repeats the validation (`bin/ports.py:479`, `bin/ports.py:771-775`).
- Docker endpoint resolution (`lib/dockerHost.js:15-34`, `bin/ports.py:737-768`):
  - `DOCKER_HOST` set: accepted only if it matches `unix://\S+`; otherwise skipped with note `Docker skipped: DOCKER_HOST isn't a local socket` (`lib/dockerHost.js:10,15-18`, `bin/ports.py:714-715`, `bin/ports.py:746-750`). TCP, SSH, empty `unix://`, newline-mixed, npipe are rejected (`tests/qml/tst_docker_host.qml:21-28`).
  - `DOCKER_HOST` unset: helper runs `docker context inspect --format "{{.Name}} {{.Endpoints.docker.Host}}"` (5 s timeout) and accepts only `unix://\S+`; remote/empty context gives `Docker skipped: context "name" isn't a local socket` or `the current Docker context isn't a local socket` (`bin/ports.py:737-757`, tests `tests/test_ports_system.py:345-377`). This supports rootless `rootless` and Docker Desktop `desktop-linux` contexts.
  - After resolving, every subsequent Docker call gets `DOCKER_HOST=<unix socket>` and `DOCKER_CONTEXT=default` to prevent context drift (`bin/ports.py:760-768`, tests `tests/test_ports_system.py:192-220`).
  - `DOCKER_CONTEXT` and `DOCKER_CONFIG` are passed to helper only when `DOCKER_HOST` is unset (`lib/dockerHost.js:24-33`).
  - Known limit acknowledged: a local unix socket could itself proxy another machine (`README.md:161-163`).
- `DockerHost` env whitelist (`lib/dockerHost.js:24-34`): helper receives only `PATH=/usr/bin:/bin`, `LC_ALL=C`, and (when applicable) local `DOCKER_HOST`, or `DOCKER_CONTEXT`/`DOCKER_CONFIG` when host is unset. With a non-local `DOCKER_HOST`, neither host nor context/config is passed.
- Docker output handling: `docker ps --quiet --no-trunc`, keep only tokens matching 12–64 lowercase hex ids, then `docker inspect <ids…>` parsed as JSON; noise on `ps` stdout never reaches args (`bin/ports.py:782-793`, tests `tests/test_ports_system.py:404-428`). Unreachable Docker is a warning and sockets still list; missing `docker` binary is silent (`bin/ports.py:820-829`, `tests/test_ports_system.py:379-392`).
- Edge behavior worth noting: `scan()` passes `include_udp` only to `ss`; `container_ports()` always emits whatever protocols Docker publishes, including `/udp`, even when `includeUdp` is false (`bin/ports.py:798-834`, `bin/ports.py:304-336`).

### 1.6 Actions: open, copy, terminate, kill, stop

- Action availability comes from helper `actions` array (`bin/ports.py:455-460`):
  - TCP listener (any owner): `open`, `copy`.
  - UDP listener: no URL, no open/copy.
  - Container: additionally `stop`.
  - Owned process with verified `start > 0`: additionally `terminate` (SIGTERM), `kill` (SIGKILL).
  - Unknown/read-only process: open/copy only if TCP.
- `perform(listener, action)` refuses if action is not in `listener.actions` or if another action is busy; it rechecks URL format before open/copy (`Panel.qml:400-412`, `Panel.qml:406-408`).
- Open: `Quickshell.execDetached(["/usr/bin/xdg-open", l.url])`, then closes panel; URL must match `^http://(localhost|<dotted-quad>|\[[hex:]\]):\d{1,5}$` (`Panel.qml:404-408`, `Panel.qml:413-415`). It does not wait for or check xdg-open success.
- Copy: `Quickshell.execDetached(["/usr/bin/wl-copy", l.url])`, stays open, shows notice `"Copied <url>"` (`Panel.qml:416-418`). No failure detection.
- Row click opens (`MouseArea` onClicked `perform(..., "open")`; cursor changes to pointing hand only when `open` action exists) (`Panel.qml:956-964`).
- Trailing action buttons appear on hover/keyboard cursor (fixed 98-wide slot replaces reach tag); each uses glyph, action tooltip, hover color (urgent for destructive; ink for open/copy) (`Panel.qml:313-319`, `Panel.qml:1025-1069`).
- Terminate/kill/stop confirmation (`Panel.qml:419-438`, `Panel.qml:450-477`):
  - `confirmActions=false`: runs immediately.
  - `confirmActions=true`: opens `ConfirmDialog` with message naming owner/port/pid, confirm label `Stop`/`Kill`/`Terminate`, and `selectedIndex = 0` so the safe answer (Cancel) is preselected. Confirm text/tooltips mention SIGTERM/SIGKILL and no-cleanup for kill.
  - Confirming calls helper `stop --container <id>` or `signal --pid <pid> --start <start> --signal term|kill`.
  - QML validates container id and `pid > 1`, integer `start > 0`; helper revalidates.
- Action result: JSON `{"ok":true}` → success notice (`"Stopped <name>"` or `"Sent SIGTERM/SIGKILL to <name> (PID <pid>)"`), then `settle` timer waits 700 ms and refreshes; failure shows helper error text (`Panel.qml:485-502`, `Panel.qml:584-590`). During action, row opacity 0.45, action buttons hidden (`Panel.qml:946-952`, `Panel.qml:1025-1068`).
- Notices clear after 5 s (`Panel.qml:592-596`). `statusLine` priority: notice > first scan warning > Docker skipped note (`Panel.qml:504-508`). Only the first warning is ever shown.

### 1.7 Filter, cursor and keyboard interaction

- Filter text `root.query` is local-only; searches lowercase trimmed substring over port, proto, addresses, interfaces, owner name, guess (if shown), pid, command, cwd, image, project, service (`Panel.qml:188-189`, `Panel.qml:217-227`). Placeholder: `"Filter by port, name, project or image"` (`Panel.qml:760-767`).
- Filter input is built only while panel is open (`Loader.active: root.opened`) and destroyed on close; query is cleared on close; field height is cached (`fieldHeight`) to reserve space during close animation (`Panel.qml:528-537`, `Panel.qml:716-768`).
- Cursor:
  - Cursor follows a listener key (`cursorKey`), not a row index, so refresh insertions do not slide selection (`Panel.qml:349-360`).
  - Hover sets cursor via `pointAt`; keyboard move sets `cursorFromKeyboard`; only keyboard movement auto-scrolls list with padding `Style.space(6)` (`Panel.qml:362-389`, `Panel.qml:950-954`).
  - Opening resets cursor inert/key empty and scrolls list to top (`Panel.qml:520-525`).
- Keyboard map (effective through `PanelKeyCatcher`; repo handlers at `Panel.qml:646-683`, host mapping checked externally):
  - `Down`/`j`, `Up`/`k` → move cursor down/up.
  - `Left`/`Right`/`h`/`l` → horizontal move; in list ignored; in confirm toggles selection.
  - `Enter`/`Return`/`Space` → open selected listener (or confirm selection when dialog open).
  - `c` → copy URL.
  - `x`/`X`/`Delete` → `stop` if available, else `terminate` (system rows do nothing).
  - `K` (uppercase only) → force kill.
  - `r`/`R` → refresh.
  - `/` or any single digit while list has focus → focuses filter; digit is inserted into field (`/` is not inserted) (`Panel.qml:734-739`).
  - `Esc` → in confirm cancel; otherwise clears non-empty filter; if filter already empty closes panel (`Panel.qml:646-650`). In filter field, `Esc` clears field and returns focus to list; next `Esc` closes; `Down`/`Enter` leave filter and move cursor down one row (`Panel.qml:748-757`).
  - `Tab`/`Shift+Tab` → switches bar panel in the host (`root.switchPanel(direction)`), except in confirm toggles selected index (`Panel.qml:651-654`).
  - In confirm dialog, `Left`/`Right`/`Tab` toggle Cancel/Confirm; `Enter` confirms selected; `Esc` cancels; mouse buttons in dialog also work (`Panel.qml:647-669`, external `ConfirmDialog.qml`).

### 1.8 Settings, defaults and ranges

Schema in `manifest.json:21-104`; runtime readers in `Panel.qml:39-68`; README table `README.md:98-125`.

| Key | Type | Default | Manifest constraints | Runtime behavior / citations |
|---|---|---|---|---|
| `refreshIntervalSec` | integer | `5` | min `2`, max `120`, step `1` | `Math.max(2, Math.min(120, Number(value) || 5))`; 0/NaN falls to 5, negatives clamp 2, >120 clamp 120 (`Panel.qml:39`) |
| `iconAlert` | enum | `"Network"` | one of `Network`, `Network and VPN`, `Never` | invalid value falls back to `Network` (`Panel.qml:47-50`) |
| `ignoredPorts` | string | `"53,631,5353"` | none | comma list of ports/ranges; parsed by Python; reversed ranges normalized; clamped 1–65535; junk skipped (`bin/ports.py:199-214`) |
| `hiddenNames` | string | `""` | none | split on commas, trim/lowercase/drop empty; exact whole-name match against `name`, `service`, `guess` (last only when `showGuesses`) (`Panel.qml:54-57`, `Panel.qml:206-215`) |
| `showSystem` | boolean | `true` | none | false keeps only containers and owned processes (`Panel.qml:206-208`) |
| `showGuesses` | boolean | `true` | none | toggles guessed titles/explanations/filter/hidden-name matching (`Panel.qml:210`, `Panel.qml:222`, `Panel.qml:240`, `Panel.qml:302-306`) |
| `includeDocker` | boolean | `true` | none | false adds `--no-docker` (`Panel.qml:136-138`) |
| `includeUdp` | boolean | `false` | none | adds `--udp` to scan (`Panel.qml:135`) |
| `confirmActions` | boolean | `true` | none | false skips confirm dialog (`Panel.qml:419-421`) |

- Boolean parser tolerates CLI-string forms: string `"false"`, `"off"`, `"no"`, `"0"` (case-insensitive, trimmed) are false; numeric 0/false false; everything else true (`Panel.qml:59-68`, notably motivated by `omarchy bar set ... false` without `--json`).
- Settings are read via Omarchy `Panel.setting(name, fallback)`; host persists them in the widget's entry in `~/.config/omarchy/shell.json`; saved changes trigger `onSettingsChanged: root.refresh()`; opening always rescans (`README.md:98-109`, `Panel.qml:519`, external host `Panel.qml`). Plugin keeps no other state; removing deletes plugin folder/bar entry (`README.md:31-37`).
- `ignoredPorts`, `hiddenNames`, `showSystem` filtering happens before counts/alerting/sections; filter box only narrows displayed rows (`Panel.qml:119-125`, `Panel.qml:188-227`, `README.md:123-125`).

### 1.9 Refresh and timing

- Periodic timer `refreshSec * 1000`, `running: true`, `repeat: true`, `triggeredOnStart: true`; starts a scan immediately at startup and every interval while panel is open or closed (`Panel.qml:574-582`). Alert icon needs scans while closed.
- Panel open: `onOpenedChanged` clears cursor, calls `root.refresh()`, and resets list scroll to top (`Panel.qml:520-525`).
- Settings save: `onSettingsChanged` calls refresh (`Panel.qml:519`).
- Right click bar icon: refresh without opening (`Panel.qml:619-621`).
- Successful terminate/kill/stop: 700 ms `settle` timer then refresh (`Panel.qml:584-590`, `Panel.qml:496-499`).
- All refreshes go through `ScanQueue`; only one scan runs; any requests during a scan fold into one pending rerun after exit (`Panel.qml:140-151`, `lib/ScanQueue.qml:1-40`).

### 1.10 Loading, empty, error, busy and confirmation states

- Initial (`scanned === false`): hero meta `Scanning`; hero count blank; empty text `Scanning…`; bar tooltip `Ports` (`Panel.qml:321-336`, `Panel.qml:813-817`).
- Empty cases (`Panel.qml:809-817`):
  - scan error active → empty text hidden, error card shown.
  - query nonempty → `Nothing matches “<trimmed query>”.`
  - settings hide all listeners (`listeners.length > 0`) → `Everything listening is hidden by your settings.`
  - no listeners → `Nothing is listening.`
- Scan error card: `BorderSurface` visible with urgent 10% background, urgent 35% 1px border, radius `Style.cornerRadius`, caption text wrap (`Panel.qml:771-793`). Text is payload `error` if object with missing/invalid listeners, otherwise generic `Scan failed. Run bin/ports.py scan to see why.`; abort reasons fixed strings (`Panel.qml:170-174`, `Panel.qml:553-554`, `Panel.qml:601`).
- Status line: notice (action result; urgent if error) else first warning (dim) else Docker skipped note (dim); hidden if empty (`Panel.qml:504-514`, `Panel.qml:795-804`).
- Busy action: row opacity 0.45; action buttons hidden; `perform` ignores actions while `busyKey` set (`Panel.qml:411`, `Panel.qml:946-952`, `Panel.qml:1051`).
- Confirm dialog occupies entire panel content (`anchors.fill`, z 10), uses host ConfirmDialog with popup background, ink foreground, accent selected text, localized cancel + Stop/Kill/Terminate confirm button, default selection Cancel (`Panel.qml:422-429`, `Panel.qml:862-872`, external `ConfirmDialog.qml`).

---

## 2. Architecture, protocol, security and bounds

### 2.1 File responsibilities

| File | Responsibility |
|---|---|
| `Panel.qml` | Plugin entry; bar button (`BarIconButton`), popup (`KeyboardPanel` + `PanelKeyCatcher`), settings, timers, scanner/actor `Process`es, JSON handling, sections/filter/cursor, action orchestration, confirmation, rows/sections/tooltips (`Panel.qml:1-1079`). |
| `lib/ScanQueue.qml` | Tiny `QtObject` queue: one scan at a time; request while busy sets `_pending`; `finished()` schedules one coalesced rerun via `Qt.callLater`; imports only `QtQml` (`lib/ScanQueue.qml:1-40`). |
| `lib/dockerHost.js` | `.pragma library` JS deciding if `DOCKER_HOST` is local (`""` or `^unix://\S+$`) and building whitelisted helper environment (`PATH`, `LC_ALL`, optional Docker vars) (`lib/dockerHost.js:1-34`). |
| `bin/ports.py` | Python 3.9+ stdlib-only collector/actor: CLI `scan`, `signal`, `stop`; `ss`/`/proc`/Docker parsing, grouping, reach/URL/guess/actions, hardened signalling and container stop (`bin/ports.py:1-873`). |
| `manifest.json` | Plugin metadata, bar defaults/settings schema (`manifest.json:1-106`). |
| `lib/ScanQueue.qml`, `tests/` | Unit/QML/system tests; `tests/test_panel_markup.py` static QML source guards (`tests/`). |

### 2.2 Scan data flow

1. Root binds settings via `setting()` and derives `refreshSec`, flags, ignored/hidden lists, Docker env/note, helper path, output/deadline limits (`Panel.qml:33-90`).
2. Timer (or open/settings/right-click/settle) → `refresh()` → `scanQueue.request()` → `startScan()` when idle (`Panel.qml:140-151`, `Panel.qml:539-582`).
3. `startScan()` sets `scanner.command` from `scanCommand()` and `scanner.running = true`, starts 40 s scan deadline (`Panel.qml:133-151`, `Panel.qml:598-602`).
4. Quickshell `Process` spawns the argv array with `clearEnvironment: true` and helper environment; stdout collected via `StdioCollector { waitForEnd: true }`; output > 2 MiB aborts by SIGKILL; on `onStreamFinished` calls `applyScan(text)`, on `onExited` calls `scanQueue.finished()` (`Panel.qml:545-559`, `Panel.qml:88-90`).
5. Helper `scan` runs `ss` and optional Docker under bounds, parses/group/classifies/caps listeners, prints one JSON document (`bin/ports.py:816-834`, `bin/ports.py:837-869`).
6. `applyScan` parses JSON, validates array, updates `scanned`, `scanError`, `scannedAt`, `warnings`; replaces `listeners` only when serialized listener JSON changed, preserving hover/tooltip/cursor if identical (`Panel.qml:159-184`, `Panel.qml:111-114`).
7. Derived state: `shown` (settings filter), `networkCount`/`vpnCount`/`alerting`; `visibleListeners` (query), `yours`/`containers`/`others`/`ordered`; UI binds rows/sections/counter/icon (`Panel.qml:119-125`, `Panel.qml:188-227`, `Panel.qml:610-623`).

### 2.3 Action data flow

1. Row click/button/key → `perform(listener, action)` checks action exists, not busy, safe URL for open/copy; open runs `/usr/bin/xdg-open` detached and closes; copy runs `/usr/bin/wl-copy` detached and notices (`Panel.qml:400-418`).
2. Destructive actions go through optional confirm; `runPending` validates id/pid/start, builds actor argv, sets `busyKey`, starts actor deadline 50 s (`Panel.qml:450-477`, `Panel.qml:604-608`).
3. `actor` Process runs same sanitized helper env, output collector capped at 2 MiB, parses JSON `ok:true`/`error`, clears busy, notices, optionally restarts 700 ms settle refresh (`Panel.qml:561-572`, `Panel.qml:479-502`).
4. Python helper re-verifies PID identity/pidfd/ownership/start or container id/running state, performs syscall/docker, prints result JSON (`bin/ports.py:668-703`, `bin/ports.py:771-793`, `bin/ports.py:855-869`).

### 2.4 Exact CLI and JSON protocol

**Commands invoked by QML** (argv array, no shell):

- Scan: `/usr/bin/python3 -I <resolved-helper-path> scan --ignore=<ignoredPorts> [--udp] [--no-docker]` (`Panel.qml:133-138`, `Panel.qml:69`).
- Stop: `/usr/bin/python3 -I <helper> stop --container <12–64 lowercase hex id>` (`Panel.qml:456-462`).
- Signal: `/usr/bin/python3 -I <helper> signal --pid <pid> --start <start> --signal <term|kill>` (`Panel.qml:464-471`).

**Scan success output** (exit 0; compact JSON via `json.dumps(..., separators=(",", ":"))`, default ASCII escaping; `bin/ports.py:830-834`, `bin/ports.py:868-869`):

```json
{ "scannedAt": 1794906764,
  "listeners": [{
    "key": "tcp:42635:pid:112443", "proto": "tcp", "port": 42635,
    "addresses": ["0.0.0.0", "::"], "interfaces": [],
    "scope": "network", "url": "http://localhost:42635",
    "owner": {"kind": "process", "name": "python3", "pid": 112443,
              "verified": true, "owned": true, "start": 227621,
              "startedAt": 1794902276, "command": "python3 -m http.server 42635",
              "cwd": "/home/alice/code/site"},
    "actions": ["open", "copy", "terminate", "kill"]}],
  "warnings": [] }
```

Field rules:

- Top level: `scannedAt` integer Unix seconds; `listeners` array; `warnings` array of strings (`bin/ports.py:830-834`).
- Listener: `key`, `proto` (`tcp`/`udp`), `port` int, `addresses` unique insertion order, `interfaces` unique insertion order, `scope` (`local`/`overlay`/`network`), `url` `http://…:port` or `null`, `owner`, `actions` (`bin/ports.py:461-471`).
- Owner variants:
  - `kind: "process"`: `name`, `pid`, `verified`, `owned`, `start` (kernel clock ticks since boot, 0 when unverified/no details), `startedAt` (wall seconds, 0 if unknown), `command`, `cwd`; text fields truncated 512 (`bin/ports.py:341-357`, `bin/ports.py:594-616`).
  - `kind: "container"`: `id`, `name`, `image`, `project`, `service`, `startedAt`, `containerPort` (owner built at grouping); all text except `id` truncated 512 (`bin/ports.py:313-320`, `bin/ports.py:441-443`).
  - `kind: "unknown"`: `guess` string or `null`, `guessFrom` `"interface"`, `"port"` or `null` (`bin/ports.py:360-368`).
- Warnings are emitted for `ss` failures/oversize, Docker skip/failures, and >512 truncation; order: `ss` warnings (TCP then UDP), Docker warnings, truncation warning (`bin/ports.py:536-542`, `bin/ports.py:798-813`, `bin/ports.py:823-833`).
- QML accepts any payload with `Array.isArray(payload.listeners)`; `scannedAt` only if positive integer; `warnings` only if array (`Panel.qml:167-183`).

**Action success/failure**:

- Success: exit 0, stdout `{"ok":true}` (`bin/ports.py:859-869`).
- Failure: `ActionError` caught in `main`, stdout `{"error":"<message>"}`, exit 1 (`bin/ports.py:188-189`, `bin/ports.py:865-869`). QML shows `payload.error` or `"That did not work."` if parse/other failure (`Panel.qml:493-501`).
- Scan-level failure at CLI (e.g. malformed args) may exit 2 with argparse text on stderr; QML shows generic scan error because stdout is not valid JSON (`Panel.qml:167-174`, `bin/ports.py:838-855`).

### 2.5 Security hardening

| Area | Implementation | Citations |
|---|---|---|
| Interpreter isolation | Fixed `/usr/bin/python3` invoked with `-I` (isolated mode, ignores Python env/user site); never PATH-resolved | `Panel.qml:69-77`, `Panel.qml:134`, `bin/ports.py:837-873` |
| Environment clearing | QML `Process.clearEnvironment: true`; helper env only `PATH=/usr/bin:/bin`, `LC_ALL=C`, and selected Docker vars; no `HOME`, `PYTHON*`, `LD_*`, proxies | `Panel.qml:545-548`, `Panel.qml:561-564`, `lib/dockerHost.js:24-34` |
| No shell | All invocations use argv arrays: `Process.command`, `Quickshell.execDetached([...])`, Python `subprocess.Popen(list(argv), shell=False default)`; `ss`/docker arg lists | `Panel.qml:133-138`, `Panel.qml:413-417`, `Panel.qml:461-471`, `bin/ports.py:491-533`, `bin/ports.py:721-734` |
| PID identity/pidfd | Signal only own user, comm not `systemd`/`init` (service managers), exact `/proc/<pid>/stat` start time; opens `pidfd` **before** verifying; signals via `signal.pidfd_send_signal`; closes fd; refuses PID <=1 | `bin/ports.py:668-703`, `bin/ports.py:478-479`, tests `tests/test_ports_system.py:108-145` |
| Socket-holder binding | During scan, `ss` pid must still hold socket inode on exact reported fd, comm must match what `ss` prints, and start time read before/after /proc reads must be equal; mismatch → unverified/read-only (`start=0`, `owned=false`, no terminate/kill) | `bin/ports.py:632-658`, `bin/ports.py:619-629`, tests `tests/test_ports.py:517-595` |
| `ss` parsing anti-spoof | Process names raw between quotes; name cannot contain `)` (ss cuts there); greedy regex stops at `",pid=N,fd=N)`; inode read only after `users:(...)` region (or from ss columns if no users) so a process name containing `ino:`/fake entry cannot spoof holder/inode | `bin/ports.py:176-185`, `bin/ports.py:258-279`, tests `tests/test_ports.py:160-199` |
| Service-manager protection | Holders named `systemd`/`init` deprioritized for ownership; if only holder, forced `owned:false` (read-only) and helper signal rechecks comm | `bin/ports.py:27-31`, `bin/ports.py:413-429`, `bin/ports.py:692-693` |
| Docker locality | `DOCKER_HOST` accepted only `unix://\S+` in JS and Python; context inspected via `docker context inspect`, accepted only unix socket; remote host/context skipped with warning, not called; resolved local socket forced as `DOCKER_HOST` + `DOCKER_CONTEXT=default` for all calls | `lib/dockerHost.js:12-34`, `bin/ports.py:706-768`, tests `tests/test_ports_system.py:326-377`, `tests/test_ports_system.py:202-220` |
| Docker ids/args | Container ids validated 12–64 lowercase hex before any call; `ps` stdout tokens filtered to id regex before `inspect`; stop rechecks id and `State.Running`; no shell | `bin/ports.py:479`, `bin/ports.py:771-793`, `Panel.qml:456-459` |
| URL validation | Helper builds URL from numeric parsed address/port; QML rechecks exact regex before `xdg-open`/`wl-copy`; `listener_url` handles IPv4-mapped/IPv6 bracket; only TCP gets URL | `bin/ports.py:371-387`, `Panel.qml:404-408` |
| Markup/XSS | Every plugin-owned `Text` sets `TextFormat.PlainText`; static test requires it; host components (`PanelHero`, `PanelToolTip`, `ConfirmDialog`, `PanelActionButton`, bar tooltip) also use PlainText | `tests/test_panel_markup.py:42-56`, `Panel.qml` all `Text` items, e.g. `Panel.qml:697-713`, `Panel.qml:779-792` |
| Clipboard privacy | Editable filter `TextField` lives in `Loader` with `active: root.opened` and is destroyed on close; prevents Qt editable inputs following Wayland clipboard while panel closed; static test guards | `Panel.qml:716-769`, `tests/test_panel_markup.py:108-146`, `README.md:183-185` |
| Output/deadline bounds | Helper caps child stdout+stderr at 4 MiB combined and kills on timeout/oversize; caps fields 512 chars/list 512; QML caps helper stdout at 2 MiB, kills at 40 s scan/50 s action | `bin/ports.py:491-533`, `bin/ports.py:172-174`, `Panel.qml:84-90`, `Panel.qml:553-554`, `Panel.qml:568-569`, `Panel.qml:598-608` |
| Helper child timeouts | `ss` 5 s/protocol; Docker context 5 s; other Docker calls default 10 s; `docker stop` 30 s | `bin/ports.py:798-813`, `bin/ports.py:721-758`, `bin/ports.py:771-779` |
| Error text bounds | Docker error uses last nonempty line cut to 240 chars; parse/endpoint checks avoid passing raw docker output as commands | `bin/ports.py:545-547`, `bin/ports.py:732-733` |

### 2.6 Bounds and performance design

- Constants: `MAX_TEXT=512`, `MAX_LISTENERS=512`, `MAX_CHILD_OUTPUT=4 MiB` (`bin/ports.py:172-174`); QML `maxHelperChars=2 MiB`, `scanDeadlineMs=40000`, `actionDeadlineMs=50000` (`Panel.qml:88-90`).
- `truncate` returns up to 512 chars ending `…` if over (`bin/ports.py:194-196`). Applies to process name/command/cwd, Docker name/image/project/service, interface name 64 (`bin/ports.py:247`, `bin/ports.py:313-320`, `bin/ports.py:341-357`).
- `limit_listeners` keeps first 512 after sort and appends warning `Showing the first 512 of N listeners` (`bin/ports.py:536-542`, `bin/ports.py:831-833`).
- `run_bounded` uses `Popen(stdin=DEVNULL, stdout/stderr=PIPE)`, `selectors` reading 64 KiB chunks, cumulative limit across stdout+stderr, monotonic deadline for both reading and final `wait`; kills child and reaps on any exception; decodes with replacement (`bin/ports.py:491-533`). `run_docker` translates `FileNotFoundError`/`OSError`/`OutputTooLarge`/`TimeoutExpired`/nonzero exit into `ActionError` (`bin/ports.py:721-734`).
- Worst-case child deadlines: scan = 5 s TCP `ss` + 5 s UDP `ss` (if UDP on) + 5 s context inspect + 10 s `docker ps` + 10 s `docker inspect` = **35 s**; stop = 5 s context + 10 s inspect + 30 s stop = **45 s**; QML deadlines 40 s/50 s sit just above (`Panel.qml:84-90`, README `README.md:167-173`). `signal` spawns no child (pure Python/proc/pidfd).
- One helper process per scan/action; one scan at a time; queued requests coalesce to one rerun (`lib/ScanQueue.qml:22-39`).
- QML avoids list rebuild if listener JSON identical (`Panel.qml:111-114`, `Panel.qml:179-183`), preserving hover/tooltip/scroll; still parses/compares every scan.
- Docker scan avoids Docker entirely when `includeDocker=false`, `dockerIsLocal=false`, or `docker` not found on restricted PATH (`Panel.qml:136`, `bin/ports.py:823`). It still invokes Docker context only when `DOCKER_HOST` unset; with local host set, scan uses `docker ps` + `docker inspect` (`bin/ports.py:746-768`).
- Helper scan uses `shutil.which("docker")` (PATH `/usr/bin:/bin`) and `ss` resolved from same PATH; no elevated privileges (`README.md:144-166`).

### 2.7 Dependencies and commands read

- Runtime host requirements (`README.md:20-26`): Omarchy 4+, `/usr/bin/python3` 3.9+, `ss` from iproute2, optional Docker CLI/daemon, `/usr/bin/xdg-open`, `/usr/bin/wl-copy` for open/copy.
- Python stdlib imports (`bin/ports.py:12-25`): `argparse`, `datetime`, `functools`, `ipaddress`, `json`, `os`, `re`, `selectors`, `shutil`, `signal`, `subprocess`, `sys`, `time`, `pathlib.Path`.
- Linux interfaces read:
  - `/proc/stat` `btime` (`bin/ports.py:565-576`).
  - `/proc/<pid>/stat` starttime field 22 parsed after last `)` (`bin/ports.py:550-555`), `/proc/<pid>/comm`, `/proc/<pid>/cmdline` (NUL-separated), `/proc/<pid>/cwd` symlink, `/proc/<pid>/fd/<fd>` symlink to `socket:[inode]` (`bin/ports.py:594-658`).
  - pidfd syscalls via Python `os.pidfd_open`/`signal.pidfd_send_signal` (`bin/ports.py:680-703`).
- Commands:
  - `ss -H -l -n -p -e --tcp` and optionally `--udp` (`bin/ports.py:798-813`).
  - `docker context inspect --format "{{.Name}} {{.Endpoints.docker.Host}}"` (`bin/ports.py:751-752`).
  - `docker ps --quiet --no-trunc` (`bin/ports.py:786`).
  - `docker inspect <ids…>` (`bin/ports.py:791`).
  - `docker inspect --format "{{.State.Running}}" <id>` then `docker stop <id>` (`bin/ports.py:776-779`).
  - `/usr/bin/xdg-open <validated-url>` and `/usr/bin/wl-copy <validated-url>` (`Panel.qml:413-417`).
- Python helper never makes network requests; Docker local socket only (`README.md:164-166`). No writes outside plugin dir by helper; Docker stop is only state mutation on host (`README.md:28-29`, `bin/ports.py:771-779`).

---

## 3. Host dependencies on Omarchy / Quickshell

### 3.1 Exact imports in `Panel.qml`

`Panel.qml:16-23`:

- `import QtQuick`
- `import QtQuick.Controls` (used for `ScrollBar`; `TextField` resolves to qs.Ui's custom TextField, which exposes `foreground`)
- `import Quickshell`
- `import Quickshell.Io` (`Process`, `StdioCollector`)
- `import qs.Commons` (`Color`, `Style`, `Util`, `Border`)
- `import qs.Ui` (host UI kit types)
- `import "lib"` (`ScanQueue.qml`)
- `import "lib/dockerHost.js" as DockerHost`

`lib/ScanQueue.qml:12` imports only `QtQml`; `lib/dockerHost.js` is a plain `.pragma library` with no imports.

### 3.2 Host APIs actually used

| Namespace/type | Referenced properties/methods/signals | Repo citations | Host role (external ref confirms) |
|---|---|---|---|
| `Panel` (qs.Ui) | `moduleName`, `ipcTarget`, `manageIpc`, `bar`, `settings`/`setting()`, `opened`, `open`/`close`/`toggle`/`switchPanel(direction)`, `onSettingsChanged`, `onOpenedChanged`, `implicitWidth/Height` | `Panel.qml:25-90`, `Panel.qml:415`, `Panel.qml:519-531`, `Panel.qml:643`, `Panel.qml:653` | Popup widget base owning `open` state (`PanelController`) + ShellIpc; `setting(name,fallback)` reads `settings` object; `switchPanel` delegates to bar |
| `BarIconButton` (qs.Ui) | `bar`, `text`, `active`, `tooltipText`, `onPressed: function(buttonCode)` | `Panel.qml:610-623` | Extends host `WidgetButton`: bar slot, optical glyph/font, active color animation, tooltip via `bar.showTooltip`, press scale, click registration; emits `pressed(int)` |
| `KeyboardPanel` (qs.Ui) | `anchorItem`, `owner`, `bar`, `open`, `focusTarget`, `contentWidth/Height`, `fittedContentWidth`, `fittedContentHeight`, `loadedContent`, `loadedContentHeight`, `content: PanelKeyCatcher {…}` | `Panel.qml:625-874`, `Panel.qml:343-347` | Layer-shell popup anchored to bar button; lazy-builds content on first open and keeps it; card padding/border/animations, screen clamping, outside-click dismissal, single-popup coordination, keyboard focus prime |
| `PanelKeyCatcher` (qs.Ui) | `blocked`, `onCloseRequested`, `onTabRequested(direction)`, `onMoveRequested(dx,dy)`, `onActivateRequested`, `onDeleteRequested`, `onTextKey(t)` | `Panel.qml:635-683` | Key dispatcher (`Keys.BeforeItem`) mapping Esc/Tab/Down/j/Up/k/Left/Right/h/l/Enter/Space/Delete/x/X/single-char text to semantic signals |
| `PanelHero` (qs.Ui) | `title`, `meta`, `foreground`, `fontFamily`, `iconComponent`, `trailingControl` | `Panel.qml:690-714` | Standard panel header; icon + title/meta (meta uppercased) + trailing control; PlainText |
| `ConfirmDialog` (qs.Ui) | `opened`, `message`, `confirmText`, `selectedIndex`, `background`, `foreground`, `selectedText`, `fontFamily`, `onCanceled`, `onConfirmed` | `Panel.qml:422-429`, `Panel.qml:862-872` | Modal overlay: scrim, card, Cancel/Confirm buttons, destructive accent, keyboard helper; default `selectedIndex: 1`; repo explicitly sets 0 |
| `CursorSurface` (qs.Ui) | `hasCursor`, `foreground` (plus width/implicitHeight/opacity children) | `Panel.qml:939-954` | `BorderSurface` with shared hover-cursor fill/border from Style tokens, 60 ms color animation |
| `PanelActionButton` (qs.Ui) | `iconText`, `tooltipText`, `foreground`, `hoverColor`, `fontFamily`, `onClicked`, `onHovered(isHovered)` | `Panel.qml:1053-1068` | 22×22 (scaled) icon button with own tooltip and urgent hover tint |
| `PanelToolTip` (qs.Ui) | `visible`, `text`, `fontFamily` | `Panel.qml:1073-1077` | Styled Qt Quick Controls `ToolTip`; 400 ms delay, border/fill/theme font |
| `PanelSeparator` (qs.Ui) | `foreground` | `Panel.qml:886` | 1 px foreground 12%-alpha divider |
| `PanelSectionHeader` (qs.Ui) | `text`, `foreground`, `fontFamily` | `Panel.qml:913-920` | Small caps-style bold caption (`Qt.darker(fg,1.4)`, 10 px default) |
| `BorderSurface` (qs.Ui) | `color`, `borderSpec`, `radius`, padding/insets, width/height | `Panel.qml:771-777` | Rectangle-compatible surface with Omarchy border specs |
| `TextField` (qs.Ui, via `QtQuick.Controls` import) | `placeholderText`, `foreground`, `font.family`, `text`, `activeFocus`, `implicitHeight`, `cursorPosition`, `insert()`, `Keys.onPressed` | `Panel.qml:725-767` | qs.Ui wrapper around Qt Quick Controls TextField adding `foreground`, hover/focus border, padding, selection tint |
| `qs.Commons` tokens/functions | `Color.foreground`, `Color.urgent`, `Color.accent`, `Color.popups.background`; `Style.font.family/display/displayLarge/body/caption`, `Style.space()`, `Style.spacing.xl`, `Style.cornerRadius`, `Style.duration()`; `Util.alpha()`; `Border.flat(color,width)` | `Panel.qml:33-36`, `Panel.qml:382`, `Panel.qml:632-633`, `Panel.qml:774-777`, `Panel.qml:829`, `Panel.qml:866-868` | Theme/style singletons and color/border helpers |
| `Quickshell` top-level | `Quickshell.env("HOME" | "DOCKER_HOST" | "DOCKER_CONTEXT" | "DOCKER_CONFIG")`, `Quickshell.execDetached([...])` | `Panel.qml:37`, `Panel.qml:78-82`, `Panel.qml:414`, `Panel.qml:417` | Environment access and detached process execution |
| `Quickshell.Io` | `Process { clearEnvironment, environment, command, running, signal(9), onExited, stdout: StdioCollector { waitForEnd, text, onDataChanged, onStreamFinished } }` | `Panel.qml:545-572` | Child process management and bounded stdout collection |
| Standard Qt | `Qt.darker`, `Qt.resolvedUrl`, `Qt.callLater` (in ScanQueue), `Timer`, `Flickable`, `ScrollBar`, `Loader`, `Component`, `Repeater`, `Column`, `Row`, `Item`, `Rectangle`, `MouseArea`, `Text`, `Behavior`/`ColorAnimation`, `Keys` | throughout `Panel.qml`, `lib/ScanQueue.qml:38` | Qt Quick/QtQml |

- Host default token values (external host reference, base font 12, spacing/font scale 1): `Style.space(px)` = `round(px * spacingScale * fontScale)` floor 1, so `Style.space(n)` = `n` at defaults; `Style.font.caption=10`, `body=12`, `bodySmall=11`, `title=14`, `display=24`, `displayLarge=28`; `Style.spacing.xl=10`; `Style.cornerRadius` mirrors compositor rounding (0 default); `Style.gapsOut=5`; `Style.spacing.popupPadding=14`; `Style.duration(ms)` returns 0 when reduce-motion is on; `Style.font.family` defaults `"monospace"` (fontconfig alias resolved to Nerd Font in Omarchy). This explains why repo uses `Style.space(440)` etc. rather than raw pixels.
- Host `Style.space` scaling means all repo dimensions scale with user font/spacing scale; KDE shim should preserve this proportional behavior rather than map blindly to `Kirigami.Units.gridUnit`.

### 3.3 What a KDE Plasma 6 rebuild must shim or replace

For a **stock Plasma 6 panel applet / plasmoid** (or custom layer-shell Qt shell):

| Omarchy/Quickshell dependency | KDE/Plasma 6 replacement | Difficulty / notes |
|---|---|---|
| `Panel` base (`opened`, controller, `setting()`, `onSettingsChanged`, IPC, `switchPanel`) | `PlasmoidItem` root (`compactRepresentation`/`fullRepresentation`, `expanded`/`Plasmoid.expanded`, `Plasmoid.configuration` + `configurationChanged`); custom C++/DBus if summon/toggle IPC needed; Tab across bar panels likely no direct Plasma equivalent | Medium-high: lifecycle, focus, and `manageIpc:false` assumptions do not map 1:1. `Panel.qml` relies on `opened` and `root.close()`/`toggle()`; map these to `Plasmoid.expanded`/helpers. `setting(name,fallback)`/KConfig fallback and string-bool parsing must be preserved if importing settings. |
| `KeyboardPanel` popup | Plasma's panel popup via `PlasmoidItem` full representation, or custom `PlasmaCore.Dialog`/`PlasmaExtras.Representation`/layer-shell-qt card | High: positioning under bar icon, screen clamping, `440`/`680` caps, lazy content, outside click, keyboard focus, single-popup behavior, animations, and "content stays built but filter destroyed on close" need deliberate implementation. If using Plasma's built-in popup, the host owns window/focus/animation and may instantiate `fullRepresentation` eagerly or keep it alive; `Loader.active: opened` still protects clipboard. |
| `BarIconButton` / `WidgetButton` | Compact representation `MouseArea`/`ToolButton` + `Text` (Nerd Font) or `Kirigami.Icon`; `PlasmaCore.ToolTipArea` for tooltip; left click toggles `expanded`; right click refresh (`acceptedButtons: Left|Right`); active color `Kirigami.Theme.negativeTextColor` / highlight | Medium: host bar slot sizing/optical glyph centering/press scale/animation/tooltip registration must be recreated; glyph font availability is a separate deployment risk. |
| `PanelKeyCatcher` | Custom `Item` with `Keys.priority: Keys.BeforeItem` and the same semantic signals/key mapping (Escape/Tab/Backtab/Down/j/Up/k/Left/h/Right/l/Return/Enter/Space/Delete/x/X/single chars), plus `blocked` when filter focused and confirm not open | Low-medium: self-contained; copy key semantics exactly (including `Space` activate, `h/l` ignored in list, uppercase `K` kill, lowercase `x` delete). |
| `ConfirmDialog` | Custom `Rectangle`/`Item` overlay implementing same fields (`opened`, `message`, `confirmText`, `selectedIndex`, styling, scrim, Cancel/Confirm hit areas) or `Kirigami.Dialog` | Low-medium: custom shim is easiest for exact layout/keyboard/safe default `selectedIndex=0`; using `Kirigami.Dialog` changes button order/size/labels/keyboard behavior and may default focus to destructive button. |
| `CursorSurface` | `Rectangle` with `hasCursor` fill/border, `Style.hoverFillFor` equivalents, 60 ms color animation | Low: small shim. |
| `PanelActionButton` | Custom `Item`/`ToolButton` with 22×22-ish hit area, icon Text, hover color, tooltip, clicked/hovered signals | Low-medium: recreate hover/pressed/tooltip and `buttonsHovered` suppression. |
| `PanelToolTip` | `ToolTip` (QtQuick.Controls) or `PlasmaCore.ToolTipArea`; 400 ms delay; theme background/border/text/font; multi-line text; visible binding to hover/buttonsHovered | Medium: Plasma `ToolTipArea` attaches differently and may not allow row-internal suppression/tooltips as easily; standard `ToolTip` inside popup works but needs consistent stacking/edge behavior. |
| `PanelHero`, `PanelSectionHeader`, `PanelSeparator`, `BorderSurface` | Local QML components using `Kirigami.Theme` / `Kirigami.Units`; `Rectangle` for surfaces/separators; `Border` helper or simple `border.color/width` | Low-medium: simple, but exact typography/letter-spacing/alpha values (meta uppercase, caption 10 bold, header dim, divider 12% alpha) must be copied to preserve look. |
| `Style`, `Color`, `Util`, `Border` | Local `Style`/`Theme` shim: `style.space(px)` scaling by font/spacing scale (or fixed 1.0 for 1:1); font tokens derived from base 12 (10/11/12/14/24/28); `duration(ms)` optional reduce-motion; `Color.foreground/urgent/accent/popups.background` from `Kirigami.Theme`/`PlasmaCore.Theme`; `Util.alpha` via `Qt.rgba`; `Border.flat` simple | Medium and decision-heavy: KDE palette/font/radius differ from Omarchy; define whether 1:1 means exact Omarchy defaults or KDE-native theme adaptation. Nerd Font family also differs. |
| `qs.Ui` `TextField` | Standard QtQuick `TextField` with local styling or custom wrapper exposing `foreground` (plugin sets `foreground`, `font.family`; host component adds border/focus/padding) | Low-medium: standard `TextField` has `color`, not `foreground`; either wrapper or change call site. Must stay inside open-only `Loader`. |
| `Quickshell.env` | C++ plugin/QProcess `qEnvironmentVariable` / `QProcessEnvironment` / `QDir::homePath`, or wrapper process | Medium: QML alone in Plasma cannot reliably read arbitrary process env for `DOCKER_HOST`/`DOCKER_CONTEXT`/`DOCKER_CONFIG`/`HOME`. C++ backend or an `/usr/bin/env` helper process is needed. Must preserve sanitized helper env whitelist. |
| `Quickshell.Io Process`/`StdioCollector` | C++ `QProcess` backend (preferred for clean env, 2 MiB stdout cap, kill on 40/50 s deadlines, exit code) or `Plasma5Support.DataSource` executable engine | Medium-high: Python helper can be called via `/usr/bin/env -i` wrapper from QML, but exec engine gives less control over env, kill, output cap, and exit result; C++ `PortsRunner` preserving scan queue protocol is cleaner. |
| `Quickshell.execDetached` | C++ `QProcess::startDetached` (inheriting session env, essential for `wl-copy`/`xdg-open` Wayland env), or `Qt.openUrlExternally`/`QClipboard` | Low-medium: preserve direct argv and validated URL; for wl-copy need session env and `wl-clipboard`; X11 fallback decision needed. |
| Settings persistence | KConfig XML/*.kcfg + `config/config.qml` KCM page (`Kirigami.FormLayout`, SpinBox 2–120, ComboBox enum, TextFields, CheckBoxes) + `Plasmoid.configuration`; optionally migration/import from Omarchy `shell.json` | Medium-high: plugin uses `setting(name,fallback)` and `onSettingsChanged`; KConfig supplies typed values and `configurationChanged`; CLI `omarchy bar set` replacement (`kwriteconfig6` etc.) and schema names/defaults must be documented. |
| `bar` object (`bar.foreground`, `bar.urgent`, `bar.fontFamily`) | Provide a small `bar`-like theme object or replace direct checks with shim `Color`/`Style`; `BarIconButton`/`KeyboardPanel` params drop/replace | Low once shim exists; if `bar` is null, plugin falls back to `Color.*` and `Style.font.family` (`Panel.qml:33-36`), so can keep fallback path. |

- **Invocation path on KDE:** `Qt.resolvedUrl("bin/ports.py")` works for unpacked filesystem plasmoids; if package is qrc-only, resolve/extract helper or ship an installed external helper and expose path through C++/config. Preserve `/usr/bin/python3 -I` and helper env.
- **Dependencies to package/document on CachyOS:** `python` (3.9+; currently 3.14 in this environment), `iproute2` (`ss`), `xdg-utils`, `wl-clipboard` on Wayland, optional `docker`; Nerd Font family for glyphs (`Symbols Nerd Font`/`ttf-nerd-fonts-symbols` or a patched monospace font) and optionally font fallback config.

---

## 4. Test suite and current run status

### 4.1 Files and coverage

| Test file | Tests | Coverage |
|---|---:|---|
| `tests/test_ports.py` | 65 | Pure helper behavior: ignored port parsing/ranges/clamping/junk (4); address classification and v4-mapped URL (4); `ss` TCP/UDP parsing incl. weird process names/inode isolation (6); endpoint splitting incl. IPv6 `%iface` (4); Docker `inspect` port extraction (1); Docker/process start-time conversion (6); `build_listeners` grouping/guesses/VPN/URL/scope/actions/sorting/container claiming/read-only (26); socket-holder verification against fake `/proc` incl. pid reuse/fd/inode/comm/start-time races/IPv6 halves (10); output truncation/cap/warning (4). |
| `tests/test_ports_system.py` | 36 | Live Linux/system tests: real `/proc` describe own child/pid1/exited/fake fd holder (4); real SIGTERM/SIGKILL/refusals (6); container stop with fake Docker, malformed ids, remote context/host refusal, local context resolution, stop failure (8); CLI `scan` against real `ss`+child listener, weird comm name, `--ignore`, `--udp`, signal success/refusal, fake-PATH Docker scenarios (15); `run_bounded` output/timeout kill (3). |
| `tests/test_panel_markup.py` | 7 | Static QML source guards: every plugin `Text` has `TextFormat.PlainText` (2); every `duration:` goes through `Style.duration()` (1); editable inputs exist only inside `Loader.active` depending on `opened` (3); `dockerHost.js` note matches `ports.REMOTE_DOCKER` (1). |
| `tests/qml/tst_docker_host.qml` | 6 | QML JS tests for `isLocal`/`helperEnvironment`: unset, unix pass-through, remote host rejection list, context/config pass only when no host, fixed env keys/PATH/LC_ALL. |
| `tests/qml/tst_scan_queue.qml` | 5 | QML tests for `ScanQueue`: idle immediate start, mid-scan rerun, coalescing multiple requests, no pending no start, pending survives another scan starting first. |
| `tests/test_panel_qml.py` | 1 | Locates Qt 6 `qmltestrunner` (`/usr/lib/qt6/bin/qmltestrunner` or `qmltestrunner6`; skip if absent), runs `-input tests/qml` with `QT_QPA_PLATFORM=offscreen`, timeout 60 s, asserts exit 0 and stdout contains `0 failed`. |

### 4.2 Commands and results on this machine

No packages were installed. Environment: Python `3.14.10`; `ss` from `iproute2-7.3.0`; `/usr/lib/qt6/bin/qmltestrunner` exists (Qt 6.12.1, CachyOS build); `omarchy` CLI not found.

```text
$ python3 -m unittest discover -s tests -v
...
Ran 109 tests in 3.568s
OK
```

(Second run of `python3 -m unittest discover -s tests` gave `Ran 109 tests in 3.444s / OK`; 109 = 7 markup + 1 QML-wrapper + 65 helper unit + 36 system.)

```text
$ python3 -m unittest tests.test_panel_qml -v
test_qml (tests.test_panel_qml.QmlTests.test_qml) ... ok
Ran 1 test in 0.196s
OK
```

```text
$ QT_QPA_PLATFORM=offscreen /usr/lib/qt6/bin/qmltestrunner -input tests/qml
PASS   : qmltestrunner::DockerHost::* (6 tests + init/cleanup)
PASS   : qmltestrunner::ScanQueue::* (5 tests + init/cleanup)
Totals: 15 passed, 0 failed, 0 skipped, 0 blacklisted, 161ms
exit=0
```

```text
$ omarchy plugin validate .
# not runnable here: omarchy CLI not installed
```

Repository left clean; test-generated `__pycache__` directories removed (`git status --short --ignored` empty).

### 4.3 Coverage gaps relevant to a port

- No automated QML tests for `Panel.qml` itself (host shell not loadable here): filtering, grouping/counts, alerting rules, `startedAgo`, `detail`, `safeUrl`, keyboard/confirm state machine, cursor stability, settings parsing, right-click refresh, error/empty states, and `Panel` + `ScanQueue` integration are only partly covered by static markup tests.
- No end-to-end test of `scan()` combining `ss` + Docker, or of Docker-published UDP being shown when `--udp` is off. `tests/test_ports.py` tests `container_ports` directly; `tests/test_ports_system.py` uses a fake Docker that returns no containers.
- No test for `run_bounded` output cap across stdout+stderr combination, stdin `/dev/null`, or `docker stop` 30 s timeout specifically beyond generic timeout test.
- No test for `listener_url` malformed/out-of-range port values or `safeUrl` edge cases; no test for `xdg-open`/`wl-copy` invocation.
- `test_panel_markup.py` guard is regex/brace-based; if the KDE port renames/wraps `Loader` or changes host component `TextField`, update guards accordingly. QML tests need Qt 6 `qmltestrunner` available on CachyOS; otherwise `test_panel_qml.py` silently skips.

---

## 5. UI/UX parity surface

This section records every visual/interaction detail encoded in the repo plus host defaults needed to reproduce it. Host-token numeric defaults are external reference (`Style.qml` at base 12, scale 1); repo uses tokens so actual values vary with theme.

### 5.1 Layout and geometry

- Root `Panel` implicit size = bar button implicit size (`Panel.qml:516-517`); bar button fills root and uses host `BarIconButton` slot/optical glyph sizing (external host `Style.bar.iconSlot` 27, `iconFont` 13, `iconCanvas` 16, `iconSize` 12 at base 12).
- Popup content width cap: `Style.space(440)`; height cap: `Style.space(680)`; both passed through `fittedContentWidth`/`fittedContentHeight` so host clamps to screen/available card area (`Panel.qml:632-633`; external host `KeyboardPanel` subtracts margins/gap and adds popup padding/border insets). Host defaults (external): `Style.spacing.popupPadding = 14`, `Style.gapsOut = 5`, border surface padding; card width/height are outer card dimensions, inner content subtracts border/padding insets.
- Root content `Column` `layout`: width parent, `spacing: Style.space(12)` (`Panel.qml:685-688`).
  - `PanelHero`: full width; icon radar glyph at `Style.font.display` (24 default), title `Ports` host `Style.font.title` bold (14), meta host caption bold uppercase letter-spacing 1.2 dim (10), trailing count `Style.font.displayLarge` bold (28) (`Panel.qml:690-714`; external `PanelHero.qml`).
  - Filter `Loader`: full width, height field implicit height; when closed/destroyed holds last height (`fieldHeight`) to avoid card reflow during fade (`Panel.qml:723-733`). Host `TextField` implicitHeight default ≈30 px (font body 12 + vertical padding 7×2 + borders) (`qs.Ui/TextField.qml` external).
  - Error `BorderSurface` (visible only on scanError): full width; height `errorText.implicitHeight + Style.spacing.xl * 2` (xl=10 default); text margins 12; caption 10 wrap; background `Util.alpha(urgent,0.10)`, border `Border.flat(Util.alpha(urgent,0.35), 1)`, radius `Style.cornerRadius` (0 default) (`Panel.qml:771-793`).
  - Status `Text`: full width; caption 10 wrap; visible if nonempty (`Panel.qml:795-804`).
  - Empty/loading `Text`: full width; top/bottom padding `Style.space(8)`; centered; dim body 12 wrap (`Panel.qml:806-822`).
  - `Flickable`: visible when rows exist; full width; height `min(listColumn.implicitHeight, Style.space(430))`; clip; vertical flick; `StopAtBounds`; interactive only when content taller; `ScrollBar.AsNeeded` (`Panel.qml:825-836`). List `Column` spacing `Style.space(10)` (`Panel.qml:838-846`).
    - Each `Section`: `Column`, visible if rows > 0, width parent, spacing `Style.space(4)`; contains `PanelSeparator`, `Style.space(4)` spacer, `SectionHead`, rows `Repeater` (`Panel.qml:876-903`). Section title exact uppercase strings `YOUR PROCESSES`, `CONTAINERS`, `SYSTEM` (`Panel.qml:843-845`); header count right margin 8, caption bold dim (`Panel.qml:905-934`).
    - `ListenerRow` (`CursorSurface`): full width; `implicitHeight = max(Style.space(40), texts.implicitHeight + Style.space(12))` (min 40 default); opacity 0.45 busy; has cursor fill host `Style.hoverFillFor` (foreground 8% default) and hover-cursor border (foreground 25% default, 1 px) with 60 ms ColorAnimation (`Panel.qml:939-954`; external `CursorSurface`).
      - Reach dot: 6×6 (`Style.space(6)`), radius half, left margin 8, vertically centered; color transparent local / `urgent` network / `Util.alpha(ink,0.5)` overlay (`Panel.qml:966-977`).
      - Port text: left of dot right + 8; width `Style.space(56)`; body 12 bold ink; `":" + port` (`Panel.qml:979-991`).
      - Text column: left port right + 6, right trailing left − 8, centered, spacing 2 (`Panel.qml:993-1000`); title body 12 bold ink unless guessed (dim, not bold), `ElideRight` (`Panel.qml:1002-1011`); meta caption 10 dim, `ElideMiddle` (`Panel.qml:1013-1022`).
      - Trailing `Item`: right margin 4; width `Style.space(98)`; height `Style.space(24)`; vertically centered (`Panel.qml:1025-1031`). Reach tag right margin 6, caption 10 bold, letterSpacing 1.2, urgent for network else dim; visible when no cursor (`Panel.qml:1033-1045`). Action `Row` right, spacing 2, visible `hasCursor && !busy`; buttons host `PanelActionButton` default size `round(max(Style.space(22), iconFont+2*sm)) | 1` = 23 px at base 12? External host: fontSize `Style.font.icon` (title=14 default), `Style.spacing.sm=4`, so `max(22,22)=22 | 1 = 23`; row 98 fits up to 4 buttons at 23 + 3×2 = 98 exactly (`Panel.qml:1047-1069`; external `PanelActionButton.qml`). Host action button hover fill `hoverFillFor` 8%, 60 ms color animation; icon font `Style.font.icon` (14).
  - Footer shortcuts `Text`: full width, centered, caption 10 dim, elide right, visible rows exist (`Panel.qml:849-859`).
- Host popup animations (external `KeyboardPanel`): card fade/scale in 180 ms / out 120 ms, scale 0.97→1 from bar-facing origin, height grow 200 ms bezier, morph 220 ms on panel switch; content opacity fade; plugin adds icon color animation 240 ms (`Panel.qml:703`), host CursorSurface/PanelActionButton 60 ms. Motion tests require all durations through `Style.duration` (`tests/test_panel_markup.py:59-66`).

### 5.2 Colors and semantic tokens

| Token/expression | Usage | Citations |
|---|---|---|
| `ink = bar ? bar.foreground : Color.foreground` | Main text, icons, borders, cursor surface foreground | `Panel.qml:33`, passed to components throughout |
| `urgent = bar ? bar.urgent : Color.urgent` | Network reach dot/tag, alerting bar/hero icon, error card tint/border, destructive hover/button, error notice | `Panel.qml:34`, `Panel.qml:700`, `Panel.qml:774-776`, `Panel.qml:800`, `Panel.qml:976`, `Panel.qml:1040`, `Panel.qml:1061` |
| `dim = Qt.darker(ink, 1.55)` | Meta/status/footer/header count/empty/status dim text, guessed title, guessed tag, overlay tag | `Panel.qml:35`, `Panel.qml:800`, `Panel.qml:818`, `Panel.qml:855`, `Panel.qml:929`, `Panel.qml:1006`, `Panel.qml:1018`, `Panel.qml:1040` |
| `Color.popups.background` | Confirm dialog background | `Panel.qml:866` |
| `Color.accent` | Confirm selected button text | `Panel.qml:868` |
| `Util.alpha(ink, 0.5)` | VPN/overlay reach dot | `Panel.qml:976` |
| `Util.alpha(urgent, 0.10)` / `0.35` | Error card fill/border | `Panel.qml:775-776` |
| Host `Border.flat` | Error border; host surfaces plain borders | `Panel.qml:776` |
| Host `PanelHero` dim | Its meta text is `Qt.darker(foreground, 1.4)` and title foreground; meta uppercase | external `PanelHero.qml` |
| Host `PanelSectionHeader` color | `Qt.darker(foreground, 1.4)` caption bold | external `PanelSectionHeader.qml` |
| Host tooltip colors | `Color.tooltip.background/text/border`, font `Style.font.bodySmall` | external `PanelToolTip.qml` |
| Host ConfirmDialog | Scrim `Util.alpha(Color.background, 0.7)`; destructive urgent border/fill (`urgent` 22% selected); Cancel border selected accent/foreground | external `ConfirmDialog.qml` |

### 5.3 Typography and Nerd Font icon glyphs

- Family: `bar.fontFamily` fallback `Style.font.family` (default `"monospace"` -> Nerd Font alias in Omarchy) (`Panel.qml:36`). All `Text` use `Text.PlainText`.
- Sizes via host tokens only: caption 10 (meta, section count, status, footer, reach tag, error body, confirmation buttons/message host title 14), body 12 (port, title, empty text), display 24 (hero icon), displayLarge 28 (hero count), title 14/meta via PanelHero, tooltip bodySmall 11, action icon font 14, section header caption 10.
- Bold: port, non-guessed title, section count, reach tag, hero title (host), meta (host), section header (host), hero count; guessed title not bold.
- Letter spacing: reach tag 1.2; PanelHero meta 1.2 (host).
- Icon glyphs are codepoints constructed at runtime (`Panel.qml:92-100`):
  - `radar`: `U+F0437` (bar icon and PanelHero icon)
  - `open`: `U+F03CC`
  - `copy`: `U+F018F`
  - `stop` and `terminate`: both `U+F04DB`
  - `kill`: `U+F068C`
  - Action keys map via `glyphs[action]` (`Panel.qml:1058`); missing action glyph would be empty. These are Nerd Fonts Material Design range codepoints; a Nerd Font (or font with these PUA glyphs) must be selected/fallback on CachyOS/KDE.
- Other text symbols: `↵` in footer, middle dot `·` separators, arrow `→` in container meta/tooltip, ellipsis `…` in scanning/truncation/error, curly quotes in no-match message, `→` etc. All plain text.

### 5.4 Popup mechanics, focus, clipboard, tooltip behavior

- Popup is lazy: `KeyboardPanel` content (`PanelKeyCatcher`) built first time panel opens and kept; root `keys`, `listFlick`, `listItems`, `searchField`, `confirmDialog` null until then (`Panel.qml:338-347`, external `KeyboardPanel`).
- `KeyboardPanel` anchors to bar button, `focusTarget: panel.loadedContent`, `open: root.opened`, `owner: root`, `bar: root.bar` (`Panel.qml:625-633`). Host manages layer-shell window, screen selection, positioning, outside click (including other monitors), single active popout, focus prime, fade/morph animations (`KeyboardPanel.qml` external). Focus is moved to `PanelKeyCatcher` (content root) when open; confirmation dialog focuses key catcher via `dismissConfirm` (`Panel.qml:440-444`).
- Filter field only exists while open (clipboard tracking/privacy), `activeFocus` gates key catcher via `blocked`; filter text is cleared and field text reset on close (`Panel.qml:528-537`, `Panel.qml:644`, `Panel.qml:716-769`).
- Row tooltip appears only on hover (`rowMouse.containsMouse`) and suppressed while any action button hovered (`buttonsHovered === 0`); action buttons have their own tooltips; bar icon tooltip via host bar tooltip (400 ms delay external `PanelToolTip` for row; bar tooltip mechanism host `WidgetButton` uses `bar.showTooltip` on enter, no explicit delay in plugin).
- Keyboard cursor is visually identical to hover cursor (`CursorSurface.hasCursor`), single source of truth; hover sets pointer cursor to pointing only if row has `open` action (`Panel.qml:961`).

### 5.5 State/edge text summary

| State | Hero meta | List area | Bar tooltip/icon |
|---|---|---|---|
| Initial not scanned | `SCANNING` (PanelHero uppercases) | `Scanning…` (hidden if error) | `Ports`, inactive |
| Valid scan, zero listeners | `NOTHING LISTENING` | `Nothing is listening.` | `Ports · 0 listening`, inactive |
| Valid scan, all hidden | `ALL HIDDEN BY SETTINGS` | `Everything listening is hidden by your settings.` | `Ports · 0 listening`, inactive |
| Valid scan, filter no match | `N ON THE NETWORK · …` / `ALL LOCAL` (unfiltered) | `Nothing matches “query”.` | based on shown, filter ignored |
| Scan error | previous/derived from old rows if any (`heroMeta` uses shown) | Error card + old rows if retained; empty text hidden | `Ports · <error>`, alert based old shown rows |
| Network/VPN counts | `N ON THE NETWORK`, `N VPN ONLY` joined ` · `, or `ALL LOCAL` | rows | network count included; icon alert per `iconAlert` |
| Action busy | unchanged | row opacity 0.45, action buttons hidden | unchanged |
| Action success/error | unchanged | notice line 5 s (dim/urgent) | unchanged |

---

## 6. Reuse assessment for a CachyOS/KDE Plasma 6 rebuild

### 6.1 Reusable near-verbatim

- **`bin/ports.py`** — host-independent Linux/Python component; reuse unchanged if the protocol is kept. It depends only on Python 3.9+ stdlib, `/proc`, `ss`, optional local Docker; no Omarchy/Quickshell imports or paths (`bin/ports.py:12-25`, `bin/ports.py:837-873`). Keep its CLI/JSON contract and its tests (`test_ports.py`, `test_ports_system.py`) unchanged. Packaging only needs the helper readable/executable at a known path and invoked via `/usr/bin/python3 -I`.
- **`lib/ScanQueue.qml`** — plain `QtQml` object, no host imports; copy as-is (`lib/ScanQueue.qml:10-40`). Its QML unit test (`tests/qml/tst_scan_queue.qml`) runs under stock Qt 6 `qmltestrunner` and should remain passing.
- **`lib/dockerHost.js`** — pure JS; copy `.pragma library` file; only change is feeding it environment values from KDE backend instead of `Quickshell.env` (`lib/dockerHost.js:1-34`, `Panel.qml:78-82`). Its QML test (`tests/qml/tst_docker_host.qml`) remains valid.
- **Pure JS logic/functions from `Panel.qml`** — extract/keep nearly verbatim: `flag` (`Panel.qml:61-68`), `countScope`/`isShown`/`isYours`/`filtered` (`Panel.qml:127-131`, `Panel.qml:190-227`), `shortPath`/`title`/`meta`/`reachTag`/`reachSentence`/`startedAgo`/`detail`/`actionLabel`/`heroMeta`/`barTooltip` (`Panel.qml:229-336`), `has`/`safeUrl`/`confirmMessage`/`pending` state (`Panel.qml:393-477`, `Panel.qml:485-514`), cursor key logic (`Panel.qml:349-389`), filtering/settings semantics, text strings, glyph codepoint table (`Panel.qml:93-100`). These depend only on listener JSON shape, `Style.space`/`Style.font` values, and small host calls (`root.close`, focus) at boundaries.
- **Python helper tests + QML JS tests + source guards** — reuse; adapt markup tests only for renamed/imported shim components (`tests/test_panel_markup.py:21`, `tests/test_panel_qml.py:9-22`). Keep the `PlainText`, `Style.duration`, open-only editable input, and Docker note guards; they encode real security/privacy invariants.

### 6.2 Needs KDE/Plasma host replacement

- **Root and lifecycle** (`Panel` -> Plasma applet): `opened`/`open`/`close`/`toggle`, bar section/placement, `setting()`/`onSettingsChanged`, IPC summon/hide/toggle, `switchPanel` Tab navigation. See mapping table in §3.3. `manageIpc: false`/`ipcTarget` semantics and comment about never writing to `bar` (`Panel.qml:4-11`, `Panel.qml:29-31`) do not apply unchanged.
- **Popup window** (`KeyboardPanel`): layer-shell/keyboard-focus/position/popup animation/outside-click/single-popout; Plasma's built-in applet popup vs custom `PlasmaCore.Dialog`/`PlasmaExtras.Representation`/layer-shell-qt. Lazy content and `loadedContent` aliases must be preserved or adapted; ensure filter is created only while open.
- **Bar button** (`BarIconButton`/`WidgetButton`): compact representation icon/tooltip/active color/right-click refresh/left-click toggle; Nerd Font glyph rendering/centering; bar slot sizing.
- **QML kit components** (`PanelKeyCatcher`, `ConfirmDialog`, `PanelHero`, `PanelSectionHeader`, `PanelSeparator`, `BorderSurface`, `CursorSurface`, `PanelActionButton`, `PanelToolTip`, custom `TextField`): implement shims or rewrite views. Easiest 1:1 path: ship a local `HostUi`/`Style` shim module mirroring the used API/properties and keep `Panel.qml` layout/markup almost unchanged; native Plasma look is a different design target.
- **Theme/style/typography** (`qs.Commons` `Color`, `Style`, `Util`, `Border`): build local shim from `Kirigami.Theme`/`PlasmaCore.Theme`/`Kirigami.Units`, or fixed Omarchy-like constants if exact 1:1 visual parity is required; decide palette/font/radius/motion policy.
- **Runtime process/env/exec** (`Quickshell.Io Process`, `StdioCollector`, `Quickshell.execDetached`, `Quickshell.env`): C++ `QProcess` backend or QML wrapper + env wrapper; preserve helper env clearing, 2 MiB cap, 40/50 s kill deadlines, stderr/stdout semantics, detached session env for xdg-open/wl-copy, and safe argv arrays.
- **Settings persistence/UI**: KConfig `.kcfg`/`config/config.qml` replacing Omarchy `shell.json` entry and `omarchy bar set`; keep keys/defaults/ranges and `onSettingsChanged` refresh; optionally import existing JSON config.
- **Open/copy integration**: `/usr/bin/xdg-open` and `/usr/bin/wl-copy` can stay exactly; on KDE Wayland require `wl-clipboard`; decide whether to add Qt clipboard fallback/portal and whether copy failure should be reported (original does not check).

### 6.3 Tricky parts / porting hazards

1. **Host popup geometry and focus** is the biggest divergence: Omarchy `KeyboardPanel` uses a custom layer-shell `PanelWindow` with focus prime, outside-click per monitor, card morph, padding/inset sizing, and lazy content (`KeyboardPanel.qml` external). A Plasma applet's `fullRepresentation` popup/window differs in width/height constraints, focus restoration, screen clamping, and Esc/Tab handling; verify `Esc` clear/close, Tab panel switching, `ConfirmDialog` selection, and filter field keyboard routing on actual Plasma 6 Wayland.
2. **`Panel` base property/signal contract**: `setting(name,fallback)`, `settings` reassignment notification, `opened`, `controller`, `onOpenedChanged`; KConfig `Plasmoid.configuration` is a different object/signaling model. Ensure settings changes (including string booleans if imported) trigger `refresh()` and timer interval update; preserve `flag()` semantics.
3. **Style tokens are nonliteral**: `Style.space(x)` multiplies by spacingScale×fontScale; typography scales from base 12; `Style.duration` can be 0 under reduce-motion; cornerRadius/gaps/popupPadding depend on host theme. Mapping directly to `Kirigami.Units.gridUnit` changes every dimension; define a shim formula/values and include scaling tests.
4. **Fonts/icons**: Omarchy default font is `monospace` resolved to a Nerd Font. CachyOS/Plasma default UI font likely lacks PUA glyphs; package/require a Nerd Font and set family/fallback explicitly, or icons render tofu. Fixed port/trailing widths (56/98) and elide behavior assume metrics; verify with target font.
5. **Clipboard privacy guard**: Keep the filter `TextField` inside `Loader.active: opened` (destroyed on close). Plasma full representation may stay instantiated while collapsed; if filter were eager, Qt's editable input could track Wayland clipboard changes behind a closed popup (`Panel.qml:716-722`, `tests/test_panel_markup.py:118-129`).
6. **Env access/sanitization**: Plasma QML has no direct `Quickshell.env`; accidentally inheriting full session env breaks the helper's deliberate minimal env and Docker-local logic. Read `DOCKER_HOST`/`DOCKER_CONTEXT`/`DOCKER_CONFIG`/`HOME` in backend, apply `DockerHost` whitelist, clear env for helper, but keep session env for `xdg-open`/`wl-copy`.
7. **Helper packaging/path**: `Qt.resolvedUrl("bin/ports.py")` inside plasmoid package must resolve to a real readable file path; `qrc:`/archive URLs need extraction or installed helper path. Preserve `/usr/bin/python3 -I`; helper must not be PATH-resolved.
8. **ConfirmDialog parity**: Host default `selectedIndex` is 1 (Confirm) externally; plugin explicitly sets 0 for destructive safe default (`Panel.qml:427-429`). A KDE replacement must keep default Cancel, keyboard Left/Right/Tab toggle, Enter behavior, Esc cancel, destructive urgent styling, and focus return to list.
9. **Quickshell `Process` output/exit ordering**: `ScanQueue` assumes output is handed to collector before `onExited`, and `running` becomes false only after `exited`, hence `Qt.callLater` pending rerun (`lib/ScanQueue.qml:34-39`). A KDE backend must mimic ordering or integrate queue in backend; otherwise pending rerun can be dropped or double-start. Also preserve `StdioCollector.waitForEnd` behavior and 2 MiB abort reason.
10. **Plasma Tab/panel switching**: README promises `Tab` next bar panel (`README.md:94`); Plasma panel popups may not expose an equivalent "next panel" action through applet QML. Decide whether Tab cycles focus inside popup, closes/switches applets via shortcuts, or is no-op; document deviation.
11. **Wayland/X11**: `wl-copy` only on Wayland; `xdg-open` available with `xdg-utils`; `ss`/`/proc`/pidfd are Linux-only (CachyOS kernel supports; Python 3.9+ needed for pidfd APIs). Running Plasma under X11 would require clipboard fallback; test both sessions if supported.
12. **Docker/Podman differences**: `docker` binary from restricted `/usr/bin:/bin`; Podman's docker-compatible CLI may differ; rootless socket/context resolution calls `docker context inspect`; test against target CachyOS Docker setup. Preserve remote-host refusal and warning note test (`tests/test_panel_markup.py:149-152`).

---

## 7. Performance characteristics and parity checks

### 7.1 Original performance envelope

- **Scan cadence:** default every 5 s, configurable 2–120 s (`manifest.json:33-41`, `Panel.qml:39`, `Panel.qml:576-582`); timer starts immediately (`triggeredOnStart: true`), plus on open, settings change, right-click, and 700 ms after successful destructive action (`Panel.qml:519-525`, `Panel.qml:619-621`, `Panel.qml:584-590`). Timer runs even when panel is closed (alert icon).
- **Concurrency:** at most one scanner process; at most one queued rerun regardless of how many requests arrive during scan (`lib/ScanQueue.qml:22-39`); at most one actor process; actions ignored while `busyKey` set (`Panel.qml:411`, `Panel.qml:453`).
- **Child spawns per scan:**
  - `ss`: 1 process TCP only; 2 if `includeUdp` (one `--tcp`, one `--udp`) (`bin/ports.py:800-812`).
  - Docker: 0 if `includeDocker=false`, `DOCKER_HOST` non-local (QML adds `--no-docker`), or `docker` not found; otherwise 2 (`docker ps`, `docker inspect`) if `DOCKER_HOST` is set to local socket; 3 (`docker context inspect`, `ps`, `inspect`) if `DOCKER_HOST` unset and context local; 1 (`context inspect`) if context remote/skip; `docker inspect` skipped if no container ids (`bin/ports.py:737-793`, `bin/ports.py:823-829`). Maximum 5 child processes per scan (2 `ss` + 3 Docker).
  - Per action: `signal` spawns no child inside helper (1 helper process total); `stop` up to 3 Docker children (context inspect if host unset, running inspect, stop) (`bin/ports.py:760-779`).
- **Deadlines/timeouts:** helper output cap 4 MiB per child (stdout+stderr combined), `ss` 5 s each, context inspect 5 s, other Docker 10 s, stop 30 s; read helper cap 2 MiB and deadlines 40 s scan / 50 s action in QML (`bin/ports.py:172-174`, `bin/ports.py:491-533`, `bin/ports.py:721-758`, `bin/ports.py:771-779`, `Panel.qml:84-90`). Worst-case scan 35 s, stop 45 s (panel deadlines above).
- **Data size:** max 512 listeners, 512-char text fields (interface 64), JSON parsed/stringified on QML UI thread each scan; unchanged listener JSON avoids rebuilding rows/models (`Panel.qml:179-183`). UI hidden content is lazy until first open; filter field destroyed while closed (`Panel.qml:338-347`, `Panel.qml:716-733`).
- **Idle/startup:** no scan helper before timer fires (timer triggered on start immediately); QML component `Panel.qml` with root timers/process objects created per monitor; popup content deferred; no polling other than timer; Docker CLI only when enabled and local; no network activity in helper.
- **CPU/IO waste points:** every scan runs `JSON.parse` + `JSON.stringify` of listener array, filtering `shown`/`filtered` in bindings; Docker `context inspect` + `ps` + `inspect` every 5 s when enabled; `ss` probes TCP/UDP each interval; filter typing re-filters up to 512 rows on each keystroke; cursor move may scroll. Helper itself exits after each invocation (no daemon).

### 7.2 Parity assertions recommended for a CachyOS port

Functional/performance checks to encode in tests or benchmarks:

1. **Spawn/timeout envelope:** with fake clock/runner, scan triggers at most 1 `ss` for TCP, 2 for UDP; Docker calls only if enabled/local and present; `ss` timeout 5 s, context 5 s, other Docker 10 s, stop 30 s; helper killed at 40 s scan / 50 s action; 2 MiB helper output / 4 MiB child output triggers kill with exact notice behavior.
2. **Queue semantics:** rapid `refresh()` calls during one scan start exactly one follow-up; no request lost if another scan starts before callLater; no overlapping scanner/actor processes; right-click/settings/open during scan coalesce into one rerun.
3. **Refresh policy:** initial immediate scan; timer interval default 5 s and clamped/scaled 2–120 s; scans continue while popup closed; open triggers immediate scan and resets cursor/scroll; action success triggers refresh ~700 ms later; failed action does not auto-refresh; notices clear after 5 s.
4. **No leak/no storm:** helper process count returns to 0 after scans/actions; no Docker invocations with `includeDocker=false` or remote `DOCKER_HOST`; no repeated scan bursts when JSON unchanged (row model not recreated, hover/cursor preserved); memory bounded around 512 listeners/2 MiB JSON; filter field absent while popup closed.
5. **Correctness/protocol:** golden JSON scan shape/key/action ordering, `--ignore`/`--udp`/`--no-docker` effects, `ok:true`/error JSON exit codes, refusal to signal stale/malformed PID or stop malformed/non-running container, action time bounds.
6. **UI state parity tests (if QML test harness):** alert conditions and count scopes, filter fields searched, `showGuesses`/`hiddenNames`/`showSystem` interactions, empty/error/notice strings, safeUrl acceptance matrix, keyboard map including confirm selection/Esc clear filter twice, cursor stability across refresh, row tooltip suppression over buttons, popup width/height caps and scrollbar only on overflow.

---

## 8. Risks, gotchas and open questions for a 1:1 CachyOS port

### 8.1 Observed behavior/gotchas in the original

1. **Docker UDP bypasses `includeUdp=false`:** Docker published `/udp` ports are added by `container_ports()` regardless of `--udp`; only host `ss` UDP scanning is gated (`bin/ports.py:304-336`, `bin/ports.py:798-834`). Decide whether 1:1 must preserve this or fix it; add a test either way.
2. **VPN scope is narrower than VPN naming:** overlay classification is only `100.64.0.0/10` and `fd7a:115c:a1e0::/48`; interface guesses include ZeroTier/WireGuard (`bin/ports.py:36-39`, `bin/ports.py:160-165`). WireGuard/ZeroTier binds on `10.x`/link-local therefore show `LAN`/network alert, not `VPN`, despite VPN interface guess; link-local IPv6 (`fe80::`) classifies `network`.
3. **Old rows survive scan errors:** `applyScan` returns on error without clearing `listeners`; hero meta, sections, alerts, and actionable rows remain from previous scan alongside error card (`Panel.qml:159-184`, `Panel.qml:809-822`). Bar tooltip shows error, not stale count. Confirm/action identity checks prevent wrong kills, but stale process rows can fail to signal (safe refusal) and stale code can be shown.
4. **Only first warning visible:** `statusLine` uses `warnings[0]` (`Panel.qml:506-508`), so truncation warning (`Showing the first 512…`) can be hidden behind earlier `ss`/Docker warning; no "N more warnings" UI.
5. **Docker attribution can claim an anonymous non-container root socket:** if an unknown root socket and a Docker published binding share proto/port, container grouping pops the anonymous socket and merges addresses (`bin/ports.py:431-449`). This is intentional for `docker-proxy`, but could misattribute another root listener on same port.
6. **Hidden/service-manager semantics:** `showSystem=false` filters by `owner.owned`; unverified user process holders and service-manager-held sockets have `owned=false` and are hidden, while named service manager rows show `read-only` and tooltip says "Owned by another user" even when same user (`Panel.qml:206-208`, `bin/ports.py:423-429`, `Panel.qml:294-295`). Containers are always kept.
7. **`hiddenNames` is whole-token/exact, not substring/glob:** comma split, trim, lowercase, exact match against `name`, `service`, guessed name only when `showGuesses`; does not match project/image (`Panel.qml:54-57`, `Panel.qml:206-215`). README wording “names” may lead users to expect substring. `ignoredPorts` junk silently skipped and ranges clamp/sort; huge ranges expand to 65k-element set per scan; no range validation in manifest.
8. **Refresh setting edge cases:** `refreshIntervalSec` `0`/NaN becomes 5, not clamped 2; string `"false"` for boolean settings false, but empty string for boolean returns true (`Panel.qml:39`, `Panel.qml:61-68`). KConfig typed values need migrate safely.
9. **Filter semantics:** searches `guess` only if `showGuesses`; does not search `scope` label (`LAN`/`VPN`), container id, verified, `guessFrom`; hero count stays total settings-visible, not filtered count; section counts filtered; filter cleared on close (`Panel.qml:188-227`, `Panel.qml:533-537`).
10. **Tooltips hover-only; keyboard users see no row details/start time/command:** `PanelToolTip.visible` requires `rowMouse.containsMouse` (`Panel.qml:1073-1076`); probably parity detail.
11. **Open/copy fire-and-forget:** `execDetached` result ignored; `wl-copy` failure still shows `Copied <url>`; `xdg-open` failure still closes panel; no shell normalization/URL port range check beyond 1–5 digits (`Panel.qml:404-418`). `safeUrl` allows octets >255 (only helper generates valid IPs).
12. **Container stop stops whole container, not just a published port; action applies to one row but all rows disappear after refresh** (`bin/ports.py:771-779`, `Panel.qml:496-499`). Container ID lowercase hex; uppercase IDs theoretically rejected (`Panel.qml:457`, `bin/ports.py:479`).
13. **PID/socket edge cases:** if the first socket half for a grouped owner fails holder verification, owner stays `verified:false` and other half isn't retried (owner set once at `bin/ports.py:423-427`); `read_comm` reads `/proc` while describe_holder tests support custom proc_root, but signal path fixed `/proc` (`bin/ports.py:661-665`, `bin/ports.py:687`). `pidfd`/`pidfd_send_signal` require Linux/Python 3.9+; failure gives ActionError not fallback.
14. **Docker host parsing regex subtlety:** JS `isLocal` `/^unix:\/\/\S+$/` vs Python `fullmatch(r"unix://\S+")` can disagree on a trailing newline in `DOCKER_HOST` (JS `$` may match before final newline), leading to QML not adding `--no-docker` while Python warns; unusual env value. `docker` must be on `/usr/bin:/bin`, not a shell alias/function or user-local install.
15. **`stdout` JSON ASCII escaping/truncation:** Python `json.dumps` escapes non-ASCII; QML parser restores; truncation ellipsis counts as one char; 512-char fields; max 2 MiB helper read is checked in `onDataChanged`, Python output itself normally far below due to 512-row cap but malicious/odd process names/addresses could theoretically approach limits. `parse_sockets` address not truncated (`bin/ports.py:235-247`, only interface truncated 64).
16. **Lazy content/timers coupling:** scanners/timers live at root and run while panel never opened; `keys` null checks guard; if porting to KDE eager `fullRepresentation` changes startup and `panel.loadedContent` availability, but root logic must still tolerate null keys/listFlick/confirm before first open (`Panel.qml:338-347`, `Panel.qml:520-530`).
17. **Theme/typography mismatch is the main “1:1” ambiguity:** Omarchy defaults (monospace Nerd Font, 10/12/14/24/28 px tokens, corner radius from Hyprland 0, 14 px popup padding, 5 px gaps, 240/60/160 ms animations) differ from Plasma 6 Breeze; decide whether to replicate Omarchy look via fixed tokens or adapt to KDE theme. `preview.png` is 525×727 RGB.

### 8.2 Open questions for a 1:1 CachyOS/KDE port

1. **Host target:** stock Plasma 6 panel applet (`PlasmoidItem`/KConfig) vs a custom layer-shell Qt/Quickshell-like panel? This determines how much of `KeyboardPanel`/`Panel` must be rewritten and whether `Tab` panel switching and IPC parity are achievable.
2. **Visual parity target:** exact Omarchy token values/font/Nerd Font/radius/colors, or KDE-native `Kirigami.Theme` styling with the same semantic colors/sizes? Should `preview.png` layout (440×680 caps, 430 list max, 98 trailing slot, 56 port slot) remain pixel-identical?
3. **Settings storage/migration:** keep Omarchy `~/.config/omarchy/shell.json` compatibility or native KConfig keys `dev.reuk.ports` in applet config? Need CLI equivalent for `omarchy bar set`/`--json`? Migration from existing JSON? Preserve string-boolean tolerance?
4. **Deprecated dependencies:** require `wl-clipboard`/`xdg-utils`/`iproute2`/`python`/Nerd Font via package dependencies, or implement KDE-native `QClipboard`/`Qt.openUrlExternally`/Kirigami icons? What about X11 Plasma sessions?
5. **Known deviations to fix or preserve:** Docker UDP with `includeUdp=false`; overlay classification for WireGuard/ZeroTier/link-local; stale rows/alerting after scan error; only first warning visible; tooltip on keyboard focus; copy/open failure reporting; `hiddenNames` whole-token semantics vs substring/glob.
6. **Helper integration/security:** keep Python helper protocol unchanged and invoke via C++ `QProcess` with sanitized env/deadlines/output cap (recommended), or port scanner to C++/native? If Python, how is `bin/ports.py` located in KPackage, and how are `DOCKER_HOST`/`DOCKER_CONTEXT`/`DOCKER_CONFIG`/`HOME` read from session env without weakening helper env sanitization?
7. **Popup/focus/single-popup behavior:** with Plasma’s built-in popup, does outside-click close, focus restore after confirm, `Esc` clear-filter-then-close, filter keyboard block, and `Tab` next-panel parity actually match? If not, is a custom `PlasmaCore.Dialog`/layer-shell surface required?
8. **Test thresholds/performance:** what scan interval default/range and deadlines are required (keep 5 s/2–120 s/40 s/50 s)? Should parity tests run real `ss`/Docker on CachyOS CI, and should QML tests be expanded to cover `Panel.qml` logic via extracted JS/view model?

---

## Appendix A — Quick file/line index

- Manifest/defaults/schema: `manifest.json:15-105`
- Root/QML props/settings/env/limits: `Panel.qml:25-100`
- Scan/refresh/apply/error: `Panel.qml:102-184`, `Panel.qml:516-608`
- Filtering/grouping/counts/helpers: `Panel.qml:186-336`
- Cursor: `Panel.qml:349-389`; actions/confirm: `Panel.qml:391-514`
- Button/popup/layout/components: `Panel.qml:610-1078`
- ScanQueue: `lib/ScanQueue.qml:14-40`; DockerHost: `lib/dockerHost.js:10-34`
- Helper constants/parse/group/actions/scan/CLI: `bin/ports.py:27-185`, `bin/ports.py:199-473`, `bin/ports.py:478-703`, `bin/ports.py:706-873`
- Tests: `tests/test_ports.py`, `tests/test_ports_system.py`, `tests/test_panel_markup.py`, `tests/test_panel_qml.py`, `tests/qml/tst_docker_host.qml`, `tests/qml/tst_scan_queue.qml`
- README user/settings/security/dev docs: `README.md:39-215`
