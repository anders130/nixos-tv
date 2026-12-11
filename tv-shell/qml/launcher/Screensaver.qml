pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
import QtQuick.Window
import "../core"

// The screensaver: the launcher's wallpapers (local and cached, as the
// daemon lists them) one after the other, cross-faded, each slowly zoomed
// and panned (tv.screensaver.pan; off with tv.launcher.lite), under a large
// clock. Every picture stays tv.screensaver.interval seconds. Without any
// picture it is a dark screen with the clock. Two images at screen size are
// decoded at most; nothing runs while it is not shown.
Item {
    id: root

    property bool active: false
    readonly property var slides: Daemon.slides
    readonly property int interval: Math.max(5, Theme.screensaver.interval ?? 30) * 1000
    readonly property bool pan: Theme.screensaver.pan ?? true
    readonly property int fade: Theme.motion.wallpaper * 2
    readonly property real inset: Theme.px(Theme.layout.inset)
    readonly property real zoom: pan ? 1.12 : 1
    readonly property size decode: Qt.size(Math.ceil(width * Screen.devicePixelRatio * zoom), Math.ceil(height * Screen.devicePixelRatio * zoom))
    property int index: -1
    property Slide front: null
    property int shown: 0

    function next(): void {
        if (slides.length === 0)
            return;
        let pick = Math.floor(Math.random() * slides.length);
        if (slides.length > 1 && pick === index)
            pick = (pick + 1) % slides.length;
        index = pick;
        const back = front === first ? second : first;
        back.load(slides[pick]);
    }

    onActiveChanged: {
        if (active) {
            index = -1;
            next();
        } else {
            first.clear();
            second.clear();
            front = null;
        }
    }
    onSlidesChanged: if (active && front === null)
        next()

    component Slide: Item {
        id: slide

        property string attribution: ""
        // Pan direction, alternating.
        property int way: 1

        function load(picture: var): void {
            attribution = picture.attribution ?? "";
            image.source = "file://" + picture.path.split("/").map(encodeURIComponent).join("/");
        }

        function clear(): void {
            kenBurns.stop();
            image.scale = 1;
            image.x = 0;
            image.source = "";
            opacity = 0;
            z = 0;
        }

        anchors.fill: parent
        opacity: 0

        Behavior on opacity {
            NumberAnimation {
                duration: root.fade
                easing.type: Easing.InOutQuad
            }
        }

        Image {
            id: image

            width: parent.width
            height: parent.height
            fillMode: Image.PreserveAspectCrop
            sourceSize: root.decode
            asynchronous: true
            cache: false
            smooth: true

            onStatusChanged: {
                if (status === Image.Ready && source !== "") {
                    const old = root.front;
                    slide.z = 1;
                    if (old !== null && old !== slide)
                        old.z = 0;
                    slide.way = -(old?.way ?? 1);
                    slide.opacity = 1;
                    root.front = slide;
                    root.shown += 1;
                    if (root.pan)
                        kenBurns.restart();
                    if (old !== null && old !== slide)
                        retire.restart();
                } else if (status === Image.Error) {
                    console.warn("screensaver: cannot decode " + source);
                }
            }
        }

        // Zoom in from the full picture while drifting sideways.
        ParallelAnimation {
            id: kenBurns

            NumberAnimation {
                target: image
                property: "scale"
                from: 1.06
                to: root.zoom
                duration: root.interval + root.fade
            }

            NumberAnimation {
                target: image
                property: "x"
                from: -slide.way * slide.width * 0.02
                to: slide.way * slide.width * 0.02
                duration: root.interval + root.fade
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: "black"
    }

    // The slides stack among themselves only, under the clock.
    Item {
        anchors.fill: parent
        clip: true

        Slide {
            id: first
        }

        Slide {
            id: second
        }
    }

    // The old picture goes once the new one has faded in.
    Timer {
        id: retire

        interval: root.fade + 50
        onTriggered: {
            const old = root.front === first ? second : first;
            old.clear();
        }
    }

    Timer {
        interval: root.interval
        repeat: true
        running: root.active && root.slides.length > 1
        onTriggered: root.next()
    }

    Fill {
        anchors.fill: parent
        gradient: LinearGradient {
            x1: 0
            y1: 0
            x2: 0
            y2: root.height
            GradientStop {
                position: 0.55
                color: Theme.alpha(Theme.colors.background, 0)
            }
            GradientStop {
                position: 1
                color: Theme.alpha(Theme.colors.background, 0.7)
            }
        }
    }

    Column {
        x: root.inset
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Theme.px(Theme.layout.bottom)
        spacing: Theme.px(Theme.layout.clock.gap) * 2

        ShadowText {
            text: Daemon.clock?.time ?? ""
            color: Theme.colors.text
            font.pixelSize: Theme.px(Theme.size.clock) * 2.6
            font.weight: Font.DemiBold
            font.features: {
                "tnum": 1
            }
        }

        ShadowText {
            visible: text !== ""
            text: Daemon.clock?.date ?? ""
            color: Theme.alpha(Theme.colors.text, Theme.opacity.date)
            font.pixelSize: Theme.px(Theme.size.date) * 1.5
            font.weight: Font.Medium
        }
    }

    ShadowText {
        anchors {
            right: parent.right
            rightMargin: root.inset
            bottom: parent.bottom
            bottomMargin: Theme.px(Theme.layout.attribution.bottom)
        }
        visible: text !== ""
        text: root.front?.attribution ?? ""
        color: Theme.alpha(Theme.colors.text, Theme.opacity.attribution)
        font.pixelSize: Theme.px(Theme.size.attribution)
        font.weight: Font.Medium
    }
}
