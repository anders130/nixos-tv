//! The Wayland side: the input method (text field state, the keyboard grab,
//! committed text) and the virtual keyboard (keys the board passes on or taps).

use crate::board::{Effect, Field};
use std::os::fd::AsFd;
use std::time::Instant;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop};
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_keyboard_grab_v2::{self, ZwpInputMethodKeyboardGrabV2},
    zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
    zwp_input_method_v2::{self, ZwpInputMethodV2},
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};

const PURPOSE_DIGITS: u32 = 2;
const PURPOSE_NUMBER: u32 = 3;
const PURPOSE_PHONE: u32 = 4;
const PURPOSE_PASSWORD: u32 = 8;
const PURPOSE_PIN: u32 = 9;
const HINT_HIDDEN_TEXT: u32 = 0x40;
const HINT_SENSITIVE_DATA: u32 = 0x80;
const CAUSE_INPUT_METHOD: u32 = 0;

/// What the input method saw, for the board.
#[derive(Debug)]
pub enum Event {
    Activate(Field),
    /// The field changed; `external` unless the keyboard caused it.
    Update {
        field: Field,
        external: bool,
    },
    Deactivate,
    Key {
        code: u32,
        pressed: bool,
    },
}

#[derive(Default)]
struct Pending {
    activate: bool,
    deactivate: bool,
    surrounding: Option<(String, usize)>,
    content: Option<(u32, u32)>,
    cause: Option<u32>,
}

pub struct Ime {
    qh: QueueHandle<Ime>,
    im: ZwpInputMethodV2,
    vk: ZwpVirtualKeyboardV1,
    grab: Option<ZwpInputMethodKeyboardGrabV2>,
    serial: u32,
    active: bool,
    /// The compositor relays the field's content type in this activation
    /// (it does only when the client set one in the same commit as enable).
    content_known: bool,
    pending: Pending,
    field: Field,
    keymap: bool,
    started: Instant,
    /// Keys per second and the delay before the first repeat, in ms.
    pub repeat: (i32, i32),
    pub unavailable: bool,
    pub events: Vec<Event>,
}

pub fn connect() -> Result<(Connection, EventQueue<Ime>, Ime), String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("wayland: {e}"))?;
    let (globals, queue) =
        registry_queue_init::<Ime>(&conn).map_err(|e| format!("wayland: {e}"))?;
    let qh = queue.handle();
    let seat: wl_seat::WlSeat = globals
        .bind(&qh, 1..=1, ())
        .map_err(|e| format!("no seat: {e}"))?;
    let ims: ZwpInputMethodManagerV2 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|e| format!("the compositor has no input method protocol: {e}"))?;
    let vks: ZwpVirtualKeyboardManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|e| format!("the compositor has no virtual keyboard protocol: {e}"))?;
    let im = ims.get_input_method(&seat, &qh, ());
    let vk = vks.create_virtual_keyboard(&seat, &qh, ());
    let ime = Ime {
        qh,
        im,
        vk,
        grab: None,
        serial: 0,
        active: false,
        content_known: false,
        pending: Pending::default(),
        field: Field::default(),
        keymap: false,
        started: Instant::now(),
        repeat: (25, 600),
        unavailable: false,
        events: Vec::new(),
    };
    Ok((conn, queue, ime))
}

impl Ime {
    fn time(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }

    pub fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::Grab => {
                if self.grab.is_none() {
                    self.grab = Some(self.im.grab_keyboard(&self.qh, ()));
                }
            }
            Effect::Ungrab => {
                if let Some(grab) = self.grab.take() {
                    grab.release();
                }
            }
            Effect::Commit(text) => {
                self.im.commit_string(text);
                self.im.commit(self.serial);
            }
            Effect::DeleteBack => {
                // One: the protocol counts bytes, GTK 3 (and so Flutter)
                // characters; the same for the ASCII a URL or name is made of.
                self.im.delete_surrounding_text(1, 0);
                self.im.commit(self.serial);
            }
            Effect::Tap(code) => {
                self.key(code, true);
                self.key(code, false);
            }
            Effect::Forward { code, pressed } => self.key(code, pressed),
        }
    }

    fn key(&self, code: u32, pressed: bool) {
        if self.keymap {
            let state = if pressed {
                wl_keyboard::KeyState::Pressed
            } else {
                wl_keyboard::KeyState::Released
            };
            self.vk.key(self.time(), code, state.into());
        }
    }

    fn done(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        let pending = std::mem::take(&mut self.pending);
        if pending.activate {
            self.field = Field::default();
            self.content_known = false;
        }
        if let Some((text, cursor)) = pending.surrounding {
            self.field.text = text;
            self.field.cursor = cursor;
            self.field.known = true;
        }
        if let Some((hint, purpose)) = pending.content {
            self.content_known = true;
            (self.field.secret, self.field.numeric) = kind(hint, purpose);
        } else if !self.content_known {
            // Without a content type it may be a password: mask the preview.
            self.field.secret = true;
            self.field.numeric = false;
        }
        if pending.activate {
            self.active = true;
            self.events.push(Event::Activate(self.field.clone()));
        } else if pending.deactivate {
            if self.active {
                self.active = false;
                self.events.push(Event::Deactivate);
            }
        } else if self.active {
            self.events.push(Event::Update {
                field: self.field.clone(),
                external: pending.cause != Some(CAUSE_INPUT_METHOD),
            });
        }
    }
}

