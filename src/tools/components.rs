//! The user's own components: anything that was selected once, kept under a name to be put on any
//! page of any board again. Each is a small board of its own in Mugen's folder, so it holds all
//! that a board can, and what is put on a page is a copy that knows nothing of it.

mod panel;

pub use panel::{carried, open, press, shut, view};

use crate::canvas::{Canvas, Page};
use crate::file::{self, Board, Coming, mugen_format};
use crate::object::link::Link;
use crate::object::{Guard, Object, fresh};
use crate::pages::paper::{Model, Paper};
use crate::together;
use crate::tools::{clipboard, mind_map, select};
use rune::{TextEdit, Tx};
use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;
use std::time::SystemTime;

/// Four parts that fit together.
pub const ICON: [&str; 4] = [
    "M12 3 8.5 6.5 12 10l3.5-3.5z",
    "M5.5 9.5 2 13l3.5 3.5L9 13z",
    "M18.5 9.5 15 13l3.5 3.5L22 13z",
    "M12 14l-3.5 3.5L12 21l3.5-3.5z",
];
const NAME_LIMIT: usize = 48;

/// One component.
struct Part {
    path: PathBuf,
    /// Its first page has what it is, under its name. Those after it are empty and only stand for
    /// the pages that something in it leads to.
    board: Board,
}

/// All there are, newest first, and how many files could not be read.
type Found = (Vec<Part>, usize);

/// A name being typed.
struct Naming {
    path: PathBuf,
    edit: TextEdit,
}

/// The components, and the panel that shows them.
#[derive(Default)]
pub struct Stock {
    open: bool,
    all: Vec<Part>,
    /// The folder being read, and how many changes there had been before.
    coming: Option<(Coming<Found>, u32)>,
    changes: u32,
    search: TextEdit,
    naming: Option<Naming>,
    /// The one deleted last, while the panel stays open.
    removed: Option<Part>,
    /// One on its way to the page, and where the pointer has it.
    carried: Option<(PathBuf, [f32; 2])>,
    /// Whether the press under way became a drag.
    dragged: bool,
    /// How many were put in the middle since the panel was opened.
    times: u32,
    /// Where tests keep them. Otherwise tests have none.
    #[cfg(test)]
    pub room: Option<PathBuf>,
}

impl Part {
    fn page(&self) -> &Page {
        &self.board.pages[0]
    }

    fn name(&self) -> &str {
        &self.page().name
    }

    fn write(&self) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        mugen_format::write(&self.board, &self.path)
    }
}

impl Stock {
    pub fn is_open(&self) -> bool {
        self.open
    }

    fn folder(&self) -> Option<PathBuf> {
        #[cfg(test)]
        return self.room.clone();
        #[cfg(not(test))]
        Some(rune::dirs::AppDirs::new("mugen")?.data().join("components"))
    }

    fn at(&self, path: &Path) -> Option<usize> {
        self.all.iter().position(|part| part.path == path)
    }

    /// Reads the folder again. Another window may have added to it.
    fn ask(&mut self) {
        if let Some(folder) = self.folder() {
            self.coming = Some((file::apart(move || find(&folder)), self.changes));
        }
    }
}

fn find(folder: &Path) -> Found {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Found::default();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "mugen"))
        .collect();
    // They are called by when they were made.
    paths.sort_by(|a, b| b.cmp(a));
    let count = paths.len();
    let read = |path: PathBuf| {
        let board = mugen_format::read(&path).ok()?;
        (!board.pages.is_empty()).then_some(Part { path, board })
    };
    let all: Vec<Part> = paths.into_iter().filter_map(read).collect();
    let odd = count - all.len();
    (all, odd)
}

/// Takes the components once they are read.
pub fn step(c: &mut Canvas) -> bool {
    let Some((coming, then)) = &c.stock.coming else {
        return false;
    };
    let found = match coming.done.try_recv() {
        Ok(found) => found,
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => {
            c.stock.coming = None;
            return false;
        }
    };
    let stale = *then != c.stock.changes;
    c.stock.coming = None;
    if stale {
        // Something was saved, renamed or deleted in the meantime.
        c.stock.ask();
        return false;
    }
    let (all, odd) = found;
    c.stock.all = all;
    if odd > 0 {
        c.say(tr!("stock.components_that_could_not_be_read_n", n = odd));
    }
    true
}

fn tidy(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(NAME_LIMIT).collect();
    (!name.is_empty()).then_some(name)
}

/// What is selected as a small board. A node of a mind map comes with its branch.
fn gathered(c: &Canvas) -> Option<Board> {
    let ids = mind_map::layout::along(c.objects(), &c.selection);
    let picked = c.objects().iter().filter(|o| ids.contains(&o.id));
    let objects: Vec<Arc<Object>> = picked.filter(|o| o.guard != Guard::Cover).cloned().collect();
    if objects.is_empty() {
        return None;
    }
    let linked = RefCell::new(Vec::new());
    for object in &objects {
        Object::clone(object).relink(|link| {
            if let Link::Page(id) = link {
                linked.borrow_mut().push(*id);
            }
            None
        });
    }
    let linked = linked.into_inner();
    let words = objects.iter().find_map(|o| clipboard::said(o));
    let words = words.as_deref().and_then(|words| words.trim().lines().next()).and_then(tidy);
    // Its colours go by the paper they were picked for.
    let paper = Paper {
        infinite: true,
        model: Model::None,
        center: [0.0; 2],
        ..*c.paper()
    };
    let mut page = Page {
        name: words.unwrap_or_else(|| tr!("stock.component").into()),
        version: fresh(),
        objects,
        ..Page::new(0, paper)
    };
    page.stack.settle(&mut page.objects);
    let others = c.pages().iter().filter(|page| linked.contains(&(page.id as u64)));
    let others = others.map(|page| Page {
        name: page.name.clone(),
        ..Page::new(page.id, Paper::default())
    });
    Some(Board {
        pages: std::iter::once(page).chain(others).collect(),
        active: 0,
        next: c.pages().iter().map(|page| page.id + 1).max().unwrap_or(1),
        template: Paper::default(),
    })
}

