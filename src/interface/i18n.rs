//! Catalogs live as long as the labels in Mugen's static settings and menu tables.
//! File and model workers report errors in the same language as the window.

use crate::interface::languages::LANGUAGES;
use std::collections::HashMap;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, OnceLock};

type Catalog = HashMap<String, String>;
const COUNT: usize = LANGUAGES.len();
const FILES: [&[u8]; COUNT] = include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));
static CATALOGS: [OnceLock<Option<Catalog>>; COUNT] = [const { OnceLock::new() }; COUNT];
#[cfg(not(test))]
static CURRENT: AtomicUsize = AtomicUsize::new(0);
// Unit tests run independent windows with different preferences in parallel.
#[cfg(test)]
thread_local! { static CURRENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn current() -> usize {
    #[cfg(test)]
    {
        CURRENT.get()
    }
    #[cfg(not(test))]
    {
        CURRENT.load(Ordering::Relaxed)
    }
}

pub const NAMES: [&str; COUNT] = {
    let mut names = [""; COUNT];
    let mut i = 0;
    while i < COUNT {
        names[i] = LANGUAGES[i].1;
        i += 1;
    }
    names
};

fn parse(bytes: &[u8]) -> Option<Catalog> {
    serde_json::from_slice(bytes).ok()
}

fn catalog(i: usize) -> Option<&'static Catalog> {
    CATALOGS.get(i)?.get_or_init(|| parse(FILES[i])).as_ref()
}

pub fn select(i: usize) -> usize {
    let index = if catalog(i).is_some() { i } else { 0 };
    #[cfg(test)]
    CURRENT.set(index);
    #[cfg(not(test))]
    CURRENT.store(index, Ordering::Relaxed);
    index
}

/// The number a language is saved as.
pub fn saved(i: usize) -> f64 {
    f64::from(LANGUAGES[i].2)
}

/// The place in the list of the language saved as this number, if Mugen still has it.
pub fn place(saved: f64) -> Option<f64> {
    let i = LANGUAGES.iter().position(|one| f64::from(one.2) == saved)?;
    Some(i as f64)
}

pub fn language() -> &'static str {
    LANGUAGES[current()].0
}

pub fn count(n: impl ToString, one: &'static str, many: &'static str) -> String {
    let n = n.to_string();
    if n == "1" {
        t(one).into()
    } else {
        interpolate(t(many), &[("count", n)])
    }
}

pub fn fraction(x: f32, width: f32) -> f32 {
    (x / width.max(1.0)).clamp(0.0, 1.0)
}

pub fn width(words: &str, size: f32) -> f32 {
    rune::text::measure(words, &[], rune::TextStyle::new(size, 500.0), None)
        .0
        .ceil()
}

fn lookup<'a>(selected: Option<&'a Catalog>, english: &'a Catalog, key: &str) -> Option<&'a str> {
    selected
        .and_then(|table| table.get(key))
        .filter(|s| !s.trim().is_empty())
        .or_else(|| english.get(key))
        .map(String::as_str)
}

pub fn english() -> &'static Catalog {
    catalog(0).expect("bundled languages/en.json")
}

pub fn t(key: &'static str) -> &'static str {
    lookup(catalog(current()), english(), key).unwrap_or(key)
}

/// Only for built-in names that double as stable identifiers. Never pass user text.
pub fn label(name: &str) -> &str {
    static KEYS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        english()
            .iter()
            .map(|(key, value)| (value.as_str(), key.as_str()))
            .collect()
    });
    KEYS.get(name).map_or(name, |key| t(key))
}

// Only scan the template. An inserted filename may itself contain braces.
pub fn interpolate(template: &str, values: &[(&str, String)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        result.push_str(before);
        if let Some((name, tail)) = after.split_once('}')
            && let Some((_, value)) = values.iter().find(|(key, _)| *key == name)
        {
            result.push_str(value);
            rest = tail;
        } else {
            result.push('{');
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

macro_rules! tr {
    ($key:literal) => { $crate::interface::i18n::t($key) };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::interface::i18n::interpolate(tr!($key), &[$((stringify!($name), ($value).to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<&str> {
        let mut names: Vec<_> = s
            .split('{')
            .skip(1)
            .filter_map(|s| s.split_once('}').map(|(name, _)| name))
            .filter(|s| {
                s.starts_with(|c: char| c.is_ascii_alphabetic())
                    && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn bundled_languages_match_english() {
        for (i, (tag, name, _, country)) in LANGUAGES.iter().enumerate() {
            let other = catalog(i).unwrap_or_else(|| panic!("invalid catalog {tag}"));
            assert_eq!(other.len(), english().len(), "{tag}");
            for (key, original) in english() {
                let text = &other[key];
                assert!(key.contains('.') && !text.trim().is_empty(), "{tag}: {key}");
                assert_eq!(placeholders(original), placeholders(text), "{tag}: {key}");
            }
            select(i);
            assert_eq!(language(), *tag);
            assert!(width(name, 13.5) > 0.0);
            assert!(crate::together::country::flag(*country).is_some(), "{tag}");
        }
        select(0);
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn system_fallback_shapes_all_selector_names() {
        use rune::text::{RichLayoutOptions, TextSystem};
        let mut fonts = TextSystem::for_child_surface();
        for name in NAMES {
            let layout = fonts.layout_rich_with(
                name,
                &[],
                rune::TextStyle::new(13.5, 500.0),
                1.0,
                None,
                RichLayoutOptions::new(),
            );
            for line in layout.lines() {
                for run in line.glyph_runs() {
                    assert!(
                        run.positioned_glyphs().all(|glyph| glyph.id != 0),
                        "missing glyph in {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn built_in_settings_have_translations() {
        for entry in &crate::app_settings::ENTRIES {
            for source in [entry.group, entry.name, entry.about] {
                assert!(
                    source.is_empty() || english().values().any(|text| text == source),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn fallback_and_user_text() {
        let partial = parse(br#"{"file.open":"  ","file.save":"Sichern"}"#);
        assert_eq!(
            lookup(partial.as_ref(), english(), "file.save"),
            Some("Sichern")
        );
        for table in [
            partial,
            parse(b""),
            parse(b"{"),
            parse(b"[]"),
            parse(br#"{"bad":1}"#),
        ] {
            assert_eq!(lookup(table.as_ref(), english(), "file.open"), Some("Open"));
            assert_eq!(
                lookup(table.as_ref(), english(), "settings.title"),
                Some("Settings")
            );
        }
        assert_eq!(
            interpolate("{b} {a} {b}", &[("a", "保存".into()), ("b", "{a}".into())]),
            "{a} 保存 {a}"
        );
        select(usize::MAX);
        assert_eq!(language(), "en");
    }
}
