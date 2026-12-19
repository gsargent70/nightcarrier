//! Reading a settings file that has something wrong in it (SET-21): what
//! can be used is kept, the rest is named, and the file itself is copied
//! before anything is saved over it.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::{Config, file_time};

/// What was wrong with a settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// These values couldn't be used, by name; everything else was.
    Lost(Vec<String>),
    /// Nothing could be used, and why.
    Unreadable(String),
}

/// Put together wrongly, these send a password too early: all or nothing.
const WHOLE: &str = "loginSteps";
/// An entry that lost one of these would be called another way, perhaps
/// without its encryption: it's left out instead.
const HOW_TO_CALL: [&str; 3] = ["ssh", "tls", "telnet"];

impl Config {
    /// The settings at `path`, using whatever can be read of them. A missing
    /// file yields the defaults and no trouble. Changes nothing on disk.
    pub fn open(path: &Path) -> (Config, Option<Trouble>) {
        match std::fs::read(path) {
            Ok(bytes) => Config::rescue(&bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Config::default(), None),
            Err(e) => (
                Config::default(),
                Some(Trouble::Unreadable(format!("It couldn't be opened: {e}."))),
            ),
        }
    }

    /// [`Config::open`], given the file's contents.
    pub fn rescue(bytes: &[u8]) -> (Config, Option<Trouble>) {
        // Some editors start a text file with a byte order mark.
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let text = String::from_utf8_lossy(bytes);
        let mut lost = Vec::new();
        if matches!(text, std::borrow::Cow::Owned(_)) {
            lost.push("characters that aren't UTF-8 text".to_string());
        } else if text.trim_start().starts_with('{')
            // (serde would also read a list, as the settings in order.)
            && let Ok(config) = serde_json::from_str(&text)
        {
            return (config, None);
        }
        let value: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                let why = format!("Line {}, column {}: {e}.", e.line(), e.column());
                // serde_json ends its message with the place too.
                let place = format!(" at line {} column {}", e.line(), e.column());
                let why = why.replace(&place, "");
                return (Config::default(), Some(Trouble::Unreadable(why)));
            }
        };
        let fits = |v: &Value| v.is_object() && Config::deserialize_value(v).is_some();
        match mend(value, "", &fits, &mut lost).and_then(|v| Config::deserialize_value(&v)) {
            // Only a value given twice, where the last one counts.
            Some(config) if lost.is_empty() => {
                lost.push("a setting given twice".into());
                (config, Some(Trouble::Lost(lost)))
            }
            Some(config) => (config, Some(Trouble::Lost(lost))),
            None => (
                Config::default(),
                Some(Trouble::Unreadable("It doesn't hold settings.".into())),
            ),
        }
    }

    fn deserialize_value(v: &Value) -> Option<Config> {
        serde::Deserialize::deserialize(v).ok()
    }
}

/// `value` without the parts that don't fit, whose names go in `lost`.
/// `at` is its own name; `None` when nothing of it can be used.
fn mend(
    value: Value,
    at: &str,
    fits: &dyn Fn(&Value) -> bool,
    lost: &mut Vec<String>,
) -> Option<Value> {
    if fits(&value) {
        return Some(value);
    }
    let before = lost.len();
    let mended = match value {
        Value::Array(items) => Some(mend_list(items, at, fits, lost)),
        Value::Object(map) => mend_object(map, at, fits, lost),
        _ => None,
    };
    let mended = mended.filter(|v| fits(v));
    if mended.is_none() {
        lost.truncate(before);
        lost.push(at.to_string());
    }
    mended
}

fn mend_list(
    items: Vec<Value>,
    at: &str,
    fits: &dyn Fn(&Value) -> bool,
    lost: &mut Vec<String>,
) -> Value {
    let mut kept = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        let name = match item.get("name").and_then(Value::as_str) {
            Some(name) if at == "addressBook" => format!("address book entry “{name}”"),
            _ if at == "addressBook" => format!("address book entry {}", i + 1),
            _ => format!("{at}: {}", i + 1),
        };
        let fits_here = |x: &Value| fits(&json!([x]));
        // A blank keeps the others in place: macros are known by number.
        let blank = json!("");
        match mend(item, &name, &fits_here, lost) {
            Some(item) => kept.push(item),
            None if fits_here(&blank) => kept.push(blank),
            None => {}
        }
    }
    Value::Array(kept)
}

