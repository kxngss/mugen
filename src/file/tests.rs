//! Checks boards on disk: round trips, damaged files, asking before anything is lost, backups and
//! recovery.

use super::mugen_format::{Refused, decode, encode, read};
use super::*;
use crate::canvas::frame_loop::poll as frame;
use crate::canvas::window_view::view;
use crate::commands::shortcuts;
use crate::object::frame::Frame;
use crate::object::image::{self, ImageBody, Picture};
use crate::object::ink::{self, Stroke};
use crate::object::text::{self, TextBody};
use crate::object::{Body, Cut, Object, data, math, shape};
use crate::tools::Tool;
use rune::rune_json::Value;
use rune::{Env, FileDialogKind, Mods, Runtime};
use std::sync::Arc;

/// Two pixels, one after the other: a GIF of two frames.
const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\xff\
    \x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0\
    \x21\xf9\x04\0\x0a\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\
    \x21\xf9\x04\0\x0a\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x4c\x01\0\x3b";
/// Four pixels.
const PNG: &[u8] =
    b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x02\x00\x00\
    \x00\x02\x08\x02\x00\x00\x00\xfd\xd4\x9a\x73\x00\x00\x00\x16\x49\x44\x41\x54\x78\xda\x63\
    \x78\x90\x10\xe5\xfa\xec\x17\xc3\xf7\xef\xbf\x44\xc5\xa4\x00\x35\x6e\x06\xed\xf4\xfb\x75\
    \xb3\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

/// Seconds without a change before autosave writes.
const REST: f64 = 1.5;

/// A folder of its own that goes away with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("mugen-test-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn files(&self) -> usize {
        std::fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn app() -> Runtime<Canvas> {
    let env = Env::new(true, 1.0);
    let mut app = Runtime::new(Canvas::default(), view, (1000.0, 700.0), env);
    app.poll = Some(frame);
    app.hooks.on_key_capture = Some(shortcuts::press);
    app.frame(0.0);
    app
}

fn settle(app: &mut Runtime<Canvas>) {
    for _ in 0..15 {
        app.frame(0.05);
    }
}

