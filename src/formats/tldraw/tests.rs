//! Checks what is read from and written to tldraw: groups, arrows, old records and damaged files.

use super::*;
use crate::object::shape::ends;
use rune::rune_json::{json, to_vec};

fn shape(id: &str, kind: &str, at: P, props: Value) -> Value {
    json!({
        "id": format!("shape:{id}"), "typeName": "shape", "type": kind, "x": at[0], "y": at[1],
        "rotation": 0, "index": "a1", "parentId": "page:one", "isLocked": false, "opacity": 1,
        "props": props, "meta": {},
    })
}

fn set(mut shape: Value, key: &str, to: impl Into<Value>) -> Value {
    *shape.get_mut(key).unwrap() = to.into();
    shape
}

fn read_all(mut records: Vec<Value>) -> (Vec<Arc<Object>>, Vec<String>) {
    records.push(json!({ "id": "page:one", "typeName": "page", "name": "One", "index": "a1" }));
    let file = json!({
        "tldrawFileFormatVersion": 1,
        "schema": { "schemaVersion": 2, "sequences": {} },
        "records": records,
    });
    let mut brought = read(&to_vec(&file).unwrap(), "file").unwrap();
    assert_eq!(brought.sheets[0].name, "One");
    (brought.sheets.remove(0).objects, brought.notes.lines())
}

fn card(id: &str, at: P) -> Value {
    let props = json!({
        "geo": "rectangle", "w": 100, "h": 60, "growY": 20, "dash": "solid", "color": "blue",
        "fill": "solid", "size": "l", "scale": 2, "font": "sans", "labelColor": "red", "text": id,
    });
    shape(id, "geo", at, props)
}

#[test]
fn groups_move_turn_and_fade_what_is_in_them() {
    let group = shape("g", "group", [100.0, 100.0], json!({}));
    let group = set(
        set(group, "rotation", std::f64::consts::FRAC_PI_2),
        "opacity",
        0.5,
    );
    let inner = set(
        shape("h", "group", [10.0, 0.0], json!({})),
        "parentId",
        "shape:g",
    );
    let low = set(card("a", [0.0, 0.0]), "parentId", "shape:h");
    let high = set(card("b", [0.0, 0.0]), "parentId", "shape:g");
    let (all, notes) = read_all(vec![set(high, "index", "a2"), low, inner, group]);
    assert_eq!(all.len(), 2);
    assert_eq!(notes[0], "Groups inside groups became one group.");
    assert_eq!(all[0].group, all[1].group);
    // Its top left corner is 10 down from the group's, and it is turned about that.
    let frame = all[0].frame;
    assert!(apart(frame.center, [60.0, 160.0]) < 1e-9, "{frame:?}");
    assert_eq!(frame.size, [100.0, 80.0]);
    let Body::Shape(shape) = &all[0].body else {
        panic!()
    };
    assert_eq!((shape.look.opacity, shape.look.width), (50.0, 10.0));
    assert_eq!(
        (shape.look.color, shape.look.stroke_color),
        (Some(0xdce1f8), Some(0x4465e9))
    );
    assert_eq!(shape.look.text.size, 52.0);
}

#[test]
fn arrows_stop_at_what_they_point_to() {
    let props = json!({
        "start": { "x": 0, "y": 0 }, "end": { "x": 1, "y": 1 }, "bend": 0, "size": "s",
        "dash": "solid", "arrowheadStart": "none", "arrowheadEnd": "arrow",
    });
    let arrow = shape("arrow", "arrow", [0.0, 40.0], props);
    let hold = |aimed: bool, exact: bool| {
        json!({
            "id": "binding:b", "typeName": "binding", "type": "arrow", "fromId": "shape:arrow",
            "toId": "shape:card", "meta": {}, "props": {
                "terminal": "end", "normalizedAnchor": { "x": 0.25, "y": 0.5 },
                "isPrecise": aimed, "isExact": exact,
            },
        })
    };
    let end = |hold: Value| {
        let (all, _) = read_all(vec![card("card", [200.0, 0.0]), arrow.clone(), hold]);
        let at = all.iter().find(|o| ends(o).is_some()).unwrap();
        let Body::Shape(shape) = &at.body else {
            panic!()
        };
        assert_eq!(
            shape.binds[1].unwrap().object,
            all.iter().find(|o| o.id != at.id).unwrap().id
        );
        ends(at).unwrap()[1]
    };
    assert!(apart(end(hold(true, true)), [225.0, 40.0]) < 1e-6);
    // Ten points and its own width before the edge.
    assert!(apart(end(hold(true, false)), [188.0, 40.0]) < 0.01);
    assert!(apart(end(hold(false, false)), [188.0, 40.0]) < 0.01);
}

#[test]
fn files_from_before_are_read_too() {
    let text = shape(
        "t",
        "text",
        [0.0, 0.0],
        json!({ "text": "old words", "align": "middle" }),
    );
    let dots = json!([{ "x": 0, "y": 0, "z": 0.5 }, { "x": 30, "y": 0, "z": 0.5 }]);
    let draw = json!({
        "segments": [{ "type": "free", "points": dots }], "dash": "draw", "color": "red",
    });
    let line = json!({ "dash": "solid", "handles": {
        "end": { "id": "end", "index": "a2", "x": 50, "y": 5 },
        "start": { "id": "start", "index": "a1", "x": 0, "y": 0 },
    } });
    let arrow = json!({
        "start": { "type": "point", "x": 0, "y": 40 },
        "end": {
            "type": "binding", "boundShapeId": "shape:card", "isExact": true,
            "normalizedAnchor": { "x": 0.5, "y": 0.5 },
        },
        "dash": "solid", "arrowheadEnd": "arrow",
    });
    let (all, _) = read_all(vec![
        text,
        shape("d", "draw", [5.0, 5.0], draw),
        shape("l", "line", [0.0, 0.0], line),
        shape("a", "arrow", [0.0, 0.0], arrow),
        card("card", [200.0, 0.0]),
    ]);
    let Body::Text(text) = &all[0].body else {
        panic!()
    };
    assert_eq!(
        (&*text.words, text.look.align),
        ("old words", AlignX::Center)
    );
    assert_eq!(all[1].stroke().unwrap().samples()[1][..2], [35.0, 5.0]);
    assert_eq!(ends(&all[2]).unwrap(), [[0.0, 0.0], [50.0, 5.0]]);
    assert!(apart(ends(&all[3]).unwrap()[1], [250.0, 40.0]) < 1e-6);
}

#[test]
fn other_files_with_its_name_are_told_apart() {
    let refused = |file: Value| read(&to_vec(&file).unwrap(), "file").err();
    let old = json!({ "name": "x", "document": { "version": 15.5, "pages": {} } });
    assert_eq!(refused(old), Some(Refused::Older(Kind::Tldraw)));
    let newer = json!({ "tldrawFileFormatVersion": 2, "records": [] });
    assert_eq!(refused(newer), Some(Refused::Newer(Kind::Tldraw)));
    let empty = json!({ "tldrawFileFormatVersion": 1, "records": [] });
    assert_eq!(refused(empty), Some(Refused::Empty));
}

#[test]
fn shapes_in_circles_end() {
    let a = set(
        shape("a", "group", [0.0; 2], json!({})),
        "parentId",
        "shape:b",
    );
    let b = set(
        shape("b", "group", [0.0; 2], json!({})),
        "parentId",
        "shape:a",
    );
    let own = set(card("c", [0.0; 2]), "parentId", "shape:c");
    assert!(read_all(vec![a, b, own]).0.is_empty());
}
