//! What lies in the folders, and what the files in them look like. Disks can be slow and files are
//! from strangers, so all of it is found on threads of their own.

use crate::export::choices::{Choices, Format};
use crate::export::output_sheets::{Layer, Source, leaf};
use crate::export::preview_images::{Want, shot, wake};
use crate::file::progress::{self, Progress};
use crate::file::{self, Coming, Read};
use crate::formats::{self, Brought, Notes, Refused, Sheet};
use crate::object::fresh;
use rune::ImageCache;
use rune::image::Image;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Instant, SystemTime};

/// The most entries of a folder that are listed.
pub const MOST: usize = 5000;
/// How many files are recent ones.
const RECENT: usize = 48;
/// A larger file gets no picture until it is picked, in bytes.
const HEAVY: u64 = 64 << 20;
/// A larger file does not show from inside its folder, and no more than this many do.
const LIGHT: u64 = 16 << 20;
const PEEK: usize = 2;
/// The most pictures that are kept.
const KEPT: usize = 600;

/// What the window shows files from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The newest from all places where people keep files.
    Recent,
    Folder(PathBuf),
}

/// A file that can be brought in, or a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    /// `None` for a folder.
    pub format: Option<Format>,
    pub bytes: u64,
    pub changed: Option<SystemTime>,
    /// Whether it is only in the cloud, so that looking into it would download it.
    pub away: bool,
}

/// What a file has to have kept for its picture to be right.
type Stamp = (u64, Option<SystemTime>);

impl Entry {
    fn stamp(&self) -> Stamp {
        (self.bytes, self.changed)
    }

    /// Whether it is looked into without anybody asking for it.
    pub fn shows(&self) -> bool {
        self.format.is_none() || (!self.away && self.bytes <= HEAVY)
    }
}

/// What shows of an entry without opening it.
pub struct Look {
    /// The first page of a file, or those of the newest files in a folder, each with its shape.
    pub sheets: Vec<(Image, [f64; 2])>,
    /// How many pages a file has, or how many files and folders are in a folder.
    pub count: usize,
    pub folders: usize,
}

/// `None` for what cannot be read.
type Seen = Option<Look>;

enum Told {
    List(u64, Result<Vec<Entry>, String>),
    Look(PathBuf, Stamp, Seen),
    Disk(PathBuf),
}

/// The threads, and what they have found.
pub struct Shelf {
    lists: Sender<(u64, Place, Vec<PathBuf>)>,
    looks: Sender<Vec<(Entry, u32)>>,
    opens: Sender<(Entry, Arc<Progress>, Sender<Read>)>,
    tell: Sender<Told>,
    told: Receiver<Told>,
    serial: u64,
    /// `None` while the place is being looked through.
    pub list: Option<Result<Vec<Entry>, String>>,
    /// When that was last found.
    pub landed: Instant,
    seen: HashMap<PathBuf, (Stamp, Seen)>,
    /// What the window would have shown a picture of.
    wants: RefCell<Vec<(Entry, u32)>>,
    /// What the thread was last asked for.
    waiting: Vec<Entry>,
    /// The disks that were found since they were last taken.
    pub disks: Vec<PathBuf>,
}

/// Starts a thread for asks of which only the latest counts. `start` runs on it, to make what the
/// work keeps between asks.
fn worker<A: Send + 'static, W>(
    tell: &Sender<Told>,
    start: impl FnOnce() -> W + Send + 'static,
) -> Sender<A>
where
    W: FnMut(A, &Receiver<A>, &Sender<Told>) -> Option<A>,
{
    let (asks, asked) = channel::<A>();
    let tell = tell.clone();
    // Without it nothing is found, and the system's own window still works.
    let _ = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let mut work = start();
            let mut next = None;
            while let Some(mut ask) = next.take().or_else(|| asked.recv().ok()) {
                while let Ok(newer) = asked.try_recv() {
                    ask = newer;
                }
                next = work(ask, &asked, &tell);
            }
        });
    asks
}

