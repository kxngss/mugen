//! The objects and layers of the open page: reading, trying and committing changes to them.

use super::Canvas;
use super::history::Edit;
use crate::object::ink::Stroke;
use crate::object::{self, Guard, Object, shape};
use crate::pages::layers::{Layer, Stack};
use crate::together;
use crate::tools::{math, mind_map};
use std::sync::Arc;

/// Which objects boxes are of: their page and its version, and what is shown of a change to it.
pub(super) type Boxed = (usize, u64, Option<u64>);

impl Canvas {
    /// Adds a finished stroke to the active page.
    pub fn keep(&mut self, stroke: Stroke, id: u64) {
        let mut object = Object::ink(stroke);
        object.id = id;
        let object = Arc::new(object);
        let mut list = self.objects().to_vec();
        list.push(object.clone());
        self.commit_objects(list);
        math::handwriting::wrote(self, &object);
    }

    /// The page's objects as they show, with any change under way.
    pub fn objects(&self) -> &[Arc<Object>] {
        self.preview.as_deref().unwrap_or(&self.page().objects)
    }

    /// The boxes around `objects`, worked out once for each change to them.
    fn boxes(&self) -> Arc<[[f64; 4]]> {
        let page = self.page();
        let tries = self.preview.is_some().then_some(self.tries);
        let now = (page.id, page.version, tries);
        let mut kept = self.boxes.borrow_mut();
        if kept.0 != now || kept.1.len() != self.objects().len() {
            *kept = (now, self.objects().iter().map(|o| o.bounds()).collect());
        }
        kept.1.clone()
    }

    /// The objects whose box is within `slack` of a world point, the topmost first.
    pub fn near(&self, at: [f64; 2], slack: f64) -> impl Iterator<Item = &Arc<Object>> {
        let (all, boxes) = (self.objects(), self.boxes());
        let near = move |i: &usize| object::frame::close(boxes[*i], at, slack);
        (0..all.len()).rev().filter(near).map(|i| &all[i])
    }

    /// Shows a change while it is being made. `settle_objects` makes it one edit.
    pub fn try_objects(&mut self, mut list: Vec<Arc<Object>>) {
        // What is in the hand stays there.
        if self.work.is_none() {
            mind_map::layout::tidy(&mut list, &self.page().objects);
        }
        self.arrange(&mut list);
        self.morph = None;
        self.tries += 1;
        self.preview = Some(list);
    }

    /// Brings the page's objects in order after a change: lines reach what they are attached to,
    /// except on locked layers or where the host has locked them, and each layer has its own
    /// together.
    fn arrange(&self, list: &mut [Arc<Object>]) {
        let stack = self.stack();
        let locked = |o: &Object| {
            stack.get(o.layer).is_some_and(|layer| layer.locked) || together::held(self, o)
        };
        let still: Vec<_> = (list.iter().enumerate())
            .filter(|(_, o)| locked(o))
            .map(|(i, o)| (i, o.clone()))
            .collect();
        shape::follow(list, &self.page().objects, |o| self.shows(o));
        for (i, object) in still {
            list[i] = object;
        }
        stack.settle(list);
    }

    /// Records what has been shown, if it changed anything.
    pub fn settle_objects(&mut self) {
        if let Some(list) = self.preview.take() {
            self.commit_objects(list);
        }
    }

    /// Goes back to what was there before.
    pub fn drop_objects(&mut self) {
        self.tries += 1;
        self.preview = None;
    }

    /// Gives the page other objects, as one edit.
    pub fn commit_objects(&mut self, mut after: Vec<Arc<Object>>) {
        mind_map::layout::tidy(&mut after, &self.page().objects);
        self.arrange(&mut after);
        self.preview = None;
        let page = &mut self.pages[self.active];
        let before = &page.objects;
        let same = |(a, b): &(&Arc<Object>, &Arc<Object>)| a.rev == b.rev;
        let start = before.iter().zip(&after).take_while(same).count();
        if start == before.len() && start == after.len() {
            return;
        }
        let rest = before.len().min(after.len()) - start;
        let tail = before
            .iter()
            .rev()
            .zip(after.iter().rev())
            .take(rest)
            .take_while(same)
            .count();
        let other = before[start..before.len() - tail].to_vec();
        let len = after.len() - tail - start;
        page.objects = after;
        page.version = object::fresh();
        let page = page.id;
        self.record(Edit::Objects {
            page,
            start,
            len,
            other,
        });
    }

