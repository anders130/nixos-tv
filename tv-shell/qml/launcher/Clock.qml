import QtQuick
import "../core"

// Time and date as the daemon formats them (tv.launcher.clock).
Column {
    id: root

    property bool alignRight: true
    // The time line's height, to line things up with it.
    readonly property real lineHeight: time.height

    spacing: Theme.px(Theme.layout.clock.gap)

    ShadowText {
        id: time

        x: root.alignRight ? root.width - width : 0
        text: Daemon.clock?.time ?? ""
        color: Theme.colors.text
        font.pixelSize: Theme.px(Theme.size.clock)
        font.weight: Font.DemiBold
        font.features: {
            "tnum": 1
        }
    }

    ShadowText {
        x: root.alignRight ? root.width - width : 0
        visible: text !== ""
        text: Daemon.clock?.date ?? ""
        color: Theme.alpha(Theme.colors.text, Theme.opacity.date)
        font.pixelSize: Theme.px(Theme.size.date)
        font.weight: Font.Medium
    }
}
