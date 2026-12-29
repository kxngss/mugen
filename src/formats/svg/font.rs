//! A font as a web font with only the letters a file uses. Its tables for joining and spacing
//! letters stay, so that a browser puts words together as the board does.

use crate::formats::pdf::font::{contours, outlined};
use crate::formats::scene::Font;
use rune_font::Tag;
use std::collections::BTreeSet;

/// The font with the outlines of `glyphs`, and those that stand for `letters`. `None` if it lacks
/// something a browser insists on.
pub fn woff(font: &Font, glyphs: &BTreeSet<u16>, letters: &BTreeSet<char>) -> Option<Vec<u8>> {
    let face = font.face()?;
    let table = |tag: &[u8; 4]| face.table_data(Tag::new(*tag)).map(<[u8]>::to_vec);
    let mut wanted = glyphs.clone();
    if let Ok(map) = face.cmap() {
        wanted.extend(letters.iter().filter_map(|c| map.map(*c)).map(|id| id.0));
    }
    let maxp = table(b"maxp")?;
    let count = u16::from_be_bytes([*maxp.get(4)?, *maxp.get(5)?]);
    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), vec![0u32], Vec::new());
    let (mut most_points, mut most_contours) = (0, 0);
    for glyph in 0..count {
        let (mut advance, mut left) = (0u16, 0i16);
        if wanted.contains(&glyph) {
            advance = (font.advance(glyph) * font.units).round() as u16;
            let shape = contours(&font.outline(glyph), font.units);
            if !shape.is_empty() {
                let points = shape.iter().flatten().map(|p| (p.0, p.1));
                let own = points.fold(
                    [i16::MAX, i16::MAX, i16::MIN, i16::MIN],
                    |[l, b, r, t], (x, y)| [l.min(x), b.min(y), r.max(x), t.max(y)],
                );
                left = own[0];
                most_contours = most_contours.max(shape.len());
                most_points = most_points.max(shape.iter().map(Vec::len).sum());
                outlined(&shape, own, &mut glyf);
            }
        }
        loca.push(glyf.len() as u32);
        hmtx.extend(advance.to_be_bytes());
        hmtx.extend(left.to_be_bytes());
    }
    // An empty table counts as a missing one.
    if glyf.is_empty() {
        glyf.extend([0; 4]);
    }
    let mut head = table(b"head").filter(|head| head.len() >= 54)?;
    head[8..12].fill(0);
    head[50..54].copy_from_slice(&[0, 1, 0, 0]);
    let mut hhea = table(b"hhea").filter(|hhea| hhea.len() >= 36)?;
    hhea[34..36].copy_from_slice(&count.to_be_bytes());
    let mut limits = 0x0001_0000u32.to_be_bytes().to_vec();
    for v in [count, most_points as u16, most_contours as u16, 0, 0, 2] {
        limits.extend(v.to_be_bytes());
    }
    limits.resize(32, 0);
    let post = table(b"post").unwrap_or_else(|| {
        let mut post = 0x0003_0000u32.to_be_bytes().to_vec();
        post.resize(32, 0);
        post
    });
    let mut tables = vec![
        (*b"OS/2", table(b"OS/2")?),
        (*b"cmap", table(b"cmap")?),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca.iter().flat_map(|v| v.to_be_bytes()).collect()),
        (*b"maxp", limits),
        (*b"name", table(b"name")?),
        (*b"post", post),
    ];
    for tag in [b"GDEF", b"GPOS", b"GSUB", b"kern"] {
        tables.extend(table(tag).map(|bytes| (*tag, bytes)));
    }
    tables.sort_by_key(|(tag, _)| *tag);
    Some(bound(&tables))
}

fn sum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0, |sum, part| {
        let mut word = [0; 4];
        word[..part.len()].copy_from_slice(part);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Tables as one file, each packed by itself.
fn bound(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut at = 44 + tables.len() * 20;
    let whole: usize = tables.iter().map(|t| t.1.len().next_multiple_of(4)).sum();
    let whole = 12 + tables.len() * 16 + whole;
    let (mut list, mut body) = (Vec::new(), Vec::new());
    for (tag, bytes) in tables {
        let packed = rune_deflate::compress_zlib(bytes, 6);
        let kept = if packed.len() < bytes.len() { &packed } else { bytes };
        list.extend(tag);
        for v in [at as u32, kept.len() as u32, bytes.len() as u32, sum(bytes)] {
            list.extend(v.to_be_bytes());
        }
        body.extend(kept);
        body.resize(body.len().next_multiple_of(4), 0);
        at = 44 + tables.len() * 20 + body.len();
    }
    let mut out = b"wOFF\0\x01\0\0".to_vec();
    out.extend((at as u32).to_be_bytes());
    out.extend((tables.len() as u16).to_be_bytes());
    out.extend([0; 2]);
    out.extend((whole as u32).to_be_bytes());
    out.resize(44, 0);
    out.extend(list);
    out.extend(body);
    out
}

/// What a font is called, how heavy it is and whether it leans.
pub fn named(font: &Font) -> (String, u16, bool) {
    let face = font.face();
    let name = face.as_ref().and_then(|face| {
        let names = face.name().ok()?;
        // Families of more than four faces have their name here.
        names.get(16).or_else(|| names.family_name())
    });
    let name: String = (name.unwrap_or_default().chars())
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect();
    let os2 = face.as_ref().and_then(|face| face.os2().ok());
    let own = os2.as_ref().map_or(400, |os2| os2.weight_class);
    let axes = face.as_ref().and_then(|face| face.fvar().ok().flatten());
    let set = axes.and_then(|axes| {
        let (i, axis) = axes.axes().enumerate().find(|(_, a)| a.tag == Tag(*b"wght"))?;
        let at = f64::from(*font.coords.get(i)?) / 16_384.0;
        let [low, usual, high] = [axis.min_value, axis.default_value, axis.max_value]
            .map(|v| f64::from(v.0) / 65_536.0);
        let way = if at < 0.0 { usual - low } else { high - usual };
        Some(((usual + at * way) / 10.0).round() as u16 * 10)
    });
    let leans = os2.is_some_and(|os2| os2.fs_selection & 0x201 != 0);
    let name = name.trim();
    let name = if name.is_empty() { "Font" } else { name };
    (name.into(), set.unwrap_or(own).clamp(1, 1000), leans || font.slant)
}

/// Whether its maker lets its shapes be put into a file.
pub fn free(font: &Font) -> bool {
    let os2 = font.face().and_then(|face| face.os2().ok());
    os2.is_none_or(|os2| os2.fs_type & 0xf != 2)
}
