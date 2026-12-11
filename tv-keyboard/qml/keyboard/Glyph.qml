import QtQuick
import QtQuick.Shapes

// The ⇧ and ⌫ symbols, drawn as paths so they look the same in every font.
// Shift is outlined when off, filled when on once, and filled with a bar
// under it when locked.
Shape {
    id: root

    property string kind: "shift"
    property string shift: "off"
    property color color: "white"
    readonly property real s: width
    readonly property real line: Math.max(1.5, s * 0.08)

    height: width
    preferredRendererType: Shape.CurveRenderer

    ShapePath {
        strokeColor: root.kind === "shift" ? root.color : "transparent"
        strokeWidth: root.line
        joinStyle: ShapePath.RoundJoin
        fillColor: root.kind === "shift" && root.shift !== "off" ? root.color : "transparent"
        startX: root.s * 0.5
        startY: root.s * 0.1

        PathLine { x: root.s * 0.9; y: root.s * 0.5 }
        PathLine { x: root.s * 0.68; y: root.s * 0.5 }
        PathLine { x: root.s * 0.68; y: root.s * (root.shift === "locked" ? 0.72 : 0.86) }
        PathLine { x: root.s * 0.32; y: root.s * (root.shift === "locked" ? 0.72 : 0.86) }
        PathLine { x: root.s * 0.32; y: root.s * 0.5 }
        PathLine { x: root.s * 0.1; y: root.s * 0.5 }
        PathLine { x: root.s * 0.5; y: root.s * 0.1 }
    }

    ShapePath {
        strokeColor: root.kind === "shift" && root.shift === "locked" ? root.color : "transparent"
        strokeWidth: root.line
        capStyle: ShapePath.RoundCap
        fillColor: "transparent"
        startX: root.s * 0.32
        startY: root.s * 0.9

        PathLine { x: root.s * 0.68; y: root.s * 0.9 }
    }

    ShapePath {
        strokeColor: root.kind === "backspace" ? root.color : "transparent"
        strokeWidth: root.line
        joinStyle: ShapePath.RoundJoin
        fillColor: "transparent"
        startX: root.s * 0.34
        startY: root.s * 0.22

        PathLine { x: root.s * 0.94; y: root.s * 0.22 }
        PathLine { x: root.s * 0.94; y: root.s * 0.78 }
        PathLine { x: root.s * 0.34; y: root.s * 0.78 }
        PathLine { x: root.s * 0.06; y: root.s * 0.5 }
        PathLine { x: root.s * 0.34; y: root.s * 0.22 }
    }

    ShapePath {
        strokeColor: root.kind === "backspace" ? root.color : "transparent"
        strokeWidth: root.line
        capStyle: ShapePath.RoundCap
        fillColor: "transparent"
        startX: root.s * 0.5
        startY: root.s * 0.38

        PathLine { x: root.s * 0.74; y: root.s * 0.62 }
        PathMove { x: root.s * 0.74; y: root.s * 0.38 }
        PathLine { x: root.s * 0.5; y: root.s * 0.62 }
    }
}
