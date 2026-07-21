# Custom Quickshell Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace waybar on the Debian laptop with a purpose-built, interactive Quickshell bar that reuses the existing `AtlasIpc` glue and matches atlaswm's plane/submap model.

**Architecture:** A modular multi-file Quickshell config under `contrib/quickshell/`. `shell.qml` spawns one `Bar` (a wlr-layer-shell `PanelWindow`) per monitor via `Variants { model: Quickshell.screens }`. Widgets are self-contained components binding shared singletons: the existing `AtlasIpc` (atlaswm state), a new `Theme` (Tokyo Night tokens), and thin `Process`-based service singletons (`Net`, `Brightness`) where Quickshell has no built-in. Built-in services (`Pipewire`, `Mpris`, `UPower`, `SystemTray`) supply audio/media/battery/tray.

**Tech Stack:** Quickshell (installed as `noctalia-qs 0.0.12`, a full Quickshell fork), QML/Qt6, `atlasctl` IPC, `nmcli`, `brightnessctl`, `swaylock`, `systemctl`/`loginctl`, `grim` for screenshots.

## Global Constraints

- **Target box only:** the Debian laptop (Intel/eDP-1 under GDM). Repo path is `/home/vincent.paredes/src/atlaswm`. Session env for tools: `XDG_RUNTIME_DIR=/run/user/1001 WAYLAND_DISPLAY=wayland-1`.
- **Source of truth lives in the repo:** all QML under `contrib/quickshell/`; run with `qs -p /home/vincent.paredes/src/atlaswm/contrib/quickshell/shell.qml`.
- **`AtlasIpc.qml` is reused as-is** — do not rewrite it. It exposes: `submap` (string), `mod` (string), `focused` (int), `activePlane` (int), `planes` (array), `outputs` (array of `{name,plane,active}`), `gather`/`summon` (string), `overview` (bool), `connected` (bool), and `planeFor(connector)`.
- **Theme:** Tokyo Night. All colors/sizes/fonts come from `Theme.qml` — no hard-coded colors in widgets.
- **Solid opaque background is intended** (the noctalia high-opacity blanking was noctalia-internal; plain Quickshell composites opaque content correctly here).
- **waybar stays installed and its autostart line stays present-but-commented** for one-line rollback until the final task.
- **Verification is by launch + grim screenshot** (this project accepts daily-use/visual acceptance). There is no QML unit-test framework in play.
- **Quickshell API note:** exact property/signal names for built-in services must be confirmed against the Quickshell type reference (`https://quickshell.outfoxxed.me/docs/types/`) as you implement each service task; the code below reflects the documented API but the installed fork should be treated as authoritative when a name mismatches.
- **Commit after every task.** Conventional-commit messages, scoped `contrib(quickshell)`.