fn mend_object(
    map: Map<String, Value>,
    at: &str,
    fits: &dyn Fn(&Value) -> bool,
    lost: &mut Vec<String>,
) -> Option<Value> {
    // Each value is tried alone, in an object that's fine without it: an
    // empty one, or an entry with just what every entry needs.
    let entry = json!({"name": "", "address": "", "port": 1});
    let base = [json!({}), entry].into_iter().find(|b| fits(b))?;
    let is_entry = !fits(&json!({}));
    let mut kept = Map::new();
    for (key, value) in map {
        let name = match at {
            "" => key.clone(),
            at => format!("{at}: {key}"),
        };
        let fits_here = |x: &Value| {
            let mut whole = base.clone();
            whole[&key] = x.clone();
            fits(&whole)
        };
        if key == WHOLE && !fits_here(&value) {
            lost.push(name);
            continue;
        }
        match mend(value, &name, &fits_here, lost) {
            Some(value) => {
                kept.insert(key, value);
            }
            None if is_entry && HOW_TO_CALL.contains(&key.as_str()) => return None,
            None => {}
        }
    }
    Some(Value::Object(kept))
}

/// Copy the settings file at `path` beside itself, as
/// `config-kept-2026-12-19_143005.json`. Never replaces another copy.
pub fn keep_copy(path: &Path, now: u64) -> io::Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let time = file_time(now);
    for n in 1..100 {
        let again = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let copy = path.with_file_name(format!("{stem}-kept-{time}{again}.json"));
        if !copy.try_exists()? {
            std::fs::copy(path, &copy)?;
            return Ok(copy);
        }
    }
    Err(io::Error::other("too many copies"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entry;

    fn rescue(v: &Value) -> (Config, Vec<String>) {
        match Config::rescue(v.to_string().as_bytes()) {
            (c, Some(Trouble::Lost(lost))) => (c, lost),
            other => panic!("expected a partial read, got {other:?}"),
        }
    }

    fn good() -> Value {
        let mut c = Config {
            theme: "light".into(),
            macros: vec!["one".into(), "two".into(), "three".into()],
            window_size: Some([900.0, 700.0]),
            address_book: vec![
                Entry::new("First", "first.example", 6400),
                Entry::new("Second", "second.example", 23),
                Entry::new("Third", "third.example", 6502),
            ],
            ..Config::default()
        };
        c.record_call("first.example", 6400, 1_000);
        serde_json::to_value(c).unwrap()
    }

    fn names(c: &Config) -> Vec<&str> {
        c.address_book.iter().map(|e| e.name.as_str()).collect()
    }

    /// The report from the review: a scale of 999 lost the address book.
    #[test]
    fn one_bad_value_costs_only_itself() {
        let mut v = good();
        let mut want = Config::deserialize_value(&v).unwrap();
        v["scale"] = json!(999);
        let (c, lost) = rescue(&v);
        assert_eq!(lost, ["scale"]);
        want.scale = Config::default().scale;
        assert_eq!(c, want);
    }

    /// Every setting in turn, given a value of the wrong kind, costs
    /// nothing but itself.
    #[test]
    fn any_setting_can_be_wrong() {
        let whole = good();
        let mut tried = 0;
        for key in whole.as_object().unwrap().keys() {
            let mut v = whole.clone();
            v[key] = json!({"not": ["this"]});
            let (c, lost) = rescue(&v);
            // A map keeps its name and loses the value inside.
            assert!(
                lost.len() == 1 && lost[0].starts_with(key),
                "{key}: {lost:?}"
            );
            let mut back = serde_json::to_value(&c).unwrap();
            let mut want = whole.clone();
            for v in [&mut back, &mut want] {
                v.as_object_mut().unwrap().remove(key);
            }
            assert_eq!(back, want, "{key}");
            tried += 1;
        }
        assert!(tried > 20, "{tried}");
    }

    #[test]
    fn a_bad_entry_leaves_the_others() {
        let mut v = good();
        v["addressBook"][1]["port"] = json!(70_000);
        v["addressBook"][2]["foreground"] = json!("red");
        v["theme"] = json!(4);
        let (c, lost) = rescue(&v);
        assert_eq!(names(&c), ["First", "Third"]);
        assert_eq!(c.address_book[1].address, "third.example");
        assert_eq!(
            lost,
            [
                "address book entry “Second”",
                "address book entry “Third”: foreground",
                "theme"
            ]
        );
    }

    /// A board is never called with less protection than it was set to.
    #[test]
    fn an_entry_never_loses_how_it_is_called() {
        for key in HOW_TO_CALL {
            let mut v = good();
            v["addressBook"][0][key] = json!("yes");
            let (c, lost) = rescue(&v);
            assert_eq!(names(&c), ["Second", "Third"], "{key}");
            assert_eq!(lost, ["address book entry “First”"], "{key}");
        }
    }

    /// A step that lost what it waits for would send its password at once.
    #[test]
    fn login_steps_are_kept_whole_or_not_at_all() {
        let mut v = good();
        v["addressBook"][0]["loginSteps"] = json!([
            {"wait": "name", "send": "{user}\n"},
            {"wait": 7, "send": "{password}\n"},
        ]);
        let (c, lost) = rescue(&v);
        assert_eq!(names(&c), ["First", "Second", "Third"]);
        assert!(c.address_book[0].login_steps.is_empty());
        assert_eq!(lost, ["address book entry “First”: loginSteps"]);
    }

    #[test]
    fn macros_keep_their_numbers() {
        let mut v = good();
        v["macros"][1] = json!(2);
        let (c, lost) = rescue(&v);
        assert_eq!(c.macros, ["one", "", "three"]);
        assert_eq!(lost, ["macros: 2"]);
        // Half a window size is none.
        v["windowSize"][0] = Value::Null;
        assert_eq!(rescue(&v).0.window_size, None);
    }

    #[test]
    fn files_that_are_not_settings_say_why() {
        let why = |bytes: &[u8]| match Config::rescue(bytes) {
            (c, Some(Trouble::Unreadable(why))) if c == Config::default() => why,
            other => panic!("{other:?}"),
        };
        let missing_comma = b"{\n  \"scale\": 2\n  \"theme\": \"dark\"\n}";
        assert_eq!(why(missing_comma), "Line 3, column 3: expected `,` or `}`.");
        assert!(why(b"").starts_with("Line 1, column 0: EOF"));
        assert_eq!(why(b"[]"), "It doesn't hold settings.");
        assert_eq!(why(b"12"), "It doesn't hold settings.");
        // Cut short anywhere, it never panics.
        let whole = good().to_string();
        for n in 0..whole.len() {
            if whole.is_char_boundary(n) {
                why(&whole.as_bytes()[..n]);
            }
        }
    }

    #[test]
    fn harmless_oddities() {
        let whole = good().to_string();
        let plain = Config::rescue(whole.as_bytes());
        assert_eq!(plain.1, None);
        let marked = [b"\xEF\xBB\xBF", whole.as_bytes()].concat();
        assert_eq!(Config::rescue(&marked), plain);
        // Latin-1 text: the rest is kept, and it says so.
        let latin = whole.replace("First", "F@rst").into_bytes();
        let latin: Vec<u8> = latin
            .into_iter()
            .map(|b| if b == b'@' { 0xEF } else { b })
            .collect();
        let (c, trouble) = Config::rescue(&latin);
        assert_eq!(c.address_book[0].name, "F\u{FFFD}rst");
        assert!(matches!(trouble, Some(Trouble::Lost(l)) if l.len() == 1));
        // A setting given twice.
        let twice = whole.replacen('{', "{\"scale\":3,", 1);
        let (c, trouble) = Config::rescue(twice.as_bytes());
        assert_eq!(names(&c), ["First", "Second", "Third"]);
        assert!(trouble.is_some());
    }

    #[test]
    fn copies_are_exact_and_never_replaced() {
        let dir = std::env::temp_dir().join(format!("nc-rescue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        assert_eq!(Config::open(&path), (Config::default(), None));
        assert!(keep_copy(&path, 0).is_err(), "nothing to copy");
        std::fs::write(&path, b"one \xFF").unwrap();
        let first = keep_copy(&path, 0).unwrap();
        assert!(first.ends_with("config-kept-1970-01-01_000000.json"));
        std::fs::write(&path, b"two").unwrap();
        let second = keep_copy(&path, 0).unwrap();
        assert!(second.ends_with("config-kept-1970-01-01_000000-2.json"));
        assert_eq!(std::fs::read(first).unwrap(), b"one \xFF");
        assert_eq!(std::fs::read(second).unwrap(), b"two");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
