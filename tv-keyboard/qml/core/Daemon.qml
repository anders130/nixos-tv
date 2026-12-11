pragma Singleton
pragma ComponentBehavior: Bound

import Quickshell
import Quickshell.Io
import QtQuick

// The tv-keyboardd client (protocol v1, JSON lines). Data only.
Singleton {
    id: root

    property var sock: null
    readonly property bool connected: sock !== null && sock.connected
    property var state: null
    property var look: null
    readonly property bool visible: connected && (state?.visible ?? false)
    // The shell can draw the keyboard (it has the theme). The daemon only
    // takes the remote's keys while a ready shell is connected.
    property bool drawing: false

    onDrawingChanged: announce()
    onConnectedChanged: announce()

    function announce(): void {
        if (!connected)
            return;
        sock.write(JSON.stringify({
            type: "ready",
            ready: drawing
        }) + "\n");
        sock.flush();
    }

    // A key clicked with the pointer.
    function press(row: int, col: int): void {
        if (!connected)
            return;
        sock.write(JSON.stringify({
            type: "press",
            row: row,
            col: col
        }) + "\n");
        sock.flush();
    }

    function socketPath(): string {
        return Quickshell.env("TV_KEYBOARD_SOCKET") || Quickshell.env("XDG_RUNTIME_DIR") + "/tv-keyboard.sock";
    }

    function handle(line: string): void {
        if (!line)
            return;
        let message;
        try {
            message = JSON.parse(line);
        } catch (e) {
            console.warn("tv-keyboardd: bad json");
            return;
        }
        switch (message.type) {
        case "hello":
            if (message.version !== 1)
                console.warn("tv-keyboardd: protocol " + message.version + ", expected 1");
            break;
        case "state":
            root.state = message;
            break;
        case "look":
            root.look = message;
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
