import QtQuick
import QtQuick.Shapes
import "../core"

// A box painted with a gradient (or a colour), with rounded corners.
Shape {
    id: root

    property alias gradient: path.fillGradient
    property alias color: path.fillColor
    property real radius: 0

    preferredRendererType: Theme.shapeRenderer

    ShapePath {
        id: path

        strokeWidth: -1

        PathRectangle {
            width: root.width
            height: root.height
            radius: root.radius
        }
    }
}
