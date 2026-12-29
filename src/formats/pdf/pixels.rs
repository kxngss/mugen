//! Pictures as a PDF holds them, and the pixels of pictures and effects for it and for an SVG.

use super::Packing;
use crate::formats::scene::pixels::Canvas;
use crate::formats::scene::{Item, Matrix, Photo, Pixels, Soft};
use rune_deflate::compress_zlib;
use std::sync::atomic::AtomicBool;

/// Most pixels one effect may take. Larger ones get coarser.
const MOST_PIXELS: f64 = 36e6;

/// A picture ready for the file: what its dictionary says, and its bytes.
pub struct Packed {
    pub about: String,
    pub bytes: Vec<u8>,
}

/// Colours, and the opacity on its own if there is any to speak of.
pub fn packed(pixels: &Pixels, packing: Packing, quality: u8) -> (Packed, Option<Packed>) {
    let [w, h] = pixels.size;
    let all = || pixels.rgba.chunks_exact(4);
    let grey = all().all(|p| p[0] == p[1] && p[1] == p[2]);
    let clear = all().any(|p| p[3] < 255).then(|| {
        let alpha: Vec<u8> = all().map(|p| p[3]).collect();
        flat(&alpha, w, h, 1)
    });
    let parts = if grey { 1 } else { 3 };
    let raw: Vec<u8> = all().flat_map(|p| p[..parts].iter().copied()).collect();
    let exact = flat(&raw, w, h, parts);
    let photo = match packing {
        Packing::Exact => false,
        Packing::Jpeg => true,
        // Drawings pack well without a loss. What does not is a photo.
        Packing::Auto => w * h > 4096 && exact.bytes.len() * 5 > raw.len(),
    };
    if photo {
        let rgb: Vec<u8> = all().flat_map(|p| p[..3].iter().copied()).collect();
        let packed = rune::encode_jpeg_rgb8(w as u32, h as u32, &rgb, quality.clamp(1, 100));
        if let Ok(bytes) = packed
            && bytes.len() < exact.bytes.len()
        {
            return (jpeg(bytes, [w, h], 3), clear);
        }
    }
    (exact, clear)
}

pub fn jpeg(bytes: Vec<u8>, [w, h]: [usize; 2], parts: usize) -> Packed {
    Packed {
        about: about(w, h, parts, "/Filter/DCTDecode"),
        bytes,
    }
}

fn about(w: usize, h: usize, parts: usize, filter: &str) -> String {
    let space = if parts == 1 { "Gray" } else { "RGB" };
    format!(
        "/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8\
         /ColorSpace/Device{space}{filter}"
    )
}

/// Without a loss: every row as what differs from the pixels before or above, whichever is less.
fn flat(raw: &[u8], w: usize, h: usize, parts: usize) -> Packed {
    let wide = w * parts;
    let mut rows = Vec::with_capacity(raw.len() + h);
    let none = vec![0u8; wide];
    let mut above: &[u8] = &none;
    let mut tries: [Vec<u8>; 3] = Default::default();
    for row in raw.chunks_exact(wide.max(1)) {
        tries.iter_mut().for_each(Vec::clear);
        for (i, &v) in row.iter().enumerate() {
            let left = if i < parts { 0 } else { row[i - parts] };
            tries[0].push(v);
            tries[1].push(v.wrapping_sub(left));
            tries[2].push(v.wrapping_sub(above[i]));
        }
        let cost = |row: &Vec<u8>| -> u32 {
            row.iter()
                .map(|v| u32::from((*v as i8).unsigned_abs()))
                .sum()
        };
        let best = (0..3).min_by_key(|i| cost(&tries[*i])).unwrap_or(0);
        rows.push(best as u8);
        rows.extend_from_slice(&tries[best]);
        above = row;
    }
    let filter =
        format!("/Filter/FlateDecode/DecodeParms<</Predictor 15/Colors {parts}/Columns {w}>>");
    Packed {
        about: about(w, h, parts, &filter),
        bytes: compress_zlib(&rows, 6),
    }
}

