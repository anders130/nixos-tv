import QtQuick
import "../core"

// Text with a soft dark shadow, so it stays readable on any backdrop.
Item {
    id: root

    property alias text: label.text
    property alias color: label.color
    property alias font: label.font
    property alias horizontalAlignment: label.horizontalAlignment
    property alias elide: label.elide
    property alias wrapMode: label.wrapMode
    property alias maximumLineCount: label.maximumLineCount

    implicitWidth: label.implicitWidth
    implicitHeight: label.implicitHeight

    Text {
        visible: Theme.shadows
        x: 0
        y: Theme.px(Theme.theme.shadow.text.offset)
        width: label.width
        text: label.text
        font: label.font
        color: Theme.alpha(Theme.colors.shadow, Theme.theme.shadow.text.opacity)
        horizontalAlignment: label.horizontalAlignment
        elide: label.elide
        wrapMode: label.wrapMode
        maximumLineCount: label.maximumLineCount
    }

    Text {
        id: label

        width: root.width
        font.family: Theme.font
    }
}