/// Copies of what a component is, as one group. Its links to pages go to those of the same name
/// here, and the last tells whether one has none.
fn placed(c: &Canvas, board: &Board) -> (Vec<Arc<Object>>, bool) {
    let lost = Cell::new(false);
    let to = |id: u64| {
        let name = &board.pages.iter().find(|page| page.id as u64 == id)?.name;
        let page = c.pages().iter().find(|page| page.name == *name)?;
        Some(page.id as u64)
    };
    let mut all = select::arrange::duplicates(&board.pages[0].objects, [0.0; 2]);
    let group = (all.len() > 1).then(fresh);
    for object in &mut all {
        let object = Arc::make_mut(object);
        object.group = group;
        object.layer = c.stack().active;
        object.relink(|link| {
            let link = link.repaged(to);
            lost.set(lost.get() || link.is_none());
            link
        });
    }
    (all, lost.get())
}

/// Puts a component on the page, around `at` or in the middle of what shows of it.
fn insert(c: &mut Canvas, path: &Path, at: Option<[f64; 2]>) {
    let Some(part) = c.stock.at(path) else {
        return;
    };
    let (all, lost) = placed(c, &c.stock.all[part].board);
    let at = at.unwrap_or_else(|| {
        let [l, t, r, b] = crate::interface::layout::free(c, c.viewport());
        // One after another they do not hide each other.
        let by = (c.stock.times % 8) as f32 * 20.0;
        c.stock.times += 1;
        c.world([(l + r) / 2.0 + by, (t + b) / 2.0 + by])
    });
    clipboard::put(c, all, Some(at));
    if lost && !c.barred() {
        c.say(tr!("stock.a_link_to_a_page_this_board"));
    }
}

/// Keeps what is selected as a component, and shows it in the panel to be named.
pub fn keep(c: &mut Canvas, tx: &mut Tx) {
    if together::withholds(c) {
        return;
    }
    c.finish_work();
    let (Some(board), Some(folder)) = (gathered(c), c.stock.folder()) else {
        return;
    };
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    let path = folder.join(format!("{:020}-{}.mugen", now.as_nanos(), std::process::id()));
    let part = Part { path, board };
    // shortcut: it is written while the window waits. Write it on a thread if components with many
    // megabytes of pictures are felt.
    if let Err(why) = part.write() {
        return c.say(tr!(
            "stock.name_was_not_saved_why",
            name = part.name(),
            why = mugen_format::plain(&why)
        ));
    }
    let path = part.path.clone();
    c.stock.changes += 1;
    c.stock.all.insert(0, part);
    if !c.stock.open {
        open(c, tx);
    }
    c.stock.search = TextEdit::default();
    panel::name(c, &path, tx);
}

/// Opens the panel with nothing in it but what is selected. The board of the settings' clips neither
/// reads what the user keeps nor adds to it.
pub fn pretend(c: &mut Canvas) {
    let Some(board) = gathered(c) else {
        return;
    };
    let path = PathBuf::from("clip.mugen");
    c.stock.all = vec![Part { path, board }];
    c.selection.clear();
    c.refit(|c| c.stock.open = true);
}

/// Gives a component another name, unless that is empty.
fn rename(c: &mut Canvas, path: &Path, name: &str) {
    let (Some(at), Some(name)) = (c.stock.at(path), tidy(name)) else {
        return;
    };
    let part = &mut c.stock.all[at];
    if part.name() == name {
        return;
    }
    let old = std::mem::replace(&mut part.board.pages[0].name, name.clone());
    c.stock.changes += 1;
    if let Err(why) = part.write() {
        part.board.pages[0].name = old;
        c.say(tr!("stock.name_was_not_saved_why", name = name, why = mugen_format::plain(&why)));
    }
}

/// Deletes a component. It can be brought back while the panel is open.
fn remove(c: &mut Canvas, path: &Path) {
    let Some(at) = c.stock.at(path) else {
        return;
    };
    c.stock.changes += 1;
    match std::fs::remove_file(path) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => c.say(tr!(
            "stock.name_was_not_deleted_why",
            name = c.stock.all[at].name(),
            why = mugen_format::plain(&why)
        )),
        _ => c.stock.removed = Some(c.stock.all.remove(at)),
    }
}

/// Brings back the one deleted last.
fn restore(c: &mut Canvas) {
    let Some(part) = c.stock.removed.take() else {
        return;
    };
    if let Err(why) = part.write() {
        c.say(tr!(
            "stock.name_was_not_saved_why",
            name = part.name(),
            why = mugen_format::plain(&why)
        ));
        c.stock.removed = Some(part);
        return;
    }
    c.stock.changes += 1;
    let at = c.stock.all.partition_point(|other| other.path > part.path);
    c.stock.all.insert(at, part);
}

#[cfg(test)]
mod tests;
