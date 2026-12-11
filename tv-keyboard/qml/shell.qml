//@ pragma AppId tv.keyboard
import Quickshell
import Quickshell.Wayland
import QtQuick
import "core"
import "keyboard"

// The on-screen keyboard: an overlay panel at the bottom of the screen that
// never takes the keyboard focus (the app keeps its text field; the daemon
// owns the keys). Mapped only while shown or sliding away.
ShellRoot {
    PanelWindow {
        id: window

        readonly property bool wanted: Theme.ready && Daemon.visible && tv !== null
        // The TV, never a virtual output (the launcher starts apps out of
        // sight on HEADLESS-n).
        readonly property var tv: {
            const screens = Quickshell.screens;
            for (let i = 0; i < screens.length; i++) {
                if (!screens[i].name.startsWith("HEADLESS-"))
                    return screens[i];
            }
            return null;
        }

        screen: tv
        visible: wanted || (loader.item?.progress ?? 0) > 0
        anchors {
            left: true
            right: true
            bottom: true
        }
        implicitHeight: Math.max(loader.item?.implicitHeight ?? 0, 1)
        color: "transparent"
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "tv-keyboard"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None

        Binding {
            target: Daemon
            property: "drawing"
            value: Theme.ready && loader.status === Loader.Ready && window.tv !== null
        }

        Binding {
            target: Theme
            property: "scale"
            value: Math.max(window.tv?.height ?? 1080, 1) / 1080
        }

        Loader {
            id: loader

            anchors.fill: parent
            active: Theme.ready
            sourceComponent: Panel {
                shown: window.wanted
            }
        }
    }
}
