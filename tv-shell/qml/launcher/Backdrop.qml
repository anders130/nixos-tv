pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
import "../core"

// Behind everything: the plain backdrop tinted with the focused app's
// colour, the wallpaper over it when there is one, the app's colour as a
// glow (strong without a wallpaper, subtle on one), all cross-faded on
// focus; then the scrim that darkens the top (clock) and the bottom (tiles,
// attribution) and leaves the middle of the picture alone.
Item {
    id: root

    property var apps: []
    property string focused: ""
    readonly property bool wallpaper: picture.shown

    component PerApp: Item {
        required property var modelData
        readonly property color accent: Theme.accent(modelData)

        anchors.fill: parent
        opacity: modelData.id === root.focused ? 1 : 0
        visible: opacity > 0

        Behavior on opacity {
            NumberAnimation {
                duration: Theme.motion.backdrop
                easing.type: Easing.OutCubic
            }
        }
    }

    Fill {
        anchors.fill: parent
        gradient: LinearGradient {
            x1: root.width * 0.68
            y1: 0
            x2: root.width * 0.32
            y2: root.height
            GradientStop {
                position: 0
                color: Theme.colors.backdrop
            }
            GradientStop {
                position: 1
                color: Theme.colors.background
            }
        }
    }

    Repeater {
        model: root.apps

        PerApp {
            id: tint

            Rectangle {
                anchors.fill: parent
                color: Theme.mix(Theme.colors.background, tint.accent, Theme.opacity.tint)
            }
        }
    }

    Wallpaper {
        id: picture

        anchors.fill: parent
        path: Daemon.wallpaper?.path ?? ""
    }

    Repeater {
        model: Theme.glow ? root.apps : []

        PerApp {
            id: glow

            readonly property real cx: root.width * Theme.theme.glow.x
            readonly property real cy: root.height * Theme.theme.glow.y
            readonly property real strength: root.wallpaper ? Theme.opacity.wallpaperGlow : Theme.opacity.glow

            Fill {
                anchors.fill: parent
                gradient: RadialGradient {
                    centerX: glow.cx
                    centerY: glow.cy
                    focalX: glow.cx
                    focalY: glow.cy
                    centerRadius: Math.max(glow.cx, root.width - glow.cx, glow.cy, root.height - glow.cy)
                    GradientStop {
                        position: 0
                        color: Theme.alpha(glow.accent, glow.strength)
                    }
                    GradientStop {
                        position: 1
                        color: Theme.alpha(glow.accent, 0)
                    }
                }
            }
        }
    }

    Fill {
        anchors.fill: parent
        gradient: LinearGradient {
            x1: 0
            y1: 0
            x2: 0
            y2: root.height
            GradientStop {
                position: 0
                color: Theme.alpha(Theme.colors.background, Theme.theme.scrim.top)
            }
            GradientStop {
                position: Theme.theme.scrim.topReach
                color: Theme.alpha(Theme.colors.background, 0)
            }
            GradientStop {
                position: 1 - Theme.theme.scrim.bottomReach
                color: Theme.alpha(Theme.colors.background, 0)
            }
            GradientStop {
                position: 1
                color: Theme.alpha(Theme.colors.background, Theme.theme.scrim.bottom)
            }
        }
    }
}
