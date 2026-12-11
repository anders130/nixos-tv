pragma ComponentBehavior: Bound

import QtQuick
import "../core"

// The docked keyboard: a dark band rising from the bottom edge with the
// preview of the field and the key grid. One highlight glides between the
// keys; it grows with the launcher's focus scale and glows softly.
Item {
    id: root

    property bool shown: false
    property real progress: shown ? 1 : 0

    readonly property var info: Daemon.state ?? ({})
    readonly property var rows: info.rows ?? []
    readonly property var at: info.focus ?? [0, 0]
    readonly property string shift: info.shift ?? "off"
    readonly property real columns: info.columns ?? 10

    readonly property real unit: Theme.px(Theme.size.unit)
    readonly property real gap: Theme.px(Theme.size.gap)
    readonly property real keyHeight: Theme.px(Theme.size.key)
    readonly property real pitch: unit + gap
    readonly property real gridWidth: columns * pitch - gap
    readonly property real gridHeight: rows.length * (keyHeight + gap) - gap
    readonly property real fade: Theme.px(Theme.size.fade)
    // Apps listed in tv.keyboard.hidePreview get no preview line.
    readonly property bool previewing: !(info.preview?.hidden ?? false)
    readonly property real previewHeight: previewing ? Theme.px(Theme.size.preview) + Theme.px(Theme.size.previewGap) : 0
    readonly property real bandHeight: Theme.px(Theme.size.top) + previewHeight + gridHeight + Theme.px(Theme.size.bottom)

    // Every key with its place, in units: {row, col, pos, width, label, kind}.
    readonly property var keys: {
        const out = [];
        rows.forEach((row, r) => {
            let pos = row.offset;
            row.keys.forEach((key, c) => {
                out.push({
                    row: r,
                    col: c,
                    pos: pos,
                    width: key.width,
                    label: key.label,
                    kind: key.kind
                });
                pos += key.width;
            });
        });
        return out;
    }
    readonly property var focused: keys.find(k => k.row === at[0] && k.col === at[1]) ?? null

    function keyX(key: var): real {
        return key.pos * pitch;
    }

    function keyY(key: var): real {
        return key.row * (keyHeight + gap);
    }

    function keyWidth(key: var): real {
        return key.width * pitch - gap;
    }

    implicitHeight: fade + bandHeight

    Behavior on progress {
        NumberAnimation {
            duration: Theme.motion.fade
            easing.type: Easing.OutCubic
        }
    }

    Item {
        id: sheet

        width: parent.width
        height: root.implicitHeight
        y: parent.height - height + (1 - root.progress) * root.bandHeight * 0.25
        opacity: root.progress

        Rectangle {
            id: band

            anchors {
                left: parent.left
                right: parent.right
                bottom: parent.bottom
            }
            height: root.bandHeight
            color: Theme.alpha(Theme.colors.background, Theme.opacity.scrim)
        }

        Rectangle {
            anchors {
                left: parent.left
                right: parent.right
                bottom: band.top
            }
            height: root.fade
            gradient: Gradient {
                GradientStop {
                    position: 0
                    color: Theme.alpha(Theme.colors.background, 0)
                }
                GradientStop {
                    position: 1
                    color: Theme.alpha(Theme.colors.background, Theme.opacity.scrim)
                }
            }
        }

        Preview {
            id: preview

            anchors {
                horizontalCenter: parent.horizontalCenter
                top: band.top
                topMargin: Theme.px(Theme.size.top)
            }
            width: root.gridWidth
            height: root.previewing ? Theme.px(Theme.size.preview) : 0
            visible: root.previewing
            preview: root.info.preview ?? ({})
        }

        Item {
            id: grid

            anchors {
                horizontalCenter: parent.horizontalCenter
                top: preview.bottom
                topMargin: root.previewing ? Theme.px(Theme.size.previewGap) : 0
            }
            width: root.gridWidth
            height: root.gridHeight

            Repeater {
                model: root.keys.length

                KeyFace {
                    required property int index
                    readonly property var entry: root.keys[index] ?? {}

                    x: root.keyX(entry)
                    y: root.keyY(entry)
                    width: root.keyWidth(entry)
                    height: root.keyHeight
                    key: entry
                    shift: root.shift
                    focused: root.focused !== null && entry.row === root.focused.row && entry.col === root.focused.col
                }
            }

            Item {
                id: highlight

                visible: root.focused !== null
                x: root.focused ? root.keyX(root.focused) : 0
                y: root.focused ? root.keyY(root.focused) : 0
                width: root.focused ? root.keyWidth(root.focused) : 0
                height: root.keyHeight
                scale: Theme.theme.focus.scale

                Behavior on x {
                    NumberAnimation {
                        duration: Theme.motion.focus
                        easing.type: Easing.OutCubic
                    }
                }
                Behavior on y {
                    NumberAnimation {
                        duration: Theme.motion.focus
                        easing.type: Easing.OutCubic
                    }
                }
                Behavior on width {
                    NumberAnimation {
                        duration: Theme.motion.focus
                        easing.type: Easing.OutCubic
                    }
                }

                Shadow {
                    anchors.fill: parent
                    visible: Theme.glow
                    radius: Theme.px(Theme.size.radius)
                    color: Theme.colors.ring
                    strength: Theme.theme.shadow.glow.opacity * 0.45
                    blur: Theme.px(Theme.theme.shadow.glow.blur) * 0.5
                }

                Rectangle {
                    anchors.fill: parent
                    radius: Theme.px(Theme.size.radius)
                    color: Theme.alpha(Theme.colors.ring, Theme.opacity.ring)
                }
            }

            Repeater {
                model: root.keys.length

                KeyLabel {
                    required property int index
                    readonly property var entry: root.keys[index] ?? {}

                    x: root.keyX(entry)
                    y: root.keyY(entry)
                    width: root.keyWidth(entry)
                    height: root.keyHeight
                    key: entry
                    shift: root.shift
                    focused: root.focused !== null && entry.row === root.focused.row && entry.col === root.focused.col

                    MouseArea {
                        anchors.fill: parent
                        onClicked: Daemon.press(parent.entry.row, parent.entry.col)
                    }
                }
            }
        }

        // Typing from a phone (tv.keyboard.phone): tucked into the space
        // right of the keys, only where it fits.
        Phone {
            readonly property real room: sheet.width - grid.x - grid.width

            phone: root.info.phone ?? null
            visible: phone !== null && room >= implicitWidth + 2 * root.gap
            x: grid.x + grid.width + (room - implicitWidth) / 2
            anchors.verticalCenter: grid.verticalCenter
            width: implicitWidth
            height: implicitHeight
        }
    }
}
