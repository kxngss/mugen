//! The letters of a formula: giving them another name, or a number.

use super::{Highlight, MathBody};
use std::ops::Range;

/// The words LaTeX is made of: commands, and single signs.
pub fn words(source: &str) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut letters = source.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let mut end = at + letter.len_utf8();
        if letter == '\\'
            && let Some((next, first)) = letters.next()
        {
            end = next + first.len_utf8();
            while first.is_ascii_alphabetic()
                && let Some((next, _)) = letters.next_if(|(_, c)| c.is_ascii_alphabetic())
            {
                end = next + 1;
            }
        }
        if !letter.is_whitespace() {
            all.push(at..end);
        }
    }
    all
}

/// The words that are all of an argument without its braces, as both are in `\frac 1x`.
fn arguments(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    // How many arguments are still to come, in here and in every brace around it.
    let mut wants = vec![0];
    // The root's own number stands in brackets.
    let mut bracket = false;
    for at in words(source) {
        let word = &source[at.clone()];
        if bracket {
            bracket = word != "]";
            continue;
        }
        let last = wants.last_mut().expect("the formula itself");
        let own = *last > 0;
        match word {
            "[" if own && source[..at.start].trim_end().ends_with(r"\sqrt") => {
                bracket = true;
                continue;
            }
            "}" => {
                if wants.len() > 1 {
                    wants.pop();
                }
                continue;
            }
            _ if own => *last -= 1,
            _ => {}
        }
        match word {
            "{" => wants.push(0),
            r"\frac" | r"\dfrac" | r"\tfrac" => *last += 2,
            r"\sqrt" | "^" | "_" => *last += 1,
            _ if own => found.push(at.start),
            _ => {}
        }
    }
    found
}

/// A command that a letter comes right after needs a space, or it would be part of the name.
fn joined(before: &str, word: &str) -> bool {
    let name = before.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    name.len() < before.len()
        && name.ends_with('\\')
        && word.starts_with(|c: char| c.is_ascii_alphabetic())
}

impl MathBody {
    /// The letters in it that can have a colour, each once, in the order they are read.
    pub fn letters(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for mark in &self.set().marks {
            if let Some(letter) = &mark.letter
                && !all.contains(letter)
            {
                all.push(letter.clone());
            }
        }
        all
    }

    /// Where a letter is in the LaTeX itself, and not in a command of the user's own.
    fn places(&self, letter: &str) -> Vec<Range<usize>> {
        let set = self.set();
        let own = set
            .marks
            .iter()
            .filter(|m| m.letter.as_deref() == Some(letter));
        let mut all: Vec<Range<usize>> = own.filter_map(|mark| mark.at.clone()).collect();
        all.sort_by_key(|at| at.start);
        all.dedup();
        all
    }

    /// Whether every one of these letters can be changed here.
    pub fn changes(&self, letter: &str) -> bool {
        let set = self.set();
        let mut own = set
            .marks
            .iter()
            .filter(|m| m.letter.as_deref() == Some(letter));
        !self.places(letter).is_empty() && own.all(|mark| mark.at.is_some())
    }

    /// Whether a number can stand for a letter. With an index, as in x₁, it is another letter.
    pub fn counts(&self, letter: &str) -> bool {
        let indexed = |at: &Range<usize>| {
            let rest = self.source[at.end..].trim_start();
            rest.starts_with(['_', '\''])
        };
        self.changes(letter) && !self.places(letter).iter().any(indexed)
    }

    /// The same look and highlights on other LaTeX. Colours of letters that are gone go too.
    pub fn rewritten(&self, source: &str, macros: &[[String; 2]]) -> Self {
        let mut body = Self::new(source, macros, self.look.clone());
        let letters = body.letters();
        body.highlights.clone_from(&self.highlights);
        body.highlights.retain(|one| letters.contains(&one.letter));
        body
    }

    /// Gives a letter another name everywhere. Its colour stays with it.
    pub fn renamed(&self, from: &str, to: &str) -> Self {
        let mut source = String::new();
        let mut done = 0;
        for at in self.places(from) {
            source.push_str(&self.source[done..at.start]);
            if joined(&source, to) {
                source.push(' ');
            }
            source.push_str(to);
            done = at.end;
            if joined(to, &self.source[done..]) {
                source.push(' ');
            }
        }
        source.push_str(&self.source[done..]);
        let mut body = Self::new(&source, &self.macros, self.look.clone());
        body.highlights.clone_from(&self.highlights);
        // One that already has the new name keeps its own colour.
        let taken = body.highlights.iter().any(|one| one.letter == to);
        if taken {
            body.highlights.retain(|one| one.letter != from);
        }
        for one in &mut body.highlights {
            if one.letter == from {
                one.letter = to.into();
            }
        }
        body
    }

