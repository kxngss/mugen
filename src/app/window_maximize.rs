//! Maximize and restore as one eased glide of the window's edges, moved once per composed frame by
//! a helper thread. The window never enters Windows' maximized state, whose switch flashes: it
//! just fills the work area and remembers where it came from. Elsewhere the caller keeps the
//! platform's maximize.

/// Seconds the edges take.
pub const DURATION: f32 = 0.36;

/// Moves the edges within `seconds`, or at once for none. Returns false when nothing was animated, so the caller toggles the window itself.
#[cfg(not(windows))]
pub fn toggle_maximized(_: f32) -> bool {
    false
}

/// Whether the window's edges are moving: the view then follows them with no motion of its own.
#[cfg(not(windows))]
pub fn gliding() -> bool {
    false
}

/// Whether the window is filling the screen by a glide, which the platform does not know of.
#[cfg(not(windows))]
pub fn filled() -> bool {
    false
}

#[cfg(windows)]
pub use win::{filled, gliding, open, toggle_maximized};

/// Left, top, right, bottom in physical pixels.
type Edges = [i32; 4];

/// Leaves fast and lands softly.
pub fn eased(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// The window's edges `t` of the way through, leaving fast and landing softly.
#[cfg_attr(not(windows), allow(dead_code))]
fn between(from: Edges, to: Edges, t: f32) -> Edges {
    let eased = eased(t);
    std::array::from_fn(|i| from[i] + ((to[i] - from[i]) as f32 * eased).round() as i32)
}

#[cfg(windows)]
mod win {
    use super::{Edges, between};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// SWP_NOZORDER | SWP_NOACTIVATE
    const MOVE: u32 = 0x0004 | 0x0010;
    const MONITOR_NEAREST: u32 = 2;

    static BUSY: AtomicBool = AtomicBool::new(false);
    static FILL: Mutex<Option<Fill>> = Mutex::new(None);

    /// A window that glided to fill the screen. Moving or resizing it by hand ends that.
    #[derive(Clone, Copy)]
    struct Fill {
        window: isize,
        home: Edges,
        full: Edges,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MonitorInfo {
        size: u32,
        monitor: Edges,
        work: Edges,
        flags: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> isize;
        fn IsZoomed(window: isize) -> i32;
        fn GetWindowRect(window: isize, rect: *mut Edges) -> i32;
        fn GetClientRect(window: isize, rect: *mut Edges) -> i32;
        fn ClientToScreen(window: isize, point: *mut [i32; 2]) -> i32;
        fn SetWindowPos(w: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, f: u32) -> i32;
        fn MonitorFromWindow(window: isize, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmFlush() -> i32;
    }

    pub fn gliding() -> bool {
        BUSY.load(Ordering::Acquire)
    }

    fn fill() -> Option<Fill> {
        *FILL.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn rect(window: isize) -> Option<Edges> {
        let mut rect = Edges::default();
        // SAFETY: writes one rect; a closed window reports failure.
        (unsafe { GetWindowRect(window, &mut rect) } != 0).then_some(rect)
    }

    pub fn filled() -> bool {
        fill().is_some_and(|f| rect(f.window) == Some(f.full))
    }

    pub fn toggle_maximized(seconds: f32) -> bool {
        // SAFETY: both only read; the active window is null when this thread has none.
        let window = unsafe { GetActiveWindow() };
        // A window maximized by Windows itself is restored by Windows.
        if window == 0 || unsafe { IsZoomed(window) } != 0 {
            return false;
        }
        // A second click mid-glide is swallowed.
        if !BUSY.swap(true, Ordering::AcqRel) {
            // Another thread, so each move reaches the event loop between two of its turns.
            std::thread::spawn(move || {
                glide(window, seconds);
                // Let the event loop lay out the last size while it still counts as gliding.
                std::thread::sleep(Duration::from_millis(100));
                BUSY.store(false, Ordering::Release);
            });
        }
        true
    }

    fn glide(window: isize, seconds: f32) {
        let Some(from) = rect(window) else {
            return;
        };
        match fill() {
            Some(f) if f.window == window && f.full == from => {
                travel(window, from, f.home, seconds)
            }
            _ => {
                let Some(full) = full_screen(window, from) else {
                    return;
                };
                *FILL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Fill {
                    window,
                    home: from,
                    full,
                });
                travel(window, from, full, seconds);
            }
        }
    }

    /// Puts a new window where it was left, before anyone has seen it: `size` is that of its client
    /// area, and `full` fills the screen, with that size to go back to.
    pub fn open(window: isize, size: Option<(u32, u32)>, full: bool) {
        let Some(mut home) = rect(window) else {
            return;
        };
        // Windows made room for a title bar that is not there, so the size asked for came out
        // taller, and would again each time it is remembered.
        if let (Some((w, h)), Some(border)) = (size, borders(window, home)) {
            home[2] = home[0] + w as i32 + border[2] - border[0];
            home[3] = home[1] + h as i32 + border[3] - border[1];
            travel(window, home, home, 0.0);
        }
        if full {
            glide(window, 0.0);
        }
    }

    /// How far each edge of the window, which is at `now`, lies from that of its client area: the
    /// invisible resize border.
    fn borders(window: isize, now: Edges) -> Option<Edges> {
        let mut client = Edges::default();
        let mut corner = [0, 0];
        // SAFETY: each call writes only the struct it is given.
        let read = unsafe {
            GetClientRect(window, &mut client) != 0 && ClientToScreen(window, &mut corner) != 0
        };
        read.then(|| {
            [
                now[0] - corner[0],
                now[1] - corner[1],
                now[2] - (corner[0] + client[2]),
                now[3] - (corner[1] + client[3]),
            ]
        })
    }

    /// The window rect whose client area covers the screen's work area.
    fn full_screen(window: isize, now: Edges) -> Option<Edges> {
        let mut info = MonitorInfo {
            size: size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        // SAFETY: writes only the struct it is given.
        let read =
            unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_NEAREST), &mut info) != 0 };
        // Past the work area by the border.
        let border = borders(window, now).filter(|_| read)?;
        Some(std::array::from_fn(|i| info.work[i] + border[i]))
    }

    fn travel(window: isize, from: Edges, to: Edges, seconds: f32) {
        let start = Instant::now();
        loop {
            let t = if seconds > 0.0 {
                start.elapsed().as_secs_f32() / seconds
            } else {
                1.0
            };
            let [l, top, r, b] = between(from, to, t);
            // SAFETY: moving a window that has since closed fails and changes nothing.
            unsafe {
                if SetWindowPos(window, 0, l, top, r - l, b - top, MOVE) == 0 || t >= 1.0 {
                    return;
                }
                DwmFlush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_leave_fast_and_land_exactly() {
        let (from, to) = ([100, 100, 900, 700], [0, 0, 1920, 1040]);
        assert_eq!(between(from, to, 0.0), from);
        assert_eq!(between(from, to, 1.0), to);
        assert_eq!(between(from, to, 2.0), to);
        let early = between(from, to, 0.25)[2];
        assert!(
            early > 900 + (1920 - 900) / 2,
            "past halfway early: {early}"
        );
    }
}
