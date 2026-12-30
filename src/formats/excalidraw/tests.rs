//! Checks what is read from and written to Excalidraw: places, bindings, old files and edits made
//! there.

use super::*;
use crate::object::shape::ends;
use rune::rune_json::{json, to_vec};

/// A file with these elements, each with the fields every one has.
fn file(elements: Vec<Value>) -> Vec<u8> {
    let whole = elements.into_iter().map(|element| {
        let mut all = json!({
            "x": 0, "y": 0, "width": 100, "height": 50, "angle": 0, "strokeColor": "#1e1e1e",
            "backgroundColor": "transparent", "fillStyle": "solid", "strokeWidth": 2,
            "strokeStyle": "solid", "roughness": 0, "opacity": 100, "groupIds": [],
            "isDeleted": false, "locked": false,
        });
        for (key, value) in element.as_object().unwrap() {
            let all = all.as_object_mut().unwrap();
            all.retain(|(name, _)| name != key);
            all.push((key.clone(), value.clone()));
        }
        all
    });
    let elements: Vec<Value> = whole.collect();
    to_vec(&json!({ "type": "excalidraw", "version": 2, "elements": elements })).unwrap()
}

fn objects(elements: Vec<Value>) -> (Vec<Arc<Object>>, Vec<String>) {
    let mut brought = read(&file(elements), "file").unwrap();
    assert_eq!(brought.sheets.len(), 1);
    (brought.sheets.remove(0).objects, brought.notes.lines())
}

#[test]
fn drawn_lines_become_ink_as_wide_as_they_were() {
    let points: Vec<Value> = (0..20).map(|i| json!([i * 5, i * i])).collect();
    let pen = json!({
        "id": "a", "type": "freedraw", "x": 10, "y": 20, "strokeColor": "#e03131",
        "points": points, "pressures": vec![1.0; 20], "simulatePressure": false, "opacity": 50,
    });
    let even = json!({
        "id": "b", "type": "freedraw", "points": [[0, 0], [30, 0]], "pressures": [],
        "strokeOptions": { "variability": "constant" },
    });
    let (objects, notes) = objects(vec![pen, even]);
    assert_eq!((objects.len(), notes.len()), (2, 0));
    let ink = objects[0].stroke().unwrap();
    assert_eq!((ink.look.color, ink.look.opacity), (Some(0xe03131), 50.0));
    assert_eq!(ink.samples()[19][..2], [105.0, 381.0]);
    assert!((ink.samples()[0][2] - 2.0 * swell(1.0)).abs() < 1e-9);
    assert_eq!(objects[1].stroke().unwrap().samples()[0][2], 2.8);
}

#[test]
fn shapes_keep_their_place_style_group_and_words() {
    let card = json!({
        "id": "card", "type": "rectangle", "x": 10, "y": 10, "width": 200, "height": 100,
        "angle": 0.5, "backgroundColor": "#ffc9c980", "strokeStyle": "dashed", "locked": true,
        "groupIds": ["inner", "outer"], "roundness": { "type": 3 },
        "boundElements": [{ "id": "words", "type": "text" }],
    });
    let words = json!({
        "id": "words", "type": "text", "containerId": "card", "text": "one\ntwo",
        "originalText": "one two", "fontSize": 20, "fontFamily": 3, "textAlign": "center",
        "verticalAlign": "middle", "lineHeight": 1.25,
    });
    let gem = json!({
        "id": "gem", "type": "diamond", "backgroundColor": "#a5d8ff", "fillStyle": "hachure",
        "groupIds": ["outer"], "strokeColor": "transparent",
    });
    let gone = json!({ "id": "gone", "type": "rectangle", "isDeleted": true });
    let (objects, notes) = objects(vec![card, words, gem, gone]);
    assert_eq!(objects.len(), 2);
    assert_eq!(objects[0].group, objects[1].group);
    assert!(objects[0].group.is_some() && objects[0].locked && !objects[1].locked);
    assert!(notes.iter().any(|n| n == "Groups inside groups became one group."));
    let frame = objects[0].frame;
    assert_eq!(
        (frame.center, frame.size, frame.angle),
        ([110.0, 60.0], [200.0, 100.0], 0.5)
    );
    let (Body::Shape(card), Body::Shape(gem)) = (&objects[0].body, &objects[1].body) else {
        panic!("not shapes");
    };
    assert_eq!(
        (card.entry.id, card.radius, &*card.words),
        ("rect", 25.0, "one two")
    );
    assert_eq!(
        (card.look.color, card.look.dash),
        (Some(0xffc9c9), Dash::Dashed)
    );
    assert!((card.look.fill_opacity - 50.2).abs() < 0.1);
    assert_eq!((gem.entry.id, gem.look.fill), ("rhombus", Fill::Pattern));
    assert!(!gem.look.stroke);
}

