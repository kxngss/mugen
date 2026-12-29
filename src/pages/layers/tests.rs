//! Checks layers: undo, locks, order, merging, and how they look once saved or exported.

use super::*;
use crate::canvas::{self, Tool};
use crate::file::{decode, encode};
use crate::formats::{Kind, Notes};
use crate::object::Body;
use crate::object::frame::Frame;
use crate::object::ink::{Look, Stroke};
use crate::object::shape::{self, ShapeBody};
use rune::{Env, Runtime};

/// A filled box with its left top corner at `at` and sides of 40.
pub fn tile(at: [f64; 2], color: u32) -> Arc<Object> {
    let mut look = shape::Look::default();
    (look.color, look.stroke) = (Some(color), false);
    look.fill = shape::Fill::Solid;
    let body = ShapeBody::new(shape::entry("rect"), look);
    let frame = Frame::around([at[0], at[1], at[0] + 40.0, at[1] + 40.0]);
    Arc::new(Object::new(frame, Body::Shape(body)))
}

fn put(c: &mut Canvas, object: Arc<Object>) -> u64 {
    let id = object.id;
    let list = c.objects().iter().cloned().chain([object]).collect();
    c.commit_objects(list);
    id
}

/// Two layers with a tile each that cover each other in part. Gives the ids of the tiles.
fn two() -> (Canvas, [u64; 2]) {
    let mut c = Canvas::default();
    let low = put(&mut c, tile([100.0, 100.0], 0xff0000));
    add(&mut c);
    let high = put(&mut c, tile([120.0, 120.0], 0x0000ff));
    (c, [low, high])
}

fn names(c: &Canvas) -> Vec<&str> {
    c.stack().all.iter().map(|l| l.name.as_str()).collect()
}

fn ids(c: &Canvas) -> Vec<u64> {
    c.objects().iter().map(|o| o.id).collect()
}

/// The order of layers and objects, for what must come back.
fn state(c: &Canvas) -> (Vec<Layer>, Vec<(u64, u64)>) {
    let objects = c.objects().iter().map(|o| (o.id, o.layer)).collect();
    (c.stack().all.clone(), objects)
}

#[test]
fn new_objects_go_on_the_active_layer_and_keep_its_place() {
    let (mut c, [low, high]) = two();
    assert_eq!(names(&c), ["Layer 1", "Layer 2"]);
    let first = c.stack().all[0].id;
    c.set_layer(first);
    let mid = put(&mut c, tile([0.0; 2], 0));
    assert_eq!(ids(&c), [low, mid, high], "under all of the layer above");
    // To the front is to the front of its layer.
    c.selection = vec![low];
    select::arrange::Action::Front.run(&mut c);
    assert_eq!(ids(&c), [mid, low, high]);
    // A stroke does the same.
    c.keep(Stroke::styled(Look::default(), [0.0; 2], None, 1.0, 0.0), 7);
    assert_eq!(ids(&c), [mid, low, 7, high]);
    // What was copied lands on the active layer, wherever it was.
    c.selection = vec![high];
    select::copy(&mut c);
    select::paste(&mut c);
    assert_eq!(c.selected()[0].layer, first);
    // And a duplicate stays where the original is.
    c.selection = vec![high];
    select::arrange::Action::Duplicate.run(&mut c);
    assert_ne!(c.selected()[0].layer, first);
}

#[test]
fn everything_done_to_layers_comes_back() {
    let (mut c, _) = two();
    let steps: [fn(&mut Canvas); 9] = [
        |c| add(c),
        |c| duplicate(c),
        |c| delete(c),
        |c| rename(c, c.stack().active, "Ink"),
        |c| change(c, c.stack().active, |l| l.blend = Blend::Screen),
        |c| change(c, c.stack().active, |l| l.hidden = true),
        |c| {
            let id = c.stack().all[0].id;
            reorder(c, &[id], 1);
        },
        |c| {
            let id = c.stack().active;
            change(c, id, |l| l.hidden = false);
        },
        |c| Merge::Visible.run(c),
    ];
    let mut before = vec![state(&c)];
    for step in steps {
        step(&mut c);
        assert_ne!(before.last(), Some(&state(&c)), "step {}", before.len());
        before.push(state(&c));
    }
    assert_eq!(c.stack().all.len(), 1);
    let last = before.pop().unwrap();
    for state_then in before.iter().rev() {
        c.undo();
        assert_eq!(*state_then, state(&c));
    }
    for _ in &before {
        c.redo();
    }
    assert_eq!(last, state(&c));
}

