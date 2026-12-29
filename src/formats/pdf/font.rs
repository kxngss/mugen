//! The letters a file uses, as a small TrueType font of its own.

use crate::formats::scene::{Font, P, Path, Step};
use std::collections::HashMap;
use std::sync::Arc;

/// Most letters one font can hold.
const MOST: usize = 65_000;

/// A font as it goes into the file, with only the letters that are used.
pub struct Subset {
    pub font: Arc<Font>,
    /// The number of the object that stands for it.
    pub id: usize,
    /// Which glyph each number is, what it stands for, and whether it is only there to be found.
    pub glyphs: Vec<(u16, String, bool)>,
    numbers: HashMap<(u16, String, bool), u16>,
    /// Whether its maker lets its shapes be put into a file.
    pub free: bool,
}

/// What the file says about a font besides its program.
pub struct Facts {
    pub name: String,
    pub program: Vec<u8>,
    /// Of all letters, in thousandths of their size.
    pub bounds: [f64; 4],
    pub ascent: f64,
    pub descent: f64,
    pub widths: Vec<f64>,
}

impl Subset {
    pub fn new(font: Arc<Font>, id: usize) -> Self {
        // The lowest bits say what is allowed; 2 on its own is nothing at all.
        let use_ = font.face().and_then(|face| face.os2().ok());
        let free = use_.is_none_or(|os2| os2.fs_type & 0xf != 2);
        Self {
            font,
            id,
            glyphs: Vec::new(),
            numbers: HashMap::new(),
            free,
        }
    }

    /// The number a letter has in the file, or nothing if there is no room for more.
    pub fn number(&mut self, glyph: u16, text: &str, blank: bool) -> Option<u16> {
        let key = (glyph, text.to_owned(), blank);
        if let Some(number) = self.numbers.get(&key) {
            return Some(*number);
        }
        // Zero is for letters that are missing.
        let number = u16::try_from(self.glyphs.len() + 1).ok()?;
        if self.glyphs.len() >= MOST {
            return None;
        }
        self.glyphs.push(key.clone());
        self.numbers.insert(key, number);
        Some(number)
    }

    /// How far each letter moves the next, in thousandths of its size.
    pub fn width(&self, number: u16) -> f64 {
        let glyph = self.glyphs.get(usize::from(number) - 1);
        glyph.map_or(0.0, |g| self.font.advance(g.0) * 1000.0)
    }

    pub fn facts(&self) -> Facts {
        let face = self.font.face();
        let name = face.as_ref().and_then(|face| {
            let names = face.name().ok()?;
            names.postscript_name().or_else(|| names.family_name())
        });
        let plain: String = name
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        // Six letters say that it is only a part of the font, and tell the parts apart.
        let mut tag = self.id;
        let tag: String = (0..6)
            .map(|_| {
                let letter = char::from(b'A' + (tag % 26) as u8);
                tag /= 26;
                letter
            })
            .collect();
        let name = format!("{tag}+{}", if plain.is_empty() { "Font" } else { &plain });
        let hhea = face.as_ref().and_then(|face| face.hhea().ok());
        let part = |v: Option<i16>, usual: f64| {
            v.map_or(usual, |v| f64::from(v) / self.font.units * 1000.0)
        };
        let ascent = part(hhea.as_ref().map(|h| h.ascender), 900.0);
        let descent = part(hhea.as_ref().map(|h| h.descender), -200.0);
        let (program, bounds) = self.program(ascent, descent);
        let numbers = 1..=self.glyphs.len() as u16;
        Facts {
            name,
            program,
            bounds,
            ascent,
            descent,
            widths: numbers.map(|number| self.width(number)).collect(),
        }
    }

