//! A layout's grid from what its keys type (`tv-keyboard-layout` reads that
//! from XKB): the letters of the three letter rows as they are, other
//! letters (the digit row of `de`, `fr`, `cz`) onto the shortest row when
//! they fit, else as a row of their own above. The symbol rows are shared,
//! with the layout's currency and, where there is room, its own punctuation.

use crate::layout::{SYMBOLS, Spec};

/// The letter rows, top to bottom, by XKB key name.
pub const LETTER_ROWS: [&[&str]; 3] = [
    &[
        "AD01", "AD02", "AD03", "AD04", "AD05", "AD06", "AD07", "AD08", "AD09", "AD10", "AD11",
        "AD12",
    ],
    &[
        "AC01", "AC02", "AC03", "AC04", "AC05", "AC06", "AC07", "AC08", "AC09", "AC10", "AC11",
        "AC12",
    ],
    &[
        "AB01", "AB02", "AB03", "AB04", "AB05", "AB06", "AB07", "AB08", "AB09", "AB10",
    ],
];

/// The other keys that may carry letters or the layout's punctuation.
pub const OTHER_KEYS: &[&str] = &[
    "TLDE", "AE01", "AE02", "AE03", "AE04", "AE05", "AE06", "AE07", "AE08", "AE09", "AE10", "AE11",
    "AE12", "BKSL", "LSGT",
];

/// Shift and Backspace beside the last letter row.
const LAST_ROW_EXTRA: usize = 3;
/// Backspace beside the last symbol row.
const SYMBOL_ROW_EXTRA: usize = 2;
const MIN_COLUMNS: usize = 10;

const CURRENCIES: &str = "€£¥₹₽₺₴₩₪₫₱₦₡₲₵₸₼₾¢";

/// Letters by Unicode that are no letters to type: the ordinal indicators
/// on the Spanish and Portuguese layouts.
const NOT_LETTERS: &str = "ªº";

/// For the common layouts: the space bar's language, the Done key, and the
/// currency where the keys cannot tell (French and British keyboards both
/// have £ on Shift and € on AltGr).
fn labels(name: &str) -> (&'static str, &'static str, Option<char>) {
    const EURO: Option<char> = Some('€');
    match name {
        "us" | "au" | "ca" => ("English", "Done", Some('$')),
        "gb" => ("English", "Done", Some('£')),
        "ie" => ("English", "Done", EURO),
        "de" | "at" => ("Deutsch", "Fertig", EURO),
        "ch" => ("Deutsch", "Fertig", None),
        "fr" | "be" => ("Français", "OK", EURO),
        "es" => ("Español", "Listo", EURO),
        "latam" => ("Español", "Listo", Some('$')),
        "it" => ("Italiano", "Fine", EURO),
        "pt" => ("Português", "OK", EURO),
        "br" => ("Português", "OK", Some('$')),
        "nl" => ("Nederlands", "Klaar", EURO),
        "se" => ("Svenska", "Klar", None),
        "no" => ("Norsk", "Ferdig", None),
        "dk" => ("Dansk", "Færdig", None),
        "fi" => ("Suomi", "Valmis", EURO),
        "is" => ("Íslenska", "Lokið", None),
        "pl" => ("Polski", "Gotowe", None),
        "cz" => ("Čeština", "Hotovo", None),
        "sk" => ("Slovenčina", "Hotovo", EURO),
        "hu" => ("Magyar", "Kész", None),
        "ro" => ("Română", "Gata", None),
        "hr" | "si" | "rs" | "ba" => ("Hrvatski", "OK", None),
        "tr" => ("Türkçe", "Tamam", Some('₺')),
        "gr" => ("Ελληνικά", "OK", EURO),
        "ru" => ("Русский", "Готово", Some('₽')),
        "ua" => ("Українська", "Готово", Some('₴')),
        _ => ("", "Done", None),
    }
}