#[test]
fn a_dragged_slider_is_one_step() {
    let (mut c, _) = two();
    let before = state(&c);
    for opacity in [90.0, 60.0, 30.0] {
        let mut stack = c.stack().clone();
        let active = stack.active;
        stack.get_mut(active).unwrap().opacity = opacity;
        c.try_stack(stack);
    }
    c.settle_stack();
    assert_eq!(c.stack().active().opacity, 30.0);
    c.undo();
    assert_eq!(before, state(&c));
}

#[test]
fn hidden_and_locked_layers_are_out_of_reach() {
    let (mut c, [low, high]) = two();
    let at = [130.0, 130.0];
    let layers = [0, 1].map(|i| c.stack().all[i].id);
    let top = |c: &Canvas| select::top(c, at).map(|o| o.id);
    assert_eq!(top(&c), Some(high));
    c.selection = vec![low, high];
    change(&mut c, layers[1], |l| l.locked = true);
    assert_eq!(c.selection, [low], "what is locked is let go of");
    assert_eq!(top(&c), Some(low));
    change(&mut c, layers[0], |l| l.hidden = true);
    assert_eq!(top(&c), None);
    select::select_all(&mut c);
    assert!(c.selection.is_empty());
    c.clear_page();
    c.clear_all();
    assert_eq!(ids(&c).len(), 2, "nor can they be cleared");
    // Only the active layer shows, even if it is hidden.
    c.set_layer(layers[0]);
    c.set_solo(true);
    assert_eq!(top(&c), Some(low));
    assert_eq!(c.seen().len(), 1);
    c.set_solo(false);
    assert_eq!(top(&c), None);
}

#[test]
fn drawing_on_a_closed_layer_says_so() {
    let mut app = Runtime::new(
        Canvas::default(),
        canvas::window_view::view,
        (800.0, 600.0),
        Env::new(true, 1.0),
    );
    app.poll = Some(canvas::frame_loop::poll);
    app.frame(0.0);
    let id = app.state.stack().active;
    for (tool, hidden) in [
        (Tool::Pencil, false),
        (Tool::Shapes, true),
        (Tool::Text, false),
        (Tool::Data, true),
        (Tool::Math, false),
        (Tool::Image, true),
    ] {
        app.update(|c, _| {
            change(c, id, |l| (l.hidden, l.locked) = (hidden, !hidden));
            c.set_tool(tool);
        });
        app.frame(0.02);
        app.pointer_down(300.0, 300.0);
        app.pointer_move(400.0, 380.0);
        app.pointer_up(400.0, 380.0);
        app.frame(0.02);
        let said = app.state.said().unwrap_or_default();
        let word = if hidden { "hidden" } else { "locked" };
        assert!(
            said.contains("Layer 1") && said.contains(word),
            "{tool:?}: {said}"
        );
        assert!(app.state.objects().is_empty(), "{tool:?}");
    }
}

#[test]
fn a_locked_layer_does_not_follow_what_its_lines_are_attached_to() {
    let mut c = Canvas::default();
    let target = tile([300.0, 300.0], 0);
    let mut line = Object::new(
        Frame::around([0.0, 0.0, 1.0, 1.0]),
        Body::Shape(ShapeBody::new(shape::entry("line"), Default::default())),
    );
    if let Body::Shape(body) = &mut line.body {
        body.place(&mut line.frame, &[[0.0, 0.0], [320.0, 320.0]]);
        body.binds[1] = Some(shape::Bind {
            object: target.id,
            at: None,
        });
    }
    let target = put(&mut c, target);
    add(&mut c);
    let line = put(&mut c, Arc::new(line));
    let upper = c.stack().active;
    let rev = |c: &Canvas| c.objects().iter().find(|o| o.id == line).unwrap().rev;
    let shove = |c: &mut Canvas| {
        c.selection = vec![target];
        select::transform::nudge(c, [5.0, 0.0], true);
    };
    let before = rev(&c);
    shove(&mut c);
    assert_ne!(rev(&c), before);
    change(&mut c, upper, |l| l.locked = true);
    let before = rev(&c);
    shove(&mut c);
    assert_eq!(rev(&c), before);
}