    /// The font file, and the box around its letters in thousandths.
    fn program(&self, ascent: f64, descent: f64) -> (Vec<u8>, [f64; 4]) {
        // Whole multiples keep what is whole in the font whole.
        let units = self.font.units * (2048.0 / self.font.units).ceil().max(1.0);
        let units = units.min(16_384.0);
        let (mut glyf, mut loca, mut hmtx) = (Vec::new(), vec![0u32; 2], vec![0u8; 4]);
        let mut around = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
        let (mut most_points, mut most_contours, mut widest) = (0, 0, 0u16);
        for (glyph, _, blank) in &self.glyphs {
            let mut left = 0;
            if !blank {
                let shape = contours(&self.font.outline(*glyph), units);
                if !shape.is_empty() {
                    let points = shape.iter().flatten().map(|p| (p.0, p.1));
                    let own = points.fold(
                        [i16::MAX, i16::MAX, i16::MIN, i16::MIN],
                        |[l, b, r, t], (x, y)| [l.min(x), b.min(y), r.max(x), t.max(y)],
                    );
                    left = own[0];
                    for i in 0..2 {
                        around[i] = around[i].min(own[i]);
                        around[i + 2] = around[i + 2].max(own[i + 2]);
                    }
                    most_contours = most_contours.max(shape.len());
                    most_points = most_points.max(shape.iter().map(Vec::len).sum());
                    outlined(&shape, own, &mut glyf);
                }
            }
            loca.push(glyf.len() as u32);
            let advance = (self.font.advance(*glyph) * units).round() as u16;
            widest = widest.max(advance);
            hmtx.extend(advance.to_be_bytes());
            hmtx.extend(left.to_be_bytes());
        }
        if around[0] > around[2] {
            around = [0; 4];
        }
        let count = self.glyphs.len() as u16 + 1;
        let whole = |v: f64| (v / 1000.0 * units).clamp(-32_000.0, 32_000.0) as i16;
        let mut head = Vec::new();
        head.extend(0x0001_0000u32.to_be_bytes());
        head.extend(0x0001_0000u32.to_be_bytes());
        head.extend([0; 4]);
        head.extend(0x5f0f_3cf5u32.to_be_bytes());
        head.extend(0x000bu16.to_be_bytes());
        head.extend((units as u16).to_be_bytes());
        head.extend([0; 16]);
        around.iter().for_each(|v| head.extend(v.to_be_bytes()));
        for v in [0u16, 8, 2, 1, 0] {
            head.extend(v.to_be_bytes());
        }
        let mut hhea = 0x0001_0000u32.to_be_bytes().to_vec();
        for v in [whole(ascent), whole(descent), 0] {
            hhea.extend(v.to_be_bytes());
        }
        hhea.extend(widest.to_be_bytes());
        for v in [around[0], 0, around[2], 1, 0, 0, 0, 0, 0, 0, 0] {
            hhea.extend(v.to_be_bytes());
        }
        hhea.extend(count.to_be_bytes());
        let mut maxp = 0x0001_0000u32.to_be_bytes().to_vec();
        for v in [count, most_points as u16, most_contours as u16] {
            maxp.extend(v.to_be_bytes());
        }
        maxp.extend([0, 0, 0, 0, 0, 2]);
        maxp.resize(32, 0);
        let loca = loca.iter().flat_map(|v| v.to_be_bytes()).collect();
        let bounds = around.map(|v| f64::from(v) / units * 1000.0);
        let tables = [
            (b"glyf", glyf),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
            (b"loca", loca),
            (b"maxp", maxp),
        ];
        (bound(tables), bounds)
    }
}

/// A corner of a letter, and whether the line goes through it.
pub type Point = (i16, i16, bool);

/// The contours of a letter as TrueType has them, in whole units and bent by one point at a time.
pub fn contours(path: &Path, units: f64) -> Vec<Vec<Point>> {
    let whole = |p: P| p.map(|v| (v * units).round().clamp(-32_000.0, 32_000.0) as i16);
    let mut all: Vec<Vec<Point>> = Vec::new();
    let (mut at, mut start) = ([0.0; 2], [0.0; 2]);
    for step in &path.0 {
        if !matches!(step, Step::Move(_) | Step::Close) && all.is_empty() {
            all.push(vec![(0, 0, true)]);
        }
        match *step {
            Step::Move(p) => {
                let [x, y] = whole(p);
                all.push(vec![(x, y, true)]);
                (at, start) = (p, p);
            }
            Step::Line(p) => {
                let [x, y] = whole(p);
                if let Some(points) = all.last_mut() {
                    points.push((x, y, true));
                }
                at = p;
            }
            Step::Curve(a, b, p) => {
                if let Some(points) = all.last_mut() {
                    bent([at, a, b, p], 0.4 / units, 0, &mut |by, to| {
                        let ([x, y], [u, v]) = (whole(by), whole(to));
                        points.extend([(x, y, false), (u, v, true)]);
                    });
                }
                at = p;
            }
            Step::Close => at = start,
        }
    }
    for points in &mut all {
        points.dedup();
        // The way back to the start is implied.
        while points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
    }
    all.retain(|points| points.len() > 2);
    all
}

