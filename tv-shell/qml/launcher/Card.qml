import QtQuick
import QtQuick.Shapes
import "../core"

// One app in the row. The focused card is lifted, ringed and glows in its
// brand colour; the others are dimmed. A starting app pulses with a spinner;
// an app alive in the background has a small dot under its card.
Item {
    id: root

    property var app: ({})
    property bool focused: false
    property bool starting: false
    property bool running: false
    readonly property real radius: Theme.px(Theme.theme.radius.card)

    width: Theme.px(Theme.layout.card.width)
    height: Theme.px(Theme.layout.card.height)
    z: focused ? 1 : 0
    scale: focused ? Theme.theme.focus.scale : 1

    Behavior on scale {
        NumberAnimation {
            duration: Theme.motion.focus
            easing.type: Easing.OutCubic
        }
    }

    Shadow {
        anchors.fill: parent
        radius: root.radius
        color: Theme.colors.shadow
        strength: Theme.theme.shadow.card.opacity
        blur: Theme.px(Theme.theme.shadow.card.blur)
        offsetY: Theme.px(Theme.theme.shadow.card.offset)
        visible: Theme.shadows && !root.focused
    }

    Shadow {
        anchors.fill: parent
        radius: root.radius
        color: banner.color
        strength: Theme.theme.shadow.glow.opacity
        blur: Theme.px(Theme.theme.shadow.glow.blur)
        offsetY: Theme.px(Theme.theme.shadow.glow.offset)
        opacity: root.focused ? 1 : 0
        visible: Theme.glow && opacity > 0

        Behavior on opacity {
            NumberAnimation {
                duration: Theme.motion.focus
            }
        }
    }

    Item {
        id: face

        anchors.fill: parent

        Banner {
            id: banner

            anchors.fill: parent
            app: root.app
            radius: root.radius
        }

        Rectangle {
            anchors.fill: parent
            radius: root.radius
            color: Theme.colors.shadow
            opacity: root.focused ? 0 : 1 - Theme.opacity.dimmed

            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.motion.focus
                }
            }
        }

        SequentialAnimation on opacity {
            running: root.starting
            loops: Animation.Infinite
            onRunningChanged: if (!running)
                face.opacity = 1
            NumberAnimation {
                to: Theme.opacity.pulse
                duration: Theme.motion.pulse
                easing.type: Easing.InOutSine
            }
            NumberAnimation {
                to: 1
                duration: Theme.motion.pulse
                easing.type: Easing.InOutSine
            }
        }
    }

    Shape {
        id: ring

        readonly property real thickness: Theme.px(Theme.theme.focus.ring)

        anchors.fill: parent
        anchors.margins: -thickness
        preferredRendererType: Theme.shapeRenderer
        opacity: root.focused ? 1 : 0
        visible: opacity > 0

        ShapePath {
            strokeColor: Theme.alpha(Theme.colors.ring, Theme.opacity.ring)
            strokeWidth: ring.thickness
            fillColor: "transparent"

            PathRectangle {
                x: ring.thickness / 2
                y: ring.thickness / 2
                width: ring.width - ring.thickness
                height: ring.height - ring.thickness
                radius: root.radius + ring.thickness / 2
            }
        }
    }

    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        y: parent.height + Theme.px(Theme.layout.card.marker)
        width: Theme.px(Theme.size.marker)
        height: width
        radius: width / 2
        color: Theme.alpha(Theme.colors.text, Theme.opacity.marker)
        visible: root.running && !root.starting
    }

    Spinner {
        anchors {
            right: parent.right
            bottom: parent.bottom
            margins: Theme.px(Theme.layout.card.spinnerMargin)
        }
        width: Theme.px(Theme.size.spinner)
        height: width
        visible: root.starting
        running: root.starting
    }
}
