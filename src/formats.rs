//! Infinity: other programs' files as Mugen pages and objects, and back again. It works on
//! bytes, knows nothing of the window, and may run on any thread. Files come from strangers, so
//! everything read has a limit and ends in a [`Refused`] when it makes no sense.

pub mod color;
pub mod excalidraw;
pub mod json_values;
pub mod markdown;
pub mod mermaid;
mod object_builders;
pub mod pdf;
pub mod pptx;
pub mod print_layout;
mod round_trip_notes;
pub mod scene;
mod simple_strokes;
pub mod svg;
pub mod tldraw;

use crate::file::progress::{self, Doing};
use crate::object::Object;
use crate::object::image::Picture;
use crate::pages::layers::{self, Stack};
use crate::pages::page_tint::Tint;
use crate::pages::paper::Paper;
use crate::pages::present::Talk;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

/// The largest file that is read, in bytes.
pub const MOST_BYTES: u64 = 512 << 20;
/// The most objects a file may bring.
pub const MOST_OBJECTS: usize = 100_000;

/// The programs whose files can be read and written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Excalidraw,
    Tldraw,
    Pdf,
    Markdown,
    Mermaid,
    PowerPoint,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Excalidraw,
        Self::Tldraw,
        Self::Pdf,
        Self::Markdown,
        Self::Mermaid,
        Self::PowerPoint,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Excalidraw => "Excalidraw",
            Self::Tldraw => "tldraw",
            Self::Pdf => "PDF",
            Self::Markdown => "Markdown",
            Self::Mermaid => "Mermaid",
            Self::PowerPoint => "PowerPoint",
        }
    }

    /// What its files end in.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Excalidraw => "excalidraw",
            Self::Tldraw => "tldr",
            Self::Pdf => "pdf",
            Self::Markdown => "md",
            Self::Mermaid => "mmd",
            Self::PowerPoint => "pptx",
        }
    }

    /// Whether it is words alone, which bring no paper of their own.
    pub fn is_words(self) -> bool {
        matches!(self, Self::Markdown | Self::Mermaid)
    }

    pub fn of(path: &std::path::Path) -> Option<Self> {
        let ending = path.extension()?;
        Self::ALL
            .into_iter()
            .find(|kind| ending.eq_ignore_ascii_case(kind.ending()))
    }
}

/// Why a file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not what its name says it is.
    Not(Kind),
    Newer(Kind),
    /// From before the program had the format it has now.
    Older(Kind),
    /// Behind a password, or closed against changes.
    Locked(Kind),
    Damaged,
    Huge,
    Empty,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Not(Kind::Pdf) => f.write_str(tr!("infinity.this_is_not_a_pdf_file")),
            Self::Not(kind) => f.write_str(&tr!(
                "infinity.this_is_not_a_file_from_format",
                format = kind.name()
            )),
            Self::Newer(kind) => f.write_str(&tr!(
                "infinity.this_file_was_saved_by_a_newer",
                format = kind.name()
            )),
            Self::Older(kind) => f.write_str(&tr!(
                "infinity.this_file_is_from_an_old_version",
                format = kind.name()
            )),
            Self::Locked(Kind::Pdf) => {
                f.write_str(tr!("infinity.this_pdf_is_protected_save_a_copy"))
            }
            Self::Locked(_) => f.write_str(tr!("infinity.this_file_is_protected_save_a_copy")),
            Self::Damaged => f.write_str(tr!("infinity.the_file_is_damaged_so_it_cannot")),
            Self::Huge => f.write_str(tr!("infinity.there_is_too_much_in_this_file")),
            Self::Empty => f.write_str(tr!("infinity.there_is_nothing_in_this_file")),
        }
    }
}

/// A page on its way in.
#[derive(Clone)]
pub struct Sheet {
    pub name: String,
    pub paper: Paper,
    pub objects: Vec<Arc<Object>>,
    /// Its layers. Objects that are on none of them go to the active one.
    pub stack: Stack,
    /// Its color in the pages bar, which only Mugen has.
    pub tint: Tint,
    pub talk: Talk,
}

/// What a file brought, and what had to be changed for it.
pub struct Brought {
    pub sheets: Vec<Sheet>,
    pub notes: Notes,
}

/// What was changed or left out on the way, each once with how often it happened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes(Vec<(Cow<'static, str>, usize)>);

impl Notes {
    pub fn add(&mut self, what: impl Into<Cow<'static, str>>) {
        let what = what.into();
        match self.0.iter_mut().find(|(said, _)| *said == what) {
            Some((_, times)) => *times += 1,
            None => self.0.push((what, 1)),
        }
    }

    pub fn extend(&mut self, others: Self) {
        for (what, times) in others.0 {
            (0..times).for_each(|_| self.add(what.clone()));
        }
    }

    /// As sentences, with a count where it happened more than once.
    pub fn lines(&self) -> Vec<String> {
        let line = |(what, times): &(Cow<str>, usize)| match times {
            1 => format!("{what}."),
            _ => tr!("infinity.what_times_times", what = what, times = times),
        };
        self.0.iter().map(line).collect()
    }
}

