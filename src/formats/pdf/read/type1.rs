//! Type 1 fonts: a program with scrambled glyphs in it.

use super::file::find;
use super::names::{self, Way};
use super::syntax::{Lexer, Obj, is_space, unhex};
use crate::formats::scene::{P, Path, Step};
use std::collections::HashMap;

const DEEP: usize = 12;
const STEPS: usize = 100_000;

pub struct Type1 {
    glyphs: HashMap<String, Vec<u8>>,
    parts: HashMap<usize, Vec<u8>>,
    pub by_code: HashMap<u8, String>,
    /// From the numbers of a glyph to the size of a letter.
    pub matrix: [f64; 6],
}

fn plain(bytes: &[u8], key: u16, skip: usize) -> Vec<u8> {
    let mut key = key;
    let clear = bytes.iter().map(|b| {
        let out = b ^ (key >> 8) as u8;
        key = u16::from(*b)
            .wrapping_add(key)
            .wrapping_mul(52845)
            .wrapping_add(22719);
        out
    });
    clear.skip(skip).collect()
}

/// Some fonts come in the pieces they had as a file on Windows.
fn joined(bytes: &[u8]) -> Vec<u8> {
    let (mut out, mut rest) = (Vec::new(), bytes);
    while let [0x80, 1 | 2, a, b, c, d, after @ ..] = rest {
        let long = u32::from_le_bytes([*a, *b, *c, *d]) as usize;
        let (part, next) = after.split_at(long.min(after.len()));
        out.extend_from_slice(part);
        rest = next;
    }
    if out.is_empty() { bytes.to_vec() } else { out }
}

