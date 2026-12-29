//! The layers of a page, as a stack of sheets that each hold some of its objects. A page keeps its
//! objects in one list, the lowest first, and those of a layer stand together in it.

pub mod panel;

use crate::canvas::Canvas;
use crate::file::Stored;
use crate::formats::print_layout;
use crate::object::blend::{Blend, laid};
use crate::object::frame::{View, overlap};
use crate::object::{Guard, Object, fresh};
use crate::tools::select;
use rune::El;
use rune::rune_json::{Value, json};
use std::sync::Arc;

type List = Vec<Arc<Object>>;

/// How many pixels a point of the board gets in a layer that has to become a picture.
const SHARP: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    /// Of all of it at once, from 0 to 100.
    pub opacity: f64,
    pub blend: Blend,
    pub hidden: bool,
    pub locked: bool,
}

impl Stored for Layer {
    fn store(&self) -> Value {
        // The number is only good for one run.
        let Self {
            id: _,
            name,
            opacity,
            blend,
            hidden,
            locked,
        } = self;
        json!({
            "name": &**name,
            "opacity": opacity.store(),
            "blend": blend.store(),
            "hidden": *hidden,
            "locked": *locked,
        })
    }

    fn restore(from: &Value) -> Option<Self> {
        let opacity = f64::restore(from.get("opacity")?)?;
        Some(Self {
            opacity: opacity.is_finite().then(|| opacity.clamp(0.0, 100.0))?,
            blend: Stored::restore(from.get("blend")?)?,
            hidden: Stored::restore(from.get("hidden")?)?,
            locked: Stored::restore(from.get("locked")?)?,
            ..Self::new(Stored::restore(from.get("name")?)?)
        })
    }
}

impl Layer {
    pub fn new(name: String) -> Self {
        Self {
            id: fresh(),
            name,
            opacity: 100.0,
            blend: Blend::Normal,
            hidden: false,
            locked: false,
        }
    }

    /// Whether its objects show as if there were no layer.
    pub fn plain(&self) -> bool {
        self.opacity >= 100.0 && self.blend == Blend::Normal
    }

    /// Its drawn objects as one, on what lies under it. `view` is as large as they are.
    pub fn over(&self, view: &View, drawn: Vec<El>) -> El {
        let size = view.size.map(|v| v as f32);
        let whole = rune::el()
            .absolute(0.0, 0.0)
            .size(size[0], size[1])
            .children(drawn);
        let opacity = (self.opacity / 100.0) as f32;
        laid(
            [0.0, 0.0, size[0], size[1]],
            whole,
            opacity,
            self.blend,
            false,
        )
    }
}

/// The layers of one page. There is always one.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// The lowest first.
    pub all: Vec<Layer>,
    /// The one new objects go to.
    pub active: u64,
}

impl Default for Stack {
    fn default() -> Self {
        Self::of(vec![Layer::new(tr!("layers.layer_1").into())], 0)
    }
}

impl Stack {
    /// `active` is a place among `all`, which must not be empty.
    pub fn of(all: Vec<Layer>, active: usize) -> Self {
        let active = all[active.min(all.len() - 1)].id;
        Self { all, active }
    }

    pub fn at(&self, id: u64) -> Option<usize> {
        self.all.iter().position(|layer| layer.id == id)
    }

    pub fn get(&self, id: u64) -> Option<&Layer> {
        self.all.iter().find(|layer| layer.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Layer> {
        self.all.iter_mut().find(|layer| layer.id == id)
    }

    pub fn active(&self) -> &Layer {
        self.get(self.active).unwrap_or(&self.all[0])
    }

    /// Puts objects that are on no layer of this page on the active one, and brings all of them
    /// in the order of the layers.
    pub fn settle(&self, list: &mut [Arc<Object>]) {
        for object in list.iter_mut() {
            if self.at(object.layer).is_none() {
                Arc::make_mut(object).layer = self.active().id;
            }
        }
        list.sort_by_key(|object| self.at(object.layer));
    }

    /// The objects of one layer, out of all of the page's.
    pub fn on<'a>(&self, list: &'a [Arc<Object>], id: u64) -> &'a [Arc<Object>] {
        let place = self.at(id);
        let from = list.partition_point(|o| self.at(o.layer) < place);
        let to = list.partition_point(|o| self.at(o.layer) <= place);
        &list[from..to]
    }

