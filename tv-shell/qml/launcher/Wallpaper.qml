pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Window
import "../core"

// The daemon's picture, full-bleed, decoded at screen size, cross-faded
// over the previous one. `shown`: a picture covers the screen.
Item {
    id: root

    property string path: ""
    property Image front: null
    readonly property bool shown: front !== null && path !== ""
    readonly property size decode: Qt.size(Math.ceil(width * Screen.devicePixelRatio), Math.ceil(height * Screen.devicePixelRatio))

    onPathChanged: {
        if (path === "") {
            first.source = "";
            second.source = "";
            front = null;
            return;
        }
        const back = front === first ? second : first;
        back.z = 1;
        back.opacity = 0;
        back.source = "file://" + path.split("/").map(encodeURIComponent).join("/");
    }

    component Slot: Image {
        id: slot

        anchors.fill: parent
        fillMode: Image.PreserveAspectCrop
        sourceSize: root.decode
        asynchronous: true
        cache: false
        smooth: true
        opacity: 0

        Behavior on opacity {
            NumberAnimation {
                duration: Theme.motion.wallpaper
                easing.type: Easing.InOutQuad
            }
        }

        onStatusChanged: {
            if (status === Image.Ready && slot !== root.front && source !== "") {
                opacity = 1;
                settle.target = slot;
                settle.restart();
            } else if (status === Image.Error) {
                console.warn("wallpaper: cannot decode " + source);
            }
        }
    }

    Slot {
        id: first
    }

    Slot {
        id: second
    }

    Timer {
        id: settle

        property Image target: null

        interval: Theme.motion.wallpaper
        onTriggered: {
            const old = root.front;
            root.front = target;
            target.z = 0;
            if (old !== null && old !== target) {
                old.z = -1;
                old.opacity = 0;
                old.source = "";
            }
        }
    }
}
