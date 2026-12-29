//! Who decides what is on a shared board, and how everybody else keeps up. The room is with whoever
//! shares the board: it takes changes in the order they come in, if whoever makes them may. Each
//! board has a mirror of it, which runs ahead by the changes that have no answer yet.

use super::shared_document::{Doc, Level, Op, Place, spared};
use super::wire::{FAR, LARGE};
use crate::object::frame::Frame;
use crate::object::shape::{self, Fill, ShapeBody};
use crate::object::{Body, Guard, Object, fresh};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Who shares the board, among the ids of those at it.
pub const HOST: u64 = 0;

pub struct Room {
    pub doc: Doc,
    /// Who made each object. It stays theirs while it is off the board, as it may come back.
    owners: HashMap<u64, u64>,
    /// Whether the changes of guests are refused for now.
    pub frozen: bool,
    /// What only the host may touch, also while it is off the board.
    held: HashSet<u64>,
    /// Whether new notes are hidden from everybody but who made them.
    private: bool,
    /// What the others know hidden notes by, and the other way around. The ids of all that somebody
    /// makes are alike, so their own would tell who made them.
    aliases: HashMap<u64, u64>,
    real: HashMap<u64, u64>,
}

impl Room {
    pub fn new(doc: Doc) -> Self {
        let all = doc.pages.iter().flat_map(|sheet| &sheet.objects);
        let owners = all.map(|object| (object.id, HOST)).collect();
        Self {
            doc,
            owners,
            frozen: false,
            held: HashSet::new(),
            private: false,
            aliases: HashMap::new(),
            real: HashMap::new(),
        }
    }

    /// Makes changes as a whole, or none of them if somebody of this level may not.
    pub fn take(&mut self, who: u64, level: Level, ops: &[Op]) -> bool {
        let guest = who != HOST;
        if guest && self.frozen {
            return false;
        }
        let owners = &self.owners;
        let free = |id: u64| owners.get(&id).is_none_or(|owner| *owner == who);
        if !ops.iter().all(|op| level.allows(op, free)) {
            return false;
        }
        let held = |id: u64| guest && self.held.contains(&id);
        let fixed = |id: u64| held(id) || self.hides(id, who) || self.real.contains_key(&id);
        let guards = |op: &Op| match op {
            Op::Objects { put, .. } => put.iter().all(|(object, _)| match object.guard {
                Guard::None => true,
                Guard::Host => !guest,
                Guard::Cover => false,
            }),
            _ => true,
        };
        if !(ops.iter()).all(|op| guards(op) && !spared(op, &self.doc, fixed, held).1) {
            return false;
        }
        let next = self.doc.with(ops);
        if !next.fits() {
            return false;
        }
        self.doc = next;
        for op in ops {
            if let Op::Objects { put, .. } = op {
                for (object, _) in put {
                    if !guest && object.guard == Guard::Host {
                        self.held.insert(object.id);
                    } else if !guest {
                        self.held.remove(&object.id);
                    }
                    if self.private && !self.owners.contains_key(&object.id) {
                        let alias = fresh();
                        self.aliases.insert(object.id, alias);
                        self.real.insert(alias, object.id);
                    }
                    self.owners.entry(object.id).or_insert(who);
                }
            }
        }
        true
    }

    /// Whether an object is somebody else's hidden note.
    fn hides(&self, id: u64, from: u64) -> bool {
        self.aliases.contains_key(&id) && self.owners.get(&id) != Some(&from)
    }

    pub fn is_private(&self) -> bool {
        self.private
    }

    /// From now on, new notes are hidden. What anybody has made before shows as it did.
    pub fn hide(&mut self) {
        self.private = true;
    }

    /// Whether an object is on the board for everybody to see.
    pub fn open(&self, id: u64) -> bool {
        let mut all = self.doc.pages.iter().flat_map(|sheet| &sheet.objects);
        !self.aliases.contains_key(&id) && all.any(|object| object.id == id)
    }

