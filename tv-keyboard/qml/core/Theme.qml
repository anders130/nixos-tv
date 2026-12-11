pragma Singleton

import Quickshell
import QtQuick

// The launcher's theme (tv.launcher.theme) and the keyboard's sizes
// (tv.keyboard.size), as the daemon sends them. Sizes are pixels of a 1080p
// screen, scaled to the real one. Nothing here is valid until `ready`.
Singleton {
    id: root

    readonly property var theme: Daemon.look?.theme ?? null
    readonly property var size: Daemon.look?.size ?? null
    readonly property bool ready: theme !== null && size !== null && theme.colors !== undefined

    property real scale: 1

    readonly property var colors: theme?.colors ?? ({})
    readonly property var opacity: theme?.opacity ?? ({})
    readonly property var motion: theme?.motion ?? ({})
    readonly property string font: theme?.font ?? ""
    readonly property bool glow: theme?.effects?.glow ?? true

    function px(value: real): real {
        return value * scale;
    }

    function alpha(color: color, a: real): color {
        return Qt.rgba(color.r, color.g, color.b, a);
    }

    function mix(color: color, other: color, amount: real): color {
        return Qt.rgba(color.r + (other.r - color.r) * amount, color.g + (other.g - color.g) * amount, color.b + (other.b - color.b) * amount, 1);
    }
}
