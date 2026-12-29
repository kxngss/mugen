//! The few colours, sizes and faces tldraw draws with, and which of them comes closest.

use crate::formats::color::apart;

/// A colour by name, and what it is in lines, fills and notes.
pub struct Ink {
    pub name: &'static str,
    pub line: u32,
    /// What the fill called "solid" looks like, which is a pale one.
    pub pale: u32,
    pub hatch: u32,
    pub note: u32,
    pub marker: u32,
    pub lined: u32,
}

const fn ink(name: &'static str, all: [u32; 6]) -> Ink {
    let [line, pale, hatch, note, marker, lined] = all;
    Ink {
        name,
        line,
        pale,
        hatch,
        note,
        marker,
        lined,
    }
}

#[rustfmt::skip]
pub const INKS: [Ink; 13] = [
    ink("black", [0x1d1d1d, 0xe8e8e8, 0x494949, 0xfce19c, 0xfddd00, 0x363636]),
    ink("grey", [0x9fa8b2, 0xeceef0, 0xbcc3c9, 0xc0cad3, 0xcbe7f1, 0xbbc1c9]),
    ink("light-violet", [0xe085f4, 0xf5eafa, 0xe9acf8, 0xdfb0f9, 0xff88ff, 0xe9abf7]),
    ink("violet", [0xae3ec9, 0xecdcf2, 0xbd63d3, 0xdb91fd, 0xc77cff, 0xbe68d4]),
    ink("blue", [0x4465e9, 0xdce1f8, 0x6681ee, 0x8aa3ff, 0x10acff, 0x6580ec]),
    ink("light-blue", [0x4ba1f1, 0xddedfa, 0x6fbbf8, 0x9bc4fd, 0x00f4ff, 0x7abaf5]),
    ink("yellow", [0xf1ac4b, 0xf9f0e6, 0xfecb92, 0xfed49a, 0xfddd00, 0xf5c27a]),
    ink("orange", [0xe16919, 0xf8e2d4, 0xf78438, 0xfaa475, 0xffa500, 0xea8643]),
    ink("green", [0x099268, 0xd3e9e3, 0x39a785, 0x6fc896, 0x00ffc8, 0x0bad7c]),
    ink("light-green", [0x4cb05e, 0xdbf0e0, 0x65cb78, 0x98d08a, 0x65f641, 0x7ec88c]),
    ink("light-red", [0xf87777, 0xf4dadb, 0xfe9e9e, 0xf7a5a1, 0xff7fa3, 0xf99a9a]),
    ink("red", [0xe03131, 0xf4dadb, 0xe55959, 0xfc8282, 0xff636e, 0xe75f5f]),
    ink("white", [0xffffff, 0xf5f5f5, 0xf9f9f9, 0xffffff, 0xffffff, 0xffffff]),
];

/// The page, and what the fill called "semi" looks like on it.
pub const PAGE: u32 = 0xf9fafb;
pub const SEMI: u32 = 0xfcfffe;

pub const SIZES: [&str; 4] = ["s", "m", "l", "xl"];
/// Widths of lines, and letter sizes of texts, of words in shapes and of words on arrows.
pub const LINES: [f64; 4] = [2.0, 3.5, 5.0, 10.0];
pub const TEXTS: [f64; 4] = [18.0, 24.0, 36.0, 44.0];
pub const LABELS: [f64; 4] = [18.0, 22.0, 26.0, 32.0];
pub const ON_ARROWS: [f64; 4] = [18.0, 20.0, 24.0, 28.0];
/// Line height of everything written.
pub const LINE_GAP: f64 = 1.35;
/// Room around words in a shape or a note, and the side of a note.
pub const ROOM: f64 = 16.0;
pub const NOTE: f64 = 200.0;

/// The ink a name stands for. Colours people add themselves are taken as black.
pub fn named(name: &str) -> Option<&'static Ink> {
    INKS.iter().find(|ink| ink.name == name)
}

/// The place of a size in the lists above.
pub fn size(name: &str) -> usize {
    SIZES.iter().position(|size| *size == name).unwrap_or(1)
}

/// The ink one of whose tones, picked by `of`, is closest to a colour, and whether it is that
/// very colour.
pub fn closest(rgb: u32, of: fn(&Ink) -> u32) -> (&'static Ink, bool) {
    let far = |ink: &Ink| apart(of(ink), rgb);
    let best = INKS
        .iter()
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap_or(&INKS[0]);
    (best, of(best) == rgb)
}
