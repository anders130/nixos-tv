//! The TV's own remote over HDMI-CEC: `<User Control Pressed>` and
//! `<User Control Released>` become the keys the USB remote sends, on a
//! uinput keyboard with the remote's id, so keyd maps them like the remote's
//! own (Back: tap Escape, hold Home). A TV repeats the press while a button
//! is held; without a repeat or a release the key goes up after
//! [`HOLD`] (the CEC follower rule), so a lost release never sticks.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// CEC: a press not repeated within this is released.
pub const HOLD: Duration = Duration::from_millis(550);

/// Linux key codes (input-event-codes.h) the remote sends.
pub mod key {
    pub const ENTER: u16 = 28;
    pub const UP: u16 = 103;
    pub const LEFT: u16 = 105;
    pub const RIGHT: u16 = 106;
    pub const DOWN: u16 = 108;
    pub const POWER: u16 = 116;
    pub const COMPOSE: u16 = 127;
    pub const BACK: u16 = 158;
    pub const NEXTSONG: u16 = 163;
    pub const PLAYPAUSE: u16 = 164;
    pub const PREVIOUSSONG: u16 = 165;
    pub const STOPCD: u16 = 166;
    pub const REWIND: u16 = 168;
    pub const HOMEPAGE: u16 = 172;
    pub const FASTFORWARD: u16 = 208;
    /// `KEY_1` .. `KEY_9` are 2 .. 10, `KEY_0` is 11.
    pub const fn digit(n: u8) -> u16 {
        if n == 0 { 11 } else { 1 + n as u16 }
    }
}

/// The key for a CEC UI command (CEC 1.4 table 30), if it has one.
pub fn key_for(ui: u8) -> Option<u16> {
    Some(match ui {
        0x00 => key::ENTER,
        0x01 => key::UP,
        0x02 => key::DOWN,
        0x03 => key::LEFT,
        0x04 => key::RIGHT,
        0x09 => key::HOMEPAGE,
        0x0a | 0x0b => key::COMPOSE,
        0x0d => key::BACK,
        0x20..=0x29 => key::digit(ui - 0x20),
        0x40 | 0x6b => key::POWER,
        0x44 | 0x46 | 0x61 => key::PLAYPAUSE,
        0x45 | 0x64 => key::STOPCD,
        0x48 => key::REWIND,
        0x49 => key::FASTFORWARD,
        0x4b => key::NEXTSONG,
        0x4c => key::PREVIOUSSONG,
        _ => return None,
    })
}