impl Shelf {
    pub fn new() -> Self {
        let (tell, told) = channel();
        let lists = worker(&tell, || {
            |(serial, place, folders): (u64, Place, Vec<PathBuf>), _: &_, tell: &Sender<Told>| {
                let _ = tell.send(Told::List(serial, list(&place, &folders)));
                wake();
                None
            }
        });
        let looks = worker(&tell, || {
            let mut layer = Layer::new();
            let images = ImageCache::new(Arc::new(wake));
            move |all: Vec<(Entry, u32)>, asked: &Receiver<_>, tell: &Sender<Told>| {
                for (entry, side) in all {
                    // A file that breaks its reader costs its own picture only.
                    let look =
                        catch_unwind(AssertUnwindSafe(|| look(&mut layer, &images, &entry, side)));
                    let stamp = entry.stamp();
                    let _ = tell.send(Told::Look(entry.path, stamp, look.ok().flatten()));
                    wake();
                    if let Ok(newer) = asked.try_recv() {
                        return Some(newer);
                    }
                }
                None
            }
        });
        let opens = worker(&tell, || {
            |(entry, told, tell): (Entry, Arc<Progress>, Sender<Read>), _: &_, _: &Sender<Told>| {
                let read = AssertUnwindSafe(|| progress::within(Some(told), || pages(&entry)));
                let read = catch_unwind(read);
                let _ = tell.send(read.unwrap_or_else(|_| Err(Refused::Damaged.to_string())));
                wake();
                None
            }
        });
        Self {
            lists,
            looks,
            opens,
            tell,
            told,
            serial: 0,
            list: None,
            landed: Instant::now(),
            seen: HashMap::new(),
            wants: RefCell::default(),
            waiting: Vec::new(),
            disks: Vec::new(),
        }
    }

    /// Looks for the disks. One that is far away can take long to say that it is gone.
    pub fn find_disks(&self) {
        let tell = self.tell.clone();
        let look = move || {
            let all = ('A'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\")));
            for disk in all.filter(|disk| disk.exists()) {
                if tell.send(Told::Disk(disk)).is_err() {
                    return;
                }
                wake();
            }
        };
        // Without it the other places still work.
        let _ = std::thread::Builder::new().spawn(look);
    }

    /// Looks through a place. `folders` are those whose newest files count as recent.
    pub fn go(&mut self, place: Place, folders: Vec<PathBuf>) {
        self.serial += 1;
        self.list = None;
        let _ = self.lists.send((self.serial, place, folders));
    }

    /// Reads all of a file, unless another is asked for before its turn comes.
    pub fn open(&self, entry: &Entry) -> Coming<Read> {
        let (tell, done) = channel();
        let progress = Arc::<Progress>::default();
        let _ = self.opens.send((entry.clone(), progress.clone(), tell));
        Coming { done, progress }
    }

    /// What shows of an entry, `side` pixels at its longest, once that is known. The outer `None`
    /// is for what is still to come.
    pub fn look(&self, entry: &Entry, side: u32) -> Option<Option<&Look>> {
        if !entry.shows() {
            return Some(None);
        }
        let known = self.known(entry);
        if known.is_none() {
            self.wants.borrow_mut().push((entry.clone(), side));
            if !self.waiting.contains(entry) {
                wake();
            }
        }
        known
    }

    fn known(&self, entry: &Entry) -> Option<Option<&Look>> {
        let (stamp, seen) = self.seen.get(&entry.path)?;
        (*stamp == entry.stamp()).then_some(seen.as_ref())
    }

    /// The entry that is being looked into right now.
    pub fn busy(&self) -> Option<&Entry> {
        self.waiting
            .iter()
            .find(|entry| self.known(entry).is_none())
    }

    /// Hears what was found and asks for what is missing. Tells whether there is anything new.
    pub fn poll(&mut self) -> bool {
        let mut news = false;
        while let Ok(told) = self.told.try_recv() {
            news = true;
            match told {
                Told::List(serial, list) if serial == self.serial => {
                    self.list = Some(list);
                    self.landed = Instant::now();
                }
                Told::List(..) => {}
                Told::Look(path, stamp, seen) => {
                    if self.seen.len() >= KEPT {
                        self.seen.clear();
                        self.waiting.clear();
                    }
                    self.seen.insert(path, (stamp, seen));
                }
                Told::Disk(disk) => self.disks.push(disk),
            }
        }
        let mut wants = self.wants.take();
        // Looking into a folder can take a while, and the files should not wait for it.
        wants.sort_by_key(|(entry, _)| entry.format.is_none());
        // What the thread is at already is not asked for twice.
        if (wants.iter()).any(|(entry, _)| !self.waiting.contains(entry)) {
            self.waiting = wants.iter().map(|(entry, _)| entry.clone()).collect();
            let _ = self.looks.send(wants);
        }
        news
    }
}

fn format_of(path: &Path) -> Option<Format> {
    if let Some(kind) = crate::formats::Kind::of(path) {
        // Diagrams are words like Markdown and share its mark.
        let kind = if kind == crate::formats::Kind::Mermaid { crate::formats::Kind::Markdown } else { kind };
        return Format::read().find(|format| format.kind() == Some(kind));
    }
    let ending = path.extension()?;
    Format::read().find(|format| ending.eq_ignore_ascii_case(format.ending()))
}

/// Hidden from people by the system, and only in the cloud.
#[cfg(windows)]
fn marks(about: &std::fs::Metadata) -> [bool; 2] {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2 | 0x4;
    // Offline, and recall on open or on data access.
    const AWAY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    let marks = about.file_attributes();
    [marks & HIDDEN != 0, marks & AWAY != 0]
}

#[cfg(not(windows))]
fn marks(_: &std::fs::Metadata) -> [bool; 2] {
    [false; 2]
}

fn list(place: &Place, folders: &[PathBuf]) -> Result<Vec<Entry>, String> {
    match place {
        Place::Folder(folder) => entries(folder).map_err(|error| file::plain(&error)),
        Place::Recent => {
            let mut all: Vec<Entry> = (folders.iter())
                .flat_map(|folder| entries(folder).unwrap_or_default())
                .filter(|entry| entry.format.is_some())
                .collect();
            all.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.path.cmp(&b.path)));
            all.dedup_by(|a, b| a.path == b.path);
            all.truncate(RECENT);
            Ok(all)
        }
    }
}

