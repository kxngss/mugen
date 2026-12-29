//! The pictures of a PDF, as files the board can open.

use super::color::{Space, packed};
use super::fax;
use super::file::{Book, Unpacked};
use super::syntax::{Dict, Obj, Stream};
use crate::formats::object_builders::Pictures;
use crate::formats::pdf::pixels::as_it_is;
use crate::formats::scene::{Photo, Pixels, Tone};
use crate::object::image::Picture;
use std::sync::Arc;

/// Most pixels one picture may have.
const MOST: usize = 1 << 27;

/// Numbers in rows, as many for each pixel as its colours have parts.
struct Samples {
    size: [usize; 2],
    bits: usize,
    parts: usize,
    bytes: Vec<u8>,
}

/// Why there is no picture.
pub enum Missing {
    /// Packed in a way that is not read here.
    Unknown,
    Damaged,
}

impl Samples {
    fn row(&self) -> usize {
        (self.size[0] * self.parts * self.bits).div_ceil(8)
    }

    /// Reads one row of numbers.
    fn numbers(&self, y: usize, out: &mut Vec<u32>) {
        out.clear();
        let row = self.row();
        let bytes = self.bytes.get(y * row..).unwrap_or_default();
        let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
        let count = self.size[0] * self.parts;
        match self.bits {
            8 => out.extend((0..count).map(|i| u32::from(at(i)))),
            16 => {
                out.extend((0..count).map(|i| u32::from(at(2 * i)) << 8 | u32::from(at(2 * i + 1))))
            }
            bits => out.extend((0..count).map(|i| {
                let (from, mask) = (i * bits, (1u32 << bits) - 1);
                u32::from(at(from / 8)) >> (8 - bits - from % 8) & mask
            })),
        }
    }
}

struct Reader<'a> {
    book: &'a Book<'a>,
    dict: &'a Dict,
}

impl Reader<'_> {
    /// Some words have a short form inside a page.
    fn get(&self, long: &str, short: &str) -> Obj {
        let found = self.book.get(self.dict, long);
        if found.is_null() {
            self.book.get(self.dict, short)
        } else {
            found
        }
    }

    fn size(&self) -> Option<[usize; 2]> {
        let side = |long, short| {
            let v = self.get(long, short).num()?;
            (1.0..=60_000.0).contains(&v).then_some(v as usize)
        };
        let size = [side("Width", "W")?, side("Height", "H")?];
        (size[0] * size[1] <= MOST).then_some(size)
    }

    fn samples(&self, unpacked: Unpacked, parts: usize, mask: bool) -> Result<Samples, Missing> {
        let mut size = self.size().ok_or(Missing::Damaged)?;
        let bits = self.get("BitsPerComponent", "BPC").num().unwrap_or(8.0) as usize;
        let mut bits = if mask { 1 } else { bits };
        let mut parts = parts;
        let bytes = match unpacked.format {
            None => unpacked.bytes.to_vec(),
            Some((name, about)) => match &*name {
                "DCTDecode" | "DCT" => {
                    let limits = rune_jpeg::DecodeLimits::default();
                    let info = rune_jpeg::decode_info(&unpacked.bytes, limits);
                    let mixed = info.is_ok_and(|info| info.components().len() == 3);
                    let image = if mixed {
                        rune_jpeg::decode_rgb8(&unpacked.bytes, limits)
                    } else {
                        rune_jpeg::decode_raw(&unpacked.bytes, limits)
                    };
                    let image = image.map_err(|_| Missing::Damaged)?;
                    size = [image.info.width as usize, image.info.height as usize];
                    parts = image.pixels.len() / (size[0] * size[1]).max(1);
                    bits = 8;
                    image.pixels
                }
                "CCITTFaxDecode" | "CCF" => {
                    let number =
                        |key: &str, usual: f64| self.book.get(&about, key).num().unwrap_or(usual);
                    let is = |key: &str| self.book.get(&about, key) == Obj::Bool(true);
                    let settings = fax::Settings {
                        kind: number("K", 0.0) as i64,
                        wide: number("Columns", 1728.0).clamp(1.0, 60_000.0) as usize,
                        tall: size[1],
                        whole_bytes: is("EncodedByteAlign"),
                        black_is_one: is("BlackIs1"),
                    };
                    (bits, parts) = (1, 1);
                    fax::unpack(&unpacked.bytes, &settings, MOST)
                }
                _ => return Err(Missing::Unknown),
            },
        };
        if !matches!(bits, 1 | 2 | 4 | 8 | 16) || parts == 0 || parts > 32 {
            return Err(Missing::Damaged);
        }
        Ok(Samples {
            size,
            bits,
            parts,
            bytes,
        })
    }

    fn decode(&self) -> Vec<[f64; 2]> {
        let numbers = self.book.numbers(&self.get("Decode", "D"));
        numbers.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
    }

    /// How much of each pixel shows, from a picture in greys.
    fn shares(&self, stream: &Stream, mask: bool) -> Result<(Vec<u8>, [usize; 2]), Missing> {
        let samples = self.samples(self.book.unpacked(stream), 1, mask)?;
        let decode = self.decode();
        let [from, to] = decode.first().copied().unwrap_or([0.0, 1.0]);
        // A stencil paints where it is zero.
        let [from, to] = if mask {
            [1.0 - from, 1.0 - to]
        } else {
            [from, to]
        };
        let most = f64::from((1u32 << samples.bits) - 1);
        let table: Vec<u8> = (0..=255.0f64.min(most) as u32)
            .map(|v| {
                let share = f64::from(v) / 255.0f64.min(most);
                ((from + share * (to - from)).clamp(0.0, 1.0) * 255.0).round() as u8
            })
            .collect();
        let [w, h] = samples.size;
        let (mut out, mut row) = (Vec::with_capacity(w * h), Vec::new());
        for y in 0..h {
            samples.numbers(y, &mut row);
            let wide = if samples.bits == 16 { 8 } else { 0 };
            let own = row.iter().step_by(samples.parts);
            out.extend(own.map(|v| table[(v >> wide) as usize]));
        }
        Ok((out, samples.size))
    }
}

