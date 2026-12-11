import QtQuick
import "../core"

// The field's text with its cursor (dots for passwords), so typing stays
// readable when the keyboard covers the field. Long text scrolls to keep
// the cursor in view.
Rectangle {
    id: root

    property var preview: ({})
    readonly property real inset: Theme.px(Theme.size.preview) * 0.45

    radius: height / 2
    color: Theme.mix(Theme.colors.background, Theme.colors.text, 0.05)
    border.width: Theme.px(1)
    border.color: Theme.alpha(Theme.colors.text, Theme.opacity.toastBorder)
    clip: true

    Item {
        id: line

        anchors {
            fill: parent
            leftMargin: root.inset
            rightMargin: root.inset
        }
        clip: true

        Row {
            x: Math.min(0, line.width - Theme.px(8) - before.implicitWidth)
            anchors.verticalCenter: parent.verticalCenter
            spacing: Theme.px(2)

            Text {
                id: before

                text: root.preview.before ?? ""
                color: Theme.colors.text
                font.family: Theme.font
                font.pixelSize: Theme.px(Theme.size.previewText)
            }

            Rectangle {
                width: Theme.px(3)
                height: Theme.px(Theme.size.previewText) * 1.15
                radius: width / 2
                anchors.verticalCenter: parent.verticalCenter
                color: Theme.colors.ring
            }

            Text {
                text: root.preview.after ?? ""
                color: Theme.colors.text
                font: before.font
            }
        }
    }
}
