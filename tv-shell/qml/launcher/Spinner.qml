import QtQuick
import QtQuick.Shapes
import "../core"

// A turning three-quarter ring.
Item {
    id: root

    property bool running: false

    Shape {
        anchors.fill: parent
        preferredRendererType: Theme.shapeRenderer

        ShapePath {
            strokeColor: Theme.colors.text
            strokeWidth: root.width / 8
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap

            PathAngleArc {
                centerX: root.width / 2
                centerY: root.height / 2
                radiusX: root.width / 2 - root.width / 16
                radiusY: root.height / 2 - root.height / 16
                startAngle: 0
                sweepAngle: 270
            }
        }

        RotationAnimator on rotation {
            running: root.running && root.visible
            from: 0
            to: 360
            duration: Theme.motion.spinner
            loops: Animation.Infinite
        }
    }
}