    /// The objects on layers that are not hidden, with markers for what is behind them.
    pub fn shown(&self, list: &[Arc<Object>]) -> List {
        let shows = |o: &&Arc<Object>| self.get(o.layer).is_none_or(|layer| !layer.hidden);
        crate::tools::hide_objects::covered(list.iter().filter(shows).cloned().collect())
    }

    /// Everything that shows, the lowest first. `draw` gets as many objects at a time as can be
    /// drawn without minding the layers.
    pub fn drawn(
        &self,
        list: &[Arc<Object>],
        view: &View,
        mut draw: impl FnMut(&[Arc<Object>], bool) -> Vec<El>,
    ) -> Vec<El> {
        let mut all = Vec::new();
        let list = self.shown(list);
        let plain = |o: &Object| self.get(o.layer).is_none_or(Layer::plain);
        for run in list.chunk_by(|a, b| a.layer == b.layer || plain(a) && plain(b)) {
            match self.get(run[0].layer).filter(|layer| !layer.plain()) {
                Some(layer) => {
                    let drawn = draw(run, true);
                    all.push(layer.over(view, drawn));
                }
                None => all.extend(draw(run, false)),
            }
        }
        all
    }

    /// A name no layer has yet.
    fn free_name(&self) -> String {
        let mut names = (self.all.len() + 1..).map(|n| tr!("layers.layer_n", n = n));
        let free = names.find(|name| self.all.iter().all(|layer| layer.name != *name));
        free.unwrap_or_default()
    }

    /// The layer right under another.
    fn under(&self, id: u64) -> Option<u64> {
        let at = self.at(id)?.checked_sub(1)?;
        Some(self.all[at].id)
    }
}

/// The objects of a layer so that they look the same on one that is plain. `None` if they show
/// through each other when each has the layer's look for itself.
pub fn levelled(layer: &Layer, objects: &[Arc<Object>]) -> Option<List> {
    if layer.plain() {
        return Some(objects.to_vec());
    }
    let mut boxes: Vec<[f64; 4]> = objects.iter().map(|o| o.bounds()).collect();
    boxes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for (i, a) in boxes.iter().enumerate() {
        let near = boxes[i + 1..].iter().take_while(|b| b[0] <= a[2]);
        if near.into_iter().any(|b| overlap(*a, *b)) {
            return None;
        }
    }
    Some(objects.iter().map(|o| given(layer, o)).collect())
}

/// An object with the look of a layer, as if it were alone on it.
pub fn given(layer: &Layer, object: &Object) -> Arc<Object> {
    object.with(|o| {
        let (opacity, blend) = o.look_mut();
        *opacity *= layer.opacity / 100.0;
        *blend = layer.blend;
    })
}

/// Which layers become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// The active one and the one under it.
    Down,
    /// Those picked in the panel.
    Picked,
    /// All that show.
    Visible,
}

impl Merge {
    fn layers(self, c: &Canvas) -> Vec<u64> {
        let stack = c.stack();
        match self {
            Self::Down => stack
                .under(stack.active)
                .into_iter()
                .chain([stack.active])
                .collect(),
            Self::Picked => picked(c),
            Self::Visible => {
                let shows = |layer: &&Layer| c.sees(layer);
                stack.all.iter().filter(shows).map(|l| l.id).collect()
            }
        }
    }

    /// The layer the others go to, which keeps its name and place.
    fn into(self, layers: &[u64]) -> Option<u64> {
        match self {
            Self::Picked => layers.last().copied(),
            _ => layers.first().copied(),
        }
    }

    /// Hidden and locked layers cannot be changed, so they do not merge.
    pub fn works(self, c: &Canvas) -> bool {
        let layers = self.layers(c);
        let free = |id: &u64| (c.stack().get(*id)).is_some_and(|l| c.sees(l) && !l.locked);
        layers.len() > 1 && layers.iter().all(free)
    }