    /// Who made what, without anything hidden.
    pub fn authors(&self) -> Vec<(u64, u64)> {
        let all = self.owners.iter().map(|(object, who)| (*object, *who));
        all.filter(|(object, _)| !self.aliases.contains_key(object)).collect()
    }

    /// Changes as somebody made them, who knows what is hidden from them by other ids.
    pub fn unmask(&self, mut ops: Vec<Op>) -> Vec<Op> {
        for op in &mut ops {
            if let Op::Objects { put, .. } = op {
                for (_, place) in put {
                    if let Place::After(id) = place {
                        *id = self.real.get(id).copied().unwrap_or(*id);
                    }
                }
            }
        }
        ops
    }

    /// Changes the room has taken, as somebody may know them.
    pub fn mask(&self, ops: &[Op], who: u64) -> Vec<Op> {
        if self.aliases.is_empty() {
            return ops.to_vec();
        }
        let id = |id: u64| if self.hides(id, who) { self.aliases[&id] } else { id };
        let one = |op: &Op| match op {
            Op::Objects { page, drop, put } => Op::Objects {
                page: *page,
                drop: drop.iter().map(|gone| id(*gone)).collect(),
                put: (put.iter())
                    .map(|(object, place)| {
                        let place = match place {
                            Place::After(before) => Place::After(id(*before)),
                            place => *place,
                        };
                        (self.masked(object, who), place)
                    })
                    .collect(),
            },
            op => op.clone(),
        };
        ops.iter().map(one).collect()
    }

    fn masked(&self, object: &Arc<Object>, who: u64) -> Arc<Object> {
        if self.hides(object.id, who) {
            return Arc::new(cover(object, self.aliases[&object.id]));
        }
        // A line would tell the real id of a hidden note it is attached to.
        let told = |id: u64| self.owners.contains_key(&id) && !self.hides(id, who);
        match &object.body {
            Body::Shape(shape) if shape.binds.iter().flatten().any(|b| !told(b.object)) => object
                .with(|o| {
                    let Body::Shape(shape) = &mut o.body else {
                        return;
                    };
                    shape.binds = shape.binds.map(|bind| bind.filter(|b| told(b.object)));
                }),
            _ => object.clone(),
        }
    }

    /// The whole board as somebody may know it.
    pub fn seen_by(&self, who: u64) -> Doc {
        let mut doc = self.doc.clone();
        if !self.aliases.is_empty() {
            for sheet in &mut doc.pages {
                let sheet = Arc::make_mut(sheet);
                sheet.version = fresh();
                for object in &mut sheet.objects {
                    *object = self.masked(object, who);
                }
            }
        }
        doc
    }

    /// What shows somebody all that is hidden from them. `end` has to follow for everybody.
    pub fn reveal(&self, who: u64) -> Vec<Op> {
        let mut ops = Vec::new();
        for sheet in &self.doc.pages {
            let (mut drop, mut put) = (Vec::new(), Vec::new());
            for object in &sheet.objects {
                if self.hides(object.id, who) {
                    let alias = self.aliases[&object.id];
                    put.push((object.clone(), Place::After(alias)));
                    drop.push(alias);
                } else if !Arc::ptr_eq(object, &self.masked(object, who)) {
                    put.push((object.clone(), Place::Keep));
                }
            }
            let page = sheet.id;
            if !put.is_empty() {
                let none = Vec::new();
                ops.push(Op::Objects { page, drop: none, put });
            }
            // After that, as the notes take the places of what stood in for them.
            if !drop.is_empty() {
                let put = Vec::new();
                ops.push(Op::Objects { page, drop, put });
            }
        }
        ops
    }

    /// Nothing is hidden any longer. Returns who made what was.
    pub fn end(&mut self) -> Vec<(u64, u64)> {
        self.private = false;
        self.real.clear();
        let hidden = std::mem::take(&mut self.aliases).into_keys();
        hidden.filter_map(|id| Some((id, *self.owners.get(&id)?))).collect()
    }

    /// Who made an object, unless that is hidden.
    pub fn author(&self, id: u64) -> Option<u64> {
        self.owners.get(&id).copied().filter(|_| !self.aliases.contains_key(&id))
    }

