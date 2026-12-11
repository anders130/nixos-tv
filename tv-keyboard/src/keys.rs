//! Linux evdev key codes, as the keyboard grab reports them.

pub const ESC: u32 = 1;
pub const BACKSPACE: u32 = 14;
pub const ENTER: u32 = 28;
pub const KP_ENTER: u32 = 96;
pub const UP: u32 = 103;
pub const LEFT: u32 = 105;
pub const RIGHT: u32 = 106;
pub const DOWN: u32 = 108;
pub const BACK: u32 = 158;
pub const OK: u32 = 352;
pub const SELECT: u32 = 353;

/// The remote's OK (Enter after the hwdb remap) and its equivalents.
pub fn is_ok(code: u32) -> bool {
    matches!(code, ENTER | KP_ENTER | OK | SELECT)
}

/// The remote's Back (Escape through keyd).
pub fn is_back(code: u32) -> bool {
    matches!(code, ESC | BACK)
}