    /// Puts all of them on one. Each keeps its look: what a layer does to its objects goes to the
    /// objects, and where that would look different the layer becomes a picture.
    pub fn run(self, c: &mut Canvas) {
        c.finish_work();
        if !self.works(c) {
            return;
        }
        let layers = self.layers(c);
        let Some(into) = self.into(&layers) else {
            return;
        };
        let mut stack = c.stack().clone();
        let full = |id: &&u64| !stack.on(c.objects(), **id).is_empty();
        let full: Vec<u64> = layers.iter().filter(full).copied().collect();
        let mut pictures = Vec::new();
        let mut merged = List::new();
        // One that is the only one with anything on it has nobody to agree with.
        let mut look = Layer::new(String::new());
        if let [one] = full[..] {
            look = stack.get(one).cloned().unwrap_or(look);
            merged.extend_from_slice(stack.on(c.objects(), one));
        } else {
            for layer in full.iter().filter_map(|id| stack.get(*id)) {
                let own = stack.on(c.objects(), layer.id);
                match levelled(layer, own) {
                    Some(own) => merged.extend(own),
                    None => {
                        let Some(picture) = flat(c, own) else {
                            c.say(tr!("layers.name_could_not_be_merged", name = layer.name));
                            return;
                        };
                        merged.push(given(layer, &picture));
                        pictures.push(layer.name.clone());
                    }
                }
            }
        }
        let merged: List = merged
            .into_iter()
            .map(|o| if o.layer == into { o } else { moved(&o, into) })
            .collect();
        let gone = |o: &&Arc<Object>| !layers.contains(&o.layer);
        let mut list: List = c.objects().iter().filter(gone).cloned().collect();
        list.extend(merged);
        stack
            .all
            .retain(|l| l.id == into || !layers.contains(&l.id));
        if let Some(layer) = stack.get_mut(into) {
            (layer.opacity, layer.blend) = (look.opacity, look.blend);
        }
        stack.active = into;
        c.restack(stack, Some(list));
        c.layers.picked.clear();
        if !pictures.is_empty() {
            let names: Vec<_> = pictures.iter().map(|name| format!("“{name}”")).collect();
            c.say(tr!(
                "layers.name_became_a_picture_to_look_the",
                name = names.join(tr!("layers.and"))
            ));
        }
    }
}

/// All that is on a layer as one picture, as sharp as the board needs it.
fn flat(c: &Canvas, objects: &[Arc<Object>]) -> Option<Object> {
    let ink = c.paper().ink(c.theme());
    print_layout::flat(objects, ink, SHARP)
}

fn moved(object: &Object, layer: u64) -> Arc<Object> {
    object.with(|o| o.layer = layer)
}

/// The layers picked in the panel, the lowest first: those marked there, or the active one.
pub fn picked(c: &Canvas) -> Vec<u64> {
    let stack = c.stack();
    let marked = |id: u64| id == stack.active || c.layers.picked.contains(&id);
    let ids = stack.all.iter().map(|layer| layer.id);
    ids.filter(|id| marked(*id)).collect()
}

/// Adds an empty layer over the active one, and makes that active.
pub fn add(c: &mut Canvas) {
    c.finish_work();
    let mut stack = c.stack().clone();
    let layer = Layer::new(stack.free_name());
    let at = stack.at(stack.active).map_or(stack.all.len(), |i| i + 1);
    stack.active = layer.id;
    stack.all.insert(at, layer);
    c.layers.picked.clear();
    c.restack(stack, None);
}

/// Copies the picked layers with all that is on them, each right over its original.
pub fn duplicate(c: &mut Canvas) {
    c.finish_work();
    let mut stack = c.stack().clone();
    let mut list = c.objects().to_vec();
    for id in picked(c) {
        let (Some(at), Some(layer)) = (stack.at(id), stack.get(id).cloned()) else {
            continue;
        };
        let copy = Layer {
            id: fresh(),
            name: tr!("layers.name_copy", name = layer.name),
            ..layer
        };
        let own = c.stack().on(c.objects(), id).iter();
        let own: List = own.filter(|o| o.guard != Guard::Cover).cloned().collect();
        let new = select::arrange::duplicates(&own, [0.0; 2]);
        list.extend(new.into_iter().zip(&own).map(|(mut new, old)| {
            let o = Arc::make_mut(&mut new);
            (o.layer, o.locked) = (copy.id, old.locked);
            new
        }));
        stack.active = copy.id;
        stack.all.insert(at + 1, copy);
    }
    c.layers.picked.clear();
    c.restack(stack, Some(list));
}

/// Whether the picked layers can go: one always stays, and a locked one does.
pub fn can_delete(c: &Canvas) -> bool {
    let picked = picked(c);
    let locked = |id: &u64| c.stack().get(*id).is_some_and(|layer| layer.locked);
    picked.len() < c.stack().all.len() && !picked.iter().any(locked)
}