/// A curve with two handles as ones with a single handle, no further off than `slack`.
fn bent([a, b, c, d]: [P; 4], slack: f64, depth: u32, put: &mut impl FnMut(P, P)) {
    // Where the one handle would be, seen from either end.
    let one = [0, 1].map(|i| (3.0 * b[i] - a[i]) / 2.0);
    let two = [0, 1].map(|i| (3.0 * c[i] - d[i]) / 2.0);
    let off = (one[0] - two[0]).hypot(one[1] - two[1]) * 0.1;
    let middle = |p: P, q: P| [0, 1].map(|i| (p[i] + q[i]) / 2.0);
    if off <= slack || depth >= 6 {
        return put(middle(one, two), d);
    }
    let (ab, bc, cd) = (middle(a, b), middle(b, c), middle(c, d));
    let (abc, bcd) = (middle(ab, bc), middle(bc, cd));
    let half = middle(abc, bcd);
    bent([a, ab, abc, half], slack, depth + 1, put);
    bent([half, bcd, cd, d], slack, depth + 1, put);
}

/// Writes one letter down as the `glyf` table has it.
pub fn outlined(shape: &[Vec<Point>], around: [i16; 4], out: &mut Vec<u8>) {
    out.extend((shape.len() as i16).to_be_bytes());
    around.iter().for_each(|v| out.extend(v.to_be_bytes()));
    let mut end = 0;
    for contour in shape {
        end += contour.len();
        out.extend((end as u16 - 1).to_be_bytes());
    }
    out.extend([0; 2]);
    let (mut flags, mut xs, mut ys) = (Vec::new(), Vec::new(), Vec::new());
    let (mut x, mut y) = (0i32, 0i32);
    for &(px, py, on) in shape.iter().flatten() {
        let mut flag = u8::from(on);
        let ways = [
            (i32::from(px) - x, &mut xs, 0x02, 0x10),
            (i32::from(py) - y, &mut ys, 0x04, 0x20),
        ];
        for (by, list, short, same) in ways {
            match by {
                0 => flag |= same,
                -255..=255 => {
                    flag |= short | if by > 0 { same } else { 0 };
                    list.push(by.unsigned_abs() as u8);
                }
                _ => list.extend((by as i16).to_be_bytes()),
            }
        }
        flags.push(flag);
        (x, y) = (px.into(), py.into());
    }
    out.extend(flags);
    out.extend(xs);
    out.extend(ys);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// Tables as one font file.
fn bound(tables: [(&[u8; 4], Vec<u8>); 6]) -> Vec<u8> {
    let sum = |bytes: &[u8]| {
        bytes.chunks(4).fold(0u32, |sum, part| {
            let mut word = [0; 4];
            word[..part.len()].copy_from_slice(part);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    let count = tables.len() as u16;
    let mut out = 0x0001_0000u32.to_be_bytes().to_vec();
    let step = count.ilog2() as u16;
    for v in [count, 16 << step, step, count * 16 - (16 << step)] {
        out.extend(v.to_be_bytes());
    }
    let mut at = 12 + tables.len() * 16;
    let mut head = 0;
    for (name, bytes) in &tables {
        out.extend(*name);
        for v in [sum(bytes), at as u32, bytes.len() as u32] {
            out.extend(v.to_be_bytes());
        }
        if *name == b"head" {
            head = at;
        }
        at += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in &tables {
        out.extend(bytes);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let whole = 0xb1b0_afbau32.wrapping_sub(sum(&out));
    out[head + 8..head + 12].copy_from_slice(&whole.to_be_bytes());
    out
}
