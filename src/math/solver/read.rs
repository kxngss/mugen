//! From LaTeX to what it means. Whatever could be meant in two ways is not guessed at.

use super::{Style, matrix};
use super::node::{Fence, Joint, Kind::*, Node, Q, Side, Sign};
use super::write::Line;
use crate::object::math::{bare, letters::words, tags};
use std::ops::Range;

mod functions;
pub use functions::Sought;

/// What a formula says, and what to do with it first.
pub struct Given {
    pub node: Node,
    /// The formula as it is on the board.
    pub line: Line,
    /// It is a derivative by this letter, still to be taken.
    pub slope: Option<String>,
    /// The function that is looked for, if there are derivatives of it.
    pub sought: Option<Sought>,
    /// Whether there are brackets in it that change nothing.
    pub loose: bool,
}

/// Bytes of LaTeX at most. A solution of something longer would be nobody's help.
const LONGEST: usize = 1_500;
const UNFINISHED: &str = "This looks unfinished.";
const DERIVATIVE: &str = r"I can't read this derivative. Write it like $\frac{d}{dx}(x^2+3x)$.";

type Read<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(Q),
    Word,
    /// Between two things on one line, or the end of a line.
    Between(bool),
}

struct Reader<'a> {
    source: &'a str,
    tokens: Vec<(Token, Range<usize>)>,
    at: usize,
    line: Line,
    loose: bool,
    /// Whether it is only read to be drawn. Then more may be named.
    draws: bool,
    /// How many `|` are open.
    bars: usize,
    /// Where the `dx` of the integral around stands, which is no part of what is inside.
    stop: Option<usize>,
    sought: Option<Sought>,
}

/// What functions are called in LaTeX, some of them in other languages, and by their own name.
const FUNCTIONS: &[(&str, &str)] = &[
    ("sin", "sin"),
    ("sen", "sin"),
    ("cos", "cos"),
    ("tan", "tan"),
    ("tg", "tan"),
    ("cot", "cot"),
    ("ctg", "cot"),
    ("cotg", "cot"),
    ("sec", "sec"),
    ("csc", "csc"),
    ("cosec", "csc"),
    ("arcsin", "arcsin"),
    ("arcsen", "arcsin"),
    ("arccos", "arccos"),
    ("arctan", "arctan"),
    ("arctg", "arctan"),
    ("arccot", "arccot"),
    ("arcctg", "arccot"),
    ("sinh", "sinh"),
    ("sh", "sinh"),
    ("cosh", "cosh"),
    ("ch", "cosh"),
    ("tanh", "tanh"),
    ("th", "tanh"),
    ("ln", "ln"),
    ("log", "log"),
    ("lg", "log"),
    ("exp", "exp"),
];

/// Whether some LaTeX only makes room or says how large something is.
fn silent(word: &str) -> bool {
    matches!(
        word,
        r"\," | r"\;" | r"\:" | r"\!" | r"\ " | r"\>" | "~" | "&" | r"\quad" | r"\qquad"
    ) || matches!(
        word,
        r"\displaystyle"
            | r"\textstyle"
            | r"\left"
            | r"\right"
            | r"\big"
            | r"\Big"
            | r"\bigl"
            | r"\bigr"
            | r"\nonumber"
    )
}

fn relation(word: &str) -> Option<Sign> {
    Some(match word {
        "=" => Sign::Equal,
        "<" | r"\lt" => Sign::Less,
        ">" | r"\gt" => Sign::More,
        r"\le" | r"\leq" | r"\leqslant" | "≤" => Sign::Most,
        r"\ge" | r"\geq" | r"\geqslant" | "≥" => Sign::Least,
        _ => return None,
    })
}

