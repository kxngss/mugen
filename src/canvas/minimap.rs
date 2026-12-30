//! A small picture of the whole page in a corner. A click or a drag on it goes there.

use super::Canvas;
use crate::interface::{layout, surfaces};
use crate::object;
use crate::pages::layers::panel::placement;
use crate::toolbar::panel;
use rune::{Drag, El, Phase, Shape, Tx, col, el};

const SIZE: [f64; 2] = [180.0, 120.0];
const ROOM: f64 = 8.0;
/// Between it and the edge of the window or a panel.
const GAP: f32 = 12.0;
/// The height of the strip it is moved by.
const GRIP: f32 = 16.0;

/// Where its top left corner is: where the user left it, or else as near to the bottom right corner
/// of the free space as the bars and the panels let it. `None` where they leave no room.
pub fn place(c: &Canvas, viewport: (f32, f32)) -> Option<[f32; 2]> {
    let [w, h] = SIZE.map(|side| side as f32);
    if let Some([x, y]) = c.dock.minimap_at {
        // A smaller window must not lose it.
        return Some([
            x.min(viewport.0 - w).max(0.0),
            y.min(viewport.1 - h).max(0.0),
        ]);
    }
    let [_, _, right, bottom] = layout::free(c, viewport);
    let mut taken = layout::bars(c, viewport).to_vec();
    taken.extend(placement::spot(c, viewport).map(|spot| spot.rect));
    if c.settings.is_some() || c.stock.is_open() {
        taken.push(layout::settings(viewport));
    }
    if panel::is_grown(c) {
        let bar = layout::of(c, viewport).bar;
        taken.push(panel::rect(viewport, &bar, c.dock.set_height()));
    }
    let want = [right - w - GAP, bottom - h - GAP, w, h];
    layout::beside_all(want, &taken, GAP, viewport)
}

/// The part of the board it shows, its zoom, and where the world's origin lies in it.
fn fit(c: &Canvas) -> (f64, [f64; 2]) {
    // Held still during a drag, or each move would change what the next one points at.
    if let Some(held) = c.dock.minimap_fit {
        return held;
    }
    let [l, t, r, b] = c.world_view();
    let shown = c.page().shown();
    // The view is part of it, so that it never leaves the picture.
    let [l, t, r, b] = match object::extent(&shown) {
        Some([x0, y0, x1, y1]) => [l.min(x0), t.min(y0), r.max(x1), b.max(y1)],
        None => [l, t, r, b],
    };
    let room = SIZE.map(|side| side - 2.0 * ROOM);
    let zoom = (room[0] / (r - l).max(1.0)).min(room[1] / (b - t).max(1.0));
    let origin = [
        SIZE[0] / 2.0 - (l + r) / 2.0 * zoom,
        SIZE[1] / 2.0 - (t + b) / 2.0 * zoom,
    ];
    (zoom, origin)
}

/// Where a point of the board is on it, in the window.
pub fn spot(c: &Canvas, world: [f64; 2]) -> [f32; 2] {
    let (corner, (zoom, origin)) = (place(c, c.viewport()).unwrap_or_default(), fit(c));
    [0, 1].map(|i| corner[i] + (origin[i] + world[i] * zoom) as f32)
}

/// Brings the point of the board under `at` of the picture to the middle of the view.
fn go(c: &mut Canvas, at: [f32; 2]) {
    let (zoom, origin) = fit(c);
    let [x, y] = [0, 1].map(|i| (f64::from(at[i]) - origin[i]) / zoom);
    let [l, t, r, b] = c.world_view();
    let by = c.zoom();
    c.pan_by(
        (((l + r) / 2.0 - x) * by) as f32,
        (((t + b) / 2.0 - y) * by) as f32,
    );
}

/// The strip along its top that moves it.
// shortcut: by pointer only. Give it arrow keys when someone asks.
fn grip(c: &Canvas) -> El {
    let t = c.theme();
    let w = SIZE[0] as f32;
    el().key("minimap-grip")
        .label(tr!("canvas.minimap.move"))
        .help(tr!("canvas.minimap.move"))
        .absolute(0.0, 0.0)
        .size(w, GRIP)
        .hit()
        .on_drag(|c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            let at = place(c, c.viewport()).unwrap_or(c.dock.minimap_grip);
            match d.phase {
                Phase::Down => c.dock.minimap_grip = at,
                Phase::Move => {
                    // Not from `d.x`, which lags behind when moves come faster than frames.
                    let [x, y] = c.dock.minimap_grip;
                    c.dock.minimap_at = Some([x + d.dx, y + d.dy]);
                }
                Phase::Up => {
                    // Where it shows, not how far past the edge it was pulled.
                    c.dock.minimap_at = c.dock.minimap_at.map(|_| at);
                    c.dock.keep_minimap_at(c.presets.prefs_mut());
                }
            }
        })
        .child(
            el().absolute(w / 2.0 - 14.0, 6.0)
                .size(28.0, 4.0)
                .radius(2.0)
                .fill(t.ink.alpha(0.35)),
        )
}

pub fn view(c: &Canvas) -> El {
    let t = c.theme();
    let (zoom, origin) = fit(c);
    let ink = c.paper().ink(t);
    // shortcut: draws every object each frame it shows. Keep the picture when large boards stutter.
    let drawn = c.page().shown().iter().fold(Shape::new(), |shape, o| {
        o.sketch(shape, origin, zoom, ink)
    });
    let [l, top, r, b] = c.world_view();
    let window = el()
        .absolute(
            (origin[0] + l * zoom) as f32,
            (origin[1] + top * zoom) as f32,
        )
        .size(((r - l) * zoom) as f32, ((b - top) * zoom) as f32)
        .radius(2.0)
        .border(1.0, t.ink.alpha(0.6));
    let [w, h] = SIZE.map(|side| side as f32);
    surfaces::floating(col(), 10.0, t)
        .key("minimap")
        .role("group")
        .label(tr!("canvas.minimap.name"))
        .size(w, h)
        .clip_rounded(10.0)
        .hit()
        .on_drag(|c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down {
                c.remember_view();
                c.dock.minimap_fit = None;
                c.dock.minimap_fit = Some(fit(c));
            }
            go(c, [d.x, d.y]);
            if d.phase == Phase::Up {
                c.dock.minimap_fit = None;
            }
        })
        .child(el().absolute(0.0, 0.0).size(w, h).shape(drawn))
        .child(window)
        .child(grip(c))
}
