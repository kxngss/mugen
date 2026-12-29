//! Lines of code: which language they are in, and the colours of their words. The colours come
//! from the letters each time, so nothing but the language is kept with them.

use super::parts::Parts;
use super::{List, Look, Sizing, TextBody};
use rune::Color;
use rune_highlights::{Highlighter, Lang, Token};
use std::cell::RefCell;

/// The font every letter is as wide in, on any computer.
pub const FONT: &str = "ui-monospace";
/// What new blocks are set on. They cover the board, so they read the same on any paper.
const BACK: u32 = 0x1e2127;
const EDGE: u32 = 0x3f4551;
/// shortcut: code longer than this stays in one colour, colour only the lines in view when
/// people keep whole files on a board.
const MOST: usize = 200_000;

/// How new code looks, with letters of this size.
pub fn look(size: f64) -> Look {
    Look {
        font: FONT.into(),
        size,
        list: List::None,
        sizing: Sizing::Auto,
        line_gap: 150.0,
        fill: true,
        fill_color: Some(BACK),
        fill_opacity: 100.0,
        border: 1.0,
        border_color: Some(EDGE),
        radius: 8.0,
        padding: (size * 0.9).round(),
        ..Look::default()
    }
}

/// The languages there are, by the names Markdown knows them by.
pub fn languages() -> impl Iterator<Item = &'static str> {
    Lang::all().map(Lang::name).filter(|name| *name != "plain")
}

/// The usual name for a language somebody wrote, such as rust for rs.
pub fn named(name: &str) -> Option<&'static str> {
    Lang::from_name(&name.trim().to_lowercase()).map(Lang::name)
}

/// The colour of a kind of word, on a dark ground or a light one.
fn tone(token: Token, dark: bool) -> Option<u32> {
    let name = token.name();
    let [on_dark, on_light] = match name.split('.').next().unwrap_or(name) {
        "comment" => [0x8b949e, 0x5f6872],
        "keyword" | "preproc" | "label" => [0xff8b81, 0xb4232c],
        "string" | "link_uri" => [0xa5d6ff, 0x0a4a94],
        "number" | "boolean" | "constant" | "variant" => [0x79c0ff, 0x0550ae],
        "function" | "title" => [0xd8b4ff, 0x6f3cc0],
        "type" | "constructor" | "enum" | "namespace" => [0xffb878, 0x8f4100],
        "tag" | "selector" => [0x7ee787, 0x116329],
        "attribute" | "property" => [0x8fd0ff, 0x0b57a8],
        "diff" if name.ends_with("minus") => [0xff8b81, 0xb4232c],
        "diff" => [0x7ee787, 0x116329],
        _ => return None,
    };
    Some(if dark { on_dark } else { on_light })
}

/// The words of code in their colours.
pub fn painted(words: &str, name: &str, dark: bool) -> Parts {
    thread_local! {
        static LEXER: RefCell<Highlighter> = RefCell::new(Highlighter::new());
    }
    if words.len() > MOST {
        return Parts::default();
    }
    let lang = Lang::from_name(name).unwrap_or(Lang::AUTO);
    let tokens = LEXER.with_borrow_mut(|lexer| lexer.highlight(lang, words));
    let colors = tokens.into_iter().filter_map(|(range, token)| {
        let whole = words.is_char_boundary(range.start) && words.is_char_boundary(range.end);
        Some((range, tone(token, dark)?)).filter(|_| whole)
    });
    Parts::colored(colors)
}

impl TextBody {
    /// New code in a language, or in whichever it seems to be.
    pub fn code(words: String, lang: &str, size: f64) -> Self {
        Self {
            lang: Some(named(lang).unwrap_or(lang.trim()).chars().take(40).collect()),
            ..Self::new(words, look(size))
        }
    }

    /// Whether what is behind the words is dark, `ink` being the ink of the page.
    fn is_dark(&self, ink: Color) -> bool {
        let look = &self.look;
        if look.fill && look.fill_opacity > 50.0 {
            look.fill_color.map_or(ink, Color::srgb).luminance() < 0.4
        } else {
            ink.luminance() > 0.5
        }
    }

    /// What words show in that have no colour of their own.
    pub fn word_ink(&self, ink: Color) -> Color {
        self.code_ink(ink).map_or(ink, Color::srgb)
    }

    /// The same for code alone.
    pub fn code_ink(&self, ink: Color) -> Option<u32> {
        let dark = self.is_dark(ink);
        self.lang
            .as_ref()
            .map(|_| if dark { 0xe6e9ee } else { 0x1f2328 })
    }

    /// The styled parts as they show: those of code with the colours of its language under them.
    pub fn shown(&self, words: &str, parts: &Parts, ink: Color) -> Parts {
        match &self.lang {
            Some(lang) if self.look.color.is_none() => {
                let mut all = painted(words, lang, self.is_dark(ink));
                all.cover(parts);
                all
            }
            _ => parts.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_coloured_on_dark_and_light() {
        let words = "fn main() {\n    // é\n    let x = \"a\";\n}";
        for dark in [true, false] {
            let parts = painted(words, "rust", dark);
            let color = |at: usize| parts.common(at, at + 1).color;
            assert!(color(0).is_some(), "a keyword");
            assert_ne!(color(0), color(words.find("//").unwrap()));
            assert_eq!(color(words.find('=').unwrap() - 1), None, "a space");
        }
        // Whatever the language is said to be, it is drawn.
        painted("a < b", "no such language", true);
    }

    #[test]
    fn a_style_of_its_own_stays_on_top() {
        let mut body = TextBody::code("fn a() {}".into(), "rs", 16.0);
        assert_eq!(body.lang.as_deref(), Some("rust"));
        body.parts.restyle(0, 2, |style| style.color = Some(1));
        let shown = body.shown(&body.words, &body.parts, Color::BLACK);
        assert_eq!(shown.common(0, 2).color, Some(1));
    }
}