/// The words of the LaTeX that mean something, with numbers and lines put together.
fn tokens(source: &str, style: Style) -> Read<Vec<(Token, Range<usize>)>> {
    let inside = bare(source);
    let words: Vec<Range<usize>> = words(&source[inside.clone()])
        .into_iter()
        .map(|at| at.start + inside.start..at.end + inside.start)
        .collect();
    let word = |i: usize| words.get(i).map_or("", |at| &source[at.clone()]);
    let digit = |i: usize| word(i).len() == 1 && word(i).as_bytes()[0].is_ascii_digit();
    // Digits belong together only without anything between them.
    let joined = |i: usize| i > 0 && words[i - 1].end == words[i].start;
    // Two relations between two marks mean that the comma in there does not belong to a number.
    let relations = |i: usize| {
        let apart = |i: usize| matches!(word(i), ";" | r"\\") || word(i) == "," && !digit(i + 1);
        let from = (0..i).rev().find(|&i| apart(i)).map_or(0, |at| at + 1);
        let to = (i..words.len()).find(|&i| apart(i)).unwrap_or(words.len());
        (from..to).filter(|&i| relation(word(i)).is_some()).count()
    };
    let mut all = Vec::new();
    let mut i = 0;
    // How many matrices this is inside of, where the marks between cells and rows count.
    let mut deep = 0usize;
    while i < words.len() {
        let at = words[i].clone();
        let row = deep > 0 && word(i) == r"\\";
        if row || deep > 0 && word(i) == "&" {
            all.push((Token::Word, at));
            i += 1;
            // How much room there is after the row, as in `\\[6pt]`.
            if row && word(i) == "[" && digit(i + 1) {
                let close = (i..words.len().min(i + 9)).find(|&i| word(i) == "]");
                let unit = close.map(|close| source[words[i].end..words[close].start].trim());
                if unit.is_some_and(|unit| ["pt", "em", "ex", "mm", "cm"].iter().any(|own| unit.ends_with(own))) {
                    i = close.map_or(i, |close| close + 1);
                }
            }
            continue;
        }
        if word(i) == r"\begin" || word(i) == r"\end" {
            let close = (i..words.len()).find(|&i| word(i) == "}");
            let close = close.ok_or(crate::interface::i18n::label(UNFINISHED))?;
            let name = &source[words[i + 1].end.min(source.len())..words[close].start];
            let name = name.trim();
            if ["pmatrix", "bmatrix", "vmatrix", "matrix", "smallmatrix", "array"].contains(&name) {
                let opens = word(i) == r"\begin";
                deep = if opens { deep + 1 } else { deep.saturating_sub(1) };
                i = close + 1;
                // How the columns stand, and where a bar goes.
                if opens && name == "array" && word(i) == "{" {
                    let end = (i..words.len()).find(|&i| word(i) == "}");
                    i = end.ok_or(crate::interface::i18n::label(UNFINISHED))? + 1;
                }
                all.push((Token::Word, at.start..words[i - 1].end));
                continue;
            }
            if !["cases", "aligned", "align", "align*", "gathered"].contains(&name) {
                return Err(tr!("solve.read.i_don_t_know_what_to_do", name = name));
            }
            i = close + 1;
            continue;
        }
        if silent(word(i)) {
            i += 1;
            continue;
        }
        if digit(i) || word(i) == "." && digit(i + 1) {
            let (mut top, mut low) = (0i128, 1i128);
            let mut end = i;
            let mut after = false;
            let mut push = |end: usize, after: bool| -> Read<()> {
                let one = i128::from(word(end).as_bytes()[0] - b'0');
                top = top * 10 + one;
                low *= if after { 10 } else { 1 };
                if top > 1_000_000_000_000 || low > 1_000_000 {
                    return Err(tr!("solve.read.there_is_a_number_in_here_that").into());
                }
                Ok(())
            };
            loop {
                if digit(end) && (end == i || joined(end)) {
                    push(end, after)?;
                    end += 1;
                    continue;
                }
                let braced = word(end) == "{" && word(end + 1) == "," && word(end + 2) == "}";
                let comma = word(end) == "," && digit(end + 1) && joined(end + 1) && joined(end);
                if braced && digit(end + 3) && style == Style::American {
                    return Err(tr!("solve.read.there_is_a_decimal_comma_in_here").into());
                }
                let marks = match word(end) {
                    _ if after => 0,
                    "." if digit(end + 1) => 1,
                    "{" if braced && digit(end + 3) => 3,
                    "," if comma && style == Style::European && relations(end) < 2 => 1,
                    _ => 0,
                };
                if marks == 0 {
                    break;
                }
                after = true;
                end += marks;
                // The first digit after the mark stands right behind it.
                push(end, true)?;
                end += 1;
            }
            let number = Q::new(top, low).ok_or(crate::interface::i18n::label(UNFINISHED))?;
            all.push((Token::Number(number), at.start..words[end - 1].end));
            i = end;
            continue;
        }
        let token = match word(i) {
            "," | ";" => Token::Between(false),
            r"\\" | r"\cr" | r"\newline" => Token::Between(true),
            _ => Token::Word,
        };
        i += 1;
        if token == Token::Between(true) {
            // How much room there is after the line, as in `\\[6pt]`.
            if word(i) == "["
                && let Some(close) = (i..words.len().min(i + 9)).find(|&i| word(i) == "]")
                && let size = &source[words[i].end..words[close].start]
                && ["pt", "em", "ex", "mm", "cm"].iter().any(|unit| size.trim().ends_with(unit))
            {
                i = close + 1;
            }
            while silent(word(i)) {
                i += 1;
            }
            // A line that begins with a sign goes on where the last one ended.
            let after = |word: &str| word == "+" || relation(word).is_some();
            let before = |at: &Range<usize>| after(&source[at.clone()]) || &source[at.clone()] == "-";
            let open = all.last().is_some_and(|(_, at): &(Token, Range<usize>)| before(at));
            let to = (i..words.len()).find(|&i| word(i) == r"\\").unwrap_or(words.len());
            let whole = (i..to).any(|i| relation(word(i)).is_some());
            if after(word(i)) || open || word(i) == "-" && !whole {
                continue;
            }
        }
        all.push((token, at));
    }
    while matches!(all.last(), Some((Token::Between(true), _))) {
        all.pop();
    }
    Ok(all)
}

impl Given {
    /// The same for a formula that nobody has written.
    pub fn of(node: Node) -> Self {
        let line = Line::of(&node, Style::American);
        Self { node, line, slope: None, sought: None, loose: false }
    }
}

pub fn read(source: &str, style: Style) -> Read<Given> {
    begin(source, style, false)
}

/// The same for a formula that is only drawn, which may have functions in it.
pub fn drawn(source: &str, style: Style) -> Read<Given> {
    begin(source, style, true)
}

