//! Boards that go out and come back, and files that are not what they seem.

use super::*;
use crate::object::frame::{Frame, View};
use crate::object::shape::{Bind, Dash, Fill, Head, Look as ShapeLook, ShapeBody, entry};
use crate::object::text::{Look as TextLook, Sizing, TextBody};
use crate::object::{AlignX, Body, Object, data, image, layers, math};
use crate::pages::paper::Model;
use rune::{Color, el};
use std::sync::atomic::AtomicBool;

/// Objects as they look on paper, as rows of red, green, blue.
pub fn painted(objects: &[Arc<Object>], fill: u32, around: [f64; 4], zoom: f64) -> Image {
    try_painted(objects, fill, around, zoom).unwrap()
}

/// Nothing if there are effects among them that need a graphics card.
pub fn try_painted(
    objects: &[Arc<Object>],
    fill: u32,
    [l, t, r, b]: [f64; 4],
    zoom: f64,
) -> Option<Image> {
    use rune::render::cpu_boot::{Scene, Target, paint};
    let size = [
        ((r - l) * zoom).ceil() as u32,
        ((b - t) * zoom).ceil() as u32,
    ];
    let [w, h] = size.map(|v| v as f32);
    type Model = (Vec<Arc<Object>>, View, u32);
    let paper = |(objects, view, fill): &Model, _: &mut rune::Cx<Model>| {
        let clip = [0.0, 0.0, view.size[0], view.size[1]];
        el().size(view.size[0] as f32, view.size[1] as f32)
            .fill(Color::srgb(*fill))
            .children(layers(objects, view, clip, Color::BLACK, false))
    };
    let view = View {
        origin: [-l * zoom, -t * zoom],
        zoom,
        size: size.map(f64::from),
    };
    let env = rune::Env::new(true, 1.0);
    let mut app = rune::Runtime::new((objects.to_vec(), view, fill), paper, (w, h), env);
    app.frame(0.0);
    let mut pixels = vec![0; (size[0] * size[1] * 4) as usize];
    let scene = Scene::new(
        app.instances(),
        &app.text.atlas,
        &app.images,
        size.into(),
        [0.0; 4],
    )
    .spatial_nodes(app.spatial_nodes());
    paint(&scene, &mut Target::new(&mut pixels, size[0], size[1]), 1).ok()?;
    let rgb = pixels.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    Some(Image { size, rgb })
}

pub struct Image {
    pub size: [u32; 2],
    pub rgb: Vec<u8>,
}

/// Paints a page to a file, for looking at it.
fn show(objects: &[Arc<Object>], paper: &Paper, to: &str) {
    let around = paper.sheet().or_else(|| {
        let [l, t, r, b] = crate::object::extent(objects)?;
        Some([l - 20.0, t - 20.0, r + 20.0, b + 20.0])
    });
    let around = around.unwrap_or([0.0, 0.0, 100.0, 100.0]);
    let zoom = (1400.0 / (around[2] - around[0]).max(around[3] - around[1])).min(4.0);
    let Image { size, rgb } = painted(objects, paper.color.unwrap_or(0xff_ffff), around, zoom);
    let rgba: Vec<u8> = rgb
        .chunks(3)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    let png = rune::encode_png_rgba8(size[0], size[1], &rgba).unwrap();
    std::fs::write(to, png).unwrap();
}