**Reusable screenshot helper** (used in every task's verify step):
```bash
snap() {  # usage: snap <name>
  export XDG_RUNTIME_DIR=/run/user/1001 WAYLAND_DISPLAY=wayland-1
  nix run nixpkgs#grim -- -g "0,0 1920x40" "/tmp/qsbar-$1.png"
  echo "wrote /tmp/qsbar-$1.png"
}
```
`qs` is launched detached so it survives the shell:
```bash
run_bar() {
  export XDG_RUNTIME_DIR=/run/user/1001 WAYLAND_DISPLAY=wayland-1
  pkill -f 'qs -p .*/contrib/quickshell' 2>/dev/null; sleep 0.3
  setsid bash -c 'exec qs -p /home/vincent.paredes/src/atlaswm/contrib/quickshell/shell.qml' \
    </dev/null >/tmp/qsbar.log 2>&1 &
  sleep 1.5; tail -5 /tmp/qsbar.log
}
```
(Define both once in the executing shell; tasks refer to `run_bar` / `snap`.)

---

### Task 1: Skeleton — one empty Tokyo Night bar per monitor

**Files:**
- Create: `contrib/quickshell/shell.qml`
- Create: `contrib/quickshell/Bar.qml`
- Create: `contrib/quickshell/Theme.qml`
- Modify: `contrib/quickshell/qmldir` (add `Theme` singleton; `AtlasIpc` line already present)

**Interfaces:**
- Produces: `Theme` singleton (color/size/font tokens, listed below); `Bar` component taking a `modelData` screen; `shell.qml` root that instantiates one `Bar` per screen.

- [ ] **Step 1: Create `Theme.qml`** (Tokyo Night tokens)

```qml
pragma Singleton
import QtQuick

QtObject {
    // Tokyo Night palette
    readonly property color bg:          "#1a1b26"
    readonly property color bgHighlight: "#292e42"
    readonly property color fg:          "#c0caf5"
    readonly property color dim:         "#565f89"
    readonly property color blue:        "#7aa2f7"
    readonly property color cyan:        "#7dcfff"
    readonly property color green:       "#9ece6a"
    readonly property color magenta:     "#bb9af7"
    readonly property color red:         "#f7768e"
    readonly property color yellow:      "#e0af68"
    readonly property color orange:      "#ff9e64"

    // Metrics
    readonly property int barHeight:  30
    readonly property int fontSize:   13
    readonly property int iconSize:   15
    readonly property int gap:        14
    readonly property int pad:        10
    readonly property int radius:     6
    readonly property string fontFamily: "monospace"
}
```

- [ ] **Step 2: Update `qmldir`** so both singletons resolve

```
singleton AtlasIpc 1.0 AtlasIpc.qml
singleton Theme 1.0 Theme.qml
```

- [ ] **Step 3: Create `Bar.qml`** (one panel; empty left/right rows for now)

```qml
import QtQuick
import Quickshell
import Quickshell.Wayland
import "."

PanelWindow {
    id: bar
    required property var modelData
    screen: modelData

    anchors { top: true; left: true; right: true }
    implicitHeight: Theme.barHeight
    color: Theme.bg
    // reserve the space so tiled windows don't sit under the bar
    exclusiveZone: Theme.barHeight

    // left group
    Row {
        id: leftRow
        anchors { left: parent.left; leftMargin: Theme.pad; verticalCenter: parent.verticalCenter }
        spacing: Theme.gap
    }

    // right group
    Row {
        id: rightRow
        anchors { right: parent.right; rightMargin: Theme.pad; verticalCenter: parent.verticalCenter }
        spacing: Theme.gap
    }
}
```

- [ ] **Step 4: Create `shell.qml`** (one `Bar` per screen)

```qml
import Quickshell
import "."

ShellRoot {
    Variants {
        model: Quickshell.screens
        Bar { required property var modelData; modelData: modelData }
    }
}
```

- [ ] **Step 5: Launch and screenshot**

Run: `run_bar` then `snap skeleton`
Expected: `/tmp/qsbar.log` shows no QML errors; a solid dark (`#1a1b26`) 30px bar spans the top of eDP-1. Screenshot shows an empty dark bar.

- [ ] **Step 6: Commit**

```bash
cd /home/vincent.paredes/src/atlaswm
git add contrib/quickshell/shell.qml contrib/quickshell/Bar.qml contrib/quickshell/Theme.qml contrib/quickshell/qmldir
git commit -m "contrib(quickshell): bar skeleton — one Tokyo Night panel per monitor"
```

---

### Task 2: Left group — PlaneIndicator + Submap (AtlasIpc)

**Files:**
- Create: `contrib/quickshell/widgets/PlaneIndicator.qml`
- Create: `contrib/quickshell/widgets/Submap.qml`
- Modify: `contrib/quickshell/Bar.qml` (populate `leftRow`)

**Interfaces:**
- Consumes: `AtlasIpc.planes`, `AtlasIpc.planeFor(name)`, `AtlasIpc.submap`; `bar.modelData.name` (screen connector).
- Produces: `PlaneIndicator { property string connector }`, `Submap {}`.

- [ ] **Step 1: Create `widgets/PlaneIndicator.qml`**

```qml
import QtQuick
import ".."

Row {
    id: root
    property string connector: ""
    spacing: 6
    Text {
        text: "▦"
        color: Theme.blue
        font.pixelSize: Theme.iconSize
        anchors.verticalCenter: parent.verticalCenter
    }
    Repeater {
        model: AtlasIpc.planes
        Text {
            required property var modelData
            readonly property int active: AtlasIpc.planeFor(root.connector)
            text: modelData
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSize
            font.bold: modelData === active
            color: modelData === active ? Theme.green : Theme.dim
            anchors.verticalCenter: parent.verticalCenter
        }
    }
}
```

- [ ] **Step 2: Create `widgets/Submap.qml`**

```qml
import QtQuick
import ".."

Text {
    visible: AtlasIpc.submap !== ""
    text: "⌨ " + AtlasIpc.submap
    color: Theme.orange
    font.family: Theme.fontFamily
    font.pixelSize: Theme.fontSize
    font.bold: true
    anchors.verticalCenter: parent.verticalCenter
}
```

- [ ] **Step 3: Populate `leftRow` in `Bar.qml`** — add inside the `leftRow` `Row`:

```qml
    Row {
        id: leftRow
        anchors { left: parent.left; leftMargin: Theme.pad; verticalCenter: parent.verticalCenter }
        spacing: Theme.gap
        PlaneIndicator { connector: bar.modelData.name; anchors.verticalCenter: parent.verticalCenter }
        Submap {}
    }
```
Add `import "widgets"` implicitly by relative path: change the two widget usages to `Qt`-resolvable by adding at top of `Bar.qml`: `import "widgets"`.

- [ ] **Step 4: Launch and screenshot**

Run: `run_bar` then `snap left-group`
Expected: log clean; left of the bar shows `▦ 0 1 2` with the active plane green/bold. Switch planes (`Mod+<n>`) and re-`snap`; the highlight follows. Enter a submap (e.g. resize) and confirm `⌨ <name>` appears.

- [ ] **Step 5: Commit**

```bash
git add contrib/quickshell/widgets/PlaneIndicator.qml contrib/quickshell/widgets/Submap.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): left group — per-monitor plane indicator + submap"
```

---

### Task 3: Clock + calendar popup

**Files:**
- Create: `contrib/quickshell/widgets/Popup.qml` (shared popup chrome)
- Create: `contrib/quickshell/widgets/Clock.qml`
- Modify: `contrib/quickshell/Bar.qml` (add Clock to `rightRow`)

**Interfaces:**
- Produces: `Popup { property Item anchorItem; default property alias content; function toggle() }` — a `PopupWindow` styled with Tokyo Night; `Clock {}`.

- [ ] **Step 1: Create `widgets/Popup.qml`** (reusable popup shell)

```qml
import QtQuick
import Quickshell
import ".."

PopupWindow {
    id: pop
    property Item anchorItem
    default property alias contentData: inner.data
    implicitWidth: inner.childrenRect.width + 2 * Theme.pad
    implicitHeight: inner.childrenRect.height + 2 * Theme.pad
    visible: false
    color: "transparent"

    anchor.item: anchorItem
    anchor.rect.y: Theme.barHeight
    anchor.gravity: Qt.BottomEdge

    Rectangle {
        anchors.fill: parent
        color: Theme.bgHighlight
        radius: Theme.radius
        border.color: Theme.dim
        border.width: 1
        Item {
            id: inner
            anchors.fill: parent
            anchors.margins: Theme.pad
        }
    }
    function toggle() { pop.visible = !pop.visible }
}
```

- [ ] **Step 2: Create `widgets/Clock.qml`**

```qml
import QtQuick
import Quickshell
import ".."

Item {
    id: root
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    SystemClock { id: clock; precision: SystemClock.Minutes }

    Text {
        id: label
        anchors.centerIn: parent
        color: Theme.fg
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontSize
        text: Qt.formatDateTime(clock.date, "ddd dd MMM  HH:mm")
    }

    MouseArea { anchors.fill: parent; onClicked: cal.toggle() }

    Popup {
        id: cal
        anchorItem: root
        Grid {
            columns: 7
            spacing: 4
            // Month header spanning the grid
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                color: Theme.blue; font.bold: true
                font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                text: Qt.formatDate(clock.date, "MMMM yyyy")
            }
            // Day cells for the current month
            Repeater {
                model: {
                    var d = clock.date;
                    return new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
                }
                Text {
                    required property int index
                    readonly property int day: index + 1
                    width: 24; horizontalAlignment: Text.AlignHCenter
                    font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                    font.bold: day === clock.date.getDate()
                    color: day === clock.date.getDate() ? Theme.green : Theme.fg
                    text: day
                }
            }
        }
    }
}
```
(Note: the grid does not offset by weekday; a simple day list is acceptable for v1. Verify `SystemClock` is under `Quickshell` in the reference; if the type name differs on the fork, substitute the documented clock type.)

- [ ] **Step 3: Add Clock to `rightRow` in `Bar.qml`**

```qml
    Row {
        id: rightRow
        anchors { right: parent.right; rightMargin: Theme.pad; verticalCenter: parent.verticalCenter }
        spacing: Theme.gap
        Clock {}
    }
```

- [ ] **Step 4: Launch and screenshot**

Run: `run_bar` then `snap clock`
Expected: right side shows `Wed 21 Jul  14:32`-style text; clicking it opens a calendar popup with the month grid and today bold/green. Re-run `snap clock-open` after clicking (or verify visually).

- [ ] **Step 5: Commit**

```bash
git add contrib/quickshell/widgets/Popup.qml contrib/quickshell/widgets/Clock.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): clock widget + calendar popup"
```

---

### Task 4: Battery (built-in UPower)

**Files:**
- Create: `contrib/quickshell/widgets/BatteryControl.qml`
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Consumes: `Quickshell.Services.UPower` — `UPower.displayDevice.{percentage, state, timeToEmpty}`.
- Produces: `BatteryControl {}`.

- [ ] **Step 1: Create `widgets/BatteryControl.qml`**

```qml
import QtQuick
import Quickshell
import Quickshell.Services.UPower
import ".."

Item {
    id: root
    readonly property var dev: UPower.displayDevice
    readonly property int pct: dev ? Math.round(dev.percentage) : 0
    readonly property bool charging: dev && dev.state === UPowerDeviceState.Charging
    implicitWidth: row.implicitWidth
    implicitHeight: Theme.barHeight

    Row {
        id: row
        anchors.verticalCenter: parent.verticalCenter
        spacing: 5
        Text {
            text: root.charging ? "󰂄" : "BAT"
            color: root.pct <= 15 && !root.charging ? Theme.red : Theme.yellow
            font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
            anchors.verticalCenter: parent.verticalCenter
        }
        Text {
            text: root.pct + "%"
            color: Theme.fg
            font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
            anchors.verticalCenter: parent.verticalCenter
        }
    }

    MouseArea { anchors.fill: parent; onClicked: pop.toggle() }
    Popup {
        id: pop; anchorItem: root
        Column {
            spacing: 4
            Text {
                color: Theme.fg; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                text: (root.charging ? "Charging — " : "Discharging — ") + root.pct + "%"
            }
            Text {
                color: Theme.dim; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                visible: root.dev && root.dev.timeToEmpty > 0 && !root.charging
                text: "≈ " + Math.round(root.dev.timeToEmpty / 3600) + "h to empty"
            }
        }
    }
}
```
(Verify `UPowerDeviceState.Charging` enum name and `timeToEmpty` units against the reference; adjust if the fork differs.)

- [ ] **Step 2: Add `BatteryControl {}` as the FIRST child of `rightRow`** (leftmost of the right group, before Clock):

```qml
        BatteryControl {}
        Clock {}
```

- [ ] **Step 3: Launch and screenshot**

Run: `run_bar` then `snap battery`
Expected: shows `BAT 69%` (or a charging glyph on AC); clicking opens the detail popup. On battery ≤15% the glyph turns red.

- [ ] **Step 4: Commit**

```bash
git add contrib/quickshell/widgets/BatteryControl.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): battery widget + detail popup (UPower)"
```

---

### Task 5: Audio (built-in Pipewire) + slider popup

**Files:**
- Create: `contrib/quickshell/widgets/Slider.qml` (reusable Tokyo Night slider)
- Create: `contrib/quickshell/widgets/AudioControl.qml`
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Consumes: `Quickshell.Services.Pipewire` — `Pipewire.defaultAudioSink`, `.audio.{volume,muted}`, and `PwObjectTracker` to keep the node bound.
- Produces: `Slider { property real value; signal moved(real v) }`, `AudioControl {}`.

- [ ] **Step 1: Create `widgets/Slider.qml`**

```qml
import QtQuick
import ".."

Item {
    id: root
    property real value: 0        // 0..1
    signal moved(real v)
    implicitWidth: 140
    implicitHeight: 18

    Rectangle {
        id: track
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width; height: 6; radius: 3
        color: Theme.bg
        Rectangle {
            width: track.width * Math.max(0, Math.min(1, root.value))
            height: parent.height; radius: 3; color: Theme.blue
        }
    }
    MouseArea {
        anchors.fill: parent
        onPressed: (m) => root.moved(m.x / width)
        onPositionChanged: (m) => root.moved(Math.max(0, Math.min(1, m.x / width)))
    }
}
```

- [ ] **Step 2: Create `widgets/AudioControl.qml`**

```qml
import QtQuick
import Quickshell
import Quickshell.Services.Pipewire
import ".."

Item {
    id: root
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property real vol: sink && sink.audio ? sink.audio.volume : 0
    readonly property bool muted: sink && sink.audio ? sink.audio.muted : true
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    // keep the sink's audio bound so volume updates arrive
    PwObjectTracker { objects: root.sink ? [root.sink] : [] }

    Text {
        id: label
        anchors.centerIn: parent
        color: root.muted ? Theme.dim : Theme.fg
        font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
        text: (root.muted ? "󰝟 " : "󰕾 ") + Math.round(root.vol * 100) + "%"
    }
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        onClicked: (m) => {
            if (m.button === Qt.MiddleButton) { if (root.sink) root.sink.audio.muted = !root.muted; }
            else pop.toggle();
        }
        onWheel: (w) => {
            if (!root.sink) return;
            var step = w.angleDelta.y > 0 ? 0.05 : -0.05;
            root.sink.audio.volume = Math.max(0, Math.min(1, root.vol + step));
        }
    }
    Popup {
        id: pop; anchorItem: root
        Slider {
            value: root.vol
            onMoved: (v) => { if (root.sink) root.sink.audio.volume = v; }
        }
    }
}
```
(Verify `defaultAudioSink.audio.volume` is writable and `PwObjectTracker` is the correct binding mechanism on the reference; these are the documented Pipewire APIs.)

- [ ] **Step 3: Add `AudioControl {}` to `rightRow`** before `BatteryControl` (order: Audio, Battery, Clock).

- [ ] **Step 4: Launch, screenshot, interact**

Run: `run_bar` then `snap audio`
Expected: shows `󰕾 45%`; scroll over it changes system volume (confirm with `wpctl get-volume @DEFAULT_AUDIO_SINK@`); middle-click mutes (glyph → dim); left-click opens a slider that sets volume.

- [ ] **Step 5: Commit**

```bash
git add contrib/quickshell/widgets/Slider.qml contrib/quickshell/widgets/AudioControl.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): audio widget — volume text, scroll, mute, slider popup (Pipewire)"
```

---

### Task 6: Brightness service + widget

**Files:**
- Create: `contrib/quickshell/services/Brightness.qml` (singleton)
- Create: `contrib/quickshell/widgets/BrightnessControl.qml`
- Modify: `contrib/quickshell/qmldir` (register `Brightness` singleton)
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Produces: `Brightness` singleton — `property real value` (0..1), `function set(real v)`, refreshes via `brightnessctl`.

- [ ] **Step 1: Create `services/Brightness.qml`**

```qml
pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

QtObject {
    id: root
    property int cur: 0
    property int max: 1
    readonly property real value: max > 0 ? cur / max : 0

    function refresh() { readProc.running = true }
    function set(v) {
        var pct = Math.round(Math.max(0, Math.min(1, v)) * 100);
        setProc.command = ["brightnessctl", "-m", "set", pct + "%"];
        setProc.running = true;
    }

    property Process readProc: Process {
        command: ["brightnessctl", "-m", "info"]
        stdout: StdioCollector {
            onStreamFinished: {
                // -m format: "device,class,current,percent%,max"
                var f = text.trim().split(",");
                if (f.length >= 5) { root.cur = parseInt(f[2]); root.max = parseInt(f[4]); }
            }
        }
    }
    property Process setProc: Process { onExited: root.refresh() }
    property Timer poll: Timer {
        interval: 5000; running: true; repeat: true
        onTriggered: root.refresh()
    }
    Component.onCompleted: refresh()
}
```

- [ ] **Step 2: Register in `qmldir`**

```
singleton AtlasIpc 1.0 AtlasIpc.qml
singleton Theme 1.0 Theme.qml
singleton Brightness 1.0 services/Brightness.qml
```

- [ ] **Step 3: Create `widgets/BrightnessControl.qml`**

```qml
import QtQuick
import ".."

Item {
    id: root
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    Text {
        id: label
        anchors.centerIn: parent
        color: Theme.fg
        font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
        text: "󰃟 " + Math.round(Brightness.value * 100) + "%"
    }
    MouseArea {
        anchors.fill: parent
        onClicked: pop.toggle()
        onWheel: (w) => Brightness.set(Brightness.value + (w.angleDelta.y > 0 ? 0.05 : -0.05))
    }
    Popup {
        id: pop; anchorItem: root
        Slider { value: Brightness.value; onMoved: (v) => Brightness.set(v) }
    }
}
```

- [ ] **Step 4: Add `BrightnessControl {}` to `rightRow`** between Audio and Battery.

- [ ] **Step 5: Launch, screenshot, interact**

Run: `run_bar` then `snap brightness`
Expected: shows `󰃟 <n>%`; scroll changes backlight (confirm with `brightnessctl -m info`); slider popup sets it.

- [ ] **Step 6: Commit**

```bash
git add contrib/quickshell/services/Brightness.qml contrib/quickshell/widgets/BrightnessControl.qml contrib/quickshell/qmldir contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): brightness service + widget (brightnessctl)"
```

---

### Task 7: Network service + widget + wifi-list popup

**Files:**
- Create: `contrib/quickshell/services/Net.qml` (singleton)
- Create: `contrib/quickshell/widgets/NetControl.qml`
- Modify: `contrib/quickshell/qmldir`
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Produces: `Net` singleton — `property string state` ("wifi"|"wired"|"off"), `property string ssid`, `property int strength` (0..100), `property var networks` (array `{ssid,strength,active}`), `function scan()`, `function connect(ssid)`.

- [ ] **Step 1: Create `services/Net.qml`**

```qml
pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

QtObject {
    id: root
    property string ssid: ""
    property int strength: 0
    property string state: "off"      // wifi | wired | off
    property var networks: []

    function refresh() { statusProc.running = true }
    function scan()    { scanProc.running = true }
    function connect(name) { conProc.command = ["nmcli", "device", "wifi", "connect", name]; conProc.running = true }

    // active connection summary
    property Process statusProc: Process {
        command: ["nmcli", "-t", "-f", "TYPE,STATE,CONNECTION", "device", "status"]
        stdout: StdioCollector {
            onStreamFinished: {
                var st = "off";
                var lines = text.trim().split("\n");
                for (var i = 0; i < lines.length; i++) {
                    var p = lines[i].split(":");
                    if (p[1] === "connected" && p[0] === "ethernet") { st = "wired"; }
                    else if (p[1] === "connected" && p[0] === "wifi" && st !== "wired") { st = "wifi"; }
                }
                root.state = st;
                if (st === "wifi") root.scan(); else { root.ssid = ""; root.strength = 0; }
            }
        }
    }
    // wifi list (also yields active ssid + strength)
    property Process scanProc: Process {
        command: ["nmcli", "-t", "-f", "ACTIVE,SIGNAL,SSID", "device", "wifi", "list"]
        stdout: StdioCollector {
            onStreamFinished: {
                var nets = [];
                var lines = text.trim().split("\n");
                for (var i = 0; i < lines.length; i++) {
                    var p = lines[i].split(":");
                    if (p.length < 3 || p[2] === "") continue;
                    var active = p[0] === "yes";
                    var net = { active: active, strength: parseInt(p[1]) || 0, ssid: p[2] };
                    nets.push(net);
                    if (active) { root.ssid = net.ssid; root.strength = net.strength; }
                }
                root.networks = nets;
            }
        }
    }
    property Process conProc: Process { onExited: root.refresh() }
    property Timer poll: Timer { interval: 10000; running: true; repeat: true; onTriggered: root.refresh() }
    Component.onCompleted: refresh()
}
```

- [ ] **Step 2: Register in `qmldir`** (append)

```
singleton Net 1.0 services/Net.qml
```

- [ ] **Step 3: Create `widgets/NetControl.qml`**

```qml
import QtQuick
import ".."

Item {
    id: root
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    function glyph() {
        if (Net.state === "wired") return "󰈀";
        if (Net.state === "off")   return "󰤭";
        return "󰤨";
    }
    Text {
        id: label
        anchors.centerIn: parent
        color: Net.state === "off" ? Theme.dim : Theme.fg
        font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
        text: root.glyph() + " " + (Net.state === "wifi" ? Net.strength + "%" : Net.state)
    }
    MouseArea { anchors.fill: parent; onClicked: { Net.scan(); pop.toggle(); } }

    Popup {
        id: pop; anchorItem: root
        Column {
            spacing: 4
            Text {
                color: Theme.blue; font.bold: true
                font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                text: "Wi-Fi"
            }
            Repeater {
                model: Net.networks
                Text {
                    required property var modelData
                    color: modelData.active ? Theme.green : Theme.fg
                    font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                    text: (modelData.active ? "● " : "  ") + modelData.ssid + "  " + modelData.strength + "%"
                    MouseArea { anchors.fill: parent; onClicked: { Net.connect(modelData.ssid); pop.toggle(); } }
                }
            }
        }
    }
}
```

- [ ] **Step 4: Add `NetControl {}` to `rightRow`** between Brightness and Battery.

- [ ] **Step 5: Launch, screenshot, interact**

Run: `run_bar` then `snap net`
Expected: shows `󰤨 73%` (matching the current wifi); clicking lists networks with the active one green/dotted; clicking another attempts `nmcli connect`.

- [ ] **Step 6: Commit**

```bash
git add contrib/quickshell/services/Net.qml contrib/quickshell/widgets/NetControl.qml contrib/quickshell/qmldir contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): network service + widget + wifi-list popup (nmcli)"
```

---

### Task 8: Media / now-playing (built-in Mpris)

**Files:**
- Create: `contrib/quickshell/widgets/MediaPlayer.qml`
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Consumes: `Quickshell.Services.Mpris` — `Mpris.players` (list), `player.{trackTitle, trackArtist, isPlaying, canPlay, canGoNext, canGoPrevious}`, `player.{play, pause, togglePlaying, next, previous}()`.
- Produces: `MediaPlayer {}`.

- [ ] **Step 1: Create `widgets/MediaPlayer.qml`**

```qml
import QtQuick
import Quickshell
import Quickshell.Services.Mpris
import ".."

Item {
    id: root
    // first playing player, else first available
    readonly property var player: {
        var ps = Mpris.players ? Mpris.players.values : [];
        for (var i = 0; i < ps.length; i++) if (ps[i].isPlaying) return ps[i];
        return ps.length > 0 ? ps[0] : null;
    }
    visible: player !== null
    implicitWidth: visible ? row.implicitWidth : 0
    implicitHeight: Theme.barHeight

    Row {
        id: row
        anchors.verticalCenter: parent.verticalCenter
        spacing: 6
        Text {
            text: "󰐊"
            color: Theme.magenta
            font.family: Theme.fontFamily; font.pixelSize: Theme.iconSize
            anchors.verticalCenter: parent.verticalCenter
            MouseArea { anchors.fill: parent; onClicked: if (root.player) root.player.togglePlaying() }
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            color: Theme.fg
            font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
            elide: Text.ElideRight
            width: Math.min(implicitWidth, 260)
            text: root.player ? (root.player.trackTitle + (root.player.trackArtist ? " — " + root.player.trackArtist : "")) : ""
        }
    }
    // scroll to skip
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        onWheel: (w) => { if (!root.player) return; if (w.angleDelta.y > 0) root.player.next(); else root.player.previous(); }
    }
}
```
(Verify `Mpris.players.values` iteration and `togglePlaying` on the reference; adjust to the documented accessor if the fork exposes `Mpris.players` as an ObjectModel with a different values accessor.)

- [ ] **Step 2: Add `MediaPlayer {}` to `rightRow`** as the FIRST (leftmost) right-group child (before Audio).

- [ ] **Step 3: Launch, screenshot, interact**

Run: start a media source (e.g. `mpv` a file, or a browser video), then `run_bar` and `snap media`
Expected: shows `󰐊 <title> — <artist>`; clicking the glyph toggles play/pause; scrolling skips track. With nothing playing, the widget is hidden (zero width).

- [ ] **Step 4: Commit**

```bash
git add contrib/quickshell/widgets/MediaPlayer.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): media/now-playing widget (Mpris)"
```

---

### Task 9: System tray (built-in SystemTray, primary monitor only)

**Files:**
- Create: `contrib/quickshell/widgets/Tray.qml`
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Consumes: `Quickshell.Services.SystemTray` — `SystemTray.items` (list), `item.{icon, tooltipTitle}`, `item.activate()`, `item.display(...)`/`item.menu` for the context menu.
- Produces: `Tray {}` (renders nothing if `SystemTray.items` empty).

- [ ] **Step 1: Create `widgets/Tray.qml`**

```qml
import QtQuick
import Quickshell
import Quickshell.Services.SystemTray
import Quickshell.Widgets
import ".."

Row {
    id: root
    spacing: 8
    Repeater {
        model: SystemTray.items ? SystemTray.items.values : []
        IconImage {
            required property var modelData
            implicitSize: Theme.iconSize
            anchors.verticalCenter: parent.verticalCenter
            source: modelData.icon
            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: (m) => {
                    if (m.button === Qt.LeftButton) modelData.activate();
                    else if (modelData.hasMenu) modelData.display(root, m.x, m.y);
                }
            }
        }
    }
}
```
(Verify `SystemTray.items.values`, `IconImage` (from `Quickshell.Widgets`), and the context-menu call `display(parentWindow, x, y)` against the reference; substitute the documented names if they differ.)

- [ ] **Step 2: Add `Tray` to `rightRow` on the primary output only** — between Battery and Clock:

```qml
        BatteryControl {}
        Tray { visible: bar.modelData.name === "eDP-1" }
        Clock {}
```
(Primary = the built-in panel `eDP-1`. This keeps StatusNotifierItem icons on one bar.)

- [ ] **Step 3: Launch, screenshot**

Run: ensure a tray client is running (e.g. Discord/nm-applet), then `run_bar` and `snap tray`
Expected: tray icons appear on the eDP-1 bar only; left-click activates, right-click opens the app's menu. On DP-7 (if docked) no tray icons.

- [ ] **Step 4: Commit**

```bash
git add contrib/quickshell/widgets/Tray.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): system tray widget, primary monitor only (SystemTray)"
```

---

### Task 10: Power menu

**Files:**
- Create: `contrib/quickshell/widgets/PowerMenu.qml`
- Modify: `contrib/quickshell/Bar.qml`

**Interfaces:**
- Consumes: `Quickshell.Io.Process`.
- Produces: `PowerMenu {}` — popup with lock/logout/suspend/reboot/poweroff actions.

- [ ] **Step 1: Create `widgets/PowerMenu.qml`**

```qml
import QtQuick
import Quickshell
import Quickshell.Io
import ".."

Item {
    id: root
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    property Process runner: Process {}
    function run(cmd) { pop.visible = false; runner.command = cmd; runner.running = true; }

    Text {
        id: label
        anchors.centerIn: parent
        text: "⏻"
        color: Theme.red
        font.family: Theme.fontFamily; font.pixelSize: Theme.iconSize
    }
    MouseArea { anchors.fill: parent; onClicked: pop.toggle() }

    Popup {
        id: pop; anchorItem: root
        Column {
            spacing: 2
            Repeater {
                model: [
                    { label: "󰌾  Lock",     cmd: ["swaylock"] },
                    { label: "󰍃  Logout",   cmd: ["loginctl", "terminate-session", ""] },
                    { label: "󰒲  Suspend",  cmd: ["systemctl", "suspend"] },
                    { label: "󰜉  Reboot",   cmd: ["systemctl", "reboot"] },
                    { label: "⏻  Power off", cmd: ["systemctl", "poweroff"] }
                ]
                Rectangle {
                    required property var modelData
                    width: 150; height: 26; radius: Theme.radius
                    color: hover.hovered ? Theme.bg : "transparent"
                    Text {
                        anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                        text: modelData.label; color: Theme.fg
                        font.family: Theme.fontFamily; font.pixelSize: Theme.fontSize
                    }
                    HoverHandler { id: hover }
                    MouseArea { anchors.fill: parent; onClicked: root.run(modelData.cmd) }
                }
            }
        }
    }
}
```
(Note: `loginctl terminate-session ""` ends the caller's own session; if the empty-arg form is rejected on the box, substitute `["loginctl","terminate-session","self"]` after confirming with `loginctl --help`.)

- [ ] **Step 2: Add `PowerMenu {}` to `rightRow`** as the LAST (rightmost) child, after Tray/Clock.

- [ ] **Step 3: Launch, screenshot**

Run: `run_bar` then `snap power`
Expected: a red `⏻` at the far right; clicking opens the menu with five rows, hover-highlighted. Do NOT click Suspend/Reboot/Power off during testing; verify Lock opens swaylock (then unlock).

- [ ] **Step 4: Commit**

```bash
git add contrib/quickshell/widgets/PowerMenu.qml contrib/quickshell/Bar.qml
git commit -m "contrib(quickshell): power menu (lock/logout/suspend/reboot/poweroff)"
```

---

### Task 11: Deploy — swap autostart from waybar, validate, document

**Files:**
- Modify: `~/.config/atlaswm/config.kdl` (autostart swap — NOT in repo)
- Modify: `contrib/quickshell/README.md` (document the full bar + run/deploy)

**Interfaces:** none (integration task).

- [ ] **Step 1: Update `README.md`** — replace the "Embedding in noctalia" section with a "Run as your bar" section:

```markdown
## Run as your bar (custom Quickshell bar)

This directory is a complete, standalone Quickshell bar for atlaswm (not a
noctalia add-on). Run it directly:

    qs -p /home/vincent.paredes/src/atlaswm/contrib/quickshell/shell.qml

Autostart it from `config.kdl` instead of waybar:

    // spawn-at-startup "waybar"
    spawn-at-startup "qs" "-p" "/home/vincent.paredes/src/atlaswm/contrib/quickshell/shell.qml"

Widgets: per-monitor plane indicator + submap (left); media, audio, brightness,
network, battery, clock (calendar popup), tray (primary monitor), power menu
(right). Theme tokens live in `Theme.qml` (Tokyo Night). Services: built-in
Pipewire/Mpris/UPower/SystemTray; `nmcli` (network) and `brightnessctl`
(brightness) via `services/`.
```

- [ ] **Step 2: Swap the autostart line in `config.kdl`**

Change line 33 area from:
```kdl
spawn-at-startup "waybar"
```
to (comment waybar, add qs):
```kdl
// spawn-at-startup "waybar"
spawn-at-startup "qs" "-p" "/home/vincent.paredes/src/atlaswm/contrib/quickshell/shell.qml"
```

- [ ] **Step 3: Kill waybar + launch the bar in-session, full-desktop screenshot**

```bash
export XDG_RUNTIME_DIR=/run/user/1001 WAYLAND_DISPLAY=wayland-1
pkill -f '\.nix-profile/bin/waybar' 2>/dev/null
run_bar
nix run nixpkgs#grim -- -o eDP-1 /tmp/qsbar-final.png
```
Expected: the Quickshell bar replaces waybar; full bar renders with all widgets; `/tmp/qsbar.log` clean.

- [ ] **Step 4: Daily-use validation gate**

Confirm across a real relogin (GDM → session) that the bar autostarts on every monitor, survives an atlaswm restart (AtlasIpc reconnect), and all interactions work. This is the acceptance gate — waybar stays installed until you're satisfied.

- [ ] **Step 5: Commit the repo changes**

```bash
git add contrib/quickshell/README.md
git commit -m "contrib(quickshell): document the custom bar + autostart swap"
```

---

## Self-Review

**Spec coverage:**
- Modular architecture / file layout → Tasks 1–10 create exactly the spec's tree. ✓
- Plane + submap (left) → Task 2. ✓
- Clock + calendar → Task 3. ✓ Battery → Task 4. ✓ Audio → Task 5. ✓ Brightness → Task 6. ✓ Network → Task 7. ✓ Media → Task 8. ✓ Tray (primary only) → Task 9. ✓ Power menu (swaylock/loginctl/systemctl) → Task 10. ✓
- Per-monitor via `Quickshell.screens` + `planeFor` → Task 1 (Variants) + Task 2 (planeFor). ✓
- Theme.qml Tokyo Night tokens → Task 1. ✓
- Deploy/rollback (comment waybar, keep as fallback) → Task 11. ✓
- Testing by launch + grim → every task's verify step. ✓
- Non-goals (focused-window title, notifications, ext-workspace-v1) → correctly absent. ✓

**Placeholder scan:** No TBD/TODO. Every code step has complete file content. API-verification notes point to the Quickshell reference where the installed fork is authoritative — these are review instructions, not missing code.

**Type consistency:** `Theme.*` token names identical across all widgets. `Popup { anchorItem; toggle() }` used consistently (Tasks 3–10). `Slider { value; moved(v) }` used identically in Tasks 5 & 6. `Brightness.{value,set()}` and `Net.{state,ssid,strength,networks,scan(),connect()}` match their singleton definitions where consumed. `AtlasIpc.{planes,planeFor,submap}` match the reused singleton.

**Ordering note:** right-group left→right final order is Media, Audio, Brightness, Network, Battery, Tray(eDP-1), Clock, PowerMenu — each task states its insertion point relative to existing children.
