//! The film Mugen opens with, and backwards the one it closes with: liquid metal pours itself into
//! the sign, bristles with spikes, and is pressed flat into the window. The metal is worked out per
//! pixel, in `chrome.wgsl`; here is when what happens, and where the metal runs.

use super::smooth;
use crate::interface::mugen_sign;
use std::f32::consts::{PI, TAU};

type Point = [f32; 2];

/// From when to when each thing happens, in seconds of the film. To shorten it, shorten these.
const POUR: Point = [0.0, 0.95];
/// The first drop swells out of nothing, and the drop that runs ahead of the stream melts into it.
const DROP: Point = [0.0, 0.08];
const MELT: Point = [0.8, 1.0];
/// The sign turns to face the eye.
const TURN: Point = [0.0, 1.6];
const SPIKES: Point = [0.95, 1.95];
const PRESS: Point = [1.75, 2.65];
/// The window shows in the flat metal, and then there is nothing but the window.
const SHINE: Point = [2.35, 2.95];
const LAST: Point = [2.85, SECONDS];
/// How long all of it is.
pub const SECONDS: f32 = 3.2;
/// How much sooner the metal is pressed when it opens: along with the first spikes. Closing takes
/// its time.
pub const SOONER: f32 = PRESS[0] - SPIKES[0];
/// How long opening is.
pub const OPENS: f32 = SECONDS - SOONER;
/// The sign stands whole here, and waits for the picture of the window if that is late.
pub const HOLD: f32 = POUR[1];
/// The moment the opening sound is to be heard from.
pub const SOUND: f32 = POUR[0];
/// How many times faster it goes backwards.
pub const BACK: f32 = 1.5;
const _: () = assert!(HOLD <= SHINE[0] && SHINE[1] <= SECONDS && PRESS[1] <= SECONDS);

/// How many points the metal runs through.
const COUNT: usize = 34;
/// Half the window's width, in the lengths of the sign.
const HALF: f32 = 800.0;
/// How thick the stream is and how much thicker its drop, against half the window's width.
const THICK: f32 = 0.062;
const FAT: f32 = 0.04;

/// How many numbers the shader reads.
pub const LOOK: usize = 16 + COUNT * 4;

/// A moment of the film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Seconds into the film.
    pub film: f32,
    /// Seconds the metal has been swaying. It goes on while the film waits.
    pub sway: f32,
    /// How many seconds sooner than written above it is pressed into the window.
    pub sooner: f32,
}

/// Where the film is shown.
pub struct Place {
    /// The window on the layer, and the layer, in points.
    pub window: [f32; 4],
    pub layer: Point,
    /// Pixels in a point.
    pub scale: f32,
    pub alpha: f32,
    /// Whether the window casts a shadow, and whether there is a picture of the desktop.
    pub shadow: bool,
    pub desk: bool,
}

/// How far `t` is on its way from one moment to the other, from 0 to 1.
fn part(t: f32, [from, to]: Point) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

fn in_out(k: f32) -> f32 {
    if k < 0.5 {
        4.0 * k * k * k
    } else {
        1.0 - (2.0 - 2.0 * k).powi(3) / 2.0
    }
}

fn turned([a, b]: Point, by: f32) -> Point {
    let (sin, cos) = by.sin_cos();
    [a * cos + b * sin, b * cos - a * sin]
}

fn eased(t: f32, [from, to]: Point) -> f32 {
    smooth(from, to, t)
}