/// Reads the file in `INFINITY_IN` and paints its pages next to `INFINITY_OUT`, for looking
/// at files that are not in the repo. Without one it writes and reads the board of these tests.
#[test]
#[ignore = "for looking at a file by hand"]
fn look() {
    let Ok(to) = std::env::var("INFINITY_OUT") else {
        return;
    };
    let Ok(from) = std::env::var("INFINITY_IN") else {
        let leaves = board();
        show(
            &leaves[0].objects,
            &leaves[0].paper,
            &format!("{to}-board.png"),
        );
        for kind in [Kind::Excalidraw, Kind::Tldraw] {
            for keep in [true, false] {
                let options = Options { keep, paper: true };
                let (bytes, notes) = write(kind, &leaves, options, &drawn(&leaves)).unwrap();
                println!("{kind:?} out: {:#?}", notes.lines());
                std::fs::write(format!("{to}-{keep}.{}", kind.ending()), &bytes).unwrap();
                let back = read(kind, &bytes, "back").unwrap();
                println!("{kind:?} in: {:#?}", back.notes.lines());
                let sheet = &back.sheets[0];
                let to = format!("{to}-{keep}-{}.png", kind.ending());
                show(&sheet.objects, &sheet.paper, &to);
            }
        }
        return;
    };
    let path = std::path::Path::new(&from);
    let kind = Kind::of(path).unwrap();
    let start = std::time::Instant::now();
    let brought = read(kind, &std::fs::read(path).unwrap(), "look").unwrap();
    println!(
        "read in {:?}: {:#?}",
        start.elapsed(),
        brought.notes.lines()
    );
    for (i, sheet) in brought.sheets.iter().enumerate() {
        println!("{}: {} objects", sheet.name, sheet.objects.len());
        for object in sheet.objects.iter().take(40) {
            println!(
                "  {:?} {:?} {:?}",
                object.kind(),
                object.frame,
                object.group
            );
        }
        show(&sheet.objects, &sheet.paper, &format!("{to}-{i}.png"));
    }
}

pub fn shape(id: &str, at: [f64; 4], look: ShapeLook) -> Object {
    let mut body = ShapeBody::new(entry(id), look);
    let mut frame = Frame::around(at);
    if body.entry.has_ends() {
        body.place(&mut frame, &[[at[0], at[1]], [at[2], at[3]]]);
    }
    Object::new(frame, Body::Shape(body))
}

/// Four columns of colour, as a file.
pub fn picture() -> Arc<Picture> {
    let row = [0xff0000ffu32, 0x00ff00ff, 0x0000ffff, 0xffffffff];
    let rgba: Vec<u8> = row.repeat(2).iter().flat_map(|c| c.to_be_bytes()).collect();
    let png = rune::encode_png_rgba8(4, 2, &rgba).unwrap();
    object_builders::Pictures::new().decode(png).unwrap()
}

/// Pictures of what the other formats only have pictures for.
fn drawn(leaves: &[Leaf]) -> Drawn {
    let mut painter = scene::Painter::new();
    print_layout::pictures(&mut painter, leaves, false, 96.0, &AtomicBool::new(false))
}

