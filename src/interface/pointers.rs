//! Pointers of Mugen' own. Each is a drawing in one of many finishes, made at the size and scale
//! it is shown at and handed to the system, so it moves as promptly as the system's own.

mod art;

use crate::app_settings::{self, Set};
use crate::interface::theme::pointer::{FINISHES, MATERIALS};
pub use art::{ALL, Art};
use rune::{Cursor, CursorImage, Pixels};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::LazyLock;
use std::sync::mpsc::{Sender, channel};

/// How a drawing lies in its box, and the spot it points with.
pub enum Pose {
    /// As drawn.
    At([f32; 2]),
    /// Drawn standing on its tip and leant to the right, as a hand holds it. Where the tip goes, and
    /// the spot.
    Tool([f32; 2], [f32; 2]),
    /// Drawn standing on its tip and turned to point up and left. Where the tip goes.
    Point([f32; 2]),
}

const BOX: f32 = 48.0;
/// How far the line around a drawing reaches.
const LINE: f32 = 1.5;
/// The hand that holds what it drags, and the one it is before.
const HANDS: [&str; 2] = ["Open hand", "Closed hand"];

/// A drawing in a finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub art: usize,
    pub finish: usize,
}

/// Drawings start here in what a setting keeps. Below are the system's own pointers.
const FIRST: usize = 1000;

impl Look {
    /// The drawing a setting's value stands for, if it is not one of the system's pointers.
    pub fn of(value: f64) -> Option<Self> {
        if value.fract() != 0.0 || !(FIRST as f64..1e6).contains(&value) {
            return None;
        }
        let value = value as usize;
        let look = Self {
            art: value % FIRST,
            finish: value / FIRST - 1,
        };
        (look.art < ALL.len() && look.finish < FINISHES.len()).then_some(look)
    }

    pub const fn value(self) -> f64 {
        ((self.finish + 1) * FIRST + self.art) as f64
    }

    /// The drawing of that name.
    pub fn named(name: &str, finish: usize) -> Option<Self> {
        let art = ALL.iter().position(|art| art.name == name)?;
        Some(Self { art, finish })
    }

    pub fn art(self) -> &'static Art {
        &ALL[self.art]
    }

    /// Where it points, in shares of its side.
    pub fn spot(self) -> [f32; 2] {
        let (Pose::At(spot) | Pose::Tool(_, spot) | Pose::Point(spot)) = self.art().pose;
        spot.map(|v| v / BOX)
    }

    fn svg(self) -> String {
        let art = self.art();
        let [light, body, deep, line] = FINISHES[self.finish].1;
        let (turn, sheen) = match art.pose {
            Pose::At(_) => (String::new(), "x1='10' y1='4' x2='34' y2='44'"),
            Pose::Tool([x, y], _) => (
                format!("translate({x} {y}) rotate(45)"),
                "x1='-7' y1='0' x2='7' y2='0'",
            ),
            Pose::Point([x, y]) => (
                format!("translate({x} {y}) rotate(135)"),
                "x1='14' y1='0' x2='-14' y2='0'",
            ),
        };
        let paint = |name: &str| match name {
            "g" => "url(#g)".to_owned(),
            "a" => format!("#{light:06x}"),
            "b" => format!("#{body:06x}"),
            "c" => format!("#{deep:06x}"),
            "o" => format!("#{line:06x}"),
            _ => {
                let known = MATERIALS.iter().find(|(key, _)| *key == name);
                format!("#{:06x}", known.map_or(body, |(_, rgb)| *rgb))
            }
        };
        let mut around = String::new();
        let mut inside = String::new();
        for (i, (how, path)) in art.body.iter().chain(art.detail).enumerate() {
            let (how, opacity) = how.split_once('/').unwrap_or((how, "1"));
            let (name, width) = how.split_once('_').unwrap_or((how, ""));
            let (d, color) = (trace(path), paint(name));
            let main = i < art.body.len();
            let wide: f32 = width.parse().unwrap_or(0.0);
            // Rounding a corner is a line of the same paint around it.
            let (fill, wide) = match width {
                "" => (color.as_str(), if main { art.soft } else { 0.0 }),
                _ => ("none", wide),
            };
            let _ = write!(
                inside,
                "<path d='{d}' fill='{fill}' stroke='{color}' stroke-width='{wide}' opacity='{opacity}'/>"
            );
            if main {
                let fill = if width.is_empty() { "#000" } else { "none" };
                let _ = write!(
                    around,
                    "<path d='{d}' fill='{fill}' stroke='#000' stroke-width='{}'/>",
                    wide + 2.0 * LINE
                );
            }
        }
        let around = around.replace("#000", &format!("#{line:06x}"));
        let shade = around.replace(&format!("#{line:06x}"), "#000");
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 48 48' width='48' height='48'>\
             <defs><linearGradient id='g' gradientUnits='userSpaceOnUse' {sheen}>\
             <stop offset='0' stop-color='#{light:06x}'/><stop offset='.45' stop-color='#{body:06x}'/>\
             <stop offset='1' stop-color='#{deep:06x}'/></linearGradient>\
             <filter id='s' x='-20%' y='-20%' width='150%' height='150%'><feGaussianBlur stdDeviation='1.1'/></filter></defs>\
             <g stroke-linejoin='round' stroke-linecap='round'>\
             <g transform='translate(.9 1.7)' opacity='.34' filter='url(#s)'><g transform='{turn}'>{shade}</g></g>\
             <g transform='{turn}'>{around}{inside}</g></g></svg>"
        )
    }

    /// Its pixels, `side` of them each way.
    fn drawn(self, side: u32) -> Vec<u8> {
        rune::image::svg_rgba(self.svg().as_bytes(), side)
            .map(|(_, _, rgba)| rgba)
            .unwrap_or_default()
    }
}

