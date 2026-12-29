//! A board that is or was shared, as the part of it that everybody has. Its edits are kept by what
//! they did instead of by where, so each can be taken back after others have changed the board.

use super::camera::Camera;
use super::history::Edit;
use super::{Canvas, Page};
use crate::object::{self, Guard, Object};
use crate::pages::layers::Stack;
use crate::together;
use crate::together::shared_document::{self, Doc, Sheet, relayered, repapered};
use crate::tools::Work;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

/// The note that something stands in for, where that is now.
pub(super) fn uncovered(
    cover: &Object,
    hidden: &HashMap<u64, Arc<Object>>,
) -> Option<Arc<Object>> {
    let mut real = hidden.get(&cover.id)?.clone();
    if real.layer != cover.layer {
        Arc::make_mut(&mut real).layer = cover.layer;
    }
    Some(real)
}

impl Canvas {
    /// The board without anything that is only being tried. What has not changed since `base` is
    /// the same there and here.
    pub fn doc(&self, base: Option<&Doc>) -> Doc {
        let sheet = |page: &Page| {
            let id = page.id as u64;
            let own = |at: usize| at == page.id;
            let paper = self.trying.as_ref().filter(|(at, _)| own(*at));
            let paper = paper.map_or(page.paper, |(_, before)| *before);
            let trying = self.trying_stack.as_ref().filter(|(at, _)| own(*at));
            let layers = trying.map_or(&page.stack.all, |(_, before)| &before.all);
            let had = base.and_then(|base| base.sheet(id));
            if let Some(had) = had
                && (had.version, &had.name, had.paper, had.tint, &had.talk)
                    == (page.version, &page.name, paper, page.tint, &page.talk)
                && had.layers == *layers
            {
                return had.clone();
            }
            Arc::new(Sheet {
                id,
                // What is being tried has the page's version, and may stay.
                version: if trying.is_some() {
                    object::fresh()
                } else {
                    page.version
                },
                name: page.name.clone(),
                paper,
                tint: page.tint,
                talk: page.talk.clone(),
                layers: layers.clone(),
                objects: page.objects.clone(),
            })
        };
        Doc {
            pages: self.pages.iter().map(sheet).collect(),
            template: self.template,
        }
    }

    /// From here on edits are kept by what they did. Those before went by places in lists that
    /// others are about to change.
    pub fn share(&mut self) {
        self.done.clear();
        self.undone.clear();
        self.shared = Some(self.doc(None));
    }

    /// What was just done to a shared board, and what does the opposite, or nothing if that may not
    /// be.
    pub(super) fn made(&mut self, base: Doc) -> Option<Edit> {
        let now = self.doc(Some(&base));
        let ops = base.delta(&now);
        let count = ops.len();
        let done = together::made(self, ops);
        let back = if done.len() == count {
            now.delta(&base)
        } else {
            base.with(&done).delta(&base)
        };
        self.shared = Some(now);
        (!done.is_empty()).then(|| Edit::Shared {
            page: self.active_page_id(),
            done,
            back,
        })
    }

    /// Takes back what somebody did here, and leaves what others have done since.
    pub(super) fn turn(&mut self, page: usize, done: Vec<shared_document::Op>, back: Vec<shared_document::Op>) -> Edit {
        self.select_page(page);
        let now = self.doc(self.shared.as_ref());
        let ops = together::made(self, shared_document::turn(&now, &done, &back));
        if ops.is_empty() {
            self.say(tr!("canvas.shared.somebody_else_has_changed_that_since"));
            return Edit::Shared {
                page,
                done: back,
                back: done,
            };
        }
        let next = now.with(&ops);
        let back = next.delta(&now);
        self.take(&next);
        self.select_page(page);
        Edit::Shared {
            page,
            done: ops,
            back,
        }
    }

    /// Has changes that the room did not take on a frozen board wait for Redo instead.
    pub fn put_off(&mut self, ops: &[shared_document::Op]) {
        let base = self.doc(self.shared.as_ref());
        let next = base.with(ops);
        let back = base.delta(&next);
        if back.is_empty() {
            return;
        }
        // The same edits, which seemed to be done here, cannot be taken back as well.
        let objects = |op: &shared_document::Op| match op {
            shared_document::Op::Objects { drop, put, .. } => {
                let put = put.iter().map(|(object, _)| (object.id, object.rev));
                put.chain(drop.iter().map(|id| (*id, 0))).collect()
            }
            _ => Vec::new(),
        };
        let gone: Vec<(u64, u64)> = ops.iter().flat_map(objects).collect();
        self.done.retain(|edit| match edit {
            Edit::Shared { done, .. } => {
                !(done.iter().flat_map(objects)).any(|one| gone.contains(&one))
            }
            _ => true,
        });
        self.undone.push(Edit::Shared {
            page: self.active_page_id(),
            done: next.delta(&base),
            back,
        });
    }