    pub fn stack(&self) -> &Stack {
        &self.page().stack
    }

    pub fn solo(&self) -> bool {
        self.solo
    }

    /// Shows only the active layer, or again all that are not hidden.
    pub fn set_solo(&mut self, on: bool) {
        self.finish_work();
        self.solo = on;
        self.morph = None;
        self.let_go();
    }

    /// Whether a layer of the current page shows on the board.
    pub fn sees(&self, layer: &Layer) -> bool {
        if self.solo {
            layer.id == self.stack().active
        } else {
            !layer.hidden
        }
    }

    /// Whether an object is on a layer that shows and not behind a marker.
    pub fn shows(&self, object: &Object) -> bool {
        if object.veiled() {
            return false;
        }
        let layer = self.stack().get(object.layer);
        layer.is_none_or(|layer| self.sees(layer))
    }

    /// Whether an object can be picked and changed, as far as its layer goes.
    pub fn reaches(&self, object: &Object) -> bool {
        if object.veiled() || object.guard == Guard::Cover {
            return false;
        }
        let layer = self.stack().get(object.layer);
        layer.is_none_or(|layer| !layer.locked && self.sees(layer))
    }

    /// The objects on layers that show.
    pub fn seen(&self) -> Vec<Arc<Object>> {
        let all = self.objects().iter();
        all.filter(|o| self.shows(o)).cloned().collect()
    }

    /// Lets go of what can no longer be reached.
    pub(super) fn let_go(&mut self) {
        let mut held = std::mem::take(&mut self.selection);
        let there = |id: &u64| {
            self.objects()
                .iter()
                .any(|o| o.id == *id && self.reaches(o))
        };
        held.retain(there);
        self.cropping = self.cropping.filter(there);
        self.selection = held;
    }

    /// Makes another layer the one new objects go to.
    pub fn set_layer(&mut self, id: u64) {
        if id == self.stack().active || self.stack().at(id).is_none() {
            return;
        }
        self.finish_work();
        self.pages[self.active].stack.active = id;
        self.let_go();
    }

    /// Gives the page other layers, and with them other objects, as one edit.
    pub fn restack(&mut self, stack: Stack, objects: Option<Vec<Arc<Object>>>) {
        self.settle_stack();
        if stack.all == self.stack().all && objects.is_none() {
            return;
        }
        let page = self.active_page_id();
        let objects = objects.map(|mut list| {
            shape::follow(&mut list, &self.page().objects, |o| {
                stack.get(o.layer).is_none_or(|layer| !layer.hidden)
            });
            stack.settle(&mut list);
            list
        });
        self.preview = None;
        self.morph = None;
        let other = stack;
        let edit = self.flip(Edit::Layers {
            page,
            other,
            objects,
        });
        self.record(edit);
    }

    /// Shows a layer's settings while a control is being dragged. `settle_stack` makes it one
    /// edit.
    pub fn try_stack(&mut self, stack: Stack) {
        self.tries += 1;
        self.morph = None;
        let page = &mut self.pages[self.active];
        let before = std::mem::replace(&mut page.stack, stack);
        page.version = object::fresh();
        self.trying_stack.get_or_insert((page.id, before));
    }

    /// Records what a dragged control has changed about a layer, if it changed anything.
    pub fn settle_stack(&mut self) {
        let Some((page, other)) = self.trying_stack.take() else {
            return;
        };
        let now = self.page_index(page).map(|i| &self.pages[i].stack);
        if now.is_some_and(|now| now.all != other.all) {
            self.record(Edit::Layers {
                page,
                other,
                objects: None,
            });
        }
    }

/// Puts other lists in the place of the objects of some pages, as one edit.
    pub fn commit_pages(&mut self, others: Vec<(usize, Vec<Arc<Object>>)>) {
        self.finish_work();
        self.preview = None;
        if others.is_empty() {
            return;
        }
        let page = self.active_page_id();
        let edit = self.flip(Edit::Cleared { page, others });
        self.record(edit);
    }
}
