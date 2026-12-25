//! The keyboard's state machine, free of Wayland: what a key or a change of
//! the text field does, as a list of effects for the protocol side.

use crate::keys;
use crate::layout::{Action, Direction, Layer, Layout};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// No text field has focus, or no panel can draw the keyboard; keys
    /// are not intercepted.
    Off,
    /// The keyboard is on screen and takes the D-pad.
    Shown,
    /// A field has focus but Back closed the keyboard; OK opens it again.
    Dismissed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Shift {
    Off,
    Once,
    Locked,
}

/// What the focused text field told us about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub text: String,
    /// Byte offset of the cursor in `text`.
    pub cursor: usize,
    /// The client sends its text (not every toolkit does).
    pub known: bool,
    pub secret: bool,
    pub numeric: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Grab,
    Ungrab,
    Commit(String),
    /// Press and release a key through the virtual keyboard.
    Tap(u32),
    /// Delete the character before the cursor through the input method,
    /// for apps that take a Backspace key as Back.
    DeleteBack,
    /// Pass a key the keyboard does not use on to the app.
    Forward {
        code: u32,
        pressed: bool,
    },
}

pub struct Board {
    layout: Layout,
    mode: Mode,
    /// A text field has focus (whether or not the keyboard is drawn).
    active: bool,
    /// A shell is connected and ready to draw the keyboard.
    panel: bool,
    layer: Layer,
    shift: Shift,
    focus: (usize, usize),
    /// The column a run of Up/Down presses aims at.
    aim: Option<f32>,
    field: Field,
    /// The preview: the field's text and cursor, edited as the keyboard
    /// types (clients report their text late, or not at all).
    draft: String,
    cursor: usize,
    /// Dismissed, and a key went to the app that may have moved its focus.
    wandered: bool,
    /// The focused app is one whose text must not be previewed.
    quiet: bool,
    /// The focused app takes a Backspace key as Back: deleting goes
    /// through the input method.
    no_backspace: bool,
    /// OK held while wandered: a tap goes to the app, a long press reopens.
    held_ok: Option<u32>,
    forwarded: Vec<u32>,
}

