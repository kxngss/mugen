//! The part of a board that people share, and the changes they make to it. A change names pages,
//! layers and objects by their ids, never by their places, so it means the same on every board it
//! reaches. The one who shares the board puts all changes in an order, and whoever makes the same
//! changes in the same order ends up with the same board.

use crate::pages::present::Talk;
use crate::pages::page_tint::Tint;
use crate::pages::layers::Layer;
use crate::object::{Guard, Object, fresh};
use crate::pages::paper::Paper;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub type List = Vec<Arc<Object>>;

/// More than anybody draws, and little enough for any computer to hold.
pub const MOST_PAGES: usize = 1000;
pub const MOST_LAYERS: usize = 500;
pub const MOST_OBJECTS: usize = 300_000;

/// A page without what everybody has for themselves, such as the camera and the active layer.
#[derive(Clone)]
pub struct Sheet {
    pub id: u64,
    /// Goes along with the page's own, so one that has not changed is not looked through.
    pub version: u64,
    pub name: String,
    pub paper: Paper,
    pub tint: Tint,
    pub talk: Talk,
    pub layers: Vec<Layer>,
    pub objects: List,
}

#[derive(Clone)]
pub struct Doc {
    pub pages: Vec<Arc<Sheet>>,
    /// The settings new pages start with.
    pub template: Paper,
}

/// Where something goes among its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Where it is.
    Keep,
    Bottom,
    After(u64),
    Top,
}

#[derive(Clone)]
pub enum Op {
    NewPage {
        page: u64,
        name: String,
        paper: Paper,
        tint: Tint,
        talk: Talk,
        layers: Vec<Layer>,
        place: Place,
    },
    Page {
        page: u64,
        name: Option<String>,
        paper: Option<Paper>,
        tint: Option<Tint>,
        talk: Option<Talk>,
        place: Place,
    },
    DropPage(u64),
    Layers {
        page: u64,
        drop: Vec<u64>,
        put: Vec<(Layer, Place)>,
    },
    Objects {
        page: u64,
        drop: Vec<u64>,
        put: Vec<(Arc<Object>, Place)>,
    },
    Template(Paper),
}

/// What somebody may do to the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    View,
    /// Add objects, and change or delete their own.
    Draw,
    Edit,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Edit, Self::Draw, Self::View];

    pub fn name(self) -> &'static str {
        match self {
            Self::Edit => tr!("together.doc.can_edit"),
            Self::Draw => tr!("together.doc.can_draw"),
            Self::View => tr!("together.doc.view_only"),
        }
    }

    /// The part of a change that is allowed. `free` tells whether an object is new or their own.
    pub fn takes(self, op: &Op, free: impl Fn(u64) -> bool) -> Option<Op> {
        match (self, op) {
            (Self::Edit, op) => Some(op.clone()),
            (Self::Draw, Op::Objects { page, drop, put }) => {
                let drop: Vec<u64> = drop.iter().copied().filter(|id| free(*id)).collect();
                let put: Vec<_> = put.iter().filter(|(o, _)| free(o.id)).cloned().collect();
                (!drop.is_empty() || !put.is_empty()).then_some(Op::Objects {
                    page: *page,
                    drop,
                    put,
                })
            }
            _ => None,
        }
    }

    /// Whether all of a change is allowed.
    pub fn allows(self, op: &Op, free: impl Fn(u64) -> bool) -> bool {
        match (self, op) {
            (Self::Edit, _) => true,
            (Self::Draw, Op::Objects { drop, put, .. }) => {
                drop.iter().all(|id| free(*id)) && put.iter().all(|(o, _)| free(o.id))
            }
            _ => false,
        }
    }
}

/// Something with an id in an order.
trait Item: Clone {
    fn id(&self) -> u64;
    /// Those of one lane are only in order among themselves.
    fn lane(&self) -> u64 {
        0
    }
    /// Whether whoever makes the change may not move it, so all else has to move around it.
    fn fixed(&self) -> bool {
        false
    }
    fn same(&self, other: &Self) -> bool;
}

impl Item for Arc<Object> {
    fn id(&self) -> u64 {
        self.id
    }

    fn lane(&self) -> u64 {
        self.layer
    }

    fn fixed(&self) -> bool {
        self.guard != Guard::None
    }

    fn same(&self, other: &Self) -> bool {
        // An object can go to another layer without becoming another version.
        self.rev == other.rev && self.layer == other.layer
    }
}