fn begin(source: &str, style: Style, draws: bool) -> Read<Given> {
    if source.len() > LONGEST {
        return Err(tr!("solve.read.this_is_too_long_for_me").into());
    }
    let mut reader = Reader {
        source,
        tokens: tokens(source, style)?,
        at: 0,
        line: Line {
            tex: source.into(),
            spans: Vec::new(),
        },
        loose: false,
        draws,
        bars: 0,
        stop: None,
        sought: None,
    };
    if reader.tokens.is_empty() {
        return Err(tr!("solve.read.there_is_nothing_in_it_yet").into());
    }
    reader.sought = reader.asked()?;
    let equation = reader.tokens.iter().any(|(_, at)| relation(&source[at.clone()]).is_some());
    // With more than one, each only goes as far as its own term.
    let slopes = (0..reader.tokens.len()).filter(|&i| {
        matches!(reader.word(i), r"\frac" | r"\dfrac" | r"\tfrac")
            && reader.word(i + 1) == "{"
            && matches!(reader.word(i + 2), "d" | r"\partial")
    });
    let several = slopes.count() > 1;
    let slope = if (equation || several) && !draws { None } else { reader.slope() };
    let mut node = reader.list()?;
    if slope.is_some() && !matches!(node.kind, List(..) | Rel(..)) {
        // The brackets after it only say how far it goes.
        reader.loose = false;
    } else if slope.is_some() {
        return Err(crate::interface::i18n::label(DERIVATIVE).into());
    }
    if node.any(&|part| matches!(part.kind, Grid(Fence::Bare, ..))) {
        return Err(tr!("solve.matrix.put_brackets_around_it").into());
    }
    if node.count() > 500 {
        return Err(tr!("solve.read.this_is_too_long_for_me").into());
    }
    if let Some((name, partial)) = &slope {
        node = Node::new(Slope(Box::new(node), name.clone(), *partial));
        reader.line.spans.push((0..source.len(), node.id));
    }
    Ok(Given {
        node,
        line: reader.line,
        slope: slope.map(|(name, _)| name),
        sought: reader.sought,
        loose: reader.loose,
    })
}

