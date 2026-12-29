//! Pictures of the sheets for the window, drawn on a thread that goes on to the next choices as soon
//! as there are any.

use super::choices::Choices;
use super::output_sheets::{Laid, Layer, Source};
use crate::canvas::WAKE;
use crate::formats::Notes;
use crate::formats::scene::pixels::Canvas;
use crate::formats::scene::{Matrix, Tone};
use crate::object::image::art::MOST_TIME;
use rune::image::Image;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The most pixels of pictures that are kept while nobody looks at them.
const KEPT: usize = 48 << 20;
/// How long the pages may be behind before the window says so.
pub const LATE: Duration = Duration::from_millis(400);
/// How often a long board tells of the pages it has so far.
const EVERY: Duration = Duration::from_millis(120);

/// A page, and which of its sheets.
pub type Spot = (usize, usize);

/// A sheet as it comes out.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub spot: Spot,
    /// How many sheets the page has.
    pub of: usize,
    pub name: String,
    /// In points, with everything around that is cut off.
    pub size: [f64; 2],
}

/// A picture that is wanted: of a sheet that is this many pixels large, and of which part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub spot: Spot,
    pub size: [u32; 2],
    /// Left, top, width and height in those pixels.
    pub part: Option<[u32; 4]>,
}

struct Ask {
    serial: u64,
    sources: Arc<Vec<Source>>,
    picked: Vec<bool>,
    choices: Choices,
    wants: Vec<Want>,
    stop: Arc<AtomicBool>,
}

enum Told {
    Plan(u64, Vec<Info>, Notes, bool),
    Shot(u64, Want, Image),
}

/// A picture that is there, and for which choices it was made.
#[derive(Clone)]
pub struct Shot {
    serial: u64,
    pub want: Want,
    pub image: Image,
}