    /// Takes off what a session has laid on the objects, once it is over. What stood in for a note
    /// becomes the note, as far as it is known here. Returns whether any is lost.
    pub fn unguard(&mut self, hidden: &HashMap<u64, Arc<Object>>) -> bool {
        let guarded = |o: &Arc<Object>| o.guard != Guard::None;
        if !self.pages.iter().any(|page| page.objects.iter().any(guarded)) {
            return false;
        }
        let mut next = self.doc(self.shared.as_ref());
        let mut lost = false;
        for sheet in &mut next.pages {
            if !sheet.objects.iter().any(guarded) {
                continue;
            }
            let sheet = Arc::make_mut(sheet);
            sheet.version = object::fresh();
            let all = std::mem::take(&mut sheet.objects).into_iter();
            sheet.objects = all
                .filter_map(|object| match object.guard {
                    Guard::None => Some(object),
                    Guard::Host => Some(object.with(|o| o.guard = Guard::None)),
                    Guard::Cover => {
                        let real = uncovered(&object, hidden);
                        lost |= real.is_none();
                        real
                    }
                })
                .collect();
        }
        if self.shared.is_some() {
            self.take(&next);
        } else {
            for (page, sheet) in self.pages.iter_mut().zip(next.pages) {
                page.objects.clone_from(&sheet.objects);
                page.version = sheet.version;
            }
        }
        lost
    }

    /// The camera that shows an area of the board, as large as the controls leave room for.
    pub fn aimed(&self, [l, t, r, b]: [f64; 4]) -> Camera {
        let free = crate::interface::layout::free(self, self.viewport()).map(f64::from);
        let size = [free[2] - free[0], free[3] - free[1]].map(|v| v.max(1.0));
        let zoom = (size[0] / (r - l)).min(size[1] / (b - t));
        let zoom = zoom.clamp(super::camera::MIN_ZOOM, super::camera::MAX_ZOOM);
        let middle = [(l + r) / 2.0, (t + b) / 2.0];
        let origin = [0, 1].map(|i| free[i] + size[i] / 2.0 - middle[i] * zoom);
        (origin, zoom)
    }

    /// Where the camera is on its way to, or is.
    pub fn headed(&self) -> Camera {
        let camera = self.camera();
        self.glide.as_ref().map_or(camera, |glide| glide.end(camera))
    }

    pub fn go_to(&mut self, to: Camera, glides: bool) {
        if glides {
            self.glide_to(to);
        } else {
            self.glide = None;
            self.set_camera(to);
        }
    }

    /// Whether something in the hand counts on the board staying as it is. It is let go of soon.
    pub fn engaged(&self) -> bool {
        self.sidebar.lifting()
            || self.layers.lifting()
            || matches!(
                self.work,
                Work::Erase(_)
                    | Work::Select(_)
                    | Work::Crop(_)
                    | Work::Border(_)
                    | Work::Data(_)
                    | Work::Graph(_)
            )
    }

    /// Makes the board what everybody has. The camera, the open page and layer and what is selected
    /// stay as far as they can, and so does whatever is being changed here right now.
    pub fn take(&mut self, next: &Doc) {
        let mut changed = self.template != next.template
            || self.pages.len() != next.pages.len()
            || (self.pages.iter().zip(&next.pages)).any(|(a, b)| a.id as u64 != b.id);
        for sheet in &next.pages {
            match self.page_index(sheet.id as usize) {
                Some(index) => changed |= self.take_sheet(index, sheet),
                None => {
                    let page = self.page_of(sheet);
                    self.pages.push(page);
                    self.next_id += 1;
                }
            }
        }
        if !changed {
            return;
        }
        let place = |page: &Page| next.pages.iter().position(|s| s.id == page.id as u64);
        if place(self.page()).is_none() {
            // Somebody deleted it. The next page takes over, or the previous one.
            let near = |i: &usize| (i.abs_diff(self.active), Reverse(*i));
            let left = (0..self.pages.len()).filter(|i| place(&self.pages[*i]).is_some());
            let Some(near) = left.min_by_key(near) else {
                return;
            };
            self.editing = None;
            self.cancel_work();
            self.trying = None;
            self.trying_stack = None;
            // A name that was being typed is still an edit of its own.
            self.shared = Some(self.doc(None));
            self.activate(near);
        }
        let active = self.active_page_id();
        self.pages.retain(|page| place(page).is_some());
        self.pages.sort_by_key(place);
        self.active = self.page_index(active).unwrap_or(0);
        self.template = next.template;
        self.let_go();
        self.edits += 1;
        self.shared = Some(self.doc(Some(next)));
    }