/// One of everything there is.
pub fn board() -> Vec<Leaf> {
    let solid = |color| ShapeLook {
        fill: Fill::Solid,
        color: Some(color),
        ..ShapeLook::default()
    };
    let mut card = shape("rounded", [0.0, 0.0, 200.0, 120.0], solid(0xffd8a8));
    if let Body::Shape(body) = &mut card.body {
        body.words = "In a box that is wide enough".into();
    }
    let mut star = shape("star", [300.0, 0.0, 420.0, 120.0], solid(0x40c057));
    star.frame.angle = 0.3;
    star.group = Some(crate::object::fresh());
    let mut ring = shape("ring", [500.0, 0.0, 620.0, 120.0], solid(0x4dabf7));
    ring.group = star.group;
    let mut link = shape(
        "arrow",
        [200.0, 60.0, 300.0, 60.0],
        ShapeLook {
            width: 3.0,
            dash: Dash::Dashed,
            head_start: Head::Diamond,
            ..ShapeLook::default()
        },
    );
    let binds = [(card.id, [0.5, 0.0]), (star.id, [-0.5, 0.0])];
    let binds = binds.map(|(object, at)| {
        Some(Bind {
            object,
            at: Some(at),
        })
    });
    let all = [card.clone(), star.clone()].map(Arc::new);
    crate::object::shape::set_ends(&mut link, [[200.0, 60.0], [300.0, 60.0]], binds, &all, &[]);
    let mut note = TextBody::new(
        "A note\nwith two lines".into(),
        TextLook {
            fill: true,
            sizing: Sizing::Fixed,
            align: AlignX::Center,
            ..TextLook::default()
        },
    );
    note.parts.restyle(2, 6, |style| style.bold = true);
    let mut note = Object::new(Frame::around([0.0, 200.0, 200.0, 400.0]), Body::Text(note));
    note.locked = true;
    let samples: Vec<[f64; 3]> = (0..60)
        .map(|i| {
            let t = f64::from(i) / 10.0;
            [
                250.0 + t * 30.0,
                300.0 + t.sin() * 40.0,
                1.0 + t.cos().abs() * 2.0,
            ]
        })
        .collect();
    let look = crate::object::ink::Look {
        size: 6.0,
        color: Some(0xe03131),
        opacity: 60.0,
        ..crate::object::ink::Look::default()
    };
    let ink = object_builders::ink(look, &samples).unwrap();
    let mut picture = object_builders::picture(
        picture(),
        Frame::around([500.0, 200.0, 620.0, 280.0]),
        image::Look::default(),
    );
    picture.frame.flip = [true, false];
    if let Body::Image(body) = &mut picture.body {
        body.look.set_crop([10.0, 0.0, 20.0, 0.0]);
    }
    let mut table = data::DataBody::starter(data::Look::default());
    table.cell_mut([1, 1]).unwrap().words = "In a cell".into();
    let place = table.fit(&Frame::around([0.0, 450.0, 300.0, 600.0]));
    let table = Object::new(place, Body::Data(table));
    let curve = shape("curve", [400.0, 450.0, 500.0, 550.0], ShapeLook::default());
    let own = [[r"\half".to_owned(), r"\frac{1}{2}".to_owned()]];
    let mut formula = math::MathBody::new(r"\half + x^{2}", &own, math::Look::default());
    formula.highlight("x", Some(0xe03131));
    let place = formula.fit(&Frame::around([550.0, 450.0, 700.0, 550.0]));
    let formula = Object::new(place, Body::Math(formula));
    let first = [
        card, star, ring, link, note, ink, picture, table, curve, formula,
    ];
    let leaf = |name: &str, paper: Paper, objects: Vec<Object>| Leaf {
        name: name.into(),
        fill: paper.color.unwrap_or(0xff_ffff),
        ink: 0x1e_1e1e,
        paper,
        objects: objects.into_iter().map(Arc::new).collect(),
        stack: Default::default(),
        tint: Default::default(),
    };
    let grid = Paper {
        infinite: true,
        color: Some(0xfff9db),
        model: Model::Grid,
        ..Paper::default()
    };
    let sheet = Paper {
        infinite: false,
        ..Paper::default()
    };
    let other = shape("ellipse", [10.0, 10.0, 90.0, 60.0], solid(0xffffff));
    vec![
        leaf("Everything", grid, first.into()),
        leaf("A sheet", sheet, vec![other]),
    ]
}

/// What an object is, without the numbers that are new every time.
fn told(object: &Object, all: &[Arc<Object>]) -> String {
    use crate::file::Stored;
    let near = |v: f64| (v * 20.0).round() / 20.0 + 0.0;
    let place = |id: u64| all.iter().position(|o| o.id == id);
    let mut o = object.clone();
    let mut binds = Vec::new();
    let body = match &mut o.body {
        Body::Shape(shape) => {
            binds = shape
                .binds
                .iter()
                .flatten()
                .map(|b| place(b.object))
                .collect();
            shape.binds = [None; 2];
            shape
                .points
                .iter_mut()
                .flatten()
                .for_each(|v| *v = near(*v));
            format!("{:?}", shape.store())
        }
        Body::Text(text) => format!("{:?}", text.store()),
        Body::Data(data) => format!("{:?}", data.store()),
        Body::Math(math) => format!("{:?}", math.store()),
        Body::Graph(graph) => format!("{:?}", graph.store()),
        Body::Audio(audio) => format!("{:?} {}", audio.look, audio.sound.bytes.len()),
        Body::Image(image) => format!("{:?} {}", image.look, image.picture.bytes.len()),
        Body::Ink { stroke, .. } => format!("{:?} {}", stroke.look, stroke.points().count()),
    };
    let center = o.frame.center.map(near);
    // Ink is written point by point, so its box may be off by a hair.
    let size = o.frame.size.map(|v| v.round());
    format!(
        "{center:?} {size:?} {:.3} {:?} {} {} {binds:?} {body}",
        o.frame.angle,
        o.frame.flip,
        o.locked,
        o.group.is_some(),
    )
}

