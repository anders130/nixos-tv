//@ pragma AppId tv.launcher
import Quickshell
import Quickshell.Wayland
import QtQuick
import "core"
import "launcher"

ShellRoot {
    FloatingWindow {
        id: window

        title: "TV"
        visible: true
        color: Theme.ready ? Theme.colors.background : "black"

        Binding {
            target: Theme
            property: "scale"
            value: Math.max(window.height, 1) / 1080
        }

        Binding {
            target: Daemon
            property: "screen"
            value: Qt.size(window.width * window.devicePixelRatio, window.height * window.devicePixelRatio)
        }

        Item {
            id: reloader

            readonly property bool active: Window.active

            // Imperative, not a binding: clearing the flag inside a binding's
            // change handler is a binding loop that leaves it stale.
            function attempt(): void {
                if (!Daemon.reloadPending || !active)
                    return;
                Daemon.reloadPending = false;
                Quickshell.reload(false);
            }

            onActiveChanged: Qt.callLater(attempt)

            Connections {
                target: Daemon

                function onReloadPendingChanged(): void {
                    Qt.callLater(reloader.attempt);
                }
            }
        }

        Loader {
            anchors.fill: parent
            active: Theme.ready
            focus: true
            sourceComponent: Scene {
                focus: true
            }
        }

        Text {
            anchors.centerIn: parent
            visible: !Theme.ready
            text: Daemon.connected ? "Waiting for the launcher configuration…" : "Connecting…"
            color: "white"
            font.pixelSize: Math.max(window.height, 1) / 30
        }
    }

    // The screensaver: an overlay over everything (the launcher or an app)
    // that takes the keyboard while it is up, so the key that ends it does
    // nothing else. Mapped only while shown.
    PanelWindow {
        id: saver

        // The TV, never a virtual output (apps start on HEADLESS-n).
        readonly property var tv: {
            const screens = Quickshell.screens;
            for (let i = 0; i < screens.length; i++) {
                if (!screens[i].name.startsWith("HEADLESS-"))
                    return screens[i];
            }
            return null;
        }

        screen: tv
        visible: Daemon.screensaver && Theme.ready && tv !== null
        anchors {
            left: true
            right: true
            top: true
            bottom: true
        }
        color: "black"
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "tv-screensaver"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

        // Built once the look is known (the theme is null before).
        Loader {
            anchors.fill: parent
            active: Theme.ready
            focus: true

            sourceComponent: Screensaver {
                active: saver.visible
                focus: true
                opacity: saver.visible ? 1 : 0

                Behavior on opacity {
                    NumberAnimation {
                        duration: Theme.motion.fade * 3
                    }
                }

                Keys.onPressed: event => {
                    event.accepted = true;
                    Daemon.endScreensaver();
                }
                Keys.onReleased: event => event.accepted = true
            }
        }
    }
}