    /// The hidden notes among `ids` by what stands in for them on the host's own board, which has
    /// to save them. `None` for one that is gone.
    pub fn behind(&self, ids: impl IntoIterator<Item = u64>) -> Vec<(u64, Option<Arc<Object>>)> {
        let ids: HashSet<u64> = ids.into_iter().filter(|id| self.hides(*id, HOST)).collect();
        if ids.is_empty() {
            return Vec::new();
        }
        let all = self.doc.pages.iter().flat_map(|sheet| &sheet.objects);
        let mut there: HashMap<u64, &Arc<Object>> = (all.filter(|o| ids.contains(&o.id)))
            .map(|object| (object.id, object))
            .collect();
        let one = |id: u64| (self.aliases[&id], there.remove(&id).cloned());
        ids.into_iter().map(one).collect()
    }
}

/// What the others see of a hidden note: that there is one, and how large it is.
pub(super) fn cover(object: &Object, alias: u64) -> Object {
    let mut look = shape::Look {
        fill: Fill::Solid,
        color: Some(0x8e8e93),
        stroke: false,
        ..shape::Look::default()
    };
    look.fill_opacity = 45.0;
    let frame = Frame::around(object.bounds());
    let frame = Frame {
        center: frame.center.map(|v| v.clamp(-FAR, FAR)),
        size: frame.size.map(|v| v.clamp(1.0, LARGE)),
        ..frame
    };
    let mut cover = Object::new(frame, Body::Shape(ShapeBody::new(shape::entry("rounded"), look)));
    cover.id = alias;
    cover.layer = object.layer;
    (cover.locked, cover.guard) = (true, Guard::Cover);
    cover
}

/// The room as one board knows it.
pub struct Mirror {
    /// What the room has said.
    known: Doc,
    /// One's own changes that it has not answered.
    ahead: VecDeque<(u64, Vec<Op>)>,
    count: u64,
    /// The last of one's own changes that the room did not take, until somebody asks.
    pub refused: Vec<Op>,
}

impl Mirror {
    pub fn new(doc: Doc) -> Self {
        Self {
            known: doc,
            ahead: VecDeque::new(),
            count: 0,
            refused: Vec::new(),
        }
    }

    /// Changes made here, which show at once. Returns the number the room will answer to.
    pub fn make(&mut self, ops: Vec<Op>) -> u64 {
        self.count += 1;
        self.ahead.push_back((self.count, ops));
        self.count
    }

    /// Changes somebody else made.
    pub fn hear(&mut self, ops: &[Op]) {
        self.known = self.known.with(ops);
    }

    /// The room's answer to changes made here. False if it is to none of them.
    pub fn answer(&mut self, count: u64, kept: bool) -> bool {
        // It answers in the order it was asked.
        let Some((_, ops)) = self.ahead.pop_front_if(|(first, _)| *first == count) else {
            return false;
        };
        if kept {
            self.known = self.known.with(&ops);
        } else {
            self.refused = ops;
        }
        true
    }

    /// Whether the room has answered everything.
    pub fn settled(&self) -> bool {
        self.ahead.is_empty()
    }

    /// The objects that are on the board as the room knows it.
    pub fn ids(&self) -> HashSet<u64> {
        let all = self.known.pages.iter().flat_map(|sheet| &sheet.objects);
        all.map(|object| object.id).collect()
    }

    /// What is laid on objects, by their ids.
    pub fn guards(&self) -> HashMap<u64, Guard> {
        let all = self.known.pages.iter().flat_map(|sheet| &sheet.objects);
        all.filter(|object| object.guard != Guard::None)
            .map(|object| (object.id, object.guard))
            .collect()
    }

    /// The board as it is to show here.
    pub fn shown(&self) -> Doc {
        let ahead = self.ahead.iter().flat_map(|(_, ops)| ops);
        self.known.with(ahead)
    }
}

#[cfg(test)]
mod tests {
    use crate::together::shared_document::{Place, Sheet, turn};
    use super::*;
    use crate::object::ink::Stroke;
    use crate::pages::layers::Layer;
    use crate::object::{Object, fresh};
    use crate::pages::paper::Paper;
    use std::sync::Arc;

