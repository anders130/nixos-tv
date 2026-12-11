//@ pragma AppId kb.qt
import Quickshell
import QtQuick

// A Qt app with a text field and a password field for the keyboard check.
// The window title reports what the app sees: "away:<keys>" while no field
// is focused (R = Right, E = Escape), "field:<text>" while the text field
// is (":accepted" after Return), "pass:<length>" for the password.
ShellRoot {
    FloatingWindow {
        id: window

        property string keys: ""
        property bool accepted: false

        visible: true
        color: "#10131a"
        // KB_START=field: the text field has the focus from the start.
        Component.onCompleted: if (Quickshell.env("KB_START") === "field")
            field.forceActiveFocus()
        title: field.activeFocus ? "field:" + field.text + (accepted ? ":accepted" : "") : password.activeFocus ? "pass:" + password.text.length : "away:" + keys

        Item {
            id: away

            focus: true
            Keys.onPressed: event => {
                if (event.key === Qt.Key_Down)
                    field.forceActiveFocus();
                else
                    window.keys += event.key === Qt.Key_Right ? "R" : event.key === Qt.Key_Escape ? "E" : "?";
            }
        }

        Text {
            x: 160
            y: 110
            text: "Search"
            color: "white"
            font.pixelSize: 64
            font.weight: Font.Bold
        }

        component Box: Rectangle {
            property Item input

            x: 160
            width: 1000
            height: 96
            radius: 20
            color: "#1d2230"
            border.color: input.activeFocus ? "white" : "#3d4a63"
            border.width: 3
        }

        component Input: TextInput {
            anchors.fill: parent
            anchors.margins: 24
            verticalAlignment: TextInput.AlignVCenter
            color: "white"
            font.pixelSize: 40
            Keys.onEscapePressed: away.forceActiveFocus()
            // Qt Quick keeps text input enabled when the focus moves to
            // an item without text in the same window; this tells it.
            onActiveFocusChanged: Qt.callLater(() => Qt.inputMethod.update(Qt.ImQueryInput))
        }

        Box {
            y: 220
            input: field

            Input {
                id: field

                onAccepted: window.accepted = true
                onTextChanged: window.accepted = false
                Keys.onDownPressed: password.forceActiveFocus()
            }
        }

        Box {
            y: 340
            input: password

            Input {
                id: password

                echoMode: TextInput.Password
                Keys.onUpPressed: field.forceActiveFocus()
            }
        }

        Text {
            x: 160
            y: 470
            text: field.activeFocus || password.activeFocus ? "Typing" : "Press Down to search"
            color: "#8090a8"
            font.pixelSize: 28
        }
    }
}
