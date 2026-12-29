//! Checks mind maps: their layout, growing, folding, moving, copying, and maps that go in a ring.

use super::layout::Forest;
use super::layout::tidy;
use super::layout::hung;
use super::node_controls::Change;
use super::node_controls::change;
use super::*;

/// A map with two branches on the right and one on the left: 0 is the middle, 1 and 2 hang on it
/// to the right, 3 to the left, and 4 and 5 hang on 1.
fn map() -> (Canvas, Vec<u64>) {
    let all = [("Plan", 0), ("One", 0), ("Two", 0), ("Three", 0), ("A", 1), ("B", 1)];
    let list = drawn(&all.map(|(words, on)| (words.to_owned(), on)));
    let ids = list.iter().filter(|o| is_node(o)).map(|o| o.id).collect();
    let mut c = Canvas::default();
    c.set_tool(Tool::Select);
    c.commit_objects(list);
    (c, ids)
}

fn frame(c: &Canvas, id: u64) -> Frame {
    c.objects().iter().find(|o| o.id == id).expect("it is there").frame
}

fn parent(c: &Canvas, id: u64) -> Option<u64> {
    let all = Forest::of(c.objects());
    all.nodes[all.at[&id]].parent.map(|n| c.objects()[all.nodes[n].place].id)
}

/// No node lies on another.
fn clear(c: &Canvas) {
    let shown: Vec<_> = c.seen().into_iter().filter(|o| is_node(o)).collect();
    for (i, a) in shown.iter().enumerate() {
        for b in &shown[i + 1..] {
            let ([l, t, r, d], [x, y, u, v]) = (a.frame.bounds(0.0), b.frame.bounds(0.0));
            assert!(l >= u || x >= r || t >= v || y >= d, "{:?} {:?}", a.frame, b.frame);
        }
    }
}

#[test]
fn a_map_lies_around_its_middle_and_stays_so() {
    let (mut c, ids) = map();
    let x = |i: usize| frame(&c, ids[i]).center[0];
    assert!(x(1) > x(0) && x(2) > x(0) && x(3) < x(0) && x(4) > x(1));
    let y = |i: usize| frame(&c, ids[i]).center[1];
    assert!(y(1) < y(2) && y(4) < y(5) && (y(4) + y(5) - 2.0 * y(1)).abs() < 1e-6);
    clear(&c);
    // Put in order again, nothing moves, so other changes to the page leave it alone.
    let stamp = c.stamp();
    c.commit_objects(c.objects().to_vec());
    assert_eq!(c.stamp(), stamp);
}

#[test]
fn nodes_grow_beside_and_below_each_other() {
    let (mut c, ids) = map();
    grow(&mut c, ids[0], Some(ids[1]), None);
    let new = c.selection[0];
    let y = |id| frame(&c, id).center[1];
    assert_eq!(parent(&c, new), Some(ids[0]));
    assert!(y(ids[1]) < y(new) && y(new) < y(ids[2]));
    assert_eq!(next(&c, new, [0, -1]), Some(ids[1]));
    assert_eq!(next(&c, new, [-1, 0]), Some(ids[0]));
    assert_eq!(next(&c, ids[0], [-1, 0]), Some(ids[3]));
    clear(&c);
    c.undo();
    assert_eq!(c.objects().iter().filter(|o| is_node(o)).count(), 6);
}

#[test]
fn the_bar_adds_on_either_side_and_colours_a_branch() {
    let (mut c, ids) = map();
    for (way, side) in [("left", -1.0), ("right", 1.0)] {
        assert!(grow(&mut c, ids[0], None, Some(side)), "{way}");
        let new = c.selection[0];
        let off = frame(&c, new).center[0] - frame(&c, ids[0]).center[0];
        assert!(off * side > 0.0, "{way}");
    }
    clear(&c);
    let color = |c: &Canvas, id: u64| {
        let list = c.objects();
        shape(list.iter().find(|o| o.id == id).unwrap()).unwrap().look.color
    };
    let other = color(&c, ids[2]);
    change(&mut c, ids[1], Change::Color(0x123456));
    assert!([1, 4, 5].iter().all(|i| color(&c, ids[*i]) == Some(0x123456)));
    assert_eq!(color(&c, ids[2]), other);
    // The middle does not paint over its branches.
    change(&mut c, ids[0], Change::Color(0x654321));
    assert_eq!(color(&c, ids[2]), other);
    for _ in SHAPES {
        change(&mut c, ids[1], Change::Shape);
        clear(&c);
    }
}

