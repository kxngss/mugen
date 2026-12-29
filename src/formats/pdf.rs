//! PDF from its specification, ISO 32000: pages of drawing steps out and in.

pub(super) mod font;
pub(super) mod pixels;
mod read;
#[cfg(test)]
mod tests;
pub(super) mod write;

pub use read::{read, read_first, size, steps};
pub use write::write;

use super::scene::Item;
use crate::tools::field::choices;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Points in an inch, which is what a PDF measures in.
pub const POINTS: f64 = 72.0;
/// The longest side a page may have.
pub const LONGEST: f64 = 14_400.0;

/// One page to be written. Its steps are in points from the top left corner.
pub struct Page {
    pub name: String,
    pub size: [f64; 2],
    /// Where the finished sheet is on a larger one that is to be cut: left, top, right, bottom.
    pub trim: Option<[f64; 4]>,
    pub items: Vec<Item>,
    /// The page as a board of its own, for Mugen to read it back from.
    pub board: Option<Vec<u8>>,
}

choices!(
    /// How pictures are packed. Automatic takes JPEG for photos, and nothing with a loss for what
    /// has few colours.
    Packing { Auto = "Automatic", Exact = "Lossless", Jpeg = "JPEG" }
);

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Pixels per inch of effects, and the most a picture keeps.
    pub dpi: f64,
    pub packing: Packing,
    /// Of JPEG, up to 100.
    pub quality: u8,
    /// Letters as shapes instead of text.
    pub outlines: bool,
    /// The names of the pages as a table of contents.
    pub contents: bool,
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dpi: 300.0,
            packing: Packing::Auto,
            quality: 85,
            outlines: false,
            contents: true,
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
        }
    }
}

/// Steps as a file of their own, `size` points large, for a picture that stays sharp.
pub fn artwork(items: Vec<Item>, size: [f64; 2]) -> Option<Vec<u8>> {
    let page = Page {
        name: String::new(),
        size,
        trim: None,
        items,
        board: None,
    };
    let settings = Settings {
        // Pictures keep all they have.
        dpi: 1e5,
        packing: Packing::Exact,
        contents: false,
        ..Settings::default()
    };
    write(&[page], &settings, &Watch::default()).map(|(bytes, _)| bytes)
}

/// How far long work is, for those who wait for it, and whether they still do.
#[derive(Default)]
pub struct Watch {
    pub stop: AtomicBool,
    done: AtomicU32,
    /// Files that are finished, and how many there will be.
    files: [AtomicU32; 2],
}

impl Watch {
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn tell(&self, share: f64) {
        let done = (share.clamp(0.0, 1.0) * 1e6) as u32;
        self.done.store(done, Ordering::Relaxed);
    }

    /// Goes on to the next of `count` files, after `done`.
    pub fn file(&self, done: usize, count: usize) {
        self.done.store(0, Ordering::Relaxed);
        self.files[0].store(done as u32, Ordering::Relaxed);
        self.files[1].store(count as u32, Ordering::Relaxed);
    }

    pub fn share(&self) -> f64 {
        let [done, count] = [0, 1].map(|i| f64::from(self.files[i].load(Ordering::Relaxed)));
        let this = f64::from(self.done.load(Ordering::Relaxed)) / 1e6;
        (done + this) / count.max(1.0)
    }
}