/// Reads a picture. `tone` fills those that are only a stencil, `spaces` is where the page keeps
/// its colour spaces.
pub fn read(
    book: &Book,
    pictures: &Pictures,
    stream: &Stream,
    spaces: &Obj,
    tone: Tone,
) -> Result<Photo, Missing> {
    let r = Reader {
        book,
        dict: &stream.dict,
    };
    let mask = r.get("ImageMask", "IM") == Obj::Bool(true);
    if mask {
        let (shares, size) = r.shares(stream, true)?;
        let [_, red, green, blue] = tone.rgb.to_be_bytes();
        let rgba = shares.iter().flat_map(|share| {
            let alpha = f64::from(*share) * tone.alpha;
            [red, green, blue, alpha.round() as u8]
        });
        let pixels = Pixels {
            size,
            rgba: rgba.collect(),
        };
        return made(pictures, &pixels);
    }
    let unpacked = book.unpacked(stream);
    let space = Space::read(book, &r.get("ColorSpace", "CS"), spaces);
    let cover = |key: &str| match r.get(key, key) {
        Obj::Stream(own) => {
            let r = Reader {
                book,
                dict: &own.dict,
            };
            r.shares(&own, key == "Mask").ok()
        }
        _ => None,
    };
    let clear = cover("SMask").or_else(|| cover("Mask"));
    let colors = book.numbers(&r.get("Mask", "Mask"));
    let decode = r.decode();
    if let Some((name, _)) = &unpacked.format
        && matches!(&**name, "DCTDecode" | "DCT")
        && clear.is_none()
        && colors.is_empty()
        && decode.is_empty()
        && matches!(space, None | Some(Space::Grey | Space::Rgb))
        && r.size().is_some()
        && let Ok(info) = rune_jpeg::decode_info(&unpacked.bytes, Default::default())
        && let size = [info.width as usize, info.height as usize]
        && let Some((bytes, _)) = as_it_is(&unpacked.bytes, size)
        && let Some(picture) = pictures.decode(bytes)
    {
        // It can stay the file it is.
        return Ok(Photo::plain(picture));
    }
    let parts = space.as_ref().map_or(3, Space::parts);
    let samples = r.samples(unpacked, parts, false)?;
    let space = space
        .filter(|space| space.parts() == samples.parts)
        .unwrap_or(match samples.parts {
            1 => Space::Grey,
            4 => Space::Cmyk,
            _ => Space::Rgb,
        });
    let mut decode = decode;
    let usual = space.range(samples.bits);
    if decode.len() < usual.len() {
        decode = usual;
    }
    let most = f64::from((1u32 << samples.bits) - 1);
    let own = |i: usize, v: u32| {
        let [from, to] = decode[i];
        from + f64::from(v) / most * (to - from)
    };
    let [w, h] = samples.size;
    let mut rgba = Vec::with_capacity(w * h * 4);
    // Pictures use the same colours over and over.
    let mut known: std::collections::HashMap<u64, [u8; 3]> = Default::default();
    let direct = samples.bits == 8
        && matches!(space, Space::Grey | Space::Rgb)
        && decode.iter().all(|d| *d == [0.0, 1.0]);
    let mut row = Vec::new();
    for y in 0..h {
        samples.numbers(y, &mut row);
        for v in row.chunks_exact(samples.parts) {
            let rgb = if direct {
                let at = |i: usize| v.get(i).copied().unwrap_or(v[0]) as u8;
                [at(0), at(1), at(2)]
            } else {
                let key =
                    (v.len() <= 4).then(|| v.iter().fold(0u64, |key, v| key << 16 | u64::from(*v)));
                let made = || {
                    let own: Vec<f64> = v.iter().enumerate().map(|(i, v)| own(i, *v)).collect();
                    let [_, r, g, b] = packed(space.rgb(&own)).to_be_bytes();
                    [r, g, b]
                };
                match key {
                    Some(key) => {
                        if known.len() > 1 << 16 {
                            known.clear();
                        }
                        *known.entry(key).or_insert_with(made)
                    }
                    None => made(),
                }
            };
            // Colours in a span may stand for nothing at all.
            let gone = colors.len() >= 2 * v.len()
                && v.iter()
                    .enumerate()
                    .all(|(i, v)| (colors[2 * i]..=colors[2 * i + 1]).contains(&f64::from(*v)));
            rgba.extend([rgb[0], rgb[1], rgb[2], if gone { 0 } else { 255 }]);
        }
    }
    let mut pixels = Pixels { size: [w, h], rgba };
    if let Some((shares, size)) = clear {
        // Both get as fine as the finer one is.
        let full = [size[0].max(w), size[1].max(h)];
        if full != [w, h] && full[0] * full[1] <= MOST {
            pixels = scaled(&pixels, full);
        }
        let [w, h] = pixels.size;
        for y in 0..h {
            for x in 0..w {
                let at = y * size[1] / h * size[0] + x * size[0] / w;
                pixels.rgba[(y * w + x) * 4 + 3] = shares[at];
            }
        }
    }
    made(pictures, &pixels)
}

