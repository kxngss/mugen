//! Pages of the board on the sheets they come out on. The preview shows these and files are written
//! from them. For another program's format a page goes through that format first, so the preview has
//! what is left of it.

use super::choices::{Choices, Format};
use crate::canvas::{Canvas, Page as BoardPage};
use crate::formats::pdf::Page;
use crate::formats::print_layout::{self, Drawing, Plate};
use crate::formats::scene::Painter;
use crate::formats::{self, Leaf, Notes, Options, Sheet};
use crate::interface::theme::Theme;
use crate::object::Object;
use crate::object::data::rgb;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A page of the board as it is now, for any thread.
#[derive(Clone)]
pub struct Source {
    pub id: usize,
    pub version: u64,
    pub leaf: Arc<Leaf>,
}

pub fn sources(c: &Canvas) -> Vec<Source> {
    let source = |page: &BoardPage| Source {
        id: page.id,
        version: page.version,
        leaf: Arc::new(leaf(Sheet {
            name: page.name.clone(),
            paper: page.paper,
            objects: page.objects.clone(),
            stack: page.stack.clone(),
            tint: page.tint,
            talk: Default::default(),
        })),
    };
    c.pages().iter().map(source).collect()
}

/// The colours a page has when it is open.
fn theme(sheet: &crate::pages::paper::Paper) -> Theme {
    Theme::on(sheet.fill(&Theme::default()), sheet.infinite)
}

pub fn leaf(sheet: Sheet) -> Leaf {
    let Sheet {
        name,
        paper,
        objects,
        stack,
        tint,
        talk: _,
    } = sheet;
    let theme = theme(&paper);
    Leaf {
        name,
        fill: rgb(paper.fill(&theme)),
        ink: rgb(paper.ink(&theme)),
        paper,
        objects,
        stack,
        tint,
    }
}

/// `leaf` with only the objects that go along.
pub fn thinned(leaf: &Leaf, choices: &Choices) -> Leaf {
    let mut leaf = leaf.clone();
    leaf.objects.retain(|object| choices.takes(object));
    leaf
}

/// What a page looks like as steps depends on this and on nothing else.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    page: (usize, u64),
    grey: bool,
    /// The format it goes through, with what makes a difference there.
    through: Option<(Format, [bool; 7], [bool; 2], u64)>,
}

struct Made {
    leaf: Arc<Leaf>,
    drawing: Drawing,
    theme: Theme,
    notes: Notes,
}

pub struct Layer {
    pub painter: Painter,
    made: HashMap<Key, Made>,
}

/// One sheet: which page it is of, and which of that page's sheets.
pub struct Laid {
    pub page: usize,
    pub nth: usize,
    pub of: usize,
    pub sheet: Page,
}

impl Layer {
    pub fn new() -> Self {
        Self {
            painter: Painter::new(),
            made: HashMap::new(),
        }
    }

    /// All sheets of all pages. Those that are `picked` are numbered and have a say in the notes.
    /// `step` hears of every page that is done. `None` if it was stopped.
    pub fn lay(
        &mut self,
        sources: &[Source],
        picked: &[bool],
        choices: &Choices,
        stop: &AtomicBool,
        mut step: impl FnMut(&[Laid]),
    ) -> Option<(Vec<Laid>, Notes)> {
        let press = choices.press();
        let mut notes = Notes::default();
        let mut all = Vec::new();
        let mut inks = Vec::new();
        let mut used = Vec::new();
        for (page, source) in sources.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let on = picked.get(page) == Some(&true);
            let key = self.make(source, choices, stop);
            let Some(made) = self.made.get(&key) else {
                return None;
            };
            let plate = Plate {
                leaf: &made.leaf,
                drawing: &made.drawing,
                theme: &made.theme,
            };
            let mut own = made.notes.clone();
            let mute = choices.format == Format::Pdf || choices.format.is_picture();
            let heard = |o: &Arc<Object>| o.sound().is_some() && choices.takes(o);
            if mute && made.leaf.objects.iter().any(heard) {
                own.add(tr!("export.layer.a_sound_became_a_still_picture"));
            }
            let sheets = print_layout::sheets(&plate, &press, &mut own);
            if on {
                notes.extend(own);
            }
            let of = sheets.len();
            for (nth, sheet) in sheets.into_iter().enumerate() {
                inks.push(made.leaf.ink);
                all.push(Laid {
                    page,
                    nth,
                    of,
                    sheet,
                });
            }
            used.push(key);
            step(&all);
        }
        // Whatever was drawn for other choices is not kept.
        self.made.retain(|key, _| used.contains(key));