    const PAGE: u64 = 1;

    fn dot(at: f64) -> Arc<Object> {
        let mut stroke = Stroke::new([at, at], None, 1.0, 0.0);
        stroke.extend([at + 40.0, at + 9.0], None, 1.0);
        Arc::new(Object::ink(stroke))
    }

    fn board(count: usize) -> Doc {
        let layer = Layer::new("Layer 1".into());
        let mut sheet = Sheet {
            id: PAGE,
            version: fresh(),
            name: "Page 1".into(),
            paper: Paper::default(),
            tint: Default::default(),
            talk: Default::default(),
            layers: vec![layer.clone()],
            objects: (0..count).map(|i| dot(i as f64 * 50.0)).collect(),
        };
        for object in &mut sheet.objects {
            Arc::make_mut(object).layer = layer.id;
        }
        Doc {
            pages: vec![Arc::new(sheet)],
            template: Paper::default(),
        }
    }

    fn ids(doc: &Doc) -> Vec<u64> {
        doc.pages[0].objects.iter().map(|o| o.id).collect()
    }

    /// Everything about a board that shows.
    fn told(doc: &Doc) -> Vec<(u64, String, Vec<(u64, u64, u64)>)> {
        let sheet = |s: &Arc<Sheet>| {
            let objects = s.objects.iter().map(|o| (o.id, o.rev, o.layer));
            (s.id, s.name.clone(), objects.collect())
        };
        doc.pages.iter().map(sheet).collect()
    }

    fn put(object: Arc<Object>, place: Place) -> Vec<Op> {
        vec![Op::Objects {
            page: PAGE,
            drop: Vec::new(),
            put: vec![(object, place)],
        }]
    }

    fn drop_one(id: u64) -> Vec<Op> {
        vec![Op::Objects {
            page: PAGE,
            drop: vec![id],
            put: Vec::new(),
        }]
    }

    fn moved(object: &Object, by: f64) -> Arc<Object> {
        object.with(|o| o.frame.center[0] += by)
    }

    /// A room with two boards at it, and what is on the way between them.
    struct Party {
        room: Room,
        boards: [Mirror; 2],
        way: Vec<(usize, u64, Vec<Op>)>,
    }

    impl Party {
        fn new(doc: Doc) -> Self {
            Self {
                boards: [Mirror::new(doc.clone()), Mirror::new(doc.clone())],
                room: Room::new(doc),
                way: Vec::new(),
            }
        }

        fn make(&mut self, who: usize, ops: Vec<Op>) {
            let count = self.boards[who].make(ops.clone());
            self.way.push((who, count, ops));
        }

        /// Lets everything arrive, what the second one made first if `late`.
        fn arrive(&mut self, late: bool) {
            let mut way = std::mem::take(&mut self.way);
            if late {
                // Each one's own changes still come in the order they were made.
                way.sort_by_key(|(who, ..)| std::cmp::Reverse(*who));
            }
            for (who, count, ops) in way {
                let kept = self.room.take(who as u64, Level::Edit, &ops);
                assert!(self.boards[who].answer(count, kept));
                if kept {
                    self.boards[1 - who].hear(&ops);
                }
            }
            for board in &self.boards {
                assert_eq!(told(&board.shown()), told(&self.room.doc));
            }
        }
    }

    #[test]
    fn a_delta_makes_the_other_board() {
        let base = board(8);
        let mut now = base.clone();
        let sheet = Arc::make_mut(&mut now.pages[0]);
        sheet.version = fresh();
        sheet.name = "Other".into();
        let upper = Layer::new("Layer 2".into());
        sheet.objects.swap(1, 5);
        sheet.objects.remove(3);
        sheet.objects[0] = moved(&sheet.objects[0], 5.0);
        let new = dot(900.0).with(|o| o.layer = sheet.layers[0].id);
        sheet.objects.insert(2, new);
        let last = sheet.objects.len() - 1;
        for at in [last - 1, last] {
            Arc::make_mut(&mut sheet.objects[at]).layer = upper.id;
        }
        sheet.layers.push(upper);
        let mut second = Sheet::clone(&board(3).pages[0]);
        second.id = 7;
        now.pages.insert(0, Arc::new(second));
        let ops = base.delta(&now);
        assert_eq!(told(&base.with(&ops)), told(&now));
        // And back, as undo has it.
        assert_eq!(told(&now.with(&now.delta(&base))), told(&base));
        assert!(now.delta(&now).is_empty());
        let whole = Doc::blank().delta(&now);
        assert_eq!(told(&Doc::blank().with(&whole)), told(&now));
    }