#[test]
fn a_board_comes_back_as_it_was() {
    for kind in [Kind::Excalidraw, Kind::Tldraw] {
        let leaves = board();
        let options = Options {
            keep: true,
            paper: true,
        };
        let (bytes, _) = write(kind, &leaves, options, &drawn(&leaves)).unwrap();
        let back = read(kind, &bytes, "file").unwrap();
        assert_eq!(back.sheets.len(), 2, "{kind:?}");
        assert_eq!(back.notes, Notes::default(), "{kind:?}");
        for (leaf, sheet) in leaves.iter().zip(&back.sheets) {
            assert_eq!(leaf.name, sheet.name);
            assert_eq!(leaf.paper, sheet.paper);
            let kinds = |all: &[Arc<Object>]| -> Vec<_> { all.iter().map(|o| o.kind()).collect() };
            assert_eq!(kinds(&leaf.objects), kinds(&sheet.objects), "{kind:?}");
            for (a, b) in leaf.objects.iter().zip(&sheet.objects) {
                let (a, b) = (told(a, &leaf.objects), told(b, &sheet.objects));
                let same = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
                let near = |s: &str| s[same.saturating_sub(80)..s.len().min(same + 80)].to_owned();
                assert!(a == b, "{kind:?}\n{}\n{}", near(&a), near(&b));
            }
        }
    }
}

#[test]
fn files_that_make_no_sense_are_refused() {
    for kind in [Kind::Excalidraw, Kind::Tldraw] {
        let refused = |bytes: &[u8]| read(kind, bytes, "file").err();
        assert_eq!(refused(b""), Some(Refused::Empty));
        assert_eq!(refused(b"\x89PNG\r\n"), Some(Refused::Not(kind)));
        assert_eq!(refused(b"{\"a\":1}"), Some(Refused::Not(kind)));
        let deep = [b"{\"a\":".as_slice(), &b"[".repeat(1 << 20)].concat();
        assert_eq!(refused(&deep), Some(Refused::Damaged));
        let options = Options {
            keep: true,
            paper: true,
        };
        let (bytes, _) = write(kind, &board(), options, &Drawn::new()).unwrap();
        assert_eq!(refused(&bytes[..bytes.len() / 2]), Some(Refused::Damaged));
        // Whatever a value is replaced with, reading ends one way or the other.
        let text = String::from_utf8(bytes).unwrap();
        let mut seed = 7u64;
        for junk in ["null", "-1e300", "\"x\"", "[]", "{}", "1e9", "0", "true"] {
            for _ in 0..6 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let nth = (seed >> 33) as usize;
                let _ = read(kind, spoiled(&text, nth, junk).as_bytes(), "file");
            }
        }
    }
}

/// `text` with one of its numbers, picked by `nth`, and every fiftieth after it replaced.
fn spoiled(text: &str, nth: usize, junk: &str) -> String {
    let (mut out, mut rest, mut i) = (String::new(), text, nth % 50);
    while let Some(at) = rest.find(':') {
        let (head, tail) = rest.split_at(at + 1);
        out.push_str(head);
        let end = tail.find([',', '}', ']']).unwrap_or(0);
        let number = tail[..end].parse::<f64>().is_ok();
        if number && i == 0 {
            out.push_str(junk);
            rest = &tail[end..];
        } else {
            rest = tail;
        }
        i = if number { (i + 49) % 50 } else { i };
    }
    out + rest
}