    /// Puts a number, as LaTeX, in the place of a letter everywhere.
    pub fn replaced(&self, letter: &str, number: &str) -> Self {
        let all = words(&self.source);
        let arguments = arguments(&self.source);
        let mut source = String::new();
        let mut done = 0;
        for at in self.places(letter) {
            source.push_str(&self.source[done..at.start]);
            done = at.end;
            if arguments.contains(&at.start) {
                source.push_str(&format!("{{{number}}}"));
                continue;
            }
            let word = |range: Option<&Range<usize>>| {
                range.map_or("", |range| &self.source[range.clone()])
            };
            let i = all.iter().position(|one| one.start == at.start);
            let i = i.unwrap_or_default();
            let before = word(i.checked_sub(1).and_then(|i| all.get(i)));
            let after = word(all.get(i + 1));
            let digit = |word: &str| word.starts_with(|c: char| c.is_ascii_digit());
            let factor = |word: &str| {
                digit(word) || matches!(word, ")" | "}" | "]") || super::tags::letter(word).is_some()
            };
            let less = number.starts_with('-');
            let first = matches!(before, "" | "{" | "(" | "=" | "<" | ">" | "&" | r"\\");
            let braced = less && (!first || after == "^") || after == "^" && number.contains('/');
            if factor(before) {
                source.push_str(r" \cdot ");
            }
            source.push_str(&if braced {
                format!("({number})")
            } else {
                number.to_owned()
            });
            if digit(after) {
                source.push_str(r" \cdot ");
            }
        }
        source.push_str(&self.source[done..]);
        self.rewritten(&source, &self.macros)
    }

    /// Gives a letter a colour, or takes it away.
    pub fn highlight(&mut self, letter: &str, color: Option<u32>) {
        let own = self.highlights.iter_mut().find(|one| one.letter == letter);
        match (own, color) {
            (Some(one), Some(color)) => one.color = color,
            (None, Some(color)) => self.highlights.push(Highlight {
                letter: letter.into(),
                color,
            }),
            (_, None) => self.highlights.retain(|one| one.letter != letter),
        }
    }

    /// Whether its highlights are some that the menu could have made.
    pub fn plausible(&self) -> bool {
        self.highlights.len() <= 200
            && self.highlights.iter().all(|one| {
                super::tags::letter(&one.letter).is_some() && one.color <= 0xff_ffff
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Look;
    use super::*;

    fn body(source: &str) -> MathBody {
        MathBody::new(source, &[], Look::default())
    }

    #[test]
    fn only_what_stands_for_a_number_is_a_letter() {
        for (source, letters) in [
            (r"2x+\sin y=\text{no}", &["x", "y"][..]),
            (r"\frac{d}{dx}x^2", &["x"]),
            (r"\alpha\le\mathbf{b}", &[r"\alpha", "b"]),
            ("1+2", &[]),
        ] {
            assert_eq!(body(source).letters(), letters, "{source}");
        }
    }

    #[test]
    fn a_number_takes_the_place_of_a_letter() {
        for (source, number, after) in [
            ("2x+5", "3", r"2 \cdot 3+5"),
            ("x+5", "-3", "-3+5"),
            ("2x^2-x", "-3", r"2 \cdot (-3)^2-(-3)"),
            ("xy", "3", "3y"),
            ("yx2", "3", r"y \cdot 3 \cdot 2"),
            (r"\frac 1x+\sqrt x+2^x", "12", r"\frac 1{12}+\sqrt {12}+2^{12}"),
            (r"\frac{x}{2}=x", "4", r"\frac{4}{2}=4"),
            (r"\sin x", "4", r"\sin 4"),
        ] {
            assert_eq!(body(source).replaced("x", number).source, after, "{source}");
        }
        assert!(!body("x_1+x").counts("x"));
        assert!(body("x+1").counts("x"));
    }

    #[test]
    fn a_letter_is_renamed_everywhere_and_keeps_its_color() {
        let mut old = body(r"x+\frac{x}{\text{x}}\alpha");
        old.highlight("x", Some(1));
        let new = old.renamed("x", "t");
        assert_eq!(new.source, r"t+\frac{t}{\text{x}}\alpha");
        assert_eq!(new.highlights[0].letter, "t");
        let greek = new.renamed(r"\alpha", "a").renamed("t", r"\beta");
        assert_eq!(greek.source, r"\beta+\frac{\beta}{\text{x}}a");
        assert_eq!(body(r"2\cdot x").renamed("x", "y").source, r"2\cdot y");
        assert_eq!(body("xy").renamed("x", r"\pi").source, r"\pi y");
    }

    #[test]
    fn highlights_are_stored_and_older_formulas_have_none() {
        use crate::file::Stored;
        use rune::rune_json::Value;
        let mut old = body(r"x+\alpha");
        old.highlight("x", Some(0xe03131));
        old.highlight(r"\alpha", Some(0x2f9e44));
        let stored = old.store();
        let back = MathBody::restore(&stored).unwrap();
        assert_eq!(back.highlights, old.highlights);
        assert_eq!(back.source, old.source);
        // As they were before there were any.
        let Some(all) = stored.as_object() else {
            panic!("a struct is an object");
        };
        let all = all.iter().filter(|(name, _)| name != "highlights");
        let back = MathBody::restore(&Value::Object(all.cloned().collect())).unwrap();
        assert_eq!(back.source, old.source);
        assert!(back.highlights.is_empty());
    }

    #[test]
    fn a_highlight_stays_as_long_as_its_letter() {
        let mut old = body("x+y");
        old.highlight("x", Some(1));
        old.highlight("y", Some(2));
        let new = old.rewritten("y^2=4", &[]);
        assert_eq!(new.highlights.len(), 1);
        assert_eq!(new.highlights[0].letter, "y");
    }
}