/// `typed(key, level)`: the character `key` types at `level` (0 plain,
/// 1 Shift, 2 AltGr, 3 Shift+AltGr), if any.
pub fn arrange(name: &str, typed: &dyn Fn(&str, u32) -> Option<char>) -> Spec {
    let mut seen = Vec::new();
    let mut letters_of = |keys: &[&str]| -> Vec<char> {
        let mut row = Vec::new();
        for c in keys.iter().filter_map(|k| typed(k, 0)) {
            if c.is_alphabetic() && !NOT_LETTERS.contains(c) && !seen.contains(&c) {
                seen.push(c);
                row.push(c);
            }
        }
        row
    };
    let mut rows: Vec<Vec<char>> = LETTER_ROWS
        .iter()
        .map(|keys| letters_of(keys))
        .filter(|row| !row.is_empty())
        .collect();
    let extras = letters_of(OTHER_KEYS);
    let row_width = |rows: &[Vec<char>], i: usize| {
        rows[i].len()
            + if i + 1 == rows.len() {
                LAST_ROW_EXTRA
            } else {
                0
            }
    };
    let columns = |rows: &[Vec<char>]| {
        (0..rows.len())
            .map(|i| row_width(rows, i))
            .chain([SYMBOLS[2].chars().count() + SYMBOL_ROW_EXTRA, MIN_COLUMNS])
            .max()
            .unwrap_or(MIN_COLUMNS)
    };
    if !extras.is_empty() {
        let fits = (0..rows.len())
            .min_by_key(|&i| row_width(&rows, i))
            .filter(|&i| row_width(&rows, i) + extras.len() <= columns(&rows));
        match fits {
            Some(i) => rows[i].extend(&extras),
            None => rows.insert(0, extras),
        }
    }
    let columns = columns(&rows);

    let all_keys = || LETTER_ROWS.iter().flat_map(|r| r.iter()).chain(OTHER_KEYS);
    let (language, done, known) = labels(name);
    let currency = known.unwrap_or_else(|| {
        (0..4)
            .flat_map(|level| all_keys().filter_map(move |k| typed(k, level)))
            .find(|c| CURRENCIES.contains(*c))
            .unwrap_or('$')
    });
    let mut symbols: Vec<String> = SYMBOLS
        .iter()
        .map(|r| r.replace('$', &currency.to_string()))
        .collect();
    let taken =
        |symbols: &[String], c: char| seen.contains(&c) || symbols.iter().any(|r| r.contains(c));
    let own: Vec<char> = OTHER_KEYS
        .iter()
        .chain(LETTER_ROWS.iter().flat_map(|r| r.iter()))
        .flat_map(|k| [typed(k, 0), typed(k, 1)])
        .flatten()
        .filter(|c| !c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace() && !c.is_control())
        .collect();
    for c in own {
        let last = symbols.last_mut().expect("symbol rows");
        if last.chars().count() + SYMBOL_ROW_EXTRA >= columns {
            break;
        }
        if !taken(&symbols, c) {
            symbols.last_mut().expect("symbol rows").push(c);
        }
    }

    Spec {
        name: name.to_owned(),
        language: if language.is_empty() {
            name.to_uppercase()
        } else {
            language.to_owned()
        },
        done: done.to_owned(),
        letters: rows.into_iter().map(String::from_iter).collect(),
        symbols,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use std::collections::HashMap;

    /// A fake keyboard: key name to its characters per level.
    fn keyboard(keys: &[(&str, &str)]) -> impl Fn(&str, u32) -> Option<char> {
        let map: HashMap<String, Vec<char>> = keys
            .iter()
            .map(|(k, chars)| ((*k).to_owned(), chars.chars().collect()))
            .collect();
        move |key, level| {
            map.get(key)?
                .get(level as usize)
                .copied()
                .filter(|c| *c != ' ')
        }
    }

    fn row(names: &[&str], chars: &str) -> Vec<(String, String)> {
        names
            .iter()
            .zip(chars.chars())
            .map(|(k, c)| ((*k).to_owned(), c.to_string()))
            .collect()
    }

    fn spec(name: &str, keys: Vec<(String, String)>) -> Spec {
        let keys: Vec<(&str, &str)> = keys.iter().map(|(k, c)| (k.as_str(), c.as_str())).collect();
        arrange(name, &keyboard(&keys))
    }

    fn us_keys() -> Vec<(String, String)> {
        let mut keys = row(LETTER_ROWS[0], "qwertyuiop[]");
        keys.extend(row(LETTER_ROWS[1], "asdfghjkl;'\\"));
        keys.extend(row(LETTER_ROWS[2], "zxcvbnm,./"));
        keys.extend(row(&OTHER_KEYS[..13], "`1234567890-="));
        keys
    }

    #[test]
    fn us_matches_the_built_in_layout() {
        assert_eq!(spec("us", us_keys()), Spec::us());
    }

    #[test]
    fn a_letter_off_the_letter_rows_joins_the_shortest_row() {
        let mut keys = row(LETTER_ROWS[0], "qwertzuiopü+");
        keys.extend(row(LETTER_ROWS[1], "asdfghjklöä#"));
        keys.extend(row(LETTER_ROWS[2], "yxcvbnm,.-"));
        keys.extend(row(&OTHER_KEYS[..13], "^1234567890ß´"));
        keys.push(("TLDE".into(), " °".into()));
        keys.push(("AE03".into(), "3§³".into()));
        keys.push(("AD03".into(), "eE€".into()));
        let de = spec("de", keys);
        assert_eq!(de.letters, ["qwertzuiopü", "asdfghjklöä", "yxcvbnmß"]);
        assert_eq!(de.symbols, ["1234567890", "@#€%&-+()/", "=*\"':;!?°"]);
        assert_eq!(
            (de.language.as_str(), de.done.as_str()),
            ("Deutsch", "Fertig")
        );
        assert_eq!(Layout::build(&de).unwrap().columns, 11.0);
    }

    #[test]
    fn many_letters_off_the_letter_rows_get_their_own_row() {
        let mut keys = row(LETTER_ROWS[0], "qwertzuiopú)");
        keys.extend(row(LETTER_ROWS[1], "asdfghjklů§¨"));
        keys.extend(row(LETTER_ROWS[2], "yxcvbnm,.-"));
        keys.extend(row(&OTHER_KEYS[..13], ";+ěščřžýáíé="));
        let cz = spec("cz", keys);
        assert_eq!(
            cz.letters,
            ["ěščřžýáíé", "qwertzuiopú", "asdfghjklů", "yxcvbnm"]
        );
        assert_eq!(cz.language, "Čeština");
    }

    #[test]
    fn the_currency_comes_from_the_lowest_level_and_unknown_names_are_labelled() {
        let mut keys = us_keys();
        keys.push(("AE03".into(), "3£".into()));
        keys.push(("AE04".into(), "4$€".into()));
        let gb = spec("xx", keys);
        assert_eq!(gb.symbols[1], "@#£%&-+()/");
        assert_eq!((gb.language.as_str(), gb.done.as_str()), ("XX", "Done"));
    }

    #[test]
    fn known_layouts_name_their_currency_and_ordinals_are_no_letters() {
        let mut keys = us_keys();
        keys.push(("AE04".into(), "4£€".into()));
        keys.push(("AD11".into(), "º".into()));
        let es = spec("es", keys.clone());
        assert_eq!(es.symbols[1], "@#€%&-+()/");
        assert_eq!(es.letters[0], "qwertyuiop");
        assert_eq!(spec("gb", keys).symbols[1], "@#£%&-+()/");
    }
}
