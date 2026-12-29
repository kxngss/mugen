//! Where the layers panel lies: its corner, dragging and nudging it, and folding it into the small
//! bar.

use super::FOLDED;
use super::HEADER;
use super::PAD;
use super::ROW;
use super::SMALL;
use super::TALLEST;
use super::WIDTH;
use super::row_input::{SLOP, row_key};
use super::rows::blocks;
use super::settle;
use super::sized;
use crate::app::features;
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::interface::layout::{self, Corner, UNDER};
use rune::prefs::Prefs;
use rune::{Drag, Key, KeyEvent, Phase, Tx};

/// How far an arrow key moves the panel.
const STEP: f32 = 24.0;

/// How far it is from the sides of its corner, unless it was dragged.
pub(super) const APART: [f32; 2] = [20.0, 20.0];

const OFFSET: &str = "layers.offset";

/// Where the panel lies: how far from the sides of the corner it is nearest to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub(super) right: bool,
    pub(super) bottom: bool,
    pub(super) dx: f32,
    pub(super) dy: f32,
}

impl Place {
    pub(super) fn of([x, y, w, h]: [f32; 4], (vw, vh): (f32, f32)) -> Self {
        let (right, bottom) = (x + w / 2.0 > vw / 2.0, y + h / 2.0 > vh / 2.0);
        Self {
            right,
            bottom,
            dx: if right { vw - x - w } else { x },
            dy: if bottom { vh - y - h } else { y },
        }
    }

    fn rect(self, [w, h]: [f32; 2], (vw, vh): (f32, f32)) -> [f32; 4] {
        let x = if self.right {
            vw - self.dx - w
        } else {
            self.dx
        };
        let y = if self.bottom {
            vh - self.dy - h
        } else {
            self.dy
        };
        [x, y, w, h]
    }
}

pub(super) fn offset(prefs: &Prefs) -> Option<[f32; 2]> {
    let kept: Vec<f64> = prefs.get(OFFSET)?;
    let [dx, dy] = kept[..] else {
        return None;
    };
    let sound = [dx, dy].iter().all(|v| (0.0..1e5).contains(v));
    sound.then_some([dx as f32, dy as f32])
}

/// The panel in the hand.
pub(super) struct Carried {
    /// Where it was taken up, and the place that was.
    rect: [f32; 4],
    from: Place,
    pub(super) moved: bool,
}

/// Where the panel is now, and as what.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub rect: [f32; 4],
    /// Whether it is the small bar.
    pub(super) small: bool,
}

/// Whether there is a panel at all, open or as the small bar.
pub fn shown() -> bool {
    features::places::has("layers") && app_settings::on(Set::LayersPanel)
}

/// Where the panel is, clear of the toolbar and the pages bar. Where there is no room for all of it
/// that keeps clear of them, it is the small bar. `None` while the user has it put away.
pub fn spot(c: &Canvas, viewport: (f32, f32)) -> Option<Spot> {
    if !shown() {
        return None;
    }
    let panel = &c.layers;
    if let Some(held) = panel.carried.as_ref().filter(|held| held.moved) {
        let [_, _, w, h] = held.rect;
        return Some(Spot {
            rect: panel.place().rect([w, h], viewport),
            small: h == sized(c, SMALL[1]),
        });
    }
    let (vw, vh) = viewport;
    let gap = if vw < 500.0 || vh < 400.0 { 10.0 } else { 20.0 };
    let free = |size: [f32; 2]| {
        layout::beside_bars(c, panel.place().rect(size, viewport), gap, viewport)
            .map(|[x, y]| [x, y, size[0], size[1]])
    };
    if !panel.folded {
        let list: f32 = blocks(c).iter().map(|(_, h)| h).sum();
        let all = (sized(c, HEADER) + list + sized(c, PAD)).min(sized(c, TALLEST));
        let room = vh - UNDER - gap;
        let bar = layout::of(c, viewport).bar;
        // Over or under a toolbar that lies along the same side.
        let past = if bar.edge.upright() {
            room
        } else {
            vh - UNDER - 2.0 * gap - bar.height - layout::OVER
        };
        let least = sized(c, HEADER) + sized(c, ROW) + sized(c, PAD);
        let heights = [room, past].map(|room| all.min(room)).into_iter();
        let rect = heights
            .filter(|h| *h >= least)
            .find_map(|h| free([sized(c, WIDTH), h]));
        if let Some(rect) = rect {
            return Some(Spot { rect, small: false });
        }
    }
    let folded = SMALL.map(|v| sized(c, v));
    let rect = free(folded).unwrap_or_else(|| {
        let [x, y] = layout::inside(panel.place().rect(folded, viewport), gap, viewport);
        [x, y, folded[0], folded[1]]
    });
    Some(Spot { rect, small: true })
}

