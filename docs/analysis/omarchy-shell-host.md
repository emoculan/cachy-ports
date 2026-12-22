# Omarchy Shell host contract for `omarchy-port-doctor` and `omarchy-ports`

Analysis target: `basecamp/omarchy` commit `b7e2b6069b5c3aba1d474ce1a6b86db57fb2612e`
(version `4.0.0.alpha`, 2026-12-18). The sparse checkout contains `shell/`;
CLI/docs/config files were read from the same commit with `git show` (no
working-tree files were modified).

Paths below use these prefixes:

- `OM` = `/tmp/opencode/research/omarchy`
- `PD` = `/tmp/opencode/research/omarchy-port-doctor` (`kb2uka.port-doctor`)
- `PTS` = `/tmp/opencode/research/omarchy-ports` (`dev.reuk.ports`)

Both target plugins are third-party `bar-widget` plugins:

- `PD/manifest.json:1-27`
- `PTS/manifest.json:1-106` (plugin metadata at `PTS/manifest.json:1-31`)

Neither plugin has compiled code; both are QML + a Python helper and rely on
the host's QML module imports (`qs.Ui`, `qs.Commons`), properties injected into
the bar widget, and Quickshell types (`PanelWindow`/`WlrLayershell`,
`FloatingWindow`, `Process`, `StdioCollector`, `IpcHandler`).

---

## 0. Executive summary: what the two plugins actually need

The smallest faithful host is **not** the whole Omarchy shell. It is:

1. A Quickshell-compatible QML host exposing module URIs `qs.Ui` and
   `qs.Commons` (or an adapted equivalent with the same symbols), plus:
   - `Panel` base item, `BarIconButton` (and its `WidgetButton`,
     `OpticalGlyph`, `BarIconContent`/`IconContentBounds` chain),
   - `KeyboardPanel`, `PanelKeyCatcher`, `PanelHero`, `PanelSeparator`,
     `PanelSectionHeader`, `PanelActionButton`, `PanelToolTip`,
     `CursorSurface`, `BorderSurface`, `ConfirmDialog`, `TextField`,
   - singletons `Style`, `Color`, `Border`, `Util`, `I18n` and (if IPC
     compatibility is wanted) `ShellIpc`/`IpcRegistry`.
2. A bar surface (Quickshell `PanelWindow`/layer-shell or equivalent) that
   instantiates each `bar-widget` entry once per screen, injects `bar`,
   `moduleName`, `settings`, optionally `fixedEdge`/`inTraySection`, and gives
   plugins a `bar` facade with read-only presentation properties and methods:
   `foreground`, `barForeground`, `background`, `urgent`, `fontFamily`,
   `position`, `vertical`, `barSize`, `barSizeFor()`, `layoutConfig`,
   `showTooltip/hideTooltip`, `registerClickTarget/unregisterClickTarget`,
   `requestPopout/releasePopout/activePopout`, `notePopoutCard/popoutCardFor`,
   `popoutAlignOf`, `clickTargets`, `targetBelongsToWindow`,
   `switchPanelFrom`, `moduleWidgets`.
   `PluginBarApi.qml:7-99` is the third-party facade; `Bar.qml:283-300,
   401-451, 3037-3181` binds its scalars and injects it. Its properties are
   declared writable (`PluginBarApi.qml:14-31`) but bound by the bar, so plugin
   code treats them as read-only; Ports' header warns that a failed assignment
   would break its handlers (`PTS/Panel.qml:8-11`).
3. Settings as inline fields on the widget's `bar.layout.<section>` entry in
   `~/.config/omarchy/shell.json` (or an equivalent JSON store with the same
   shape), with `settings` passed to the widget without `id`
   (`OM/shell/plugins/bar/BarModel.js:17-25`,
   `OM/shell/plugins/bar/Bar.qml:3178`).
4. For Port Doctor: a Quickshell `FloatingWindow` (a normal
   `xdg_toplevel`, not layer-shell) or an equivalent normal QML `Window`;
   `PD/Panel.qml:258-293`.
5. For Ports: a full-screen layer-shell overlay popup with keyboard focus
   (or an equivalent popup) created by `KeyboardPanel`, plus `PanelWindow`/
   `WlrLayershell`, `Region` mask, `TransformWatcher`, `Variants`, and
   `QtQuick.Controls` (`ToolTip`, `ScrollBar`, `TextField`).
6. Fonts: `fontconfig` `monospace` resolving to a Nerd Font containing
   Material Design glyphs (e.g. JetBrainsMono Nerd Font), plus `Noto Sans`
   for Port Doctor's hardcoded `P.sans`; `OM/bin/omarchy-font-set:89-109`,
   `OM/install/omarchy-base.packages:49,96,168`, `PD/Palette.js:23`.
7. Runtime: `/usr/bin/python3` (isolated mode), `ip`, `ss` (iproute2),
   `/usr/bin/xdg-open`, `/usr/bin/wl-copy`, optional Docker; both plugins'
   helpers avoid `omarchy-*` CLI calls (`PD/Panel.qml:49-69`,
   `PTS/Panel.qml:69-90, 413-418`, `PD/port-doctor.py`, `PTS/bin/ports.py`).

Both plugins themselves are compositor-agnostic (no `Quickshell.Hyprland`
imports). Hyprland coupling comes from the host components (`Style`, `Bar`,
`OverlayWindow`, `PopupCard`), which a CachyOS port can either copy and adapt
or keep with graceful fallbacks (see §6).

---

## 1. Plugin system

### 1.1 Manifest schema and validation

Manifest schema example and kind taxonomy are documented in
`OM/docs/omarchy-shell.md:17-61`:

- Required top-level fields: `schemaVersion` (must be the number `1`), `id`,
  `name`, `version`, `kinds`, `entryPoints`; optional `author`, `description`,
  `license`, `activation`, `keepLoaded`, `barWidget`, `omarchy`.
- `kinds`: non-empty array; values `bar-widget`, `bar`, `panel`, `overlay`,
  `menu`, `service` (`OM/docs/omarchy-shell.md:42-51`).
- A `bar-widget` requires `entryPoints.barWidget`; `barWidget` object carries
  `displayName`, `description`, `category`, `allowMultiple`, `defaultSection`,
  `defaults`, `schema`, `settingsForm`, `aliases` (both target manifests:
  `PD/manifest.json:9-26`, `PTS/manifest.json:9-31`).
- `defaultSection` allowed values: `left`, `centerBegin`, `center`,
  `centerEnd`, `tray`, `right`; `center` is normalized to `centerEnd` when
  placed (`OM/bin/omarchy-plugin-validate:63-74`,
  `OM/shell/services/PluginRegistry.qml:203-210`).
- `barWidget.allowMultiple` is metadata used by UI/bar (both plugins set
  `false`); the registry does not enforce uniqueness itself
  (`OM/docs/omarchy-shell.md:88-103`).

CLI validation (`omarchy plugin validate <folder>`) mirrors and tightens the
registry checks (`OM/bin/omarchy-plugin-validate:8-10, 38-116`):

- exact numeric `schemaVersion == 1`;
- required fields `id`, `name`, `version`, `kinds`, `entryPoints`;
- `id` matches `^[A-Za-z0-9][A-Za-z0-9._-]*$`, no `..`, cannot start with
  reserved `omarchy.`;
- `kinds` is a non-empty array, `entryPoints` is an object;
- every entry point is non-empty, no newline, relative (not leading `/`), no
  `..`, and the referenced file must exist;
- each kind requires its fixed entry-point key: `bar:bar`, `bar-widget:barWidget`,
  `menu:menu`, `overlay:overlay`, `panel:panel`, `service:service`;
- no symlinks anywhere under the plugin folder (`.git` is pruned).

