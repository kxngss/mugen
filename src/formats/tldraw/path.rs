//! Points of a drawn line, packed as base64. The first is three 32-bit floats, each later one the
//! step from the one before as 16-bit floats. Without pressure there are two numbers instead of
//! three. Files from before that have every point as 16-bit floats, or as plain JSON.

use crate::formats::json_values::{finite, num};
use rune::rune_json::Value;

/// Where a point is, and how hard the pen pressed there.
pub type Dot = [f64; 3];

pub fn half(bits: u16) -> f64 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (power, rest) = (i32::from(bits >> 10 & 31), f64::from(bits & 1023));
    sign * match power {
        0 => rest * 2f64.powi(-24),
        31 => f64::NAN,
        _ => (1.0 + rest / 1024.0) * 2f64.powi(power - 15),
    }
}

/// The nearest 16-bit float.
pub fn to_half(v: f64) -> u16 {
    let sign = if v.is_sign_negative() { 1 << 15 } else { 0 };
    let v = v.abs().min(65504.0);
    if v < 2f64.powi(-14) {
        return sign | (v * 2f64.powi(24)).round() as u16;
    }
    let power = v.log2().floor() as i32;
    let rest = ((v / 2f64.powi(power) - 1.0) * 1024.0).round() as u16;
    // Rounding up may carry into the power, which is what it should do.
    sign | (((power + 15) as u16) << 10) + rest
}

/// The points of one segment, whichever way it holds them. None if they make no sense.
pub fn read(segment: &Value) -> Option<Vec<Dot>> {
    if let Some(path) = segment.get("path") {
        let flat = num(segment, "dim", 3.0) == 2.0;
        return packed(&decoded(path)?, flat);
    }
    let points = segment.get("points")?;
    if let Some(points) = points.as_array() {
        let dot = |p: &Value| Some([finite(p.get("x")?)?, finite(p.get("y")?)?, num(p, "z", 0.5)]);
        return points.iter().map(dot).collect();
    }
    let bytes = decoded(points)?;
    let dots = bytes.chunks_exact(6).map(|dot| {
        let v = [0, 2, 4].map(|i| half(u16::from_le_bytes([dot[i], dot[i + 1]])));
        v.iter().all(|v| v.is_finite()).then_some(v)
    });
    dots.collect()
}

fn decoded(value: &Value) -> Option<Vec<u8>> {
    let clean = value.as_str()?.trim_end_matches('=');
    rune_base64::STANDARD_NO_PAD.decode(clean).ok()
}

fn packed(bytes: &[u8], flat: bool) -> Option<Vec<Dot>> {
    let count = if flat { 2 } else { 3 };
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let (first, rest) = bytes.split_at_checked(4 * count)?;
    let mut now = [0.0, 0.0, 0.5];
    for (v, four) in now.iter_mut().zip(first.chunks_exact(4)) {
        *v = f64::from(f32::from_le_bytes(four.try_into().ok()?));
    }
    let mut dots = vec![now];
    for step in rest.chunks_exact(2 * count) {
        for (v, two) in now.iter_mut().zip(step.chunks_exact(2)) {
            *v += half(u16::from_le_bytes([two[0], two[1]]));
        }
        dots.push(now);
    }
    let sane = |dot: &Dot| dot.iter().all(|v| v.is_finite() && v.abs() < 1e8);
    dots.iter().all(sane).then_some(dots)
}

/// Packs points with their pressure.
pub fn write(dots: &[Dot]) -> String {
    let mut bytes = Vec::with_capacity(dots.len() * 6 + 6);
    let mut now = [0.0; 3];
    for (i, dot) in dots.iter().enumerate() {
        for k in 0..3 {
            if i == 0 {
                now[k] = f64::from(dot[k] as f32);
                bytes.extend((dot[k] as f32).to_le_bytes());
            } else {
                // From where the reader will be, so rounding never adds up.
                let step = to_half(dot[k] - now[k]);
                now[k] += half(step);
                bytes.extend(step.to_le_bytes());
            }
        }
    }
    rune_base64::STANDARD.encode(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::rune_json::json;

    #[test]
    fn small_floats_go_there_and_back() {
        for bits in (0..0x7c00).chain(0x8000..0xfc00) {
            assert_eq!(to_half(half(bits)), bits);
        }
        assert_eq!(
            [half(0x3c00), half(0xc000), half(0x3555)],
            [1.0, -2.0, 0.333_251_953_125]
        );
        assert!(half(0x7c00).is_nan());
    }

    #[test]
    fn points_are_read_in_every_way_they_were_ever_written() {
        let dots: Vec<Dot> = (0..200)
            .map(|i| [f64::from(i) * 3.3, 1000.0 - f64::from(i * i) * 0.01, 0.25])
            .collect();
        let near = |read: Vec<Dot>, by: f64| {
            assert_eq!(read.len(), dots.len());
            for (a, b) in read.iter().flatten().zip(dots.iter().flatten()) {
                assert!((a - b).abs() < by, "{a} {b}");
            }
        };
        near(read(&json!({ "path": write(&dots) })).unwrap(), 0.01);
        let plain: Vec<Value> = dots
            .iter()
            .map(|d| json!({ "x": d[0], "y": d[1], "z": d[2] }))
            .collect();
        near(read(&json!({ "points": plain })).unwrap(), 1e-9);
        let halves: Vec<u8> = dots
            .iter()
            .flatten()
            .flat_map(|v| to_half(*v).to_le_bytes())
            .collect();
        let halves = rune_base64::STANDARD.encode(&halves);
        near(read(&json!({ "points": halves })).unwrap(), 0.6);
        // Two numbers a point: 1, 2 and then a step of 1, -2.
        let mut flat: Vec<u8> = [1f32, 2.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        flat.extend([0x3c00u16, 0xc000].iter().flat_map(|v| v.to_le_bytes()));
        let flat = rune_base64::STANDARD.encode(&flat);
        assert_eq!(
            read(&json!({ "path": flat, "dim": 2 })).unwrap(),
            [[1.0, 2.0, 0.5], [2.0, 0.0, 0.5]]
        );
        assert_eq!(read(&json!({ "path": "AAA" })), None);
        assert_eq!(read(&json!({ "path": "%" })), None);
    }
}
