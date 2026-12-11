import QtQuick
import "../core"

// The body of one key. Letters are quiet; the action keys (⇧, ?123, ⌫)
// are tinted with the accent, Done a little brighter. Hidden under the
// highlight while focused.
Rectangle {
    id: root

    property var key: ({})
    property bool focused: false
    property string shift: "off"
    readonly property bool action: ["shift", "switch", "backspace"].includes(key.kind)
    readonly property bool lit: key.kind === "shift" && shift !== "off"

    radius: Theme.px(Theme.size.radius)
    color: key.kind === "enter" ? Theme.mix(Theme.colors.accent, Theme.colors.ring, 0.22) : lit ? Theme.mix(Theme.colors.accent, Theme.colors.text, 0.25) : action ? Theme.mix(Theme.colors.backdrop, Theme.colors.accent, 0.7) : Theme.mix(Theme.colors.backdrop, Theme.colors.text, 0.07)
    border.width: Theme.px(1)
    border.color: Theme.alpha(Theme.colors.text, 0.06)
    opacity: focused ? 0 : 1

    Behavior on opacity {
        NumberAnimation {
            duration: Theme.motion.focus
        }
    }
}