    #[test]
    fn the_last_change_wins_and_all_boards_agree() {
        for late in [false, true] {
            let doc = board(3);
            let object = doc.pages[0].objects[1].clone();
            let (a, b) = (moved(&object, 10.0), moved(&object, -30.0));
            let mut party = Party::new(doc);
            party.make(0, put(a.clone(), Place::Keep));
            party.make(1, put(b.clone(), Place::Keep));
            // Each sees their own until they hear otherwise.
            let seen = |board: &Mirror| board.shown().pages[0].objects[1].rev;
            assert_eq!(party.boards.each_ref().map(seen), [a.rev, b.rev]);
            party.arrive(late);
            let last = if late { &a } else { &b };
            assert_eq!(party.room.doc.pages[0].objects[1].rev, last.rev);

            // One deletes what the other changes, and both add something on top.
            party.make(0, drop_one(object.id));
            party.make(1, put(moved(last, 4.0), Place::Keep));
            party.make(0, put(dot(300.0), Place::Top));
            party.make(1, put(dot(400.0), Place::Top));
            party.arrive(late);
        }
    }

    #[test]
    fn everybody_changes_only_what_they_may() {
        let doc = board(2);
        let theirs = doc.pages[0].objects[0].clone();
        let mut room = Room::new(doc);
        let own = dot(500.0);
        let (ann, ben) = (1, 2);
        assert!(!room.take(ann, Level::View, &put(own.clone(), Place::Top)));
        assert!(room.take(ann, Level::Draw, &put(own.clone(), Place::Top)));
        assert!(room.take(ann, Level::Draw, &put(moved(&own, 3.0), Place::Keep)));
        for ops in [
            put(moved(&theirs, 3.0), Place::Keep),
            drop_one(theirs.id),
            vec![Op::DropPage(PAGE)],
            vec![Op::Template(Paper::default())],
        ] {
            let before = told(&room.doc);
            assert!(!room.take(ann, Level::Draw, &ops));
            assert_eq!(told(&room.doc), before);
        }
        // What is allowed does not come along with what is not.
        let mut both = put(dot(700.0), Place::Top);
        both.extend(drop_one(theirs.id));
        assert!(!room.take(ann, Level::Draw, &both));
        assert_eq!(ids(&room.doc).len(), 3);
        let part = both
            .iter()
            .filter_map(|op| Level::Draw.takes(op, |id| id != theirs.id));
        assert_eq!(part.count(), 1);

        // It is still hers after somebody else took it away.
        assert!(!room.take(ben, Level::Draw, &drop_one(own.id)));
        assert!(room.take(ben, Level::Edit, &drop_one(own.id)));
        assert!(!room.take(ben, Level::Draw, &put(own.clone(), Place::Top)));
        assert!(room.take(ann, Level::Draw, &put(own, Place::Top)));
    }

    fn locked(object: &Object) -> Arc<Object> {
        object.with(|o| (o.locked, o.guard) = (true, Guard::Host))
    }

    fn layered(change: impl FnOnce(&mut Layer), doc: &Doc) -> Vec<Op> {
        let mut layer = doc.pages[0].layers[0].clone();
        change(&mut layer);
        vec![Op::Layers {
            page: PAGE,
            drop: Vec::new(),
            put: vec![(layer, Place::Keep)],
        }]
    }