fn scaled(pixels: &Pixels, [w, h]: [usize; 2]) -> Pixels {
    let [from_w, from_h] = pixels.size;
    // Between the four nearest.
    let spot = |at: usize, to: usize, from: usize| {
        let at = ((at as f64 + 0.5) * from as f64 / to as f64 - 0.5).clamp(0.0, from as f64 - 1.0);
        (at as usize, (at as usize + 1).min(from - 1), at.fract())
    };
    let columns: Vec<_> = (0..w).map(|x| spot(x, w, from_w)).collect();
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let (above, below, down) = spot(y, h, from_h);
        for (left, right, over) in &columns {
            for i in 0..4 {
                let at = |x: &usize, y: usize| f64::from(pixels.rgba[(y * from_w + x) * 4 + i]);
                let side = |y: usize| at(left, y) + (at(right, y) - at(left, y)) * over;
                rgba.push((side(above) + (side(below) - side(above)) * down).round() as u8);
            }
        }
    }
    Pixels { size: [w, h], rgba }
}

pub fn made(pictures: &Pictures, pixels: &Pixels) -> Result<Photo, Missing> {
    let [w, h] = pixels.size.map(|v| v as u32);
    let png = rune::encode_png_rgba8(w, h, &pixels.rgba).map_err(|_| Missing::Damaged)?;
    let picture: Arc<Picture> = pictures.decode(png).ok_or(Missing::Damaged)?;
    Ok(Photo::plain(picture))
}
