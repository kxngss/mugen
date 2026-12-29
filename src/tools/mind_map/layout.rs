//! How the nodes of a mind map hang together, and the places they get.

use super::ACROSS;
use super::APART;
use super::DOWN;
use super::LEAST;
use super::List;
use super::P;
use super::WIDEST;
use super::branch;
use super::is_node;
use super::mark;
use super::shape;
use super::shape_mut;
use crate::object::Object;
use crate::object::frame::Frame;
use crate::object::shape::{Bind, Mind, ShapeBody};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(super) struct Node {
    /// Where it is in the list.
    pub(super) place: usize,
    pub(super) parent: Option<usize>,
    /// Where the branch it hangs on is in the list.
    pub(super) branch: Option<usize>,
    /// Those that hang on it, from the top down.
    pub(super) kids: Vec<usize>,
}

/// The nodes of a page as they hang together.
#[derive(Default)]
pub(super) struct Forest {
    pub(super) nodes: Vec<Node>,
    pub(super) at: HashMap<u64, usize>,
    /// Every node after the one it hangs on.
    pub(super) order: Vec<usize>,
    /// Places of branches that lost what they led to, and of those that would close a ring or give
    /// a node a second way in.
    pub(super) loose: HashSet<usize>,
    pub(super) odd: HashSet<usize>,
}

impl Forest {
    pub(super) fn of(list: &[Arc<Object>]) -> Self {
        let mut all = Self::default();
        for (place, object) in list.iter().enumerate().filter(|(_, o)| is_node(o)) {
            all.at.insert(object.id, all.nodes.len());
            all.nodes.push(Node {
                place,
                parent: None,
                branch: None,
                kids: Vec::new(),
            });
        }
        for (place, object) in list.iter().enumerate() {
            let Some(line) = shape(object).filter(|s| s.mind.is_some() && s.entry.is_line()) else {
                continue;
            };
            let ends = line.binds.map(|bind| all.at.get(&bind?.object).copied());
            let [Some(from), Some(to)] = ends else {
                all.loose.insert(place);
                continue;
            };
            if from == to || all.nodes[to].parent.is_some() {
                all.odd.insert(place);
                continue;
            }
            (all.nodes[to].parent, all.nodes[to].branch) = (Some(from), Some(place));
            all.nodes[from].kids.push(to);
        }
        let mut seen = vec![false; all.nodes.len()];
        let roots = (0..all.nodes.len()).filter(|n| all.nodes[*n].parent.is_none());
        all.order = roots.collect();
        let (mut next, mut rest) = (0, 0);
        loop {
            while let Some(&n) = all.order.get(next) {
                next += 1;
                seen[n] = true;
                all.order.extend_from_slice(&all.nodes[n].kids);
            }
            // Whatever nothing leads to is in a ring, which is cut where it is come upon.
            let Some(n) = (rest..seen.len()).find(|n| !seen[*n]) else {
                break;
            };
            rest = n;
            if let Some(parent) = all.nodes[n].parent.take() {
                all.nodes[parent].kids.retain(|kid| *kid != n);
                all.odd.extend(all.nodes[n].branch.take());
            }
            all.order.push(n);
        }
        let height = |n: &usize| list[all.nodes[*n].place].frame.center[1];
        let mut kids: Vec<Vec<usize>> = all.nodes.iter().map(|node| node.kids.clone()).collect();
        for kids in &mut kids {
            kids.sort_by(|a, b| height(a).total_cmp(&height(b)));
        }
        for (node, kids) in all.nodes.iter_mut().zip(kids) {
            node.kids = kids;
        }
        all
    }

    pub(super) fn root(&self, mut n: usize) -> usize {
        while let Some(parent) = self.nodes[n].parent {
            n = parent;
        }
        n
    }

    /// Everything that hangs on a node, near and far, and the node first.
    pub(super) fn under(&self, n: usize) -> Vec<usize> {
        let (mut all, mut next) = (vec![n], 0);
        while let Some(&n) = all.get(next) {
            next += 1;
            all.extend_from_slice(&self.nodes[n].kids);
        }
        all
    }

    /// On which side of the middle a node is: -1 or 1, and 0 for the middle itself.
    pub(super) fn side(&self, list: &[Arc<Object>], n: usize) -> f64 {
        let x = |n: usize| list[self.nodes[n].place].frame.center[0];
        let (mut n, mut last) = (n, None);
        while let Some(parent) = self.nodes[n].parent {
            (last, n) = (Some(n), parent);
        }
        last.map_or(0.0, |last| if x(last) < x(n) { -1.0 } else { 1.0 })
    }
}

