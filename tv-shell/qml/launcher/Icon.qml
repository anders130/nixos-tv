pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
import "../core"

// A small line icon of the settings page, drawn from SVG path data on a 24
// unit grid (the look of the usual stroke icon sets), scaled to `width`.
Item {
    id: root

    property string name: ""
    property color color: Theme.colors.text
    // In grid units, like an SVG's stroke-width.
    property real stroke: 1.8
    readonly property real unit: width / 24

    readonly property var paths: ({
            "wifi": "M2 8.5a15 15 0 0 1 20 0M5 12a10 10 0 0 1 14 0M8.5 15.5a5 5 0 0 1 7 0M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0",
            "wifi-3": "M5 12a10 10 0 0 1 14 0M8.5 15.5a5 5 0 0 1 7 0M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0",
            "wifi-2": "M8.5 15.5a5 5 0 0 1 7 0M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0",
            "wifi-1": "M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0",
            "sound": "M11 5L6 9H3v6h3l5 4zM15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9 9 0 0 1 0 13",
            "display": "M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2H5a2 2 0 0 1 -2 -2V6a2 2 0 0 1 2 -2zM8 20h8M12 16v4",
            "standby": "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z",
            "screensaver": "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2H5a2 2 0 0 1 -2 -2V7a2 2 0 0 1 2 -2zM3 16l5 -5l4 4l3 -3l6 6M14.5 9a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0",
            "about": "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M12 11v5M12 8h0.01",
            "lock": "M7 11h10a2 2 0 0 1 2 2v5a2 2 0 0 1 -2 2H7a2 2 0 0 1 -2 -2v-5a2 2 0 0 1 2 -2zM8 11V8a4 4 0 0 1 8 0v3",
            "refresh": "M21 12a9 9 0 1 1 -3 -6.7M21 4v5h-5",
            "play": "M7 5v14l11 -7z",
            "power": "M12 3v8M6.3 6.3a8 8 0 1 0 11.4 0",
            "check": "M5 12.5l4.5 4.5L19 7.5",
            "left": "M15 6l-6 6l6 6",
            "right": "M9 6l6 6l-6 6"
        })

    implicitWidth: Theme.px(36)
    implicitHeight: implicitWidth
    height: width
    visible: name in paths

    Shape {
        anchors.fill: parent
        preferredRendererType: Theme.shapeRenderer

        ShapePath {
            scale: Qt.size(root.unit, root.unit)
            strokeColor: root.color
            strokeWidth: Math.max(1, root.stroke * root.unit)
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin

            PathSvg {
                path: root.paths[root.name] ?? ""
            }
        }
    }
}