/// What `chrome.wgsl` reads.
pub fn look(now: Moment, place: &Place) -> [f32; LOOK] {
    let Moment { film: t, sway, sooner } = now;
    let late = t + sooner;
    let pour = in_out(part(t, POUR)) * 1.12;
    let press = in_out(part(late, PRESS));
    let loose = 1.0 - press;
    let turn = 0.9 * (1.0 - part(t, TURN)).powi(3) + 0.16 * (sway * 2.2).sin() * loose;
    let tilt = 0.35 * (sway * 1.7).sin() * loose;
    let fat = FAT * (1.0 - part(t, MELT));
    let [x, y, w, h] = place.window;
    let flag = |on: bool| f32::from(u8::from(on));
    let mut look = [0.0; LOOK];
    look[..16].copy_from_slice(&[
        x + w / 2.0,
        y + h / 2.0,
        w / 2.0,
        h / 2.0,
        place.layer[0],
        place.layer[1],
        place.scale,
        place.alpha,
        sway,
        (PI * part(t, SPIKES)).sin().powi(2),
        press,
        eased(late, SHINE),
        eased(late, LAST),
        flag(place.shadow),
        flag(place.desk),
        // Whether the target takes linear light, which only `gpu.rs` knows.
        0.0,
    ]);
    for (i, at) in look[16..].chunks_exact_mut(4).enumerate() {
        let k = i as f32 / (COUNT - 1) as f32;
        let [x, y] = mugen_sign::along(k).map(|v| v / HALF);
        let [x, z] = turned([x, 0.11 * ((k - 0.1) * TAU).sin()], turn);
        let [z, y] = turned([z, y], tilt);
        // A fat drop runs ahead of the stream.
        let born = eased(pour - k, [0.0, 0.12]);
        let head = (-((pour - k - 0.03) / 0.05).powi(2)).exp();
        let wave = 1.0 + 0.12 * (sway * 8.0 + k * 14.0).sin() * loose;
        let thick = (THICK * born + fat * head) * wave * eased(t, DROP);
        at.copy_from_slice(&[x, y, z, thick]);
    }
    look
}

pub fn shader() -> String {
    format!(
        "const COUNT: i32 = {COUNT};\n{}",
        include_str!("chrome.wgsl")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place {
        window: [360.0, 140.0, 1200.0, 800.0],
        layer: [1920.0, 1080.0],
        scale: 1.0,
        alpha: 1.0,
        shadow: true,
        desk: true,
    };

    fn at(film: f32) -> [f32; LOOK] {
        shown(film, 0.0)
    }

    fn shown(film: f32, sooner: f32) -> [f32; LOOK] {
        let now = Moment { film, sway: film, sooner };
        let look = look(now, &PLACE);
        assert!(look.iter().all(|v| v.is_finite()));
        look
    }

    fn thick(look: &[f32; LOOK]) -> impl Iterator<Item = f32> {
        look[16..].iter().skip(3).step_by(4).copied()
    }

    #[test]
    fn it_begins_as_nothing_and_ends_as_the_window_alone() {
        let first = at(0.0);
        assert!(thick(&first).all(|v| v == 0.0));
        assert_eq!(first[9..13], [0.0; 4]);
        let last = at(SECONDS);
        assert_eq!((last[10], last[11], last[12]), (1.0, 1.0, 1.0));
        assert!(last[9].abs() < 1e-6, "no spike is left");
    }

    #[test]
    fn the_sign_is_whole_where_it_waits_and_shows_no_window_yet() {
        let look = at(HOLD);
        assert!(thick(&look).all(|v| v > 0.04));
        assert_eq!((look[10], look[11], look[12]), (0.0, 0.0, 0.0));
    }

    #[test]
    fn opening_expands_with_the_first_spikes_and_still_ends_as_the_window() {
        assert_eq!(shown(HOLD, SOONER)[10], 0.0, "it can wait before that");
        let spiky = shown((SPIKES[0] + SPIKES[1]) / 2.0, SOONER);
        assert!(spiky[9] > 0.99 && spiky[10] > 0.4);
        let last = shown(OPENS, SOONER);
        assert_eq!((last[10], last[11], last[12]), (1.0, 1.0, 1.0));
        assert!(last[9].abs() < 1e-6, "no spike is left");
    }

    #[test]
    fn nothing_jumps() {
        let frame = 1.0 / 240.0;
        for step in 0..(SECONDS / frame) as usize {
            let (a, b) = (at(step as f32 * frame), at((step + 1) as f32 * frame));
            // Its clock runs on.
            for i in (9..LOOK).filter(|i| *i != 15) {
                assert!((a[i] - b[i]).abs() < 0.05, "{i} at frame {step}");
            }
        }
    }
}