#[test]
fn objects_go_to_the_top_of_another_layer() {
    let (mut c, [low, high]) = two();
    let layers = [0, 1].map(|i| c.stack().all[i].id);
    c.selection = vec![low];
    assert!(can_take(&c, layers[1]) && !can_take(&c, layers[0]));
    take(&mut c, layers[1]);
    assert_eq!(ids(&c), [high, low]);
    assert!(c.objects().iter().all(|o| o.layer == layers[1]));
    assert_eq!(c.selection, [low]);
    c.undo();
    assert_eq!(ids(&c), [low, high]);
}

#[test]
fn merging_keeps_objects_unless_they_would_look_different() {
    // Plain layers just come together.
    let (mut c, [low, high]) = two();
    Merge::Down.run(&mut c);
    assert_eq!((names(&c), ids(&c)), (vec!["Layer 1"], vec![low, high]));
    c.undo();
    // One thing on a see-through layer takes its look along.
    let top = c.stack().active;
    let look = |l: &mut Layer| (l.opacity, l.blend) = (50.0, Blend::Multiply);
    change(&mut c, top, look);
    Merge::Down.run(&mut c);
    assert_eq!(ids(&c), [low, high]);
    let object = c.objects()[1].clone();
    assert_eq!(object.blend(), Blend::Multiply);
    assert_eq!(*Object::clone(&object).look_mut().0, 50.0);
    assert!(c.stack().active().plain());
    c.undo();
    // Two that cover each other cannot, so they become a picture.
    put(&mut c, tile([130.0, 130.0], 0x00ff00));
    Merge::Down.run(&mut c);
    assert_eq!(c.objects().len(), 2);
    assert!(matches!(c.objects()[1].body, Body::Image(_)));
    assert!(c.said().unwrap().contains("“Layer 2” became a picture"));
    let [l, t, r, b] = c.objects()[1].frame.bounds(0.0);
    assert!((l - 120.0).abs() < 1.0 && (t - 120.0).abs() < 1.0);
    assert!((r - 170.0).abs() < 1.0 && (b - 170.0).abs() < 1.0);
    c.undo();
    // With nothing on the lower one, the upper keeps its look and its objects.
    c.undo();
    let lower = c.stack().all[0].id;
    c.set_layer(lower);
    c.selection = vec![low];
    select::arrange::Action::Delete.run(&mut c);
    c.set_layer(top);
    change(&mut c, top, look);
    Merge::Down.run(&mut c);
    assert_eq!((ids(&c), names(&c)), (vec![high], vec!["Layer 1"]));
    assert_eq!(c.stack().active().opacity, 50.0);
    // A locked layer does not merge.
    add(&mut c);
    let top = c.stack().active;
    change(&mut c, top, |l| l.locked = true);
    assert!(!Merge::Down.works(&c) && !can_delete(&c));
}

#[test]
fn files_keep_layers_and_older_ones_get_one() {
    let (mut c, _) = two();
    let top = c.stack().active;
    change(&mut c, top, |l| {
        (l.opacity, l.blend, l.hidden) = (40.0, Blend::HardLight, true);
    });
    let lower = c.stack().all[0].id;
    c.set_layer(lower);
    let page = decode(&encode(&c.board()).unwrap())
        .unwrap()
        .pages
        .remove(0);
    let look = |s: &Stack| -> Vec<_> {
        let all = s.all.iter();
        all.map(|l| (l.name.clone(), l.opacity, l.blend, l.hidden, l.locked))
            .collect()
    };
    assert_eq!(look(&page.stack), look(c.stack()));
    assert_eq!(page.stack.at(page.stack.active), Some(0));
    let on: Vec<_> = page
        .objects
        .iter()
        .map(|o| page.stack.at(o.layer))
        .collect();
    assert_eq!(on, [Some(0), Some(1)]);

    // A file from before there were layers says nothing about them.
    let mut old = encode(&c.board()).unwrap();
    let start = 8 + 4 + 8 + 8;
    let length = u64::from_le_bytes(old[20..28].try_into().unwrap()) as usize;
    let text = String::from_utf8(old[start..start + length].to_vec()).unwrap();
    let mut root = rune::rune_json::parse_owned(&text).unwrap();
    let page = &mut root.get_mut("pages").unwrap().as_array_mut().unwrap()[0];
    let forget = |value: &mut Value| {
        let all = value.as_object_mut().unwrap();
        all.retain(|(key, _)| key != "layer" && key != "layers");
    };
    forget(page);
    let objects = page.get_mut("objects").unwrap().as_array_mut().unwrap();
    objects.iter_mut().for_each(forget);
    let text = rune::rune_json::to_vec(&root).unwrap();
    let mut rest = (text.len() as u64).to_le_bytes().to_vec();
    rest.extend(text);
    rest.extend(&old[start + length..]);
    old.truncate(8);
    old.extend(1u32.to_le_bytes());
    old.extend(crate::file::sum(&rest).to_le_bytes());
    old.extend(rest);
    let page = decode(&old).unwrap().pages.remove(0);
    assert_eq!(look(&page.stack), look(&Stack::default()));
    assert_eq!(page.objects.len(), 2);
    assert!(page.objects.iter().all(|o| o.layer == page.stack.active));
}