/// Whether a field is secret (masked preview) and numeric (opens on the
/// digits), from its text-input content hint and purpose. Qt marks password
/// fields only with the sensitive-data hint.
pub fn kind(hint: u32, purpose: u32) -> (bool, bool) {
    let secret = matches!(purpose, PURPOSE_PASSWORD | PURPOSE_PIN)
        || hint & (HINT_HIDDEN_TEXT | HINT_SENSITIVE_DATA) != 0;
    let numeric = matches!(
        purpose,
        PURPOSE_DIGITS | PURPOSE_NUMBER | PURPOSE_PHONE | PURPOSE_PIN
    );
    (secret, numeric)
}

#[cfg(test)]
mod tests {
    use super::kind;

    #[test]
    fn content_types() {
        assert_eq!(kind(7, 0), (false, false), "Qt's plain TextInput");
        assert_eq!(kind(128, 0), (true, false), "Qt's password TextInput");
        assert_eq!(kind(0, 8), (true, false));
        assert_eq!(kind(0x40, 0), (true, false));
        assert_eq!(kind(0, 9), (true, true));
        assert_eq!(kind(0, 4), (false, true));
    }
}

fn raw<T: Into<u32>>(value: WEnum<T>) -> u32 {
    match value {
        WEnum::Value(v) => v.into(),
        WEnum::Unknown(u) => u,
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Ime {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Ime: ignore wl_seat::WlSeat);
delegate_noop!(Ime: ZwpInputMethodManagerV2);
delegate_noop!(Ime: ZwpVirtualKeyboardManagerV1);
delegate_noop!(Ime: ZwpVirtualKeyboardV1);

impl Dispatch<ZwpInputMethodV2, ()> for Ime {
    fn event(
        state: &mut Self,
        _: &ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_input_method_v2::Event as E;
        match event {
            E::Activate => {
                state.pending = Pending {
                    activate: true,
                    ..Pending::default()
                };
            }
            E::Deactivate => {
                state.pending.activate = false;
                state.pending.deactivate = true;
            }
            E::SurroundingText { text, cursor, .. } => {
                state.pending.surrounding = Some((text, cursor as usize));
            }
            E::ContentType { hint, purpose } => {
                state.pending.content = Some((raw(hint), raw(purpose)));
            }
            E::TextChangeCause { cause } => state.pending.cause = Some(raw(cause)),
            E::Done => state.done(),
            E::Unavailable => state.unavailable = true,
            _ => {}
        }
    }
}

impl Dispatch<ZwpInputMethodKeyboardGrabV2, ()> for Ime {
    fn event(
        state: &mut Self,
        _: &ZwpInputMethodKeyboardGrabV2,
        event: zwp_input_method_keyboard_grab_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_input_method_keyboard_grab_v2::Event as E;
        match event {
            E::Keymap { format, fd, size } => {
                state.vk.keymap(raw(format), fd.as_fd(), size);
                state.keymap = true;
            }
            E::Key { key, state: s, .. } => {
                let pressed = matches!(s, WEnum::Value(wl_keyboard::KeyState::Pressed));
                state.events.push(Event::Key { code: key, pressed });
            }
            E::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if state.keymap {
                    state
                        .vk
                        .modifiers(mods_depressed, mods_latched, mods_locked, group);
                }
            }
            E::RepeatInfo { rate, delay } => state.repeat = (rate, delay),
            _ => {}
        }
    }
}
