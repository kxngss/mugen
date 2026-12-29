//! Closing the window. It goes as metal, a liquid, a cloth, a paper fan or shards, which is `window_effects`'s work; where no picture
//! can be had for that, or if the user likes it better, it collapses into the middle of the screen, which is done here. The real one stays put, out
//! of sight, while the desktop compositor scales a live picture of it, so nothing is laid out again
//! on the way and every frame is cheap. Where that is not possible, and with animations turned off
//! in the system, it closes plainly. How it opens is in `window_effects`.

#![cfg_attr(not(windows), allow(dead_code))]

/// Left, top, right, bottom in physical pixels.
pub type Edges = [i32; 4];

/// The picture's scale where it disappears, already fully transparent.
const SPECK: f32 = 0.04;
/// Below this much of the way open, the picture fades.
const FADE: f32 = 0.45;

/// Seconds the collapse takes.
pub const CLOSE: f32 = 0.28;

/// Gathers speed all the way, so it is gone at its fastest and never rests as a speck.
pub fn closing(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - t * t * (2.0 - t)
}

/// Where the picture is and how opaque, `open` of the way from a speck at `middle` to `full`.
pub fn pose(full: Edges, middle: [f32; 2], open: f32) -> (Edges, u8) {
    if open >= 1.0 {
        return (full, 255);
    }
    let scale = SPECK + (1.0 - SPECK) * open;
    let side = |low: i32, high: i32, middle: f32| {
        let centre = middle + ((low + high) as f32 / 2.0 - middle) * open;
        let half = (high - low) as f32 / 2.0 * scale;
        [
            (centre - half).round() as i32,
            (centre + half).round() as i32,
        ]
    };
    let [left, right] = side(full[0], full[2], middle[0]);
    let [top, bottom] = side(full[1], full[3], middle[1]);
    let shown = (open / FADE).clamp(0.0, 1.0);
    let opacity = shown * shown * (3.0 - 2.0 * shown);
    ([left, top, right, bottom], (opacity * 255.0).round() as u8)
}

#[cfg(windows)]
pub use win::{
    claim, close_request, collapse, created, hwnd, is_closing, keep_on_top, place, watch_shutdown,
};

#[cfg(windows)]
mod win {
    use crate::app::window_placement;
    use super::{CLOSE, Edges, closing, pose};
    use crate::app_settings::{self, AT_ONCE, COLLAPSE, Set};
    use crate::canvas::Canvas;
    use crate::app::window_effects::Intro;
    use rune::raw_window_handle::RawWindowHandle;
    use rune::{CloseResponse, OverlayHandle, Tx, WindowHandle};
    use std::ffi::c_void;
    use std::ptr::null;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::time::Instant;

    static CLOSING: AtomicBool = AtomicBool::new(false);
    /// Whether the picture on the layer or the collapse have taken the window away.
    static CLAIMED: AtomicBool = AtomicBool::new(false);
    /// The window, and the layer it goes on.
    static WINDOW: Mutex<Option<(WindowHandle, OverlayHandle<Intro>)>> = Mutex::new(None);

    const MONITOR_NEAREST: u32 = 2;
    const SHOW_NO_ACTIVATE: i32 = 4;
    const LAYER_ALPHA: u32 = 2;
    const POPUP: u32 = 0x8000_0000;
    /// Topmost, click-through, a tool window (no taskbar button), layered, without a surface of
    /// its own, never activated.
    const STAGE: u32 = 0x8 | 0x20 | 0x80 | 0x0008_0000 | 0x0020_0000 | 0x0800_0000;
    const CLOAK: u32 = 13;
    const HANDLE_MESSAGES: i32 = -4;
    const CLOSE_WINDOW: u32 = 0x0010;
    const MAY_SESSION_END: u32 = 0x0011;
    const SESSION_ENDS: u32 = 0x0016;
    const NO_TRANSITIONS: u32 = 3;
    /// Destination, opacity, visibility and client area only.
    const PICTURE: u32 = 1 | 4 | 8 | 16;

    #[repr(C)]
    #[derive(Default)]
    struct MonitorInfo {
        size: u32,
        monitor: Edges,
        work: Edges,
        flags: u32,
    }

    /// The screen a window is on.
    pub struct Screen {
        pub handle: isize,
        pub monitor: Edges,
        /// Without the taskbar.
        pub work: Edges,
    }