pub struct Preview {
    asks: Sender<Ask>,
    told: Receiver<Told>,
    sources: Arc<Vec<Source>>,
    /// What the sheets on their way are for. The number goes up with every other choice.
    asked: Option<(Choices, Vec<bool>)>,
    serial: u64,
    stop: Arc<AtomicBool>,
    /// Whether all pages have their sheets for the latest choices.
    whole: bool,
    since: Instant,
    pub sheets: Vec<Info>,
    pub notes: Notes,
    shots: HashMap<Spot, Shot>,
    close: Option<Shot>,
    /// What the window needed when it was drawn last, and what was asked for.
    wants: RefCell<Vec<Want>>,
    waiting: Vec<Want>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn wake() {
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

impl Preview {
    pub fn new(sources: Vec<Source>) -> Self {
        let (asks, asked) = channel();
        let (tell, told) = channel();
        // Without the thread there are no pictures, and everything else still works.
        let _ = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || work(&asked, &tell));
        Self {
            asks,
            told,
            sources: Arc::new(sources),
            asked: None,
            serial: 0,
            stop: Arc::default(),
            whole: false,
            since: Instant::now(),
            sheets: Vec::new(),
            notes: Notes::default(),
            shots: HashMap::new(),
            close: None,
            wants: RefCell::default(),
            waiting: Vec::new(),
        }
    }

    pub fn sources(&self) -> &Arc<Vec<Source>> {
        &self.sources
    }

    /// Whether the sheets are those of the latest choices.
    #[cfg(test)]
    pub fn settled(&self) -> bool {
        self.whole
    }

    /// Whether what shows has been behind for long enough to say so.
    pub fn late(&self) -> bool {
        !(self.whole && self.waiting.is_empty()) && self.since.elapsed() >= LATE
    }

    /// The picture of a sheet. Until there is one of this size, the one there was before.
    pub fn shot(&self, want: Want) -> Option<Shot> {
        let shot = self.shots.get(&want.spot);
        if want.size.contains(&0) {
            return shot.cloned();
        }
        self.wants.borrow_mut().push(want);
        shot.cloned()
    }

    /// A closer one of a part, if it is still of what shows.
    pub fn close(&self, want: Want) -> Option<Shot> {
        self.wants.borrow_mut().push(want);
        let of = |shot: &&Shot| {
            shot.serial == self.serial && shot.want.spot == want.spot && shot.want.size == want.size
        };
        self.close.as_ref().filter(of).cloned()
    }

    fn has(&self, want: &Want) -> bool {
        let shot = match want.part {
            None => self.shots.get(&want.spot),
            Some(_) => self.close.as_ref(),
        };
        shot.is_some_and(|shot| shot.serial == self.serial && shot.want == *want)
    }

    /// Takes the pages of the board, if they are others than before.
    pub fn renew(&mut self, sources: Vec<Source>) {
        let same = |(a, b): (&Source, &Source)| {
            (a.id, a.version, &a.leaf.name) == (b.id, b.version, &b.leaf.name)
        };
        let all = sources.iter().zip(self.sources.iter());
        if sources.len() != self.sources.len() || !all.into_iter().all(same) {
            self.sources = Arc::new(sources);
            self.asked = None;
        }
    }

    /// Hears what is done and asks for what is missing. Tells whether there is anything new.
    pub fn poll(&mut self, choices: &Choices, picked: &[bool]) -> bool {
        let mut news = false;
        loop {
            match self.told.try_recv() {
                Ok(Told::Plan(serial, sheets, notes, whole)) if serial == self.serial => {
                    // Fewer than before are only shown once there will be no more.
                    if whole || sheets.len() > self.sheets.len() {
                        self.sheets = sheets;
                        self.notes = notes;
                    }
                    self.whole = whole;
                    news = true;
                }
                Ok(Told::Shot(serial, want, image)) => {
                    let shot = Shot {
                        serial,
                        want,
                        image,
                    };
                    match want.part {
                        None => drop(self.shots.insert(want.spot, shot)),
                        Some(_) => self.close = Some(shot),
                    }
                    news = true;
                }
                Ok(Told::Plan(..)) => {}
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        // What the user calls the file's insides makes no difference to its looks.
        let looks = Choices {
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
            packing: Default::default(),
            quality: 0.0,
            outlines: false,
            contents: false,
            keep: false,
            range: String::new(),
            ..choices.clone()
        };
        let other =
            (self.asked.as_ref()).is_none_or(|(before, pages)| *before != looks || pages != picked);
        if other {
            self.stop.store(true, Ordering::Relaxed);
            self.stop = Arc::default();
            self.serial += 1;
            self.whole = false;
            self.asked = Some((looks.clone(), picked.to_vec()));
        }
        let mut wants = self.wants.take();
        if wants.is_empty() {
            wants.clone_from(&self.waiting);
        }
        self.tidy(&wants);
        wants.retain(|want| !self.has(want));
        if other || wants != self.waiting {
            if self.waiting.is_empty() || other {
                self.since = Instant::now();
            }
            self.waiting.clone_from(&wants);
            if other || !wants.is_empty() {
                let _ = self.asks.send(Ask {
                    serial: self.serial,
                    sources: self.sources.clone(),
                    picked: picked.to_vec(),
                    choices: looks,
                    wants,
                    stop: self.stop.clone(),
                });
            }
        }
        news
    }

    /// Whether something is on its way.
    pub fn busy(&self) -> bool {
        !self.whole || !self.waiting.is_empty()
    }

    /// Lets go of pictures that are out of sight once there are too many.
    fn tidy(&mut self, wants: &[Want]) {
        let of = |shot: &Shot| shot.want.size.map(|v| v as usize).iter().product::<usize>();
        if self.shots.values().map(of).sum::<usize>() > KEPT {
            let seen = |spot: &Spot| wants.iter().any(|want| want.spot == *spot);
            self.shots.retain(|spot, _| seen(spot));
        }
        if !wants.iter().any(|want| want.part.is_some()) {
            self.close = None;
        }
    }
}

fn work(asks: &Receiver<Ask>, tell: &Sender<Told>) {
    let mut layer = Layer::new();
    let images = rune::ImageCache::new(Arc::new(wake));
    let mut laid: (u64, Vec<Laid>) = (0, Vec::new());
    let mut next = None;
    while let Some(mut ask) = next.take().or_else(|| asks.recv().ok()) {
        while let Ok(newer) = asks.try_recv() {
            ask = newer;
        }
        if laid.0 != ask.serial {
            let mut last = Instant::now();
            let so_far = |sheets: &[Laid]| {
                if last.elapsed() > EVERY {
                    last = Instant::now();
                    let plan = infos(sheets);
                    let _ = tell.send(Told::Plan(ask.serial, plan, Notes::default(), false));
                    wake();
                }
            };
            let own = layer.lay(&ask.sources, &ask.picked, &ask.choices, &ask.stop, so_far);
            let Some((sheets, notes)) = own else {
                continue;
            };
            let _ = tell.send(Told::Plan(ask.serial, infos(&sheets), notes, true));
            wake();
            laid = (ask.serial, sheets);
        }
        for want in ask.wants {
            let Some(one) = (laid.1.iter()).find(|one| (one.page, one.nth) == want.spot) else {
                continue;
            };
            let Some(image) = shot(&images, one, want, &ask.stop) else {
                break;
            };
            if tell.send(Told::Shot(ask.serial, want, image)).is_err() {
                return;
            }
            wake();
            next = asks.try_recv().ok();
            if next.is_some() {
                break;
            }
        }
    }
}

fn infos(sheets: &[Laid]) -> Vec<Info> {
    let info = |one: &Laid| Info {
        spot: (one.page, one.nth),
        of: one.of,
        name: one.sheet.name.clone(),
        size: one.sheet.size,
    };
    sheets.iter().map(info).collect()
}

pub fn shot(images: &rune::ImageCache, one: &Laid, want: Want, stop: &AtomicBool) -> Option<Image> {
    let [x, y, w, h] = want.part.unwrap_or([0, 0, want.size[0], want.size[1]]);
    let mut canvas = Canvas::new([w as usize, h as usize]);
    canvas.until = Some(Instant::now() + MOST_TIME);
    // What nothing is printed on stays white.
    canvas.fill(Tone::from(rune::Color::WHITE));
    let scale = [0, 1].map(|i| f64::from(want.size[i]) / one.sheet.size[i].max(1e-9));
    let to = Matrix([scale[0], 0.0, 0.0, scale[1], -f64::from(x), -f64::from(y)]);
    canvas.draw(&one.sheet.items, &to, stop);
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    Some(images.rgba(w, h, canvas.pixels().rgba))
}

#[cfg(test)]
mod tests {
    use super::super::choices::Format;
    use super::*;
    use crate::formats::tests::board;

    #[test]
    fn choices_reach_the_pictures() {
        let all = board().into_iter().enumerate();
        let sources = all.map(|(id, leaf)| Source {
            id,
            version: 1,
            leaf: Arc::new(leaf),
        });
        let mut preview = Preview::new(sources.collect());
        let want = |spot| Want {
            spot,
            size: [60, 80],
            part: None,
        };
        let mut wait = |choices: &Choices, picked: &[bool]| {
            for _ in 0..1500 {
                preview.shot(want((1, 0)));
                preview.poll(choices, picked);
                if !preview.busy() {
                    let image = preview.shot(want((1, 0))).unwrap().image;
                    return (preview.sheets.clone(), image, preview.notes.lines());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no picture came");
        };
        let mut choices = Choices::default();
        let (sheets, first, _) = wait(&choices, &[true, true]);
        assert_eq!(sheets.len(), 2);
        assert_eq!(sheets[1].name, "A sheet");
        assert_eq!(first.size(), Some([60, 80]));
        choices.sheet = 4;
        choices.endless = super::super::choices::Endless::Several;
        let (sheets, second, _) = wait(&choices, &[true, true]);
        assert!(sheets.len() > 2 && sheets[0].of == sheets.len() - 1);
        assert!(!std::ptr::eq(first.pixels(), second.pixels()));
        choices.format = Format::Tldraw;
        let (sheets, _, notes) = wait(&choices, &[true, false]);
        assert_eq!(sheets.len(), 2);
        assert!(!notes.is_empty(), "it tells what tldraw does not have");
    }
}