    #[test]
    fn a_frozen_board_takes_changes_of_the_host_only() {
        let mut room = Room::new(board(2));
        let mine = room.doc.pages[0].objects[0].clone();
        room.frozen = true;
        for level in Level::ALL {
            assert!(!room.take(1, level, &put(dot(300.0), Place::Top)));
            assert!(!room.take(1, level, &drop_one(mine.id)));
        }
        assert!(room.take(HOST, Level::Edit, &put(moved(&mine, 4.0), Place::Keep)));
        room.frozen = false;
        assert!(!room.take(1, Level::View, &put(dot(300.0), Place::Top)));
        assert!(room.take(1, Level::Draw, &put(dot(300.0), Place::Top)));
    }

    #[test]
    fn what_the_host_locked_stays_as_it_is() {
        let mut room = Room::new(board(2));
        let (ann, edit) = (1, Level::Edit);
        let own = dot(500.0);
        assert!(room.take(ann, Level::Draw, &put(own.clone(), Place::Top)));
        let own = room.doc.pages[0].objects[2].clone();
        // Guests cannot lay such a lock, nor one of the kind that only the room itself makes.
        assert!(!room.take(ann, edit, &put(locked(&own), Place::Keep)));
        let cover = own.with(|o| (o.locked, o.guard) = (true, Guard::Cover));
        assert!(!room.take(ann, edit, &put(cover.clone(), Place::Keep)));
        assert!(!room.take(HOST, edit, &put(cover, Place::Keep)));
        assert!(room.take(HOST, edit, &put(locked(&own), Place::Keep)));

        // Also not whoever made it, whatever their message says about the lock.
        let refused = [
            put(moved(&own, 5.0), Place::Keep),
            put(moved(&locked(&own), 5.0), Place::Keep),
            put(own.clone(), Place::Top),
            drop_one(own.id),
            vec![Op::DropPage(PAGE)],
            layered(|layer| layer.hidden = true, &room.doc),
            layered(|layer| layer.opacity = 0.0, &room.doc),
            vec![Op::Layers {
                page: PAGE,
                drop: vec![own.layer],
                put: vec![(Layer::new("Other".into()), Place::Top)],
            }],
        ];
        for ops in &refused {
            assert!(!room.take(ann, edit, ops));
        }
        assert!(room.take(ann, edit, &layered(|layer| layer.name = "Ink".into(), &room.doc)));
        assert!(room.take(ann, edit, &put(dot(9.0), Place::After(own.id))));

        // It is still locked after it was deleted and brought back.
        assert!(room.take(HOST, edit, &drop_one(own.id)));
        assert!(!room.take(ann, edit, &put(own.clone(), Place::Top)));
        assert!(room.take(HOST, edit, &put(locked(&own), Place::Top)));
        assert!(!room.take(ann, edit, &drop_one(own.id)));
        assert!(room.take(HOST, edit, &put(own.clone(), Place::Keep)));
        assert!(room.take(ann, edit, &drop_one(own.id)));
    }

    #[test]
    fn a_change_goes_around_what_is_fixed() {
        for at in 0..4 {
            for to in 0..4 {
                for fixed in 0..4 {
                    let mut doc = board(4);
                    let sheet = Arc::make_mut(&mut doc.pages[0]);
                    let object = locked(&sheet.objects[fixed]);
                    sheet.objects[fixed] = object;
                    let mut now = doc.clone();
                    let sheet = Arc::make_mut(&mut now.pages[0]);
                    sheet.version = fresh();
                    if at == fixed {
                        continue;
                    }
                    let one = sheet.objects.remove(at);
                    sheet.objects.insert(to, one);
                    let ops = doc.delta(&now);
                    assert_eq!(told(&doc.with(&ops)), told(&now));
                    let id = doc.pages[0].objects[fixed].id;
                    let same = |o: u64| o == id;
                    assert!(ops.iter().all(|op| !spared(op, &doc, same, same).1));
                }
            }
        }
        // Nor does it move by itself when its layer does.
        let mut doc = board(2);
        let sheet = Arc::make_mut(&mut doc.pages[0]);
        sheet.layers.push(Layer::new("Upper".into()));
        let object = locked(&sheet.objects[0]);
        sheet.objects[0] = object.clone();
        let upper = dot(80.0).with(|o| o.layer = sheet.layers[1].id);
        sheet.objects.push(upper);
        let mut now = doc.clone();
        let sheet = Arc::make_mut(&mut now.pages[0]);
        sheet.version = fresh();
        sheet.layers.swap(0, 1);
        sheet.objects.rotate_right(1);
        let ops = doc.delta(&now);
        assert_eq!(told(&doc.with(&ops)), told(&now));
        let same = |id: u64| id == object.id;
        assert!(ops.iter().all(|op| !spared(op, &doc, same, same).1));
    }