impl Board {
    pub fn new(layout: Layout) -> Board {
        Board {
            layout,
            mode: Mode::Off,
            active: false,
            panel: false,
            layer: Layer::Letters,
            shift: Shift::Off,
            focus: (0, 0),
            aim: None,
            field: Field::default(),
            draft: String::new(),
            cursor: 0,
            wandered: false,
            quiet: false,
            no_backspace: false,
            held_ok: None,
            forwarded: Vec::new(),
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn layer(&self) -> Layer {
        self.layer
    }

    pub fn shift(&self) -> Shift {
        self.shift
    }

    pub fn focus(&self) -> (usize, usize) {
        self.focus
    }

    pub fn field(&self) -> &Field {
        &self.field
    }

    /// The text to preview and the byte offset of the cursor in it.
    pub fn preview(&self) -> (&str, usize) {
        (&self.draft, self.cursor)
    }

    /// Whether the preview is hidden for the focused app.
    pub fn quiet(&self) -> bool {
        self.quiet
    }

    /// Hides the preview for the app the next field belongs to (set before
    /// `activate`; kept until the field is left).
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    /// An OK press is waiting to become a tap or a long press.
    pub fn holding(&self) -> Option<u32> {
        self.held_ok
    }

    /// The next field belongs to an app that takes a Backspace key as Back
    /// (set before `activate`; kept until the field is left).
    pub fn set_no_backspace(&mut self, no_backspace: bool) {
        self.no_backspace = no_backspace;
    }

    /// What deleting the character before the cursor sends.
    fn delete(&mut self) -> Vec<Effect> {
        self.delete_back();
        if self.no_backspace {
            vec![Effect::DeleteBack]
        } else {
            vec![Effect::Tap(keys::BACKSPACE)]
        }
    }

    fn take_text(&mut self) {
        if self.field.known {
            self.draft = self.field.text.clone();
            self.cursor = self.field.cursor.min(self.draft.len());
            while !self.draft.is_char_boundary(self.cursor) {
                self.cursor -= 1;
            }
        } else {
            self.draft.clear();
            self.cursor = 0;
        }
    }

    fn insert(&mut self, text: &str) {
        self.draft.insert_str(self.cursor, text);
        self.cursor += text.len();
    }

    fn delete_back(&mut self) {
        if let Some(c) = self.draft[..self.cursor].chars().next_back() {
            self.cursor -= c.len_utf8();
            self.draft.remove(self.cursor);
        }
    }

    fn pick_layer(&mut self) {
        self.layer = if self.field.numeric {
            Layer::Symbols
        } else {
            Layer::Letters
        };
        self.focus = (0, 0);
        self.aim = None;
    }

    /// Whether a shell is ready to draw. Without one the keyboard lets go
    /// of the keys (the field keeps them); it comes back when one connects.
    pub fn set_panel(&mut self, panel: bool) -> Vec<Effect> {
        if panel == self.panel {
            return vec![];
        }
        self.panel = panel;
        if panel && self.active {
            self.open()
        } else if !panel {
            self.release()
        } else {
            vec![]
        }
    }

    /// Shows the keyboard for a newly focused field.
    fn open(&mut self) -> Vec<Effect> {
        self.pick_layer();
        self.shift = Shift::Off;
        self.take_text();
        self.mode = Mode::Shown;
        self.wandered = false;
        self.held_ok = None;
        vec![Effect::Grab]
    }

    /// Lets go of the keys, releasing what the app still sees pressed.
    fn release(&mut self) -> Vec<Effect> {
        if self.mode == Mode::Off {
            return vec![];
        }
        self.mode = Mode::Off;
        self.held_ok = None;
        let mut effects: Vec<Effect> = self
            .forwarded
            .drain(..)
            .map(|code| Effect::Forward {
                code,
                pressed: false,
            })
            .collect();
        effects.push(Effect::Ungrab);
        effects
    }

    /// A text field took focus, or asked for the keyboard again. It may be
    /// another field than before, so its text (or none) replaces the
    /// preview.
    pub fn activate(&mut self, field: Field) -> Vec<Effect> {
        self.active = true;
        let numeric = self.field.numeric != field.numeric;
        self.field = field;
        if !self.panel {
            return vec![];
        }
        if self.mode == Mode::Off {
            return self.open();
        }
        self.take_text();
        if numeric {
            self.pick_layer();
        }
        self.mode = Mode::Shown;
        self.wandered = false;
        self.held_ok = None;
        vec![]
    }

    /// The field's state changed. Its text is taken over for changes the
    /// keyboard did not make (`external`; a client answering a commit may
    /// still report the text from before it), and always when the field
    /// turned into another kind (a password field must not show the text
    /// typed before). An outside change also means the field is still
    /// there, so OK opens the keyboard again.
    pub fn update(&mut self, field: Field, external: bool) {
        let kind = field.secret != self.field.secret || field.numeric != self.field.numeric;
        let numeric = field.numeric != self.field.numeric;
        let changed = field != self.field;
        self.field = field;
        if kind || (external && self.field.known) {
            self.take_text();
        }
        if numeric && self.mode != Mode::Off {
            self.pick_layer();
        }
        if external && changed {
            self.wandered = false;
        }
    }

    /// The field lost focus: let go of the keyboard.
    pub fn deactivate(&mut self) -> Vec<Effect> {
        self.active = false;
        self.field = Field::default();
        self.draft.clear();
        self.cursor = 0;
        self.quiet = false;
        self.no_backspace = false;
        self.release()
    }

    /// A key from the grab.
    pub fn key(&mut self, code: u32, pressed: bool) -> Vec<Effect> {
        if !pressed {
            if self.held_ok == Some(code) {
                self.held_ok = None;
                return vec![
                    Effect::Forward {
                        code,
                        pressed: true,
                    },
                    Effect::Forward {
                        code,
                        pressed: false,
                    },
                ];
            }
            return match self.forwarded.iter().position(|&c| c == code) {
                Some(i) => {
                    self.forwarded.remove(i);
                    vec![Effect::Forward {
                        code,
                        pressed: false,
                    }]
                }
                None => vec![],
            };
        }
        if self.no_backspace && code == keys::BACKSPACE && self.mode != Mode::Off {
            return self.delete();
        }
        match self.mode {
            Mode::Off => self.forward(code),
            Mode::Shown => {
                if let Some(direction) = direction(code) {
                    self.step(direction);
                    vec![]
                } else if keys::is_ok(code) {
                    self.press_focused()
                } else if keys::is_back(code) {
                    self.mode = Mode::Dismissed;
                    vec![]
                } else {
                    self.forward(code)
                }
            }
            Mode::Dismissed => {
                if keys::is_ok(code) && !self.wandered {
                    self.mode = Mode::Shown;
                    vec![]
                } else if keys::is_ok(code) {
                    self.held_ok = Some(code);
                    vec![]
                } else {
                    self.wandered |= wanders(code);
                    self.forward(code)
                }
            }
        }
    }

    /// OK has been held long enough: it opens the keyboard even after the
    /// user wandered (a field the toolkit did not report as left).
    pub fn long_press(&mut self) {
        if self.held_ok.take().is_some() && self.mode == Mode::Dismissed {
            self.mode = Mode::Shown;
            self.wandered = false;
        }
    }

    /// A key clicked with the pointer.
    pub fn press(&mut self, row: usize, col: usize) -> Vec<Effect> {
        if self.mode != Mode::Shown || self.layout.key(self.layer, (row, col)).is_none() {
            return vec![];
        }
        self.focus = (row, col);
        self.aim = None;
        self.press_focused()
    }

    /// Text sent from the phone: typed into the focused field as if it came
    /// from the keys, then Return when `enter` (like Done). `None` when no
    /// field has focus.
    pub fn paste(&mut self, text: &str, enter: bool) -> Option<Vec<Effect>> {
        if !self.active {
            return None;
        }
        let mut effects = Vec::new();
        if !text.is_empty() {
            self.insert(text);
            effects.push(Effect::Commit(text.to_owned()));
        }
        if enter {
            if self.mode == Mode::Shown {
                self.mode = Mode::Dismissed;
            }
            effects.push(Effect::Tap(keys::ENTER));
        }
        Some(effects)
    }

    /// Whether holding `code` repeats it: D-pad moves, OK on ⌫, and the
    /// Backspace the keyboard deletes with itself.
    pub fn repeats(&self, code: u32) -> bool {
        if self.no_backspace && code == keys::BACKSPACE && self.mode != Mode::Off {
            return true;
        }
        self.mode == Mode::Shown
            && (direction(code).is_some()
                || (keys::is_ok(code) && self.focused_action() == Some(Action::Backspace)))
    }

    fn focused_action(&self) -> Option<Action> {
        self.layout.key(self.layer, self.focus).map(|k| k.action)
    }

    fn forward(&mut self, code: u32) -> Vec<Effect> {
        if !self.forwarded.contains(&code) {
            self.forwarded.push(code);
        }
        vec![Effect::Forward {
            code,
            pressed: true,
        }]
    }

    fn step(&mut self, direction: Direction) {
        let x = match direction {
            Direction::Up | Direction::Down => *self
                .aim
                .get_or_insert_with(|| self.layout.center(self.layer, self.focus)),
            Direction::Left | Direction::Right => {
                self.aim = None;
                0.0
            }
        };
        self.focus = self.layout.step(self.layer, self.focus, direction, x);
    }

    fn press_focused(&mut self) -> Vec<Effect> {
        self.aim = None;
        let Some(action) = self.focused_action() else {
            return vec![];
        };
        match action {
            Action::Char(c) => {
                let text = match (self.shift, upper(c)) {
                    (Shift::Off, _) | (_, None) => c.to_string(),
                    (_, Some(u)) => {
                        if self.shift == Shift::Once {
                            self.shift = Shift::Off;
                        }
                        u.to_string()
                    }
                };
                self.insert(&text);
                vec![Effect::Commit(text)]
            }
            Action::Space => {
                self.insert(" ");
                vec![Effect::Commit(" ".into())]
            }
            Action::Backspace => self.delete(),
            Action::Enter => {
                self.mode = Mode::Dismissed;
                vec![Effect::Tap(keys::ENTER)]
            }
            Action::Shift => {
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once => Shift::Locked,
                    Shift::Locked => Shift::Off,
                };
                vec![]
            }
            Action::Switch(layer) => {
                let back = match layer {
                    Layer::Letters => Layer::Symbols,
                    Layer::Symbols => Layer::Letters,
                };
                self.layer = layer;
                if let Some((_, at)) = self.layout.find(Action::Switch(back)) {
                    self.focus = at;
                }
                vec![]
            }
        }
    }
}

/// The capital of a letter, when it has a single-character one. Shift
/// leaves everything else alone (digits, symbols, and ß, whose capital is
/// "SS"), and a one-shot Shift stays armed for the next letter.
pub fn upper(c: char) -> Option<char> {
    let mut capitals = c.to_uppercase();
    match (capitals.next(), capitals.next()) {
        (Some(u), None) if u != c => Some(u),
        _ => None,
    }
}

/// Keys that usually take the focus off a field (or leave the page). Some
/// toolkits (Qt Quick) keep text input enabled when the focus moves to a
/// widget without text in the same window, so after one of these a tap on
/// OK goes to the app; holding OK still opens the keyboard.
fn wanders(code: u32) -> bool {
    matches!(code, keys::UP | keys::DOWN) || keys::is_back(code)
}

fn direction(code: u32) -> Option<Direction> {
    match code {
        keys::UP => Some(Direction::Up),
        keys::DOWN => Some(Direction::Down),
        keys::LEFT => Some(Direction::Left),
        keys::RIGHT => Some(Direction::Right),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::*;

    fn board() -> Board {
        let mut b = Board::new(Layout::us());
        b.set_panel(true);
        b
    }

    fn shown() -> Board {
        let mut b = board();
        assert_eq!(b.activate(Field::default()), vec![Effect::Grab]);
        b
    }

    fn tap(b: &mut Board, code: u32) -> Vec<Effect> {
        let mut effects = b.key(code, true);
        effects.extend(b.key(code, false));
        effects
    }

    /// Types `text` the way a person does: walks to each key and presses OK.
    fn type_text(b: &mut Board, text: &str) -> String {
        let mut typed = String::new();
        for c in text.chars() {
            let wanted = if c == ' ' {
                Action::Space
            } else {
                Action::Char(c)
            };
            let (layer, at) = b.layout().find(wanted).unwrap();
            if layer != b.layer() {
                let (_, switch) = b.layout().find(Action::Switch(layer)).unwrap();
                walk(b, switch);
                tap(b, ENTER);
            }
            walk(b, at);
            for effect in tap(b, ENTER) {
                if let Effect::Commit(s) = effect {
                    typed.push_str(&s);
                }
            }
        }
        typed
    }

    fn walk(b: &mut Board, (row, col): (usize, usize)) {
        for _ in 0..20 {
            let (r, c) = b.focus();
            let code = if r > row {
                UP
            } else if r < row {
                DOWN
            } else if c > col {
                LEFT
            } else if c < col {
                RIGHT
            } else {
                return;
            };
            tap(b, code);
        }
        panic!("could not reach {row},{col}");
    }

    #[test]
    fn starts_off_and_passes_stray_keys_on() {
        let mut b = board();
        assert_eq!(b.mode(), Mode::Off);
        assert_eq!(
            tap(&mut b, DOWN),
            vec![
                Effect::Forward {
                    code: DOWN,
                    pressed: true
                },
                Effect::Forward {
                    code: DOWN,
                    pressed: false
                }
            ]
        );
        assert!(b.deactivate().is_empty());
    }

    #[test]
    fn no_panel_no_grab_until_a_panel_is_ready() {
        let mut b = Board::new(Layout::us());
        assert!(b.activate(Field::default()).is_empty());
        assert_eq!(b.mode(), Mode::Off);
        assert_eq!(b.set_panel(true), vec![Effect::Grab]);
        assert_eq!(b.mode(), Mode::Shown);
        tap(&mut b, ESC);
        b.key(DOWN, true);
        assert_eq!(
            b.set_panel(false),
            vec![
                Effect::Forward {
                    code: DOWN,
                    pressed: false
                },
                Effect::Ungrab
            ]
        );
        assert_eq!(b.mode(), Mode::Off);
        assert!(b.set_panel(false).is_empty());
        b.deactivate();
        assert!(b.set_panel(true).is_empty(), "no field, no grab");
    }

    #[test]
    fn a_password_never_shows_in_the_next_fields_preview() {
        let mut b = shown();
        b.update(
            Field {
                secret: true,
                ..Field::default()
            },
            false,
        );
        type_text(&mut b, "pw");
        assert_eq!(b.preview().0, "pw");
        tap(&mut b, ESC);
        b.activate(Field::default());
        assert_eq!(b.preview(), ("", 0));
        type_text(&mut b, "ab");
        b.update(
            Field {
                secret: true,
                ..Field::default()
            },
            false,
        );
        assert_eq!(b.preview(), ("", 0), "turning secret clears the preview");
    }

    #[test]
    fn a_field_turning_numeric_picks_the_digits() {
        let mut b = shown();
        tap(&mut b, RIGHT);
        b.update(
            Field {
                numeric: true,
                ..Field::default()
            },
            true,
        );
        assert_eq!(b.layer(), Layer::Symbols);
        assert_eq!(b.focus(), (0, 0));
        b.activate(Field::default());
        assert_eq!(b.layer(), Layer::Letters);
    }

    #[test]
    fn shift_skips_eszett_and_symbols() {
        let mut b = Board::new(crate::layout::tests::de());
        b.set_panel(true);
        b.activate(Field::default());
        let (_, shift) = b.layout().find(Action::Shift).unwrap();
        walk(&mut b, shift);
        tap(&mut b, ENTER);
        assert_eq!(type_text(&mut b, "ß4a"), "ß4A");
        assert_eq!(b.shift(), Shift::Off);
        assert_eq!(upper('ß'), None);
        assert_eq!(upper('ü'), Some('Ü'));
    }

    #[test]
    fn a_field_shows_the_keyboard_and_grabs_once() {
        let mut b = shown();
        assert_eq!(b.mode(), Mode::Shown);
        assert!(b.activate(Field::default()).is_empty());
        assert_eq!(b.deactivate(), vec![Effect::Ungrab]);
        assert_eq!(b.mode(), Mode::Off);
    }

    #[test]
    fn types_hello_42() {
        let mut b = shown();
        assert_eq!(type_text(&mut b, "hello 42"), "hello 42");
        assert_eq!(b.layer(), Layer::Symbols);
    }

    #[test]
    fn types_german_letters() {
        let mut b = Board::new(crate::layout::tests::de());
        b.set_panel(true);
        b.activate(Field::default());
        assert_eq!(type_text(&mut b, "grüße"), "grüße");
    }

    #[test]
    fn shift_once_then_lock_then_off() {
        let mut b = shown();
        let (_, shift) = b.layout().find(Action::Shift).unwrap();
        walk(&mut b, shift);
        tap(&mut b, ENTER);
        assert_eq!(b.shift(), Shift::Once);
        assert_eq!(type_text(&mut b, "ab"), "Ab");
        assert_eq!(b.shift(), Shift::Off);
        walk(&mut b, shift);
        tap(&mut b, ENTER);
        tap(&mut b, ENTER);
        assert_eq!(b.shift(), Shift::Locked);
        assert_eq!(type_text(&mut b, "ab"), "AB");
        walk(&mut b, shift);
        tap(&mut b, ENTER);
        assert_eq!(b.shift(), Shift::Off);
    }

    #[test]
    fn backspace_and_done_are_key_taps() {
        let mut b = shown();
        let (_, backspace) = b.layout().find(Action::Backspace).unwrap();
        walk(&mut b, backspace);
        assert!(b.repeats(ENTER));
        assert_eq!(tap(&mut b, ENTER), vec![Effect::Tap(BACKSPACE)]);
        let (_, done) = b.layout().find(Action::Enter).unwrap();
        walk(&mut b, done);
        assert!(!b.repeats(ENTER));
        assert_eq!(tap(&mut b, ENTER), vec![Effect::Tap(ENTER)]);
        assert_eq!(b.mode(), Mode::Dismissed);
    }

    #[test]
    fn without_backspace_deleting_goes_through_the_input_method() {
        let mut b = board();
        b.set_no_backspace(true);
        b.activate(Field::default());
        type_text(&mut b, "ab");
        let (_, backspace) = b.layout().find(Action::Backspace).unwrap();
        walk(&mut b, backspace);
        assert_eq!(tap(&mut b, ENTER), vec![Effect::DeleteBack]);
        assert_eq!(b.preview(), ("a", 1));
        // A real keyboard's Backspace, shown or dismissed, and repeated.
        assert!(b.repeats(BACKSPACE));
        assert_eq!(tap(&mut b, BACKSPACE), vec![Effect::DeleteBack]);
        assert_eq!(b.preview(), ("", 0));
        tap(&mut b, ESC);
        assert_eq!(b.mode(), Mode::Dismissed);
        assert_eq!(tap(&mut b, BACKSPACE), vec![Effect::DeleteBack]);
        // Other apps get the key; the next field starts over.
        b.deactivate();
        b.activate(Field::default());
        assert_eq!(
            tap(&mut b, BACKSPACE).len(),
            2,
            "forwarded press and release"
        );
    }

    #[test]
    fn back_dismisses_ok_reopens_and_back_again_reaches_the_app() {
        let mut b = shown();
        tap(&mut b, RIGHT);
        assert!(tap(&mut b, ESC).is_empty());
        assert_eq!(b.mode(), Mode::Dismissed);
        assert!(tap(&mut b, ENTER).is_empty());
        assert_eq!(b.mode(), Mode::Shown);
        assert_eq!(b.focus(), (0, 1), "reopening keeps the highlight");
        tap(&mut b, ESC);
        assert_eq!(
            tap(&mut b, ESC),
            vec![
                Effect::Forward {
                    code: ESC,
                    pressed: true
                },
                Effect::Forward {
                    code: ESC,
                    pressed: false
                }
            ]
        );
        assert!(!b.repeats(DOWN));
    }

    #[test]
    fn arrows_go_to_the_app_when_dismissed() {
        let mut b = shown();
        tap(&mut b, ESC);
        assert_eq!(
            b.key(DOWN, true),
            vec![Effect::Forward {
                code: DOWN,
                pressed: true
            }]
        );
        assert_eq!(b.focus(), (0, 0));
    }

    #[test]
    fn after_up_or_down_a_tap_on_ok_goes_to_the_app_and_a_long_press_reopens() {
        let mut b = shown();
        tap(&mut b, ESC);
        tap(&mut b, LEFT);
        tap(&mut b, ENTER);
        assert_eq!(b.mode(), Mode::Shown, "Left stays in the field");
        tap(&mut b, ESC);
        tap(&mut b, DOWN);
        assert!(b.key(ENTER, true).is_empty());
        assert_eq!(b.holding(), Some(ENTER));
        assert_eq!(
            b.key(ENTER, false),
            vec![
                Effect::Forward {
                    code: ENTER,
                    pressed: true
                },
                Effect::Forward {
                    code: ENTER,
                    pressed: false
                }
            ]
        );
        assert_eq!(b.mode(), Mode::Dismissed);
        tap(&mut b, UP);
        b.key(ENTER, true);
        b.long_press();
        assert_eq!(b.mode(), Mode::Shown, "holding OK reopens");
        assert!(b.key(ENTER, false).is_empty());
        tap(&mut b, ESC);
        tap(&mut b, BACK);
        assert!(b.activate(Field::default()).is_empty());
        assert_eq!(b.mode(), Mode::Shown);
        tap(&mut b, ESC);
        assert!(tap(&mut b, ENTER).is_empty());
        assert_eq!(b.mode(), Mode::Shown);
    }

    #[test]
    fn an_outside_change_of_the_field_lets_ok_reopen() {
        let mut b = shown();
        tap(&mut b, ESC);
        tap(&mut b, DOWN);
        b.update(Field::default(), true);
        b.key(ENTER, true);
        assert_eq!(b.holding(), Some(ENTER), "nothing changed: still wandered");
        b.key(ENTER, false);
        b.update(
            Field {
                secret: true,
                ..Field::default()
            },
            true,
        );
        assert!(tap(&mut b, ENTER).is_empty());
        assert_eq!(b.mode(), Mode::Shown);
    }

    #[test]
    fn a_held_forwarded_key_is_released_when_the_field_goes() {
        let mut b = shown();
        tap(&mut b, ESC);
        b.key(DOWN, true);
        assert_eq!(
            b.deactivate(),
            vec![
                Effect::Forward {
                    code: DOWN,
                    pressed: false
                },
                Effect::Ungrab
            ]
        );
        assert!(b.key(DOWN, false).is_empty());
    }

    #[test]
    fn other_keys_pass_through_while_shown() {
        let mut b = shown();
        let a = 30;
        assert_eq!(
            tap(&mut b, a),
            vec![
                Effect::Forward {
                    code: a,
                    pressed: true
                },
                Effect::Forward {
                    code: a,
                    pressed: false
                }
            ]
        );
        assert!(b.repeats(UP));
        assert!(!b.repeats(a));
    }

    #[test]
    fn a_key_pressed_while_shown_is_not_released_to_the_app() {
        let mut b = shown();
        b.key(ENTER, true);
        tap(&mut b, ESC);
        assert!(b.key(ENTER, false).is_empty());
    }

    #[test]
    fn numeric_fields_open_on_symbols_and_switch_back() {
        let mut b = board();
        b.activate(Field {
            numeric: true,
            ..Field::default()
        });
        assert_eq!(b.layer(), Layer::Symbols);
        let (_, abc) = b.layout().find(Action::Switch(Layer::Letters)).unwrap();
        walk(&mut b, abc);
        tap(&mut b, ENTER);
        assert_eq!(b.layer(), Layer::Letters);
        let (_, symbols) = b.layout().find(Action::Switch(Layer::Symbols)).unwrap();
        assert_eq!(b.focus(), symbols);
    }

    #[test]
    fn up_and_down_return_to_the_same_key() {
        let mut b = shown();
        let (_, n) = b.layout().find(Action::Char('n')).unwrap();
        walk(&mut b, n);
        tap(&mut b, DOWN);
        assert_eq!(
            b.layout().key(b.layer(), b.focus()).unwrap().action,
            Action::Space
        );
        tap(&mut b, UP);
        assert_eq!(b.focus(), n);
    }

    #[test]
    fn pointer_presses_type_only_when_shown() {
        let mut b = board();
        assert!(b.press(0, 0).is_empty());
        b.activate(Field::default());
        assert_eq!(b.press(0, 1), vec![Effect::Commit("w".into())]);
        assert!(b.press(9, 9).is_empty());
    }

    #[test]
    fn pasted_text_types_into_a_focused_field_only() {
        let mut b = board();
        assert_eq!(b.paste("secret", false), None, "no field");
        b.activate(Field::default());
        assert_eq!(
            b.paste("pa ss", false),
            Some(vec![Effect::Commit("pa ss".into())])
        );
        assert_eq!(b.preview(), ("pa ss", 5));
        assert_eq!(b.mode(), Mode::Shown);
        assert_eq!(
            b.paste("!", true),
            Some(vec![Effect::Commit("!".into()), Effect::Tap(ENTER)])
        );
        assert_eq!(b.mode(), Mode::Dismissed, "Enter closes it like Done");
        assert_eq!(b.paste("", true), Some(vec![Effect::Tap(ENTER)]));
        b.deactivate();
        assert_eq!(b.paste("x", false), None);
    }
}