impl Reader<'_> {
    fn word(&self, ahead: usize) -> &str {
        let at = self.at + ahead;
        match self.tokens.get(at).filter(|_| self.stop.is_none_or(|stop| at < stop)) {
            Some((Token::Word, at)) => &self.source[at.clone()],
            _ => "",
        }
    }

    fn done(&self) -> bool {
        self.at >= self.tokens.len()
    }

    fn take(&mut self, word: &str) -> bool {
        let there = self.word(0) == word;
        self.at += usize::from(there);
        there
    }

    /// Where the next word begins, and where the last one ended.
    fn here(&self) -> usize {
        let next = self.tokens.get(self.at);
        next.map_or(self.source.len(), |(_, at)| at.start)
    }

    fn before(&self) -> usize {
        let last = self.at.checked_sub(1).and_then(|at| self.tokens.get(at));
        last.map_or(0, |(_, at)| at.end)
    }

    fn made(&mut self, start: usize, node: Node) -> Node {
        self.line.spans.push((start..self.before(), node.id));
        node
    }

    fn stray<T>(&self) -> Read<T> {
        match self.tokens.get(self.at) {
            None => Err(crate::interface::i18n::label(UNFINISHED).into()),
            Some((_, at)) => match &self.source[at.clone()] {
                "_" => Err(tr!("solve.read.letters_with_an_index_like_x_1").into()),
                "'" => Err(tr!("solve.read.i_can_t_work_with_this_derivative").into()),
                ")" | "]" | "}" => Err(tr!("solve.read.there_is_a_bracket_too_many").into()),
                word => Err(tr!("solve.read.i_don_t_know_what_to_do_2", word = word)),
            },
        }
    }

    /// Takes `\frac{d}{dx}` at the very start, or the same as a partial derivative.
    fn slope(&mut self) -> Option<(String, bool)> {
        if !matches!(self.word(0), r"\frac" | r"\dfrac" | r"\tfrac") {
            return None;
        }
        let letters = |i: usize| self.word(i);
        let partial = !self.draws && letters(2) == r"\partial";
        let d = if partial { r"\partial" } else { "d" };
        let signs = ["{", d, "}", "{", d];
        let there = signs
            .iter()
            .enumerate()
            .all(|(i, sign)| letters(i + 1) == *sign);
        let name = tags::letter(letters(6))?.to_owned();
        if !there || letters(7) != "}" {
            return None;
        }
        self.at += 8;
        Some((name, partial))
    }

    /// The letters and the order in `\frac{\partial^2}{\partial x\partial y}`, the first one that
    /// is worked out being the last, and how many words the sign takes.
    fn partial(&self) -> Option<(Vec<String>, usize)> {
        let named = matches!(self.word(0), r"\frac" | r"\dfrac" | r"\tfrac");
        if self.draws || !named || self.word(1) != "{" || self.word(2) != r"\partial" {
            return None;
        }
        let mut i = 3;
        let power = |i: &mut usize| -> Option<usize> {
            if self.word(*i) != "^" {
                return Some(1);
            }
            let braced = usize::from(self.word(*i + 1) == "{");
            let Some((Token::Number(q), _)) = self.tokens.get(self.at + *i + 1 + braced) else {
                return None;
            };
            *i += 2 + 2 * braced;
            usize::try_from(q.top).ok().filter(|times| q.is_whole() && (1..=6).contains(times))
        };
        let order = power(&mut i)?;
        if self.word(i) != "}" || self.word(i + 1) != "{" {
            return None;
        }
        i += 2;
        let mut names = Vec::new();
        while self.word(i) == r"\partial" {
            let name = tags::letter(self.word(i + 1))?.to_owned();
            i += 2;
            names.extend(vec![name; power(&mut i)?]);
        }
        (self.word(i) == "}" && names.len() == order).then_some((names, i + 1))
    }

    /// The letter after the sign of a derivative, its order, and how many words the sign takes.
    fn order(&self) -> Option<(String, usize, usize)> {
        if self.draws || !matches!(self.word(0), r"\frac" | r"\dfrac" | r"\tfrac") {
            return None;
        }
        let mut i = 1;
        let mut orders = [1, 1];
        let mut name = "";
        for (at, order) in orders.iter_mut().enumerate() {
            if self.word(i) != "{" || self.word(i + 1) != "d" {
                return None;
            }
            i += 2;
            // Only below, as `\frac{dy}{dx}` has nothing after it to work with.
            if let Some(letter) = tags::letter(self.word(i)).filter(|_| at == 1) {
                name = letter;
                i += 1;
            }
            if self.word(i) == "^" {
                let braced = usize::from(self.word(i + 1) == "{");
                let Some((Token::Number(q), _)) = self.tokens.get(self.at + i + 1 + braced) else {
                    return None;
                };
                *order = usize::try_from(q.top).ok().filter(|_| q.is_whole())?;
                i += 2 + 2 * braced;
            }
            if self.word(i) != "}" {
                return None;
            }
            i += 1;
        }
        let fits = orders[0] == orders[1] && (1..=6).contains(&orders[0]) && !name.is_empty();
        fits.then(|| (name.to_owned(), orders[0], i))
    }

    /// What goes with a sign such as a sum: brackets, or everything up to the next plus.
    fn reached(&mut self) -> Read<Node> {
        let loose = self.loose;
        let node = self.product();
        self.loose = loose;
        node
    }

    /// Where something begins or ends that goes on for ever, or up to any other term.
    fn bound(&mut self) -> Read<Node> {
        let braced = self.word(0) == "{" && self.word(1) == r"\infty" && self.word(2) == "}";
        if braced || self.word(0) == r"\infty" {
            self.at += if braced { 3 } else { 1 };
            return Ok(Node::new(Fixed(r"\infty", f64::INFINITY)));
        }
        if self.word(0) == "{"
            && self.word(1) == "-"
            && self.word(2) == r"\infty"
            && self.word(3) == "}"
        {
            self.at += 4;
            return Ok(Node::new(Fixed(r"\infty", f64::INFINITY)).minus());
        }
        self.argument()
    }

    /// An integral, from its sign to its `dx`.
    fn area(&mut self) -> Read<Node> {
        let start = self.here();
        let wrong = || tr!("solve.read.an_integral_ends_with_dx").to_owned();
        self.at += 1;
        self.take(r"\limits");
        let (mut low, mut high) = (None, None);
        for _ in 0..2 {
            if self.take("_") {
                low = Some(self.bound()?);
            } else if self.take("^") {
                high = Some(self.bound()?);
            }
        }
        let ends = match (low, high) {
            (None, None) => None,
            (Some(low), Some(high)) => Some(Box::new([low, high])),
            _ => return Err(wrong()),
        };
        // The first `d` with a letter that is in no bracket and belongs to no other integral.
        let (mut depth, mut inner) = (0, 0);
        let mut found = None;
        for i in 0..self.tokens.len().saturating_sub(self.at) {
            match self.word(i) {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" if depth == 0 => break,
                "}" | ")" | "]" => depth -= 1,
                r"\int" => inner += 1,
                "d" if depth == 0 && tags::letter(self.word(i + 1)).is_some() => {
                    if inner == 0 {
                        found = Some((i, i + 1));
                        break;
                    }
                    inner -= 1;
                }
                _ => {}
            }
            if depth == 0
                && self.word(i) == r"\mathrm"
                && self.word(i + 2) == "d"
                && tags::letter(self.word(i + 4)).is_some()
            {
                found = Some((i, i + 4));
                break;
            }
        }
        let (stop, letter) = found.ok_or_else(wrong)?;
        let name = self.word(letter).to_owned();
        if matches!(&*name, "e" | "π" | r"\pi") {
            return Err(wrong());
        }
        let (stop, after) = (self.at + stop, self.at + letter + 1);
        let around = self.stop.replace(stop);
        let loose = self.loose;
        let inside = if self.at == stop { Ok(Node::whole(1)) } else { self.sum() };
        self.stop = around;
        // The brackets only say how far it goes.
        self.loose = loose;
        let inside = inside?;
        if self.at != stop {
            return self.stray();
        }
        self.at = after;
        Ok(self.made(start, Node::new(Area(Box::new(inside), name, ends))))
    }

    /// A sum such as `\sum_{n=1}^{9} n^2`.
    fn total(&mut self) -> Read<Node> {
        let start = self.here();
        self.at += 1;
        self.take(r"\limits");
        let (mut from, mut high) = (None, None);
        for _ in 0..2 {
            if self.take("^") {
                high = Some(self.bound()?);
            } else if self.take("_") {
                let name = tags::letter(self.word(1)).map(str::to_owned);
                let (true, Some(name), "=") = (self.word(0) == "{", name, self.word(2)) else {
                    return self.stray();
                };
                self.at += 3;
                let low = self.sum()?;
                if !self.take("}") {
                    return self.stray();
                }
                from = Some((name, low));
            }
        }
        let (Some((name, low)), Some(high)) = (from, high) else {
            return self.stray();
        };
        let inside = self.reached()?;
        Ok(self.made(start, Node::new(Sum(Box::new(inside), name, Box::new([low, high])))))
    }

    /// Where a limit goes: a number that may have a side at its end, as in `0^+`, or for ever on.
    fn target(&mut self) -> Read<(Node, Side)> {
        // What goes to `+\infty` only says so more clearly.
        if self.word(0) == "+" && self.word(1) == r"\infty" {
            self.at += 1;
        }
        let minus = usize::from(self.word(0) == "-");
        if self.word(minus) == r"\infty" {
            self.at += minus + 1;
            let node = Node::new(Fixed(r"\infty", f64::INFINITY));
            return Ok((if minus == 1 { node.minus() } else { node }, Side::Both));
        }
        let way = |word: &str| match word {
            "+" => Some(Side::Above),
            "-" | "−" => Some(Side::Below),
            _ => None,
        };
        // Everything up to the sign that stands at the end.
        let (mut depth, mut end) = (0, 0);
        while !(depth == 0 && self.word(end) == "}") && self.at + end < self.tokens.len() {
            match self.word(end) {
                "{" => depth += 1,
                "}" => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        let back = |i: usize| end.checked_sub(i).map_or("", |at| self.word(at));
        let found = if back(1) == "}" && back(3) == "{" && back(4) == "^" {
            way(back(2)).map(|side| (side, 4))
        } else if back(2) == "^" {
            way(back(1)).map(|side| (side, 2))
        } else {
            way(back(1)).map(|side| (side, 1))
        };
        let Some((side, words)) = found else {
            return Ok((self.sum()?, Side::Both));
        };
        let stop = self.at + end - words;
        let around = self.stop.replace(stop);
        let node = self.sum();
        self.stop = around;
        let node = node?;
        if self.at != stop {
            return self.stray();
        }
        self.at += words;
        Ok((node, side))
    }

    /// A limit such as `\lim_{h\to 0} h^2`.
    fn limit(&mut self) -> Read<Node> {
        let start = self.here();
        self.at += 1;
        self.take(r"\limits");
        let name = tags::letter(self.word(2)).map(str::to_owned);
        let begins = self.word(0) == "_"
            && self.word(1) == "{"
            && matches!(self.word(3), r"\to" | r"\rightarrow" | "→");
        let Some(name) = name.filter(|_| begins) else {
            return self.stray();
        };
        self.at += 4;
        let (to, side) = self.target()?;
        if !self.take("}") {
            return self.stray();
        }
        let inside = self.reached()?;
        Ok(self.made(start, Node::new(Limit(Box::new(inside), name, Box::new(to), side))))
    }

    fn list(&mut self) -> Read<Node> {
        let mut all = Vec::new();
        let mut stack = false;
        loop {
            // A line may end with a comma.
            if let Some((Token::Between(down), _)) = self.tokens.get(self.at)
                && !all.is_empty()
            {
                stack |= down;
                self.at += 1;
                continue;
            }
            if self.done() {
                break;
            }
            all.push(self.relation()?);
            if !self.done() && !matches!(self.tokens[self.at].0, Token::Between(_)) {
                return self.stray();
            }
        }
        if all.len() == 1 {
            return Ok(all.remove(0));
        }
        let joint = if stack { Joint::Stack } else { Joint::Items };
        let node = Node::new(List(joint, all));
        self.line.spans.push((0..self.source.len(), node.id));
        Ok(node)
    }

    fn relation(&mut self) -> Read<Node> {
        let start = self.here();
        let left = match self.function() {
            Some(name) => self.made(start, Node::var(name)),
            None => self.sum()?,
        };
        let Some(sign) = relation(self.word(0)) else {
            return Ok(left);
        };
        self.at += 1;
        let right = self.sum()?;
        let more = |sign: Sign| matches!(sign, Sign::More | Sign::Least);
        if let Some(next) = relation(self.word(0))
            && ![sign, next].contains(&Sign::Equal)
            && (self.draws || more(sign) == more(next))
        {
            // `1 < x < 3` is two of them at a time.
            self.at += 1;
            let last = self.sum()?;
            let first = self.made(start, Node::rel(sign, left, right.clone()));
            let second = self.made(start, Node::rel(next, right, last));
            if relation(self.word(0)).is_some() {
                return self.stray();
            }
            let joint = if self.draws { Joint::Items } else { Joint::Between };
            return Ok(self.made(start, Node::new(List(joint, vec![first, second]))));
        }
        if relation(self.word(0)).is_some() {
            return Err(tr!("solve.read.i_can_only_work_with_one_equals").into());
        }
        Ok(self.made(start, Node::rel(sign, left, right)))
    }

    /// The name in `f(x) = …`.
    fn function(&mut self) -> Option<String> {
        if self.draws {
            return self.named();
        }
        let f = self.word(0);
        let x = tags::letter(self.word(2))?;
        let named = matches!(f, "f" | "g" | "h") && self.word(1) == "(" && self.word(3) == ")";
        let name = format!("{f}({x})");
        (named && self.word(4) == "=").then(|| {
            self.at += 4;
            name
        })
    }

    /// The same for any letter, and for its derivatives, as in `s'(t) = …`.
    fn named(&mut self) -> Option<String> {
        let primes = (1..4).take_while(|i| self.word(*i) == "'").count();
        let (f, x) = (
            tags::letter(self.word(0))?,
            tags::letter(self.word(primes + 2))?,
        );
        let fits = self.word(primes + 1) == "(" && self.word(primes + 3) == ")";
        let name = format!("{f}{}({x})", "'".repeat(primes));
        (fits && self.word(primes + 4) == "=").then(|| {
            self.at += primes + 4;
            name
        })
    }

    /// The function that comes next, and how many words its name takes.
    fn calls(&self) -> Option<(&'static str, usize)> {
        let own = |name: &str| {
            let known = FUNCTIONS.iter().find(|(tex, _)| *tex == name);
            known.map(|(_, own)| *own)
        };
        let word = self.word(0);
        if !matches!(word, r"\operatorname" | r"\mathrm" | r"\text") {
            return Some((own(word.strip_prefix('\\')?)?, 1));
        }
        let from = self.at + 2;
        let close = (from..self.tokens.len()).find(|&i| self.word(i - self.at) == "}")?;
        let name: String = (from..close).map(|i| self.word(i - self.at)).collect();
        (self.word(1) == "{").then(|| Some((own(&name)?, close + 1 - self.at)))?
    }

    /// A function and what it is of. Without brackets that is the numbers and letters after it.
    fn call(&mut self, name: &'static str, words: usize) -> Read<Node> {
        let start = self.here();
        self.at += words;
        let mut name = name;
        let base = if name == "log" && self.take("_") {
            Some(self.argument()?)
        } else {
            None
        };
        let times = if self.take("^") {
            Some(self.argument()?)
        } else {
            None
        };
        let below = times
            .as_ref()
            .and_then(Node::plain)
            .is_some_and(|q| q.top < 0);
        let mut times = times;
        if below {
            let back = [
                ("sin", "arcsin"),
                ("cos", "arccos"),
                ("tan", "arctan"),
                ("cot", "arccot"),
            ];
            let back = back.iter().find(|(own, _)| *own == name);
            let once = times.take().and_then(|times| times.plain()) == Some(Q::whole(-1));
            let Some((_, back)) = back.filter(|_| once) else {
                return Err(tr!("solve.read.i_can_t_tell_what_this_exponent").into());
            };
            name = back;
        }
        let inside = if matches!(self.word(0), "(" | "[" | "|" | r"\lvert" | r"\vert") {
            // The brackets belong to the function.
            let loose = self.loose;
            let inside = self.single()?;
            self.loose = loose;
            if self.word(0) == "^" {
                let what = tr!("solve.read.i_can_t_tell_what_the_exponent");
                return Err(what.into());
            }
            inside
        } else {
            let from = self.here();
            let mut all = vec![self.factor()?];
            loop {
                let word = self.word(0);
                let number = matches!(self.tokens.get(self.at), Some((Token::Number(_), _)));
                // `e` begins the next factor, as in `\sin x e^x`.
                if !number && (word == "e" || tags::letter(word).is_none()) {
                    break;
                }
                all.push(self.factor()?);
            }
            if matches!(self.word(0), "/" | ":" | r"\div" | "÷") {
                return Err(tr!("solve.read.put_brackets_around_what_the_function_is").into());
            }
            match all.len() {
                1 => all.remove(0),
                _ => self.made(from, Node::new(Mul(all))),
            }
        };
        let of = |name, node| Node::new(Call(name, Box::new(node)));
        let mut node = match base {
            Some(base) => Node::new(Log(Box::new(base), Box::new(inside))),
            None if name == "exp" && !self.draws => {
                Node::power(Node::new(Fixed("e", std::f64::consts::E)), inside)
            }
            None => of(name, inside),
        };
        if let Some(times) = times {
            node = Node::power(node, times);
        }
        Ok(self.made(start, node))
    }

    /// What stands between two bars.
    /// The cells of a matrix, row by row.
    fn grid(&mut self) -> Read<Node> {
        let start = self.here();
        let head = self.word(0).to_owned();
        self.at += 1;
        // Bars around it have nothing to do with those in a cell.
        let bars = std::mem::take(&mut self.bars);
        let mut cells = vec![Vec::new()];
        loop {
            let cell = self.sum()?;
            if matrix::has(&cell) {
                return self.stray();
            }
            cells.last_mut().expect("one at least").push(cell);
            if self.take("&") {
                continue;
            }
            let next = self.take(r"\\");
            if self.word(0).starts_with(r"\end{") {
                self.at += 1;
                break;
            }
            if !next {
                return self.stray();
            }
            cells.push(Vec::new());
        }
        self.bars = bars;
        let (rows, columns) = (cells.len(), cells[0].len());
        if cells.iter().any(|row| row.len() != columns) {
            return Err(tr!("solve.matrix.rows_of_different_length").into());
        }
        let columns_of = head.strip_prefix(r"\begin{array}").unwrap_or_default();
        let marks: Vec<char> = columns_of.chars().filter(|c| c.is_ascii_alphabetic() || *c == '|').collect();
        let bar = marks.iter().position(|c| *c == '|');
        let fence = match head.as_str() {
            r"\begin{pmatrix}" => Fence::Round,
            r"\begin{bmatrix}" => Fence::Square,
            r"\begin{vmatrix}" => Fence::Bars,
            _ => Fence::Bare,
        };
        let odd = marks.iter().filter(|c| **c == '|').count() > 1
            || bar.is_some_and(|bar| bar == 0 || bar >= columns)
            || fence == Fence::Bars && rows != columns;
        if odd || rows * columns == 1 || rows > 6 || columns > 8 {
            return Err(tr!("solve.matrix.i_cannot_work_with_this_size").into());
        }
        Ok(self.made(start, Node::new(Grid(fence, bar, cells))))
    }

    fn absolute(&mut self) -> Read<Node> {
        let start = self.here();
        self.at += 1;
        self.bars += 1;
        let inside = self.sum()?;
        self.bars -= 1;
        let inside = match inside.kind {
            Grid(Fence::Bare, bar, cells) => Node { id: inside.id, kind: Grid(Fence::Bars, bar, cells) },
            _ => inside,
        };
        if !["|", r"\rvert", r"\vert"].iter().any(|bar| self.take(bar)) {
            return self.stray();
        }
        if matches!(inside.kind, Grid(Fence::Bars, ..)) {
            self.line.spans.push((start..self.before(), inside.id));
            return Ok(inside);
        }
        Ok(self.made(start, Node::new(Call("abs", Box::new(inside)))))
    }

    fn sum(&mut self) -> Read<Node> {
        let start = self.here();
        let mut terms = Vec::new();
        loop {
            let from = self.here();
            let minus = match self.word(0) {
                "-" | "−" => true,
                "+" => false,
                r"\pm" | r"\mp" => {
                    return Err(tr!("solve.read.i_can_t_start_with_pm_it").into());
                }
                _ if terms.is_empty() => {
                    terms.push(self.product()?);
                    continue;
                }
                _ => break,
            };
            self.at += 1;
            let bracket = self.word(0) == "(";
            let term = self.product()?;
            // Brackets only kept a sign apart.
            self.loose |= bracket && matches!(term.kind, Neg(_));
            if minus {
                let twice = matches!(term.kind, Neg(_));
                let term = term.minus();
                terms.push(if twice { term } else { self.made(from, term) });
            } else {
                terms.push(term);
            }
        }
        match terms.len() {
            1 => Ok(terms.remove(0)),
            _ => Ok(self.made(start, Node::new(Add(terms)))),
        }
    }

    fn product(&mut self) -> Read<Node> {
        let start = self.here();
        let mut factors = vec![self.factor()?];
        loop {
            match self.word(0) {
                r"\cdot" | r"\times" | "*" | "·" | "×" => {
                    let cross = matches!(self.word(0), r"\times" | "×");
                    self.at += 1;
                    let next = if matches!(self.word(0), "-" | "−") {
                        return Err(
                            tr!("solve.read.put_brackets_around_a_negative_number_after").into(),
                        );
                    } else {
                        self.factor()?
                    };
                    let vectors = factors.last().and_then(|last| matrix::pair(last, &next, cross));
                    if vectors.is_some() {
                        factors.pop();
                    }
                    factors.push(vectors.unwrap_or(next));
                }
                ":" | r"\div" | "/" | "÷" => {
                    let bar = self.word(0) == "/";
                    self.at += 1;
                    let low = self.factor()?;
                    if self.begins() {
                        let what = tr!("solve.read.i_can_t_tell_how_much_of");
                        return Err(what.into());
                    }
                    let top = Node::product(std::mem::take(&mut factors));
                    if matches!(top.kind, Mul(_)) {
                        self.line.spans.push((start..self.before(), top.id));
                    }
                    let (top, low) = (Box::new(top), Box::new(low));
                    let both = Node::new(if bar { Div(top, low) } else { Ratio(top, low) });
                    factors = vec![self.made(start, both)];
                }
                _ if self.begins() => {
                    let last = factors.last().expect("one at least");
                    let bar = matches!(self.word(0), r"\frac" | r"\dfrac" | r"\tfrac");
                    if matches!(last.kind, Num(_)) && bar {
                        let what = tr!("solve.read.i_can_t_tell_whether_2_frac");
                        return Err(what.into());
                    }
                    if matches!(&last.kind, Var(f) if matches!(&**f, "f" | "g" | "h"))
                        && self.word(0) == "("
                    {
                        return Err(tr!("solve.read.i_don_t_know_what_the_function").into());
                    }
                    factors.push(self.factor()?);
                }
                _ => break,
            }
        }
        match factors.len() {
            1 => Ok(factors.remove(0)),
            _ => Ok(self.made(start, Node::new(Mul(factors)))),
        }
    }

    /// Whether another factor comes next without any sign before it.
    fn begins(&self) -> bool {
        if let Some((Token::Number(_), _)) = self.tokens.get(self.at) {
            return true;
        }
        let word = self.word(0);
        if word.starts_with(r"\begin{") || word == r"\det" {
            return true;
        }
        if word == r"\lvert"
            || matches!(word, "|" | r"\vert") && self.bars == 0
            || self.calls().is_some()
        {
            return true;
        }
        tags::letter(word).is_some()
            || self.is_sought()
            || matches!(
                word,
                "(" | "[" | "{" | r"\frac" | r"\dfrac" | r"\tfrac" | r"\sqrt" | r"\int" | r"\sum"
                    | r"\lim" | r"\binom" | r"\dbinom" | r"\tbinom" | r"\overline" | r"\bar"
            )
    }

    fn factor(&mut self) -> Read<Node> {
        let start = self.here();
        let mut node = self.single()?;
        let bracket = self.source[start..].starts_with(is_open);
        if (bracket || matches!(node.kind, Num(_) | Var(_))) && self.take("!") {
            node = self.made(start, Node::new(Call("fact", Box::new(node))));
        }
        while self.take("^") {
            if matches!(node.kind, Pow(..)) && self.source[start..].starts_with(is_open) {
                // `(x^2)^3` is fine: the brackets say which comes first.
            } else if matches!(node.kind, Pow(..)) {
                return self.stray();
            }
            // Next to a matrix this letter is no number.
            let braced = self.word(0) == "{" && self.word(2) == "}";
            if matches!(self.word(usize::from(braced)), "T" | r"\top") && matrix::shape(&node).is_some() {
                self.at += if braced { 3 } else { 1 };
                node = self.made(start, Node::new(Call("transpose", Box::new(node))));
                continue;
            }
            let times = self.argument()?;
            node = self.made(start, Node::power(node, times));
        }
        if matches!(self.word(0), "_" | "'" | "!") {
            return self.stray();
        }
        Ok(node)
    }

    /// What a command or an exponent is about: something in braces, or the next sign alone.
    fn argument(&mut self) -> Read<Node> {
        if self.take("{") {
            let inside = self.sum()?;
            if !self.take("}") {
                return self.stray();
            }
            return Ok(inside);
        }
        // Of `\frac12` LaTeX takes one digit at a time.
        if let Some((Token::Number(q), at)) = self.tokens.get(self.at).cloned()
            && at.len() > 1
        {
            let split = |at: Range<usize>| -> Option<(Token, Range<usize>)> {
                let n = self.source[at.clone()].parse().ok()?;
                Some((Token::Number(Q::whole(n)), at))
            };
            let first = split(at.start..at.start + 1).filter(|_| q.is_whole());
            let rest = split(at.start + 1..at.end);
            let (Some(first), Some(rest)) = (first, rest) else {
                return Err(tr!("solve.read.put_braces_around_the_number_with_decimals").into());
            };
            self.tokens.splice(self.at..=self.at, [first, rest]);
        }
        self.single()
    }

    fn single(&mut self) -> Read<Node> {
        let start = self.here();
        if let Some((Token::Number(q), _)) = self.tokens.get(self.at) {
            let node = Node::new(Num(*q));
            self.at += 1;
            return Ok(self.made(start, node));
        }
        let word = self.word(0).to_owned();
        match &*word {
            "(" | "[" | "{" => {
                self.at += 1;
                let inside = self.sum()?;
                let close = [("(", ")"), ("[", "]"), ("{", "}")];
                let close = close.iter().find(|(open, _)| *open == word);
                if !self.take(close.map_or(")", |(_, close)| close)) {
                    return self.stray();
                }
                self.loose |= word != "{"
                    && matches!(
                        inside.kind,
                        Num(_) | Var(_) | Fixed(..) | Div(..) | Root(..)
                    );
                let inside = match inside.kind {
                    Grid(Fence::Bare, bar, cells) => {
                        let fence = if word == "[" { Fence::Square } else { Fence::Round };
                        Node { id: inside.id, kind: Grid(fence, bar, cells) }
                    }
                    _ => inside,
                };
                // The brackets go wherever it goes.
                self.line.spans.push((start..self.before(), inside.id));
                Ok(inside)
            }
            _ if word.starts_with(r"\begin{") && !self.draws => self.grid(),
            r"\det" if !self.draws => {
                self.at += 1;
                let inside = self.factor()?;
                let node = match inside.kind {
                    Grid(_, None, cells) if cells.len() == cells[0].len() => Grid(Fence::Bars, None, cells),
                    _ if matrix::shape(&inside).is_some() => Call("det", Box::new(inside)),
                    _ => return self.stray(),
                };
                Ok(self.made(start, Node::new(node)))
            }
            _ if self.is_sought() => self.function_sought(),
            r"\int" if !self.draws => self.area(),
            r"\sum" if !self.draws => self.total(),
            r"\lim" if !self.draws => self.limit(),
            _ if let Some((names, words, partial)) = (self.partial())
                .map(|(names, words)| (names, words, true))
                .or_else(|| self.order().map(|(name, order, words)| (vec![name; order], words, false))) =>
            {
                self.at += words;
                let bracket = matches!(self.word(0), "(" | "[");
                let loose = self.loose;
                let mut node = if bracket { self.single()? } else { self.product()? };
                self.loose = loose;
                for name in names.into_iter().rev() {
                    node = Node::new(Slope(Box::new(node), name, partial));
                }
                Ok(self.made(start, node))
            }
            r"\frac" | r"\dfrac" | r"\tfrac" => {
                self.at += 1;
                let from = self.at;
                let (top, low) = (self.argument()?, self.argument()?);
                let d = |node: &Node| match &node.kind {
                    Var(name) => name == "d",
                    Mul(all) => matches!(&all[0].kind, Var(name) if name == "d"),
                    _ => false,
                };
                if d(&top) && d(&low) && self.at > from {
                    return Err(crate::interface::i18n::label(DERIVATIVE).into());
                }
                Ok(self.made(start, Node::over(top, low)))
            }
            r"\binom" | r"\dbinom" | r"\tbinom" => {
                self.at += 1;
                let (many, few) = (self.argument()?, self.argument()?);
                Ok(self.made(start, Node::new(Choose(Box::new(many), Box::new(few)))))
            }
            r"\overline" | r"\bar" if !self.draws => {
                let at = self.at;
                self.at += 1;
                let inside = self.argument()?;
                // Over anything else a bar may mean an average, a distance or an opposite.
                if !inside.has("i") {
                    self.at = at;
                    return self.stray();
                }
                Ok(self.made(start, Node::new(Call("conj", Box::new(inside)))))
            }
            r"\sqrt" => {
                self.at += 1;
                let mut index = 2;
                if self.take("[") {
                    let Some((Token::Number(q), _)) = self.tokens.get(self.at) else {
                        return self.stray();
                    };
                    if !q.is_whole() || !(2..=9).contains(&q.top) {
                        return Err(tr!("solve.read.i_can_t_work_with_this_kind").into());
                    }
                    index = q.top as u32;
                    self.at += 1;
                    if !self.take("]") {
                        return self.stray();
                    }
                }
                let inside = self.argument()?;
                Ok(self.made(start, Node::new(Root(Box::new(inside), index))))
            }
            r"\pi" | "π" => {
                self.at += 1;
                Ok(self.made(start, Node::new(Fixed(r"\pi", std::f64::consts::PI))))
            }
            "e" => {
                self.at += 1;
                Ok(self.made(start, Node::new(Fixed("e", std::f64::consts::E))))
            }
            _ if tags::letter(&word).is_some() => {
                self.at += 1;
                Ok(self.made(start, Node::var(word)))
            }
            _ if let Some((name, words)) = self.calls() => self.call(name, words),
            "|" | r"\lvert" | r"\vert" => self.absolute(),
            "-" | "−" => Err(tr!("solve.read.there_are_two_signs_next_to_each").into()),
            _ => self.stray(),
        }
    }
}

fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{')
}
