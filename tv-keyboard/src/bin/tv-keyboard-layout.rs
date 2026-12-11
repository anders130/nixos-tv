//! `tv-keyboard-layout LAYOUT [VARIANT]`: the on-screen keyboard's grid for
//! an XKB layout, as JSON on stdout. Run by the NixOS module at build time;
//! an unknown layout or variant fails the build.

use tv_keyboard::arrange::arrange;
use xkbcommon::xkb;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (layout, variant) = match args.as_slice() {
        [layout] => (layout.as_str(), ""),
        [layout, variant] => (layout.as_str(), variant.as_str()),
        _ => {
            eprintln!("usage: tv-keyboard-layout LAYOUT [VARIANT]");
            std::process::exit(2);
        }
    };
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let Some(keymap) = xkb::Keymap::new_from_names(
        &context,
        "evdev",
        "pc105",
        layout,
        variant,
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    ) else {
        eprintln!("tv-keyboard-layout: no XKB layout {layout:?} (variant {variant:?})");
        std::process::exit(1);
    };
    let typed = |name: &str, level: u32| {
        let key = keymap.key_by_name(name)?;
        let sym = *keymap.key_get_syms_by_level(key, 0, level).first()?;
        char::from_u32(xkb::keysym_to_utf32(sym)).filter(|c| *c != '\0')
    };
    let spec = arrange(layout, &typed);
    println!("{}", serde_json::to_string(&spec).expect("JSON"));
}
