//! The pages of the board: adding, showing, renaming, reordering, clearing and deleting them.

use super::Canvas;
use super::Page;
use super::Views;
use super::history::Edit;
use crate::app_settings::Set;
use crate::canvas::page_morph::{Morph, Strand};
use crate::formats::Sheet;
use crate::object::text::parts::Parts;
use crate::object::{self, Guard, Object};
use crate::pages::page_tint::Tint;
use crate::pages::paper::Paper;
use crate::pages::paper_shader::Tide;
use crate::pages::present::Talk;
use crate::together;
use crate::tools::{convert_speech, math};
use std::sync::Arc;

impl Canvas {
    /// A page with the next number.
    fn blank_page(&mut self, paper: Paper) -> Page {
        let mut page = Page::new(self.next_id, paper);
        self.next_id += 1;
        // Others count on by themselves, so that number does not tell one page from theirs.
        if self.shared.is_some() {
            page.id = object::fresh() as usize;
        }
        page
    }

    pub fn add_page(&mut self) {
        let back = self.active_page_id();
        let index = self.pages.len();
        let mut page = self.blank_page(self.template);
        if let Some(sheet) = page.paper.sheet() {
            (page.origin, page.zoom) = self.framing(sheet, self.viewport());
        }
        self.pages.push(page);
        self.activate(index);
        self.record(Edit::Pages {
            at: vec![index],
            removed: Vec::new(),
            back,
        });
    }

    /// Adds pages from another file after the ones here, as one step, and opens the first.
    pub fn bring(&mut self, sheets: Vec<Sheet>) {
        let (back, index, count) = (self.active_page_id(), self.pages.len(), sheets.len());
        if count == 0 {
            return;
        }
        let mut ids = Vec::new();
        for sheet in sheets {
            let mut page = self.blank_page(sheet.paper);
            ids.push(page.id as u64);
            if !sheet.name.trim().is_empty() {
                page.name = sheet.name;
            }
            (page.tint, page.talk) = (sheet.tint, sheet.talk);
            (page.objects, page.stack) = (sheet.objects, sheet.stack);
            page.stack.settle(&mut page.objects);
            page.version = object::fresh();
            self.frame(&mut page);
            self.pages.push(page);
        }
        // Links among them go by their places until here.
        for object in self.pages[index..].iter_mut().flat_map(|page| &mut page.objects) {
            if object.link.is_some() || object.parts().is_some_and(Parts::linked) {
                let to = |at: u64| ids.get(usize::try_from(at).ok()?).copied();
                *object = object.with(|o| o.relink(|link| link.repaged(to)));
            }
        }
        self.activate(index);
        self.record(Edit::Pages {
            at: (index..index + count).collect(),
            removed: Vec::new(),
            back,
        });
    }

    pub fn select_page(&mut self, id: usize) {
        if let Some(index) = self.page_index(id) {
            self.activate(index);
        }
    }

    /// Opens a page out of sight, so it is there at once instead of flying in.
    pub fn show_page(&mut self, id: usize) {
        self.select_page(id);
        self.morph = None;
        self.tide = None;
    }

    /// Makes the window one view for presenting. Gives what `leave_stage` puts back.
    pub fn set_stage(&mut self) -> Views {
        if let Some(glide) = self.glide.take() {
            self.set_camera(glide.end(self.camera()));
        }
        Views {
            cameras: self.pages.iter().map(|page| (page.id, (page.origin, page.zoom))).collect(),
            split: self.split.take(),
        }
    }

    pub fn leave_stage(&mut self, views: Views) {
        for (id, camera) in views.cameras {
            if let Some(index) = self.page_index(id) {
                (self.pages[index].origin, self.pages[index].zoom) = camera;
            }
        }
        self.split = views.split;
        self.glide = None;
        self.morph = None;
        self.tide = None;
    }

    /// Lays a page out as a slide.
    pub fn frame_slide(&mut self, index: usize) {
        let view = crate::pages::present::framed(&self.pages[index], self.viewport());
        (self.pages[index].origin, self.pages[index].zoom) = (view.origin, view.zoom);
    }

pub(super) fn activate(&mut self, index: usize) {
        if index == self.active {
            return;
        }
        self.finish_work();
        math::put_down(self);
        convert_speech::put_down(self);
        self.selection.clear();
        self.linking = None;
        self.picking_code = None;
        self.settle_paper();
        self.sidebar.menu = None;
        crate::pages::layers::panel::settle(self);
        self.layers.forget();
        self.drag_mode = None;
        self.glide = None;
        self.dir = if index > self.active { 1.0 } else { -1.0 };
        self.leave();
        self.solo = false;
        self.active = index;
    }