/// Deletes the picked layers with all that is on them.
pub fn delete(c: &mut Canvas) {
    c.finish_work();
    if !can_delete(c) {
        return;
    }
    let gone = picked(c);
    let mut stack = c.stack().clone();
    let name = match (&gone[..], stack.get(gone[0])) {
        ([_], Some(layer)) => format!("“{}”", layer.name),
        _ => tr!("layers.count_layers", count = gone.len()),
    };
    // The next one down takes over, or the lowest that is left.
    let at = stack.at(gone[0]).unwrap_or(0);
    stack.all.retain(|layer| !gone.contains(&layer.id));
    stack.active = stack.all[at.saturating_sub(1)].id;
    let stays = |o: &&Arc<Object>| !gone.contains(&o.layer);
    let list = c.objects().iter().filter(stays).cloned().collect();
    c.layers.picked.clear();
    c.restack(stack, Some(list));
    c.tell_gone([tr!("canvas.deleted"), tr!("canvas.deleting")], name);
}

/// Gives a layer another name. Nothing but spaces leaves it as it is.
pub fn rename(c: &mut Canvas, id: u64, name: &str) {
    let name = name.trim();
    if !name.is_empty() {
        change(c, id, |layer| layer.name = name.to_owned());
    }
}

/// Changes a layer's own settings, as one edit.
pub fn change(c: &mut Canvas, id: u64, by: impl FnOnce(&mut Layer)) {
    c.finish_work();
    let mut stack = c.stack().clone();
    if let Some(layer) = stack.get_mut(id) {
        by(layer);
        c.restack(stack, None);
    }
}

/// Moves layers so that the lowest of them ends up `to` places from the bottom of the others.
pub fn reorder(c: &mut Canvas, ids: &[u64], to: usize) {
    c.finish_work();
    let mut stack = c.stack().clone();
    let (mine, mut rest): (Vec<_>, Vec<_>) =
        (stack.all.drain(..)).partition(|layer| ids.contains(&layer.id));
    let to = to.min(rest.len());
    rest.splice(to..to, mine);
    stack.all = rest;
    let list = c.objects().to_vec();
    c.restack(stack, Some(list));
}

/// Whether the selection can go to a layer: that shows, is not locked, and has not all of it.
pub fn can_take(c: &Canvas, id: u64) -> bool {
    let open = (c.stack().get(id)).is_some_and(|layer| c.sees(layer) && !layer.locked);
    open && (c.selected().iter()).any(|o| !o.locked && o.layer != id)
}

/// Puts what is selected on top of what is on another layer. What is locked stays.
pub fn take(c: &mut Canvas, id: u64) {
    c.finish_work();
    if !can_take(c, id) {
        return;
    }
    let goes = |o: &Arc<Object>| c.selection.contains(&o.id) && !o.locked && o.layer != id;
    let (mine, mut list): (List, List) = c.objects().iter().cloned().partition(goes);
    list.extend(mine.iter().map(|o| moved(o, id)));
    c.commit_objects(list);
}

/// Selects all that can be on the picked layers.
pub fn select(c: &mut Canvas) {
    c.finish_work();
    let layers = picked(c);
    let on = |o: &&Arc<Object>| layers.contains(&o.layer) && !o.locked && c.reaches(o);
    let ids = c.objects().iter().filter(on).map(|o| o.id).collect();
    c.set_tool(crate::tools::Tool::Select);
    c.selection = ids;
}

/// Whether `select` would find anything.
pub fn can_select(c: &Canvas) -> bool {
    let layers = picked(c);
    (c.objects().iter()).any(|o| layers.contains(&o.layer) && !o.locked && c.reaches(o))
}

impl Canvas {
    /// Whether nothing can be put on the active layer, which it then says.
    pub fn barred(&mut self) -> bool {
        if crate::together::barred(self) {
            return true;
        }
        self.free_layer();
        if !crate::app::features::Part::LayersPanel.is_on() {
            let layer = self.stack().active();
            if layer.hidden || layer.locked {
                // None of them is free, and there is no panel to free one in.
                add(self);
            }
            return false;
        }
        let layer = self.stack().active();
        let words = if !self.sees(layer) {
            tr!("layers.name_is_hidden_show_it_to_draw", name = layer.name)
        } else if layer.locked {
            tr!("layers.name_is_locked_unlock_it_to_draw", name = layer.name)
        } else {
            return false;
        };
        self.say(words);
        true
    }
}

#[cfg(test)]
mod tests;