        // Numbers count what comes out.
        let on = |laid: &Laid| picked.get(laid.page) == Some(&true);
        let inks: Vec<u32> = (all.iter().zip(inks))
            .filter_map(|(laid, ink)| on(laid).then_some(ink))
            .collect();
        let mut out = Vec::new();
        for laid in all.iter_mut().filter(|laid| on(laid)) {
            let empty = Page {
                name: String::new(),
                size: [0.0; 2],
                trim: None,
                items: Vec::new(),
                board: None,
            };
            out.push(std::mem::replace(&mut laid.sheet, empty));
        }
        print_layout::number(&mut self.painter, &mut out, &press, &inks);
        let mut out = out.into_iter();
        for laid in all.iter_mut().filter(|laid| on(laid)) {
            laid.sheet = out.next()?;
        }
        Some((all, notes))
    }

    fn make(&mut self, source: &Source, choices: &Choices, stop: &AtomicBool) -> Key {
        let format = choices.format;
        let through = matches!(format, Format::Excalidraw | Format::Tldraw).then(|| {
            let flags = [choices.paper, choices.effects];
            (format, choices.kinds, flags, choices.dpi.to_bits())
        });
        let key = Key {
            page: (source.id, source.version),
            grey: choices.press().grey,
            through,
        };
        if self.made.contains_key(&key) {
            return key;
        }
        let (leaf, notes) = match key.through {
            Some(_) => self.through(&source.leaf, choices, stop),
            None if format == Format::Mugen => {
                (Arc::new(thinned(&source.leaf, choices)), Notes::default())
            }
            None => {
                let mut notes = Notes::default();
                (Arc::new(source.leaf.shown(&mut notes)), notes)
            }
        };
        let drawing = print_layout::drawing(&mut self.painter, &leaf, key.grey);
        let made = Made {
            theme: theme(&leaf.paper),
            leaf,
            drawing,
            notes,
        };
        // Which kinds go along makes no difference to a PDF's steps, but does to a board's.
        if format == Format::Mugen {
            self.made.remove(&key);
        }
        // One that was stopped may lack pictures.
        if !stop.load(Ordering::Relaxed) {
            self.made.insert(key.clone(), made);
        }
        key
    }

    /// A page as it is once it has been in another program's file.
    fn through(&mut self, leaf: &Leaf, choices: &Choices, stop: &AtomicBool) -> (Arc<Leaf>, Notes) {
        let mut lost = Notes::default();
        let mut own = [thinned(leaf, choices).flat(&mut lost)];
        let drawn = print_layout::pictures(&mut self.painter, &own, choices.effects, choices.dpi, stop);
        let options = Options {
            keep: false,
            ..choices.options()
        };
        let back = choices.format.kind().and_then(|kind| {
            let (bytes, notes) = formats::write(kind, &own, options, &drawn)?;
            let brought = formats::read(kind, &bytes, &leaf.name).ok()?;
            Some((brought.sheets.into_iter().next()?, notes))
        });
        let [own] = &mut own;
        match back {
            Some((sheet, notes)) => {
                lost.extend(notes);
                let name = leaf.name.clone();
                (Arc::new(self::leaf(Sheet { name, ..sheet })), lost)
            }
            // An empty page has nothing to read back.
            None => (Arc::new(own.clone()), lost),
        }
    }
}