    fn page_of(&self, sheet: &Sheet) -> Page {
        let mut page = Page::new(sheet.id as usize, sheet.paper);
        page.name.clone_from(&sheet.name);
        page.tint = sheet.tint;
        page.talk.clone_from(&sheet.talk);
        page.stack = Stack::of(sheet.layers.clone(), sheet.layers.len() - 1);
        page.objects.clone_from(&sheet.objects);
        page.version = sheet.version;
        self.frame(&mut page);
        page
    }

    /// Has the camera show all of a page that nobody has looked at here.
    pub(super) fn frame(&self, page: &mut Page) {
        let shown = page.paper.sheet().or_else(|| object::extent(&page.shown()));
        if let Some(rect) = shown {
            (page.origin, page.zoom) = self.framing(rect, self.viewport());
        }
    }

    /// Returns whether that changed anything.
    fn take_sheet(&mut self, index: usize, sheet: &Sheet) -> bool {
        let page = &mut self.pages[index];
        let named =
            page.name != sheet.name || page.tint != sheet.tint || page.talk != sheet.talk;
        page.tint = sheet.tint;
        page.talk.clone_from(&sheet.talk);
        page.name.clone_from(&sheet.name);
        let own = |at: &usize| *at == page.id;
        let trying = self.trying.as_mut().filter(|(at, _)| own(at));
        let paper = match trying {
            Some((_, before)) => {
                let tried = repapered(&sheet.paper, before, &page.paper);
                *before = sheet.paper;
                tried.unwrap_or(sheet.paper)
            }
            None => sheet.paper,
        };
        let papered = page.paper != paper;
        if papered {
            page.paper = paper;
            if index == self.active {
                self.tide = None;
            }
        }
        let trying = self.trying_stack.as_mut().filter(|(at, _)| own(at));
        let tried = trying.is_some();
        let layers = match trying {
            Some((_, before)) => {
                let layer =
                    |now: &crate::pages::layers::Layer| match (before.get(now.id), page.stack.get(now.id))
                    {
                        (Some(from), Some(to)) => relayered(now, from, to),
                        _ => now.clone(),
                    };
                let layers = sheet.layers.iter().map(layer).collect();
                before.all.clone_from(&sheet.layers);
                layers
            }
            None => sheet.layers.clone(),
        };
        let alike = page.stack.all == layers
            && page.objects.len() == sheet.objects.len()
            && (page.objects.iter().zip(&sheet.objects))
                .all(|(a, b)| a.id == b.id && a.rev == b.rev && a.layer == b.layer);
        if alike {
            return named || papered;
        }
        // The one under it takes over from a layer that is gone.
        let at = page.stack.at(page.stack.active).unwrap_or(0);
        let there = layers
            .iter()
            .position(|layer| layer.id == page.stack.active);
        page.stack = Stack::of(layers, there.unwrap_or(at.saturating_sub(1)));
        let before = std::mem::replace(&mut page.objects, sheet.objects.clone());
        page.version = if tried {
            object::fresh()
        } else {
            sheet.version
        };
        if index == self.active {
            self.morph = None;
            self.tries += 1;
            if let Some(list) = &mut self.preview {
                *list = shared_document::rebased(list, &before, &page.objects);
                page.stack.settle(list);
            }
        }
        true
    }

    /// The board as somebody who joins sees it first.
    pub fn joined(&self, doc: &Doc) -> crate::file::Board {
        crate::file::Board {
            pages: doc.pages.iter().map(|sheet| self.page_of(sheet)).collect(),
            active: 0,
            next: doc.pages.len() + 1,
            template: doc.template,
        }
    }
}