#[test]
fn a_node_grows_with_its_words() {
    let (mut c, ids) = map();
    let before = frame(&c, ids[1]).size;
    let list = c.objects().iter().map(|o| match o.id == ids[1] {
        true => o.with(|o| shape_mut(o).unwrap().words = "Quite a few more words".into()),
        false => o.clone(),
    });
    let list = list.collect();
    c.commit_objects(list);
    assert!(frame(&c, ids[1]).size[0] > before[0]);
    clear(&c);
}

#[test]
fn a_folded_branch_hides_and_comes_back_as_it_was() {
    let (mut c, ids) = map();
    let before: Vec<Frame> = ids.iter().map(|id| frame(&c, *id)).collect();
    c.selection = vec![ids[1]];
    fold(&mut c);
    let nodes = c.seen().iter().filter(|o| is_node(o)).count();
    let lines = c.seen().len() - nodes;
    assert_eq!((nodes, lines), (4, 3), "its branches hide too");
    fold(&mut c);
    let after: Vec<Frame> = ids.iter().map(|id| frame(&c, *id)).collect();
    for (a, b) in before.iter().zip(&after) {
        assert!((0..2).all(|i| (a.center[i] - b.center[i]).abs() < 1e-6), "{a:?} {b:?}");
    }
}

#[test]
fn a_branch_goes_to_another_node_with_all_that_hangs_on_it() {
    let (mut c, ids) = map();
    let list = hung(c.objects(), ids[1], ids[3], [0.0; 2]);
    c.commit_objects(list);
    assert_eq!((parent(&c, ids[1]), parent(&c, ids[4])), (Some(ids[3]), Some(ids[1])));
    // It is on the left now, and what hangs on it even further.
    let x = |i: usize| frame(&c, ids[i]).center[0];
    assert!(x(1) < x(3) && x(4) < x(1));
    clear(&c);
    // Nothing can hang on what hangs on it.
    let list = hung(c.objects(), ids[3], ids[4], [0.0; 2]);
    c.commit_objects(list);
    assert_eq!(parent(&c, ids[3]), Some(ids[0]));
}

#[test]
fn deleting_and_copying_take_the_whole_branch() {
    use crate::tools::select::arrange::Action;
    let (mut c, ids) = map();
    c.selection = vec![ids[1]];
    Action::Duplicate.run(&mut c);
    let copies: Vec<u64> = c.selection.clone();
    assert_eq!(copies.len(), 5, "three nodes and two branches");
    let nodes = |c: &Canvas| c.objects().iter().filter(|o| is_node(o)).count();
    assert_eq!(nodes(&c), 9);
    c.selection = vec![ids[1]];
    Action::Delete.run(&mut c);
    assert_eq!(nodes(&c), 6);
    assert_eq!(c.selection, [ids[0]], "the keyboard goes on from what it hung on");
    let lines = c.objects().iter().filter(|o| mark(o).is_some() && !is_node(o)).count();
    assert_eq!(lines, 4, "no branch leads nowhere");
}

#[test]
fn a_ring_is_cut_and_loses_nothing() {
    let (c, ids) = map();
    let mut list = c.objects().to_vec();
    let find = |id: u64| list.iter().find(|o| o.id == id).unwrap().clone();
    // From a leaf back to the middle, and a second way to a node.
    let more = [branch(&find(ids[4]), &find(ids[0])), branch(&find(ids[2]), &find(ids[5]))];
    let count = list.len() + more.len();
    list.extend(more.map(Arc::new));
    tidy(&mut list, c.objects());
    assert_eq!(list.len(), count);
    let all = Forest::of(&list);
    assert_eq!(all.order.len(), 6);
    assert!(all.odd.is_empty() && all.loose.is_empty());
}
