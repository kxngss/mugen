//! Where the window stands: following it, keeping that between runs, and putting it back.

use crate::app_settings::Set;
use crate::app_settings::on;
use crate::canvas::Canvas;
use rune::prefs::Prefs;
use rune::{Tx, WindowPlacement};
use std::time::Duration;

/// Position and size in pixels, and the scale of the screen.
type Place = [f64; 5];

const PLACE: &str = "app.window";
const FULL: &str = "app.window.full";

/// Where the window stands, and whether that still has to be written.
#[derive(Default)]
pub struct Stand {
    /// Where it is, or goes back to from filling the screen.
    place: Option<Place>,
    /// Maximized by Windows. Filling the screen by a glide is `window_maximize`'s to know.
    maximized: bool,
    minimized: bool,
    moved: bool,
    since: Option<f64>,
}

/// The window moved or changed size. Filling the screen is not a place of its own. True when that
/// changes what is drawn.
pub fn placed(c: &mut Canvas, at: WindowPlacement, tx: &mut Tx) -> bool {
    c.stand.minimized = at.minimized;
    // The toolbar goes by it. Another screen can call for another size in the same window.
    let moved = at.logical_work_area().is_some_and(|(_, size)| {
        size.0 > 0.0 && size.1 > 0.0 && std::mem::replace(&mut c.dock.screen, size) != size
    });
    if at.minimized || at.full_screen {
        return moved;
    }
    let filling = crate::app::window_maximize::gliding() || crate::app::window_maximize::filled();
    if !at.maximized && !filling {
        let ((x, y), (w, h)) = (at.position, at.content_size);
        c.stand.place = Some([x.into(), y.into(), w.into(), h.into(), at.scale]);
    }
    c.stand.maximized = at.maximized;
    c.stand.moved = true;
    c.stand.since = None;
    if on(Set::Remember) {
        tx.wake_after(REST);
    }
    moved
}

/// How long the window must stand still before its place is written.
const REST: Duration = Duration::from_millis(400);

pub fn stand_step(c: &mut Canvas, clock: f64, tx: &mut Tx) {
    if !c.stand.moved || !on(Set::Remember) {
        return;
    }
    let left = REST.as_secs_f64() - (clock - *c.stand.since.get_or_insert(clock));
    if left > 0.0 {
        tx.wake_after(Duration::from_secs_f64(left));
    } else {
        remember(c);
    }
}

/// Writes where the window stands, or forgets it when it is not to be remembered.
pub fn remember(c: &mut Canvas) {
    let full = c.stand.maximized || crate::app::window_maximize::filled();
    let prefs = c.presets.prefs_mut();
    if !on(Set::Remember) {
        for key in [PLACE, FULL] {
            if prefs.contains(key) {
                let _ = prefs.remove(key);
            }
        }
    } else if !c.stand.minimized {
        // Minimized it stands nowhere: what was written before that holds.
        if let Some(place) = c.stand.place {
            let _ = prefs.set(PLACE, &place.to_vec());
        }
        let _ = prefs.set(FULL, &full);
        c.stand.moved = false;
    }
}

/// Whether the window was left filling the screen.
#[cfg(windows)]
pub fn stood_full(prefs: &Prefs) -> bool {
    on(Set::Remember) && prefs.get(FULL).unwrap_or(false)
}

/// Where the window was left, if that is remembered and still makes sense.
pub fn stood(prefs: &Prefs) -> Option<WindowPlacement> {
    let place: Vec<f64> = prefs.get(PLACE).filter(|_| on(Set::Remember))?;
    let [x, y, w, h, scale] = place[..] else {
        return None;
    };
    let sound = place.iter().all(|v| v.is_finite() && v.abs() < 1e5);
    (sound && w >= 100.0 && h >= 100.0 && scale > 0.0).then(|| WindowPlacement {
        position: (x as i32, y as i32),
        content_size: (w as u32, h as u32),
        scale,
        ..WindowPlacement::default()
    })
}
