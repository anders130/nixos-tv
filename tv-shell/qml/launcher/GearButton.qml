pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
import "../core"

// The gear beside the power button: OK opens the settings page. Drawn like
// the power button (a ring of teeth around a hub), filled when focused.
Item {
    id: root

    property bool focused: false
    readonly property color ink: focused ? Theme.colors.background : Theme.alpha(Theme.colors.text, Theme.opacity.label)
    readonly property real stroke: Math.max(1, width / 14)
    readonly property real cx: width / 2
    readonly property real cy: height / 2

    scale: focused ? Theme.theme.focus.scale : 1

    Behavior on scale {
        NumberAnimation {
            duration: Theme.motion.focus
            easing.type: Easing.OutCubic
        }
    }

    Shadow {
        anchors.fill: parent
        radius: width / 2
        color: Theme.colors.shadow
        strength: Theme.theme.shadow.card.opacity
        blur: Theme.px(Theme.theme.shadow.card.blur)
        offsetY: Theme.px(Theme.theme.shadow.card.offset)
        visible: Theme.shadows && root.focused
    }

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: root.focused ? Theme.alpha(Theme.colors.ring, Theme.opacity.ring) : Theme.alpha(Theme.colors.background, Theme.opacity.menu * 0.5)
        border.width: Theme.px(1)
        border.color: Theme.alpha(Theme.colors.text, Theme.opacity.menuBorder)

        Behavior on color {
            ColorAnimation {
                duration: Theme.motion.focus
            }
        }
    }

    Shape {
        anchors.fill: parent
        preferredRendererType: Theme.shapeRenderer

        ShapePath {
            strokeColor: root.ink
            strokeWidth: root.stroke
            fillColor: "transparent"

            PathAngleArc {
                centerX: root.cx
                centerY: root.cy
                radiusX: root.width * 0.17
                radiusY: root.height * 0.17
                startAngle: 0
                sweepAngle: 360
            }
        }

        // Eight teeth, as short spokes beyond the ring.
        ShapePath {
            strokeColor: root.ink
            strokeWidth: root.stroke * 1.6
            fillColor: "transparent"
            capStyle: ShapePath.FlatCap

            PathMultiline {
                paths: {
                    const spokes = [];
                    for (let i = 0; i < 8; i++) {
                        const a = i * Math.PI / 4;
                        const inner = root.width * 0.2;
                        const outer = root.width * 0.3;
                        spokes.push([Qt.point(root.cx + inner * Math.cos(a), root.cy + inner * Math.sin(a)), Qt.point(root.cx + outer * Math.cos(a), root.cy + outer * Math.sin(a))]);
                    }
                    return spokes;
                }
            }
        }
    }
}