/// A page on its way out. Automatic colours are settled, as no other program has them.
#[derive(Clone)]
pub struct Leaf {
    pub name: String,
    pub paper: Paper,
    /// The colour of the paper, and what stands in for automatic colours on it.
    pub fill: u32,
    pub ink: u32,
    pub objects: Vec<Arc<Object>>,
    pub stack: Stack,
    pub tint: Tint,
}

impl Leaf {
    /// The page without its hidden layers, for files that hold no more than what shows.
    pub fn shown(&self, notes: &mut Notes) -> Self {
        let mut leaf = self.clone();
        leaf.stack.settle(&mut leaf.objects);
        for layer in self.stack.all.iter().filter(|layer| layer.hidden) {
            if !leaf.stack.on(&leaf.objects, layer.id).is_empty() {
                notes.add(tr!("infinity.a_hidden_layer_was_left_out"));
            }
        }
        if std::mem::take(&mut leaf.tint) != Tint::None {
            notes.add(tr!("infinity.the_color_of_a_page_was_left_out"));
        }
        if leaf.objects.iter().any(|o| o.marked()) {
            notes.add(tr!("infinity.hidden_things_became_a_marker"));
        }
        if leaf.objects.iter().any(|o| o.folded()) {
            notes.add(tr!("infinity.a_collapsed_branch_was_left_out"));
        }
        leaf.objects = self.stack.shown(&leaf.objects);
        leaf.stack.all.retain(|layer| !layer.hidden);
        if leaf.stack.all.is_empty() {
            leaf.stack = Stack::default();
        }
        leaf.stack.active = leaf.stack.active().id;
        leaf
    }

    /// The page for a program without layers: what shows, each object with the look of its layer.
    pub fn flat(&self, notes: &mut Notes) -> Self {
        let mut leaf = self.shown(notes);
        let (stack, all) = (std::mem::take(&mut leaf.stack), &leaf.objects);
        let mut objects = Vec::new();
        for layer in &stack.all {
            let own = stack.on(all, layer.id);
            if let Some(own) = layers::levelled(layer, own) {
                objects.extend(own);
            } else {
                notes.add(tr!("infinity.things_on_a_see_through_layer_now"));
                objects.extend(own.iter().map(|o| layers::given(layer, o)));
            }
        }
        if all.first().map(|o| o.layer) != all.last().map(|o| o.layer) {
            notes.add(tr!("infinity.its_layers_became_one_in_the_same"));
        }
        leaf.objects = objects;
        leaf.stack.settle(&mut leaf.objects);
        leaf
    }
}

/// What to put in a file for Excalidraw or tldraw.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Whether to add what only Mugen understands, so the file comes back as it was.
    pub keep: bool,
    /// Whether the paper goes along.
    pub paper: bool,
}

/// Objects drawn beforehand, by id, for what a format can only hold as a picture: the picture and
/// the upright box it fills.
pub type Drawn = HashMap<u64, (Arc<Picture>, [f64; 4])>;

/// Reads a file. `name` is what to call its page if it does not say.
pub fn read(kind: Kind, bytes: &[u8], name: &str) -> Result<Brought, Refused> {
    if bytes.len() as u64 > MOST_BYTES {
        return Err(Refused::Huge);
    }
    progress::tell(Doing::Unpacking, 0, 0);
    match kind {
        Kind::Excalidraw => excalidraw::read(bytes, name),
        Kind::Tldraw => tldraw::read(bytes, name),
        Kind::Pdf => pdf::read(bytes, name),
        Kind::PowerPoint => pptx::read(bytes, name),
        Kind::Markdown | Kind::Mermaid => crate::formats::markdown::open(bytes, name, kind),
    }
}

/// What a file looks like from outside: its first page, without the work for the others where the
/// format allows that. Also tells how many pages there are.
pub fn peek(kind: Kind, bytes: &[u8], name: &str) -> Result<(Brought, usize), Refused> {
    match kind {
        Kind::Pdf if bytes.len() as u64 <= MOST_BYTES => pdf::read_first(bytes, name, 1),
        Kind::PowerPoint if bytes.len() as u64 <= MOST_BYTES => pptx::read_first(bytes, name, 1),
        _ => read(kind, bytes, name).map(|brought| {
            let count = brought.sheets.len();
            (brought, count)
        }),
    }
}

/// Writes pages into one file, and tells what the format could not hold. `None` if they hold
/// something that cannot be written down.
pub fn write(
    kind: Kind,
    leaves: &[Leaf],
    options: Options,
    drawn: &Drawn,
) -> Option<(Vec<u8>, Notes)> {
    match kind {
        Kind::Excalidraw => excalidraw::write(leaves, options, drawn),
        Kind::Tldraw => tldraw::write(leaves, options, drawn),
        // The pages of a PDF go through `print_layout` first, and the others are not written.
        Kind::Pdf | Kind::Markdown | Kind::Mermaid | Kind::PowerPoint => None,
    }
}

#[cfg(test)]
pub mod tests;
