//! What a CFF font says about its glyphs. Rune draws them, but does not tell their names.

use super::names::{self, Way};
use std::collections::HashMap;

/// How the glyphs of a font are told apart.
pub struct Facts {
    /// Whether they have numbers instead of names.
    pub numbered: bool,
    pub by_name: HashMap<String, u16>,
    pub by_number: HashMap<u32, u16>,
    /// The glyph for each code, if the font says so itself.
    pub by_code: HashMap<u8, u16>,
}

fn number(bytes: &[u8], at: usize, wide: usize) -> Option<usize> {
    let part = bytes.get(at..at.checked_add(wide)?)?;
    Some(part.iter().fold(0, |v, b| v << 8 | usize::from(*b)))
}

/// The places of the things in a list, and where the list ends.
fn index(bytes: &[u8], at: usize) -> Option<(Vec<(usize, usize)>, usize)> {
    let count = number(bytes, at, 2)?;
    if count == 0 {
        return Some((Vec::new(), at + 2));
    }
    let wide = number(bytes, at + 2, 1).filter(|wide| (1..=4).contains(wide))?;
    let base = at + 3 + (count + 1) * wide - 1;
    let ends = (0..=count).map(|i| Some(base + number(bytes, at + 3 + i * wide, wide)?));
    let ends: Vec<usize> = ends.collect::<Option<_>>()?;
    let all = ends.windows(2).map(|w| (w[0], w[1])).collect();
    Some((all, ends[count]))
}

/// The numbers before each word of a dictionary.
fn dictionary(bytes: &[u8]) -> HashMap<u16, Vec<i64>> {
    let (mut all, mut held, mut at) = (HashMap::new(), Vec::new(), 0);
    while let Some(&b) = bytes.get(at) {
        at += 1;
        let next = |i: usize| i64::from(bytes.get(at + i).copied().unwrap_or(0));
        match b {
            12 => {
                all.insert(0x0C00 | next(0) as u16, std::mem::take(&mut held));
                at += 1;
            }
            0..=21 => {
                all.insert(u16::from(b), std::mem::take(&mut held));
            }
            28 => {
                held.push(i64::from((next(0) << 8 | next(1)) as i16));
                at += 2;
            }
            29 => {
                let v = next(0) << 24 | next(1) << 16 | next(2) << 8 | next(3);
                held.push(i64::from(v as i32));
                at += 4;
            }
            30 => {
                // A broken number. None that matters here is one.
                while bytes.get(at).is_some_and(|b| b & 15 != 15) {
                    at += 1;
                }
                at += 1;
                held.push(0);
            }
            32..=246 => held.push(i64::from(b) - 139),
            247..=250 => {
                held.push((i64::from(b) - 247) * 256 + next(0) + 108);
                at += 1;
            }
            251..=254 => {
                held.push(-(i64::from(b) - 251) * 256 - next(0) - 108);
                at += 1;
            }
            _ => {}
        }
    }
    all
}

impl Facts {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (_, at) = index(bytes, number(bytes, 2, 1)?)?;
        let (tops, at) = index(bytes, at)?;
        let (strings, _) = index(bytes, at)?;
        let (from, to) = *tops.first()?;
        let top = dictionary(bytes.get(from..to)?);
        let first = |key: u16| top.get(&key).and_then(|v| v.first()).copied();
        let place = |key: u16| usize::try_from(first(key).unwrap_or(0)).ok();
        let count = index(bytes, place(17)?)?.0.len();
        let numbered = top.contains_key(&0x0C1E);
        // What each glyph is: a number for its name, or just a number.
        let mut ids: Vec<usize> = vec![0];
        let charset = place(15)?;
        if charset > 2 {
            let kind = number(bytes, charset, 1)?;
            let mut at = charset + 1;
            while ids.len() < count {
                let Some(id) = number(bytes, at, 2) else {
                    break;
                };
                let wide = kind.min(2);
                let more = number(bytes, at + 2, wide).unwrap_or(0);
                at += 2 + wide;
                ids.extend((id..=id + more).take(count - ids.len()));
            }
        } else {
            ids.extend(1..count.max(1));
        }
        let mut facts = Self {
            numbered,
            by_name: HashMap::new(),
            by_number: HashMap::new(),
            by_code: HashMap::new(),
        };
        let glyphs = ids.iter().enumerate();
        let glyphs = glyphs.filter_map(|(i, id)| Some((u16::try_from(i).ok()?, *id)));
        if numbered {
            facts.by_number = glyphs.map(|(glyph, id)| (id as u32, glyph)).collect();
            return Some(facts);
        }
        let mut at_id = HashMap::new();
        for (glyph, id) in glyphs {
            at_id.entry(id).or_insert(glyph);
            let own = || {
                let (from, to) = *strings.get(id.checked_sub(391)?)?;
                Some(String::from_utf8_lossy(bytes.get(from..to)?).into_owned())
            };
            if let Some(name) = own().or_else(|| names::standard(id).filter(|_| id < 391)) {
                facts.by_name.entry(name).or_insert(glyph);
            }
        }
        let encoding = place(16)?;
        if encoding < 2 {
            for code in 0..=255 {
                let name = Way::Standard.letter(code).and_then(names::name);
                if let Some(glyph) = name.and_then(|name| facts.by_name.get(&name)) {
                    facts.by_code.insert(code, *glyph);
                }
            }
            return Some(facts);
        }
        let kind = number(bytes, encoding, 1)?;
        let many = number(bytes, encoding + 1, 1)?;
        let (mut at, mut glyph) = (encoding + 2, 1u16);
        for _ in 0..many {
            let code = number(bytes, at, 1)?;
            let more = if kind & 127 == 1 {
                at += 1;
                number(bytes, at, 1)?
            } else {
                0
            };
            at += 1;
            for code in code..=code + more {
                if let Ok(code) = u8::try_from(code) {
                    facts.by_code.insert(code, glyph);
                }
                glyph += 1;
            }
        }
        if kind & 128 != 0 {
            for i in 0..number(bytes, at, 1)? {
                let code = number(bytes, at + 1 + i * 3, 1)?;
                let id = number(bytes, at + 2 + i * 3, 2)?;
                if let Some(glyph) = at_id.get(&id) {
                    facts.by_code.insert(code as u8, *glyph);
                }
            }
        }
        Some(facts)
    }
}