type Drawn = HashMap<(Look, u32), Rc<Vec<u8>>>;

thread_local! {
    /// Pixels to a point of the window.
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// The arrow, the hand over buttons, the open hand, the closed one and what moves an object, as
    /// now worn.
    static WORN: Cell<[Cursor; 5]> = const { Cell::new(PLAIN) };
    static DRAWN: RefCell<Drawn> = RefCell::default();
    static PICTURES: RefCell<HashMap<(Look, u32), Pixels>> = RefCell::default();
}

const PLAIN: [Cursor; 5] = [
    Cursor::Default,
    Cursor::Pointer,
    Cursor::Grab,
    Cursor::Grabbing,
    Cursor::Move,
];

/// Draws pictures one after another off the window's thread. A shelf of them takes longer than a
/// frame may.
static PAINTER: LazyLock<Sender<(Look, u32, Pixels)>> = LazyLock::new(|| {
    let (send, wanted) = channel::<(Look, u32, Pixels)>();
    std::thread::spawn(move || {
        for (look, side, picture) in wanted {
            picture.set(side, side, look.drawn(side));
        }
    });
    send
});

/// A drawing `side` points large. It is empty until it has been drawn.
pub fn picture(look: Look, side: f32) -> Pixels {
    let side = (side * SCALE.get()).round().max(1.0) as u32;
    PICTURES.with_borrow_mut(|all| {
        let made = || {
            let picture = Pixels::new();
            // The painter only goes away with the app.
            let _ = PAINTER.send((look, side, picture.clone()));
            picture
        };
        all.entry((look, side)).or_insert_with(made).clone()
    })
}

/// Pixels to a point of the window.
pub fn scale() -> f32 {
    SCALE.get()
}

/// Lets go of the pictures once nothing shows them.
pub fn forget() {
    PICTURES.with_borrow_mut(HashMap::clear);
}

/// The pointer that looks like that, at the size the user chose.
pub fn cursor(look: Look) -> Option<Cursor> {
    let scale = SCALE.get();
    let size = app_settings::get(Set::CursorSize) as f32;
    let side = (size * scale).round().clamp(1.0, 256.0) as u32;
    let rgba = DRAWN.with_borrow_mut(|all| {
        // Dragging the size leaves many behind.
        if all.len() > 40 {
            all.clear();
        }
        let drawn = || Rc::new(look.drawn(side));
        all.entry((look, side)).or_insert_with(drawn).clone()
    });
    let hot = look.spot().map(|v| (v * side as f32) as u32);
    CursorImage::rgba(side, side, &rgba, hot, scale).map(Cursor::Image)
}

