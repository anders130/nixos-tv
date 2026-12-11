import QtQuick
import "../core"

// Typing from a phone: a small QR code of the daemon's page (with its
// one-time code) and, under it, the address for typing it in by hand.
Item {
    id: root

    property var phone: null
    readonly property var rows: phone?.qr ?? []
    readonly property string address: (phone?.url ?? "").replace(/^http:\/\//, "")
    readonly property real tile: Theme.px(132)

    implicitWidth: Math.max(tile, caption.implicitWidth)
    implicitHeight: tile + Theme.px(10) + caption.implicitHeight

    Rectangle {
        id: card

        anchors.horizontalCenter: parent.horizontalCenter
        width: root.tile
        height: root.tile
        radius: Theme.px(10)
        color: Theme.colors.text
        opacity: 0.9

        Canvas {
            id: code

            // Whole pixels per module keep the code sharp.
            readonly property int count: root.rows.length
            readonly property int module: count > 0 ? Math.floor((root.tile - Theme.px(14)) / count) : 0

            anchors.centerIn: parent
            width: module * count
            height: width

            onPaint: {
                const ctx = getContext("2d");
                ctx.reset();
                ctx.fillStyle = Theme.colors.background;
                for (let y = 0; y < count; y++) {
                    const row = root.rows[y];
                    for (let x = 0; x < count; x++) {
                        if (row[x] === "1")
                            ctx.fillRect(x * module, y * module, module, module);
                    }
                }
            }
            onWidthChanged: requestPaint()
            Connections {
                target: root
                function onRowsChanged() {
                    code.requestPaint();
                }
            }
        }
    }

    Text {
        id: caption

        anchors {
            horizontalCenter: parent.horizontalCenter
            top: card.bottom
            topMargin: Theme.px(10)
        }
        text: root.address
        color: Theme.alpha(Theme.colors.text, Theme.opacity.dimmed ?? 0.72)
        font.family: Theme.font
        font.pixelSize: Theme.px(16)
    }
}
