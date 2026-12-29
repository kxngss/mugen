//! Colours, fills and lines of a presentation: they name each other through the theme, and change
//! what they name by shares of its light and its saturation.

use super::super::color;
use super::pack::{Node, Part};
use std::collections::HashMap;

/// Pixels of a page in one of PowerPoint's units, which are 914400 to the inch.
pub const UNIT: f64 = 1.0 / 9525.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub rgb: u32,
    pub alpha: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    None,
    Solid(Ink),
    /// Its first and last colour, its angle in degrees, whether it goes out from the middle, and
    /// whether there were more colours between.
    Ramp([Ink; 2], f64, bool, bool),
    /// The name of a pattern, and what it is drawn in and on.
    Pattern(String, [Ink; 2]),
    /// The relation that leads to a picture.
    Picture(String),
    /// Whatever the group around it has.
    Group,
}

/// The colours a part of the presentation has, and what they are called there.
pub struct Palette<'a> {
    pub theme: &'a Part,
    /// What stands for the names of text and background.
    pub names: HashMap<&'a str, &'a str>,
}

fn channels(rgb: u32) -> [f64; 3] {
    [16, 8, 0].map(|by| f64::from(rgb >> by & 0xff) / 255.0)
}

fn packed(channels: [f64; 3]) -> u32 {
    let [r, g, b] = channels.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u32);
    r << 16 | g << 8 | b
}