    /// The active page's lines as they sit on screen, and the colours of those that have one.
    pub(super) fn threads(&self) -> Vec<Strand> {
        let (origin, zoom) = self.camera();
        let ink = self.paper().ink(&self.theme);
        self.page()
            .objects
            .iter()
            .filter(|o| self.shows(o))
            .flat_map(|o| {
                let color = o.color(ink);
                let tint = (color != ink).then_some(color);
                o.lines().into_iter().map(move |mut thread| {
                    for [x, y, r] in &mut thread {
                        (*x, *y, *r) = (origin[0] + *x * zoom, origin[1] + *y * zoom, *r * zoom);
                    }
                    Strand { thread, tint }
                })
            })
            .collect()
    }

    /// Holds on to what is on screen, to morph from once another page is active.
    fn leave(&mut self) {
        if self.window.get().1 {
            return;
        }
        self.tide = self
            .plays(Set::PaperPages)
            .then(|| Tide::page(self.showing(), self.dir));
        if !self.plays(Set::InkMorph) {
            self.morph = None;
            return;
        }
        self.morph_ink = self.ink_color();
        // Turning back mid-morph carries on from where the ink has got to.
        let from = match &self.morph {
            Some(morph) => morph.threads(|| self.threads()),
            None => self.threads(),
        };
        self.morph_from = (self.seen(), self.camera());
        self.morph = Some(Morph::new(from));
    }

/// Takes everything within reach off the page, as one edit. What is on hidden and locked
    /// layers stays.
    pub fn clear_page(&mut self) {
        self.finish_work();
        self.cropping = None;
        self.selection.clear();
        let stays = (self.objects().iter()).filter(|o| !self.reaches(o) || together::held(self, o));
        self.commit_objects(stays.cloned().collect());
    }

    /// Takes everything within reach off every page, as one edit. The pages themselves stay.
    pub fn clear_all(&mut self) {
        self.finish_work();
        self.cropping = None;
        self.selection.clear();
        self.preview = None;
        let stays = |page: &Page| {
            let open = page.id == self.active_page_id();
            let free = |o: &Arc<Object>| match page.stack.get(o.layer) {
                _ if o.guard == Guard::Cover || together::held(self, o) => false,
                Some(_) if open => self.reaches(o),
                Some(layer) => !layer.hidden && !layer.locked,
                None => true,
            };
            let stays = page.objects.iter().filter(|o| !free(o));
            stays.cloned().collect::<Vec<_>>()
        };
        let all = self.pages.iter().map(|page| (page, stays(page)));
        let others: Vec<_> = all
            .filter(|(page, stays)| stays.len() < page.objects.len())
            .map(|(page, stays)| (page.id, stays))
            .collect();
        if others.is_empty() {
            return;
        }
        let page = self.active_page_id();
        let edit = self.flip(Edit::Cleared { page, others });
        self.record(edit);
        self.tell_gone(
            [tr!("canvas.cleared"), tr!("canvas.clearing")],
            tr!("canvas.all_canvases").into(),
        );
    }

/// Moves `delta` pages along the page order, stopping at either end.
    pub fn step_page(&mut self, delta: isize) {
        if let Some(index) = self.active.checked_add_signed(delta)
            && index < self.pages.len()
        {
            self.activate(index);
        }
    }

pub fn rename_page(&mut self, id: usize, name: &str) -> bool {
        let name = name.trim();
        let Some(index) = self.page_index(id) else {
            return false;
        };
        if name.is_empty() {
            return false;
        }
        if self.pages[index].name != name {
            let other = std::mem::replace(&mut self.pages[index].name, name.to_owned());
            self.record(Edit::Rename { page: id, other });
        }
        true
    }

    pub fn tint_page(&mut self, id: usize, tint: Tint) {
        let Some(index) = self.page_index(id) else {
            return;
        };
        if self.pages[index].tint == tint || together::barred(self) {
            return;
        }
        let other = std::mem::replace(&mut self.pages[index].tint, tint);
        self.record(Edit::Tint { page: id, other });
    }

