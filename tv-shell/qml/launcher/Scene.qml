pragma ComponentBehavior: Bound

import QtQuick
import "../core"

// The home screen: the wallpaper, the clock, and one compact row of tiles
// at the bottom left with the focused app's name under its tile. Left/Right
// move, OK (Return) asks the daemon to open the app when it is let go;
// holding it opens the tile's menu instead.
FocusScope {
    id: root

    readonly property var apps: Daemon.apps
    property int current: 0
    readonly property var focusedApp: apps.length > 0 ? apps[Math.min(current, apps.length - 1)] : null
    readonly property bool starting: focusedApp !== null && focusedApp.id === Daemon.starting
    readonly property real inset: Theme.px(Theme.layout.inset)
    readonly property real cardWidth: Theme.px(Theme.layout.card.width)
    readonly property real step: cardWidth + Theme.px(Theme.layout.card.spacing)
    readonly property bool active: Window.active
    // Up from the tiles: the power button next to the clock has the focus
    // (or the gear, one step further from the clock).
    property bool onPower: false
    property bool onGear: false
    readonly property bool onTop: onPower || onGear
    property bool powerPressed: false
    // The power menu was asked for while the launcher was not in front yet.
    property bool powerPending: false
    // The screensaver took the keyboard; nothing is reset when it goes.
    property bool saverAway: false
    // The home screen's own items, faded out under the settings page.
    readonly property real home: 1 - settings.opacity
    // Towards the gear: away from the clock.
    readonly property int outward: clock.alignRight ? Qt.Key_Left : Qt.Key_Right

    onAppsChanged: current = Math.max(0, Math.min(current, apps.length - 1))
    onActiveChanged: {
        if (!active && Daemon.screensaver) {
            saverAway = true;
            return;
        }
        if (active && saverAway) {
            saverAway = false;
            return;
        }
        hold.stop();
        menu.hide();
        powerMenu.hide();
        settings.close();
        onPower = false;
        onGear = false;
        powerPressed = false;
        if (active) {
            current = 0;
            if (powerPending)
                openPower();
        }
    }

    function move(step: int): void {
        hold.stop();
        current = Math.max(0, Math.min(current + step, apps.length - 1));
    }

    // The power menu, on its first row or on `row` (Restart from the
    // settings page's About).
    function openPower(row) {
        powerPending = false;
        if (!Theme.power)
            return;
        hold.stop();
        menu.hide();
        settings.close();
        onGear = false;
        onPower = true;
        powerMenu.show(row);
    }

    // The x of the `index`th round button from the clock outward.
    function slot(index: int): real {
        const size = Theme.px(Theme.size.clock);
        const gap = Theme.px(Theme.layout.menu.gap);
        if (clock.alignRight) {
            const edge = clock.visible ? clock.x - gap : root.width - root.inset;
            return edge - size - index * (size + gap);
        }
        const edge = clock.visible ? clock.x + clock.width + gap : root.inset;
        return edge + index * (size + gap);
    }

    function openSettings(): void {
        hold.stop();
        menu.hide();
        powerMenu.hide();
        settings.open();
    }

    function power(action: string): void {
        if (!Daemon.power(action))
            toast.show("Reconnecting to the launcher… try again in a moment");
    }

    function request(type: string, app: var): void {
        if (app === null || (type === "launch" && app.id === Daemon.starting))
            return;
        if (!Daemon.request(type, app.id))
            toast.show("Reconnecting to the launcher… try again in a moment");
    }

    function isOk(key: int): bool {
        return key === Qt.Key_Return || key === Qt.Key_Enter || key === Qt.Key_Select;
    }

    // A held key repeats as press/release pairs marked auto-repeat; only the
    // first press and the last release count.
    // On the buttons by the clock only OK (opens the menu or the settings
    // when let go), Left/Right (between them) and Down (back to the tiles)
    // do something.
    Keys.onPressed: event => {
        if (onTop) {
            if (isOk(event.key) && !event.isAutoRepeat)
                powerPressed = true;
            if (event.key === Qt.Key_Down) {
                onPower = false;
                onGear = false;
            } else if (event.key === outward && onPower && Theme.settings) {
                onPower = false;
                onGear = true;
                powerPressed = false;
            } else if ((event.key === Qt.Key_Left || event.key === Qt.Key_Right) && event.key !== outward && onGear && Theme.power) {
                onGear = false;
                onPower = true;
                powerPressed = false;
            } else if (!(isOk(event.key) || event.key === Qt.Key_Left || event.key === Qt.Key_Right || event.key === Qt.Key_Up))
                return;
            event.accepted = true;
            return;
        }
        if (event.key === Qt.Key_Left)
            move(-1);
        else if (event.key === Qt.Key_Right)
            move(1);
        else if (event.key === Qt.Key_Up && (Theme.power || Theme.settings)) {
            hold.stop();
            if (Theme.power)
                onPower = true;
            else
                onGear = true;
        } else if (isOk(event.key)) {
            if (!event.isAutoRepeat && focusedApp !== null)
                hold.restart();
        } else
            return;
        event.accepted = true;
    }

    Keys.onReleased: event => {
        if (!isOk(event.key) || event.isAutoRepeat)
            return;
        event.accepted = true;
        // Only an OK pressed here: the release of the OK that chose in a
        // menu comes here too.
        if (onPower && powerPressed) {
            powerPressed = false;
            openPower();
        } else if (onGear && powerPressed) {
            powerPressed = false;
            openSettings();
        } else if (hold.running) {
            hold.stop();
            request("launch", focusedApp);
        }
    }

    Timer {
        id: hold

        interval: Theme.motion.longPress
        onTriggered: {
            menu.app = root.focusedApp;
            menu.show();
        }
    }

    Connections {
        target: Daemon

        function onProblem(message: string): void {
            toast.show(message);
        }

        function onPowerMenu(): void {
            if (root.active)
                root.openPower();
            else
                root.powerPending = true;
        }
    }

    Backdrop {
        anchors.fill: parent
        apps: root.apps
        focused: root.focusedApp?.id ?? ""
    }

    Clock {
        id: clock

        opacity: root.home
        visible: Theme.clockConfig?.enable ?? false
        alignRight: Theme.layout.clock.position === "top-right"
        x: alignRight ? root.width - root.inset - width : root.inset
        y: Theme.px(Theme.layout.top)
    }

    // Beside the clock, on the side towards the middle of the screen.
    PowerButton {
        id: powerButton

        readonly property real gap: Theme.px(Theme.layout.menu.gap)

        visible: Theme.power
        opacity: root.home
        focused: root.onPower
        width: Theme.px(Theme.size.clock)
        height: width
        x: root.slot(0)
        y: clock.y + (clock.visible ? (clock.lineHeight - height) / 2 : 0)
    }

    // Next to the power button, further from the clock.
    GearButton {
        id: gearButton

        visible: Theme.settings
        opacity: root.home
        focused: root.onGear
        width: powerButton.width
        height: width
        x: root.slot(Theme.power ? 1 : 0)
        y: powerButton.y
    }

    Item {
        id: row

        opacity: root.home
        height: Theme.px(Theme.layout.card.height)
        anchors {
            left: parent.left
            right: parent.right
            bottom: parent.bottom
            leftMargin: root.inset
            rightMargin: root.inset
            bottomMargin: Theme.px(Theme.layout.bottom)
        }

        Row {
            id: cards

            x: -Math.max(0, (root.current + 1) * root.step - Theme.px(Theme.layout.card.spacing) - row.width)
            spacing: Theme.px(Theme.layout.card.spacing)

            Behavior on x {
                NumberAnimation {
                    duration: Theme.motion.focus
                    easing.type: Easing.OutCubic
                }
            }

            Repeater {
                model: root.apps

                Card {
                    required property var modelData
                    required property int index

                    app: modelData
                    focused: index === root.current && !root.onTop
                    starting: modelData.id === Daemon.starting
                    running: Daemon.running.includes(modelData.id)
                }
            }
        }
    }

    ShadowText {
        id: label

        readonly property real center: row.x + cards.x + root.current * root.step + root.cardWidth / 2

        visible: root.focusedApp !== null
        opacity: root.home
        x: Math.max(root.inset, center - width / 2)
        anchors {
            top: row.bottom
            topMargin: Theme.px(Theme.layout.label.gap)
        }
        text: root.starting ? "Starting " + root.focusedApp.name + "…" : (root.focusedApp?.name ?? "")
        color: Theme.alpha(Theme.colors.text, Theme.opacity.label)
        font.pixelSize: Theme.px(Theme.size.label)
        font.weight: Font.DemiBold

        Behavior on x {
            NumberAnimation {
                duration: Theme.motion.focus
                easing.type: Easing.OutCubic
            }
        }
    }

    Column {
        x: root.inset
        anchors.bottom: row.bottom
        visible: root.apps.length === 0
        opacity: root.home
        spacing: Theme.px(Theme.layout.label.gap)

        ShadowText {
            text: "No apps"
            color: Theme.colors.text
            font.pixelSize: Theme.px(Theme.size.clock)
            font.weight: Font.Bold
        }

        ShadowText {
            text: "Add apps to tv.apps in the NixOS configuration"
            color: Theme.alpha(Theme.colors.text, Theme.opacity.label)
            font.pixelSize: Theme.px(Theme.size.label)
        }
    }

    ShadowText {
        anchors {
            right: parent.right
            rightMargin: root.inset
            bottom: parent.bottom
            bottomMargin: Theme.px(Theme.layout.attribution.bottom)
        }
        visible: text !== ""
        opacity: root.home
        text: Daemon.wallpaper?.attribution ?? ""
        color: Theme.alpha(Theme.colors.text, Theme.opacity.attribution)
        font.pixelSize: Theme.px(Theme.size.attribution)
        font.weight: Font.Medium
    }

    // A tile's app: Open, and for an app alive in the background Close and
    // Restart.
    Menu {
        id: menu

        property var app: null
        readonly property real lift: (Theme.theme.focus.scale - 1) / 2
        readonly property bool running: app !== null && Daemon.running.includes(app.id)

        title: app?.name ?? ""
        actions: running ? [
            {
                type: "launch",
                label: "Open"
            },
            {
                type: "close",
                label: "Close"
            },
            {
                type: "restart",
                label: "Restart"
            }
        ] : [
            {
                type: "launch",
                label: "Open"
            }
        ]
        x: Math.max(root.inset, Math.min(label.center - width / 2, root.width - root.inset - width))
        y: row.y - lift * row.height - Theme.px(Theme.layout.menu.gap) - height
        onChosen: type => root.request(type, menu.app)
    }

    // Under the power button. Restart and Shut down take a second OK.
    Menu {
        id: powerMenu

        title: "Power"
        actions: [
            {
                type: "standby",
                label: "Standby"
            },
            {
                type: "restart",
                label: "Restart",
                confirm: "Really restart?"
            },
            {
                type: "shutdown",
                label: "Shut down",
                confirm: "Really shut down?"
            },
            {
                type: "cancel",
                label: "Cancel"
            }
        ]
        x: Math.max(root.inset, Math.min(powerButton.x + (clock.alignRight ? powerButton.width - width : 0), root.width - root.inset - width))
        y: powerButton.y + powerButton.height + Theme.px(Theme.layout.menu.gap)
        onChosen: type => {
            if (type !== "cancel")
                root.power(type);
        }
    }

    // The gear's page, over everything but the toast (the home screen's
    // clock, buttons and tiles fade out under it). Back on its tiles gives
    // the focus back to the gear.
    Settings {
        id: settings

        anchors.fill: parent
        onNotice: text => toast.show(text)
        onShownChanged: if (!shown && !powerMenu.shown) {
            root.onPower = false;
            root.onGear = Theme.settings;
        }
    }

    Toast {
        id: toast

        anchors {
            horizontalCenter: parent.horizontalCenter
            top: parent.top
            topMargin: Theme.px(Theme.layout.top)
        }
    }
}