#[test]
fn arrows_stay_attached_and_where_they_were() {
    let card = json!({ "id": "card", "type": "rectangle", "x": 200, "y": 0 });
    let bent = json!({
        "id": "bent", "type": "arrow", "x": 0, "y": 0, "roundness": { "type": 2 },
        "points": [[0, 0], [50, 40], [195, 25]], "endArrowhead": "arrow",
        "endBinding": { "elementId": "card", "fixedPoint": [0, 0.5], "mode": "orbit" },
    });
    let line = json!({
        "id": "line", "type": "line", "points": [[0, 0], [50, 0], [50, 50], [0, 0]],
        "backgroundColor": "#ff0000",
    });
    let (mut all, _) = objects(vec![card, bent, line]);
    let there = [[0.0, 0.0], [195.0, 25.0]];
    let near = |all: &[Arc<Object>], to: [P; 2]| {
        let at = ends(&all[1]).unwrap();
        assert!(apart(at[0], to[0]) + apart(at[1], to[1]) < 1e-6, "{at:?}");
    };
    near(&all, there);
    let Body::Shape(arrow) = &all[1].body else {
        panic!()
    };
    assert_eq!(arrow.binds[1].unwrap().object, all[0].id);
    assert!(arrow.points.len() > 10);
    // Any change on the board looks after what is attached. It must not move until its shape does.
    let before = all.clone();
    crate::object::shape::follow(&mut all, &before, |_| true);
    near(&all, there);
    all[0] = all[0].with(|o| o.frame.center[1] += 30.0);
    crate::object::shape::follow(&mut all, &before, |_| true);
    near(&all, [[0.0, 0.0], [195.0, 55.0]]);
    assert!(matches!(&all[2].body, Body::Shape(s) if s.entry.id == "freeform" && s.filled()));
}

#[test]
fn a_sticky_note_is_a_text_and_what_is_missing_is_told() {
    let note = json!({
        "id": "note", "type": "stickynote", "width": 250, "height": 250,
        "backgroundColor": "#ffdf6b",
    });
    let words = json!({
        "id": "w", "type": "text", "containerId": "note", "text": "hi", "originalText": "hi",
    });
    let picture = json!({ "id": "p", "type": "image", "fileId": "nowhere" });
    let page = json!({ "id": "e", "type": "embeddable", "link": "https://example.com" });
    let strange = json!({ "id": "s", "type": "hologram" });
    let (objects, notes) = objects(vec![note, words, picture, page, strange]);
    let Body::Text(note) = &objects[0].body else {
        panic!()
    };
    assert_eq!((&*note.words, note.look.fill_color), ("hi", Some(0xffdf6b)));
    assert_eq!(objects[0].frame.size, [250.0, 250.0]);
    assert_eq!(objects.len(), 3);
    let told = |part: &str| assert!(notes.iter().any(|n| n.contains(part)), "{part}: {notes:?}");
    told("picture that is not in the file");
    told("embedded page");
    told("does not know was left out");
}

#[test]
fn files_from_before_are_read_too() {
    let old = json!({
        "id": "a", "type": "draw", "points": [[0, 0], [10, 10]], "strokeSharpness": "round",
        "endArrowhead": "dot",
    });
    let text = json!({ "id": "t", "type": "text", "text": "old", "fontSize": 28, "fontFamily": 1 });
    let (objects, _) = objects(vec![old, text]);
    let (Body::Shape(line), Body::Text(text)) = (&objects[0].body, &objects[1].body) else {
        panic!("not a line and a text");
    };
    assert_eq!((line.entry.id, line.look.head_end), ("line", Head::Circle));
    assert_eq!((&*text.words, text.look.size), ("old", 28.0));
}

#[test]
fn a_changed_element_is_read_for_what_it_is_now() {
    let leaves = crate::formats::tests::board();
    let options = crate::formats::Options {
        keep: true,
        paper: true,
    };
    let (bytes, _) = write(&leaves[..1], options, &HashMap::new()).unwrap();
    // One page without edges is the canvas itself.
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("\"frame\",\"x\""));
    let changed = text.replacen("\"#ffd8a8\"", "\"#123456\"", 1);
    assert_ne!(text, changed);
    let back = read(changed.as_bytes(), "file").unwrap();
    assert_eq!(back.sheets[0].name, "Everything");
    let Body::Shape(card) = &back.sheets[0].objects[0].body else {
        panic!()
    };
    assert_eq!(card.look.color, Some(0x123456));
    // The rest is as it was, and the arrow still holds on to it.
    let Body::Shape(arrow) = &back.sheets[0].objects[3].body else {
        panic!()
    };
    assert_eq!(arrow.binds[0].unwrap().object, back.sheets[0].objects[0].id);
}