    /// Changes what a page has for presenting it.
    pub fn talk_page(&mut self, id: usize, talk: Talk) {
        let Some(index) = self.page_index(id) else {
            return;
        };
        if self.pages[index].talk == talk || together::barred(self) {
            return;
        }
        let other = std::mem::replace(&mut self.pages[index].talk, talk);
        self.record(Edit::Talk { page: id, other });
    }

    pub fn delete_page(&mut self, id: usize) {
        let Some(index) = self.page_index(id) else {
            return;
        };
        if self.pages.len() == 1 {
            return;
        }
        if index == self.active {
            // Undoing the deletion brings this back too.
            self.finish_work();
            self.selection.clear();
        }
        let page = self.take_page(index, None);
        self.deleted_pages(vec![index], vec![page]);
    }

    /// Makes pages that were just taken off the board one edit, and says so.
    fn deleted_pages(&mut self, at: Vec<usize>, removed: Vec<Page>) {
        let name = match &removed[..] {
            [one] => format!("“{}”", one.name),
            all => tr!("canvas.count_empty_canvases", count = all.len()),
        };
        self.record(Edit::Pages {
            at,
            removed,
            back: self.active_page_id(),
        });
        self.tell_gone([tr!("canvas.deleted"), tr!("canvas.deleting")], name);
    }

/// Where the pages with nothing on them are, without the one that stays if there is no other.
    pub fn empty_pages(&self) -> Vec<usize> {
        let bare = |i: usize| {
            if i == self.active {
                self.objects().is_empty() && !self.unfinished()
            } else {
                self.pages[i].objects.is_empty()
            }
        };
        let mut all: Vec<usize> = (0..self.pages.len()).filter(|i| bare(*i)).collect();
        if all.len() == self.pages.len() {
            all.retain(|i| *i != self.active);
        }
        all
    }

    /// Deletes every page with nothing on it, as one edit, but never the last page there is.
    pub fn delete_empty(&mut self) {
        self.finish_work();
        let at = self.empty_pages();
        if at.is_empty() {
            return;
        }
        // As when one is deleted, the next page takes over from the open one, or the previous.
        let count = self.pages.len();
        let mut near = (self.active..count).chain((0..self.active).rev());
        let Some(back) = near.find(|i| !at.contains(i)).map(|i| self.pages[i].id) else {
            return;
        };
        let removed = self.take_pages(&at, back);
        self.deleted_pages(at, removed);
    }

    /// Removes the pages at these places. If one of them is active, page `back` takes over.
    pub(super) fn take_pages(&mut self, at: &[usize], back: usize) -> Vec<Page> {
        // To `back` first, so none of the others opens in between.
        if at.len() > 1 && at.contains(&self.active) {
            self.select_page(back);
        }
        let gone = at.iter().rev().map(|i| self.take_page(*i, Some(back)));
        let mut gone: Vec<Page> = gone.collect();
        gone.reverse();
        gone
    }

    /// Removes a page. If it was active, `back` takes over, else the next page, or the previous
    /// one after the last.
    fn take_page(&mut self, index: usize, back: Option<usize>) -> Page {
        self.settle_paper();
        if index == self.active {
            self.leave();
            self.solo = false;
        }
        let page = self.pages.remove(index);
        if index == self.active {
            self.drag_mode = None;
            self.glide = None;
            self.active = back
                .and_then(|id| self.page_index(id))
                .unwrap_or(index.min(self.pages.len() - 1));
            self.dir = if self.active >= index { 1.0 } else { -1.0 };
            if let Some(tide) = &mut self.tide {
                tide.dir = self.dir;
            }
        } else if index < self.active {
            self.active -= 1;
        }
        page
    }

    /// Move to a zero-based position in the final order.
    pub fn move_page(&mut self, id: usize, to: usize) {
        if let Some(other) = self.reorder(id, to) {
            self.record(Edit::Move { page: id, other });
        }
    }

    /// Moves a page and returns where it was, or `None` if nothing moved.
    pub(super) fn reorder(&mut self, id: usize, to: usize) -> Option<usize> {
        let from = self.page_index(id)?;
        if from == to || to >= self.pages.len() {
            return None;
        }
        let active = self.active_page_id();
        let page = self.pages.remove(from);
        self.pages.insert(to, page);
        self.active = self.page_index(active).unwrap();
        Some(from)
    }
}