    /// DWM_THUMBNAIL_PROPERTIES, which Windows declares without padding.
    #[repr(C, packed(1))]
    struct Picture {
        flags: u32,
        destination: Edges,
        source: Edges,
        opacity: u8,
        visible: i32,
        client_only: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *const c_void,
        ) -> isize;
        fn DestroyWindow(window: isize) -> i32;
        fn ShowWindow(window: isize, how: i32) -> i32;
        fn SetLayeredWindowAttributes(window: isize, key: u32, alpha: u8, flags: u32) -> i32;
        fn IsWindowVisible(window: isize) -> i32;
        fn IsIconic(window: isize) -> i32;
        fn GetClientRect(window: isize, rect: *mut Edges) -> i32;
        fn ClientToScreen(window: isize, point: *mut [i32; 2]) -> i32;
        fn MonitorFromWindow(window: isize, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
        fn GetWindowLongPtrW(window: isize, what: i32) -> isize;
        fn SetWindowLongPtrW(window: isize, what: i32, to: isize) -> isize;
        fn CallWindowProcW(
            handler: isize,
            window: isize,
            message: u32,
            w: usize,
            l: isize,
        ) -> isize;
        fn PostMessageW(window: isize, message: u32, w: usize, l: isize) -> i32;
        fn ShutdownBlockReasonCreate(window: isize, why: *const u16) -> i32;
        fn ShutdownBlockReasonDestroy(window: isize) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmFlush() -> i32;
        fn DwmSetWindowAttribute(window: isize, what: u32, value: *const c_void, n: u32) -> i32;
        fn DwmRegisterThumbnail(stage: isize, source: isize, picture: *mut isize) -> i32;
        fn DwmUnregisterThumbnail(picture: isize) -> i32;
        fn DwmUpdateThumbnailProperties(picture: isize, to: *const Picture) -> i32;
    }