/// Folds the panel into the small bar, or out of it again.
pub(super) fn fold(c: &mut Canvas, on: bool, tx: &mut Tx) {
    settle(c);
    c.layers.forget();
    c.layers.folded = on;
    let _ = c.presets.prefs_mut().set(FOLDED, &on);
    if !on && spot(c, c.viewport()).is_some_and(|spot| spot.small) {
        c.say(tr!("layers.panel.there_is_no_room_for_the_layers"));
        return;
    }
    let to = if on { "layers-open" } else { "layers-fold" };
    tx.focus(to, tx.focus_visible());
    tx.scroll_into_view(row_key(c.stack().active));
}

/// Leaves the panel at a place in the window, for good.
pub fn put(c: &mut Canvas, rect: [f32; 4]) {
    let viewport = c.viewport();
    c.layers.set_place(Place::of(rect, viewport));
    // Where the bars push it is where it was left.
    if let Some(spot) = spot(c, viewport) {
        c.layers.set_place(Place::of(spot.rect, viewport));
    }
    app_settings::keep(c, Set::LayersAt);
    let kept = c.layers.offset.map(f64::from).to_vec();
    let _ = c.presets.prefs_mut().set(OFFSET, &kept);
}

/// How the panel lies, for the board of the settings' preview: whether it is folded, and where its
/// middle is in shares of the window if it was dragged out of its corner.
pub fn lies(c: &Canvas) -> (bool, Option<[f32; 2]>) {
    let (w, h) = c.viewport();
    let spot = spot(c, (w, h)).filter(|_| c.layers.moved() && w > 0.0 && h > 0.0);
    let middle = spot.map(|spot| {
        let [x, y, wide, high] = spot.rect;
        [(x + wide / 2.0) / w, (y + high / 2.0) / h]
    });
    (c.layers.folded, middle)
}

/// Lays the panel of that board the same way, in a window of its own size.
pub fn lay(c: &mut Canvas, (folded, middle): (bool, Option<[f32; 2]>), window: (f32, f32)) {
    c.layers.folded = folded;
    c.layers.offset = APART;
    let Some(([x, y], spot)) = middle.zip(spot(c, window)) else {
        return;
    };
    let [_, _, w, h] = spot.rect;
    let corner = Corner::ALL[app_settings::pick(Set::LayersAt)];
    let from = |at: f32, long: f32, room: f32, far: bool| {
        let start = (at * room - long / 2.0).clamp(0.0, (room - long).max(0.0));
        if far { room - start - long } else { start }
    };
    c.layers.offset = [
        from(x, w, window.0, corner.right()),
        from(y, h, window.1, corner.bottom()),
    ];
}

/// Puts the panel right into its corner, after another one is picked for it.
pub fn dock(c: &mut Canvas) {
    c.layers.offset = APART;
    let prefs = c.presets.prefs_mut();
    if prefs.contains(OFFSET) {
        let _ = prefs.remove(OFFSET);
    }
}

/// The panel's own drag: by its header, or by all of the small bar.
pub(super) fn carry(c: &mut Canvas, d: &mut Drag, tx: &mut Tx) {
    let viewport = c.viewport();
    match d.phase {
        Phase::Down => {
            let rect = spot(c, viewport).map(|spot| spot.rect);
            c.layers.carried = rect.map(|rect| Carried {
                rect,
                from: c.layers.place(),
                moved: false,
            });
        }
        Phase::Move => {
            let Some(held) = &mut c.layers.carried else {
                return;
            };
            held.moved |= d.dx.hypot(d.dy) > SLOP;
            if held.moved {
                let [x, y, w, h] = held.rect;
                let [x, y] = layout::inside([x + d.dx, y + d.dy, w, h], 6.0, viewport);
                c.layers.set_place(Place::of([x, y, w, h], viewport));
                tx.animated();
            }
        }
        Phase::Up => {
            let Some(held) = c.layers.carried.take().filter(|held| held.moved) else {
                return;
            };
            tx.animated();
            if d.cancelled() {
                c.layers.set_place(held.from);
            } else {
                let [_, _, w, h] = held.rect;
                let at = c.layers.place().rect([w, h], viewport);
                put(c, at);
            }
        }
    }
}

/// The arrow keys move the panel too.
pub(super) fn nudge(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let [dx, dy] = match ev.key {
        Key::Left => [-STEP, 0.0],
        Key::Right => [STEP, 0.0],
        Key::Up => [0.0, -STEP],
        Key::Down => [0.0, STEP],
        _ => return false,
    };
    let viewport = c.viewport();
    if let Some(spot) = spot(c, viewport) {
        let [x, y, w, h] = spot.rect;
        let [x, y] = layout::inside([x + dx, y + dy, w, h], 6.0, viewport);
        put(c, [x, y, w, h]);
        tx.animated();
    }
    true
}