/// The pointer picked in `set`: a drawing, or one of the system's, which are `plain`.
pub fn picked(set: Set, plain: &[Cursor]) -> Cursor {
    let value = app_settings::get(set);
    let system = || plain.get(value as usize).copied().unwrap_or_default();
    Look::of(value).and_then(cursor).unwrap_or_else(system)
}

/// The drawing a pointer that is worn now is of.
pub fn drawn(worn: Cursor) -> Option<Look> {
    let roles = app_settings::ENTRIES.iter();
    let roles = roles.filter(|entry| matches!(entry.kind, app_settings::Kind::Pointer(_)));
    let looks = roles.filter_map(|entry| Look::of(app_settings::get(entry.set)));
    looks
        .flat_map(|look| [look, held(look)])
        .find(|look| cursor(*look) == Some(worn))
}

/// What a hand looks like once it holds something.
fn held(look: Look) -> Look {
    let [open, closed] = HANDS;
    match ALL.iter().position(|art| art.name == closed) {
        Some(art) if look.art().name == open => Look { art, ..look },
        _ => look,
    }
}

/// Looks up what is worn, once for everything drawn after it.
pub fn ready(scale: f32) {
    SCALE.set(scale);
    let hand = Look::of(app_settings::get(Set::HandCursor));
    let held = hand.map(held);
    WORN.set([
        picked(Set::ArrowCursor, &PLAIN[..1]),
        picked(Set::ButtonCursor, &PLAIN[1..2]),
        hand.and_then(cursor).unwrap_or(Cursor::Grab),
        held.and_then(cursor).unwrap_or(Cursor::Grabbing),
        // A drawn arrow stays one over an object.
        picked(Set::ArrowCursor, &PLAIN[4..]),
    ]);
}

/// What the user wears in place of one of the system's pointers.
pub fn dress(plain: Cursor) -> Cursor {
    let at = PLAIN.iter().position(|one| *one == plain);
    at.map_or(plain, |i| WORN.get()[i])
}

/// An SVG path from one of a drawing's, with its circles written out.
fn trace(path: &str) -> String {
    let mut out = String::new();
    for part in path.split(';') {
        let mut circle = part
            .strip_prefix("O ")
            .into_iter()
            .flat_map(str::split_whitespace);
        let mut next = || circle.next().and_then(|v| v.parse::<f32>().ok());
        if let (Some(x), Some(y), Some(r)) = (next(), next(), next()) {
            let (left, wide) = (x - r, 2.0 * r);
            let _ = write!(
                out,
                "M{left} {y}a{r} {r} 0 1 0 {wide} 0a{r} {r} 0 1 0 -{wide} 0Z"
            );
        } else {
            out.push_str(part);
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pointer_is_drawn_and_points_with_a_part_of_itself() {
        for art in 0..ALL.len() {
            let look = Look {
                art,
                finish: art % FINISHES.len(),
            };
            let name = look.art().name;
            let seen = look.drawn(48);
            assert_eq!(seen.len(), 48 * 48 * 4, "{name}");
            let (Pose::At(spot) | Pose::Tool(_, spot) | Pose::Point(spot)) = look.art().pose;
            let solid = |x: usize, y: usize| seen[(y * 48 + x) * 4 + 3] > 100;
            let [x, y] = spot.map(|v| v as usize);
            // Hollow ones are aimed through their middle.
            let hollow = [x, y] == [24, 24];
            let near = (y - 3..=y + 3).any(|y| (x - 3..=x + 3).any(|x| solid(x, y)));
            assert!(hollow || near, "{name} points beside itself");
            // Whole: nothing of it is cut off by its box.
            let edge = (0..48).any(|i| solid(i, 0) || solid(i, 47) || solid(0, i) || solid(47, i));
            assert!(!edge, "{name} does not fit");
            assert_eq!(Look::of(look.value()), Some(look));
        }
        for hand in HANDS {
            assert!(ALL.iter().any(|art| art.name == hand), "{hand}");
        }
        for wrong in [0.0, 2.0, 999.0, 1000.5, 1999.0, 99_000.0, -1000.0, f64::NAN] {
            assert_eq!(Look::of(wrong), None, "{wrong}");
        }
    }
}
