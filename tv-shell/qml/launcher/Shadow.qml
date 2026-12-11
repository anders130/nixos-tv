pragma ComponentBehavior: Bound

import QtQuick

// A soft shadow (or glow) under a rounded box, without shader effects: a
// stack of growing translucent rounded rectangles. Works with the software
// renderer and is cheap on the Pi.
Item {
    id: root

    property color color: "black"
    property real strength: 0.5
    property real blur: 24
    property real offsetY: 0
    property real radius: 0
    readonly property int layers: 12

    Repeater {
        model: root.layers

        Rectangle {
            required property int index
            readonly property real grow: root.blur * (index + 1) / root.layers

            x: -grow
            y: -grow + root.offsetY
            width: root.width + 2 * grow
            height: root.height + 2 * grow
            radius: root.radius + grow
            color: Qt.rgba(root.color.r, root.color.g, root.color.b, root.strength / root.layers * 1.6 * (1 - index / root.layers))
        }
    }
}