    /// What a board shows, with what stands in for a note told by its layer only.
    fn seen(doc: &Doc) -> Vec<(u64, u64, Guard)> {
        let objects = doc.pages.iter().flat_map(|sheet| &sheet.objects);
        objects.map(|o| (o.id, o.layer, o.guard)).collect()
    }

    #[test]
    fn hidden_notes_show_as_covers_until_all_are_revealed() {
        // A few hundred changes by three people, which the numbers of a simple generator pick.
        let mut state = 7u64;
        let mut pick = |most: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize % most.max(1)
        };
        let doc = board(4);
        let mut room = Room::new(doc.clone());
        let mut boards = [0; 3].map(|_| Mirror::new(doc.clone()));
        for step in 0..400 {
            if step == 60 {
                room.hide();
            }
            if step == 330 {
                let ops = [0, 1, 2].map(|who| room.reveal(who));
                room.end();
                for (board, ops) in boards.iter_mut().zip(ops) {
                    board.hear(&ops);
                }
            }
            let who = pick(3);
            let shown = boards[who].shown();
            let all = &shown.pages[0].objects;
            let one = all.get(pick(all.len())).cloned();
            let place = match (pick(4), all.get(pick(all.len()))) {
                (0, _) => Place::Top,
                (1, _) => Place::Bottom,
                (_, Some(before)) => Place::After(before.id),
                _ => Place::Top,
            };
            let ops = match (pick(5), one) {
                (0, Some(one)) => drop_one(one.id),
                (1, Some(one)) => put(moved(&one, 3.0), Place::Keep),
                (2, Some(one)) if place != Place::After(one.id) => put(one, place),
                _ => {
                    let layer = shown.pages[0].layers[0].id;
                    put(dot(step as f64).with(|o| o.layer = layer), place)
                }
            };
            let count = boards[who].make(ops.clone());
            let ops = room.unmask(ops);
            let kept = room.take(who as u64, Level::Edit, &ops);
            assert!(boards[who].answer(count, kept));
            for (other, board) in boards.iter_mut().enumerate() {
                if kept && other != who {
                    board.hear(&room.mask(&ops, other as u64));
                }
                let known = room.seen_by(other as u64);
                assert_eq!(seen(&board.shown()), seen(&known), "step {step}");
                let hidden = known.pages[0].objects.iter().zip(&room.doc.pages[0].objects);
                for (known, real) in hidden {
                    let own = room.owners[&real.id] == other as u64;
                    let old = !room.aliases.contains_key(&real.id);
                    assert_eq!(known.guard == Guard::Cover, !own && !old);
                    assert!(own || old || known.id != real.id && known.group.is_none());
                }
            }
        }
        for board in &boards {
            assert_eq!(told(&board.shown()), told(&room.doc));
        }
    }

    #[test]
    fn nobody_touches_or_learns_of_the_note_of_somebody_else() {
        let mut room = Room::new(board(1));
        let layer = room.doc.pages[0].layers[0].id;
        room.hide();
        let (ann, ben, edit) = (1, 2, Level::Edit);
        let note = dot(300.0).with(|o| o.layer = layer);
        assert!(room.take(ann, edit, &put(note.clone(), Place::Top)));
        let alias = room.seen_by(ben).pages[0].objects[1].id;
        assert!(alias != note.id && !room.open(note.id));
        assert!(room.authors().iter().all(|(object, _)| *object != note.id));
        for who in [HOST, ben] {
            for id in [note.id, alias] {
                let other = note.with(|o| o.id = id);
                assert!(!room.take(who, edit, &drop_one(id)));
                assert!(!room.take(who, edit, &put(other, Place::Keep)));
            }
            assert!(!room.take(who, edit, &[Op::DropPage(PAGE)]));
        }
        // A line that ends at it does not give away its id.
        let mut line = ShapeBody::new(shape::entry("arrow"), Default::default());
        let bind = shape::Bind {
            object: note.id,
            at: None,
        };
        line.binds = [Some(bind), None];
        let old = room.doc.pages[0].objects[0].id;
        let line = Object::new(Frame::around([0.0, 0.0, 9.0, 9.0]), Body::Shape(line));
        let line = Arc::new(Object { id: old, layer, ..line });
        let ops = put(line, Place::Keep);
        assert!(room.take(ann, edit, &ops));
        let binds = |ops: &[Op]| match &ops[0] {
            Op::Objects { put, .. } => match &put[0].0.body {
                Body::Shape(shape) => shape.binds,
                _ => panic!(),
            },
            _ => panic!(),
        };
        assert_eq!(binds(&room.mask(&ops, ben)), [None; 2]);
        assert_eq!(binds(&room.mask(&ops, ann)), [Some(bind), None]);
        assert_eq!(room.behind([note.id]).len(), 1);
        // It is attached again once the note shows.
        let Op::Objects { put, .. } = &room.reveal(ben)[0] else {
            panic!()
        };
        assert_eq!(put.len(), 2);
    }

    #[test]
    fn a_refused_change_goes_again() {
        let doc = board(2);
        let before = told(&doc);
        let mut board = Mirror::new(doc);
        let count = board.make(put(dot(300.0), Place::Top));
        assert_eq!(ids(&board.shown()).len(), 3);
        assert!(!board.answer(count + 1, true));
        assert!(board.answer(count, false));
        assert_eq!(told(&board.shown()), before);
    }

    #[test]
    fn undo_leaves_what_others_did() {
        let before = board(3);
        let object = before.pages[0].objects[1].clone();
        // Moved here, then made half clear by somebody else, who also drew something.
        let step = put(moved(&object, 25.0), Place::Keep);
        let after = before.with(&step);
        let back = after.delta(&before);
        let mut now = after.clone();
        let clear = after.pages[0].objects[1].with(|o| *o.look_mut().0 = 50.0);
        now = now.with(&put(clear, Place::Keep));
        now = now.with(&put(dot(800.0), Place::Top));
        let undone = now.with(&turn(&now, &step, &back));
        let one = &undone.pages[0].objects[1];
        assert_eq!(one.frame.center, object.frame.center);
        assert_eq!(*Object::clone(one).look_mut().0, 50.0);
        assert_eq!(undone.pages[0].objects.len(), 4);
        // And again.
        let redone = undone.with(&turn(&undone, &back, &step));
        let x = redone.pages[0].objects[1].frame.center[0];
        assert_eq!(x, object.frame.center[0] + 25.0);

        // Somebody deleted it meanwhile, so there is nothing to take back.
        let gone = now.with(&drop_one(object.id));
        assert!(turn(&gone, &step, &back).is_empty());
        // What somebody else moved on stays there.
        let further = moved(&after.pages[0].objects[1], 60.0);
        let further = after.with(&put(further, Place::Keep));
        assert!(turn(&further, &step, &back).is_empty());
        // A page goes with one's own things, not with those of others.
        let page = vec![Op::NewPage {
            page: 9,
            name: "Page 2".into(),
            paper: Paper::default(),
            tint: Default::default(),
            talk: Default::default(),
            layers: before.pages[0].layers.clone(),
            place: Place::Top,
        }];
        let more = before.with(&page);
        let back = more.delta(&before);
        assert_eq!(turn(&more, &page, &back).len(), 1);
        let used = more.with(&[Op::Objects {
            page: 9,
            drop: Vec::new(),
            put: vec![(dot(1.0), Place::Top)],
        }]);
        assert!(turn(&used, &page, &back).is_empty());
    }
}
