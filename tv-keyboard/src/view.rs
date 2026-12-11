//! What the shell draws: the protocol messages (JSON lines, version 1).

use crate::board::{Board, Mode, Shift};
use crate::layout::{Action, Layer};
use serde::Serialize;
use serde_json::{Value, json};

pub const VERSION: u32 = 1;

#[derive(Serialize)]
struct KeyView {
    label: String,
    kind: &'static str,
    width: f32,
}

#[derive(Serialize)]
struct RowView {
    offset: f32,
    keys: Vec<KeyView>,
}

fn key(board: &Board, action: Action, width: f32) -> KeyView {
    let layout = board.layout();
    let upper = board.shift() != Shift::Off;
    let (kind, label) = match action {
        Action::Char(c) if upper => ("char", crate::board::upper(c).unwrap_or(c).to_string()),
        Action::Char(c) => ("char", c.to_string()),
        Action::Shift => ("shift", String::new()),
        Action::Switch(Layer::Symbols) => ("switch", "?123".into()),
        Action::Switch(Layer::Letters) => ("switch", "ABC".into()),
        Action::Backspace => ("backspace", String::new()),
        Action::Space => ("space", layout.language.into()),
        Action::Enter => ("enter", layout.done.into()),
    };
    KeyView { label, kind, width }
}

fn masked(text: &str) -> String {
    "•".repeat(text.chars().count())
}

/// The whole keyboard as the shell draws it.
pub fn state(board: &Board) -> Value {
    let layout = board.layout();
    let layer = board.layer();
    let rows: Vec<RowView> = layout
        .rows(layer)
        .iter()
        .enumerate()
        .map(|(i, keys)| RowView {
            offset: layout.offset(layer, i),
            keys: keys.iter().map(|k| key(board, k.action, k.width)).collect(),
        })
        .collect();
    let field = board.field();
    let (text, cursor) = board.preview();
    let cursor = (0..=cursor.min(text.len()))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0);
    let (before, after) = text.split_at(cursor);
    let (before, after) = if board.quiet() {
        (String::new(), String::new())
    } else if field.secret {
        (masked(before), masked(after))
    } else {
        (before.to_string(), after.to_string())
    };
    json!({
        "type": "state",
        "visible": board.mode() == Mode::Shown,
        "mode": board.mode(),
        "layout": layout.name,
        "layer": layer,
        "shift": board.shift(),
        "columns": layout.columns,
        "focus": [board.focus().0, board.focus().1],
        "rows": rows,
        "preview": {
            "known": field.known,
            "hidden": board.quiet(),
            "secret": field.secret,
            "before": before,
            "after": after,
        },
    })
}

pub fn hello() -> Value {
    json!({"type": "hello", "version": VERSION})
}