/// A page as it goes out.
fn leaf(c: &Canvas) -> crate::formats::Leaf {
    let source = &crate::export::output_sheets::sources(c)[0];
    crate::formats::Leaf::clone(&source.leaf)
}

#[test]
fn other_programs_get_what_shows_and_hear_of_the_rest() {
    let (mut c, [low, high]) = two();
    let [first, top] = [0, 1].map(|i| c.stack().all[i].id);
    change(&mut c, top, |l| l.opacity = 50.0);
    let mut notes = Notes::default();
    let flat = leaf(&c).flat(&mut notes);
    let ids: Vec<u64> = flat.objects.iter().map(|o| o.id).collect();
    assert_eq!((ids, flat.stack.all.len()), (vec![low, high], 1));
    assert_eq!(notes.lines(), ["Its layers became one, in the same order."]);
    change(&mut c, first, |l| l.hidden = true);
    let mut notes = Notes::default();
    let flat = leaf(&c).flat(&mut notes);
    assert_eq!(flat.objects.len(), 1);
    assert_eq!(notes.lines(), ["A hidden layer was left out."]);
    let options = crate::formats::Options {
        keep: true,
        paper: true,
    };
    for kind in [Kind::Excalidraw, Kind::Tldraw] {
        let leaves = [flat.clone()];
        let (bytes, _) =
            crate::formats::write(kind, &leaves, options, &Default::default()).unwrap();
        let back = crate::formats::read(kind, &bytes, "x").unwrap();
        assert_eq!(back.sheets[0].objects.len(), 1, "{kind:?}");
    }
}

#[test]
fn a_layer_fades_as_one_in_pictures_and_pdfs() {
    use crate::formats::scene::{Matrix, Painter, pixels};
    let (mut c, _) = two();
    let top = c.stack().active;
    put(&mut c, tile([130.0, 130.0], 0x00ff00));
    change(&mut c, top, |l| l.opacity = 50.0);
    // Where all three lie on each other, then where only the lowest does.
    let seen = |c: &Canvas| {
        let leaf = leaf(c);
        let drawing = print_layout::drawing(&mut Painter::new(), &leaf, false);
        let plate = print_layout::Plate {
            leaf: &leaf,
            drawing: &drawing,
            theme: c.theme(),
        };
        let press = print_layout::Press {
            back: print_layout::Back::None,
            pattern: false,
            ..Default::default()
        };
        let sheet = &print_layout::sheets(&plate, &press, &mut Notes::default())[0];
        let mut canvas = pixels::Canvas::new(sheet.size.map(|v| v.ceil() as usize));
        canvas.draw(&sheet.items, &Matrix::SAME, &Default::default());
        let rgba = canvas.pixels().rgba;
        let wide = sheet.size[0].ceil() as usize;
        // Points of the sheet are 0.75 of the board's, from 18 points beside the first tile.
        let at = |v: f64| (18.0 + (v - 100.0) * 0.75) as usize;
        [135.0, 105.0].map(|v| {
            let i = (at(v) * wide + at(v)) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        })
    };
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| a[i].abs_diff(b[i]) < 4);
    let [all, low] = seen(&c);
    assert!(near(all, [128, 128, 0]), "no blue between: {all:?}");
    assert!(near(low, [255, 0, 0]), "{low:?}");
    change(&mut c, top, |l| l.hidden = true);
    let [all, _] = seen(&c);
    assert!(near(all, [255, 0, 0]), "{all:?}");
}