impl Type1 {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let bytes = joined(bytes);
        let mut split = find(&bytes, b"eexec")? + 5;
        let open = &bytes[..split];
        while bytes.get(split).is_some_and(|b| is_space(*b)) {
            split += 1;
        }
        let packed = &bytes[split..];
        let hex = packed.len() >= 4 && packed[..4].iter().all(u8::is_ascii_hexdigit);
        let private = if hex {
            plain(&unhex(packed), 55665, 4)
        } else {
            plain(packed, 55665, 4)
        };
        let after = |bytes: &[u8], key: &[u8]| find(bytes, key).map(|at| at + key.len());
        let mut matrix = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0];
        if let Some(at) = after(open, b"/FontMatrix")
            && let Some(Obj::List(all)) = Lexer::new(open, at).object(false)
        {
            let numbers: Vec<f64> = all.iter().filter_map(Obj::num).collect();
            if let Ok(own) = <[f64; 6]>::try_from(numbers)
                && own[0] != 0.0
            {
                matrix = own;
            }
        }
        let skip = after(&private, b"/lenIV")
            .and_then(|at| Lexer::new(&private, at).object(false)?.num())
            .map_or(4, |v| v.clamp(0.0, 64.0) as usize);
        let mut font = Self {
            glyphs: HashMap::new(),
            parts: HashMap::new(),
            by_code: encoding(open),
            matrix,
        };
        // `dup 5 23 RD` and 23 bytes, or `/a 23 RD` and as many.
        let glyphs = after(&private, b"/CharStrings")?;
        let data = |lexer: &mut Lexer| {
            let long = lexer.object(false)?.num()?;
            lexer.object(false)?;
            let from = lexer.at + 1;
            let bytes = private.get(from..from.checked_add(long.max(0.0) as usize)?)?;
            lexer.at = from + bytes.len();
            Some(plain(bytes, 4330, skip))
        };
        if let Some(at) = after(&private, b"/Subrs") {
            let mut lexer = Lexer::new(&private, at);
            while let Some(word) = lexer.object(false) {
                match word {
                    Obj::Word(word) if &*word == "dup" => {
                        let Some(number) = lexer.object(false).and_then(|n| n.num()) else {
                            break;
                        };
                        let Some(part) = data(&mut lexer) else { break };
                        font.parts.insert(number.max(0.0) as usize, part);
                    }
                    Obj::Name(_) => break,
                    _ => {}
                }
                if at < glyphs && lexer.at >= glyphs {
                    break;
                }
            }
        }
        let mut lexer = Lexer::new(&private, glyphs);
        while let Some(word) = lexer.object(false) {
            match word {
                Obj::Name(name) => {
                    let Some(part) = data(&mut lexer) else { break };
                    font.glyphs.insert(name.to_string(), part);
                }
                Obj::Word(word) if &*word == "end" && !font.glyphs.is_empty() => break,
                _ => {}
            }
        }
        (!font.glyphs.is_empty()).then_some(font)
    }

    pub fn has(&self, name: &str) -> bool {
        self.glyphs.contains_key(name)
    }

    /// A glyph's outline in the size of a letter, upwards.
    pub fn outline(&self, name: &str) -> Path {
        let mut pen = Pen::default();
        self.glyph(name, &mut pen);
        let by = crate::formats::scene::Matrix(self.matrix);
        pen.path.placed(&by)
    }

    fn glyph(&self, name: &str, pen: &mut Pen) {
        if let Some(code) = self.glyphs.get(name) {
            // What it draws before it goes wrong is worth having.
            let _ = self.run(code, pen, 0);
        }
    }

    fn run(&self, code: &[u8], pen: &mut Pen, depth: usize) -> Option<bool> {
        if depth > DEEP {
            return None;
        }
        let mut at = 0;
        while let Some(&b) = code.get(at) {
            at += 1;
            pen.steps += 1;
            if pen.steps > STEPS || pen.stack.len() > 256 {
                return None;
            }
            let next = |i: usize| f64::from(code.get(at + i).copied().unwrap_or(0));
            match b {
                32..=246 => pen.stack.push(f64::from(b) - 139.0),
                247..=250 => {
                    pen.stack
                        .push((f64::from(b) - 247.0) * 256.0 + next(0) + 108.0);
                    at += 1;
                }
                251..=254 => {
                    pen.stack
                        .push(-(f64::from(b) - 251.0) * 256.0 - next(0) - 108.0);
                    at += 1;
                }
                255 => {
                    let bytes = code.get(at..at + 4)?.try_into().ok()?;
                    pen.stack.push(f64::from(i32::from_be_bytes(bytes)));
                    at += 4;
                }
                10 => {
                    let part = self.parts.get(&(pen.stack.pop()? as usize))?;
                    if self.run(part, pen, depth + 1)? {
                        return Some(true);
                    }
                }
                11 => return Some(false),
                14 => {
                    pen.close();
                    return Some(true);
                }
                12 => {
                    at += 1;
                    match code.get(at - 1)? {
                        6 => {
                            // An accent on a letter.
                            let v: [f64; 5] = pen.stack.get(..5)?.try_into().ok()?;
                            let name = |code: f64| names::name(Way::Standard.letter(code as u8)?);
                            let bearing = pen.bearing;
                            pen.stack.clear();
                            if depth < DEEP {
                                let (base, accent) = (name(v[3])?, name(v[4])?);
                                let mut other = Pen {
                                    steps: pen.steps + STEPS / 8,
                                    ..Pen::default()
                                };
                                self.glyph(&base, &mut other);
                                pen.path.0.append(&mut other.path.0);
                                let mut other = Pen {
                                    steps: pen.steps + STEPS / 4,
                                    ..Pen::default()
                                };
                                self.glyph(&accent, &mut other);
                                let by = [bearing - v[0] + v[1], v[2]];
                                let moved = other.path.map(|p| [p[0] + by[0], p[1] + by[1]]);
                                pen.path.0.extend(moved.0);
                            }
                            return Some(true);
                        }
                        7 => {
                            pen.at = [*pen.stack.first()?, *pen.stack.get(1)?];
                            pen.bearing = pen.at[0];
                            pen.stack.clear();
                        }
                        12 => {
                            let (b, a) = (pen.stack.pop()?, pen.stack.pop()?);
                            pen.stack.push(a / b);
                        }
                        16 => {
                            let (which, count) = (pen.stack.pop()?, pen.stack.pop()? as usize);
                            let from = pen.stack.len().checked_sub(count)?;
                            let given = pen.stack.split_off(from);
                            pen.other(which as i64, &given);
                        }
                        17 => {
                            let v = pen.given.pop().unwrap_or(0.0);
                            pen.stack.push(v);
                        }
                        33 => {
                            pen.at = [*pen.stack.first()?, *pen.stack.get(1)?];
                            pen.stack.clear();
                        }
                        // Hints.
                        _ => pen.stack.clear(),
                    }
                }
                _ => {
                    let v = std::mem::take(&mut pen.stack);
                    let v = |i: usize| v.get(i).copied().unwrap_or(0.0);
                    match b {
                        4 => pen.go([0.0, v(0)]),
                        5 => pen.line([v(0), v(1)]),
                        6 => pen.line([v(0), 0.0]),
                        7 => pen.line([0.0, v(0)]),
                        8 => pen.curve([v(0), v(1)], [v(2), v(3)], [v(4), v(5)]),
                        9 => pen.close(),
                        13 => {
                            pen.at = [v(0), 0.0];
                            pen.bearing = v(0);
                        }
                        21 => pen.go([v(0), v(1)]),
                        22 => pen.go([v(0), 0.0]),
                        30 => pen.curve([0.0, v(0)], [v(1), v(2)], [v(3), 0.0]),
                        31 => pen.curve([v(0), 0.0], [v(1), v(2)], [0.0, v(3)]),
                        // Hints.
                        _ => {}
                    }
                }
            }
        }
        Some(false)
    }
}