/// Waits until the board on its way is here or was refused.
fn landed(app: &mut Runtime<Canvas>) {
    for _ in 0..4000 {
        app.frame(0.001);
        if app.state.file.opening.is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("it takes too long");
}

fn pass(app: &mut Runtime<Canvas>, seconds: f64) {
    for _ in 0..(seconds / 0.05).ceil() as usize {
        app.frame(0.05);
    }
}

/// Goes to where the whole board is exported to.
fn export(app: &mut Runtime<Canvas>) {
    click(app, prompts::BUTTON);
    click(app, "menu-file");
    click(app, "menu-export");
    click(app, "export-as-mugen");
    click(app, "export-go");
}

/// Draws frames until the write under way is done.
fn wait(app: &mut Runtime<Canvas>) {
    for _ in 0..2000 {
        app.frame(0.001);
        let file = &app.state.file;
        if file.writing.is_none() && file.wanted.is_none() {
            return settle(app);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never written");
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let all = app.elements();
    let found = all
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting);
    let [x, y, w, h] = found.unwrap_or_else(|| panic!("missing {key}")).rect;
    app.pointer_down(x + w / 2.0, y + h / 2.0);
    app.pointer_up(x + w / 2.0, y + h / 2.0);
    settle(app);
}

fn key(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    app.frame(0.02);
}

fn has(app: &Runtime<Canvas>, key: &str) -> bool {
    let all = app.elements();
    all.iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn line(x: f64) -> Stroke {
    let mut stroke = Stroke::new([x, 0.0], Some(0.4), 3.0, 0.1);
    stroke.extend([x + 100.0, 30.0], Some(0.7), 1.0);
    stroke.extend([x + 120.0, 90.0], None, 1.3);
    stroke
}

fn draw(c: &mut Canvas) {
    c.keep(line(0.0), crate::object::fresh());
}

fn saved(name: &str) -> (Folder, PathBuf, Runtime<Canvas>) {
    let folder = Folder::new(name);
    let path = folder.at("board.mugen");
    let mut app = app();
    draw(&mut app.state);
    want(&mut app.state, path.clone(), Why::Asked);
    wait(&mut app);
    assert!(!unsaved(&app.state));
    (folder, path, app)
}

/// Every setting as something else than usual.
fn other<T: Stored>(usual: T) -> T {
    fn change(value: &mut Value) {
        match value {
            Value::Bool(on) => *on = !*on,
            Value::Float(v) => *v += 0.3,
            Value::Uint(n) => *n = u64::from(*n == 0),
            Value::Int(n) => *n = i64::from(*n == 0),
            Value::Null => *value = 1u32.into(),
            Value::String(words) => words.push('x'),
            Value::Array(all) => all.iter_mut().for_each(change),
            Value::Object(all) => all.iter_mut().for_each(|(key, value)| match &**key {
                "link" => {
                    let link = crate::object::link::Link::Web("https://example.com/".into());
                    *value = Some(link).store();
                }
                _ => change(value),
            }),
        }
    }
    let mut value = usual.store();
    let before = value.clone();
    change(&mut value);
    let changed = T::restore(&value).expect("takes the other settings");
    let now = changed.store();
    for (key, value) in now.as_object().expect("settings are named") {
        assert_ne!(Some(value), before.get(key), "{key} stayed");
    }
    changed
}

fn picture(c: &Canvas, bytes: &[u8]) -> Arc<Picture> {
    let bytes: Arc<[u8]> = bytes.into();
    let image = tools::image::decode(&c.images, bytes.clone());
    image.wait().unwrap();
    Arc::new(Picture::new(image, bytes).unwrap())
}

/// Two pages with an object of every kind, and nothing about them as usual.
fn full(c: &mut Canvas) {
    let place = |x: f64| Frame {
        center: [x, 0.1 + 0.2],
        size: [120.0, 80.0],
        angle: 0.3,
        flip: [true, false],
    };
    let mut stroke = line(5.0);
    stroke.look = other(ink::Look::default());
    let mut ink = Object::ink(stroke);
    ink.cuts.push(Cut {
        path: Arc::new(line(9.0)),
        home: place(4.0),
    });
    ink.group = Some(crate::object::fresh());

    let mut words = TextBody::new("Grüße\nand “more”".into(), other(text::Look::default()));
    let style = |s: &mut text::parts::Style| *s = other(Default::default());
    words.parts.restyle(2, 6, style);
    let mut words = Object::new(place(200.0), Body::Text(words));
    (words.group, words.locked) = (ink.group, true);

    let body = |id| shape::ShapeBody::new(shape::known(id).unwrap(), other(Default::default()));
    let mut star = body("rect");
    (star.values, star.radius) = ([1.5, 2.5, 3.5], 9.0);
    star.words = "inside".into();
    star.parts.restyle(0, 2, style);
    let star = Object::new(place(400.0), Body::Shape(star));
    let mut arrow = body("line");
    arrow.points = vec![[-0.5, -0.5], [0.1, 0.2], [0.5, 0.5]];
    arrow.words = "on the way".into();
    let mut code = TextBody::code("fn a() {\n\tb();\n}".into(), "rs", 14.0);
    code.look.angle = 4.0;
    let mut code = Object::new(place(250.0), Body::Text(code));
    code.link = Some(crate::object::link::Link::Web("https://example.com/".into()));
    let bind = |object, at| Some(shape::Bind { object, at });
    arrow.binds = [bind(star.id, None), bind(words.id, Some([0.25, 0.75]))];
    let arrow = Object::new(place(300.0), Body::Shape(arrow));

    let images = [GIF, PNG].map(|bytes| {
        let look = other(image::Look::default());
        let picture = picture(c, bytes);
        Object::new(place(600.0), Body::Image(ImageBody { picture, look }))
    });

    let mut table = data::DataBody::starter(other(data::Look {
        form: data::Form::Table,
        ..Default::default()
    }));
    table.look.form = data::Form::Table;
    table.look.rows = 4.0;
    table.look.cols = 3.0;
    table.put(vec![vec!["a".into(), "b".into()], vec!["c".into()]]);
    *table.cell_mut([1, 1]).unwrap() = other(Default::default());
    // What does not show is kept too.
    table.look.rows = 1.0;
    table.fit(&place(800.0));
    let chart = data::DataBody::starter(data::Look {
        form: data::Form::Donut,
        ..Default::default()
    });
    let tables = [table, chart].map(|body| Object::new(place(800.0), Body::Data(body)));

    let own = [[r"\half".to_owned(), r"\frac{1}{2}".to_owned()]];
    let source = "\\half + \\frac{α}{x^2} \\\\\n\\text{Grüße}";
    let mut formula = math::MathBody::new(source, &own, other(math::Look::default()));
    formula.highlight("x", Some(0xe03131));
    let formula = Object::new(place(1000.0), Body::Math(formula));

    let objects = [ink, words, arrow, code, star].into_iter();
    let mut sound = crate::object::audio::tests::sample();
    (sound.look.speed, sound.look.volume, sound.look.looped) = (0.25, 40.0, true);
    let mut sound = Object::new(place(1200.0), Body::Audio(sound));
    sound.veil = Some(crate::object::Veil { set: 7, shut: true });
    let objects = objects.chain(images).chain(tables).chain([formula, sound]);
    let objects = objects.map(Arc::new).collect();
    // The line lies where it was put, not where its ends would take it.
    let mut board = c.board();
    board.pages[0].objects = objects;
    board.pages[0].name = "Näme “1”".into();
    board.pages[0].tint = crate::pages::page_tint::Tint::Teal;
    board.pages[0].talk = crate::pages::present::Talk {
        notes: "Say “hello”,\nthen wait.".into(),
        left_out: true,
    };
    (board.pages[0].origin, board.pages[0].zoom) = ([-12.3, 0.1 + 0.7], 1.7);
    c.replace(board);
    c.add_page();
    let mut paper = *c.paper();
    (paper.infinite, paper.size, paper.dpi) = (false, [500.0, 700.5], 300);
    (paper.color, paper.border, paper.model_color) = (Some(1), Some(2), Some(3));
    (paper.model, paper.cell) = (crate::pages::paper::Model::ALL[2], [12.5, 30.0]);
    paper.weight = 1.25;
    c.set_paper(paper);
    c.save_to_all();
    draw(c);
}

fn same_stroke(a: &Stroke, b: &Stroke) {
    assert_eq!((&a.look, a.numbers()), (&b.look, b.numbers()));
}

fn same(a: &Board, b: &Board) {
    assert_eq!((a.active, a.next), (b.active, b.next));
    assert_eq!(a.template, b.template);
    assert_eq!(a.pages.len(), b.pages.len());
    for (a, b) in a.pages.iter().zip(&b.pages) {
        assert_eq!((&a.name, a.origin, a.zoom), (&b.name, b.origin, b.zoom));
        assert_eq!((a.paper, a.tint, &a.talk), (b.paper, b.tint, &b.talk));
        assert_eq!(a.objects.len(), b.objects.len());
        let place = |all: &[Arc<Object>], id| all.iter().position(|o| o.id == id);
        let first = |all: &[Arc<Object>], o: &Object| {
            o.group
                .map(|_| all.iter().position(|other| other.group == o.group))
        };
        for (x, y) in a.objects.iter().zip(&b.objects) {
            assert_eq!((x.frame, x.locked), (y.frame, y.locked));
            assert_eq!(x.link, y.link);
            assert_eq!(x.veiled(), y.veiled());
            assert_eq!(first(&a.objects, x), first(&b.objects, y));
            assert_eq!(x.cuts.len(), y.cuts.len());
            for (a, b) in x.cuts.iter().zip(&y.cuts) {
                same_stroke(&a.path, &b.path);
                assert_eq!(a.home, b.home);
            }
            match (&x.body, &y.body) {
                (Body::Ink { stroke: s, home: h }, Body::Ink { stroke, home }) => {
                    same_stroke(s, stroke);
                    assert_eq!(h, home);
                }
                (Body::Text(x), Body::Text(y)) => assert_eq!(x.store(), y.store()),
                (Body::Shape(x), Body::Shape(y)) => {
                    assert_eq!((x.entry.id, x.values), (y.entry.id, y.values));
                    assert_eq!((x.radius, &x.look), (y.radius, &y.look));
                    assert_eq!((&x.points, &x.words), (&y.points, &y.words));
                    assert_eq!(x.parts, y.parts);
                    let ends = |all: &[Arc<Object>], s: &shape::ShapeBody| {
                        s.binds.map(|bind| {
                            bind.map(|bind| (place(all, bind.object).unwrap(), bind.at))
                        })
                    };
                    assert_eq!(ends(&a.objects, x), ends(&b.objects, y));
                }
                (Body::Image(x), Body::Image(y)) => {
                    assert_eq!(x.look, y.look);
                    assert_eq!(x.picture.bytes, y.picture.bytes);
                    assert_eq!(x.picture.size, y.picture.size);
                    let frames = |i: &ImageBody| i.picture.image.frame_count();
                    assert_eq!(frames(x), frames(y));
                }
                (Body::Data(x), Body::Data(y)) => assert_eq!(x.store(), y.store()),
                (Body::Math(x), Body::Math(y)) => assert_eq!(x.store(), y.store()),
                (Body::Graph(x), Body::Graph(y)) => assert_eq!(x.store(), y.store()),
                (Body::Audio(x), Body::Audio(y)) => {
                    assert_eq!(x.look, y.look);
                    assert_eq!(x.sound.bytes, y.sound.bytes);
                    assert_eq!(x.sound.about(), y.sound.about());
                }
                _ => panic!("another kind of object"),
            }
        }
    }
}

#[test]
fn everything_on_a_board_comes_back() {
    let mut c = Canvas::default();
    c.set_viewport((1000.0, 700.0));
    full(&mut c);
    let before = c.board();
    let kinds: Vec<_> = before.pages[0].objects.iter().map(|o| o.kind()).collect();
    assert_eq!(kinds.len(), 11);
    // Opening the same document under another UI language preserves all its text and IDs on disk.
    let bytes = encode(&before).unwrap();
    crate::interface::i18n::select(4);
    let after = decode(&bytes).unwrap();
    same(&before, &after);
    let Body::Image(moving) = &after.pages[0].objects[5].body else {
        panic!("the picture is the sixth");
    };
    assert_eq!(moving.picture.image.frame_count(), 2);
    // A file made from a file is the same file.
    assert!(bytes == encode(&after).unwrap());
    crate::interface::i18n::select(0);
}

#[test]
fn a_formula_comes_back_with_its_latex_and_its_commands() {
    let mut c = Canvas::default();
    let source = "\\R \\ni x = \\frac{1}{2} \\\\\n y^{2}";
    let own = [[r"\R", r"\mathbb{R}"], [r"\other", "z"]].map(|one| one.map(str::to_owned));
    let look = math::Look {
        size: 48.0,
        color: Some(0x1971c2),
        ..Default::default()
    };
    let body = math::MathBody::new(source, &own, look.clone());
    let frame = body.fit(&Frame::around([10.0, 20.0, 30.0, 40.0]));
    c.commit_objects(vec![Arc::new(Object::new(frame, Body::Math(body)))]);
    let after = decode(&encode(&c.board()).unwrap()).unwrap();
    let [object] = &after.pages[0].objects[..] else {
        panic!("one formula");
    };
    let Body::Math(body) = &object.body else {
        panic!("still a formula");
    };
    assert_eq!((body.source.as_str(), &body.look), (source, &look));
    // Only the command it uses went along, so it is set the same wherever it is opened.
    assert_eq!(body.macros, own[..1]);
    assert_eq!((object.frame, body.fit(&object.frame)), (frame, frame));
}

#[test]
fn loaded_objects_have_ids_of_their_own() {
    let mut c = Canvas::default();
    full(&mut c);
    let bytes = encode(&c.board()).unwrap();
    let boards = [decode(&bytes).unwrap(), decode(&bytes).unwrap(), c.board()];
    let mut ids: Vec<u64> = boards
        .iter()
        .flat_map(|board| &board.pages)
        .flat_map(|page| &page.objects)
        .flat_map(|o| [o.id, o.rev])
        .collect();
    ids.push(Object::ink(line(0.0)).id);
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all);
}

#[test]
fn numbers_that_json_lacks_do_not_keep_a_board_from_being_saved() {
    let mut c = Canvas::default();
    draw(&mut c);
    let mut board = c.board();
    let far = board.pages[0].objects[0].with(|o| o.frame.size = [f64::INFINITY, -0.0]);
    board.pages[0].objects[0] = far;
    let after = decode(&encode(&board).unwrap()).unwrap();
    let size = after.pages[0].objects[0].frame.size;
    assert!(size[0] == f64::INFINITY && size[1].is_sign_negative());
}

#[test]
fn a_file_that_is_not_right_is_refused_and_the_board_stays() {
    let (folder, path, mut app) = saved("refused");
    let good = std::fs::read(&path).unwrap();
    let with = |at: usize, byte: u8| {
        let mut bytes = good.clone();
        bytes[at] = byte;
        bytes
    };
    let last = good.len() - 1;
    let cases = [
        ("empty", Vec::new(), "not a Mugen board"),
        ("other", PNG.to_vec(), "not a Mugen board"),
        ("newer", with(8, u8::MAX), "newer version"),
        ("short", good[..last].to_vec(), "damaged"),
        ("head", good[..10].to_vec(), "damaged"),
        ("bit", with(last, good[last] ^ 1), "damaged"),
        ("middle", with(last / 2, good[last / 2] ^ 1), "damaged"),
    ];
    let before = app.state.board();
    let stamp = app.state.stamp();
    for (name, bytes, says) in cases {
        let bad = folder.at(name);
        std::fs::write(&bad, bytes).unwrap();
        app.update(|c, tx| open(c, bad, tx));
        landed(&mut app);
        let Some(Asking::NotLoaded(why)) = &app.state.file.asking else {
            panic!("{name} was not refused");
        };
        assert!(why.contains(says), "{name}: {why}");
        assert_eq!(app.state.file.path.as_ref(), Some(&path));
        assert_eq!(app.state.stamp(), stamp);
        assert!(app.state.can_undo());
        same(&before, &app.state.board());
        settle(&mut app);
        click(&mut app, "file-cancel");
        assert!(!app.state.file.asks());
    }
    assert!(matches!(read(&folder.at("none")), Err(Refused::Disk(_))));
}

#[test]
fn a_whole_file_that_makes_no_sense_is_refused() {
    let mut c = Canvas::default();
    draw(&mut c);
    let good = encode(&c.board()).unwrap();
    // The sum fits, so only reading it tells.
    let swap = |from: &str, to: &str| {
        assert_eq!(from.len(), to.len());
        let mut bytes = good.clone();
        let at = bytes.windows(from.len()).position(|w| w == from.as_bytes());
        let at = at.unwrap_or_else(|| panic!("no {from}"));
        bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
        let sum = super::mugen_format::sum(&bytes[20..]);
        bytes[12..20].copy_from_slice(&sum.to_le_bytes());
        bytes
    };
    for (from, to) in [
        ("\"stroke\":0", "\"stroke\":9"),
        ("\"active\":0", "\"active\":5"),
        ("\"kind\":\"ink\"", "\"kind\":\"odd\""),
        ("\"pages\"", "\"pagez\""),
        ("\"numbers\":[0,", "\"numbers\":[1,"),
    ] {
        assert!(
            matches!(decode(&swap(from, to)), Err(Refused::Damaged)),
            "{to}"
        );
    }
}

#[test]
fn a_board_from_before_pages_had_notes_opens() {
    let mut c = Canvas::default();
    draw(&mut c);
    let before = c.board();
    let mut bytes = encode(&before).unwrap();
    // Version 7 knew nothing of this key.
    let key = b"\"talk\"";
    let at = bytes.windows(key.len()).position(|w| w == key).expect("the key");
    bytes[at..at + key.len()].copy_from_slice(b"\"tale\"");
    let sum = super::mugen_format::sum(&bytes[20..]);
    bytes[12..20].copy_from_slice(&sum.to_le_bytes());
    bytes[8..12].copy_from_slice(&7_u32.to_le_bytes());
    let after = decode(&bytes).unwrap();
    same(&before, &after);
    assert!(after.pages[0].talk == Default::default());
}

#[test]
fn a_setting_that_a_file_lacks_is_as_usual() {
    let from = rune::rune_json::json!({ "size": 40.0 });
    let look = ink::Look::restore(&from).unwrap();
    let usual = ink::Look {
        size: 40.0,
        ..Default::default()
    };
    assert_eq!(look, usual);
}

#[test]
fn only_changes_to_the_board_count_as_unsaved() {
    let mut app = app();
    app.update(|c, tx| {
        assert!(may_close(c, tx), "nobody has touched it");
        c.zoom_in((1000.0, 700.0));
        c.zoom_to_fit((1000.0, 700.0));
        assert!(!unsaved(c));
    });
    let folder = Folder::new("unsaved");
    type Change = fn(&mut Canvas);
    let changes: [Change; 8] = [
        draw,
        Canvas::undo,
        Canvas::redo,
        Canvas::add_page,
        |c| c.move_page(c.active_page_id(), 0),
        |c| assert!(c.rename_page(c.active_page_id(), "Other")),
        |c| {
            let paper = crate::pages::paper::Paper {
                color: Some(9),
                ..*c.paper()
            };
            c.set_paper(paper);
        },
        |c| c.delete_page(c.active_page_id()),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        change(&mut app.state);
        assert!(unsaved(&app.state), "change {i}");
        want(&mut app.state, folder.at("board.mugen"), Why::Asked);
        wait(&mut app);
        assert!(!unsaved(&app.state), "change {i} was saved");
    }
    let c = &mut app.state;
    c.add_page();
    c.file.kept = Kept::now(c);
    c.step_page(-1);
    c.step_page(1);
    c.selection = c.objects().iter().map(|o| o.id).collect();
    assert!(!unsaved(c));
    // Only while it is being made, and not once it is called off.
    draw(c);
    c.file.kept = Kept::now(c);
    let moved = c.objects()[0].with(|o| o.frame.center[0] += 5.0);
    c.try_objects(vec![moved]);
    assert!(unsaved(c));
    c.cancel_work();
    assert!(!unsaved(c));
}

#[test]
fn an_empty_text_box_is_no_change() {
    let mut app = app();
    app.update(|c, _| c.set_tool(Tool::Text));
    app.pointer_down(500.0, 300.0);
    app.pointer_up(500.0, 300.0);
    settle(&mut app);
    assert!(app.state.editing.is_some());
    assert!(!unsaved(&app.state));
    key(&mut app, Key::Text("Hi".into()), Mods::NONE);
    settle(&mut app);
    assert!(unsaved(&app.state));
}

#[test]
fn saving_takes_along_what_is_being_typed_and_decoded() {
    let folder = Folder::new("typed");
    let path = folder.at("board.mugen");
    let mut app = app();
    app.update(|c, _| c.set_tool(Tool::Text));
    app.pointer_down(500.0, 300.0);
    app.pointer_up(500.0, 300.0);
    settle(&mut app);
    key(&mut app, Key::Text("Hi".into()), Mods::NONE);
    app.update(|c, _| {
        tools::image::take(c, PNG, "mark".into(), None);
        want(c, path.clone(), Why::Asked);
    });
    wait(&mut app);
    let board = read(&path).unwrap();
    let [words, picture] = &board.pages[0].objects[..] else {
        panic!("both are there");
    };
    assert!(matches!(&words.body, Body::Text(text) if text.words == "Hi"));
    assert!(matches!(&picture.body, Body::Image(image) if *image.picture.bytes == *PNG));
    assert!(!unsaved(&app.state));
}

#[test]
fn export_always_asks_for_a_place_and_import_makes_its_file_the_current_one() {
    let folder = Folder::new("place");
    let path = folder.at("board.mugen");
    let mut app = app();
    app.update(|c, _| draw(c));
    click(&mut app, prompts::BUTTON);
    assert!(has(&app, "menu-file"));
    click(&mut app, prompts::BUTTON);
    export(&mut app);
    assert!(!has(&app, "app-menu"));
    let kind = app.file_dialog().map(|(kind, _)| kind);
    assert_eq!(kind, Some(FileDialogKind::Save));
    app.resolve_file_dialog(None).unwrap();
    settle(&mut app);
    assert!(unsaved(&app.state) && app.state.file.path.is_none());
    click(&mut app, "export-cancel");

    export(&mut app);
    // Typed without the ending.
    app.resolve_file_dialog(Some(folder.at("board"))).unwrap();
    wait(&mut app);
    assert!(path.exists() && !unsaved(&app.state));
    app.update(|c, _| draw(c));
    export(&mut app);
    let asked = app.file_dialog().and_then(|(_, o)| o.file_name.clone());
    assert_eq!(asked.as_deref(), Some("board.mugen"));
    let other = folder.at("other.mugen");
    app.resolve_file_dialog(Some(other.clone())).unwrap();
    wait(&mut app);
    assert_eq!(app.state.file.path.as_ref(), Some(&other));
    assert_eq!(read(&other).unwrap().pages[0].objects.len(), 2);
    assert_eq!(read(&path).unwrap().pages[0].objects.len(), 1);
    app.state.file.path = Some(path);

    app.update(|c, _| {
        c.add_page();
        c.selection = vec![1];
    });
    click(&mut app, prompts::BUTTON);
    click(&mut app, "menu-file");
    click(&mut app, "menu-import");
    click(&mut app, "import-browse");
    app.resolve_file_dialog(Some(other.clone())).unwrap();
    settle(&mut app);
    assert!(has(&app, "file-warning"), "it warns first");
    click(&mut app, "file-cancel");
    assert_eq!(app.state.pages().len(), 2);
    click(&mut app, prompts::BUTTON);
    click(&mut app, "menu-file");
    click(&mut app, "menu-import");
    click(&mut app, "import-browse");
    app.resolve_file_dialog(Some(other.clone())).unwrap();
    settle(&mut app);
    click(&mut app, "file-replace");
    landed(&mut app);
    let c = &app.state;
    assert_eq!((c.pages().len(), c.objects().len()), (1, 2));
    assert!(!has(&app, "file-warning"));
    assert_eq!(c.file.path.as_ref(), Some(&other));
    assert!(!c.can_undo() && !c.can_redo() && c.selection.is_empty() && !unsaved(c));
}

#[test]
fn an_empty_board_loads_without_a_warning_and_a_picture_on_its_way_does_not() {
    let (_folder, path, _) = saved("empty");
    let mut app = app();
    app.update(browse);
    app.resolve_file_dialog(Some(path.clone())).unwrap();
    landed(&mut app);
    assert!(!app.state.file.asks() && app.state.file.path.is_some());
    let mut app = self::app();
    app.update(|c, tx| {
        tools::image::take(c, PNG, "mark".into(), None);
        browse(c, tx);
    });
    app.resolve_file_dialog(Some(path)).unwrap();
    app.frame(0.0);
    assert!(app.state.file.asks() && app.state.file.path.is_none());
}

/// Draws frames until everything on its way in is here.
fn arrive(app: &mut Runtime<Canvas>) {
    for _ in 0..2000 {
        app.frame(0.001);
        if app.state.file.reading.is_empty() {
            return settle(app);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never read");
}

#[test]
fn files_of_other_programs_join_the_board_as_one_step() {
    let (folder, path, mut app) = saved("others");
    let page = |id: &str, name: &str| {
        format!(r#"{{"id":"page:{id}","typeName":"page","name":"{name}","index":"{id}"}}"#)
    };
    let shape = |id: &str, kind: &str| {
        format!(
            r#"{{"id":"shape:{id}{kind}","typeName":"shape","type":"{kind}","x":0,"y":0,
            "rotation":0,"index":"a1","parentId":"page:{id}","isLocked":false,"opacity":1,
            "meta":{{}},"props":{{"geo":"ellipse","w":80,"h":60}}}}"#
        )
    };
    let file = |records: &[String]| {
        format!(
            r#"{{"tldrawFileFormatVersion":1,"schema":{{"schemaVersion":2,"sequences":{{}}}},
            "records":[{}]}}"#,
            records.join(",")
        )
    };
    let (one, two) = (page("a1", "First"), page("a2", "Second"));
    let whole = folder.at("whole.tldr");
    std::fs::write(
        &whole,
        file(&[one, two, shape("a1", "geo"), shape("a2", "geo")]),
    )
    .unwrap();
    app.update(browse);
    app.resolve_file_dialog(Some(whole)).unwrap();
    arrive(&mut app);
    let names = |app: &Runtime<Canvas>| -> Vec<String> {
        app.state.pages().iter().map(|p| p.name.clone()).collect()
    };
    assert_eq!(names(&app), ["Page 1", "First", "Second"]);
    assert_eq!(app.state.page().name, "First");
    assert_eq!(
        app.state.file.path.as_ref(),
        Some(&path),
        "autosave goes on as before"
    );
    assert!(unsaved(&app.state) && !app.state.file.asks());
    assert!(app.state.said().unwrap().contains("2 new pages"));
    app.update(|c, _| c.undo());
    assert_eq!((names(&app).len(), app.state.objects().len()), (1, 1));
    app.update(|c, _| c.redo());
    assert_eq!(names(&app), ["Page 1", "First", "Second"]);

    // What was changed is told, and what cannot be read leaves the board alone.
    let odd = folder.at("odd.TLDR");
    std::fs::write(&odd, file(&[page("a1", ""), shape("a1", "hologram")])).unwrap();
    app.update(browse);
    app.resolve_file_dialog(Some(odd)).unwrap();
    arrive(&mut app);
    assert!(matches!(app.state.file.asking, Some(Asking::Changed(..))));
    assert!(has(&app, "file-warning"));
    click(&mut app, "file-cancel");
    let before = names(&app);
    let bad = folder.at("bad.excalidraw");
    std::fs::write(&bad, "{\"type\":").unwrap();
    app.update(browse);
    app.resolve_file_dialog(Some(bad)).unwrap();
    arrive(&mut app);
    assert!(matches!(app.state.file.asking, Some(Asking::NotLoaded(_))));
    assert_eq!(names(&app), before);
}

#[test]
fn a_name_the_file_window_did_not_ask_about_is_asked_about() {
    let (folder, path, mut app) = saved("overwrite");
    let before = std::fs::read(&path).unwrap();
    app.update(|c, tx| {
        draw(c);
        save_elsewhere(c, Why::Asked, tx);
    });
    app.resolve_file_dialog(Some(folder.at("board"))).unwrap();
    settle(&mut app);
    let asked = app.file_dialog().and_then(|(_, o)| o.file_name.clone());
    assert_eq!(asked.as_deref(), Some("board.mugen"));
    assert!(std::fs::read(&path).unwrap() == before);
}

#[test]
fn a_failed_save_says_so_and_leaves_everything_as_it_was() {
    let (folder, path, mut app) = saved("failed");
    let before = std::fs::read(&path).unwrap();
    app.update(|c, _| draw(c));
    // A folder is in the way.
    let taken = folder.at("folder.mugen");
    std::fs::create_dir_all(taken.join("full")).unwrap();
    want(&mut app.state, taken, Why::Asked);
    wait(&mut app);
    assert!(matches!(app.state.file.asking, Some(Asking::NotSaved(..))));
    assert!(has(&app, "file-elsewhere"));
    assert!(unsaved(&app.state));
    assert_eq!(app.state.file.path.as_ref(), Some(&path));
    assert!(std::fs::read(&path).unwrap() == before);
    assert_eq!(folder.files(), 2, "nothing half-written stays behind");
}

#[test]
fn closing_waits_for_the_file() {
    let folder = Folder::new("closing");
    let path = folder.at("board.mugen");
    let mut app = app();
    app.update(|c, tx| {
        draw(c);
        assert!(!may_close(c, tx));
        assert!(!may_close(c, tx), "asking again changes nothing");
    });
    settle(&mut app);
    let all = app.elements();
    let focused = all
        .iter()
        .find(|e| e.focused)
        .and_then(|e| e.key.as_deref());
    assert_eq!(focused, Some("file-save-close"));
    // Keys do nothing to the board meanwhile.
    let mods = Mods {
        cmd: true,
        ..Mods::NONE
    };
    key(&mut app, Key::Text("z".into()), mods);
    assert_eq!(app.state.objects().len(), 1);
    key(&mut app, Key::Escape, Mods::NONE);
    settle(&mut app);
    assert!(!app.state.file.asks() && !app.take_user_close_request());

    app.update(|c, tx| assert!(!may_close(c, tx)));
    settle(&mut app);
    click(&mut app, "file-save-close");
    app.resolve_file_dialog(None).unwrap();
    settle(&mut app);
    assert!(!app.take_user_close_request(), "no place, no closing");
    app.update(|c, tx| assert!(!may_close(c, tx)));
    settle(&mut app);
    click(&mut app, "file-save-close");
    app.resolve_file_dialog(Some(path.clone())).unwrap();
    wait(&mut app);
    assert!(path.exists());
    assert!(app.take_user_close_request());
    app.update(|c, tx| assert!(may_close(c, tx)));
}

#[test]
fn typing_goes_on_after_closing_is_called_off() {
    let mut app = app();
    app.update(|c, _| c.set_tool(Tool::Text));
    app.pointer_down(500.0, 300.0);
    app.pointer_up(500.0, 300.0);
    settle(&mut app);
    key(&mut app, Key::Text("Hi".into()), Mods::NONE);
    app.update(|c, tx| assert!(!may_close(c, tx)));
    settle(&mut app);
    click(&mut app, "file-cancel");
    key(&mut app, Key::Text("gh".into()), Mods::NONE);
    let typed = app.state.editing.as_ref().map(|e| e.edit.text.to_owned());
    assert_eq!(typed.as_deref(), Some("High"));
}

#[test]
fn closing_without_saving_only_gives_up_what_was_there() {
    let mut app = app();
    app.update(|c, tx| {
        draw(c);
        assert!(!may_close(c, tx));
    });
    settle(&mut app);
    click(&mut app, "file-drop");
    assert!(app.take_user_close_request());
    app.update(|c, tx| {
        assert!(may_close(c, tx) && may_close(c, tx), "both hooks ask");
        draw(c);
        assert!(!may_close(c, tx));
    });
}

#[test]
fn autosave_writes_once_the_board_rests() {
    let (_folder, path, mut app) = saved("autosave");
    let count = || read(&path).unwrap().pages[0].objects.len();
    app.update(|c, _| draw(c));
    pass(&mut app, REST * 2.0);
    assert!(app.state.file.writing.is_none(), "it is off at first");
    app.update(|c, _| app_settings::put(c, Set::Autosave, 1.0));
    app.frame(0.01);
    pass(&mut app, REST / 2.0);
    app.update(|c, _| draw(c));
    pass(&mut app, REST / 2.0);
    pass(&mut app, REST / 2.0);
    assert!(app.state.file.writing.is_none(), "still being worked on");
    pass(&mut app, REST);
    wait(&mut app);
    assert_eq!(count(), 3);
    assert!(!unsaved(&app.state));

    // Words are written while the caret stays in them.
    app.update(|c, _| c.set_tool(Tool::Text));
    app.pointer_down(500.0, 300.0);
    app.pointer_up(500.0, 300.0);
    settle(&mut app);
    key(&mut app, Key::Text("Hi".into()), Mods::NONE);
    app.frame(0.01);
    pass(&mut app, REST + 0.1);
    app.frame(0.01);
    wait(&mut app);
    assert!(app.state.editing.is_some());
    assert_eq!(count(), 4);
    assert!(!unsaved(&app.state));
    // Called off, they are still in the file.
    app.update(|c, _| {
        c.editing = None;
        c.drop_objects();
        assert!(unsaved(c));
    });
}

#[test]
fn cells_keep_what_does_not_show() {
    let mut c = Canvas::default();
    full(&mut c);
    let mut board = decode(&encode(&c.board()).unwrap()).unwrap();
    let Body::Data(table) = &mut Arc::get_mut(&mut board.pages[0].objects[7]).unwrap().body else {
        panic!("the table is the eighth");
    };
    table.look.rows = 2.0;
    assert_eq!(table.cell([1, 0]).unwrap().words, "c");
}

#[test]
fn reset_empties_one_page_and_one_undo_fills_it_again() {
    let mut app = app();
    app.update(|c, _| {
        full(c);
        c.select_page(1);
        let locked = c.objects()[0].with(|o| o.locked = true);
        let mut all = c.objects().to_vec();
        all[0] = locked;
        // What is behind a marker would stay, as what is on hidden layers does.
        for object in &mut all {
            *object = object.with(|o| o.veil = None);
        }
        c.commit_objects(all);
    });
    settle(&mut app);
    let revs = |c: &Canvas| c.objects().iter().map(|o| o.rev).collect::<Vec<_>>();
    let (before, paper) = (revs(&app.state), *app.state.paper());
    let other = app.state.pages()[1].objects.len();
    click(&mut app, prompts::BUTTON);
    click(&mut app, "menu-canvas");
    click(&mut app, "menu-clear");
    click(&mut app, "menu-clear-this");
    let c = &app.state;
    assert!(c.objects().is_empty() && !before.is_empty() && *c.paper() == paper);
    assert!(c.pages().len() == 2 && c.pages()[1].objects.len() == other);
    app.update(|c, _| c.undo());
    assert_eq!(revs(&app.state), before);
}

#[test]
fn the_keyboard_goes_through_the_whole_menu() {
    let mut app = app();
    app.update(|c, tx| {
        draw(c);
        tx.focus(prompts::BUTTON, true);
    });
    settle(&mut app);
    key(&mut app, Key::Enter, Mods::NONE);
    settle(&mut app);
    let through = |app: &mut Runtime<Canvas>, order: &[&str]| {
        for name in order {
            let at = app.presented_focus_key().map(str::to_owned);
            assert_eq!(at, Some(format!("menu-{name}")));
            key(app, Key::Down, Mods::NONE);
            settle(app);
        }
    };
    through(
        &mut app,
        &["file", "canvas", "together", "clock", "palette", "settings"],
    );
    for (enter, leave) in [(Key::Right, Key::Left), (Key::Enter, Key::Escape)] {
        key(&mut app, enter.clone(), Mods::NONE);
        settle(&mut app);
        through(
            &mut app,
            &[
                "new", "save", "save-as", "import", "export", "print", "copy-png",
            ],
        );
        key(&mut app, leave.clone(), Mods::NONE);
        settle(&mut app);
        assert!(!has(&app, "menu-file-entries") && has(&app, "app-menu"));
        assert_eq!(app.presented_focus_key(), Some("menu-file"));
        key(&mut app, Key::Down, Mods::NONE);
        settle(&mut app);
        key(&mut app, enter, Mods::NONE);
        settle(&mut app);
        through(&mut app, &["find", "code", "mind-map", "components", "clear", "views", "present", "focus"]);
        // One more menu in, and out again step by step.
        key(&mut app, Key::Right, Mods::NONE);
        settle(&mut app);
        through(&mut app, &["find-this", "find-all"]);
        key(&mut app, leave.clone(), Mods::NONE);
        settle(&mut app);
        assert_eq!(app.presented_focus_key(), Some("menu-find"));
        assert!(!has(&app, "menu-find-entries") && has(&app, "menu-canvas-entries"));
        key(&mut app, leave, Mods::NONE);
        key(&mut app, Key::Up, Mods::NONE);
        settle(&mut app);
    }
    key(&mut app, Key::Escape, Mods::NONE);
    settle(&mut app);
    assert!(!has(&app, "app-menu"));
    assert_eq!(app.presented_focus_key(), Some(prompts::BUTTON));

    // The settings come out of the button too.
    click(&mut app, prompts::BUTTON);
    click(&mut app, "menu-settings");
    assert!(app.state.app_settings.is_some());
    assert_eq!(app.presented_focus_key(), Some("app-search"));
    key(&mut app, Key::Escape, Mods::NONE);
    settle(&mut app);
    assert!(app.state.app_settings.is_none() && !app.state.file.menu);
}

#[test]
fn the_pages_rise_out_of_the_warning() {
    let mut app = app();
    app.update(|c, tx| {
        draw(c);
        (0..3).for_each(|_| c.add_page());
        assert!(!may_close(c, tx));
    });
    let sheet = format!("warning-sheet-{}", app.state.active_page_id());
    app.frame(0.016);
    let top = |app: &Runtime<Canvas>, key: &str| app.presented(key).unwrap().0[1];
    let from = top(&app, &sheet);
    settle(&mut app);
    let card = top(&app, "file-warning");
    assert!(from > top(&app, &sheet) + 60.0, "{from}");
    assert!(top(&app, &sheet) < card - 100.0);
    let all = app.elements();
    let sheets = all.iter().filter_map(|e| e.key.as_deref());
    let sheets = sheets.filter(|key| key.starts_with("warning-sheet-"));
    assert_eq!(sheets.count(), 3, "of four pages");

    // Return saves, also where only the pointer was used.
    key(&mut app, Key::Enter, Mods::NONE);
    settle(&mut app);
    let kind = app.file_dialog().map(|(kind, _)| kind);
    assert_eq!(kind, Some(FileDialogKind::Save));
}

#[test]
fn a_board_that_takes_long_says_so_and_can_be_stopped() {
    let folder = Folder::new("slow");
    let mut app = app();
    draw(&mut app.state);
    settle(&mut app);
    let before = app.state.board();
    let wait = |app: &mut Runtime<Canvas>| {
        let (tell, done) = channel();
        let path = folder.at("slow.mugen");
        let progress = Default::default();
        let coming = Coming { done, progress };
        app.state.file.opening = Some(Opening {
            coming,
            path,
            lost: None,
        });
        app.frame(0.01);
        tell
    };
    let tell = wait(&mut app);
    // One that is quick shows nothing, but nothing can be done to the board meanwhile either.
    assert!(!has(&app, prompts::GIVE_UP) && app.state.file.asks());
    pass(&mut app, 0.6);
    assert!(has(&app, prompts::GIVE_UP));
    click(&mut app, prompts::GIVE_UP);
    assert!(app.state.file.opening.is_none() && tell.send(Err(Refused::Damaged)).is_err());
    same(&before, &app.state.board());
    // Escape stops it too, and what comes in time is taken.
    let _tell = wait(&mut app);
    key(&mut app, Key::Escape, Mods::NONE);
    assert!(app.state.file.opening.is_none());
    let tell = wait(&mut app);
    tell.send(Ok(Canvas::default().board())).unwrap();
    app.frame(0.01);
    assert!(app.state.objects().is_empty() && app.state.file.path.is_some());
}

#[test]
fn pages_that_take_long_leave_the_board_free() {
    let mut app = app();
    settle(&mut app);
    let (_tell, done) = channel();
    let progress = Default::default();
    app.update(|c, _| add(c, "Slow".into(), Coming { done, progress }));
    pass(&mut app, 0.2);
    assert!(!has(&app, "importing") && !app.state.file.asks());
    pass(&mut app, 0.6);
    assert!(has(&app, "importing"));
    click(&mut app, "importing-cancel");
    settle(&mut app);
    assert!(!has(&app, "importing") && app.state.file.reading.is_empty());
}

/// Another Mugen that looks for what was left behind in `room`.
fn started(room: &std::path::Path) -> Runtime<Canvas> {
    let mut app = Runtime::new(
        Canvas::default(),
        view,
        (1000.0, 700.0),
        Env::new(true, 1.0),
    );
    app.state.file.recovery.room = Some(room.to_owned());
    app.poll = Some(frame);
    app.hooks.on_key_capture = Some(shortcuts::press);
    app.frame(0.0);
    settle(&mut app);
    app
}

/// Draws frames until the copy has everything.
fn copied(app: &mut Runtime<Canvas>) {
    for _ in 0..2000 {
        app.frame(0.05);
        if recovery::holds(&app.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never copied");
}

#[test]
fn what_a_crash_leaves_behind_comes_back_and_goes_once_it_is_saved() {
    let folder = Folder::new("recover");
    let room = folder.at("room");
    let path = folder.at("board.mugen");
    let mut app = started(&room);
    app.update(|c, _| {
        draw(c);
        want(c, path.clone(), Why::Asked);
    });
    wait(&mut app);
    app.update(|c, _| draw(c));
    copied(&mut app);

    // One that still runs keeps its own.
    let other = started(&room);
    assert!(!other.state.file.asks());
    drop(other);
    drop(app);

    let mut app = started(&room);
    assert_eq!(app.state.file.asking, Some(Asking::Recover));
    click(&mut app, "file-recover");
    landed(&mut app);
    assert_eq!(app.state.objects().len(), 2);
    assert_eq!(app.state.file.path(), Some(&*path));
    assert!(unsaved(&app.state), "the file still lacks it");
    assert_eq!(read(&path).unwrap().pages[0].objects.len(), 1);
    let ctrl = Mods {
        cmd: true,
        ..Mods::NONE
    };
    key(&mut app, Key::Command('s'), ctrl);
    wait(&mut app);
    assert_eq!(read(&path).unwrap().pages[0].objects.len(), 2);
    drop(app);
    assert!(!started(&room).state.file.asks(), "nothing is left");
}

#[test]
fn a_file_that_is_newer_than_the_copy_is_not_saved_over() {
    let folder = Folder::new("newer");
    let room = folder.at("room");
    let path = folder.at("board.mugen");
    let mut app = started(&room);
    app.update(|c, _| {
        draw(c);
        want(c, path.clone(), Why::Asked);
    });
    wait(&mut app);
    app.update(|c, _| draw(c));
    copied(&mut app);
    drop(app);
    std::thread::sleep(Duration::from_millis(50));
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, bytes).unwrap();

    let mut app = started(&room);
    click(&mut app, "file-recover");
    landed(&mut app);
    assert_eq!(app.state.objects().len(), 2);
    assert_eq!(app.state.file.path(), None);
}

#[test]
fn closing_can_keep_the_board_for_the_next_time() {
    let folder = Folder::new("keep");
    let room = folder.at("room");
    let mut app = started(&room);
    app.update(|c, tx| {
        app_settings::put(c, Set::Leaving, recovery::KEEP as f64);
        draw(c);
        assert!(!may_close(c, tx), "it is copied first");
    });
    copied(&mut app);
    app.frame(0.01);
    assert!(app.take_user_close_request());
    app.update(|c, tx| assert!(may_close(c, tx)));
    drop(app);

    // `Canvas::default` reads the settings anew, so it is asked for here as usual.
    let mut app = started(&room);
    click(&mut app, "file-recover");
    landed(&mut app);
    assert_eq!(app.state.objects().len(), 1);
}

#[test]
fn older_versions_are_kept_up_to_a_number_and_nothing_else_is_deleted() {
    let folder = Folder::new("older");
    let path = folder.at("board.mugen");
    let mut c = Canvas::default();
    app_settings::put(&mut c, Set::Older, 1.0);
    app_settings::put(&mut c, Set::OlderAt, 1.0);
    app_settings::put(&mut c, Set::OlderEvery, 0.0);
    app_settings::put(&mut c, Set::OlderCount, 2.0);
    let rules = previous_versions::Rules::now().unwrap();
    assert!(previous_versions::write(&c.board(), &path, Some(&rules)).unwrap());
    let kept = folder.at("board older versions");
    assert!(!kept.exists(), "there was none before");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("board mine.mugen"), "mine").unwrap();
    for _ in 0..4 {
        draw(&mut c);
        assert!(previous_versions::write(&c.board(), &path, Some(&rules)).unwrap());
    }
    let mut names: Vec<_> = (std::fs::read_dir(&kept).unwrap())
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["board 3.mugen", "board 4.mugen", "board mine.mugen"]
    );
    let last = kept.join("board 4.mugen");
    assert_eq!(read(&last).unwrap().pages[0].objects.len(), 3);
    assert!(previous_versions::is_one(&last) && !previous_versions::is_one(&path));
}

