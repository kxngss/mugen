//! Tables from the codes in a text to numbers of glyphs, or to letters.

use super::syntax::{Lexer, Obj};
use std::collections::HashMap;
use std::rc::Rc;

/// Most codes one table may name.
const MOST: usize = 1 << 20;

#[derive(Default)]
pub struct Map {
    /// How many bytes a code has, by where it lies.
    spaces: Vec<(usize, u32, u32)>,
    /// What stretches of codes become, by the bytes in a code.
    ranges: Vec<(usize, u32, u32, u32)>,
    letters: HashMap<u32, String>,
    pub down: bool,
    /// Another table that this one goes on from.
    pub base: Option<String>,
}

fn code(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |v, b| v << 8 | u32::from(*b))
}

fn utf16(bytes: &[u8]) -> String {
    let units = bytes.chunks(2).map(|u| code(u) as u16);
    let text = char::decode_utf16(units).map(|c| c.unwrap_or('\0'));
    text.filter(|c| *c != '\0').collect()
}

fn text(lexer: &mut Lexer) -> Option<Rc<[u8]>> {
    match lexer.object(false) {
        Some(Obj::Str(bytes)) if !bytes.is_empty() => Some(bytes),
        _ => None,
    }
}

impl Map {
    /// Two bytes for each glyph, which are its number.
    pub fn same(down: bool) -> Self {
        Self {
            spaces: vec![(2, 0, 0xFFFF)],
            ranges: vec![(2, 0, 0xFFFF, 0)],
            down,
            ..Self::default()
        }
    }

    pub fn read(bytes: &[u8]) -> Self {
        let mut map = Self::default();
        let mut lexer = Lexer::new(bytes, 0);
        let mut last = Obj::Null;
        while let Some(object) = lexer.object(false) {
            if let Obj::Word(word) = &object {
                match &**word {
                    "begincodespacerange" => {
                        while let Some(a) = text(&mut lexer)
                            && let Some(b) = text(&mut lexer)
                        {
                            map.spaces.push((a.len().min(4), code(&a), code(&b)));
                        }
                    }
                    "usecmap" => map.base = last.name().map(str::to_owned),
                    word @ ("begincidrange" | "begincidchar") => {
                        while let Some(a) = text(&mut lexer)
                            && let Some(b) = if word == "begincidrange" {
                                text(&mut lexer)
                            } else {
                                Some(a.clone())
                            }
                            && let Some(Obj::Num(to)) = lexer.object(false)
                            && map.ranges.len() < MOST
                        {
                            map.ranges.push((a.len(), code(&a), code(&b), to as u32));
                        }
                    }
                    "beginbfchar" => {
                        while let Some(a) = text(&mut lexer)
                            && let Some(b) = text(&mut lexer)
                            && map.letters.len() < MOST
                        {
                            map.letters.insert(code(&a), utf16(&b));
                        }
                    }
                    "beginbfrange" => loop {
                        let pair = (lexer.object(false), lexer.object(false));
                        let (Some(Obj::Str(a)), Some(Obj::Str(b))) = pair else {
                            break;
                        };
                        let (from, to) = (code(&a), code(&b));
                        let count = (to.saturating_sub(from) as usize).min(0xFFFF);
                        match lexer.object(false) {
                            Some(Obj::Str(first)) => {
                                for i in 0..=count {
                                    let mut own = first.to_vec();
                                    // Only the last part of it counts up.
                                    let at = own.len().saturating_sub(2);
                                    let sum = (code(&own[at..]) as usize + i) as u16;
                                    if own.len() < 2 {
                                        own = vec![0, sum as u8];
                                    } else {
                                        own[at..].copy_from_slice(&sum.to_be_bytes());
                                    }
                                    map.letters.insert(from + i as u32, utf16(&own));
                                }
                            }
                            Some(Obj::List(all)) => {
                                for (i, own) in all.iter().take(count + 1).enumerate() {
                                    if let Obj::Str(own) = own {
                                        map.letters.insert(from + i as u32, utf16(own));
                                    }
                                }
                            }
                            _ => break,
                        }
                        if map.letters.len() >= MOST {
                            break;
                        }
                    },
                    _ => {}
                }
            }
            if let (Some("WMode"), Obj::Num(v)) = (last.name(), &object) {
                map.down = *v == 1.0;
            }
            last = object;
        }
        map
    }

    /// What follows from the table this one goes on from.
    pub fn on(&mut self, base: Self) {
        self.spaces.extend(base.spaces);
        self.ranges.splice(0..0, base.ranges);
        for (code, text) in base.letters {
            self.letters.entry(code).or_insert(text);
        }
    }

    /// The next code in a text, and how many bytes it has.
    pub fn next(&self, bytes: &[u8]) -> (u32, usize) {
        for long in 1..=4.min(bytes.len()) {
            let own = code(&bytes[..long]);
            let within = |&(wide, from, to): &(usize, u32, u32)| {
                // Every byte has to lie between its own ends.
                wide == long
                    && (0..long).all(|i| {
                        let part = |v: u32| v >> (8 * i) & 255;
                        (part(from)..=part(to)).contains(&part(own))
                    })
            };
            if self.spaces.iter().any(within) {
                return (own, long);
            }
        }
        let long = self.spaces.iter().map(|s| s.0).min().unwrap_or(1);
        let long = long.clamp(1, bytes.len().max(1)).min(bytes.len());
        (code(&bytes[..long]), long)
    }

    pub fn number(&self, code: u32, long: usize) -> Option<u32> {
        let found = self
            .ranges
            .iter()
            .rfind(|(wide, from, to, _)| *wide == long && (*from..=*to).contains(&code));
        found.map(|(_, from, _, to)| to.wrapping_add(code - from))
    }

    pub fn letters(&self, code: u32) -> Option<&str> {
        self.letters
            .get(&code)
            .map(String::as_str)
            .filter(|text| !text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_become_numbers_and_letters() {
        let map = Map::read(
            b"/WMode 1 def 2 begincodespacerange <00> <7F> <8140> <9FFC> endcodespacerange
            1 begincidrange <20> <7e> 100 endcidrange 1 begincidchar <8141> 7 endcidchar
            2 beginbfchar <01> <00660069> <02> <D83DDE00> endbfchar
            2 beginbfrange <10> <12> <0041> <20> <21> [<0058> <0059>] endbfrange",
        );
        assert!(map.down);
        assert_eq!(map.next(&[0x21, 0x22]), (0x21, 1));
        assert_eq!(map.next(&[0x81, 0x41]), (0x8141, 2));
        assert_eq!(map.number(0x21, 1), Some(101));
        assert_eq!(map.number(0x8141, 2), Some(7));
        assert_eq!(map.letters(1), Some("fi"));
        assert_eq!(map.letters(2), Some("😀"));
        assert_eq!(map.letters(0x12), Some("C"));
        assert_eq!(map.letters(0x21), Some("Y"));
        assert_eq!(map.letters(0x22), None);
        assert_eq!(Map::same(false).next(&[1]), (1, 1));
    }
}
