//! The ways a PDF writes colours down, as the red, green and blue a screen has.

use super::file::Book;
use super::function::Function;
use super::syntax::Obj;
use crate::formats::scene::Tone;
use std::rc::Rc;

const DEEP: usize = 6;

#[derive(Clone)]
pub enum Space {
    Grey,
    Rgb,
    Cmyk,
    /// The white it is measured from, and how far its colours go.
    Lab([f64; 3], [f64; 4]),
    /// Colours by number.
    List(Rc<Space>, Rc<[u8]>),
    /// Inks by name, and what stands in for them.
    Inks(usize, Rc<Space>, Rc<Function>),
    /// A pattern, and the space of its colour if it has none itself.
    Pattern(Option<Rc<Space>>),
}

impl Space {
    /// `own` is where the page keeps its spaces by name.
    pub fn read(book: &Book, object: &Obj, own: &Obj) -> Option<Self> {
        Self::deep(book, object, own, 0)
    }

    fn deep(book: &Book, object: &Obj, own: &Obj, depth: usize) -> Option<Self> {
        if depth > DEEP {
            return None;
        }
        let object = book.resolved(object);
        if let Some(name) = object.name() {
            return match name {
                "DeviceGray" | "G" | "CalGray" => Some(Self::Grey),
                "DeviceRGB" | "RGB" | "CalRGB" => Some(Self::Rgb),
                "DeviceCMYK" | "CMYK" => Some(Self::Cmyk),
                "Pattern" => Some(Self::Pattern(None)),
                name => {
                    let named = book.dict(own)?.raw(name).clone();
                    (!named.is_null()).then(|| Self::deep(book, &named, &Obj::Null, depth + 1))?
                }
            };
        }
        let Obj::List(all) = &object else {
            return None;
        };
        let part = |i: usize| all.get(i).cloned().unwrap_or_default();
        let inner = |object: &Obj| Self::deep(book, object, own, depth + 1);
        match book.resolved(&part(0)).name()? {
            "Indexed" | "I" => {
                let table: Rc<[u8]> = match book.resolved(&part(3)) {
                    Obj::Str(bytes) => bytes,
                    Obj::Stream(stream) => book.unpacked(&stream).bytes,
                    _ => return None,
                };
                Some(Self::List(Rc::new(inner(&part(1))?), table))
            }
            "ICCBased" => {
                let about = book.dict(&part(1))?;
                let other = about.raw("Alternate");
                match book.get(&about, "N").num()? as i64 {
                    1 => Some(Self::Grey),
                    3 => match inner(other) {
                        Some(lab @ Self::Lab(..)) => Some(lab),
                        _ => Some(Self::Rgb),
                    },
                    4 => Some(Self::Cmyk),
                    _ => inner(other),
                }
            }
            "Lab" => {
                let about = book.dict(&part(1))?;
                let white = book.exactly(about.raw("WhitePoint"));
                let range = book.exactly(about.raw("Range"));
                Some(Self::Lab(
                    white.unwrap_or([0.9505, 1.0, 1.089]),
                    range.unwrap_or([-100.0, 100.0, -100.0, 100.0]),
                ))
            }
            "Separation" => Some(Self::Inks(
                1,
                Rc::new(inner(&part(2))?),
                Rc::new(Function::read(book, &part(3))?),
            )),
            "DeviceN" => Some(Self::Inks(
                book.list(&part(1)).len().clamp(1, 32),
                Rc::new(inner(&part(2))?),
                Rc::new(Function::read(book, &part(3))?),
            )),
            "Pattern" => Some(Self::Pattern(inner(&part(1)).map(Rc::new))),
            _ => inner(&part(0)),
        }
    }

    /// How many numbers a colour has.
    pub fn parts(&self) -> usize {
        match self {
            Self::Grey | Self::List(..) => 1,
            Self::Rgb | Self::Lab(..) => 3,
            Self::Cmyk => 4,
            Self::Inks(count, ..) => *count,
            Self::Pattern(under) => under.as_ref().map_or(0, |space| space.parts()),
        }
    }

    /// The colour there is before one is chosen.
    pub fn first(&self) -> Vec<f64> {
        match self {
            Self::Cmyk => vec![0.0, 0.0, 0.0, 1.0],
            Self::Inks(count, ..) => vec![1.0; *count],
            _ => vec![0.0; self.parts()],
        }
    }

    /// What the numbers in a picture span if it does not say.
    pub fn range(&self, bits: usize) -> Vec<[f64; 2]> {
        match self {
            Self::List(..) => vec![[0.0, ((1u32 << bits) - 1).into()]],
            Self::Lab(_, r) => vec![[0.0, 100.0], [r[0], r[1]], [r[2], r[3]]],
            _ => vec![[0.0, 1.0]; self.parts()],
        }
    }

