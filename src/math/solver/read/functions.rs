//! A function that is looked for, as in `y'=2y`: its marks, its derivatives as fractions, and its
//! value at one place.

use super::{Read, Reader, Token, relation};
use crate::math::solver::node::{Kind::*, Node};
use crate::math::solver::{UNKNOWN, write};
use crate::object::math::tags;

/// The function, and the letter it depends on.
pub type Sought = [String; 2];

impl Reader<'_> {
    /// How many marks come next, and how many words they take.
    fn marks(&self, from: usize) -> (usize, usize) {
        let row = |from: usize, mark: &str| (from..).take_while(|&i| self.word(i) == mark).count();
        let plain = row(from, "'");
        if plain > 0 {
            return (plain, plain);
        }
        if self.word(from) != "^" {
            return (0, 0);
        }
        match (self.word(from + 1), row(from + 2, r"\prime")) {
            (r"\prime", _) => (1, 2),
            ("{", many) if many > 0 && self.word(from + 2 + many) == "}" => (many, many + 3),
            _ => (0, 0),
        }
    }

    /// The function, its letter and its order in `\frac{d^2y}{dx^2}` or `\ddot{y}`, and how many
    /// words that takes. A dot does not say which letter it is about.
    fn derived(&self, from: usize) -> Option<(String, Option<String>, usize, usize)> {
        let order = match self.word(from) {
            r"\dot" => 1,
            r"\ddot" => 2,
            _ => 0,
        };
        if order > 0 {
            let braced = usize::from(self.word(from + 1) == "{");
            let name = tags::letter(self.word(from + 1 + braced))?;
            let whole = braced == 0 || self.word(from + 3) == "}";
            return whole.then(|| (name.into(), None, order, 2 + 2 * braced));
        }
        if !matches!(self.word(from), r"\frac" | r"\dfrac" | r"\tfrac") {
            return None;
        }
        let mut i = from + 1;
        let power = |i: &mut usize| {
            if self.word(*i) != "^" {
                return Some(1);
            }
            let braced = usize::from(self.word(*i + 1) == "{");
            let Some((Token::Number(q), _)) = self.tokens.get(self.at + *i + 1 + braced) else {
                return None;
            };
            *i += 2 + 2 * braced;
            usize::try_from(q.top).ok().filter(|times| q.is_whole() && *times > 0)
        };
        let open = |i: &mut usize| {
            let there = self.word(*i) == "{" && self.word(*i + 1) == "d";
            *i += 2;
            there
        };
        if !open(&mut i) {
            return None;
        }
        let above = power(&mut i)?;
        let name = tags::letter(self.word(i))?;
        i += 1;
        if self.word(i) != "}" {
            return None;
        }
        i += 1;
        if !open(&mut i) {
            return None;
        }
        let letter = tags::letter(self.word(i))?;
        i += 1;
        let below = power(&mut i)?;
        let whole = self.word(i) == "}" && above == below;
        whole.then(|| (name.into(), Some(letter.into()), above, i + 1 - from))
    }

    /// Which function an equation asks for, if there is a derivative of one in it.
    pub(super) fn asked(&self) -> Read<Option<Sought>> {
        let all = 0..self.tokens.len();
        if self.draws || !all.clone().any(|i| relation(self.word(i)).is_some()) {
            return Ok(None);
        }
        let (mut names, mut letters, mut others) = (Vec::new(), Vec::new(), Vec::new());
        let mut dots = false;
        for i in all {
            if let Some((name, letter, ..)) = self.derived(i) {
                dots |= letter.is_none();
                names.push(name);
                letters.extend(letter);
            }
            let Some(name) = tags::letter(self.word(i)) else { continue };
            others.push(name.to_owned());
            let (many, words) = self.marks(i + 1);
            if many == 0 {
                continue;
            }
            names.push(name.into());
            let next = i + 1 + words;
            if let (["(", ")"], Some(letter)) =
                ([self.word(next), self.word(next + 2)], tags::letter(self.word(next + 1)))
            {
                letters.push(letter.into());
            }
        }
        for all in [&mut names, &mut letters] {
            all.sort();
            all.dedup();
        }
        let Some(name) = names.first().cloned() else { return Ok(None) };
        let there = |letter: &str| name != letter && others.iter().any(|own| own == letter);
        let letter = match letters.first() {
            Some(letter) => letter.clone(),
            None if dots || !there("x") && there("t") || name == "x" => "t".into(),
            None => "x".into(),
        };
        // Two functions, or two letters, are more than one equation can tell.
        if names.len() > 1 || letters.len() > 1 || name == letter {
            return Err(crate::interface::i18n::label(UNKNOWN).into());
        }
        Ok(Some([name, letter]))
    }

    /// Whether the function or one of its derivatives comes next.
    pub(super) fn is_sought(&self) -> bool {
        let Some([name, _]) = &self.sought else { return false };
        self.word(0) == name || self.derived(0).is_some_and(|(own, ..)| own == *name)
    }

    /// The function with its marks. Its value at one place has the place in its name.
    pub(super) fn function_sought(&mut self) -> Read<Node> {
        let start = self.here();
        let first = self.at == 0 || matches!(self.tokens[self.at - 1].0, Token::Between(_));
        let Some([name, letter]) = self.sought.clone() else { return self.stray() };
        let (many, words) = match self.derived(0) {
            Some((_, _, order, words)) => (order, words),
            None => {
                let (many, words) = self.marks(1);
                (many, words + 1)
            }
        };
        self.at += words;
        let name = format!("{name}{}", "'".repeat(many));
        if self.word(0) == "(" {
            if self.word(1) == letter && self.word(2) == ")" {
                self.at += 3;
                return Ok(self.made(start, Node::var(name)));
            }
            let from = self.at;
            self.at += 1;
            let place = self.sum()?;
            let value = place.letters().is_empty();
            if value && first && self.take(")") && relation(self.word(0)).is_some() {
                let place = write::plain(&place);
                return Ok(self.made(start, Node::var(format!("{name}({place})"))));
            }
            // `y(2)` may be a value or a product, and only `y(1-y)` can be nothing but one.
            if value || many > 0 {
                return self.stray();
            }
            self.at = from;
        }
        Ok(self.made(start, Node::new(Var(name))))
    }
}