The QML registry validation is slightly weaker at scan time: it checks
`schemaVersion === 1`, required fields, id safety (`/`, `..`, control chars,
prototype names rejected), non-empty kinds, entryPoints object, valid
`barWidget.defaultSection`, and safe relative entry-point strings (no leading
`/`, no `..`, no `\`, no control chars) — but it does **not** check file
existence or the kind-to-entry-point table; missing files fail later in the
loader (`OM/shell/services/PluginRegistry.qml:43-99, 127-142`).

### 1.2 Discovery, directories, loading

- Built-in/first-party plugins live under `$OMARCHY_PATH/shell/plugins/`, up
  to three path levels, with either `manifest.json` or sibling
  `*.manifest.json` files (`OM/shell/services/scan-plugins:49-85`;
  `OM/shell/plugins/README.md:1-12`).
- Third-party plugins live at `~/.config/omarchy/plugins/<plugin-id>/manifest.json`
  (one directory level; hidden directories skipped)
  (`OM/shell/services/PluginRegistry.qml:10-15`;
  `OM/shell/services/scan-plugins:91-104`).
- `PluginRegistry` spawns `$OMARCHY_PATH/shell/services/scan-plugins` with the
  first-party and user plugin dirs (`OM/shell/services/PluginRegistry.qml:788-797`);
  it parses a line-counted framing protocol so untrusted manifests cannot
  spoof headers (`OM/shell/services/scan-plugins:5-47`,
  `OM/shell/services/PluginRegistry.qml:625-686`).
- First-party manifests are stamped `__sourceDir` and `__isFirstParty = true`;
  third-party IDs in `omarchy.*` and IDs shadowing first-party plugins are
  rejected (`OM/shell/services/PluginRegistry.qml:643-679`).
- Trust/facade wiring is applied after scanning: trusted first-party
  capabilities from manifest `omarchy.capabilities`; clones inherit source
  capabilities; third-party plugins get scoped facades
  (`OM/shell/services/PluginRegistry.qml:101-125`;
  `OM/shell/shell.qml:381-413, 614-870`).
- `PluginRegistry` uses `inotifywait` on `~/.config/omarchy/plugins` for live
  reload (`OM/shell/services/PluginRegistry.qml:743-764`); editing a loaded
  plugin triggers `reloadPlugins`, which clears the component cache if
  available, rescans, and reloads (`OM/shell/shell.qml:106-117, 1739-1799`).
- Bar-widget QML components are only compiled when the widget is placed on the
  bar: `syncPluginWidgets` registers metadata even when unplaced but only calls
  `loadPluginWidget` when `findEntryLocation(...).kind === "bar"`; the load
  uses `Qt.createComponent(url, Component.Asynchronous)` and populates
  `BarWidgetRegistry` (`OM/shell/shell.qml:1610-1704, 1808-1846`).
- `BarWidgetRegistry` is an instance injected into the bar/shell, keyed by
  plugin id; `registerBatch` / `revision` trigger bar rebuilds
  (`OM/shell/services/BarWidgetRegistry.qml:1-69`).
- `isEnabled`: bar-option plugin enabled iff `bar.id === id`; first-party
  non-bar plugins enabled by default unless in `disabledPlugins[]`;
  third-party plugins enabled iff referenced in `bar.layout.*`, `plugins[]`,
  or `bar.id` (`OM/shell/services/PluginRegistry.qml:157-178, 193-201`).
- Default bar-widget section if manifest omits/uses `center`: `centerEnd`
  (`OM/shell/services/PluginRegistry.qml:206-210`). Placement anchors when
  enabling without a target are: `left` after `omarchy.workspaces`, `centerEnd`
  after `omarchy.weather`, `right` after `omarchy.tray`; otherwise append
  (`OM/shell/services/PluginRegistry.qml:294-303`). Both plugins declare
  `defaultSection: "right"`, so an enable without an explicit placement lands
  after `omarchy.tray` when present (`PD/manifest.json:20`,
  `PTS/manifest.json:20`).

### 1.3 Settings storage

- Canonical defaults: `$OMARCHY_PATH/config/omarchy/shell.json`
  (`OM/config/omarchy/shell.json:1-92`); user overrides:
  `~/.config/omarchy/shell.json` (`OM/shell/shell.qml:62-71`). There is no
  deep merge: a valid user file replaces defaults entirely; missing/invalid
  user file uses defaults (`OM/shell/shell.qml:125-142, 173-207`).
- `shell.json` must have `version: 1`; layout sections are `left`,
  `centerBegin`, `center`, `centerEnd`, `right` plus `tray` (tray is drawn in
  the tray drawer) (`OM/docs/omarchy-shell.md:153-200`;
  `OM/shell/Commons/Util.qml:229-239`).
- Per-widget settings are **inline fields on the widget's layout entry**, no
  `config:` sub-object, e.g. `{ "id": "dev.reuk.ports", "iconAlert": "Never" }`
  (`OM/docs/omarchy-shell.md:185-193`; `PTS/README.md` settings example).
- At runtime `BarModel.entrySettings` strips only `id` and returns the rest as
  the widget's `settings`; it is injected into the widget after component load
  (`OM/shell/plugins/bar/BarModel.js:17-25`;
  `OM/shell/plugins/bar/Bar.qml:3168-3181`).
- `barWidget.defaults` / `barWidget.schema` are copied into registry metadata
  only (`OM/shell/shell.qml:1632-1645`); they are **not** auto-applied to
  `settings`. Plugins supply their own fallbacks to `setting(name, fallback)`:
  - `Panel.setting` returns `fallback` for `undefined`/`null`
    (`OM/shell/Ui/Panel.qml:37-42`);
  - Port Doctor uses `setting("scanIntervalSec", 300)` (`PD/Panel.qml:19-22`);
  - Ports reads all settings with `setting(..., default)` and has a `flag()`
    helper because `omarchy bar set` without `--json` stores strings such as
    `"false"` (`PTS/Panel.qml:39-68`, `PTS/README.md` settings section).
- Config writes go through `shell.mutateShellConfig` / `persistShellConfig`,
  which sets `version: 1`, assigns in-memory `shellConfig`, and writes JSON
  with `FileView.setText` (`OM/shell/shell.qml:162-171, 226-230`). The shell
  watches `~/.config/omarchy/shell.json` and reloads on change
  (`OM/shell/shell.qml:197-207`). `updateEntryInline(moduleName, settings)`
  replaces the entry (preserving only fields present in `settings`) and only
  persists when changed (`OM/shell/shell.qml:1253-1292`).

### 1.4 IPC targets and `ShellIpc`

- IPC is handled by Quickshell `IpcHandler` wrapped in `ShellIpc`, plus a
  custom fast Unix socket. `ShellIpc` enables only the first live handler per
  target via `IpcRegistry.leads()` so per-monitor duplicate bar widgets do not
  collide (`OM/shell/Commons/ShellIpc.qml:1-22`;
  `OM/shell/Commons/IpcRegistry.qml:57-99`).
- Shell IPC socket path is
  `$XDG_RUNTIME_DIR/omarchy-shell-<md5(omarchyPath + "/shell\n" + WAYLAND_DISPLAY)[0:16]>.sock`;
  protocol is target/method/args separated by `\x1f` and terminated by `\x1e`
  (`OM/shell/shell.qml:1940-1961`). `omarchy-shell` CLI tries that socket via
  `socat` first, then falls back to `qs ipc -n -p "$OMARCHY_PATH/shell" call --
  ...`; it requires `OMARCHY_PATH`, checks `WAYLAND_DISPLAY` (and derives it
  from the runtime dir if needed), and uses `OMARCHY_SHELL_IPC_TIMEOUT`
  (`OM/bin/omarchy-shell:39-60, 62-167`).
- `target: "shell"` methods (`OM/shell/shell.qml:2022-2258`;
  documented at `OM/docs/omarchy-shell.md:117-151`):
  `ping`, `desktopReady`, `summon(id,payloadJson)`, `hide(id)`,
  `toggle(id,payloadJson)`, `togglePanelAt(section,index)`,
  `call(id,method,arg)`, `rescanPlugins`, `reloadPlugins`, `reloadConfig`,
  `applyTheme(colorsB64,shellB64)`, `toggleBarTransparency`, `cycleInput`,
  `setPluginEnabled(id,"true"|...)`, `enablePlugin(id,placementJson)`,
  `putBarWidget(id,placementJson)`, `moveBarWidget(id,placementJson)`,
  `setBarWidget(id,key,valueJson,selectorJson)`, `listPlugins`,
  `listShellConfig`, `debugBarGeometry`, `debugBarWidgetSpans`.
  `image-selector` is a second host target (`OM/shell/shell.qml:1970-2018`).
- No `bar` IPC target exists (`OM/docs/omarchy-shell.md:119-123`);
  `omarchy.bar` itself registers a target only for `syncHidden`
  (`OM/shell/plugins/bar/Bar.qml:1814-1823`).
- `Panel` creates a `ShellIpc` target `ipcTarget` with `open`, `close`, `show`,
  `hide`, `toggle` when `manageIpc` is true (default), or sets target `""`
  when `manageIpc: false` (`OM/shell/Ui/Panel.qml:48-57`).
  - Port Doctor: `moduleName: "kb2uka.port-doctor"`,
    `ipcTarget: "kb2uka.port-doctor"`, `manageIpc` default true
    (`PD/Panel.qml:8-13`).
  - Ports: `moduleName: "dev.reuk.ports"`, `ipcTarget: "dev.reuk.ports"`,
    `manageIpc: false`; rationale in comment: shell routes summon/hide/toggle
    to bar widgets and one handler per monitor would collide
    (`PTS/Panel.qml:25-31`).
- For `bar-widget` plugins with no `panel`/`overlay`/`menu` kind, the shell's
  `summon`/`hide`/`toggle` routes through `shell.bar.summonBarWidget/hideBarWidget`
  instead of a panel loader (`OM/shell/shell.qml:1308-1325, 1327-1403`).
  `Bar.findPanelWidget` requires the widget's root to expose `open()`,
  `close()`, and `opened` (boolean); `Panel` provides all three
  (`OM/shell/plugins/bar/Bar.qml:988-1023`; `OM/shell/Ui/Panel.qml:21-35`).
  Both plugins' widget roots extend `Panel`, so they satisfy this contract.

---

## 2. `qs.Ui` and `qs.Commons` QML modules

`qs.Ui` and `qs.Commons` are plain QML module directories under the
Quickshell config root (`$OMARCHY_PATH/shell/Ui`, `.../Commons`) with `qmldir`
files declaring `module qs.Ui` / `module qs.Commons`
(`OM/shell/Ui/qmldir:1-44`, `OM/shell/Commons/qmldir:1-15`).

- `qs.Ui` exports: `BarIndicator`, `BarIconButton`, `BarIconContent`,
  `BarWidget`, `BackgroundMedia`, `BorderOverlay`, `BorderSurface`, `Button`,
  `ButtonGroup`, `ConfirmDialog`, `HeroButton`, `CursorSurface`, `Dropdown`,
  `EdgeMist`, `FilterInput`, `IconContentBounds`, `KeyboardPanel`,
  `MultiSelect`, `NumberField`, `OpticalGlyph`, `OverlayWindow`, `Panel`,
  `PanelActionButton`, `PanelController`, `PanelKeyCatcher`, `PanelHero`,
  `PanelSectionHeader`, `PanelSeparator`, `PanelSlider`, `PanelToolTip`,
  `PluginBarApi`, `PointerMoveGate`, `PopupCard`, `PopupMenuRow`,
  `SearchableDropdown`, `SizedImage`, `SpeedTestOverlay`, `TextField`,
  `Toggle`, `ToggleSwitch`, `WheelScroll`, `WidgetButton`.
- `qs.Commons` exports singletons: `AudioNodes`, `Border`, `Color`, `I18n`,
  `InputDevices`, `IpcRegistry`, `InputMethodState`, `PulseAudio`, `Style`,
  `UntypedInput`, `Util`; non-singletons: `ShellIpc`, `Translations`,
  `WatchedFile`.

### 2.1 `Panel` base (`OM/shell/Ui/Panel.qml:1-59`)

`Panel` is an `Item` (not a window) intended as the root of a bar widget that
owns both a bar button and a popup:

| Member | Meaning / lines |
|---|---|
| `bar` | Injected host bar object (`Panel.qml:12`), either `Bar` (first-party) or `PluginBarApi` (third-party). |
| `moduleName` | Injected canonical widget id (`Panel.qml:13`). |
| `settings` | Injected inline shell.json settings, without `id` (`Panel.qml:14`). |
| `ipcTarget` | Target string for its `ShellIpc` (`Panel.qml:15`). |
| `manageIpc` | Whether to register its own `ShellIpc` target (`Panel.qml:16, 48-57`). |
| `controller` | Alias to internal `PanelController` (`Panel.qml:17, 44-46`). |
| `popoutSwitching`, `popoutSwitchClosing` | Coordination flags for switching between panels (`Panel.qml:18-19, 26-29`). |
| `opened` | Read-only alias of `controller.open` (`Panel.qml:21`; `PanelController.qml:8-15`). |
| `barForeground` | `bar ? bar.barForeground : Commons.Color.foreground` (`Panel.qml:22`). |
| `open()` / `close()` / `toggle()` | Change `controller.open` (`Panel.qml:24-25, 31`). |
| `closeForPopoutSwitch()` | Sets `popoutSwitchClosing`, closes, resets via `Qt.callLater` (`Panel.qml:26-30`). |
| `switchPanel(direction)` | Calls `bar.switchPanelFrom(root, direction)` if present (`Panel.qml:32-35`). |
| `setting(name, fallback)` | Reads `settings[name]`, returns fallback on `undefined`/`null` (`Panel.qml:37-42`). |

`PanelController` is a `QtObject` holding a single `bool open` with
`toggle()/show()/hide()` (`OM/shell/Ui/PanelController.qml:1-17`).

`Panel` itself does **not** implement popup geometry, keyboard/Escape handling,
tooltips, or outside-click dismissal. Those live in the plugin's child
`BarIconButton` + either `FloatingWindow` (Port Doctor) or `KeyboardPanel`
(Ports). `Panel` only owns open/close state and optional IPC.

### 2.2 `BarIconButton` / `WidgetButton` / `OpticalGlyph`

`BarIconButton` (`OM/shell/Ui/BarIconButton.qml:1-123`) subclasses
`WidgetButton` and is the bar icon used by both plugins:

- `WidgetButton` properties (`OM/shell/Ui/WidgetButton.qml:5-201`):
  - `bar`, `text`, `fontFamily` (default `bar.fontFamily` or
    `Style.font.family`), `foreground` (default `bar.barForeground` or
    `Commons.Color.foreground`), `activeColor` (default `bar.urgent` or
    `Commons.Color.urgent`), `active`, `tooltipText`, `interactive`,
    `pressable`, `useActiveColor` (default true), `fixedWidth/fixedHeight`,
    `heldButtons`, `pressed(int button)` signal, `wheelMoved(int delta)`.
  - `triggerPress(button)` hides the tooltip and emits `pressed(button)`
    (`WidgetButton.qml:44-47`); `MouseArea` accepts Left/Right/Middle, hover
    triggers `bar.showTooltip(root, root.tooltipText)` and
    `bar.hideTooltip(root)`, click calls `triggerPress(mouse.button)`
    (`WidgetButton.qml:178-201`).
  - Click targets are registered/unregistered with the bar via
    `bar.registerClickTarget(root)` / `unregisterClickTarget(root)` so an open
    `KeyboardPanel` overlay can forward clicks on the bar strip
    (`WidgetButton.qml:53-68`).
  - Press feedback: `pressScale` 0.9 when any accepted button is held, 160 ms
    `Style.easeOut` Bezier animation; opacity 140 ms OutCubic
    (`WidgetButton.qml:104-119`); label color animates between foreground and
    activeColor over 160 ms, gated by `bar.foregroundAnimationEnabled`
    (`WidgetButton.qml:133-150`).
  - Icon glyph detection: single codepoint in private-use ranges (or arrow
    block 0x2190–0x2BFF) is treated as an icon and rendered through
    `OpticalGlyph`; other text goes through the centered label
    (`WidgetButton.qml:86-102, 158-176`).
- `BarIconButton` specifics:
  - `slotSize = Style.bar.iconSlot` (default 27), `opticalSize =
    Style.bar.iconCanvas` (16), `iconSize = min(Style.bar.iconSize, opticalSize)`
    (12 default), `visualIconSize = Style.bar.iconSize`
    (`BarIconButton.qml:8-13`; `Style.qml:355-370`).
  - `fontSize: Style.bar.iconFont` (13 default), `labelVisible: false`,
    `fixedWidth: vertical ? -1 : slotSize + labelExtent`,
    `fixedHeight: vertical ? slotSize : -1` (`BarIconButton.qml:40-45`).
    With no `labelText`, horizontal button is 27×26 (bar height), vertical
    28×27 (bar width × slot) (`WidgetButton.qml:99-102`).
  - Centered optical glyph is drawn in a `canvasSize` square (16 default),
    scaled so tight glyph ink fits `visualIconSize` (12 px) centered on both
    axes (`BarIconButton.qml:47-114`; `OpticalGlyph.qml:5-61`).
  - Active color is `bar.urgent` (theme red), via `activeColor` default;
    `active: true` and `useActiveColor` true switches label/glyph color to it
    (`BarIconButton.qml:65, 93`; `WidgetButton.qml:12-13`).
  - Tooltips: `BarIconButton` relies on `WidgetButton`'s hover →
    `bar.showTooltip(root, root.tooltipText)`; the bar renders a shared
    `PopupWindow` tooltip with 400 ms delay and 400 ms "warm" skip, anchored
    above/beside the bar, styled with `Color.tooltip.*`, `Style.font.body`,
    `Style.cornerRadius`, padding 10px horizontal / 7px vertical
    (`OM/shell/plugins/bar/Bar.qml:1731-1792, 2200-2275`).
  - Left/right click handling is in each plugin: Port Doctor right rescans,
    otherwise `root.toggle()` (`PD/Panel.qml:241-256`); Ports right `refresh()`,
    otherwise `root.toggle()` (`PTS/Panel.qml:610-623`).
- `OpticalGlyph` measures tight glyph bounds with `TextMetrics` at 100× font
  size and scales/positions the `Text` so ink fits the target size; renders
  with `Text.QtRendering` when scaled (`OM/shell/Ui/OpticalGlyph.qml:15-61`).
- `BarIconContent` + `IconContentBounds` handle custom `iconComponent` sizing;
  not used by these plugins (they use `text` glyphs).

### 2.3 `FloatingWindow` (stock Quickshell type, used by Port Doctor)

`FloatingWindow` is a Quickshell core type (`import Quickshell`), not defined
in `shell/Ui` or `shell/Commons`. Quickshell v0.2.0 docs define it as a
standard toplevel OS window extending `QsWindow` with `title`, `minimumSize`,
`maximumSize`; `QsWindow` supplies `visible`, `color`, `implicitWidth`,
`implicitHeight`, `screen`, `mask`, `closed()` etc. On Wayland it maps an
`xdg_toplevel` (compositor/WM-managed, decorated and tiled/floated by the WM),
unlike `PanelWindow` which is a layer-shell surface.

Port Doctor uses it as a single application window (`PD/Panel.qml:258-293`):

- `title: "Port Doctor"`, `visible: root.opened`,
  `implicitWidth: 1280`, `implicitHeight: 820`,
  `minimumSize: Qt.size(1080, 680)`, `color: P.background`.
- `onVisibleChanged: if (!visible && root.opened) root.close()` syncs a WM
  close (e.g. titlebar close / alt-F4) back into panel state
  (`PD/Panel.qml:266`).
- `AppView` fills the window and handles Escape (`Keys.onEscapePressed:
  root.closeRequested()`), Ctrl+F search focus, Ctrl+R rescan
  (`PD/AppView.qml:48-58`), forwarding close to `root.close()` via
  `onCloseRequested` (`PD/Panel.qml:291`).
- GalleryPanel uses the same type as a normal panel window
  (`OM/shell/plugins/dev-gallery/GalleryPanel.qml:278-289`).
- Hyprland's only special rule is for the dev gallery (`class =
  "^org.quickshell$", title = "^Omarchy shell – dev gallery$"` → maximize)
  (`OM/default/hypr/apps/omarchy-shell.lua:25-27`); Port Doctor has no Hyprland
  rule and behaves as a regular app window.
- KWin compatibility: `xdg_toplevel` + Quickshell `FloatingWindow` works under
  KWin/Wayland as a normal window (KWin decorations/tiling/placement), no
  layer-shell needed. Expect a titlebar/task entry unless a KWin window rule
  floats/no-decorates it; Port Doctor's `onVisibleChanged` makes titlebar close
  work.

Ports uses `KeyboardPanel` (not `FloatingWindow`), and the host's other
`PopupCard`/`OverlayWindow` are not used by these two plugins.

### 2.4 `Style` singleton (`OM/shell/Commons/Style.qml`)

Loads structural/typographic/spacing/state tokens from theme `shell.toml`
(merged with `~/.config/omarchy/shell.toml`) and Hyprland options:

- `cornerRadius` default 0, updated from `hyprctl -j getoption
  decoration:rounding`; `gapsOut` default 5, half of Hyprland
  `general:gaps_out` (`Style.qml:30-35, 400-410, 507-520`).
- State tokens (`normal`, `hover-cursor`, `selected`, `pressed`, `focus`,
  `selection`) with color/fill/border alphas and helper functions
  `normalStateColor`, `hoverStateColor`, `selectedStateColor`,
  `normalFillFor`, `hoverFillFor`, `selectedFillFor`, `controlFill`,
  `controlBorder`, `controlBorderWidth`, etc. (`Style.qml:36-205`).
- Spacing: `spacingScale` default 1.0, `spacingScaleWithFont` true,
  `effectiveSpacingScale = spacingScale * fontScale`, `spaceReal(px)` returns
  `px * effectiveSpacingScale`, `space(px)` rounds max 1; `spacing.*` semantic
  tokens (`xxs` 2, `xs` 3, `sm` 4, `md` 6, `lg` 8, `xl` 10, `xxl` 12, `xxxl`
  14, `huge` 18, `controlGap` 8, `controlPaddingX` 10, `controlPaddingY` 6,
  `controlHeight` 28, `popupRowHeight` 28, `panelPadding` 18, `popupPadding`
  14, etc.) (`Style.qml:207-267`).
- Typography: `fontFamily` fixed default `"monospace"` (resolved by fontconfig);
  `resolvedFontFamily` from `fc-match -f "%{family[0]}" monospace`
  (`Style.qml:277-289, 531-569`; watch on
  `~/.config/fontconfig/fonts.conf` at 560-568); `fontBaseSize` 12;
  `fontScale = max(1/12, base/12)`; `font.caption=10`, `bodySmall=11`,
  `body=12`, `subtitle=13`, `title=14`, `heading=16`, `display=24`,
  `displayLarge=28`, `iconSmall=11`, `icon=14`, `iconLarge=18`
  (`Style.qml:291-353`).
- Bar tokens: `sizeHorizontal` 26, `sizeVertical` 28, `iconSlot` 27,
  `iconCanvas` 16, `iconFont` 13, `iconSize = min(iconCanvas, icon-size=12)`,
  `statusSlot` 21; all scale with font unless `scale-with-font=false`
  (`Style.qml:297, 310-316, 355-370`; template
  `OM/default/themed/shell.toml.tpl:5-17`).
- Motion: `reduceMotion` from Hyprland `animations:enabled == false`;
  `duration(ms)` returns 0 when reduceMotion; `easeOut = [0.23, 1, 0.32, 1,
  1, 1]` (`Style.qml:372-383, 428-442`).
- `applyShellValues(values)` parses flattened `section.key` strings into
  `fontOverrides`, `barOverrides`, `spacingOverrides`, `styleOverrides`
  (`Style.qml:444-505`). Called via `Commons.Color.loadShell` →
  `mergeShell` → `Style.applyShellValues` (`Color.qml:215-234`).

Port Doctor uses only `Style.font.family` (default for `fontMono`, actually
overridden by injected `bar.fontFamily` at `PD/Panel.qml:13, 271`).
Ports uses `Style.space`, `Style.font.*` (`caption`, `body`, `display`,
`displayLarge`), `Style.spacing.xl`, `Style.cornerRadius`, and
`Style.duration` extensively (`PTS/Panel.qml:382, 632-633, 688, 702-703, 711,
774-790, 802, 810-811, 820, 829, 841, 857, 884-888, 926-949, 968-1050`).

### 2.5 `Color` singleton (`OM/shell/Commons/Color.qml`)

- Theme path: `~/.local/state/omarchy/current/theme` (`Color.qml:15-17`).
- Foundational defaults (`Color.qml:19-37`):
  `foreground "#cacccc"`, `background "#101315"`, `accent "#cacccc"`,
  `urgent "#a55555"`, `warning "#c4a35a"`, `muted "#707880"`.
- Surface roles (`Color.qml:93-151`):
  - `bar.background` (`bar.background`+alpha, fallback background),
    `bar.text` (fallback foreground), `bar.active` (fallback urgent/red);
  - `popups.background/text/border`;
  - `tooltip.background/text/border`;
  - `notifications.*`, `menu.*`, `polkit.*`, `lock.*`, `imagePicker.*`.
- `loadColors(raw)` parses simple `key = "#rrggbb"` lines; `urgent` comes from
  `red` or `color1`; `warning` from `yellow`/`color3`; `foreground` from
  `foreground`/`color7`; `background` from `background`/`color0`; `accent`
  from `accent`/`color4`; `muted` from `muted`/`color8`/foreground
  (`Color.qml:153-179`).
- `parseShell` parses a minimal TOML subset (sections, quoted strings,
  numbers, space-separated widths, bare role names) into `section.key` map;
  `loadShell` sets theme base; `loadUserShell` sets user overlay; `mergeShell`
  merges user over theme and forwards to `Style.applyShellValues`
  (`Color.qml:181-234`).
- Startup `FileView`s load `.../colors.toml`, `.../shell.toml`, and watched
  `~/.config/omarchy/shell.toml` (`Color.qml:236-267`); runtime theme switch
  calls `Commons.Color.loadColors(raw)` / `loadShell(raw)` from IPC `applyTheme`
  (`OM/shell/shell.qml:2079-2095`).

Ports uses `Color.foreground`, `Color.urgent`, `Color.popups.background`,
`Color.accent` (`PTS/Panel.qml:33-34, 866, 868`); `ConfirmDialog` defaults also
use `Color.background`, `Color.foreground`, `Color.accent`, `Color.urgent` for
destructive button styling (`OM/shell/Ui/ConfirmDialog.qml:13-17, 102-113`).
Port Doctor uses none of `Color`; only `Style.font.family` as fallback.

### 2.6 Other `qs.Commons` pieces used

- `Util.alpha(color, opacity)` clamps alpha and returns `Qt.rgba`
  (`OM/shell/Commons/Util.qml:58-65`); `Util.clampAlpha`, `Util.itemContainsPoint`
  (`Util.qml:12-19, 27-29`) are used by `KeyboardPanel` and Ports.
- `Border.flat(color, width)` returns a border spec (`OM/shell/Commons/Border.qml:13-23`);
  `Border.surfaceSpec` / `controlSpec` / `localOrSurfaceSpec` parse shell.toml
  borders/gradients (`Border.qml:106-151, 217-227`); `BorderSurface` renders
  flat borders natively and gradients/per-side via `BorderOverlay`
  (`OM/shell/Ui/BorderSurface.qml:1-40`). Ports uses `Border.flat` (`PTS/Panel.qml:776`),
  `KeyboardPanel` uses `Border.surfaceSpec` (`KeyboardPanel.qml:69`).
- `Commons.I18n.t` (fallback returns key or fallback; catalogs loaded from
  `$OMARCHY_PATH/default/i18n/...`) (`OM/shell/Commons/I18n.qml:19-49, 90-100`);
  `ConfirmDialog` defaults `cancelText`/`confirmText` to
  `Commons.I18n.t("common.cancel")` / `("common.confirm")`
  (`ConfirmDialog.qml:10-11`); `I18n.rightToLeft` is used by `KeyboardPanel`
  (`KeyboardPanel.qml:577`). Without `$OMARCHY_PATH`/i18n files, Ports' confirm
  dialog buttons will show raw keys unless the host supplies strings.

### 2.7 `qs.Ui` components used by the plugins

Grepping the two plugin trees (`PD/**/*.qml`, `PTS/**/*.qml`) for `qs.Ui` /
`qs.Commons` symbols:

**Port Doctor** (`PD/Panel.qml:1-6`, `PD/AppView.qml:1-4`):

- `Panel`, `BarIconButton` (plus `FloatingWindow` from `Quickshell`),
  `Style.font.family`; `Panel` and `BarIconButton` are the only host UI
  components. All other views use `PD/Palette.js` `P.*` colors/fonts and
  `QtQuick.Controls` `ScrollBar` (`PD/WatchView.qml:119`,
  `PD/TopologyView.qml:301`, `PD/ServicesView.qml:68`,
  `PD/PortsView.qml:88`, `PD/MachineView.qml:259, 368`, `PD/HistoryView.qml:71`,
  `PD/DeviceTable.qml:263`).

**Ports** (`PTS/Panel.qml:16-23`):

| Component / symbol | Use in `PTS/Panel.qml` | Host implementation |
|---|---|---|
| `Panel` | root, `moduleName/ipcTarget/manageIpc`, `opened`, `close()`, `switchPanel()` | `OM/shell/Ui/Panel.qml` |
| `BarIconButton` | icon button, `text` = radar glyph, `active`, `tooltipText`, `onPressed` | `OM/shell/Ui/BarIconButton.qml:1-123` |
| `KeyboardPanel` | anchored layer-shell popup (`anchorItem`, `owner`, `bar`, `open`, `focusTarget`, `fittedContentWidth/Height`, `loadedContentHeight`, `loadedContent`) | `OM/shell/Ui/KeyboardPanel.qml:1-593` |
| `PanelKeyCatcher` | key dispatch: Escape, Tab, arrows, Enter/Space, Delete/x, text keys | `OM/shell/Ui/PanelKeyCatcher.qml:1-122` |
| `PanelHero` | popup header title/meta/icon/trailing control | `OM/shell/Ui/PanelHero.qml:1-112` |
| `PanelSeparator` | section rule | `OM/shell/Ui/PanelSeparator.qml:1-18` |
| `PanelSectionHeader` | section small-caps header | `OM/shell/Ui/PanelSectionHeader.qml:1-31` |
| `PanelActionButton` | trailing row action buttons with tooltip | `OM/shell/Ui/PanelActionButton.qml:1-125` |
| `PanelToolTip` | row hover tooltip (QtQuick Controls ToolTip styled by theme) | `OM/shell/Ui/PanelToolTip.qml:1-52` |
| `CursorSurface` | keyboard/mouse cursor row chrome | `OM/shell/Ui/CursorSurface.qml:1-42` |
| `BorderSurface` | error banner / card surfaces | `OM/shell/Ui/BorderSurface.qml:1-40` |
| `ConfirmDialog` | destructive-action confirmation overlay | `OM/shell/Ui/ConfirmDialog.qml:1-134` |
| `TextField` | filter field (lazy inside Loader, active when open) | `OM/shell/Ui/TextField.qml:1-69` |
| `Style.*`, `Color.*`, `Util.alpha`, `Border.flat` | theme/spacing/colors/alpha/border | `Commons/Style.qml`, `Color.qml`, `Util.qml`, `Border.qml` |
| `QtQuick.Controls` | `ScrollBar`, `TextField` base, `ToolTip` base | Qt 6 Declarative |

Also `Ports` uses `Quickshell.env` for `HOME`, `DOCKER_HOST`,
`DOCKER_CONTEXT`, `DOCKER_CONFIG` (`PTS/Panel.qml:37, 78-82`),
`Qt.resolvedUrl` to locate its helper (`PTS/Panel.qml:69`), `Process`/
`StdioCollector` with `clearEnvironment`, `environment`, `signal(9)`,
`onExited`, `waitForEnd`, `onStreamFinished`, `onDataChanged`
(`PTS/Panel.qml:545-572`; timers `576-596`), and `Quickshell.execDetached` for
`/usr/bin/xdg-open` and `/usr/bin/wl-copy` (`PTS/Panel.qml:413-418`). Port
Doctor uses `Process`, `StdioCollector`, `signal(9)`, `Timer`
(`PD/Panel.qml:61-108`).

### 2.8 `KeyboardPanel` mechanics (Ports popup)

`KeyboardPanel` is a full-screen `PanelWindow` layer-shell surface
(`OM/shell/Ui/KeyboardPanel.qml:38-180`):

- Required properties: `anchorItem: Item`, `bar: QtObject`; optional `owner`,
  `margin = Style.gapsOut`, `padding = Style.spacing.popupPadding`,
  `contentWidth = Style.space(280)`, `contentHeight = Style.space(200)`,
  `content` Component (lazy loaded), `focusTarget`, `centerOnBar`
  (`KeyboardPanel.qml:41-47, 70-71, 98-122`).
- `visible: open || card.opacity > 0 || popoutSwitching`,
  `color: "transparent"`, `exclusionMode: ExclusionMode.Ignore`,
  `WlrLayershell.namespace: "omarchy-keyboard-panel"`,
  `WlrLayershell.layer: WlrLayer.Overlay`
  (`KeyboardPanel.qml:140-145`).
- Keyboard focus: `WlrLayershell.keyboardFocus` is `Exclusive` during a short
  "focus prime" (75 ms, `KeyboardPanel.qml:133-135, 157-159, 332-340`) then
  `OnDemand` while `open && !yielding`, otherwise `None`. Comment explains this
  is needed because Hyprland focuses `OnDemand` on first map but not when a
  mapped fade-out surface reopens, and `Exclusive` blocks pointer events on
  other outputs (`KeyboardPanel.qml:7-20, 151-159`).
- Anchors all four edges (fullscreen), with `mask: Region { item: ... }`:
  default mask covers the whole screen except bar strip; `dismissArea`
  MouseArea catches outside clicks, and clicks in the bar strip are forwarded
  to `bar.clickTargets` via `target.triggerPress(button)` so clicking another
  bar icon switches panels (`KeyboardPanel.qml:163-184, 400-478`). On every
  other output a transparent twin `PanelWindow` catches outside clicks while
  open (`KeyboardPanel.qml:480-520`).
- Positioning uses `TransformWatcher` between bar window content and anchor
  item; `cardOrigin` computes a top/bottom/left/right anchored card outside the
  bar thickness with `margin` (`Style.gapsOut`), clamped to screen; `fittedContentWidth/Height`
  cap by available screen area and optional caps (`KeyboardPanel.qml:186-296`).
  Ports uses `contentWidth: panel.fittedContentWidth(Style.space(440))`,
  `contentHeight: panel.fittedContentHeight(panel.loadedContentHeight,
  Style.space(680))` (`PTS/Panel.qml:632-633`).
- Popout coordination: on open calls `bar.requestPopout(coordinatorKey)`
  (`coordinatorKey = owner || root`); on close releases if still owner;
  morphs from previous card rect via `bar.popoutCardFor` and
  `bar.notePopoutCard`; panel switch coordination via `popoutSwitching` /
  `popoutSwitchClosing` (`KeyboardPanel.qml:298-398`; `Bar.qml:752-763`;
  `Bar.qml:154-197`).
- Card rendering: `BorderSurface` with `Color.popups.background`,
  `Border.surfaceSpec("popups","border", Color.popups.border, max(1, Style.space(2)))`,
  `Style.cornerRadius`; fade 180 ms in / 120 ms out with `Style.easeOut`;
  scale 0.97→1 from grow origin; content lazy-loaded and mirrored for RTL
  (`KeyboardPanel.qml:522-593`; `KeyboardPanel.qml:69`).
- Escape/key handling is in the content (`PanelKeyCatcher`): Escape emits
  `closeRequested`; Tab/Shift+Tab emits `tabRequested(±1)`; arrows/hjkl emits
  `moveRequested`; Enter/Space emits `activateRequested`; Delete/x emits
  `deleteRequested`; single-character text emits `textKey`; `blocked` short-circuits
  when filter field focused (`PanelKeyCatcher.qml:31-122`). Ports' handler:
  Escape clears filter first then closes; Tab switches panels via
  `root.switchPanel(direction)`; Delete stops container or terminates process;
  letters r/c/K act as shortcuts, `/` or digit focuses filter
  (`PTS/Panel.qml:635-683`).
- Port Doctor does not use `KeyboardPanel`; its `FloatingWindow` relies on
  AppView's `focus: true` and `Keys.onEscapePressed` (`PD/AppView.qml:48-58`),
  Ctrl+F/Ctrl+R (`PD/AppView.qml:50-57`).

---

## 3. Theming

### 3.1 Theme pipeline (no matugen)

- Omarchy themes live under `themes/<name>/` (source tree; installed
  `/usr/share/omarchy/themes/<name>/`) with user overlay
  `~/.config/omarchy/themes/<name>/`; a theme starts with `colors.toml`
  (`OM/docs/theming.md:1-10`). No `matugen` references exist in the repo.
- `omarchy-theme-set` stages the active theme at
  `~/.local/state/omarchy/current/theme`: copy theme, overlay user theme/skin,
  render templates from `default/themed/*.tpl` via
  `omarchy-theme-set-templates` (`OM/docs/theming.md:25-45`). The shell's
  `shell.toml` is generated from `default/themed/shell.toml.tpl`; a theme can
  ship `shell.toml` or `shell.<section>.toml` overrides
  (`OM/docs/theming.md:191-214`; template file
  `OM/default/themed/shell.toml.tpl:1-235`).
- `colors.toml` keys: `accent`, `selection`, `muted`, `background`,
  `dark_background`, `darker_background`, `lighter_background`, `foreground`,
  `dark_foreground`, `light_foreground`, `bright_foreground`, `red`, `blue`,
  etc. (`OM/docs/theming.md:81-106`). Shell mapping:
  `urgent` ← `red`/`color1` (no `urgent` key), `warning` ← `yellow`/`color3`,
  `accent` ← `accent`/`color4`, `muted` ← `muted`/`color8`/foreground,
  `foreground`/`background` as expected (`Color.qml:153-179`;
  `OM/docs/theming.md:108-119`).
- `shell.toml` surface roles: `[bar] background/background-alpha/text/active/size-*`,
  `[hyprland] active-border*`, `[controls]` state colors/alphas/widths,
  `[spacing] scale/scale-with-font/tokens`, `[font] base-size/tokens`,
  `[popups]`, `[tooltip]`, `[notifications]`, `[launcher]`, `[menu]`,
  `[polkit]`, `[lock]`, `[image-picker]`
  (`OM/default/themed/shell.toml.tpl:5-235`). `Color` builds surfaces from
  `section.key` and fallback roles; `Style` reads controls/spacing/font/bar
  (`Color.qml:44-151`, `Style.qml:447-505`).
- Light/dark: theme mode is `mode = "light"` in `colors.toml` or a `light.mode`
  marker; `bin/omarchy-theme-color:17-18, 135-150` resolves mode for CLI
  templates; the shell's `Color.qml` does **not** branch on mode — it simply
  loads whatever `colors.toml`/`shell.toml` are in the active theme directory.
  `mode` itself is ignored by `Color.loadColors` (only hex color keys parsed,
  `Color.qml:153-179`).

### 3.2 Live updates

- Theme switching from CLI pushes theme files via IPC `applyTheme(colorsB64,
  shellB64)`; the shell decodes and calls `Commons.Color.loadColors(colorsRaw)`,
  `loadShell(shellRaw)` and `Style.scheduleRefresh()` (`OM/shell/shell.qml:2079-2095`).
  A background service may intercept and sequence intro playback first
  (`shell.qml:2081-2086`).
- `Color.mergeShell()` reassigns `shellValues` and calls
  `Style.applyShellValues(merged)` so bindings re-evaluate (`Color.qml:215-234`).
- `Style.refresh()` runs `hyprctl -j --batch getoption decoration:rounding ;
  getoption general:gaps_out ; getoption animations:enabled`, parses JSON
  chunks, sets `cornerRadius`, `gapsOut`, `reduceMotion`; errors leave
  previous values (`Style.qml:385-442, 507-529`).
- `Style.fontFamily` itself is not changed by themes; it stays `"monospace"`
  resolved by fontconfig. `omarchy-font-set <name>` writes
  `~/.config/fontconfig/fonts.conf` with a strong `prepend_first` match for
  `monospace`, then restarts the shell (`OM/bin/omarchy-font-set:89-112`);
  `Style` watches that file and re-runs `fc-match` (`Style.qml:531-569`).

### 3.3 What Port Doctor's `P.foo` duplicates

`PD/Palette.js:1-68` is a standalone, hardcoded palette + helpers:

```js
background "#0b0f14", sidebar "#080d12", surface "#12181f",
raised "#1a222c", hover "#161e27", border "#1f2832",
borderStrong "#2b3744", text "#e9edf2", secondary "#8b98a5",
muted "#5f6b77", accent "#e07a3a", accentSoft "#3a2a1e",
teal "#3aa99a", blue "#4a90c2", green "#46a36e", red "#c2554a"
sans = "Noto Sans", radius = 6, gap = 12
```

plus `alpha(hex,a)`, `classColor(klass)` (hardcoded RGBA hues for service
classes), and `ageText(iso)` (`PD/Palette.js:6-68`).

Consequences for parity:

- Port Doctor's **window** is always this dark charcoal/burnt-orange palette,
  independent of the Omarchy theme. It uses `P.sans` ("Noto Sans") for most
  text and `root.fontMono` (injected `bar.fontFamily` / `Style.font.family`)
  for mono/icon text (`PD/Panel.qml:13, 271`; `PD/TopBar.qml:5, 52-63, 98`);
  `P.red` is used for machine/settings error states
  (`PD/MachineView.qml:87`, `PD/SettingsView.qml:139`). It does not read
  `Color.urgent`, `Color.background`, `Style.space`, or `Style.cornerRadius`.
- The **bar button** still uses the host theme: `BarIconButton` active color =
  `bar.urgent` (theme's red/urgent), inactive glyph = `bar.barForeground`,
  font = `bar.fontFamily`, tooltip styled by host `Color.tooltip.*`
  (`PD/Panel.qml:241-256`; `OM/shell/Ui/BarIconButton.qml:40-45, 65, 93`;
  `OM/shell/Ui/WidgetButton.qml:10-13, 185-198`).
- Ports, in contrast, is fully host-themed: `ink = bar.foreground`, `urgent =
  bar.urgent`, `fontFamily = bar.fontFamily`, `Style.*`, `Color.popups.*`,
  `Color.accent`, `Border.flat`, `Util.alpha`, and themed `qs.Ui` components
  (`PTS/Panel.qml:33-36, 632-633, 688-1077`).
- Host error/urgent exposure: `Color.urgent` / `Color.bar.active` ←
  `colors.toml` `red` (or `color1`); `shell.toml` `[bar] active = "{{ red }}"`
  (`shell.toml.tpl:11`); `Bar.urgent = Commons.Color.bar.active`
  (`Bar.qml:127`); passed to widget `bar.urgent` (`Bar.qml:288`;
  `PluginBarApi.qml:17`). There is no separate `error` role in `Color`; the
  convention is `urgent` (used in Ports for errors/destructive actions and in
  `ConfirmDialog` destructive button `ConfirmDialog.qml:102-113`).

### 3.4 Host parts needed for visual parity

- `Color` singleton with exact role names/defaults and `colors.toml`/
  `shell.toml` loading, or a fixed theme matching `colors.toml` + `shell.toml`.
- `Style` singleton with exact spacing/type scale defaults (`space(px)`,
  `spacing.*`, `font.*`, `bar.*`, `cornerRadius`, `gapsOut`, `duration`,
  `easeOut`), plus fontconfig `monospace` alias resolving to a Nerd Font, and
  `Noto Sans` installed for Port Doctor.
- `Border`/`BorderSurface` (gradient/per-side border rendering), `Util`, and
  the `qs.Ui` components list in §2.7 with matching dimensions/animation
  timings.
- Bar tooltip `PopupWindow` behavior (400 ms delay/warm, theme roles) and
  `PanelToolTip` (400 ms delay, themed `ToolTip`).
- `BarIconButton` optical glyph fitting (12px glyph in 16px canvas, 27px slot,
  13px font, 26px bar), active=urgent, press scale/feedback, hover color
  transitions.
- `ConfirmDialog` uses `Color.urgent` for destructive button and
  `I18n` for default labels; Ports overrides background/foreground/
  selectedText/fontFamily but not cancel/confirm text (`PTS/Panel.qml:862-871`).

---

## 4. Shell runtime requirements

### 4.1 Quickshell / Qt / modules

- `OM/shell/.qmllint.ini:8` states: "Shared qmllint settings for
  omarchy-shell (Qt 6.12 + Quickshell)." Qt 6.12 shadows unqualified `Color`
  with a QtQuick type; docs require `import qs.Commons as Commons` and
  `Commons.Color` (`OM/docs/omarchy-shell.md:214-226`).
  - Port Doctor imports `qs.Commons` unqualified and only uses `Style`, so it
    is safe. Ports uses unqualified `Color.foreground`, `Color.urgent`,
    `Color.popups.background`, `Color.accent` (`PTS/Panel.qml:20, 33-34, 866,
    868`); on a host where Qt 6.12's `Color` shadows the singleton, verify this
    resolves (or adapt to `Commons.Color`). Other `qs.Ui` files correctly
    import `qs.Commons as Commons`.
- Quickshell version: `install/omarchy-base.packages:148` packages
  `quickshell`; upstream issue reports (e.g. `omacom/omarchy#15785`, `#15971`,
  `#21053`) identify Omarchy's package as `quickshell 0.3.2.r7.g2b4501a`
  built for Qt 6.12 (package recipe is not in this checkout).
  `FloatingWindow` exists in Quickshell v0.2.0 docs; `WlrLayershell`,
  `WlrKeyboardFocus.OnDemand/Exclusive`, `WlrLayer`, `PanelWindow`,
  `PopupWindow`, `Region`, `TransformWatcher`, `Variants`, `IpcHandler`,
  `Process`, `StdioCollector`, `FileView`, `SocketServer`, `Socket`,
  `SplitParser` are all used by the shell/plugins.
- `OM/shell/shell.qml:1` has `//@ pragma OmarchyLoadPatch`, an Omarchy-specific
  Quickshell patch (loads local QML through an in-memory scanner to avoid
  reload churn; issue reports reference `src/core/qsintercept.cpp`). Stock
  Quickshell may ignore the pragma; hot reload/cache clearing differs
  (`Qt.clearComponentCache` is used if present at `shell.qml:1765`).
- Shell launch (`OM/bin/omarchy-launch-shell:66-74`):
  `OMARCHY_PATH` set, `quickshell -n -p "$OMARCHY_PATH/shell"` under
  `systemd-cat`, `QT_QPA_PLATFORMTHEME=""`, `QT_NO_XDG_DESKTOP_PORTAL=1`,
  `QS_DISABLE_FILE_WATCHER=1`, `QS_NO_RELOAD_POPUP=1`,
  `QS_DISABLE_CRASH_HANDLER=1`. It respawns on crash after checking
  `hyprctl -j monitors` (`omarchy-launch-shell:90-165`).
- Imports used by the two plugins:
  - Port Doctor `PD/Panel.qml:1-6`: `QtQuick`, `Quickshell` (FloatingWindow),
    `Quickshell.Io` (Process/StdioCollector), `qs.Commons`, `qs.Ui`,
    `Palette.js`. `PD/AppView.qml:1-4`: `QtQuick`, `QtQuick.Controls`,
    `qs.Commons`, `Palette.js`. Other views: `QtQuick` +
    `QtQuick.Controls` (`ScrollBar`) + `Palette.js`.
  - Ports `PTS/Panel.qml:16-23`: `QtQuick`, `QtQuick.Controls`,
    `Quickshell`, `Quickshell.Io`, `qs.Commons`, `qs.Ui`, `"lib"`,
    `"lib/dockerHost.js"`.

### 4.2 Hyprland-specific code in host vs reusable plugins

- `Quickshell.Hyprland` is imported in: `Commons/Style.qml`,
  `Commons/InputDevices.qml`, `services/BackgroundIntro.qml`,
  `services/BrightnessKeys.qml`, `services/ShutdownCover.qml`,
  `Ui/OverlayWindow.qml`, `Ui/PopupCard.qml`, and plugins `bar/Bar.qml`,
  `bar/widgets/KeyboardLayout.qml`, `bar/widgets/Workspaces.qml`,
  `dock/*`, `menu/Menu.qml`, `notifications/Service.qml`,
  `services/remote-session/Service.qml`.
- Neither `PD/Panel.qml` nor `PTS/Panel.qml` imports Hyprland. They use only
  Quickshell core/Io + `qs.*` + QtQuick.
- Hyprland dependencies inside host components touched by these plugins:
  - `Style.qml`: `hyprctl` process for cornerRadius/gapsOut/reduceMotion
    (`Style.qml:400-442, 507-520`); `Hyprland` raw event `configreloaded`
    triggers refresh (`Style.qml:524-529`). Failures are caught/ignored, so
    defaults 0/5/false apply off-Hyprland (`Style.qml:416, 424, 439`).
  - `Bar.qml`: imports `Quickshell.Hyprland`/`Wayland`; uses
    `Hyprland.monitorFor` for notch mode/fullscreen detection
    (`Bar.qml:799-807, 2139-2147`), `Hyprland.focusedMonitor` in
    `focusedScreenName()` (`Bar.qml:978-981`), raw events for fullscreen /
    active window / workspace / special workspace (`Bar.qml:1827-1841`), and
    calls `omarchy-bar` helper (`sync-glass` at `Bar.qml:855-858`,
    `cycleBackground` at `1068-1070`), `omarchy-bar-text-color` for
    transparent bar foreground (`Bar.qml:1570, 1645`), `omarchy-toggle-bar`
    flag file probe (`Bar.qml:1794-1808`). It also reads
    `/usr/share/omarchy-platform/display-cutouts.json` (`Bar.qml:768-797`).
    `BarPanel` is `PanelWindow` with `WlrLayershell.namespace:
    "omarchy-bar"`, `WlrLayershell.layer: WlrLayer.Top`,
    `exclusionMode: Normal` and `exclusiveZone: thickness`; vertical/horizontal
    sections (`Bar.qml:1951-2031, 2132-2136, 2277-2357`).
  - `KeyboardPanel.qml`: uses `PanelWindow`, `WlrLayershell` Overlay layer
    and `WlrKeyboardFocus` (`KeyboardPanel.qml:38, 139-159`), `Region` mask
    (`180-184`), `TransformWatcher` (`190-194`), `Variants` other-screen
    dismiss twins (`488-520`). It has no Hyprland import; comments note
    Hyprland-specific keyboard-focus behavior (`KeyboardPanel.qml:7-20,
    151-156, 472-475`). `Bar.qml` uses `Hyprland` when routing summon to
    focused monitor (`BarModel.pickPanelSlot`, `Bar.qml:978-1003`); the
    `pickPanelSlot` fallback works without Hyprland (falls back to open copy or
    drawn slot, `BarModel.js:130-142`).
  - `OverlayWindow.qml` / `PopupCard.qml`: not used by these two plugins, but
    relevant if copying more UI: `OverlayWindow` uses Hyprland monitors/focused
    monitor + scale confirmation (`OverlayWindow.qml:1-5, 29-44, 66-68,
    122-133`); `PopupCard` uses `PopupWindow` + `HyprlandFocusGrab` for outside
    clicks (`PopupCard.qml:3, 85-93`). Replace `HyprlandFocusGrab` on KWin.

### 4.3 Fonts and icons assumed

- `Style.font.family` = `"monospace"` resolved by fontconfig
  (`Style.qml:279-289`); `Style.resolvedFontFamily` via `fc-match`
  (`Style.qml:531-558`). `omarchy-font-set` writes strong `monospace` alias to
  `~/.config/fontconfig/fonts.conf` (`OM/bin/omarchy-font-set:89-109`).
- Default installed fonts in `OM/install/omarchy-base.packages`: `fontconfig`
  (49), `noto-fonts` (96), `noto-fonts-cjk-vf` (97), `noto-fonts-emoji` (98),
  `ttf-jetbrains-mono-nerd-basic` (168), `woff2-font-awesome` (183);
  `terminus-font` around line 161.
- Both plugins encode Nerd Font Material Design glyphs by codepoint:
  Port Doctor `\u{F0317}` (`PD/Panel.qml:245`), Ports glyph map
  `radar 0xF0437`, `open 0xF03CC`, `copy 0xF018F`, `stop/terminate 0xF04DB`,
  `kill 0xF068C` (`PTS/Panel.qml:108-115`); Port Doctor search icon `\u{F0349}`
  and many icon codepoints in views; Ports uses glyphs as `BarIconButton` /
  `PanelActionButton` text. Missing Nerd Font → tofu boxes.
- Port Doctor `P.sans = "Noto Sans"` (`PD/Palette.js:23`) and icon/mono text
  uses `bar.fontFamily`; `Noto Sans` is required for body text parity.

### 4.4 `shell.qml` structure and bar widget instantiation

- `shell.qml` is a `ShellRoot` (`OM/shell/shell.qml:15`) hosting one long-lived
  Quickshell process. It owns `pluginRegistry`, `barWidgetRegistry`,
  `appLibrary`, startup/theme/cover services (`shell.qml:18-35`).
- Path/config properties: `omarchyPath = Quickshell.env("OMARCHY_PATH")`,
  `firstPartyPluginsDir = omarchyPath + "/shell/plugins"`, defaults at
  `omarchyPath + "/config/omarchy/shell.json"`, user config at
  `~/.config/omarchy/shell.json` (`shell.qml:62-71`). Fallback builtin config
  at `shell.qml:76-94`.
- Active bar selection:
  - `selectedBarId` = `bar.id` or `omarchy.bar`; `barOptionAvailable` requires
    a manifest with kind `bar` and valid entry point (`shell.qml:234-276`).
  - Default bar component builds `Bar { omarchyPath; barWidgetRegistry;
    barConfig; shell; manifest }` (`shell.qml:293-311`).
  - Optional third-party bar loader loads `entryPoints.bar` and injects props
    via `configureBar` (`omarchyPath`, `shell`, `manifest`,
    `barWidgetRegistry`, `pluginRegistry`, `barConfig`), sets `shell.bar`
    (`shell.qml:282-328`).
- Panel/overlay/menu plugins are loaded on demand via a ListModel +
  Instantiator with one Loader per plugin; `keepLoaded` keeps them mounted;
  injected props: `omarchyPath`, `shell`, `manifest`, `barWidgetRegistry`,
  `pluginRegistry`, `service` (`shell.qml:1471-1581`).
- Bar widgets: `syncPluginWidgets` registers all enabled `bar-widget`
  plugins' entry QML component in `BarWidgetRegistry` only when placed on the
  bar; `Bar.qml`'s `WidgetHost` creates the component via Loader and injects
  properties (`shell.qml:1610-1704, 1808-1846`;
  `Bar.qml:3037-3181`). Injection:
  - `fixedEdge` (for widgets that declare it),
  - `inTraySection` (if declared),
  - `bar`: first-party widgets get root `Bar`; third-party get
    `PluginBarApi` via `pluginBarApiFor(pluginApiId, moduleName, registered)`,
  - `moduleName`, `settings`,
  - `underFullscreen` only for first-party or widget with
    `acceptsUnderFullscreen === true` (`Bar.qml:3168-3181`).
  - `bar` facade bindings (`Bar.qml:283-300, 401-451`;
    `PluginBarApi.qml:7-99`): `foreground`, `barForeground`, `background`,
    `urgent`, `fontFamily`, `position`, `vertical`, `barHidden`,
    `sessionLocked`, `barSize`, `transparent`, `foregroundAnimationEnabled`,
    `traySectionDragActive`, `traySectionPopoutOpen`, `activePopout`,
    `clickTargets`, `layoutConfig`, `foreignPopoutMarker`; methods
    `showTooltip/hideTooltip`, `registerClickTarget/unregisterClickTarget`,
    `requestPopout/releasePopout`, `notePopoutCard/popoutCardFor`,
    `popoutAlignOf`, `switchPanelFrom`, `targetBelongsToWindow`,
    `moduleWidgets`, `run`. The facade's properties are declared writable
    (`PluginBarApi.qml:14-31`) but bound by the bar (`Bar.qml:283-300`), so
    treat them as read-only; Ports' header says nothing writes to `bar` and a
    failed assignment inside its handler would leave a panel unable to close
    (`PTS/Panel.qml:8-11`).
- Bar layout per screen: `Variants { model: Quickshell.screens; BarPanel {
  PanelWindow ... } }`; horizontal bar has `LeftModules`, center box
  (`CenterModules` + `CenterSections`), `RightModules`; vertical bar analogous
  (`Bar.qml:1864-1875, 2277-2357`). Widgets are pooled per bar surface and
  moved between slots without reloading (`Bar.qml:3037-3181`; `WidgetPool`).
- Panels in bar widgets:
  - `Bar.findPanelWidget` scans slots by `moduleName` and requires
    `open()/close()/opened`; picks open copy first, else focused-monitor drawn
    copy (`Bar.qml:988-1023`; `BarModel.js:121-142`).
  - `switchPanelFrom(owner, direction)` cycles visible panel widgets in the
    same region (center sections treated as one region) (`Bar.qml:886-954`).
  - `activePopout` coordinator closes previous popout before opening next
    (`Bar.qml:752-763`); `notePopoutCard`/`popoutCardFor` store last card rect
    for morph switching (`Bar.qml:154-197`).
  - Shared bar tooltip via `showTooltip/hideTooltip` and
    `PopupWindow` at `Bar.qml:1731-1792, 2200-2275`.
- `Quickshell` global shortcuts in `shell.qml:1848-1926` dispatch panel/IPC
  toggles; first-party keybindings route through `omarchy-shell shell toggle
  <id>` / `togglePanelAt`.

---

## 5. Installation / CLI behavior

### 5.1 `omarchy plugin add <url> [--enable] [placement] [--yes]`

`OM/bin/omarchy-plugin-add:1-197`:

1. `PLUGINS_DIR="$HOME/.config/omarchy/plugins"` (`:14`).
2. Validates URL via `omarchy-git-url-check` to reject URLs naming git
   options/transport helpers; allowlisted transports `ssh git git+ssh ssh+git
   http https ftp ftps file` (`add:118-123`; `OM/bin/omarchy-git-url-check:23-50`).
3. Unless `--yes`, prints warning that plugins run unsandboxed inside
   `omarchy-shell` and asks for confirmation via `gum confirm`; non-interactive
   without `--yes` fails (`add:125-136`, `confirm()` at `:26-34`).
4. Creates `pluginsDir`, clones into hidden staging dir
   `$PLUGINS_DIR/.add.tmp.$$` with `git clone -- "$url" "$stage"`, rejects if
   clone fails (`add:138-145`).
5. Runs `omarchy-plugin-validate "$stage"`; on failure deletes stage and
   refuses (`add:147-150`).
6. Reads `id` from manifest, checks collision against `omarchy-plugin-catalog`
   (which scans first-party + user manifests and emits `{id, manifestPath,
   sourceDir, ...}`) and existing target dir; moves stage to
   `$PLUGINS_DIR/<id>` (`add:57-61, 152-169`; `omarchy-plugin-catalog:1-62`).
7. Calls `omarchy-shell shell rescanPlugins` (`add:171`).
8. Enable logic: `--section/--index/--before/--after` imply `--enable`
   (`add:72-88`). If no explicit `--enable`: interactive asks whether to
   enable; `--yes` or non-interactive leaves it disabled (`add:173-181`).
   If enabling: interactive bar-widget placement picker (unless placement
   flags given) reads manifest `barWidget.defaultSection` (normalizing
   `center` to `centerEnd`) and offers `left centerBegin center centerEnd tray
   right` (`add:38-55`); polls `omarchy-plugin-list --json` up to 40×50 ms
   until discovered, then runs `omarchy-plugin-enable "$id" [placement]`
   (`add:183-194`).

### 5.2 `omarchy plugin remove` / `validate` / `enable` / `disable` / `list`

- `remove` (`OM/bin/omarchy-plugin-remove:1-127`): validates id; resolves
  target `~/.config/omarchy/plugins/<id>`; queries `omarchy-shell shell
  listPlugins` to know if enabled; reads manifest `.omarchy.clonedFrom`;
  prompts (symlink unlink / git delete / plain-dir remove); if enabled sends
  `setPluginEnabled <id> false`; symlink → `rm`; git checkout → `rm -rf`;
  plain directory → moves to `$PLUGINS_DIR/.<id>.bak.<UTC timestamp>` (with
  numeric suffix on collision); then `rescanPlugins` (`:75-127`).
- `validate` (`OM/bin/omarchy-plugin-validate:1-118`): checks described in
  §1.1; exit 0 valid, prints `omarchy-plugin-validate: ...` error on failure.
- `enable` (`OM/bin/omarchy-plugin-enable:1-90`): rejects bar-kind plugins
  when placement args given; parses optional positional section or
  `--section/--index/--before/--after`; builds placement JSON `{section?,
  index?, before?, after?}`; calls `omarchy-shell shell enablePlugin id
  placementJson`; maps `unknown` → "not known; run rescanPlugins", other
  non-`ok` errors exit 1.
- `disable` (`OM/bin/omarchy-plugin-disable:1-24`): `omarchy-shell shell
  setPluginEnabled id false`; only `"ok"` succeeds.
- `list` (`OM/bin/omarchy-plugin-list:1-46`): `omarchy-shell shell listPlugins`
  returns JSON; prints TSV columns ID/STATE/SOURCE/KINDS/NAME or raw JSON with
  `--json`. `listPlugins` computes `enabled` as `active` for bar option,
  `inBar(id)` for bar-widget, `isEnabled(id)` otherwise; includes `kinds`,
  `active`, `canDisable`, `firstParty`, `clonedFrom` (`OM/shell/shell.qml:2173-2210`).
- `update` (`OM/bin/omarchy-plugin-update:39-80`): git fetch, diff preview,
  `git merge --ff-only`, re-run `validate`, rollback to `ORIG_HEAD` on
  validation failure; `--yes` skips prompt.
- `clone` (not requested, noted): copies built-in plugin to
  `~/.config/omarchy/plugins/<username>.<id>/`, rewrites id/name, sets
  `.omarchy.clonedFrom` while preserving built-in IPC ids (`OM/bin/omarchy-plugin-clone:53-80`).

### 5.3 `omarchy bar set/move/put/use/position/background`

All under `OM/bin/omarchy-bar:1-523`, sourcing `omarchy-shell-config`
(`OM/bin/omarchy-shell-config:1-73`). Commands route via `omarchy` router
which executes `bin/omarchy-<group>-<sub>` / `omarchy-<group>-*`
(`OM/bin/omarchy:630-673, 690-709, 1458-1495`).

- `omarchy bar move <id> [section] | --section/--index/--before/--after/
  --from-section/--from-index`: validates id/section/index/one of
  before/after, builds placement JSON, calls
  `omarchy-shell shell moveBarWidget id placementJson` (`bar:401-427`);
  only `"ok"` succeeds. Shell side:
  `PluginRegistry.moveBarWidget` deep-clones config, `ensureConfigShape`,
  `moveBarEntry` finds source (by explicit from index/section or id), removes
  entry, computes target via `barTarget` (relative before/after or section/
  index/anchor), splices into target, persists `shell.json`, increments
  registryRevision + emits `pluginsChanged` (`PluginRegistry.qml:305-344,
  270-303`).
  - Anchors for placement without index/before/after: `left` after
    `omarchy.workspaces`, `centerEnd` after `omarchy.weather`, `right` after
    `omarchy.tray`; no anchor → append (`PluginRegistry.qml:294-302`).
  - `tray` cannot hold `omarchy.tray` itself (`PluginRegistry.qml:274-276`).
- `omarchy bar set <id> <key> <value> [--json] [placement]`:
  - `value` without `--json` is JSON-encoded as a string (`jq -cn --arg value
    "$value" '$value'`); with `--json` validates/embeds raw JSON (`bar:429-458`).
  - calls `omarchy-shell shell setBarWidget id key valueJson selectorJson`;
    shell `PluginRegistry.setBarWidget` locates entry by selector
    (`fromSection/fromIndex` or `section/index` or by id), verifies entry id
    matches, sets `entry[key] = value`, persists shell.json, bumps revision
    and emits changed (`PluginRegistry.qml:369-412`;
    `OM/shell/shell.qml:2162-2171`).
  - This is why Ports treats string `"false"` as false (`PTS/Panel.qml:59-68`).
- `omarchy bar get <id> <key>`: reads raw `$(source_file)` (user shell.json if
  non-empty else defaults) via jq, first matching layout entry; prints string
  raw or JSON (`bar:460-473`).
- `omarchy bar put <id> [placement]`: calls `putBarWidget` via
  `ask_to_put` with retry for shell startup/timeouts; removes missing
  before/after neighbors in a fallback call; returns
  `$id is on the bar`; shell `putBarWidget` returns early if already in bar,
  drops missing relative target, then `setEnabled(id, true, target)`
  (`bar:310-399`; `PluginRegistry.qml:348-367`).
- `use <id>`, `reset`, `position [top|bottom|left|right]`, `background
  [opaque|glassy|none|cycle]`, `defaults`, and legacy `transparent`: edit
  `~/.config/omarchy/shell.json` directly via `omarchy-shell-config`:
  - `source_file` chooses user file if non-empty, else defaults file; `commit`
    runs jq program on source file, atomically writes through temp+mv
    (preserving symlink target if writable), then `refresh_shell_config` calls
    `omarchy-shell shell reloadConfig` or falls back to quiet
    `rescanPlugins` (`omarchy-shell-config:6-26, 60-73`).
  - `NORMALIZE` forces `.version = 1`, creates `plugins` array and, if `.bar`
    is an object, normalizes `bar.layout.{left,centerBegin,center,centerEnd,right}`
    to arrays (does not create `tray`, but leaves any existing `tray` key
    untouched); no deep merge (`omarchy-shell-config:28-49`).
  - `use` validates `omarchy-plugin-catalog` has kind `bar` and `barPath`;
    `omarchy.bar` deletes `.bar.id`, other bars set `.bar.id = id`
    (`bar:162-176`). `reset` = `use omarchy.bar` (`bar:484-487`).
  - `position` sets `.bar.position` (`bar:215-225`).
  - `background` sets `.bar.background` and deletes legacy `.bar.transparent`;
    `cycle` steps none→glassy→opaque→none; after write runs `sync-glass`,
    reverting on failure. `sync-glass` creates/removes
    `~/.local/state/omarchy/toggles/hypr/bar-glassy.lua` (copied from
    `$OMARCHY_PATH/default/hypr/toggles/bar-glassy.lua`) and calls
    `omarchy-restart-hyprctl` — Hyprland-specific (`bar:227-295`).
  - `defaults` resets `.bar` to `$DEFAULTS_FILE`'s bar, restores optional
    `omarchy.dropbox`/`omarchy.tailscale` widgets if `omarchy-runs-*` succeeds,
    runs `sync-glass` (`bar:178-213`).

---

## 6. Minimal host surface for CachyOS / KDE Plasma 6 differences

### 6.1 Minimal standalone Quickshell host

To run the two plugin QML files unchanged-ish on CachyOS under a Wayland
compositor (Hyprland, Sway, KWin, etc.), the host needs:

1. **Quickshell 0.3.x + Qt 6.12** (or a compatible build) and a config root
   `HOST/` containing adapted copies of `OM/shell/Ui` and `OM/shell/Commons`
   directories with their `qmldir` files declaring `qs.Ui` / `qs.Commons`, so
   `import qs.Ui` and `import qs.Commons` resolve. Copying these MIT files is
   permitted (keep license/notice); adapting out Hyprland-only calls is
   straightforward:
   - `Style.qml`: keep defaults/tokens and `applyShellValues`; remove or make
     optional `hyprctl`/`Hyprland` calls (defaults already fallback: cornerRadius
     0, gapsOut 5, reduceMotion false); point `fontFamily` to a configured
     Nerd Font or rely on fontconfig `monospace` alias.
   - `Color.qml`: keep as-is; either populate from copied theme files at
     `~/.local/state/omarchy/current/theme` or embed a fixed palette
     (`colors.toml`/`shell.toml` contents or direct property assignments).
   - `Util.qml`, `Border.qml`, `BorderGeometry.js`, `I18n.qml` (adapt catalog
     paths/embed `common.cancel`/`common.confirm`), `ShellIpc.qml`,
     `IpcRegistry.qml`: copy/adapt as needed.
   - `Ui/Panel.qml`, `PanelController.qml`, `BarIconButton.qml`,
     `WidgetButton.qml`, `OpticalGlyph.qml`, `BarIconContent.qml`,
     `IconContentBounds.qml`, `KeyboardPanel.qml`, `PanelKeyCatcher.qml`,
     `PanelHero.qml`, `PanelSeparator.qml`, `PanelSectionHeader.qml`,
     `PanelActionButton.qml`, `PanelToolTip.qml`, `CursorSurface.qml`,
     `BorderSurface.qml`, `BorderOverlay.qml`, `ConfirmDialog.qml`,
     `TextField.qml`, `PluginBarApi.qml`, plus `qmldir` entries for all used
     types. Remove unused components to keep dependency surface small
     (`InputDevices`/`PulseAudio` etc not needed for these two plugins).
   - `KeyboardPanel.qml` needs `Quickshell.Wayland` (`PanelWindow`,
     `WlrLayershell`, `WlrLayer`, `WlrKeyboardFocus`) and works on KWin 6
     (KWin implements `zwlr_layer_shell_v1`); `PopupCard`/`OverlayWindow` are
     not required for these plugins, but if copied replace
     `HyprlandFocusGrab`/monitor checks.
2. **Bar host**:
   - `ShellRoot` + per-screen layer-shell bar (`Variants` over
     `Quickshell.screens`, `PanelWindow` anchored to one edge, `WlrLayershell`
     layer Top/Bottom, namespace e.g. `cachy-bar`, `exclusionMode: Normal`
     with `exclusiveZone` = bar thickness for top/bottom/left/right) — copy
     `Bar.qml`/`BarModel.js` and strip Hyprland/notch/fullscreen/omarchy-bar
     dependencies, or write a simpler bar that lays out sections
     `left/centerBegin/center/centerEnd/right` and instantiates widgets once per
     screen.
   - Widget registry: discover `~/.config/omarchy/plugins/*/manifest.json` and
     optional built-in manifests; for each enabled `bar-widget`, create a
     component from `entryPoints.barWidget` and register in a
     `BarWidgetRegistry`-like object. Instantiate one widget per layout entry
     per bar screen; inject `bar` facade, `moduleName`, `settings` (entry
     minus `id`), `fixedEdge` if present. Do not require `PluginBarApi.shell`
     for these two plugins (neither touches `shell` or `manifest`; Port Doctor
     only uses `setting`/`opened`/`toggle`/`close`; Ports uses same plus
     `switchPanel`).
   - `bar` facade must be a `QtObject`/JS object with read-only bindings for
     `foreground` (bar text), `barForeground`, `background`, `urgent` (theme
     red), `fontFamily`, `position`, `vertical`, `barSize`, `barSizeFor(name)`,
     `layoutConfig`, `activePopout`, `clickTargets`, and functions
     `showTooltip/hideTooltip` (implement a PopupWindow tooltip with 400ms
     delay, `Color.tooltip.*`, `Style.font.body`, cornerRadius, padding 10/7),
     `registerClickTarget/unregisterClickTarget` (collect button items),
     `requestPopout/releasePopout` (close previous popout via
     `closeForPopoutSwitch`/`close`), `notePopoutCard/popoutCardFor`,
     `popoutAlignOf`, `targetBelongsToWindow`, `switchPanelFrom` (cycle visible
     widgets exposing `open/close/opened` in same region or no-op),
     `moduleWidgets`.
   - Ports' `KeyboardPanel` reads `bar.clickTargets` to forward clicks on the
     bar strip; ensure the bar button registers itself (via `WidgetButton`
     calling `bar.registerClickTarget`) and `bar.clickTargets` returns that
     button with a `triggerPress` method and `tab`/hover properties; guard
     `switchPanel` returning false when no other panel.
3. **Settings**: simplest is read/write the same JSON shape at
   `~/.config/omarchy/shell.json` (or a new file mapping ids to inline
   settings); pass `settings` object to widget; provide settings editing UI or
   accept hand edits; if porting `omarchy bar set`, preserve string-vs-JSON
   behavior or normalize booleans. Port Doctor `scanIntervalSec` default 300,
   clamp 30–3600 s (`PD/Panel.qml:19-22`); Ports defaults listed at
   `PTS/manifest.json:21-31` and read at `PTS/Panel.qml:39-57`.
4. **IPC (optional)**: to keep `omarchy-shell shell toggle <id>`/panel hotkeys,
   register `IpcHandler` targets per widget or a shell target mapping ids to
   widget instances; `Panel`'s `ShellIpc` already handles per-widget
   `open/close/show/hide/toggle` if `manageIpc` true. If you don't need
   hotkeys, skip custom socket entirely; UI remains functional via clicks.
5. **Port Doctor window**: either keep `FloatingWindow` (`import Quickshell`)
   — standard toplevel, works on KWin but is an ordinary app window with KWin
   decorations/placement; or replace with QtQuick `Window`/Kirigami window if
   dropping Quickshell. Keep `Process`/`StdioCollector` (Quickshell.Io) or
   substitute Qt `Process` from a C++/QML helper; Port Doctor launches
   `/usr/bin/python3 -I -B <plugin>/port-doctor.py lan|lan-quick|machine`
   (`PD/Panel.qml:17-18, 49-69`), 16 s LAN / 5 s machine kill timers
   (`PD/Panel.qml:75-108`), periodic LAN timer (default 300 s, always running)
   and 2.5 s machine timer while `opened` (`PD/Panel.qml:110-124`).
6. **Ports popup**: keep `KeyboardPanel` + `PanelKeyCatcher` or substitute a
   popup implementation with equivalent behavior:
   - anchored popup sized `min(440, screen minus margins/bar) × min(content
     + 2*padding + borders, 680, available height)`;
   - keyboard focus/capture with Escape clearing filter then closing, Tab
     switching panels, arrows/jk cursor navigation, Enter open, Delete/x
     stop/kill, `/` or digit focus filter, `r` refresh, `c` copy, `K` kill;
   - outside click closes; clicking bar icon toggles/forwards;
   - lazy build content on first open; filter `TextField` built only while
     open and destroyed on close (clipboard-tracking reason documented
     `PTS/Panel.qml:716-746`; tests in `PTS/tests/test_panel_markup.py` assert
     this);
   - confirmation dialog with Cancel selected by default for destructive
     actions (`PTS/Panel.qml:410-438, 862-871`; `ConfirmDialog.qml:12, 27-37`).
   - `WlrLayershell` overlay + `WlrKeyboardFocus` exclusive prime/on-demand
     under KWin: test actual focus behavior; KWin implements
     `zwlr_layer_shell_v1` but focus semantics could require using `OnDemand`
     or a normal modal window fallback. The panel's mask (`Region` excluding
     bar strip) requires layer-shell input region support; under Plasma panel
     it would instead be `PlasmaCore.Dialog` (below).
7. **External runtime**: copy/install plugins under
   `~/.config/omarchy/plugins/{kb2uka.port-doctor,dev.reuk.ports}/`; install
   `/usr/bin/python3`, `iproute2` (`ss`), `xdg-utils` (`/usr/bin/xdg-open`),
   `wl-clipboard` (`/usr/bin/wl-copy`), `fontconfig`, `noto-fonts`, a Nerd
   Font (`ttf-jetbrains-mono-nerd-basic` or `ttf-nerd-fonts-symbols` etc.),
   `jq`/`perl` if keeping CLI/scan-plugins. Ports helper uses Docker CLI if
   present and local socket (`PTS/Panel.qml:71-82`, `PTS/README.md`).

### 6.2 KDE Plasma 6 specifics

- **Panel**: Plasma 6's panel is a Plasma containment inside `plasmashell`,
  not a Quickshell layer-shell surface. You cannot directly load
  `qs.Ui.Panel`-based plugins as plasmoids; choose either:
  - **Standalone Quickshell bar under KWin Wayland** (recommended for code
    reuse): KWin 6 implements `zwlr_layer_shell_v1` (verified in KWin 6.6.6
    `wlr-layer-shell-unstable-v1.xml`; many Waybar/Quickshell bars run on
    KWin). `PanelWindow` + `WlrLayershell` layer/exclusive zone applies struts
    and avoids overlap; `FloatingWindow` becomes a normal KDE window with KWin
    decorations/tiling; `KeyboardPanel` overlay layer surfaces and masks
    should map, but verify KWin's keyboard-focus handling (`Exclusive` prime
    assumptions in `KeyboardPanel.qml:151-156` are Hyprland-specific) and
    outside-click dismissal on other monitors (`Variants` twin `PanelWindow`s).
    Hiding/auto-hiding Plasma's panel or using "Panel in edit mode → remove"
    avoids double bars/trays.
  - **Native Plasma plasmoids**: rewrite the plugin UI in Plasma QML:
    - panel icon widget uses `Plasmoid`/`PlasmaCore`/`PlasmaExtras`, no
      Quickshell imports; `PlasmaCore.IconItem`/`Kirigami.Icon` instead of
      Nerd Font glyph text if desired (or a `Text` with Nerd Font).
    - settings in plasmoid `config` pages or a shared JSON file.
    - Ports popup via `PlasmaCore.Dialog` (Plasma's panel-anchored popup
      surface; xdg_popup semantics, outside-click and keyboard focus handled
      by plasmashell) with `PlasmaExtras`/`Kirigami` UI; fullscreen
      `WlrLayershell` overlay/mask is not available in Plasma panel context.
    - Port Doctor window via `Window`/`Kirigami.ApplicationWindow` or a
      separate Quickshell process; replace Quickshell `Process`/`StdioCollector`
      with `Plasma5Support.DataSource` (`executable` engine, `connectSource`
      polling) or a small Python/QML helper, since `Quickshell.Io` is not
      available inside plasmashell. Clipboard/`wl-copy` and `xdg-open` still
      work as processes through `executable` data source.
    - `Style`/`Color` tokens must be mapped from KDE color scheme/fonts
      (`Kirigami.Theme`, `PlasmaCore.Theme`) rather than Omarchy's
      `colors.toml`/`shell.toml`, if native parity with Omarchy theme isn't
      required; if exact Omarchy look is desired, keep the copied `qs.Commons`
      singletons and embed the theme files even in a KDE-native wrapper.
- **Popups/tray**:
  - Plasma panel tray uses StatusNotifierItem via D-Bus; a standalone
    Quickshell bar can also show SNI apps via `Quickshell.Services.SystemTray`,
    but then decide which SNI host owns tray icons (Plasma's tray plasmoid vs
    your bar). Ports/Port Doctor don't use tray directly.
  - Omarchy's `PopupCard` (not used by these two) uses
    `HyprlandFocusGrab` for click-outside dismissal (`PopupCard.qml:85-93`);
    on KWin replace with a Quickshell `PopupWindow` anchored to the bar window
    plus outside-click mask/focus handling, or `KeyboardPanel`-style overlay.
    `KeyboardPanel` itself does not use `HyprlandFocusGrab`; its dismissal is a
    `PanelWindow` overlay with masked bar strip + twin windows for other
    outputs, so it is the portable popup pattern.
- **Layer-shell / compositor differences**:
  - KWin 6 supports `zwlr_layer_shell_v1` (Panels, exclusive zones, overlay
    layers) but does not run Hyprland `layer_rule`s
    (`OM/default/hypr/apps/omarchy-shell.lua:4-23` no-animation rules) or
    `hyprctl` options. `Style`'s defaults apply (`cornerRadius=0`,
    `gapsOut=5`, `reduceMotion=false`) unless you feed equivalent KDE settings.
  - `Bar.qml` Hyprland-specific behavior: `Hyprland.monitorFor`,
    `focusedMonitor`, `rawEvent` for fullscreen/active window/special
    workspace, notch cutout detection via `/usr/share/omarchy-platform/...`
    and Hyprland monitor mode, `omarchy-bar` glass blur, `omarchy-bar-text-color`
    wallpaper sampling. On KWin these degrade or need replacement:
    `underFullscreen` is false (bar remains above fullscreen), `focusedScreenName`
    empty (panel routing falls back to open/drawn slot), `panelModeFor` null
    (notch logic uses Qt screen geometry fallback), glass blur no-op, clear-bar
    contrast sampling needs a KWin/wallpaper equivalent.
  - KWin window close/decoration: Port Doctor's `onVisibleChanged` handles WM
    close (`PD/Panel.qml:266`); add a KWin window rule to float/center/skip
    taskbar if matching Omarchy's expected presentation (Omarchy has only a
    dev-gallery maximize rule; Port Doctor otherwise opens as a normal
    window).
  - KWin/XWayland vs Wayland: both plugins require Wayland for Quickshell
    (`WlrLayershell`); run under KWin Wayland or Hyprland.

---

## 7. Licensing and non-Omarchy Arch/CachyOS feasibility

### 7.1 Licensing

- Omarchy repository: MIT (`OM/LICENSE:1-20`; `OM/README.md` "Omarchy is
  released under the MIT License"). Reusing/adapting `shell/Ui`,
  `shell/Commons`, `shell/plugins/bar/Bar.qml`, `BarModel.js`, CLI scripts,
  and theme template/theme parsing in a CachyOS port is allowed under MIT
  provided copyright/license notice is retained.
- Port Doctor: MIT (`PD/manifest.json:7`, `PD/LICENSE` — Copyright (c) 2026
  KB2UKA).
- Ports: MIT (`PTS/manifest.json:7`, `PTS/LICENSE` — Copyright (c) 2026 Rohit
  Kaushal).
- Quickshell: LGPL-3.0 (`quickshell-mirror/quickshell`; not vendored in
  Omarchy). Using the packaged/binary Quickshell is fine; modifications to
  Quickshell itself must respect LGPL-3.0.
- Fonts (JetBrains Mono Nerd Font, Noto Sans) carry their own OFL/Apache
  licenses; just install distro packages.

### 7.2 Can the shell run on non-Omarchy Arch/CachyOS?

- CachyOS is Arch-based, so package availability aligns. Omarchy's base list
  (`OM/install/omarchy-base.packages`) includes relevant packages:
  `quickshell` (148), `qt6-base` (138), `qt6-declarative` (139),
  `qt6-svg` (141), `qt6-wayland` (142), `qt6-imageformats` (147),
  `fontconfig` (49), `noto-fonts` (96), `ttf-jetbrains-mono-nerd-basic` (168),
  `inotify-tools` (74), `jq` (77), `socat` (155), `wl-clipboard` (180),
  `git` (53), `gum` (61), `imagemagick` (72), `ripgrep` (149),
  `hyprland` (67), `base-devel` (9). Not listed explicitly (verify/install on
  CachyOS as needed): `python` (/usr/bin/python3 3.9/3.11+), `iproute2` (`ss`),
  `xdg-utils` (`xdg-open`), `perl` (for `scan-plugins`), `procps`/`bash`.
- Quickshell compatibility caveats:
  - Omarchy's `.qmllint.ini:8` targets Qt 6.12 + Quickshell; Omarchy ships a
    patched `quickshell 0.3.2.r7.g2b4501a` for Qt 6.12 (upstream issue
    reports; package is in Omarchy's own repo, not this checkout).
  - `shell.qml:1` uses `//@ pragma OmarchyLoadPatch`; that pragma and
    `Qt.clearComponentCache` fallback (`shell.qml:1765`) are Omarchy patched
    Quickshell features. Stock CachyOS/Arch `quickshell` may be built against
    Qt 6.11/6.12 and may lack the load patch; verify `quickshell --version`
    and Qt ABI. `FloatingWindow` exists in stock Quickshell v0.2+; layer-shell
    APIs (`WlrLayershell`, `WlrKeyboardFocus`) exist in 0.3.x. If distro
    Quickshell mismatches Qt 6.12 (Qt ABI symbol errors), build Quickshell
    from source against CachyOS Qt 6.12 or use a matching package.
- Running the **full** `OM/shell/shell.qml` outside Omarchy:
  - Requires `OMARCHY_PATH` set (paths at `shell.qml:62-71`); launch with
    `quickshell -n -p "$OMARCHY_PATH/shell"` (or use `omarchy-launch-shell`
    with Hyprland present).
  - Expects `$OMARCHY_PATH/config/omarchy/shell.json`,
    `$OMARCHY_PATH/shell/services/scan-plugins` (Perl executable),
    `$OMARCHY_PATH/default/i18n/...` for `I18n`, and `inotifywait`.
  - Hardcoded calls into Omarchy tools/Hyprland:
    - `bin/omarchy-shell`: needs `OMARCHY_PATH`, `WAYLAND_DISPLAY`/runtime
      socket, `qs ipc` and optionally `socat`; `omarchy-shell-config` uses jq.
    - `Bar.qml`: `omarchy-bar sync-glass`, `omarchy-bar background cycle`,
      `omarchy-bar-text-color` (`Bar.qml:855-858, 1068-1070, 1645`),
      `/usr/share/omarchy-platform/display-cutouts.json`, Hyprland APIs.
    - `Style.qml`: `hyprctl` (gracefully falls back if absent/error),
      `Hyprland` raw event; font resolution via fontconfig.
    - Many first-party plugins/services call `omarchy-*` helpers
      (`omarchy-notification-send`, `omarchy-network-*`, `omarchy-brightness-*`,
      etc.) and `Hyprland`; on CachyOS without Omarchy's `/usr/bin/omarchy-*`
      installed, those services degrade/fail unless you keep Omarchy's `bin/`
      on PATH or disable those plugins. The bar itself also depends on
      `omarchy-bar` and `omarchy-bar-text-color` for background/text-contrast
      features (you can stub or adapt these in a port).
    - `omarchy plugin add/remove/enable/bar` scripts are pure bash/jq/git and
      can be reused if `bin/` is on PATH with `OMARCHY_PATH` and a running
      shell implementing the `shell` IPC target; `add --enable` also needs
      `omarchy-plugin-catalog`, `omarchy-plugin-list`, `omarchy-shell`, and
      `gum` for interactive prompts. Manual copy of
      `~/.config/omarchy/plugins/<id>/` + rescan is documented at
      `OM/docs/omarchy-shell.md:97-103` and works without the CLI if the host
      implements plugin discovery.
- Running **only the two plugins** on CachyOS:
  - Neither plugin's QML or Python helper invokes `omarchy-*` or `hyprctl`
    (grep of `PD/**/*.qml`, `PD/*.py`, `PD/port_doctor/*`, `PTS/**/*.qml`,
    `PTS/bin/ports.py` shows only `/usr/bin/python3`, `/usr/bin/xdg-open`,
    `/usr/bin/wl-copy`, `ss`, `docker`, `ip`). They are therefore good
    candidates for a minimal custom Quickshell host (§6.1) or a Plasma
    plasmoid rewrite (§6.2) without installing Omarchy.
  - Dependencies they do assume: `Quickshell` core/Io (or equivalent),
    `qs.Ui`/`qs.Commons` host components, Python 3 standard library at
    `/usr/bin/python3`, `iproute2` (`ip`, `ss`), `xdg-utils`/`xdg-open`,
    `wl-clipboard`/`wl-copy`, optional Docker; fonts (Nerd Font + Noto Sans);
    fontconfig `monospace` alias.
  - Visual parity checklist: copy exact `Style`/`Color` defaults and token
    parsing; keep `BarIconButton` optical sizing/active urgent color/tooltip;
    keep `KeyboardPanel` card dimensions/padding/margins/motion/tooltips,
    `ConfirmDialog` destructive urgent styling + Cancel selected default, and
    `BorderSurface` border rendering. Port Doctor's window palette/fonts come
    from `PD/Palette.js`, not the host theme, so only its bar icon/tooltip and
    mono font follow the host.