/// The folders in a folder and the files that can be brought in.
fn entries(folder: &Path) -> std::io::Result<Vec<Entry>> {
    let mut all = Vec::new();
    // What cannot be looked at is left out, and the rest still shows.
    for found in std::fs::read_dir(folder)?.flatten() {
        let path = found.path();
        let name = found.file_name().to_string_lossy().into_owned();
        let format = format_of(&path);
        // A link counts as what it leads to.
        let about = match found.metadata() {
            Ok(about) if about.is_symlink() => std::fs::metadata(&path),
            about => about,
        };
        let Ok(about) = about else { continue };
        let [hidden, away] = marks(&about);
        if hidden || name.starts_with('.') || (format.is_none() && !about.is_dir()) {
            continue;
        }
        let folder = about.is_dir();
        all.push(Entry {
            name: if folder { name } else { file::name(&path) },
            path,
            format: format.filter(|_| !folder),
            bytes: about.len(),
            changed: about.modified().ok(),
            away: away && !folder,
        });
        if all.len() >= MOST {
            break;
        }
    }
    Ok(all)
}

/// All pages of a file.
fn pages(entry: &Entry) -> Read {
    match entry.format.and_then(Format::kind) {
        Some(kind) => file::read_other(kind, &entry.path, &entry.name, formats::read),
        None => {
            let board = file::read(&entry.path).map_err(|refused| refused.to_string())?;
            let sheet = |page: crate::canvas::Page| Sheet {
                name: page.name,
                paper: page.paper,
                objects: page.objects,
                stack: page.stack,
                tint: page.tint,
                talk: page.talk,
            };
            Ok(Brought {
                sheets: board.pages.into_iter().map(sheet).collect(),
                notes: Notes::default(),
            })
        }
    }
}

pub fn source((id, sheet): (usize, Sheet)) -> Source {
    Source {
        id,
        version: fresh(),
        leaf: Arc::new(leaf(sheet)),
    }
}

fn look(layer: &mut Layer, images: &ImageCache, entry: &Entry, side: u32) -> Seen {
    if entry.format.is_some() {
        let (sheet, count) = first(layer, images, entry, side)?;
        return Some(Look {
            sheets: vec![sheet],
            count,
            folders: 0,
        });
    }
    let inside = entries(&entry.path).ok()?;
    let (mut files, folders): (Vec<_>, Vec<_>) =
        inside.into_iter().partition(|entry| entry.format.is_some());
    files.sort_by_key(|entry| Reverse(entry.changed));
    let light = files.iter().filter(|e| e.shows() && e.bytes <= LIGHT);
    let sheets = light
        .take(PEEK)
        .filter_map(|entry| Some(first(layer, images, entry, side)?.0));
    Some(Look {
        sheets: sheets.collect(),
        count: files.len(),
        folders: folders.len(),
    })
}

/// A picture of the first page of a file, with its shape, and how many pages there are.
fn first(
    layer: &mut Layer,
    images: &ImageCache,
    entry: &Entry,
    side: u32,
) -> Option<((Image, [f64; 2]), usize)> {
    let (brought, count) = match entry.format.and_then(Format::kind) {
        Some(kind) => file::read_other(kind, &entry.path, &entry.name, formats::peek).ok()?,
        None => {
            let brought = pages(entry).ok()?;
            let count = brought.sheets.len();
            (brought, count)
        }
    };
    let never = AtomicBool::new(false);
    let sources = [source((0, brought.sheets.into_iter().next()?))];
    let choices = Choices::default();
    let (laid, _) = layer.lay(&sources, &[true], &choices, &never, |_| {})?;
    let one = laid.first()?;
    let size = one.sheet.size;
    let scale = f64::from(side) / size[0].max(size[1]).max(1e-9);
    let want = Want {
        spot: (0, 0),
        size: size.map(|v| ((v * scale).round() as u32).max(1)),
        part: None,
    };
    Some(((shot(images, one, want, &never)?, size), count))
}