/// How large a node is for its words.
pub(super) fn room(body: &ShapeBody) -> P {
    let look = &body.look.text;
    let mut words = look.measure(&body.words, &body.parts, None);
    if words[0] > WIDEST {
        words = look.measure(&body.words, &body.parts, Some(WIDEST));
    }
    let [l, t, r, b] = body.entry.text;
    // Half a point more, so that what fits exactly does not break.
    let room = words.map(|v| v + 2.0 * look.padding + 0.5);
    let size = [room[0] / (r - l).max(0.1), room[1] / (b - t).max(0.1)];
    [0, 1].map(|i| size[i].max(LEAST[i]).ceil())
}

/// Puts every map of a page in order: nodes as large as what is now written in them, one below the
/// other next to what they hang on, and nothing of a folded branch in sight. `before` is the page
/// as it was. The middle of a map stays where it is.
pub fn tidy(list: &mut List, before: &[Arc<Object>]) {
    if !list.iter().any(|o| mark(o).is_some()) {
        return;
    }
    let old: HashMap<u64, &ShapeBody> =
        (before.iter().filter(|o| is_node(o))).filter_map(|o| Some((o.id, shape(o)?))).collect();
    for object in list.iter_mut().filter(|o| is_node(o) && !o.locked) {
        let (Some(now), Some(was)) = (shape(object), old.get(&object.id)) else {
            continue;
        };
        let same = now.words == was.words
            && now.look.text == was.look.text
            && now.parts == was.parts
            && std::ptr::eq(now.entry, was.entry);
        let size = room(now);
        if !same && size != object.frame.size {
            *object = object.with(|o| o.frame.size = size);
        }
    }

    let all = Forest::of(list);
    let frames: Vec<Frame> = all.nodes.iter().map(|node| list[node.place].frame).collect();
    let locked = |n: usize| list[all.nodes[n].place].locked;
    let folded: Vec<bool> = (all.nodes.iter())
        .map(|node| !node.kids.is_empty() && mark(&list[node.place]).is_some_and(|m| m.folded))
        .collect();
    let mut sides = vec![0.0; frames.len()];
    let mut tall = vec![0.0; frames.len()];
    let mut away = vec![false; frames.len()];
    let mut to: Vec<P> = frames.iter().map(|frame| frame.center).collect();
    for &n in &all.order {
        let Some(parent) = all.nodes[n].parent else {
            continue;
        };
        away[n] = away[parent] || folded[parent];
        sides[n] = match sides[parent] {
            0.0 if frames[n].center[0] < frames[parent].center[0] => -1.0,
            0.0 => 1.0,
            side => side,
        };
    }
    let gap = |n: usize| if all.nodes[n].parent.is_some() { DOWN } else { APART };
    let stacked = |n: usize, side: f64, tall: &[f64]| {
        let own = all.nodes[n].kids.iter().filter(|kid| sides[**kid] == side);
        let (sum, count) = own.fold((0.0, 0.0), |(sum, count), kid| (sum + tall[*kid], count + 1.0));
        sum + f64::max(count - 1.0, 0.0) * gap(n)
    };
    for &n in all.order.iter().rev() {
        let kids = [-1.0, 1.0].map(|side| if folded[n] { 0.0 } else { stacked(n, side, &tall) });
        tall[n] = frames[n].size[1].max(kids[0]).max(kids[1]);
    }
    for &n in &all.order {
        let by = [0, 1].map(|i| to[n][i] - frames[n].center[i]);
        for side in [-1.0, 1.0] {
            let mut top = to[n][1] - stacked(n, side, &tall) / 2.0;
            for &kid in all.nodes[n].kids.iter().filter(|kid| sides[**kid] == side) {
                let own = &frames[kid];
                if locked(kid) {
                    // It stays, and what hangs on it is around it.
                } else if away[kid] {
                    to[kid] = [0, 1].map(|i| own.center[i] + by[i]);
                } else {
                    let out = (frames[n].size[0] + own.size[0]) / 2.0 + ACROSS;
                    to[kid] = [to[n][0] + side * out, top + tall[kid] / 2.0];
                }
                top += tall[kid] + gap(n);
            }
        }
    }

    for (n, node) in all.nodes.iter().enumerate() {
        let object = &list[node.place];
        let far = (0..2).any(|i| (to[n][i] - object.frame.center[i]).abs() > 1e-6);
        let mind = Mind {
            folded: folded[n],
            away: away[n],
        };
        if far || mark(object) != Some(mind) {
            list[node.place] = object.with(|o| {
                o.frame.center = to[n];
                shape_mut(o).into_iter().for_each(|shape| shape.mind = Some(mind));
            });
        }
        let (Some(parent), Some(branch)) = (node.parent, node.branch) else {
            continue;
        };
        let ends = [(parent, sides[n]), (n, -sides[n])];
        let binds = ends.map(|(node, side)| {
            let object = &list[all.nodes[node].place];
            Some(Bind {
                object: object.id,
                at: Some([if object.frame.flip[0] { -0.5 } else { 0.5 } * side, 0.0]),
            })
        });
        let mind = Mind {
            folded: false,
            away: away[n],
        };
        let line = &list[branch];
        if mark(line) != Some(mind) || shape(line).is_some_and(|line| line.binds != binds) {
            list[branch] = line.with(|o| {
                if let Some(line) = shape_mut(o) {
                    (line.mind, line.binds) = (Some(mind), binds);
                }
            });
        }
    }
    // A line that leads to a node another way is no branch, but still a line somebody drew.
    for &place in &all.odd {
        list[place] = list[place].with(|o| {
            shape_mut(o).into_iter().for_each(|line| line.mind = None);
        });
    }
    if !all.loose.is_empty() {
        let mut place = 0;
        list.retain(|_| {
            place += 1;
            !all.loose.contains(&(place - 1))
        });
    }
}

