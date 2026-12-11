pragma ComponentBehavior: Bound

import QtQuick
import "../core"

// The settings page, full screen over the dimmed wallpaper. Home: a grid of
// big tiles, one per section, each with what it is at (as the daemon sends
// it); arrows move, OK opens a section, Back closes the page. A section: a
// big tile with its state on the left, its rows on the right (a label, a
// value, what OK offers; a switch; a ‹ stepper › that Left/Right change in
// place); Up/Down move, OK does the row's action, Back goes back to the
// tiles. Questions (keep this resolution? forget this network? restart?)
// come as a card in the middle; a Wi-Fi password is typed into a field of
// its own, so the system keyboard (and the phone) can fill it.
FocusScope {
    id: root

    property bool shown: false
    // "home" (the tiles) or "section" (its rows).
    property string view: "home"
    // The section (tile) with the focus.
    property int tile: 0
    property int row: -1
    // The row id with the focus, kept when the section is sent again.
    property string rowId: ""
    readonly property var sections: Theme.sections
    readonly property string name: sections[Math.min(tile, sections.length - 1)] ?? ""
    readonly property var page: Daemon.pages[name] ?? null
    readonly property var rows: page?.rows ?? []
    readonly property var titles: ({
            wifi: "Wi-Fi",
            audio: "Sound",
            display: "Display",
            standby: "Standby",
            screensaver: "Screensaver",
            about: "About"
        })
    readonly property var icons: ({
            wifi: "wifi",
            audio: "sound",
            display: "display",
            standby: "standby",
            screensaver: "screensaver",
            about: "about"
        })

    // The page is laid out on a 1280 × 720 grid, scaled to the screen.
    function u(value: real): real {
        return Theme.px(value * 1.5);
    }

    // Colours of the page (the tiles' material, the text on them).
    readonly property color surface: Qt.rgba(40 / 255, 46 / 255, 56 / 255, 0.85)
    readonly property color lit: Theme.alpha(Theme.colors.ring, Theme.opacity.ring)
    readonly property color ink: Theme.colors.background
    readonly property color inkSoft: Theme.alpha(Theme.colors.background, 0.7)
    readonly property color soft: "#a3adba"
    readonly property color dim: "#8a94a3"
    readonly property color faint: "#6f7886"
    readonly property color light: "#c9d2dc"
    readonly property color good: "#7fd1a0"
    readonly property color switchOn: "#6fbf8e"
    readonly property color card: "#1c2129"
    readonly property color button: Qt.rgba(54 / 255, 61 / 255, 72 / 255, 0.9)
    readonly property color track: "#2e3540"

    readonly property real side: u(96)
    readonly property real headerY: u(64)
    readonly property real listX: u(472)

    signal notice(string text)

    function open(): void {
        view = "home";
        tile = 0;
        row = -1;
        rowId = "";
        shown = true;
        focus = true;
        forceActiveFocus();
        refreshAll();
    }

    function close(): void {
        commitStep();
        dialog.hide();
        password.cancel();
        shown = false;
        focus = false;
    }

    function refreshAll(): void {
        for (const s of sections)
            Daemon.settings(s);
    }

    function refresh(entering: bool): void {
        if (!shown || name === "")
            return;
        if (entering && name === "wifi")
            Daemon.setting("wifi", "scan", null);
        else
            Daemon.settings(name);
    }

    // ---- the tiles

    function moveTile(dx: int, dy: int): void {
        const n = sections.length;
        if (dx !== 0) {
            const next = tile + dx;
            if (next >= 0 && next < n && Math.floor(next / 3) === Math.floor(tile / 3))
                tile = next;
        } else {
            let next = tile + 3 * dy;
            if (next >= n && Math.floor((n - 1) / 3) > Math.floor(tile / 3))
                next = n - 1;
            if (next >= 0 && next < n)
                tile = next;
        }
    }

    function enter(): void {
        if (name === "")
            return;
        view = "section";
        row = -1;
        rowId = "";
        pickRow();
        refresh(true);
    }

    function home(): void {
        commitStep();
        view = "home";
        row = -1;
        rowId = "";
        refreshAll();
    }

    // ---- the rows

    function focusable(r: var): bool {
        return (r?.kind ?? "row") !== "heading" && ((r?.actions?.length ?? 0) > 0 || !!r?.note);
    }

    // The next focusable row from `from` in direction `step`, or -1.
    function nextRow(from: int, step: int): int {
        for (let i = from + step; i >= 0 && i < rows.length; i += step) {
            if (focusable(rows[i]))
                return i;
        }
        return -1;
    }

    // The focus on a section's arrival: the one in use, else the first.
    function pickRow(): void {
        let at = rows.findIndex(r => r.current && focusable(r));
        if (at < 0)
            at = nextRow(-1, 1);
        row = at;
        rowId = at >= 0 ? rows[at].id : "";
    }

    function moveRow(step: int): void {
        const next = nextRow(row, step);
        if (next >= 0) {
            commitStep();
            row = next;
            rowId = rows[next].id;
        }
    }

    // The focused row in sight (the headings above the first one too).
    function scroll(): void {
        if (row < 0 || view !== "section")
            return;
        if (nextRow(row, -1) < 0)
            list.positionViewAtBeginning();
        else
            list.positionViewAtIndex(row, ListView.Contain);
    }

    onRowChanged: Qt.callLater(scroll)

    // A new version of the section: the focus stays on its row.
    onRowsChanged: {
        Qt.callLater(scroll);
        if (view !== "section")
            return;
        if (rowId === "") {
            pickRow();
            return;
        }
        let at = rows.findIndex(r => r.id === rowId);
        if (at < 0 || !focusable(rows[at]))
            at = nextRow(Math.min(row, rows.length) - 1, 1);
        if (at < 0)
            at = nextRow(rows.length, -1);
        row = at;
        rowId = at >= 0 ? rows[at].id : "";
    }

    // ---- a stepper's choice, shown at once and sent when the keys rest

    property string stepId: ""
    property int stepAt: -1
    property bool stepPending: false

    function stepIndex(r: var): int {
        if (stepId === r.id && stepAt >= 0)
            return stepAt;
        return Math.max(0, (r.actions ?? []).findIndex(a => a.current));
    }

    function stepLabel(r: var): string {
        if (stepId === r.id && stepAt >= 0)
            return r.actions[stepAt]?.label ?? r.value;
        return r.value;
    }

    function step(r: var, by: int): void {
        const count = r.actions?.length ?? 0;
        const at = stepIndex(r);
        const next = Math.max(0, Math.min(count - 1, at + by));
        if (next === at)
            return;
        stepId = r.id;
        stepAt = next;
        stepPending = true;
        stepTimer.restart();
    }

    function commitStep(): void {
        if (!stepPending)
            return;
        stepPending = false;
        stepTimer.stop();
        const r = rows.find(x => x.id === stepId);
        const action = r?.actions?.[stepAt];
        if (action && !action.current)
            send(action);
    }

    Timer {
        id: stepTimer

        interval: 700
        onTriggered: root.commitStep()
    }

    // ---- what OK does

    function activate(r: var): void {
        if (!r)
            return;
        if (r.kind === "stepper") {
            commitStep();
            return;
        }
        const actions = r.actions ?? [];
        if (actions.length === 0) {
            if (r.note)
                notice(r.note);
            return;
        }
        if (actions.length === 1) {
            confirmThen(r, actions[0]);
            return;
        }
        dialog.ask({
            title: r.label,
            subtitle: r.note ?? r.value ?? "",
            buttons: actions.map(a => ({
                        label: a.label,
                        run: () => root.confirmThen(r, a)
                    }))
        });
    }

    // An action that asks first (forget) gets a card of its own.
    function confirmThen(r: var, action: var): void {
        if (!action.confirm) {
            run(action);
            return;
        }
        dialog.ask({
            title: action.confirm,
            subtitle: action.action === "forget" ? "Its password is removed from this TV" : "",
            buttons: [
                {
                    label: action.label,
                    run: () => root.run(action)
                },
                {
                    label: "Cancel",
                    run: () => {}
                }
            ]
        });
    }

    function run(action: var): void {
        if (action.shell) {
            const power = action.shell.startsWith("power:") ? action.shell.slice(6) : "";
            if (power !== "")
                askPower(power);
            return;
        }
        if (action.password) {
            password.ask(action);
            return;
        }
        send(action, "");
    }

    // Restart… and Shut down… from About.
    function askPower(what: string): void {
        const restart = what === "restart";
        dialog.ask({
            title: restart ? "Restart the TV?" : "Shut down the TV?",
            subtitle: restart ? "Apps close, and the TV starts again" : "It stays off until it is switched on",
            buttons: [
                {
                    label: restart ? "Restart" : "Shut down",
                    run: () => {
                        if (!Daemon.power(what))
                            root.notice("Reconnecting to the launcher… try again in a moment");
                    }
                },
                {
                    label: "Cancel",
                    run: () => {}
                }
            ]
        });
    }

    function send(action: var, secret: string): void {
        if (!Daemon.setting(name, action.action, action.value ?? null, secret)) {
            notice("Reconnecting to the launcher… try again in a moment");
            return;
        }
        if (action.action === "connect")
            notice("Connecting to " + (action.value?.ssid ?? "") + "…");
    }

    function isOk(event: var): bool {
        return event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Select;
    }

    Keys.onPressed: event => {
        event.accepted = true;
        const back = event.key === Qt.Key_Escape || event.key === Qt.Key_Back;
        if (view === "home") {
            if (event.key === Qt.Key_Left)
                moveTile(-1, 0);
            else if (event.key === Qt.Key_Right)
                moveTile(1, 0);
            else if (event.key === Qt.Key_Up)
                moveTile(0, -1);
            else if (event.key === Qt.Key_Down)
                moveTile(0, 1);
            else if (isOk(event) && !event.isAutoRepeat)
                enter();
            else if (back)
                close();
            return;
        }
        const r = rows[row];
        if (event.key === Qt.Key_Up)
            moveRow(-1);
        else if (event.key === Qt.Key_Down)
            moveRow(1);
        else if ((event.key === Qt.Key_Left || event.key === Qt.Key_Right) && r?.kind === "stepper")
            step(r, event.key === Qt.Key_Left ? -1 : 1);
        else if (isOk(event) && !event.isAutoRepeat)
            activate(r);
        else if (back)
            home();
    }

    // While shown, the sections stay current (signal, uptime, outputs):
    // the open one every 5 s, all of them every 10 s on the tiles.
    Timer {
        property int ticks: 0

        interval: 5000
        repeat: true
        running: root.shown && !dialog.shown && !password.shown
        onTriggered: {
            ticks += 1;
            if (root.view === "section")
                root.refresh(false);
            else if (ticks % 2 === 0)
                root.refreshAll();
        }
    }

    Connections {
        target: Daemon

        function onPage(page: var): void {
            if (!root.shown)
                return;
            if (page.notice)
                root.notice(page.notice);
            if (page.section !== root.name || root.view !== "section")
                return;
            if (!root.stepPending) {
                root.stepId = "";
                root.stepAt = -1;
            }
            if (page.prompt)
                dialog.prompt(page.prompt);
            else if (dialog.shown && dialog.tag === "prompt")
                dialog.hide();
        }
    }

    opacity: shown ? 1 : 0
    visible: opacity > 0

    Behavior on opacity {
        NumberAnimation {
            duration: Theme.motion.fade
        }
    }

    // The wallpaper behind, dimmed.
    Rectangle {
        anchors.fill: parent
        color: Qt.rgba(6 / 255, 8 / 255, 12 / 255, 0.55)
    }

    component Label: Text {
        font.family: Theme.font
        color: Theme.colors.text
        elide: Text.ElideRight
    }

    // ---- the header: Settings (› Section) and the clock

    Item {
        id: header

        x: root.side
        y: root.headerY
        width: root.width - 2 * root.side
        height: root.u(48)

        Label {
            anchors.bottom: parent.bottom
            visible: root.view === "home"
            text: "Settings"
            font.pixelSize: root.u(40)
            font.weight: Font.DemiBold
        }

        Row {
            anchors.verticalCenter: parent.verticalCenter
            visible: root.view === "section"
            spacing: root.u(16)

            Label {
                anchors.verticalCenter: parent.verticalCenter
                text: "Settings"
                color: root.dim
                font.pixelSize: root.u(18)
            }

            Icon {
                anchors.verticalCenter: parent.verticalCenter
                width: root.u(18)
                name: "right"
                color: root.dim
                stroke: 2
            }

            Label {
                anchors.verticalCenter: parent.verticalCenter
                text: root.titles[root.name] ?? root.name
                font.pixelSize: root.u(40)
                font.weight: Font.DemiBold
            }
        }

        Label {
            anchors.right: parent.right
            anchors.bottom: root.view === "home" ? parent.bottom : undefined
            anchors.verticalCenter: root.view === "home" ? undefined : parent.verticalCenter
            anchors.bottomMargin: root.u(4)
            text: Daemon.clock?.time ?? ""
            color: root.light
            font.pixelSize: root.u(24)
            font.weight: Font.Medium
            font.features: {
                "tnum": 1
            }
        }
    }

    // ---- home: the tiles

    component Tile: Item {
        id: tileItem

        property string section: ""
        property bool focused: false
        readonly property var status: Daemon.pages[section]?.status ?? null

        height: root.u(200)
        z: focused ? 1 : 0
        scale: focused ? 1.04 : 1

        Behavior on scale {
            NumberAnimation {
                duration: Theme.motion.focus
                easing.type: Easing.OutCubic
            }
        }

        Shadow {
            anchors.fill: parent
            radius: root.u(22)
            color: Theme.colors.shadow
            strength: 0.5
            blur: root.u(40)
            offsetY: root.u(18)
            visible: Theme.shadows && tileItem.focused
        }

        Rectangle {
            anchors.fill: parent
            radius: root.u(22)
            color: tileItem.focused ? root.lit : root.surface
        }

        Icon {
            x: root.u(28)
            y: root.u(28)
            width: root.u(40)
            name: root.icons[tileItem.section] ?? ""
            color: tileItem.focused ? root.ink : Theme.colors.text
            stroke: 1.7
        }

        Column {
            x: root.u(28)
            width: parent.width - 2 * x
            anchors.bottom: parent.bottom
            anchors.bottomMargin: root.u(28)
            spacing: root.u(4)

            Label {
                width: parent.width
                text: root.titles[tileItem.section] ?? tileItem.section
                color: tileItem.focused ? root.ink : Theme.colors.text
                font.pixelSize: root.u(24)
                font.weight: Font.DemiBold
            }

            Label {
                width: parent.width
                text: tileItem.status?.summary ?? "…"
                color: tileItem.focused ? root.inkSoft : root.soft
                font.pixelSize: root.u(16)
            }
        }
    }

    Grid {
        id: grid

        readonly property real cell: (root.width - 2 * root.side - 2 * spacing) / 3

        visible: root.view === "home"
        x: root.side
        y: root.u(176)
        columns: 3
        spacing: root.u(28)

        Repeater {
            model: root.sections

            Tile {
                required property string modelData
                required property int index

                width: grid.cell
                section: modelData
                focused: index === root.tile
            }
        }
    }

    // ---- a section: its state on the left, its rows on the right

    Item {
        id: statusTile

        readonly property var status: root.page?.status ?? null
        readonly property bool preview: root.name === "screensaver"

        visible: root.view === "section"
        x: root.side
        y: root.u(168)
        width: root.u(344)
        height: root.u(200)

        Rectangle {
            anchors.fill: parent
            radius: root.u(22)
            color: root.surface
            visible: !statusTile.preview
        }

        Icon {
            x: root.u(28)
            y: root.u(28)
            width: root.u(40)
            visible: !statusTile.preview
            name: root.icons[root.name] ?? ""
            color: statusTile.status?.good ? root.good : Theme.colors.text
            stroke: 1.7
        }

        Column {
            x: root.u(28)
            width: parent.width - 2 * x
            anchors.bottom: parent.bottom
            anchors.bottomMargin: root.u(28)
            spacing: root.u(4)
            visible: !statusTile.preview

            Label {
                width: parent.width
                visible: text !== ""
                text: statusTile.status?.label ?? ""
                color: statusTile.status?.good ? root.good : root.dim
                font.pixelSize: root.u(14)
                font.weight: Font.Medium
                font.letterSpacing: root.u(14) * 0.04
            }

            Label {
                width: parent.width
                text: statusTile.status?.title ?? "…"
                font.pixelSize: root.u(24)
                font.weight: Font.DemiBold
            }

            Label {
                width: parent.width
                visible: text !== ""
                text: statusTile.status?.detail ?? ""
                color: root.soft
                font.pixelSize: root.u(16)
            }
        }

        // The screensaver's: the wallpaper and the clock, as it will look.
        Item {
            anchors.fill: parent
            visible: statusTile.preview
            clip: true

            Rectangle {
                anchors.fill: parent
                color: Theme.colors.backdrop
            }

            Image {
                anchors.fill: parent
                fillMode: Image.PreserveAspectCrop
                sourceSize: Qt.size(Math.ceil(width), Math.ceil(height))
                asynchronous: true
                cache: false
                source: statusTile.preview && root.shown && (Daemon.wallpaper?.path ?? "") !== "" ? "file://" + Daemon.wallpaper.path.split("/").map(encodeURIComponent).join("/") : ""
            }

            Rectangle {
                anchors.fill: parent
                gradient: Gradient {
                    GradientStop {
                        position: 0.3
                        color: Qt.rgba(0, 0, 0, 0)
                    }
                    GradientStop {
                        position: 1
                        color: Qt.rgba(0, 0, 0, 0.6)
                    }
                }
            }

            Column {
                x: root.u(24)
                width: parent.width - 2 * x
                anchors.bottom: parent.bottom
                anchors.bottomMargin: root.u(24)
                spacing: root.u(6)

                Label {
                    text: Daemon.clock?.time ?? ""
                    font.pixelSize: root.u(40)
                    font.weight: Font.DemiBold
                    font.features: {
                        "tnum": 1
                    }
                }

                Label {
                    width: parent.width
                    text: "Preview · " + (statusTile.status?.detail ?? "")
                    color: "#dfe6e2"
                    font.pixelSize: root.u(14)
                }
            }
        }
    }

    ListView {
        id: list

        // Room for the focused row's shadow (sideways and below).
        readonly property real pad: root.u(24)

        visible: root.view === "section"
        x: root.listX - pad
        y: root.u(168)
        width: root.width - root.listX - root.side + 2 * pad
        // Room for the hint line, there or not.
        height: root.height - root.u(48) - root.u(24) - root.u(16) - y
        bottomMargin: pad
        spacing: 0
        interactive: false
        clip: true
        model: root.view === "section" ? root.rows : []

        delegate: Item {
            id: entry

            required property var modelData
            required property int index
            readonly property string kind: modelData.kind ?? "row"
            readonly property bool heading: kind === "heading"
            readonly property bool info: !heading && !root.focusable(modelData)
            readonly property bool focused: index === root.row
            readonly property color ink: focused ? root.ink : (info ? root.light : Theme.colors.text)
            readonly property color inkSoft: focused ? root.inkSoft : root.soft
            // Information lines (About) stand together, a plain list.
            readonly property var next: root.rows[index + 1]
            readonly property bool infoNext: info && next !== undefined && (next.kind ?? "row") !== "heading" && !root.focusable(next)
            readonly property real body: heading ? root.u(28) : (info ? root.u(44) : root.u(72))
            // Wholly in sight: the software renderer does not clip shapes.
            readonly property bool whole: y >= list.contentY - 1 && y + body <= list.contentY + list.height + 1

            width: list.width
            height: body + (infoNext ? 0 : root.u(12))

            Label {
                x: list.pad + root.u(4)
                y: entry.body - height - root.u(4)
                width: parent.width - 2 * x
                visible: entry.heading
                text: entry.modelData.label
                color: root.dim
                font.pixelSize: root.u(16)
                font.weight: Font.Medium
            }

            Item {
                x: list.pad
                width: parent.width - 2 * list.pad
                height: entry.body
                visible: !entry.heading

                Shadow {
                    anchors.fill: parent
                    radius: root.u(18)
                    color: Theme.colors.shadow
                    strength: 0.45
                    blur: root.u(28)
                    offsetY: root.u(12)
                    visible: Theme.shadows && entry.focused
                }

                Rectangle {
                    anchors.fill: parent
                    radius: root.u(18)
                    visible: !entry.info
                    color: entry.focused ? root.lit : root.surface
                }

                Icon {
                    id: lead

                    x: root.u(24)
                    anchors.verticalCenter: parent.verticalCenter
                    width: root.u(26)
                    visible: entry.modelData.icon !== undefined && entry.whole
                    name: entry.modelData.icon ?? ""
                    color: entry.ink
                }

                Label {
                    id: rowLabel

                    x: lead.visible ? lead.x + lead.width + root.u(18) : root.u(24)
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.max(0, accessories.x - root.u(18) - x)
                    text: entry.modelData.label
                    color: entry.ink
                    font.pixelSize: entry.info ? root.u(19) : root.u(21)
                    font.weight: entry.focused ? Font.DemiBold : Font.Medium
                }

                Row {
                    id: accessories

                    anchors.right: parent.right
                    anchors.rightMargin: root.u(24)
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: root.u(18)

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.min(implicitWidth, root.u(320))
                        visible: text !== "" && entry.kind !== "toggle" && entry.kind !== "stepper"
                        text: entry.modelData.value ?? ""
                        color: entry.inkSoft
                        font.pixelSize: root.u(16)
                    }

                    Icon {
                        anchors.verticalCenter: parent.verticalCenter
                        width: root.u(entry.modelData.trail === "play" ? 22 : 20)
                        visible: (entry.modelData.trail ?? "") !== "" && entry.whole
                        name: entry.modelData.trail ?? ""
                        color: entry.focused ? root.ink : (entry.modelData.trail === "play" ? root.light : root.soft)
                        stroke: 2
                    }

                    Icon {
                        anchors.verticalCenter: parent.verticalCenter
                        width: root.u(22)
                        visible: (entry.modelData.current ?? false) && entry.whole
                        name: "check"
                        color: entry.focused ? root.ink : root.good
                        stroke: 2.2
                    }

                    // A switch.
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: entry.kind === "toggle"
                        width: root.u(56)
                        height: root.u(32)
                        radius: height / 2
                        color: entry.modelData.on ? root.switchOn : (entry.focused ? Theme.alpha(root.ink, 0.25) : Qt.rgba(1, 1, 1, 0.18))

                        Rectangle {
                            x: entry.modelData.on ? parent.width - width - root.u(4) : root.u(4)
                            anchors.verticalCenter: parent.verticalCenter
                            width: root.u(24)
                            height: width
                            radius: width / 2
                            color: "#ffffff"
                        }
                    }

                    // ‹ value ›
                    Row {
                        id: stepper

                        readonly property int at: entry.kind === "stepper" ? root.stepIndex(entry.modelData) : 0
                        readonly property int count: entry.modelData.actions?.length ?? 0

                        anchors.verticalCenter: parent.verticalCenter
                        visible: entry.kind === "stepper" && entry.whole
                        spacing: root.u(18)

                        Icon {
                            anchors.verticalCenter: parent.verticalCenter
                            width: root.u(20)
                            name: "left"
                            color: entry.ink
                            opacity: stepper.at > 0 ? 1 : 0.3
                            stroke: 2.2
                        }

                        Label {
                            anchors.verticalCenter: parent.verticalCenter
                            width: Math.max(implicitWidth, root.u(80))
                            horizontalAlignment: Text.AlignHCenter
                            text: entry.kind === "stepper" ? root.stepLabel(entry.modelData) : ""
                            color: entry.ink
                            font.pixelSize: root.u(20)
                            font.weight: Font.DemiBold
                        }

                        Icon {
                            anchors.verticalCenter: parent.verticalCenter
                            width: root.u(20)
                            name: "right"
                            color: entry.ink
                            opacity: stepper.at < stepper.count - 1 ? 1 : 0.3
                            stroke: 2.2
                        }
                    }
                }
            }
        }
    }

    Label {
        x: root.listX
        y: root.u(168)
        visible: root.view === "section" && root.page === null
        text: "Loading…"
        color: root.soft
        font.pixelSize: root.u(21)
    }

    Label {
        id: hint

        x: root.side
        width: root.width - 2 * root.side
        y: root.height - root.u(48) - height
        visible: root.view === "section"
        text: root.page?.hint ?? ""
        color: root.faint
        font.pixelSize: root.u(15)
    }

    // ---- a question in the middle: a title, a line, maybe a countdown,
    // buttons side by side. Left/Right move, OK chooses, Back cancels.
    FocusScope {
        id: dialog

        property bool shown: false
        // "prompt" for the daemon's question (keep this resolution?).
        property string tag: ""
        property string title: ""
        property string subtitle: ""
        property var buttons: []
        property int current: 0
        // A countdown: seconds left of `total`, or -1.
        property int remaining: -1
        property int total: 0
        property var back: null

        function ask(spec: var): void {
            tag = spec.tag ?? "";
            title = spec.title ?? "";
            subtitle = spec.subtitle ?? "";
            buttons = spec.buttons ?? [];
            current = 0;
            remaining = spec.seconds ?? -1;
            total = Math.max(1, spec.seconds ?? 1);
            back = spec.back ?? null;
            shown = true;
            forceActiveFocus();
        }

        // The daemon's question, again with each version of the section:
        // the countdown follows it, the focus stays.
        function prompt(question: var): void {
            if (shown && tag === "prompt") {
                title = question.title;
                remaining = question.seconds;
                return;
            }
            const send = a => () => root.send(a, "");
            const revert = question.actions.find(a => a.action === "revert");
            ask({
                tag: "prompt",
                title: question.title,
                seconds: question.seconds,
                buttons: question.actions.map(a => ({
                            label: a.label,
                            run: send(a)
                        })),
                back: revert ? send(revert) : null
            });
        }

        function hide(): void {
            if (!shown)
                return;
            shown = false;
            tag = "";
            // Else the page's focus would come straight back here.
            focus = false;
            if (root.shown && !password.shown)
                root.forceActiveFocus();
        }

        anchors.fill: parent
        visible: shown

        Keys.onPressed: event => {
            event.accepted = true;
            if (event.key === Qt.Key_Left)
                current = Math.max(0, current - 1);
            else if (event.key === Qt.Key_Right)
                current = Math.min(buttons.length - 1, current + 1);
            else if (event.key === Qt.Key_Escape || event.key === Qt.Key_Back) {
                const back = dialog.back;
                hide();
                if (back)
                    back();
            } else if (root.isOk(event) && !event.isAutoRepeat) {
                const chosen = buttons[current];
                hide();
                if (chosen)
                    chosen.run();
            }
        }

        Timer {
            interval: 1000
            repeat: true
            running: dialog.shown && dialog.remaining > 0
            onTriggered: dialog.remaining -= 1
        }

        Rectangle {
            anchors.fill: parent
            color: Qt.rgba(4 / 255, 6 / 255, 9 / 255, 0.55)
        }

        Item {
            id: box

            width: root.u(500)
            height: content.height + 2 * root.u(36)
            anchors.centerIn: parent

            Shadow {
                anchors.fill: parent
                radius: root.u(26)
                color: Theme.colors.shadow
                strength: 0.6
                blur: root.u(60)
                offsetY: root.u(30)
                visible: Theme.shadows
            }

            Rectangle {
                anchors.fill: parent
                radius: root.u(26)
                color: root.card
            }

            Column {
                id: content

                x: root.u(36)
                y: root.u(36)
                width: parent.width - 2 * x
                spacing: root.u(24)

                Column {
                    width: parent.width
                    spacing: root.u(8)

                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: dialog.title
                        color: Theme.colors.text
                        font.family: Theme.font
                        font.pixelSize: root.u(28)
                        font.weight: Font.DemiBold
                    }

                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        visible: text !== ""
                        text: dialog.remaining >= 0 ? "Going back in " + dialog.remaining + (dialog.remaining === 1 ? " second" : " seconds") : dialog.subtitle
                        color: root.soft
                        font.family: Theme.font
                        font.pixelSize: root.u(17)
                    }
                }

                Rectangle {
                    width: parent.width
                    height: root.u(6)
                    radius: height / 2
                    visible: dialog.remaining >= 0
                    color: root.track

                    Rectangle {
                        width: parent.width * Math.max(0, Math.min(1, dialog.remaining / dialog.total))
                        height: parent.height
                        radius: height / 2
                        color: root.light
                    }
                }

                Row {
                    id: buttonRow

                    readonly property int count: Math.max(1, dialog.buttons.length)

                    width: parent.width
                    spacing: root.u(14)

                    Repeater {
                        model: dialog.buttons

                        Rectangle {
                            id: button

                            required property var modelData
                            required property int index
                            readonly property bool focused: index === dialog.current

                            width: (buttonRow.width - (buttonRow.count - 1) * buttonRow.spacing) / buttonRow.count
                            height: root.u(64)
                            radius: root.u(16)
                            color: focused ? root.lit : root.button

                            Label {
                                anchors.centerIn: parent
                                width: Math.min(implicitWidth, parent.width - root.u(16))
                                text: button.modelData.label
                                color: button.focused ? root.ink : Theme.colors.text
                                font.pixelSize: root.u(20)
                                font.weight: button.focused ? Font.DemiBold : Font.Medium
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- a Wi-Fi password: a field of its own, filled with the system
    // keyboard (or from a phone); Done connects, Back (twice: first the
    // keyboard) cancels. The text is cleared as soon as it is sent.
    FocusScope {
        id: password

        property var action: null
        property bool shown: false

        function ask(action: var): void {
            password.action = action;
            field.text = "";
            shown = true;
            focus = true;
            field.forceActiveFocus();
        }

        function cancel(): void {
            field.text = "";
            shown = false;
            focus = false;
            action = null;
        }

        function submit(): void {
            if (field.text.length === 0)
                return;
            const secret = field.text;
            const chosen = action;
            cancel();
            root.forceActiveFocus();
            root.send(chosen, secret);
        }

        // Keys the field leaves alone stop here (not on the rows behind).
        Keys.onPressed: event => {
            event.accepted = true;
            if (event.key === Qt.Key_Escape || event.key === Qt.Key_Back) {
                password.cancel();
                root.forceActiveFocus();
            }
        }

        anchors.fill: parent
        visible: shown

        Rectangle {
            anchors.fill: parent
            color: Qt.rgba(4 / 255, 6 / 255, 9 / 255, 0.55)
        }

        Item {
            width: root.u(620)
            height: column.height + 2 * root.u(36)
            anchors.horizontalCenter: parent.horizontalCenter
            y: root.u(96)

            Shadow {
                anchors.fill: parent
                radius: root.u(26)
                color: Theme.colors.shadow
                strength: 0.6
                blur: root.u(60)
                offsetY: root.u(30)
                visible: Theme.shadows
            }

            Rectangle {
                anchors.fill: parent
                radius: root.u(26)
                color: root.card
            }

            Column {
                id: column

                x: root.u(36)
                y: root.u(36)
                width: parent.width - 2 * x
                spacing: root.u(20)

                Label {
                    width: parent.width
                    text: "Password for " + (password.action?.value?.ssid ?? "")
                    font.pixelSize: root.u(28)
                    font.weight: Font.DemiBold
                }

                Rectangle {
                    width: parent.width
                    height: root.u(64)
                    radius: root.u(16)
                    color: Qt.rgba(1, 1, 1, 0.06)
                    border.width: root.u(2)
                    border.color: field.activeFocus ? root.lit : Qt.rgba(1, 1, 1, 0.16)

                    TextInput {
                        id: field

                        anchors.fill: parent
                        anchors.leftMargin: root.u(24)
                        anchors.rightMargin: root.u(24)
                        verticalAlignment: TextInput.AlignVCenter
                        echoMode: TextInput.Password
                        passwordCharacter: "•"
                        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhHiddenText
                        clip: true
                        color: Theme.colors.text
                        font.family: Theme.font
                        font.pixelSize: root.u(21)
                        onAccepted: password.submit()
                        // Qt keeps text input on when the focus leaves for an
                        // item without text; tell the input method.
                        onActiveFocusChanged: Qt.callLater(() => Qt.inputMethod.update(Qt.ImQueryInput))
                    }
                }

                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    text: "Type it with the on-screen keyboard or from your phone (the QR code); Done connects, Back cancels."
                    color: root.soft
                    font.family: Theme.font
                    font.pixelSize: root.u(17)
                }
            }
        }
    }
}
