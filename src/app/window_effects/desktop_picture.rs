//! A still picture of the screen for the metal to reflect. It is held in memory while the metal is
//! there, and goes nowhere else.

use crate::app::window_close::Edges;
use rune::Pixels;
use std::ffi::c_void;
use std::ptr::null_mut;

const COPY: u32 = 0x00cc_0020;
const UNSEEN: u32 = 0x11;

/// BITMAPINFO of a picture without a palette.
#[repr(C)]
struct Info {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 7],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(window: isize) -> isize;
    fn ReleaseDC(window: isize, dc: isize) -> i32;
    fn GetWindowDisplayAffinity(window: isize, how: *mut u32) -> i32;
    fn SetWindowDisplayAffinity(window: isize, how: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn CreateDIBSection(
        dc: isize,
        info: *const Info,
        usage: u32,
        bits: *mut *mut c_void,
        section: isize,
        offset: u32,
    ) -> isize;
    fn SelectObject(dc: isize, object: isize) -> isize;
    fn DeleteObject(object: isize) -> i32;
    fn BitBlt(
        to: isize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        from: isize,
        from_x: i32,
        from_y: i32,
        how: u32,
    ) -> i32;
    fn GdiFlush() -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmFlush() -> i32;
}

/// The screen with these edges as it looks now, at half its size, which is plenty for something bent.
pub fn screen([left, top, right, bottom]: Edges) -> Option<Pixels> {
    let (w, h) = (right - left, bottom - top);
    if w < 2 || h < 2 {
        return None;
    }
    let info = Info {
        size: 40,
        width: w,
        // From the top down.
        height: -h,
        planes: 1,
        bits: 32,
        rest: [0; 7],
    };
    // SAFETY: everything made here is released here, and the bits are read before their bitmap goes.
    unsafe {
        let from = GetDC(0);
        let to = CreateCompatibleDC(from);
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(from, &info, 0, &mut bits, 0, 0);
        let mut picture = None;
        if from != 0 && to != 0 && bitmap != 0 && !bits.is_null() {
            let had = SelectObject(to, bitmap);
            if BitBlt(to, 0, 0, w, h, from, left, top, COPY) != 0 {
                GdiFlush();
                let (w, h) = (w as usize, h as usize);
                let bgra = std::slice::from_raw_parts(bits.cast::<u8>().cast_const(), w * h * 4);
                picture = Some(halved(bgra, w, h));
            }
            SelectObject(to, had);
        }
        DeleteObject(bitmap);
        DeleteDC(to);
        ReleaseDC(0, from);
        picture
    }
}

/// The same without this window of ours, or nothing where Windows cannot leave it out.
pub fn behind(window: isize, screen: Edges) -> Option<Pixels> {
    let mut had = 0;
    let mut now = 0;
    // SAFETY: these write one number, and a closed window reports failure.
    unsafe {
        if GetWindowDisplayAffinity(window, &mut had) == 0
            || SetWindowDisplayAffinity(window, UNSEEN) == 0
        {
            return None;
        }
        let left_out = GetWindowDisplayAffinity(window, &mut now) != 0 && now == UNSEEN;
        // The compositor leaves it out from its next frame on, which may have begun already.
        DwmFlush();
        DwmFlush();
        let picture = left_out.then(|| self::screen(screen)).flatten();
        SetWindowDisplayAffinity(window, had);
        picture
    }
}

/// Half as wide and high, each pixel the mean of four, and red before blue.
fn halved(bgra: &[u8], w: usize, h: usize) -> Pixels {
    let mut rgba = Vec::with_capacity((w / 2) * (h / 2) * 4);
    for rows in bgra.chunks_exact(w * 4 * 2).take(h / 2) {
        let (upper, lower) = rows.split_at(w * 4);
        for (a, b) in upper.chunks_exact(8).zip(lower.chunks_exact(8)) {
            let mean = |i: usize| {
                let sum = [a[i], a[i + 4], b[i], b[i + 4]].map(u16::from);
                (sum.iter().sum::<u16>() / 4) as u8
            };
            rgba.extend([mean(2), mean(1), mean(0), 255]);
        }
    }
    Pixels::from_rgba((w / 2) as u32, (h / 2) as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_halved_and_its_colours_are_put_in_order() {
        assert_eq!(size_of::<Info>(), 44);
        // Three by three: the odd row and column are left off.
        let mut bgra = [9u8; 36];
        for (i, blue) in [(0, 10), (4, 20), (12, 30), (16, 40)] {
            bgra[i..i + 4].copy_from_slice(&[blue, 100, 200, 0]);
        }
        let picture = halved(&bgra, 3, 3);
        assert_eq!(picture.size(), (1, 1));
        let seen = picture.with_rgba(|_, _, rgba| rgba.to_vec());
        assert_eq!(seen, Some(vec![200, 100, 25, 255]));
    }
}