/// `ids` with everything that hangs on the nodes among them, and the branches between.
pub fn along(list: &[Arc<Object>], ids: &[u64]) -> Vec<u64> {
    let mut found = ids.to_vec();
    if !list.iter().any(|o| is_node(o) && ids.contains(&o.id)) {
        return found;
    }
    let all = Forest::of(list);
    let mut held: HashSet<u64> = ids.iter().copied().collect();
    for n in ids.iter().filter_map(|id| all.at.get(id)) {
        for under in all.under(*n) {
            let node = &all.nodes[under];
            let branch = node.branch.filter(|_| under != *n);
            let own = [Some(node.place), branch].into_iter().flatten();
            found.extend(own.map(|place| list[place].id).filter(|id| held.insert(*id)));
        }
    }
    // A branch between two that were both picked goes along as well.
    for node in &all.nodes {
        if let (Some(parent), Some(branch)) = (node.parent, node.branch)
            && held.contains(&list[node.place].id)
            && held.contains(&list[all.nodes[parent].place].id)
            && held.insert(list[branch].id)
        {
            found.push(list[branch].id);
        }
    }
    found
}

/// `list` with node `id` hung on another, as the last there. `at` is where it was let go.
pub fn hung(list: &[Arc<Object>], id: u64, on: u64, at: P) -> List {
    let all = Forest::of(list);
    let (Some(&n), Some(&parent)) = (all.at.get(&id), all.at.get(&on)) else {
        return list.to_vec();
    };
    if all.under(n).contains(&parent) {
        return list.to_vec();
    }
    let frame = list[all.nodes[parent].place].frame;
    let side = match all.side(list, parent) {
        0.0 if at[0] < frame.center[0] => -1.0,
        0.0 => 1.0,
        side => side,
    };
    let lowest = |kid: &usize| list[all.nodes[*kid].place].frame.center[1];
    let kids = all.nodes[parent].kids.iter().filter(|kid| **kid != n);
    let last = kids.map(lowest).fold(frame.center[1], f64::max);
    let to = [frame.center[0] + side * frame.size[0].max(1.0), last + 1.0];
    let from = list[all.nodes[n].place].frame.center;
    let moved = along(list, &[id]);
    let old = all.nodes[n].branch.map(|branch| list[branch].id);
    let mut next: List = (list.iter())
        .map(|o| {
            if Some(o.id) == old {
                o.with(|o| {
                    if let Some(line) = shape_mut(o) {
                        line.binds = [on, id].map(|object| Some(Bind { object, at: None }));
                    }
                })
            } else if moved.contains(&o.id) {
                o.with(|o| (0..2).for_each(|i| o.frame.center[i] += to[i] - from[i]))
            } else {
                o.clone()
            }
        })
        .collect();
    if old.is_none() {
        let node = &list[all.nodes[n].place];
        next.push(Arc::new(branch(&list[all.nodes[parent].place], node)));
    }
    next
}
