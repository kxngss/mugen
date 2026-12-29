//! Checks picking, moving, scaling, snapping, aligning and stacking.

use super::transform::stretch;
use super::transform::snap;
use super::transform::nudge;
use super::arrange::Action;
use super::*;
use crate::object::shape::{Look, ShapeBody, entry};

fn boxed(rect: [f64; 4]) -> Arc<Object> {
    Arc::new(Object::new(
        Frame::around(rect),
        Body::Shape(ShapeBody::new(entry("rect"), Look::default())),
    ))
}

fn canvas(rects: &[[f64; 4]]) -> Canvas {
    let mut c = Canvas::default();
    let list: List = rects.iter().map(|&r| boxed(r)).collect();
    c.selection = list.iter().map(|o| o.id).collect();
    c.commit_objects(list);
    c
}

fn rects(c: &Canvas) -> Vec<[f64; 4]> {
    c.objects().iter().map(|o| o.frame.bounds(0.0)).collect()
}

#[test]
fn selections_combine() {
    let (base, new) = ([1, 2, 3], [3, 4]);
    assert_eq!(combined(&base, &new, Combine::Replace), [3, 4]);
    assert_eq!(combined(&base, &new, Combine::Add), [1, 2, 3, 4]);
    assert_eq!(combined(&base, &new, Combine::Subtract), [1, 2]);
    assert_eq!(combined(&base, &new, Combine::Intersect), [3]);
}

#[test]
fn things_line_up_and_spread_as_one_step_each() {
    let mut c = canvas(&[
        [0.0, 0.0, 10.0, 10.0],
        [40.0, 20.0, 50.0, 40.0],
        [100.0, 5.0, 130.0, 15.0],
    ]);
    Action::Top.run(&mut c);
    assert!(rects(&c).iter().all(|r| r[1].abs() < 1e-9));
    Action::SpreadX.run(&mut c);
    assert!((rects(&c)[1][0] - 50.0).abs() < 1e-9, "{:?}", rects(&c));
    c.undo();
    assert_eq!(rects(&c)[1][1], 0.0);
    c.undo();
    assert_eq!(rects(&c)[1][1], 20.0);
}

#[test]
fn stacking_grouping_and_locking() {
    let mut c = canvas(&[
        [0.0, 0.0, 10.0, 10.0],
        [20.0, 0.0, 30.0, 10.0],
        [40.0, 0.0, 50.0, 10.0],
    ]);
    let ids: Vec<u64> = c.objects().iter().map(|o| o.id).collect();
    let order = |c: &Canvas| {
        c.objects()
            .iter()
            .map(|o| ids.iter().position(|i| *i == o.id).unwrap())
            .collect::<Vec<_>>()
    };
    c.selection = vec![ids[0]];
    Action::Forward.run(&mut c);
    assert_eq!(order(&c), [1, 0, 2]);
    Action::Front.run(&mut c);
    assert_eq!(order(&c), [1, 2, 0]);
    Action::Back.run(&mut c);
    assert_eq!(order(&c), [0, 1, 2]);

    c.selection = ids[..2].to_vec();
    Action::Group.run(&mut c);
    let first = c.objects()[0].clone();
    assert_eq!(unit(&c, &first), ids[..2]);
    Action::Lock.run(&mut c);
    assert!(!nudge(&mut c, [1.0, 0.0], false));
    Action::Delete.run(&mut c);
    assert_eq!(c.objects().len(), 3);
    Action::Lock.run(&mut c);
    Action::Duplicate.run(&mut c);
    assert_eq!((c.objects().len(), c.selection.len()), (5, 2));
    assert_ne!(c.objects()[3].group, c.objects()[0].group);
    assert_eq!(c.objects()[3].group, c.objects()[4].group);
}

#[test]
fn a_box_carries_what_is_in_it() {
    let from = Frame::around([0.0, 0.0, 100.0, 100.0]);
    let to = Frame {
        flip: [true, false],
        ..Frame::around([0.0, 0.0, 200.0, 100.0])
    };
    let object = boxed([10.0, 10.0, 30.0, 30.0]);
    let next = object.with(|o| stretch(o, &from, &to, [true, false]));
    let b = next.frame.bounds(0.0);
    assert!(
        (b[0] - 140.0).abs() < 1e-9 && (b[2] - 180.0).abs() < 1e-9,
        "{b:?}"
    );
    assert!(next.frame.flip[0]);
}

#[test]
fn typed_places_move_and_scale() {
    let mut c = canvas(&[[0.0, 0.0, 40.0, 20.0]]);
    let set = |c: &mut Canvas, id: &str, v: f64| {
        c.set_tool_value(super::super::field(id).unwrap(), &Value::Num(v));
        c.settle_tools();
    };
    set(&mut c, "place.x", 100.0);
    set(&mut c, "place.w", 80.0);
    assert_eq!(rects(&c)[0], [100.0, 0.0, 180.0, 20.0]);
    set(&mut c, "place.angle", 90.0);
    assert!((c.objects()[0].frame.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}

#[test]
fn dragged_boxes_snap_to_their_neighbours() {
    let mut c = canvas(&[[0.0, 0.0, 100.0, 100.0], [300.0, 0.0, 340.0, 40.0]]);
    c.selection.remove(0);
    c.set_viewport((800.0, 600.0));
    let by = snap(&mut c, [104.0, 200.0, 144.0, 240.0], [true; 2], Mods::NONE);
    assert_eq!(by, [-4.0, 0.0]);
    assert_eq!(c.guides.len(), 1);
    let held = Mods {
        cmd: true,
        ..Mods::NONE
    };
    assert_eq!(
        snap(&mut c, [104.0, 200.0, 144.0, 240.0], [true; 2], held),
        [0.0; 2]
    );
}