/// Every key [`key_for`] can give.
pub fn all_keys() -> Vec<u16> {
    let mut keys: Vec<u16> = (0..=0xff).filter_map(key_for).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// The key that is down and until when.
#[derive(Debug, Default)]
pub struct Hold {
    held: Option<(u16, Instant)>,
}

/// A key going down (`true`) or up.
pub type Change = (u16, bool);

impl Hold {
    /// A press of `key`: a repeat of the held key only keeps it down.
    pub fn press(&mut self, key: u16, now: Instant) -> Vec<Change> {
        let mut changes = Vec::new();
        match self.held {
            Some((held, _)) if held == key => {}
            Some((held, _)) => {
                changes.push((held, false));
                changes.push((key, true));
            }
            None => changes.push((key, true)),
        }
        self.held = Some((key, now + HOLD));
        changes
    }

    pub fn release(&mut self) -> Vec<Change> {
        self.held
            .take()
            .map(|(key, _)| (key, false))
            .into_iter()
            .collect()
    }

    /// Releases the key once its time is up.
    pub fn tick(&mut self, now: Instant) -> Vec<Change> {
        match self.held {
            Some((_, until)) if now >= until => self.release(),
            _ => Vec::new(),
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.held.map(|(_, until)| until)
    }
}

/// One request line from tv-power: `press <ui command in hex>` or `release`.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Press(u8),
    Release,
}

pub fn parse(line: &str) -> Option<Line> {
    let mut words = line.split_whitespace();
    match (words.next()?, words.next()) {
        ("press", Some(ui)) => u8::from_str_radix(ui.trim_start_matches("0x"), 16)
            .ok()
            .map(Line::Press),
        ("release", None) => Some(Line::Release),
        _ => None,
    }
}

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const BUS_USB: u16 = 3;
const UI_DEV_CREATE: u64 = 0x5501;
const UI_DEV_SETUP: u64 = 0x405c_5503;
const UI_SET_EVBIT: u64 = 0x4004_5564;
const UI_SET_KEYBIT: u64 = 0x4004_5565;

#[repr(C)]
struct Setup {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
    name: [u8; 80],
    ff_effects_max: u32,
}

/// A uinput keyboard.
pub struct Device {
    file: File,
}

fn ioctl(file: &File, request: u64, arg: libc::c_ulong) -> std::io::Result<()> {
    // SAFETY: the uinput requests above with an int or a pointer to a live
    // `Setup`.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request as _, arg) };
    if result < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

impl Device {
    pub fn create(name: &str, vendor: u16, product: u16, keys: &[u16]) -> std::io::Result<Self> {
        let file = OpenOptions::new().write(true).open("/dev/uinput")?;
        ioctl(&file, UI_SET_EVBIT, EV_KEY.into())?;
        for &key in keys {
            ioctl(&file, UI_SET_KEYBIT, key.into())?;
        }
        let mut setup = Setup {
            bustype: BUS_USB,
            vendor,
            product,
            version: 1,
            name: [0; 80],
            ff_effects_max: 0,
        };
        let bytes = name.as_bytes();
        let len = bytes.len().min(79);
        setup.name[..len].copy_from_slice(&bytes[..len]);
        ioctl(
            &file,
            UI_DEV_SETUP,
            std::ptr::from_ref(&setup) as libc::c_ulong,
        )?;
        ioctl(&file, UI_DEV_CREATE, 0)?;
        Ok(Self { file })
    }

    fn event(&mut self, kind: u16, code: u16, value: i32) -> std::io::Result<()> {
        let event = libc::input_event {
            time: libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            type_: kind,
            code,
            value,
        };
        // SAFETY: input_event is plain old data.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                std::ptr::from_ref(&event).cast::<u8>(),
                std::mem::size_of::<libc::input_event>(),
            )
        };
        self.file.write_all(bytes)
    }

    pub fn send(&mut self, (key, down): Change) -> std::io::Result<()> {
        self.event(EV_KEY, key, i32::from(down))?;
        self.event(EV_SYN, 0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_tv_remote_to_the_usb_remote() {
        assert_eq!(key_for(0x00), Some(key::ENTER));
        assert_eq!(key_for(0x0d), Some(key::BACK));
        assert_eq!(key_for(0x20), Some(11));
        assert_eq!(key_for(0x21), Some(2));
        assert_eq!(key_for(0x29), Some(10));
        assert_eq!(key_for(0x41), None, "volume stays with the TV");
        assert!(all_keys().contains(&key::PLAYPAUSE));
    }

    #[test]
    fn parses_lines() {
        assert_eq!(parse("press 0x0d"), Some(Line::Press(0x0d)));
        assert_eq!(parse("press 01"), Some(Line::Press(1)));
        assert_eq!(parse("release"), Some(Line::Release));
        assert_eq!(parse("press"), None);
        assert_eq!(parse("press zz"), None);
        assert_eq!(parse("jump 1"), None);
    }

    #[test]
    fn repeats_hold_a_key_and_silence_lets_go() {
        let start = Instant::now();
        let mut hold = Hold::default();
        assert_eq!(hold.press(key::BACK, start), [(key::BACK, true)]);
        let later = start + Duration::from_millis(400);
        assert!(hold.press(key::BACK, later).is_empty(), "a repeat");
        assert!(hold.tick(start + HOLD).is_empty(), "the repeat extended it");
        assert_eq!(hold.tick(later + HOLD), [(key::BACK, false)]);
        assert!(hold.release().is_empty());
    }

    #[test]
    fn another_key_or_a_release_lets_go() {
        let now = Instant::now();
        let mut hold = Hold::default();
        hold.press(key::UP, now);
        assert_eq!(
            hold.press(key::DOWN, now),
            [(key::UP, false), (key::DOWN, true)]
        );
        assert_eq!(hold.release(), [(key::DOWN, false)]);
        assert_eq!(hold.deadline(), None);
    }
}