fn linear(v: f64) -> f64 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn curved(v: f64) -> f64 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Hue in turns, saturation and lightness.
fn split([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (by, light) = (high - low, (high + low) / 2.0);
    if by < 1e-9 {
        return [0.0, 0.0, light];
    }
    let hue = if high == r {
        (g - b) / by
    } else if high == g {
        (b - r) / by + 2.0
    } else {
        (r - g) / by + 4.0
    };
    let full = by / (1.0 - (2.0 * light - 1.0).abs()).max(1e-9);
    [(hue / 6.0).rem_euclid(1.0), full.min(1.0), light]
}

fn joined([hue, full, light]: [f64; 3]) -> [f64; 3] {
    let (full, light) = (full.clamp(0.0, 1.0), light.clamp(0.0, 1.0));
    [0.0, 8.0, 4.0].map(|n: f64| {
        let k = (n + hue.rem_euclid(1.0) * 12.0) % 12.0;
        light - full * light.min(1.0 - light) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

impl<'a> Palette<'a> {
    /// `map` is where the names are given: that of a slide, or of what lies under it.
    pub fn new(theme: &'a Part, map: Option<&'a Node>) -> Self {
        const NAMES: [&str; 12] = [
            "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5",
            "accent6", "hlink", "folHlink",
        ];
        let names = NAMES
            .into_iter()
            .filter_map(|name| Some((name, map?.get(name)?)));
        Self {
            theme,
            names: names.collect(),
        }
    }

    pub fn format(&self) -> Option<&'a Node> {
        self.theme.root.down(&["themeElements", "fmtScheme"])
    }

    fn named(&self, name: &str) -> Option<u32> {
        let usual = match name {
            "bg1" => "lt1",
            "tx1" => "dk1",
            "bg2" => "lt2",
            "tx2" => "dk2",
            name => name,
        };
        let name = self.names.get(name).copied().unwrap_or(usual);
        let scheme = self.theme.root.down(&["themeElements", "clrScheme"])?;
        Some(self.one(scheme.child(name)?.kids.first()?, None)?.rgb)
    }

    /// The colour with a name of the theme's.
    pub fn scheme(&self, name: &str) -> Option<Ink> {
        self.named(name).map(|rgb| Ink { rgb, alpha: 1.0 })
    }

    /// The colour in an element, and what a colour the theme leaves open stands for.
    pub fn color(&self, holder: &Node, open: Option<Ink>) -> Option<Ink> {
        holder.kids.iter().find_map(|kid| self.one(kid, open))
    }

    fn one(&self, node: &Node, open: Option<Ink>) -> Option<Ink> {
        let hex = |words: &str| u32::from_str_radix(words, 16).ok().filter(|v| *v <= 0xff_ffff);
        let mut alpha = 1.0;
        let rgb = match node.name.as_str() {
            "srgbClr" => hex(node.get("val")?)?,
            "sysClr" => match node.get("lastClr").and_then(hex) {
                Some(rgb) => rgb,
                None if node.get("val")?.starts_with("window") && node.get("val") != Some("windowText") => 0xff_ffff,
                None => 0,
            },
            "schemeClr" => match node.get("val")? {
                "phClr" => {
                    let open = open?;
                    alpha = open.alpha;
                    open.rgb
                }
                name => self.named(name)?,
            },
            "scrgbClr" => packed([node.share("r")?, node.share("g")?, node.share("b")?].map(curved)),
            "hslClr" => packed(joined([
                node.number("hue")? / 21_600_000.0,
                node.share("sat")?,
                node.share("lum")?,
            ])),
            "prstClr" => {
                let name = node.get("val")?;
                let long = [("dk", "dark"), ("lt", "light"), ("med", "medium")];
                let long = long.iter().find_map(|(short, long)| {
                    let rest = name.strip_prefix(short)?;
                    rest.starts_with(char::is_uppercase).then(|| format!("{long}{rest}"))
                });
                color::read(long.as_deref().unwrap_or(name))?.rgb
            }
            _ => return None,
        };
        let mut now = channels(rgb);
        for change in &node.kids {
            let by = change.share("val").unwrap_or(1.0);
            let [hue, full, light] = split(now);
            now = match change.name.as_str() {
                "alpha" => {
                    alpha = by;
                    now
                }
                "alphaMod" => {
                    alpha *= by;
                    now
                }
                "lumMod" => joined([hue, full, light * by]),
                "lumOff" => joined([hue, full, light + by]),
                "lum" => joined([hue, full, by]),
                "satMod" => joined([hue, full * by, light]),
                "satOff" => joined([hue, full + by, light]),
                "sat" => joined([hue, by, light]),
                "hueOff" => {
                    joined([hue + change.number("val").unwrap_or(0.0) / 21_600_000.0, full, light])
                }
                "hueMod" => joined([hue * by, full, light]),
                "tint" => now.map(|v| curved(1.0 - (1.0 - linear(v)) * by)),
                "shade" => now.map(|v| curved(linear(v) * by)),
                "inv" => now.map(|v| 1.0 - v),
                "comp" => joined([hue + 0.5, full, light]),
                "gray" | "grayscl" => [0.299 * now[0] + 0.587 * now[1] + 0.114 * now[2]; 3],
                _ => now,
            };
            now = now.map(|v| v.clamp(0.0, 1.0));
        }
        Some(Ink {
            rgb: packed(now),
            alpha: alpha.clamp(0.0, 1.0),
        })
    }

    /// The fill that is given in an element, if one is.
    pub fn paint(&self, holder: &Node, open: Option<Ink>) -> Option<Paint> {
        holder.kids.iter().find_map(|kid| self.fill(kid, open))
    }

    fn fill(&self, node: &Node, open: Option<Ink>) -> Option<Paint> {
        Some(match node.name.as_str() {
            "noFill" => Paint::None,
            "grpFill" => Paint::Group,
            "solidFill" => Paint::Solid(self.color(node, open)?),
            "gradFill" => {
                let mut stops: Vec<(f64, Ink)> = (node.child("gsLst")?.all("gs"))
                    .filter_map(|stop| Some((stop.share("pos")?, self.color(stop, open)?)))
                    .collect();
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (first, last) = (stops.first()?.1, stops.last()?.1);
                let angle = node.child("lin").and_then(|lin| lin.number("ang"));
                let round = node.child("path").is_some();
                let more = stops.len() > 2;
                Paint::Ramp([first, last], angle.unwrap_or(0.0) / 60_000.0, round, more)
            }
            "pattFill" => {
                let side = |name| node.child(name).and_then(|one| self.color(one, open));
                let usual = |rgb| Ink { rgb, alpha: 1.0 };
                Paint::Pattern(
                    node.get("prst").unwrap_or_default().to_owned(),
                    [
                        side("fgClr").unwrap_or(usual(0)),
                        side("bgClr").unwrap_or(usual(0xff_ffff)),
                    ],
                )
            }
            "blipFill" => Paint::Picture(node.child("blip")?.get("r:embed")?.to_owned()),
            _ => return None,
        })
    }

    /// The fill a shape takes from the theme by its number there, in the colour it gives.
    pub fn from_theme(&self, reference: &Node) -> Option<Paint> {
        let at = reference.number("idx")? as usize;
        let (list, at) = match at {
            0 | 1000 => return Some(Paint::None),
            1..1000 => ("fillStyleLst", at - 1),
            _ => ("bgFillStyleLst", at - 1001),
        };
        let fill = self.format()?.child(list)?.kids.get(at)?;
        self.fill(fill, self.color(reference, None))
    }
}