    pub fn hwnd(window: &WindowHandle) -> Option<isize> {
        window
            .with_raw_handle(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
                _ => None,
            })
            .ok()
            .flatten()
    }

    fn compose() {
        // SAFETY: waits for the compositor's next frame.
        unsafe { DwmFlush() };
    }

    pub fn created(window: &WindowHandle, layer: &OverlayHandle<Intro>) {
        *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some((window.clone(), layer.clone()));
    }

    /// Keeps the window above all others, or lets it be covered again.
    pub fn keep_on_top(on: bool) {
        /// HWND_TOPMOST and HWND_NOTOPMOST.
        const ABOVE: [isize; 2] = [-2, -1];
        /// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
        const STAY: u32 = 0x0001 | 0x0002 | 0x0010;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetWindowPos(w: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, f: u32) -> i32;
        }
        let window = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(id) = window.and_then(|(window, _)| hwnd(&window)) {
            // SAFETY: the handle is the app's own window, and no pointers are passed.
            unsafe { SetWindowPos(id, ABOVE[usize::from(on)], 0, 0, 0, 0, STAY) };
        }
    }

    /// Where a window's client area is, and the screen it is on.
    pub fn place(window: isize) -> Option<(Edges, Screen)> {
        let mut info = MonitorInfo {
            size: size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        let mut client = Edges::default();
        let mut corner = [0, 0];
        // SAFETY: each call writes only the struct it is given.
        let handle = unsafe { MonitorFromWindow(window, MONITOR_NEAREST) };
        unsafe {
            if IsIconic(window) != 0
                || GetMonitorInfoW(handle, &mut info) == 0
                || GetClientRect(window, &mut client) == 0
                || ClientToScreen(window, &mut corner) == 0
            {
                return None;
            }
        }
        let [x, y] = corner;
        let screen = Screen {
            handle,
            monitor: info.monitor,
            work: info.work,
        };
        Some(([x, y, x + client[2], y + client[3]], screen))
    }

    /// Every way the user closes the window: holds the close back until it has gone from sight.
    pub fn close_request(canvas: &mut Canvas, tx: &mut Tx) -> CloseResponse {
        if is_closing() {
            return CloseResponse::Defer;
        }
        if !crate::file::may_close(canvas, tx) {
            return CloseResponse::Defer;
        }
        window_placement::remember(canvas);
        crate::audio::app_sounds::close();
        if canvas.reduced_motion() || crate::app::window_maximize::gliding() {
            return CloseResponse::Close;
        }
        let window = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some((window, layer, id)) = window.and_then(|(w, l)| hwnd(&w).map(|id| (w, l, id)))
        else {
            return CloseResponse::Close;
        };
        // SAFETY: both only read.
        if window.is_concealed() || unsafe { IsWindowVisible(id) == 0 || IsIconic(id) != 0 } {
            return CloseResponse::Close;
        }
        let way = app_settings::pick(Set::Closing);
        if way == AT_ONCE {
            set(id, NO_TRANSITIONS);
            return CloseResponse::Close;
        }
        CLOSING.store(true, Ordering::Release);
        // Rune hides a closing window and uncloaks it at once, so Windows would play its own closing
        // animation with the whole window after ours.
        set(id, NO_TRANSITIONS);
        let rate = crate::interface::motion::rate();
        let pictured = way != COLLAPSE
            && crate::app::window_effects::closing(&window, canvas.pointer(), tx, &layer, rate, way);
        if !pictured && claim() {
            collapse(window, id, rate);
        }
        CloseResponse::Defer
    }

    /// What handled the window's messages before `watched` did.
    static HANDLER: AtomicIsize = AtomicIsize::new(0);

    /// Lets Windows ask before it shuts down or signs out over unsaved changes, which reaches none
    /// of Rune's hooks in time to hold it back.
    pub fn watch_shutdown(window: isize) {
        // SAFETY: called on the window's own thread. `watched` has the signature Windows expects
        // and passes on everything it does not answer.
        unsafe {
            let before = GetWindowLongPtrW(window, HANDLE_MESSAGES);
            if before != 0 && before != watched as *const () as isize {
                HANDLER.store(before, Ordering::Release);
                SetWindowLongPtrW(window, HANDLE_MESSAGES, watched as *const () as isize);
            }
        }
    }

    unsafe extern "system" fn watched(window: isize, message: u32, w: usize, l: isize) -> isize {
        // SAFETY: the window is alive while it gets messages, and the words outlive the call.
        unsafe {
            match message {
                MAY_SESSION_END if crate::file::holds_back_shutdown() => {
                    let why: Vec<u16> = tr!("settings.your_board_has_unsaved_changes")
                        .encode_utf16()
                        .chain([0])
                        .collect();
                    ShutdownBlockReasonCreate(window, why.as_ptr());
                    // Whoever turns back finds the warning.
                    PostMessageW(window, CLOSE_WINDOW, 0, 0);
                    return 0;
                }
                SESSION_ENDS => {
                    ShutdownBlockReasonDestroy(window);
                }
                _ => {}
            }
            CallWindowProcW(HANDLER.load(Ordering::Acquire), window, message, w, l)
        }
    }

    /// Whether the window is on its way out.
    pub fn is_closing() -> bool {
        CLOSING.load(Ordering::Acquire)
    }

    /// True for the first of the two ways to go that asks, so they never play together.
    pub fn claim() -> bool {
        !CLAIMED.swap(true, Ordering::AcqRel)
    }

    /// Shrinks the window away, `rate` times as fast as usual, and closes it.
    pub fn collapse(window: WindowHandle, id: isize, rate: f64) {
        std::thread::spawn(move || {
            if let Some(stage) = Stage::new(id) {
                stage.show(1.0);
                compose();
                if set(id, CLOAK) {
                    stage.play(CLOSE / rate as f32, closing);
                }
            }
            window.close();
        });
    }

    /// Turns one of the compositor's switches on. `CLOAK` takes the window off the screen while the
    /// compositor keeps drawing it.
    fn set(window: isize, what: u32) -> bool {
        let on = 1i32;
        // SAFETY: reads one BOOL, as its size says; a closed window reports failure.
        unsafe { DwmSetWindowAttribute(window, what, (&raw const on).cast(), 4) >= 0 }
    }

    /// An empty see-through window over the screen, showing a live picture of another one.
    /// Lives on the thread that made it.
    struct Stage {
        window: isize,
        picture: isize,
        /// The pictured window's client area, and the middle of its screen, on the stage.
        full: Edges,
        middle: [f32; 2],
    }

    impl Stage {
        fn new(source: isize) -> Option<Self> {
            let (full, info) = place(source)?;
            // The whole screen, and whatever of the window hangs off it.
            let screen = info.monitor;
            let (left, top) = (screen[0].min(full[0]), screen[1].min(full[1]));
            let (right, bottom) = (screen[2].max(full[2]), screen[3].max(full[3]));
            let class: Vec<u16> = "Static\0".encode_utf16().collect();
            // SAFETY: a system class and no parameters; the window is destroyed on drop.
            let window = unsafe {
                CreateWindowExW(
                    STAGE,
                    class.as_ptr(),
                    null(),
                    POPUP,
                    left,
                    top,
                    right - left,
                    bottom - top,
                    0,
                    0,
                    0,
                    null(),
                )
            };
            if window == 0 {
                return None;
            }
            let work = info.work;
            let mut stage = Self {
                window,
                picture: 0,
                full: [full[0] - left, full[1] - top, full[2] - left, full[3] - top],
                middle: [
                    (work[0] + work[2]) as f32 / 2.0 - left as f32,
                    (work[1] + work[3]) as f32 / 2.0 - top as f32,
                ],
            };
            // SAFETY: the stage is this thread's own window; the picture is released on drop.
            unsafe {
                if SetLayeredWindowAttributes(window, 0, 255, LAYER_ALPHA) == 0
                    || DwmRegisterThumbnail(window, source, &mut stage.picture) < 0
                    || !stage.show(0.0)
                {
                    return None;
                }
                ShowWindow(window, SHOW_NO_ACTIVATE);
            }
            Some(stage)
        }

        /// Draws the picture `open` of the way from a speck to the window itself.
        fn show(&self, open: f32) -> bool {
            let (destination, opacity) = pose(self.full, self.middle, open);
            let to = Picture {
                flags: PICTURE,
                destination,
                source: Edges::default(),
                opacity,
                visible: 1,
                client_only: 1,
            };
            // SAFETY: reads one struct; a picture whose window has closed reports failure.
            unsafe { DwmUpdateThumbnailProperties(self.picture, &to) >= 0 }
        }

        /// One step per composed frame.
        fn play(&self, seconds: f32, curve: fn(f32) -> f32) {
            compose();
            let start = Instant::now();
            loop {
                let t = start.elapsed().as_secs_f32() / seconds;
                let drawn = self.show(curve(t));
                compose();
                if t >= 1.0 || !drawn {
                    return;
                }
            }
        }
    }

    impl Drop for Stage {
        fn drop(&mut self) {
            // SAFETY: both are this stage's own, released once on the thread that made them.
            unsafe {
                if self.picture != 0 {
                    DwmUnregisterThumbnail(self.picture);
                }
                DestroyWindow(self.window);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_one_way_of_closing_ever_plays() {
            assert!(claim());
            assert!(!claim());
        }

        #[test]
        fn windows_may_not_shut_down_over_unsaved_changes() {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn SendMessageW(window: isize, message: u32, w: usize, l: isize) -> isize;
            }
            let class: Vec<u16> = "Static\0".encode_utf16().collect();
            // SAFETY: a hidden window of this thread, destroyed at the end.
            unsafe {
                let (name, none) = (class.as_ptr(), null());
                let window = CreateWindowExW(0, name, none, POPUP, 0, 0, 1, 1, 0, 0, 0, null());
                assert_ne!(window, 0);
                watch_shutdown(window);
                // The other tests' boards say the same thing in the same place now and then.
                let answers = |unsaved: bool| {
                    (0..1000).any(|_| {
                        crate::file::pretend_unsaved(unsaved);
                        (SendMessageW(window, MAY_SESSION_END, 0, 0) == 0) == unsaved
                    })
                };
                assert!(answers(true) && answers(false));
                SendMessageW(window, SESSION_ENDS, 0, 0);
                DestroyWindow(window);
            }
        }

        #[test]
        fn the_picture_has_the_layout_windows_expects() {
            assert_eq!(size_of::<Picture>(), 45);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Edges = [100, 60, 1300, 860];
    const MIDDLE: [f32; 2] = [960.0, 520.0];

    fn centre([l, t, r, b]: Edges) -> [f32; 2] {
        [(l + r) as f32 / 2.0, (t + b) as f32 / 2.0]
    }

    #[test]
    fn it_leaves_from_the_window_exactly_and_ends_as_nothing_in_the_middle_of_the_screen() {
        assert_eq!(pose(FULL, MIDDLE, closing(0.0)), (FULL, 255));
        let (speck, opacity) = pose(FULL, MIDDLE, closing(1.0));
        assert_eq!(centre(speck), MIDDLE);
        assert_eq!([speck[2] - speck[0], speck[3] - speck[1]], [48, 32]);
        assert_eq!(opacity, 0, "nothing is left behind");
    }

    #[test]
    fn it_keeps_its_shape_and_only_ever_shrinks() {
        let mut last = (i32::MAX, 255);
        for step in 0..=60 {
            let ([l, t, r, b], opacity) = pose(FULL, MIDDLE, closing(step as f32 / 60.0));
            let (w, h) = (r - l, b - t);
            assert!((w as f32 - h as f32 * 1.5).abs() <= 2.5, "{w} x {h}");
            assert!(w <= last.0 && opacity <= last.1);
            last = (w, opacity);
        }
    }

    #[test]
    fn closing_is_fastest_as_it_vanishes() {
        let speed = |t: f32| closing(t - 0.05) - closing(t);
        assert!(speed(0.1) < speed(0.3) && speed(1.0) > 0.03);
    }
}