#[derive(Default)]
struct Pen {
    path: Path,
    at: P,
    bearing: f64,
    stack: Vec<f64>,
    /// What other programs hand back.
    given: Vec<f64>,
    /// The points of a flat curve that is under way.
    flex: Option<Vec<P>>,
    steps: usize,
}

impl Pen {
    fn by(&mut self, [x, y]: P) -> P {
        self.at = [self.at[0] + x, self.at[1] + y];
        self.at
    }

    fn go(&mut self, by: P) {
        let to = self.by(by);
        match &mut self.flex {
            Some(points) => points.push(to),
            None => self.path.0.push(Step::Move(to)),
        }
    }

    fn line(&mut self, by: P) {
        let to = self.by(by);
        self.path.0.push(Step::Line(to));
    }

    fn curve(&mut self, a: P, b: P, c: P) {
        let points = [a, b, c].map(|p| self.by(p));
        self.path
            .0
            .push(Step::Curve(points[0], points[1], points[2]));
    }

    fn close(&mut self) {
        if !matches!(self.path.0.last(), None | Some(Step::Close)) {
            self.path.0.push(Step::Close);
        }
    }

    fn other(&mut self, which: i64, given: &[f64]) {
        match which {
            1 => self.flex = Some(Vec::new()),
            2 => {}
            0 => {
                if let Some([_, a, b, c, d, e, f]) = self.flex.take().as_deref() {
                    self.path.0.push(Step::Curve(*a, *b, *c));
                    self.path.0.push(Step::Curve(*d, *e, *f));
                    self.at = *f;
                }
                self.given = vec![self.at[1], self.at[0]];
            }
            // Changes the hints. The part it asks for does nothing here.
            3 => self.given = vec![3.0],
            _ => self.given = given.iter().rev().copied().collect(),
        }
    }
}

/// `dup 65 /A put` for each code, or the standard way.
fn encoding(open: &[u8]) -> HashMap<u8, String> {
    let mut all = HashMap::new();
    let Some(at) = find(open, b"/Encoding") else {
        return all;
    };
    let mut lexer = Lexer::new(open, at + 9);
    if lexer.clone().object(false) == Some(Obj::Word("StandardEncoding".into())) {
        for code in 0..=255 {
            if let Some(name) = Way::Standard.letter(code).and_then(names::name) {
                all.insert(code, name);
            }
        }
        return all;
    }
    while let Some(word) = lexer.object(false) {
        match word {
            Obj::Word(word) if &*word == "dup" => {
                let (code, name) = (lexer.object(false), lexer.object(false));
                if let (Some(Obj::Num(code)), Some(Obj::Name(name))) = (code, name) {
                    all.insert(code as u8, name.to_string());
                }
            }
            Obj::Word(word) if matches!(&*word, "def" | "readonly") => break,
            _ => {}
        }
    }
    all
}
