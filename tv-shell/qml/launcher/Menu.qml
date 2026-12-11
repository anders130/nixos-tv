pragma ComponentBehavior: Bound

import QtQuick
import "../core"

// A small menu: a title and a list of actions ({type, label, confirm,
// current}). Up/Down move, OK chooses, Back closes it. An action with
// `confirm` asks first: the first OK shows that text in its row, the second
// one chooses; `current` marks the chosen one of a list of choices with a
// dot. More than `maxRows` actions scroll. Used for a tile's app (Open,
// Close, Restart), the power menu and the settings page's choices.
FocusScope {
    id: root

    property string title: ""
    property var actions: []
    property bool shown: false
    property int current: 0
    property int maxRows: 8
    // The row waiting for its confirming OK, or -1.
    property int armed: -1
    readonly property real padding: Theme.px(Theme.layout.menu.padding)
    readonly property real radius: Theme.px(Theme.theme.radius.menu)
    readonly property real rowHeight: Theme.px(Theme.layout.menu.row)

    signal chosen(string type)
    // Back closed it without a choice.
    signal closed

    // Opens on row `index` (the first when left out).
    function show(index) {
        current = Math.max(0, Math.min(actions.length - 1, index === undefined ? 0 : index));
        armed = -1;
        shown = true;
        focus = true;
        list.positionViewAtIndex(current, ListView.Contain);
    }

    function hide(): void {
        shown = false;
        armed = -1;
        focus = false;
    }

    function move(step: int): void {
        current = Math.max(0, Math.min(actions.length - 1, current + step));
        armed = -1;
    }

    onActionsChanged: {
        current = Math.max(0, Math.min(current, actions.length - 1));
        armed = -1;
    }
    onCurrentChanged: list.positionViewAtIndex(current, ListView.Contain)

    width: Theme.px(Theme.layout.menu.width)
    height: column.height + 2 * padding
    opacity: shown ? 1 : 0
    visible: opacity > 0

    Behavior on opacity {
        NumberAnimation {
            duration: Theme.motion.focus
        }
    }

    Keys.onPressed: event => {
        event.accepted = true;
        if (event.key === Qt.Key_Up)
            move(-1);
        else if (event.key === Qt.Key_Down)
            move(1);
        else if (event.key === Qt.Key_Escape || event.key === Qt.Key_Back) {
            hide();
            closed();
        } else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Select) && !event.isAutoRepeat) {
            const action = actions[current];
            if (!action)
                return;
            if (action.confirm && armed !== current) {
                armed = current;
                return;
            }
            hide();
            chosen(action.type);
        }
    }

    Shadow {
        anchors.fill: parent
        radius: root.radius
        color: Theme.colors.shadow
        strength: Theme.theme.shadow.card.opacity
        blur: Theme.px(Theme.theme.shadow.card.blur)
        offsetY: Theme.px(Theme.theme.shadow.card.offset)
        visible: Theme.shadows
    }

    Rectangle {
        anchors.fill: parent
        radius: root.radius
        color: Theme.alpha(Theme.colors.background, Theme.opacity.menu)
        border.width: Theme.px(1)
        border.color: Theme.alpha(Theme.colors.text, Theme.opacity.menuBorder)
    }

    Column {
        id: column

        x: root.padding
        y: root.padding
        width: root.width - 2 * root.padding

        Text {
            width: parent.width
            height: Theme.px(Theme.layout.menu.title)
            leftPadding: Theme.px(Theme.layout.menu.indent)
            rightPadding: leftPadding
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            text: root.title
            color: Theme.alpha(Theme.colors.text, Theme.opacity.label)
            font.family: Theme.font
            font.pixelSize: Theme.px(Theme.size.menuTitle)
            font.weight: Font.DemiBold
            font.capitalization: Font.AllUppercase
            font.letterSpacing: Theme.px(1)
        }

        ListView {
            id: list

            width: column.width
            height: Math.min(root.actions.length, root.maxRows) * root.rowHeight
            interactive: false
            clip: root.actions.length > root.maxRows
            model: root.actions

            delegate: Rectangle {
                id: entry

                required property var modelData
                required property int index
                readonly property bool focused: index === root.current

                width: list.width
                height: root.rowHeight
                radius: root.radius - root.padding
                color: focused ? Theme.alpha(Theme.colors.ring, Theme.opacity.ring) : "transparent"

                Behavior on color {
                    ColorAnimation {
                        duration: Theme.motion.focus
                    }
                }

                Text {
                    anchors.fill: parent
                    leftPadding: Theme.px(Theme.layout.menu.indent)
                    rightPadding: leftPadding + (entry.modelData.current ? dot.width + leftPadding / 2 : 0)
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                    text: entry.index === root.armed ? entry.modelData.confirm : entry.modelData.label
                    color: entry.focused ? Theme.colors.background : Theme.colors.text
                    font.family: Theme.font
                    font.pixelSize: Theme.px(Theme.size.menu)
                    font.weight: entry.focused ? Font.DemiBold : Font.Medium
                }

                Rectangle {
                    id: dot

                    visible: entry.modelData.current ?? false
                    width: Theme.px(10)
                    height: width
                    radius: width / 2
                    anchors.right: parent.right
                    anchors.rightMargin: Theme.px(Theme.layout.menu.indent)
                    anchors.verticalCenter: parent.verticalCenter
                    color: entry.focused ? Theme.colors.background : Theme.colors.text
                }
            }
        }
    }
}
