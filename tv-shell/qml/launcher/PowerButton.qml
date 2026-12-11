import QtQuick
import QtQuick.Shapes
import "../core"

// The power symbol next to the clock; Up from the tiles focuses it, OK opens
// the power menu. Focused it is filled like a focused menu row.
Item {
    id: root

    property bool focused: false
    readonly property color ink: focused ? Theme.colors.background : Theme.alpha(Theme.colors.text, Theme.opacity.label)
    readonly property real stroke: Math.max(1, width / 14)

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
            capStyle: ShapePath.RoundCap

            PathAngleArc {
                centerX: root.width / 2
                centerY: root.height / 2
                radiusX: root.width * 0.24
                radiusY: root.height * 0.24
                startAngle: -60
                sweepAngle: 300
            }
        }

        ShapePath {
            strokeColor: root.ink
            strokeWidth: root.stroke
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            startX: root.width / 2
            startY: root.height * 0.22

            PathLine {
                x: root.width / 2
                y: root.height * 0.48
            }
        }
    }
}
