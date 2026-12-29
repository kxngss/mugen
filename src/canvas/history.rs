//! Undo and redo: what an edit is, how it is recorded and how it is flipped.

use super::Canvas;
use super::Page;
use crate::object::{self, Object};
use crate::pages::layers::Stack;
use crate::pages::page_tint::Tint;
use crate::pages::pages_bar;
use crate::pages::paper::Paper;
use crate::pages::present::Talk;
use crate::together;
use crate::together::shared_document::Op;
use crate::tools::shapes;
use std::sync::Arc;

/// Something undo and redo can flip. Whatever is off the board waits in here, moved, not cloned.
pub(super) enum Edit {
    /// Part of a page's objects: `len` of them from `start` on trade places with `other`.
    Objects {
        page: usize,
        start: usize,
        len: usize,
        other: Vec<Arc<Object>>,
    },
    /// Pages added at these places in the order, the first one first, or `removed` from there.
    /// Taking them away returns to page `back`.
    Pages {
        at: Vec<usize>,
        removed: Vec<Page>,
        back: usize,
    },
    /// All that is on these pages trades places with this, while `page` shows.
    Cleared {
        page: usize,
        others: Vec<(usize, Vec<Arc<Object>>)>,
    },
    /// A page's layers, and with them its objects if those changed too.
    Layers {
        page: usize,
        other: Stack,
        objects: Option<Vec<Arc<Object>>>,
    },
    Rename {
        page: usize,
        other: String,
    },
    Tint {
        page: usize,
        other: Tint,
    },
    Talk {
        page: usize,
        other: Talk,
    },
    Move {
        page: usize,
        other: usize,
    },
    /// Settings of one page, or of every page that was brought in line with `page`.
    Paper {
        page: usize,
        others: Vec<(usize, Paper)>,
        /// The settings new pages start with, if they changed too.
        template: Option<Paper>,
    },
    /// Anything on a board that is or was shared, by what it did and what does the opposite.
    Shared {
        page: usize,
        done: Vec<Op>,
        back: Vec<Op>,
    },
}

impl Canvas {
    pub(super) fn record(&mut self, edit: Edit) {
        self.edits += 1;
        self.notice = None;
        let edit = match self.shared.take() {
            Some(base) => self.made(base),
            None => Some(edit),
        };
        if let Some(edit) = edit {
            self.done.push(edit);
            self.undone.clear();
        }
    }

pub fn can_undo(&self) -> bool {
        self.busy() || !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.busy() && !self.undone.is_empty()
    }

/// Takes back the last edit, showing its page. A stroke still being drawn is the last edit.
    pub fn undo(&mut self) {
        // A held row keeps the page order until it is dropped.
        if self.sidebar.lifting() || self.layers.lifting() || together::halted(self) {
            return;
        }
        // Of an outline clicked point by point, the last point goes first.
        if shapes::back(self) {
            return;
        }
        pages_bar::settle(self);
        self.settle_paper();
        let (busy, edits) = (self.busy(), self.done.len());
        self.finish_work();
        self.notice = None;
        // A gesture that has changed nothing yet is all there was to take back.
        if busy && self.done.len() == edits {
            return;
        }
        if let Some(edit) = self.done.pop() {
            self.edits += 1;
            let edit = self.flip(edit);
            self.undone.push(edit);
        }
    }

    /// Repeats the last undone edit, showing its page. Waits for a stroke being drawn.
    pub fn redo(&mut self) {
        if self.sidebar.lifting()
            || self.layers.lifting()
            || self.live.is_some()
            || !self.work.is_none()
            || together::halted(self)
        {
            return;
        }
        pages_bar::settle(self);
        self.settle_paper();
        self.finish_work();
        self.notice = None;
        if let Some(edit) = self.undone.pop() {
            self.edits += 1;
            let edit = self.flip(edit);
            self.done.push(edit);
        }
    }

    /// Reverses `edit` and returns what reverses it again.
    pub(super) fn flip(&mut self, edit: Edit) -> Edit {
        match edit {
            Edit::Objects {
                page,
                start,
                len,
                other,
            } => {
                self.select_page(page);
                let page_now = &mut self.pages[self.active];
                let back = other.len();
                let other = page_now.objects.splice(start..start + len, other).collect();
                page_now.version = object::fresh();
                let len = back;
                Edit::Objects {
                    page,
                    start,
                    len,
                    other,
                }
            }
            Edit::Pages { at, removed, back } => {
                let removed = if removed.is_empty() {
                    self.take_pages(&at, back)
                } else {
                    for (&index, page) in at.iter().zip(removed) {
                        self.pages.insert(index, page);
                        if index <= self.active {
                            self.active += 1;
                        }
                    }
                    self.activate(at[0]);
                    Vec::new()
                };
                Edit::Pages { at, removed, back }
            }
            Edit::Paper {
                page,
                others,
                template,
            } => {
                self.select_page(page);
                let others = others
                    .into_iter()
                    .map(|(id, paper)| (id, self.swap_paper(id, paper)))
                    .collect();
                Edit::Paper {
                    page,
                    others,
                    template: template.map(|paper| std::mem::replace(&mut self.template, paper)),
                }
            }
            Edit::Cleared { page, mut others } => {
                self.select_page(page);
                for (id, objects) in &mut others {
                    if let Some(i) = self.page_index(*id) {
                        std::mem::swap(&mut self.pages[i].objects, objects);
                        self.pages[i].version = object::fresh();
                    }
                }
                Edit::Cleared { page, others }
            }
            Edit::Layers {
                page,
                other,
                objects,
            } => {
                self.select_page(page);
                let now = &mut self.pages[self.active];
                let other = std::mem::replace(&mut now.stack, other);
                let objects = objects.map(|list| std::mem::replace(&mut now.objects, list));
                now.version = object::fresh();
                self.let_go();
                Edit::Layers {
                    page,
                    other,
                    objects,
                }
            }
            Edit::Rename { page, other } => {
                self.select_page(page);
                let other = std::mem::replace(&mut self.pages[self.active].name, other);
                Edit::Rename { page, other }
            }
            Edit::Tint { page, other } => {
                self.select_page(page);
                let other = std::mem::replace(&mut self.pages[self.active].tint, other);
                Edit::Tint { page, other }
            }
            Edit::Talk { page, other } => {
                self.select_page(page);
                let other = std::mem::replace(&mut self.pages[self.active].talk, other);
                Edit::Talk { page, other }
            }
            Edit::Move { page, other } => {
                let from = self.reorder(page, other);
                self.select_page(page);
                Edit::Move {
                    page,
                    other: from.unwrap_or(other),
                }
            }
            Edit::Shared { page, done, back } => self.turn(page, done, back),
        }
    }
}