/// A JPEG file that can go into a PDF as it is, without what cameras write about themselves and
/// where they were. Gives its number of colours too.
pub fn as_it_is(bytes: &[u8], size: [usize; 2]) -> Option<(Vec<u8>, usize)> {
    let mut at = bytes.starts_with(&[0xff, 0xd8]).then_some(2)?;
    let mut out = bytes[..2].to_vec();
    let mut parts = None;
    loop {
        let [0xff, kind, a, b] = *bytes.get(at..at + 4)? else {
            return None;
        };
        let long = 2 + usize::from(u16::from_be_bytes([a, b]));
        let body = bytes.get(at + 4..at + long)?;
        match kind {
            // Turned pictures would have to be turned back.
            0xe1 if turned(body) => return None,
            0xe1..=0xed | 0xef | 0xfe => {}
            // Baseline and progressive, which is all a PDF may have.
            0xc0..=0xc2 => {
                let [8, a, b, c, d, n, ..] = *body else {
                    return None;
                };
                let [h, w] = [[a, b], [c, d]].map(|v| usize::from(u16::from_be_bytes(v)));
                if [w, h] != size || !matches!(n, 1 | 3) {
                    return None;
                }
                parts = Some(usize::from(n));
                out.extend_from_slice(&bytes[at..at + long]);
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
            0xda => {
                out.extend_from_slice(&bytes[at..]);
                return Some((out, parts?));
            }
            _ => out.extend_from_slice(&bytes[at..at + long]),
        }
        at += long;
    }
}

pub fn was_jpeg(photo: &Photo) -> bool {
    photo.picture.bytes.starts_with(&[0xff, 0xd8])
}

/// The whole pixels that cover what shows of a picture. What is cropped away is in no file.
#[derive(Debug)]
pub struct Part {
    at: [usize; 2],
    own: [usize; 2],
    full: [usize; 2],
    /// Where they begin and end in the square the picture fills.
    ends: [(f64, f64); 2],
    /// The length of the picture's sides where it is drawn.
    sides: [f64; 2],
}

impl Part {
    pub fn of(photo: &Photo, place: &Matrix) -> Option<Self> {
        let full = photo.picture.image.size()?.map(|v| v as usize);
        let [l, t, r, b] = photo.crop;
        let ends = [(l, r, full[0]), (t, b, full[1])].map(|(from, to, size)| {
            let whole = size as f64;
            let first = ((from * whole + 1e-6).floor().max(0.0) as usize).min(size - 1);
            let last = (((1.0 - to) * whole - 1e-6).ceil() as usize).clamp(first + 1, size);
            let shown = (1.0 - from - to).max(1e-9);
            let at = |i: usize| (i as f64 / whole - from) / shown;
            (first, last, at(first), at(last))
        });
        let [(x0, x1, u0, u1), (y0, y1, v0, v1)] = ends;
        let [a, b, x, y, ..] = place.0;
        Some(Self {
            at: [x0, y0],
            own: [x1 - x0, y1 - y0],
            full,
            ends: [(u0, u1), (v0, v1)],
            sides: [a.hypot(b) * (u1 - u0), x.hypot(y) * (v1 - v0)],
        })
    }

    /// From the unit square of these pixels to the one of the picture.
    pub fn spot(&self) -> Matrix {
        let [(u0, u1), (v0, v1)] = self.ends;
        Matrix([u1 - u0, 0.0, 0.0, v1 - v0, u0, v0])
    }

    /// Whether some of them have to be hidden.
    pub fn cuts(&self, photo: &Photo) -> bool {
        self.own != self.full || photo.crop != [0.0; 4]
    }

    /// How many pixels to keep for `scale` of them to a unit.
    pub fn size(&self, photo: &Photo, scale: f64) -> [usize; 2] {
        // Going down by a hair would only cost sharpness.
        [0, 1].map(|i| {
            let want = (self.sides[i] * scale).ceil().max(1.0);
            if photo.hard || self.own[i] as f64 <= want * 1.2 {
                self.own[i]
            } else {
                want as usize
            }
        })
    }

    /// The JPEG file itself and its number of colours, if nothing about it changes.
    pub fn untouched(&self, photo: &Photo, size: [usize; 2]) -> Option<(Vec<u8>, usize)> {
        let same = was_jpeg(photo) && size == self.full && !photo.is_toned();
        same.then(|| as_it_is(&photo.picture.bytes, size)).flatten()
    }

    /// The pixels, toned, as many as `size` says.
    pub fn pixels(&self, photo: &Photo, size: [usize; 2]) -> Option<Pixels> {
        let (at, own) = (self.at, self.own);
        let (w, _, rgba) = photo.picture.image.mip_to_rgba(0)?;
        let wide = w as usize * 4;
        let mut cut = Vec::with_capacity(own[0] * own[1] * 4);
        for y in at[1]..at[1] + own[1] {
            cut.extend_from_slice(rgba.get(y * wide + at[0] * 4..)?.get(..own[0] * 4)?);
        }
        let mut cut = Pixels {
            size: own,
            rgba: cut,
        };
        if size != own {
            cut = smaller(&cut, size);
        }
        if photo.is_toned() {
            for p in cut.rgba.chunks_exact_mut(4) {
                let a = f32::from(p[3]) / 255.0;
                let [r, g, b] = [0, 1, 2].map(|i| f32::from(p[i]) / 255.0 * a);
                let toned = photo.toned([r, g, b, a]);
                if a > 0.0 {
                    (0..3).for_each(|i| p[i] = (toned[i] / a * 255.0).round() as u8);
                }
            }
        }
        Some(cut)
    }
}

/// An effect as pixels.
pub struct Made {
    pub pixels: Pixels,
    /// From the unit square, the picture's top at 0, to where it goes.
    pub place: Matrix,
    /// Whether it was too large for all the pixels asked for.
    pub coarse: bool,
}

/// What has no outline, with `scale` pixels to a unit or as many as fit.
pub fn soft(item: &Item, soft: &Soft, mut scale: f64, stop: &AtomicBool) -> Option<Made> {
    let [l, t, r, b] = item.bounds()?;
    let most = (MOST_PIXELS / ((r - l) * (b - t)).max(1e-9)).sqrt();
    let coarse = most < scale;
    scale = scale.min(most);
    let size = [r - l, b - t].map(|v| ((v * scale).ceil() as usize).max(1));
    let mut canvas = Canvas::new(size);
    let place = Matrix([scale, 0.0, 0.0, scale, -l * scale, -t * scale]);
    canvas.draw(std::slice::from_ref(item), &place, stop);
    let mut pixels = canvas.pixels();
    let (Soft::Shadow { tone, .. } | Soft::Ink { tone, .. }) = soft;
    let [_, red, green, blue] = tone.rgb.to_be_bytes();
    // Clear pixels have the colour too, so none creeps in where programs smooth between them.
    for p in pixels.rgba.chunks_exact_mut(4).filter(|p| p[3] == 0) {
        p[..3].copy_from_slice(&[red, green, blue]);
    }
    let [w, h] = size.map(|v| v as f64 / scale);
    Some(Made {
        pixels,
        place: Matrix([w, 0.0, 0.0, h, l, t]),
        coarse,
    })
}

/// Whether a camera's notes say that the picture is not upright.
fn turned(notes: &[u8]) -> bool {
    let look = || -> Option<bool> {
        let tiff = notes.strip_prefix(b"Exif\0\0")?;
        let little = tiff.starts_with(b"II");
        let number = |at: usize, long: usize| -> Option<usize> {
            let bytes = tiff.get(at..at + long)?;
            let add = |sum: usize, byte: &u8| sum << 8 | usize::from(*byte);
            Some(if little {
                bytes.iter().rev().fold(0, add)
            } else {
                bytes.iter().fold(0, add)
            })
        };
        let list = number(4, 4)?;
        let found = (0..number(list, 2)?)
            .map(|i| list + 2 + i * 12)
            .find(|at| number(*at, 2) == Some(0x0112))?;
        Some(number(found + 8, 2)? != 1)
    };
    look().unwrap_or(false)
}

/// The same picture with fewer pixels, each the mean of those it stands for.
pub fn smaller(pixels: &Pixels, size: [usize; 2]) -> Pixels {
    let [w, h] = pixels.size;
    let [tw, th] = size;
    let spans = |from: usize, to: usize| -> Vec<Vec<(usize, f32)>> {
        let step = from as f64 / to as f64;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f64 * step, (i + 1) as f64 * step);
                (a as usize..(b.ceil() as usize).min(from))
                    .map(|k| {
                        let share = b.min((k + 1) as f64) - a.max(k as f64);
                        (k, (share / step) as f32)
                    })
                    .collect()
            })
            .collect()
    };
    let (across, down) = (spans(w, tw), spans(h, th));
    let mut rgba = Vec::with_capacity(tw * th * 4);
    let mut line = vec![[0f32; 4]; w];
    for rows in &down {
        line.fill([0.0; 4]);
        for &(y, share) in rows {
            let row = pixels.rgba[y * w * 4..(y + 1) * w * 4].chunks_exact(4);
            for (sum, p) in line.iter_mut().zip(row) {
                let a = f32::from(p[3]) * share;
                for k in 0..3 {
                    sum[k] += f32::from(p[k]) * a;
                }
                sum[3] += a;
            }
        }
        for cells in &across {
            let mut sum = [0f32; 4];
            for &(x, share) in cells {
                (0..4).for_each(|k| sum[k] += line[x][k] * share);
            }
            let by = if sum[3] > 0.0 { 1.0 / sum[3] } else { 0.0 };
            rgba.extend([0, 1, 2].map(|k| (sum[k] * by).round().min(255.0) as u8));
            rgba.push(sum[3].round().min(255.0) as u8);
        }
    }
    Pixels { size, rgba }
}
