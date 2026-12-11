pragma Singleton

import Quickshell
import QtQuick
import QtQuick.Shapes

// The look from tv.launcher.theme and tv.launcher.layout, as the daemon
// sends them; the values live in the NixOS options only. Sizes are pixels of
// a 1080p screen, scaled to the real one. Nothing here is valid until
// `ready` (the scene waits for it).
Singleton {
    id: root

    readonly property var theme: Daemon.state?.theme ?? null
    readonly property var layout: Daemon.state?.layout ?? null
    readonly property bool ready: theme !== null && layout !== null && theme.colors !== undefined
    readonly property var clockConfig: Daemon.state?.clock ?? null
    readonly property bool power: Daemon.state?.power?.enable ?? false
    // tv.settings: the gear and the page's sections.
    readonly property var sections: (Daemon.state?.settings?.enable ?? false) ? (Daemon.state.settings.sections ?? []) : []
    readonly property bool settings: sections.length > 0
    // tv.screensaver: seconds per picture, pan.
    readonly property var screensaver: Daemon.state?.screensaver ?? ({})

    property real scale: 1

    readonly property var colors: theme?.colors ?? ({})
    readonly property var opacity: theme?.opacity ?? ({})
    readonly property var size: theme?.size ?? ({})
    readonly property var motion: theme?.motion ?? ({})
    readonly property string font: theme?.font ?? ""
    readonly property var effects: theme?.effects ?? ({})
    readonly property bool glow: effects.glow ?? true
    readonly property bool shadows: effects.shadows ?? true
    readonly property int shapeRenderer: (effects.smoothShapes ?? true) ? Shape.CurveRenderer : Shape.GeometryRenderer

    function px(value: real): real {
        return value * scale;
    }

    function alpha(color: color, a: real): color {
        return Qt.rgba(color.r, color.g, color.b, a);
    }

    function mix(color: color, other: color, amount: real): color {
        return Qt.rgba(color.r + (other.r - color.r) * amount, color.g + (other.g - color.g) * amount, color.b + (other.b - color.b) * amount, 1);
    }

    function accent(app: var): color {
        return app?.color ?? colors.accent;
    }
}