    pub fn rgb(&self, v: &[f64]) -> [f64; 3] {
        let v = |i: usize| v.get(i).copied().unwrap_or(0.0);
        let part = |i: usize| v(i).clamp(0.0, 1.0);
        match self {
            Self::Grey => [part(0); 3],
            Self::Rgb => [part(0), part(1), part(2)],
            Self::Cmyk => cmyk([part(0), part(1), part(2), part(3)]),
            Self::Lab(white, _) => {
                let l = (v(0) + 16.0) / 116.0;
                let back = |t: f64| {
                    if t > 6.0 / 29.0 {
                        t * t * t
                    } else {
                        108.0 / 841.0 * (t - 4.0 / 29.0)
                    }
                };
                // Measured from its own white, which becomes the white of the screen.
                let _ = white;
                let x = back(l + v(1) / 500.0) * 0.9505;
                let y = back(l);
                let z = back(l - v(2) / 200.0) * 1.089;
                let light = [
                    3.2406 * x - 1.5372 * y - 0.4986 * z,
                    -0.9689 * x + 1.8758 * y + 0.0415 * z,
                    0.0557 * x - 0.2040 * y + 1.0570 * z,
                ];
                light.map(|c| {
                    let c = c.clamp(0.0, 1.0);
                    if c <= 0.003_130_8 {
                        c * 12.92
                    } else {
                        1.055 * c.powf(1.0 / 2.4) - 0.055
                    }
                })
            }
            Self::List(base, table) => {
                let wide = base.parts();
                let at = v(0).max(0.0) as usize * wide;
                let bytes = table.get(at..at + wide).unwrap_or_default();
                let range = base.range(8);
                let own = bytes.iter().zip(range);
                let own = own.map(|(b, [a, z])| a + f64::from(*b) / 255.0 * (z - a));
                base.rgb(&own.collect::<Vec<_>>())
            }
            Self::Inks(count, base, by) => {
                let given: Vec<f64> = (0..*count).map(part).collect();
                base.rgb(&by.at(&given))
            }
            Self::Pattern(under) => under.as_ref().map_or([0.0; 3], |space| {
                space.rgb(&(0..space.parts()).map(v).collect::<Vec<_>>())
            }),
        }
    }

    pub fn tone(&self, v: &[f64], alpha: f64) -> Tone {
        Tone {
            rgb: packed(self.rgb(v)),
            alpha,
        }
    }
}

pub fn packed(rgb: [f64; 3]) -> u32 {
    let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    u32::from_be_bytes([0, r, g, b])
}

/// Printed ink as it looks on paper: mixed from how each full overprint of the four inks looks.
pub fn cmyk([c, m, y, k]: [f64; 4]) -> [f64; 3] {
    const PRINTED: [[f64; 3]; 16] = [
        [255.0, 255.0, 255.0],
        [0.0, 174.0, 239.0],
        [236.0, 0.0, 140.0],
        [46.0, 49.0, 146.0],
        [255.0, 242.0, 0.0],
        [0.0, 166.0, 81.0],
        [237.0, 28.0, 36.0],
        [54.0, 54.0, 57.0],
        [35.0, 31.0, 32.0],
        [0.0, 20.0, 30.0],
        [30.0, 0.0, 12.0],
        [4.0, 4.0, 16.0],
        [28.0, 26.0, 0.0],
        [0.0, 18.0, 8.0],
        [26.0, 4.0, 4.0],
        [0.0, 0.0, 0.0],
    ];
    let mut out = [0.0; 3];
    for (i, printed) in PRINTED.iter().enumerate() {
        let share = [c, m, y, k].iter().enumerate().fold(1.0, |share, (n, v)| {
            share * if i >> n & 1 == 1 { *v } else { 1.0 - v }
        });
        for (sum, part) in out.iter_mut().zip(printed) {
            *sum += share * part / 255.0;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_what_they_look_like() {
        assert_eq!(packed(Space::Cmyk.rgb(&[0.0; 4])), 0xFF_FFFF);
        assert_eq!(packed(Space::Cmyk.rgb(&[0.0, 0.0, 0.0, 1.0])), 0x23_1F20);
        assert_eq!(packed(Space::Grey.rgb(&[0.5])), 0x80_8080);
        let lab = Space::Lab([0.9505, 1.0, 1.089], [-100.0, 100.0, -100.0, 100.0]);
        assert_eq!(packed(lab.rgb(&[100.0, 0.0, 0.0])), 0xFF_FFFF);
        let red = packed(lab.rgb(&[53.24, 80.09, 67.2])).to_be_bytes();
        assert!(red[1] > 250 && red[2] < 8 && red[3] < 8, "{red:?}");
        let table: Rc<[u8]> = [0, 0, 0, 255, 128, 0][..].into();
        let list = Space::List(Rc::new(Space::Rgb), table);
        assert_eq!(packed(list.rgb(&[1.0])), 0xFF_8000);
    }
}
