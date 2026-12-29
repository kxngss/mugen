//! Drawings on the board that stay sharp: pictures whose file is a PDF of one page.

use crate::canvas::WAKE;
use crate::formats::pdf;
use crate::formats::scene::pixels::Canvas;
use crate::formats::scene::{Item, Matrix};
use rune::image::Image;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

/// Longest side of the copy that is always there, in pixels.
const BASE: f64 = 1024.0;
/// The most pixels a closer copy has.
const MOST: f64 = 12e6;
/// How long a closer copy stays after it was last on screen.
const STAYS: Duration = Duration::from_secs(5);

/// The longest a copy is worked on. A drawing that takes longer shows what is done of it.
pub const MOST_TIME: Duration = Duration::from_secs(8);

/// Pixels of the screen in a point, as bits.
static DENSE: AtomicU32 = AtomicU32::new(0);
/// Those that have a closer copy now.
static CLOSE: Mutex<Vec<Weak<Art>>> = Mutex::new(Vec::new());

pub struct Art {
    bytes: Arc<[u8]>,
    /// In points of the file.
    pub size: [f64; 2],
    steps: OnceLock<Arc<Vec<Arc<Item>>>>,
    close: Mutex<Close>,
    /// How many closer copies were made so far.
    made: AtomicU32,
}

/// A copy of a part, which is given as shares of the whole: left, top, right, bottom.
#[derive(Clone)]
pub struct Tile {
    pub image: Image,
    pub part: [f64; 4],
    /// Pixels that all of the drawing would have.
    size: [f64; 2],
}

#[derive(Default)]
struct Close {
    tile: Option<Tile>,
    /// Whether one is being made.
    busy: bool,
    seen: Option<Instant>,
}

pub fn dense() -> f32 {
    match f32::from_bits(DENSE.load(Ordering::Relaxed)) {
        // Nothing has been drawn yet.
        0.0 => 1.0,
        dense => dense,
    }
}

/// Tells how many pixels the screen has in a point.
pub fn ready(scale: f32) {
    DENSE.store(scale.to_bits(), Ordering::Relaxed);
}

pub fn is_art(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

/// The copy that is always there.
pub fn base(images: &rune::ImageCache, bytes: &[u8]) -> Option<Image> {
    let (items, size) = pdf::steps(bytes)?;
    let scale = BASE / size[0].max(size[1]);
    let size = size.map(|v| ((v * scale).round() as usize).max(1));
    Some(drawn(images, &items, size, &Matrix::scaled([scale; 2])))
}

fn drawn<I: std::borrow::Borrow<Item>>(
    images: &rune::ImageCache,
    items: &[I],
    size: [usize; 2],
    to: &Matrix,
) -> Image {
    let mut canvas = Canvas::new(size);
    canvas.until = Some(Instant::now() + MOST_TIME);
    canvas.draw(items, to, &AtomicBool::new(false));
    images.rgba(size[0] as u32, size[1] as u32, canvas.pixels().rgba)
}

impl Art {
    pub fn new(bytes: Arc<[u8]>) -> Option<Self> {
        Some(Self {
            size: pdf::size(&bytes)?,
            bytes,
            steps: OnceLock::new(),
            close: Mutex::default(),
            made: AtomicU32::new(0),
        })
    }

    /// A number that changes when there is a closer copy to show.
    pub fn made(&self) -> u32 {
        self.made.load(Ordering::Relaxed)
    }

    /// What it is made of, in points from its top left corner.
    pub fn steps(&self) -> Arc<Vec<Arc<Item>>> {
        let read = || {
            let items = pdf::steps(&self.bytes).map_or(Vec::new(), |(items, _)| items);
            Arc::new(items.into_iter().map(Arc::new).collect())
        };
        self.steps.get_or_init(read).clone()
    }

    /// The closest copy there is of the part that is `seen`, if one is needed when all of the
    /// drawing is `size` points large. Has a better one made if it does not do.
    pub fn tile(self: &Arc<Self>, seen: [f64; 4], size: [f64; 2], base: [u32; 2]) -> Option<Tile> {
        let wake = WAKE.get()?;
        let size = size.map(|v| v * f64::from(dense()));
        let [l, t, r, b] = seen;
        let closer = (0..2).any(|i| size[i] > f64::from(base[i]) * 1.15);
        let mut close = self.close.lock().unwrap_or_else(PoisonError::into_inner);
        if !closer || r <= l || b <= t {
            close.tile = None;
            return None;
        }
        close.seen = Some(Instant::now());
        let does = close.tile.as_ref().is_some_and(|tile| {
            let p = tile.part;
            let covers =
                p[0] <= l + 1e-6 && p[1] <= t + 1e-6 && p[2] >= r - 1e-6 && p[3] >= b - 1e-6;
            let most =
                (tile.image.size()).is_some_and(|[w, h]| f64::from(w) * f64::from(h) > MOST * 0.9);
            covers && (tile.size[0] > size[0] * 0.95 || most && tile.size[0] > size[0] * 0.5)
        });
        if !does && !close.busy {
            close.busy = true;
            let (own, wake) = (self.clone(), wake.clone());
            std::thread::spawn(move || {
                let tile = own.closer(seen, size);
                let mut close = own.close.lock().unwrap_or_else(PoisonError::into_inner);
                (close.tile, close.busy) = (Some(tile), false);
                drop(close);
                own.made.fetch_add(1, Ordering::Relaxed);
                tidy(&own);
                wake();
            });
        }
        close.tile.clone()
    }

    fn closer(&self, [l, t, r, b]: [f64; 4], size: [f64; 2]) -> Tile {
        // With room around it, so moving a little shows no edge.
        let (x, y) = ((r - l) * 0.3, (b - t) * 0.3);
        let part = [
            (l - x).max(0.0),
            (t - y).max(0.0),
            (r + x).min(1.0),
            (b + y).min(1.0),
        ];
        let long = [part[2] - part[0], part[3] - part[1]];
        let many = long[0] * size[0] * long[1] * size[1];
        let by = (MOST / many).sqrt().min(1.0);
        let by = (0..2).fold(by, |by, i| by.min(4096.0 / (long[i] * size[i])));
        let size = size.map(|v| v * by);
        let pixels = [0, 1].map(|i| ((long[i] * size[i]).round() as usize).max(1));
        let scale = [0, 1].map(|i| pixels[i] as f64 / long[i]);
        let to = Matrix([
            scale[0] / self.size[0],
            0.0,
            0.0,
            scale[1] / self.size[1],
            -part[0] * scale[0],
            -part[1] * scale[1],
        ]);
        let images = rune::ImageCache::new(Arc::new(|| {}));
        Tile {
            image: drawn(&images, &self.steps(), pixels, &to),
            part,
            size,
        }
    }
}

/// Drops the closer copies of what is out of sight.
fn tidy(new: &Arc<Art>) {
    let mut all = CLOSE.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|other| {
        let Some(other) = other.upgrade() else {
            return false;
        };
        let mut close = other.close.lock().unwrap_or_else(PoisonError::into_inner);
        let stays = close.seen.is_some_and(|seen| seen.elapsed() < STAYS);
        if !stays && !close.busy {
            close.tile = None;
        }
        close.tile.is_some() && !Arc::ptr_eq(&other, new)
    });
    all.push(Arc::downgrade(new));
}
