pragma Singleton
pragma ComponentBehavior: Bound

import Quickshell
import Quickshell.Io
import QtQuick

// The tv-launcherd client (protocol v1, JSON lines). Data only. The last
// state stays while the daemon restarts, so the tiles never vanish.
Singleton {
    id: root

    property var sock: null
    readonly property bool connected: sock !== null && sock.connected
    property var state: null
    readonly property var apps: state?.apps ?? []
    readonly property string starting: state?.starting ?? ""
    readonly property var running: state?.running ?? []
    property var clock: null
    property var wallpaper: null
    // New QML waits here while an app is in front: a reload recreates the
    // window, which would take the focus from the app.
    property bool reloadPending: false
    // The screen in device pixels, as the shell sets it; sent on every connect.
    property size screen: Qt.size(0, 0)
    // The settings page's sections as the daemon last sent them, by name.
    property var pages: ({})
    // The screensaver is up, and the pictures it shows.
    property bool screensaver: false
    property var slides: []

    // A settings section arrived (after a request or by itself).
    signal page(var page)

    // Asks for a settings section; it arrives in `pages`.
    function settings(section: string): bool {
        return send({
            type: "settings",
            section: section
        });
    }

    // A choice on the settings page; `secret` (a Wi-Fi password) only goes
    // to the daemon.
    function setting(section, action, value, secret) {
        const message = {
            type: "setting",
            section: section,
            action: action,
            value: value === undefined ? null : value
        };
        if (secret)
            message.secret = secret;
        return send(message);
    }

    // Any key on the screensaver: gone at once, the daemon told.
    function endScreensaver(): void {
        screensaver = false;
        slides = [];
        send({
            type: "screensaver",
            active: false
        });
    }

    onScreenChanged: sendScreen()
    onConnectedChanged: sendScreen()

    function sendScreen(): void {
        if (screen.width > 0)
            send({
                type: "screen",
                width: Math.round(screen.width),
                height: Math.round(screen.height)
            });
    }

    // A launch failed (id may be empty) or could not be sent.
    signal problem(string message)
    // The remote's long press on the power key: open the power menu.
    signal powerMenu

    // "standby", "restart" or "shutdown"; false when not connected.
    function power(action: string): bool {
        return send({
            type: "power",
            action: action
        });
    }

    // What to do with an app: "launch", "close" or "restart". False when the
    // daemon is not connected (the caller tells the user).
    function request(type: string, id: string): bool {
        return send({
            type: type,
            id: id
        });
    }

    function launch(id: string): bool {
        return request("launch", id);
    }

    function send(message: var): bool {
        if (!connected)
            return false;
        sock.write(JSON.stringify(message) + "\n");
        sock.flush();
        return true;
    }

    function socketPath(): string {
        return Quickshell.env("TV_LAUNCHERD_SOCKET") || Quickshell.env("XDG_RUNTIME_DIR") + "/tv-launcherd.sock";
    }

    function handle(line: string): void {
        if (!line)
            return;
        let message;
        try {
            message = JSON.parse(line);
        } catch (e) {
            console.warn("tv-launcherd: bad json");
            return;
        }
        switch (message.type) {
        case "hello":
            if (message.version !== 1)
                console.warn("tv-launcherd: protocol " + message.version + ", expected 1");
            root.screensaver = false;
            break;
        case "state":
            root.state = message;
            break;
        case "clock":
            root.clock = message;
            break;
        case "wallpaper":
            root.wallpaper = message.wallpaper;
            break;
        case "reload":
            console.info("tv-launcherd: QML changed, reloading now or once the launcher is in front");
            root.reloadPending = true;
            break;
        case "power_menu":
            root.powerMenu();
            break;
        case "settings":
            {
                const pages = Object.assign({}, root.pages);
                pages[message.section] = message;
                root.pages = pages;
                root.page(message);
            }
            break;
        case "screensaver":
            root.slides = message.slides ?? [];
            root.screensaver = message.active;
            break;
        case "error":
            console.warn("tv-launcherd: " + message.message);
            root.problem(message.message);
            break;
        }
    }

    // A failed connect never resets a Socket, so every retry gets a fresh one.
    Instantiator {
        id: factory
        active: true
        model: 1

        delegate: Socket {
            path: root.socketPath()
            connected: true

            parser: SplitParser {
                onRead: data => root.handle(data)
            }
        }

        onObjectAdded: (index, object) => root.sock = object
        onObjectRemoved: (index, object) => {
            if (root.sock === object)
                root.sock = null;
        }
    }

    Timer {
        interval: 500
        repeat: true
        running: !root.connected
        onTriggered: {
            factory.active = false;
            factory.active = true;
        }
    }
}