impl Item for Layer {
    fn id(&self) -> u64 {
        self.id
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

impl Item for Arc<Sheet> {
    fn id(&self) -> u64 {
        self.id
    }

    fn same(&self, other: &Self) -> bool {
        self.name == other.name
            && self.paper == other.paper
            && self.tint == other.tint
            && self.talk == other.talk
    }
}

/// Which of `places` can stay while the others move around them: a longest run that goes up.
fn staying(places: &[usize]) -> Vec<bool> {
    // The end of the best run of each length, and what came before each.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; places.len()];
    for (i, place) in places.iter().enumerate() {
        let at = ends.partition_point(|end| places[*end] < *place);
        before[i] = at.checked_sub(1).map(|at| ends[at]);
        if at == ends.len() {
            ends.push(i);
        } else {
            ends[at] = i;
        }
    }
    let mut stays = vec![false; places.len()];
    let mut next = ends.last().copied();
    while let Some(i) = next {
        stays[i] = true;
        next = before[i];
    }
    stays
}

/// What makes `now` out of `base`: the ids that go, and what comes, changes or moves.
fn delta<T: Item>(base: &[T], now: &[T]) -> (Vec<u64>, Vec<(T, Place)>) {
    let same = |(a, b): (&T, &T)| a.id() == b.id() && a.same(b);
    if base.len() == now.len() && base.iter().zip(now).all(same) {
        return Default::default();
    }
    let had: HashMap<u64, usize> = base.iter().map(Item::id).zip(0..).collect();
    let has: HashSet<u64> = now.iter().map(Item::id).collect();
    let gone = base.iter().map(Item::id).filter(|id| !has.contains(id));
    let kept: Vec<(usize, usize)> = (now.iter().enumerate())
        .filter_map(|(i, item)| Some((i, *had.get(&item.id())?)))
        .collect();
    let places: Vec<usize> = kept.iter().map(|(_, from)| *from).collect();
    // What would have to go past something fixed moves itself. Unless the fixed ones have moved.
    let fixed: Vec<bool> = kept.iter().map(|(i, _)| now[*i].fixed()).collect();
    let anchors = (places.iter().zip(&fixed)).filter_map(|(place, fixed)| fixed.then_some(*place));
    let mut kept = kept;
    if fixed.contains(&true) && anchors.clone().is_sorted() {
        let (mut under, mut at) = (0, 0);
        let anchors: Vec<usize> = anchors.collect();
        kept.retain(|(_, place)| {
            let own = anchors.get(at) == Some(place);
            if own {
                (under, at) = (*place, at + 1);
            }
            let over = anchors.get(at).is_none_or(|next| place < next);
            own || (at == 0 || *place > under) && over
        });
    }
    let places: Vec<usize> = kept.iter().map(|(_, from)| *from).collect();
    let mut stays = vec![false; now.len()];
    for ((i, _), stay) in kept.iter().zip(staying(&places)) {
        stays[*i] = stay;
    }
    // Whether anything that stays comes later in the same lane.
    let mut later = HashSet::new();
    let mut under = vec![false; now.len()];
    for (i, item) in now.iter().enumerate().rev() {
        under[i] = later.contains(&item.lane());
        if stays[i] {
            later.insert(item.lane());
        }
    }
    let mut last = HashMap::new();
    let mut put = Vec::new();
    for (i, item) in now.iter().enumerate() {
        let before = last.insert(item.lane(), item.id());
        if stays[i] {
            if !item.same(&base[had[&item.id()]]) {
                put.push((item.clone(), Place::Keep));
            }
            continue;
        }
        let place = match before {
            // So what two people add at once lies in the order it came in.
            _ if !under[i] => Place::Top,
            Some(before) => Place::After(before),
            None => Place::Bottom,
        };
        put.push((item.clone(), place));
    }
    (gone.collect(), put)
}

/// Does what `delta` found, to a list that may have changed since. What should stay where it is and
/// is gone comes back on top, and so does what should follow something that is gone.
fn patch<T: Item>(list: &mut Vec<T>, drop: &[u64], put: &[(T, Place)]) {
    // Of several with one id, the last counts.
    let last: HashMap<u64, usize> = put.iter().map(|(item, _)| item.id()).zip(0..).collect();
    let put: Vec<&(T, Place)> = (put.iter().enumerate())
        .filter(|(i, (item, _))| last[&item.id()] == *i)
        .map(|(_, one)| one)
        .collect();
    let dropped: HashSet<u64> = drop.iter().copied().collect();
    let there: HashSet<u64> = list.iter().map(Item::id).collect();
    let keeps: HashMap<u64, &T> = (put.iter())
        .filter(|(item, place)| *place == Place::Keep && there.contains(&item.id()))
        .map(|(item, _)| (item.id(), item))
        .collect();
    let placed: Vec<&(T, Place)> = (put.into_iter())
        .filter(|(item, _)| !keeps.contains_key(&item.id()))
        .collect();
    let moves: HashSet<u64> = placed.iter().map(|(item, _)| item.id()).collect();
    let stays: Vec<T> = (list.drain(..))
        .filter(|item| {
            let id = item.id();
            keeps.contains_key(&id) || !dropped.contains(&id) && !moves.contains(&id)
        })
        .map(|item| keeps.get(&item.id()).map_or(item, |next| (*next).clone()))
        .collect();
    if placed.is_empty() {
        *list = stays;
        return;
    }
    let mut known: HashSet<u64> = stays.iter().map(Item::id).collect();
    known.extend(&moves);
    let mut after: HashMap<u64, Vec<&T>> = HashMap::new();
    let (mut bottom, mut top) = (Vec::new(), Vec::new());
    for (item, place) in &placed {
        match place {
            Place::Bottom => bottom.push(item),
            Place::After(id) if known.contains(id) => after.entry(*id).or_default().push(item),
            Place::After(_) | Place::Top | Place::Keep => top.push(item),
        }
    }
    // Each is followed by all that goes after it, and those by what goes after them.
    let mut follow = |list: &mut Vec<T>, item: T| {
        let mut next = vec![item];
        while let Some(item) = next.pop() {
            let those = after.remove(&item.id()).unwrap_or_default();
            next.extend(those.into_iter().rev().cloned());
            list.push(item);
        }
    };
    for item in bottom.into_iter().cloned().chain(stays) {
        follow(list, item);
    }
    for item in top {
        follow(list, item.clone());
    }
    // Two that want to follow each other follow nothing.
    let there: HashSet<u64> = list.iter().map(Item::id).collect();
    let lost = placed
        .iter()
        .filter(|(item, _)| !there.contains(&item.id()));
    list.extend(lost.map(|(item, _)| item.clone()));
}

impl Sheet {
    /// Brings the objects in the order of the layers. Those on a layer that is gone go to the
    /// highest, which is the same one for everybody.
    fn settle(&mut self) {
        let places: HashMap<u64, usize> = self.layers.iter().map(|l| l.id).zip(0..).collect();
        let Some(highest) = self.layers.last().map(|layer| layer.id) else {
            return;
        };
        for object in &mut self.objects {
            if !places.contains_key(&object.layer) {
                Arc::make_mut(object).layer = highest;
            }
        }
        self.objects.sort_by_key(|object| places[&object.layer]);
        self.version = fresh();
    }
}

impl Doc {
    /// What a board is before there is anything on it, not even a page.
    pub fn blank() -> Self {
        Self {
            pages: Vec::new(),
            template: Paper::default(),
        }
    }

    pub fn sheet(&self, id: u64) -> Option<&Arc<Sheet>> {
        self.pages.iter().find(|sheet| sheet.id == id)
    }

    fn sheet_mut(&mut self, id: u64) -> Option<&mut Sheet> {
        let sheet = self.pages.iter_mut().find(|sheet| sheet.id == id);
        sheet.map(Arc::make_mut)
    }

    /// Whether it is within what is held for anybody.
    pub fn fits(&self) -> bool {
        self.pages.len() <= MOST_PAGES
            && self.pages.iter().all(|s| s.layers.len() <= MOST_LAYERS)
            && self.pages.iter().map(|s| s.objects.len()).sum::<usize>() <= MOST_OBJECTS
    }

    /// The changes that make `now` out of this.
    pub fn delta(&self, now: &Self) -> Vec<Op> {
        let mut ops = Vec::new();
        if self.template != now.template {
            ops.push(Op::Template(now.template));
        }
        let (gone, put) = delta(&self.pages, &now.pages);
        for (sheet, place) in put {
            let Sheet {
                id,
                name,
                paper,
                tint,
                talk,
                layers,
                ..
            } = &*sheet;
            ops.push(match self.sheet(*id) {
                Some(had) => Op::Page {
                    page: *id,
                    name: (had.name != *name).then(|| name.clone()),
                    paper: (had.paper != *paper).then_some(*paper),
                    tint: (had.tint != *tint).then_some(*tint),
                    talk: (had.talk != *talk).then(|| talk.clone()),
                    place,
                },
                None => Op::NewPage {
                    page: *id,
                    name: name.clone(),
                    paper: *paper,
                    tint: *tint,
                    talk: talk.clone(),
                    layers: layers.clone(),
                    place,
                },
            });
        }
        for sheet in &now.pages {
            let had = self.sheet(sheet.id);
            if had.is_some_and(|had| had.version == sheet.version) {
                continue;
            }
            let page = sheet.id;
            let mut had = had.cloned();
            if let Some(before) = &had {
                let (drop, put) = delta(&before.layers, &sheet.layers);
                if !drop.is_empty() || !put.is_empty() {
                    let op = Op::Layers { page, drop, put };
                    // What is fixed goes along with its layer, and is no change of its own then.
                    if sheet.objects.iter().any(Item::fixed) {
                        had = self.with([&op]).sheet(page).cloned();
                    }
                    ops.push(op);
                }
            }
            let (drop, put) = delta(had.as_ref().map_or(&[], |had| &had.objects), &sheet.objects);
            if !drop.is_empty() || !put.is_empty() {
                ops.push(Op::Objects { page, drop, put });
            }
        }
        // Last, so there is a page at any time.
        ops.extend(gone.into_iter().map(Op::DropPage));
        ops
    }

    /// Makes a change. One to a page that is gone does nothing, and there is always a page and a
    /// layer on it.
    pub fn apply(&mut self, op: &Op) {
        match op {
            Op::Template(paper) => self.template = *paper,
            Op::NewPage {
                page,
                name,
                paper,
                tint,
                talk,
                layers,
                place,
            } => {
                if self.sheet(*page).is_some() || layers.is_empty() {
                    return;
                }
                // Each id once, whoever made them.
                let all: Vec<_> = layers.iter().map(|l| (l.clone(), Place::Top)).collect();
                let mut layers = Vec::new();
                patch(&mut layers, &[], &all);
                let sheet = Sheet {
                    id: *page,
                    version: fresh(),
                    name: name.clone(),
                    paper: *paper,
                    tint: *tint,
                    talk: talk.clone(),
                    layers,
                    objects: List::new(),
                };
                patch(&mut self.pages, &[], &[(Arc::new(sheet), *place)]);
            }
            Op::Page {
                page,
                name,
                paper,
                tint,
                talk,
                place,
            } => {
                let Some(sheet) = self.sheet_mut(*page) else {
                    return;
                };
                if let Some(name) = name {
                    sheet.name.clone_from(name);
                }
                if let Some(paper) = paper {
                    sheet.paper = *paper;
                }
                if let Some(tint) = tint {
                    sheet.tint = *tint;
                }
                if let Some(talk) = talk {
                    sheet.talk.clone_from(talk);
                }
                if *place != Place::Keep
                    && let Some(sheet) = self.sheet(*page).cloned()
                {
                    patch(&mut self.pages, &[], &[(sheet, *place)]);
                }
            }
            Op::DropPage(page) => {
                if self.pages.len() > 1 {
                    self.pages.retain(|sheet| sheet.id != *page);
                }
            }
            Op::Layers { page, drop, put } => {
                let Some(sheet) = self.sheet_mut(*page) else {
                    return;
                };
                let mut layers = sheet.layers.clone();
                patch(&mut layers, drop, put);
                if !layers.is_empty() {
                    sheet.layers = layers;
                    sheet.settle();
                }
            }
            Op::Objects { page, drop, put } => {
                if let Some(sheet) = self.sheet_mut(*page) {
                    patch(&mut sheet.objects, drop, put);
                    sheet.settle();
                }
            }
        }
    }

    pub fn with<'a>(&self, ops: impl IntoIterator<Item = &'a Op>) -> Self {
        let mut next = self.clone();
        for op in ops {
            next.apply(op);
        }
        next
    }
}

/// The part of a change that leaves alone what is `fixed`, and whether there was more to it. The
/// look of the layers that something `styled` is on stays too. The one who shares the board and
/// everybody else go by this alike.
pub fn spared(
    op: &Op,
    doc: &Doc,
    fixed: impl Fn(u64) -> bool,
    styled: impl Fn(u64) -> bool,
) -> (Option<Op>, bool) {
    // Whether something like that is on the page, on one of its layers if any is given.
    let holds = |page: u64, layer: Option<u64>, one: &dyn Fn(u64) -> bool| {
        let mut all = doc.sheet(page).into_iter().flat_map(|sheet| &sheet.objects);
        all.any(|o| layer.is_none_or(|layer| o.layer == layer) && one(o.id))
    };
    match op {
        Op::Objects { page, drop, put } => {
            let some = drop.iter().any(|id| fixed(*id)) || put.iter().any(|(o, _)| fixed(o.id));
            if !some {
                return (Some(op.clone()), false);
            }
            let drop: Vec<u64> = drop.iter().copied().filter(|id| !fixed(*id)).collect();
            let put: Vec<_> = put.iter().filter(|(o, _)| !fixed(o.id)).cloned().collect();
            let page = *page;
            let left = !drop.is_empty() || !put.is_empty();
            (left.then_some(Op::Objects { page, drop, put }), true)
        }
        Op::DropPage(page) if holds(*page, None, &fixed) => (None, true),
        Op::Layers { page, drop, put } => {
            let looks = |layer: &Layer| {
                let sheet = doc.sheet(*page);
                let had = sheet.and_then(|sheet| sheet.layers.iter().find(|l| l.id == layer.id));
                had.is_some_and(|had| {
                    let look = |l: &Layer| (l.hidden, l.opacity, l.blend);
                    look(had) != look(layer) && holds(*page, Some(layer.id), &styled)
                })
            };
            let stays = drop.iter().any(|id| holds(*page, Some(*id), &fixed))
                || put.iter().any(|(layer, _)| looks(layer));
            ((!stays).then(|| op.clone()), stays)
        }
        _ => (Some(op.clone()), false),
    }
}

/// `list` brought from `base` to `now`, for a list that was made from `base` with changes of its
/// own.
pub fn rebased(list: &List, base: &List, now: &List) -> List {
    let (drop, put) = delta(base, list);
    let mut next = now.clone();
    patch(&mut next, &drop, &put);
    next
}

/// Ops in parts that each take a moment at most to send.
pub fn split(ops: Vec<Op>) -> Vec<Vec<Op>> {
    const PART: usize = 250;
    let mut all: Vec<Vec<Op>> = Vec::new();
    let (mut part, mut count) = (Vec::new(), 0);
    for op in ops {
        let Op::Objects {
            page,
            mut drop,
            put,
        } = op
        else {
            part.push(op);
            continue;
        };
        // What goes after another finds that in the part before.
        let mut put = put.into_iter().peekable();
        loop {
            let some: Vec<_> = put.by_ref().take(PART - count).collect();
            count += some.len();
            part.push(Op::Objects {
                page,
                drop: std::mem::take(&mut drop),
                put: some,
            });
            if count == PART {
                all.push(std::mem::take(&mut part));
                count = 0;
            }
            if put.peek().is_none() {
                break;
            }
        }
    }
    if !part.is_empty() {
        all.push(part);
    }
    all
}

/// What takes back a change of one's own on a board that others have changed since. `from` is what
/// that change did and `to` what does the opposite. Whatever somebody else has changed since stays as
/// they made it.
pub fn turn(doc: &Doc, from: &[Op], to: &[Op]) -> Vec<Op> {
    let mut left = HashMap::new();
    let (mut layers, mut pages) = (HashMap::new(), HashMap::new());
    let mut template = None;
    for op in from {
        match op {
            Op::Objects { page, put, .. } => {
                left.extend(put.iter().map(|(o, _)| ((*page, o.id), o)));
            }
            Op::Layers { page, put, .. } => {
                layers.extend(put.iter().map(|(l, _)| ((*page, l.id), l)));
            }
            Op::Page {
                page,
                name,
                paper,
                tint,
                talk,
                ..
            } => {
                pages.insert(*page, (name, paper, tint, talk));
            }
            Op::Template(paper) => template = Some(*paper),
            Op::NewPage { .. } | Op::DropPage(_) => {}
        }
    }
    let mut now = doc.clone();
    let mut all = Vec::new();
    for op in to {
        let op = match op {
            Op::Template(paper) => (Some(now.template) == template).then_some(Op::Template(*paper)),
            Op::NewPage { page, .. } => now.sheet(*page).is_none().then(|| op.clone()),
            Op::DropPage(page) => {
                // Not with what others have drawn on it.
                let own =
                    |o: &Arc<Object>| left.get(&(*page, o.id)).is_some_and(|a| a.rev == o.rev);
                let sheet = now.sheet(*page).filter(|_| now.pages.len() > 1);
                (sheet.is_some_and(|sheet| sheet.objects.iter().all(own))).then(|| op.clone())
            }
            Op::Page {
                page,
                name,
                paper,
                tint,
                talk,
                place,
            } => {
                let was = pages.get(page);
                now.sheet(*page).zip(was).and_then(|(sheet, was)| {
                    let name = name.clone().filter(|_| was.0.as_ref() == Some(&sheet.name));
                    let paper = paper
                        .zip(*was.1)
                        .and_then(|(to, from)| repapered(&sheet.paper, &from, &to));
                    let tint = tint.filter(|_| *was.2 == Some(sheet.tint));
                    let talk = talk.clone().filter(|_| was.3.as_ref() == Some(&sheet.talk));
                    let still = name.is_none()
                        && paper.is_none()
                        && tint.is_none()
                        && talk.is_none()
                        && *place == Place::Keep;
                    (!still).then_some(Op::Page {
                        page: *page,
                        name,
                        paper,
                        tint,
                        talk,
                        place: *place,
                    })
                })
            }
            Op::Layers { page, drop, put } => now.sheet(*page).and_then(|sheet| {
                let there = |id: u64| sheet.layers.iter().find(|layer| layer.id == id);
                let drop: Vec<u64> = (drop.iter().copied())
                    .filter(|id| there(*id).is_some())
                    .collect();
                let put: Vec<_> = (put.iter())
                    .filter_map(|(to, place)| {
                        let from = layers.get(&(*page, to.id));
                        let next = match (there(to.id), from) {
                            (Some(now), Some(from)) => relayered(now, from, to),
                            (None, None) => to.clone(),
                            _ => return None,
                        };
                        Some((next, *place))
                    })
                    .collect();
                (!drop.is_empty() || !put.is_empty()).then_some(Op::Layers {
                    page: *page,
                    drop,
                    put,
                })
            }),
            Op::Objects { page, drop, put } => now.sheet(*page).and_then(|sheet| {
                let there: HashMap<u64, &Arc<Object>> =
                    sheet.objects.iter().map(|o| (o.id, o)).collect();
                let drop: Vec<u64> = (drop.iter().copied())
                    .filter(|id| there.contains_key(id))
                    .collect();
                let put: Vec<_> = (put.iter())
                    .filter_map(|(to, place)| {
                        let from = left.get(&(*page, to.id));
                        let next = match (there.get(&to.id), from) {
                            (Some(now), Some(from)) if now.same(from) => to.clone(),
                            (Some(now), Some(from)) => {
                                let next = super::wire::merged(now, from, to)?;
                                if *place == Place::Keep && next.same(now) {
                                    return None;
                                }
                                next
                            }
                            (None, None) => to.clone(),
                            // Somebody else took it away, or brought it back already.
                            _ => return None,
                        };
                        Some((next, *place))
                    })
                    .collect();
                (!drop.is_empty() || !put.is_empty()).then_some(Op::Objects {
                    page: *page,
                    drop,
                    put,
                })
            }),
        };
        if let Some(op) = op {
            now.apply(&op);
            all.push(op);
        }
    }
    all
}

/// Paper with those of its settings turned from `from` to `to` that nobody else has touched since.
pub fn repapered(now: &Paper, from: &Paper, to: &Paper) -> Option<Paper> {
    let one = |now: f64, from: f64, to: f64| if now == from { to } else { now };
    let (a, b, mut c) = (from.save(), to.save(), now.save());
    for ((now, from), to) in c.iter_mut().zip(a).zip(b) {
        *now = one(*now, from, to);
    }
    let center = [0, 1].map(|i| one(now.center[i], from.center[i], to.center[i]));
    let next = Paper {
        center,
        ..Paper::load(&c)?
    };
    (next != *now).then_some(next)
}

/// The same for a layer.
pub fn relayered(now: &Layer, from: &Layer, to: &Layer) -> Layer {
    fn one<T: PartialEq + Clone>(now: &T, from: &T, to: &T) -> T {
        if now == from { to } else { now }.clone()
    }
    Layer {
        id: now.id,
        name: one(&now.name, &from.name, &to.name),
        opacity: one(&now.opacity, &from.opacity, &to.opacity),
        blend: one(&now.blend, &from.blend, &to.blend),
        hidden: one(&now.hidden, &from.hidden, &to.hidden),
        locked: one(&now.locked, &from.locked, &to.locked),
    }
}