#[test]
fn a_new_board_asks_first_and_leaves_the_old_file_alone() {
    let (_folder, path, mut app) = saved("new");
    let ctrl = Mods {
        cmd: true,
        ..Mods::NONE
    };
    app.update(|c, _| draw(c));
    key(&mut app, Key::Command('n'), ctrl);
    settle(&mut app);
    assert_eq!(app.state.file.asking, Some(Asking::New));
    click(&mut app, "file-cancel");
    assert_eq!(app.state.objects().len(), 2);

    key(&mut app, Key::Command('n'), ctrl);
    settle(&mut app);
    click(&mut app, "file-save-new");
    wait(&mut app);
    assert!(app.state.objects().is_empty() && app.state.file.path().is_none());
    assert!(!unsaved(&app.state));
    assert_eq!(read(&path).unwrap().pages[0].objects.len(), 2);

    app.update(|c, _| draw(c));
    key(&mut app, Key::Command('n'), ctrl);
    settle(&mut app);
    click(&mut app, "file-drop-new");
    assert!(app.state.objects().is_empty() && !app.state.file.asks());
    key(&mut app, Key::Command('n'), ctrl);
    assert!(!app.state.file.asks(), "there is nothing to lose");
    assert_eq!(read(&path).unwrap().pages[0].objects.len(), 2);
}
