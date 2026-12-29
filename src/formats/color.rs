//! Colours as other programs write them.

/// A colour and how much of it shows, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub rgb: u32,
    pub alpha: f64,
}

/// Reads `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()` and the
/// names people type most. `transparent` is a colour that does not show.
pub fn read(words: &str) -> Option<Tint> {
    let words = words.trim().to_ascii_lowercase();
    if let Some(hex) = words.strip_prefix('#') {
        let digits: Vec<u32> = hex.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
        let bytes: Vec<u32> = match digits.len() {
            3 | 4 => digits.iter().map(|d| d * 17).collect(),
            6 | 8 => digits.chunks(2).map(|d| d[0] * 16 + d[1]).collect(),
            _ => return None,
        };
        return Some(Tint {
            rgb: bytes[0] << 16 | bytes[1] << 8 | bytes[2],
            alpha: bytes.get(3).map_or(1.0, |a| f64::from(*a) / 255.0),
        });
    }
    if let Some((kind, rest)) = words.split_once('(') {
        let parts: Vec<&str> = rest
            .trim_end_matches(')')
            .split([',', ' ', '/'])
            .filter(|part| !part.is_empty())
            .collect();
        let number = |i: usize, whole: f64| -> Option<f64> {
            let part = *parts.get(i)?;
            let value: f64 = match part.strip_suffix('%') {
                Some(share) => share.parse::<f64>().ok()? / 100.0 * whole,
                None => part.trim_end_matches("deg").parse().ok()?,
            };
            value.is_finite().then_some(value)
        };
        let alpha = number(3, 1.0).unwrap_or(1.0).clamp(0.0, 1.0);
        let rgb = match kind {
            "rgb" | "rgba" => [number(0, 255.0)?, number(1, 255.0)?, number(2, 255.0)?],
            "hsl" | "hsla" => {
                let (h, s, l) = (number(0, 360.0)?, number(1, 1.0)?, number(2, 1.0)?);
                let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
                [0.0, 8.0, 4.0].map(|n| {
                    let k = (n + h / 30.0).rem_euclid(12.0);
                    let a = s * l.min(1.0 - l);
                    255.0 * (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
                })
            }
            _ => return None,
        };
        let [r, g, b] = rgb.map(|v| v.round().clamp(0.0, 255.0) as u32);
        return Some(Tint {
            rgb: r << 16 | g << 8 | b,
            alpha,
        });
    }
    let rgb = match &*words {
        "transparent" | "none" | "" => {
            return Some(Tint { rgb: 0, alpha: 0.0 });
        }
        "black" => 0,
        "white" => 0xff_ffff,
        "red" => 0xff_0000,
        "green" => 0x00_8000,
        "lime" => 0x00_ff00,
        "blue" => 0x00_00ff,
        "yellow" => 0xff_ff00,
        "orange" => 0xff_a500,
        "purple" => 0x80_0080,
        "pink" => 0xff_c0cb,
        "brown" => 0xa5_2a2a,
        "gray" | "grey" => 0x80_8080,
        "silver" => 0xc0_c0c0,
        "cyan" | "aqua" => 0x00_ffff,
        "magenta" | "fuchsia" => 0xff_00ff,
        "teal" => 0x00_8080,
        "navy" => 0x00_0080,
        "maroon" => 0x80_0000,
        "olive" => 0x80_8000,
        _ => return None,
    };
    Some(Tint { rgb, alpha: 1.0 })
}

/// `#rrggbb`, with two more digits if it does not show in full.
pub fn write(rgb: u32, alpha: f64) -> String {
    if alpha >= 0.998 {
        format!("#{rgb:06x}")
    } else {
        format!("#{rgb:06x}{:02x}", (alpha.max(0.0) * 255.0).round() as u8)
    }
}

/// Halfway between two colours.
pub fn between(a: u32, b: u32) -> u32 {
    [16, 8, 0]
        .into_iter()
        .map(|by| (((a >> by & 255) + (b >> by & 255)) / 2) << by)
        .sum()
}

/// How different two colours look, for finding the closest of a few.
pub fn apart(a: u32, b: u32) -> f32 {
    let [a, b] = [a, b].map(|rgb| rune::Color::srgb(rgb).to_oklab());
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_in_every_way_they_are_written() {
        let tint = |rgb, alpha| Some(Tint { rgb, alpha });
        assert_eq!(read("#1e1e1e"), tint(0x1e1e1e, 1.0));
        assert_eq!(read("#ffff"), tint(0xffffff, 1.0));
        assert_eq!(read(" #F00 "), tint(0xff0000, 1.0));
        assert_eq!(read("#00ff0000"), tint(0x00ff00, 0.0));
        assert_eq!(read("rgba(255, 128, 0, 0.5)"), tint(0xff8000, 0.5));
        assert_eq!(read("hsl(120, 100%, 50%)"), tint(0x00ff00, 1.0));
        assert_eq!(read("transparent"), tint(0, 0.0));
        for wrong in ["#12", "#ggg", "rgb(1)", "hsl(nan,0,0)", "what"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        assert_eq!(read(&write(0x123456, 0.4)), tint(0x123456, 0.4));
    }
}
