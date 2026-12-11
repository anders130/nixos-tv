import QtQuick
import QtQuick.Shapes
import "../core"

// An app's brand box: its colour with a light-to-dark diagonal sheen, the
// icon centered (or the name's first letter).
Item {
    id: root

    property var app: ({})
    property real radius: Theme.px(Theme.theme.radius.card)
    property real monogram: Theme.px(Theme.size.monogram)
    readonly property color color: Theme.accent(app)

    Fill {
        anchors.fill: parent
        radius: root.radius
        gradient: LinearGradient {
            x1: 0
            y1: 0
            x2: root.width
            y2: root.height
            GradientStop {
                position: 0
                color: Qt.lighter(root.color, 1.16)
            }
            GradientStop {
                position: 1
                color: Qt.darker(root.color, 1.28)
            }
        }
    }

    Image {
        id: icon

        anchors.centerIn: parent
        width: parent.width * Theme.layout.logo.width
        height: parent.height * Theme.layout.logo.height
        source: root.app?.icon ? "file://" + root.app.icon : ""
        visible: status === Image.Ready
        fillMode: Image.PreserveAspectFit
        sourceSize.width: width
        sourceSize.height: height
        smooth: true
        asynchronous: true
    }

    Text {
        anchors.centerIn: parent
        visible: !icon.visible
        text: (root.app?.name ?? "?").charAt(0).toUpperCase()
        color: Theme.colors.text
        font.family: Theme.font
        font.pixelSize: root.monogram
        font.weight: Font.ExtraBold
    }
}