/// Theme and sizes from the configuration, passed through to the shell.
pub fn look(config: &Value) -> Value {
    json!({
        "type": "look",
        "theme": config.get("theme").cloned().unwrap_or(Value::Null),
        "size": config.get("size").cloned().unwrap_or(Value::Null),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Field;
    use crate::keys;
    use crate::layout::Layout;

    fn shown(field: Field) -> Board {
        let mut b = Board::new(Layout::named("us").unwrap());
        b.set_panel(true);
        b.activate(field);
        b
    }

    #[test]
    fn describes_rows_focus_and_mode() {
        let b = shown(Field::default());
        let s = state(&b);
        assert_eq!(s["visible"], true);
        assert_eq!(s["mode"], "shown");
        assert_eq!(s["layer"], "letters");
        assert_eq!(s["focus"], json!([0, 0]));
        assert_eq!(s["rows"].as_array().unwrap().len(), 4);
        assert_eq!(s["rows"][0]["keys"][0]["label"], "q");
        assert_eq!(s["rows"][1]["offset"], 0.5);
        assert_eq!(s["rows"][2]["keys"][0]["kind"], "shift");
        assert_eq!(s["rows"][3]["keys"][0]["label"], "?123");
        assert_eq!(s["rows"][3]["keys"][2]["label"], "English");
        assert_eq!(s["rows"][3]["keys"][4]["label"], "Done");
    }

    #[test]
    fn shift_uppercases_labels() {
        let mut b = shown(Field::default());
        b.key(keys::DOWN, true);
        b.key(keys::DOWN, true);
        b.key(keys::ENTER, true);
        let s = state(&b);
        assert_eq!(s["shift"], "once");
        assert_eq!(s["rows"][0]["keys"][0]["label"], "Q");
    }

    #[test]
    fn preview_splits_at_the_cursor_and_masks_secrets() {
        let field = Field {
            text: "grüß".into(),
            cursor: 3,
            known: true,
            ..Field::default()
        };
        let s = state(&shown(field.clone()));
        assert_eq!(s["preview"]["before"], "gr");
        assert_eq!(s["preview"]["after"], "üß");
        let s = state(&shown(Field {
            secret: true,
            ..field
        }));
        assert_eq!(s["preview"]["before"], "••");
        assert_eq!(s["preview"]["after"], "••");
    }

    #[test]
    fn preview_echoes_typing_when_the_field_sends_no_text() {
        let mut b = shown(Field::default());
        b.press(0, 0);
        b.press(0, 1);
        b.press(2, 8);
        b.press(3, 2);
        let s = state(&b);
        assert_eq!(s["preview"]["before"], "q ");
        assert_eq!(s["preview"]["known"], false);
        let app = Field {
            text: "app".into(),
            cursor: 1,
            known: true,
            ..Field::default()
        };
        b.update(app.clone(), false);
        assert_eq!(state(&b)["preview"]["before"], "q ", "our own change");
        b.update(app, true);
        assert_eq!(state(&b)["preview"]["before"], "a");
        assert_eq!(state(&b)["preview"]["after"], "pp");
        b.deactivate();
        b.activate(Field::default());
        assert_eq!(state(&b)["preview"]["before"], "");
    }

    #[test]
    fn preview_edits_at_the_cursor_of_a_known_field() {
        let mut b = shown(Field {
            text: "grüß".into(),
            cursor: 4,
            known: true,
            ..Field::default()
        });
        b.press(0, 2);
        assert_eq!(state(&b)["preview"]["before"], "grüe");
        let (_, backspace) = b.layout().find(Action::Backspace).unwrap();
        b.press(backspace.0, backspace.1);
        b.press(backspace.0, backspace.1);
        let s = state(&b);
        assert_eq!(s["preview"]["before"], "gr");
        assert_eq!(s["preview"]["after"], "ß");
    }

    #[test]
    fn a_quiet_app_gets_no_preview_until_the_field_is_left() {
        let mut b = Board::new(Layout::named("us").unwrap());
        b.set_panel(true);
        b.set_quiet(true);
        b.activate(Field {
            text: "stale".into(),
            cursor: 5,
            known: true,
            ..Field::default()
        });
        b.press(0, 0);
        let s = state(&b);
        assert_eq!(s["preview"]["hidden"], true);
        assert_eq!(s["preview"]["before"], "");
        assert_eq!(s["preview"]["after"], "");
        b.deactivate();
        assert_eq!(state(&b)["preview"]["hidden"], false);
    }

    #[test]
    fn hidden_when_dismissed() {
        let mut b = shown(Field::default());
        b.key(keys::ESC, true);
        assert_eq!(state(&b)["visible"], false);
        assert_eq!(state(&b)["mode"], "dismissed");
    }

    #[test]
    fn look_passes_theme_and_size_through() {
        let config = json!({"layout": "us", "theme": {"font": "Inter"}, "size": {"key": 72}});
        let l = look(&config);
        assert_eq!(l["theme"]["font"], "Inter");
        assert_eq!(l["size"]["key"], 72);
    }
}
