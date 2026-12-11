import QtQuick
import "../core"

// What a key says: a character, a word (?123, ABC, Done, the language on
// the space bar) or a drawn symbol (⇧, ⌫). Dark on the highlight.
Item {
    id: root

    property var key: ({})
    property bool focused: false
    property string shift: "off"
    readonly property color ink: focused ? Theme.colors.background : Theme.colors.text

    scale: focused ? Theme.theme.focus.scale : 1

    Behavior on scale {
        NumberAnimation {
            duration: Theme.motion.focus
            easing.type: Easing.OutCubic
        }
    }

    Text {
        id: word

        anchors.centerIn: parent
        visible: root.key.kind !== "shift" && root.key.kind !== "backspace"
        text: root.key.label ?? ""
        color: root.key.kind === "space" && !root.focused ? Theme.alpha(root.ink, Theme.opacity.dimmed * 0.7) : root.ink
        font.family: Theme.font
        font.pixelSize: Theme.px(root.key.kind === "char" ? Theme.size.label : Theme.size.action)
        font.weight: root.key.kind === "char" ? Font.Medium : Font.DemiBold
        font.letterSpacing: root.key.kind === "char" ? 0 : Theme.px(0.5)

        Behavior on color {
            ColorAnimation {
                duration: Theme.motion.focus
            }
        }
    }

    Glyph {
        anchors.centerIn: parent
        width: Theme.px(Theme.size.glyph)
        visible: !word.visible
        kind: root.key.kind ?? ""
        shift: root.shift
        color: root.ink
    }
}
