import QtQuick
import "../core"

// A short note on top of the scene: a launch that failed, or OK while the
// daemon is away.
Rectangle {
    id: root

    function show(message: string): void {
        label.text = message;
        opacity = 1;
        hide.restart();
    }

    width: label.implicitWidth + 2 * Theme.px(Theme.layout.toast.paddingX)
    height: label.implicitHeight + 2 * Theme.px(Theme.layout.toast.paddingY)
    radius: height / 2
    color: Theme.alpha(Theme.colors.background, Theme.opacity.toast)
    border.width: Theme.px(1)
    border.color: Theme.alpha(Theme.colors.text, Theme.opacity.toastBorder)
    opacity: 0
    visible: opacity > 0

    Behavior on opacity {
        NumberAnimation {
            duration: Theme.motion.fade
        }
    }

    Text {
        id: label

        anchors.centerIn: parent
        color: Theme.colors.text
        font.family: Theme.font
        font.pixelSize: Theme.px(Theme.size.toast)
    }

    Timer {
        id: hide

        interval: Theme.motion.toast
        onTriggered: root.opacity = 0
    }
}
