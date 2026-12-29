//! Checks objects and papers as drawing steps, and the pixels made of them.

use super::pixels::Canvas;
use super::*;
use crate::formats::{object_builders, tests as board};
use crate::object::blend::Blend;
use crate::object::ink::Look as InkLook;
use crate::object::shape::{Dash, Fill, Head, Look as ShapeLook, Pattern, Ramp as Way};
use crate::object::text::{Look as TextLook, Overflow, Sizing, TextBody};
use crate::object::{AlignX, AlignY, Body, Object, image};
use std::sync::atomic::AtomicBool;

/// Objects that use what the board can do, each with room of its own.
pub fn gallery() -> Vec<(&'static str, Vec<Object>)> {
    let plain = ShapeLook::default();
    let solid = ShapeLook {
        fill: Fill::Solid,
        color: Some(0x4dabf7),
        ..ShapeLook::default()
    };
    let shape = |id: &str, look: &ShapeLook| {
        vec![board::shape(id, [20.0, 20.0, 180.0, 120.0], look.clone())]
    };
    let text = |words: &str, look: TextLook| {
        let mut body = TextBody::new(words.into(), look);
        body.parts.restyle(3, 8, |style| style.bold = true);
        body.parts.restyle(9, 12, |style| style.underline = true);
        body.parts
            .restyle(12, 15, |style| style.color = Some(0xe03131));
        vec![Object::new(
            Frame::around([20.0, 20.0, 180.0, 130.0]),
            Body::Text(body),
        )]
    };
    let ink = |look: InkLook, wave: f64| {
        let samples: Vec<[f64; 3]> = (0..50)
            .map(|i| {
                let t = f64::from(i) / 8.0;
                let r = look.size / 2.0 * (1.0 + wave * (t * 1.5).cos());
                [20.0 + t * 25.0, 70.0 + (t * 1.7).sin() * 40.0, r]
            })
            .collect();
        vec![object_builders::ink(look, &samples).unwrap()]
    };
    let pen = InkLook {
        size: 8.0,
        color: Some(0x2f9e44),
        ..InkLook::default()
    };
    let fixed = TextLook {
        sizing: Sizing::Fixed,
        ..TextLook::default()
    };
    let photo = |look| {
        vec![object_builders::picture(
            board::picture(),
            Frame::around([20.0, 20.0, 180.0, 120.0]),
            look,
        )]
    };
    let words = "Some words to be laid out in a box, office first";
    let mut turned = shape("star", &solid);
    turned[0].frame.angle = 0.4;
    turned[0].frame.flip = [true, false];
    // The eraser goes through all of it, from the left to the right.
    let mut rubbed = shape("rounded", &solid);
    let wide = InkLook {
        size: 30.0,
        ..InkLook::default()
    };
    let mut path = crate::object::ink::Stroke::styled(wide, [0.0, 75.0], None, 1.0, 0.0);
    path.extend([200.0, 75.0], None, 1.0);
    let home = rubbed[0].frame;
    rubbed[0].cuts.push(crate::object::Cut {
        path: Arc::new(path),
        home,
    });
    let mut boxed = shape("rounded", &solid);
    if let Body::Shape(body) = &mut boxed[0].body {
        body.words = "Inside a shape".into();
    }
    let mut mixed = shape("rectangle", &solid);
    let mut above = board::shape(
        "ellipse",
        [60.0, 40.0, 190.0, 140.0],
        ShapeLook {
            color: Some(0xffd43b),
            opacity: 80.0,
            blend: Blend::Multiply,
            ..solid.clone()
        },
    );
    above.locked = true;
    mixed.push(above);
    let mut all = vec![
        ("rounded", shape("rounded", &plain)),
        ("turned", turned),
        ("words", boxed),
        ("mixed", mixed),
        ("ring", shape("ring", &solid)),
        ("cloud", shape("cloud", &solid)),
        (
            "dashed",
            shape(
                "rounded",
                &ShapeLook {
                    dash: Dash::DashDot,
                    width: 5.0,
                    ..plain.clone()
                },
            ),
        ),
        (
            "dots",
            shape(
                "ellipse",
                &ShapeLook {
                    dash: Dash::Dotted,
                    width: 6.0,
                    stroke_opacity: 50.0,
                    ..plain.clone()
                },
            ),
        ),
        (
            "arrow",
            shape(
                "arrow",
                &ShapeLook {
                    width: 5.0,
                    head_start: Head::Diamond,
                    stroke_opacity: 50.0,
                    ..plain.clone()
                },
            ),
        ),
        ("curve", shape("curve", &plain)),
        (
            "shadow",
            shape(
                "rounded",
                &ShapeLook {
                    shadow: true,
                    ..solid.clone()
                },
            ),
        ),
        ("text", text(words, TextLook::default())),
        (
            "centred",
            text(
                words,
                TextLook {
                    align: AlignX::Center,
                    down: AlignY::Middle,
                    fill: true,
                    border: 3.0,
                    radius: 12.0,
                    outline: 1.0,
                    outline_color: Some(0xffd43b),
                    ..fixed.clone()
                },
            ),
        ),
        (
            "ellipsis",
            text(
                &words.repeat(3),
                TextLook {
                    overflow: Overflow::Ellipsis,
                    ..fixed.clone()
                },
            ),
        ),
        (
            "shrink",
            text(
                &words.repeat(3),
                TextLook {
                    overflow: Overflow::Shrink,
                    strike: true,
                    shadow: true,
                    ..fixed.clone()
                },
            ),
        ),
        ("even ink", ink(pen.clone(), 0.0)),
        ("ink", ink(pen.clone(), 0.8)),
        (
            "thin ink",
            ink(
                InkLook {
                    opacity: 40.0,
                    ..pen.clone()
                },
                0.5,
            ),
        ),
        (
            "soft ink",
            ink(
                InkLook {
                    hardness: 20.0,
                    size: 20.0,
                    ..pen.clone()
                },
                0.2,
            ),
        ),
        (
            "grainy ink",
            ink(
                InkLook {
                    grain: crate::object::ink::Grain::ALL[1],
                    grain_strength: 80.0,
                    size: 20.0,
                    ..pen.clone()
                },
                0.2,
            ),
        ),
        ("rubbed out", rubbed),
        ("picture", photo(image::Look::default())),
        (
            "round picture",
            photo(image::Look {
                radius: 30.0,
                border: 4.0,
                pixels: true,
                left: 25.0,
                shadow: true,
                ..image::Look::default()
            }),
        ),
    ];
    for way in [Way::Linear, Way::Radial] {
        all.push((
            "gradient",
            shape(
                "rectangle",
                &ShapeLook {
                    fill: Fill::Gradient,
                    color: Some(0xe03131),
                    color2: Some(0x4dabf7),
                    ramp: way,
                    ..plain.clone()
                },
            ),
        ));
    }
    for pattern in Pattern::ALL {
        all.push((
            "pattern",
            shape(
                "ellipse",
                &ShapeLook {
                    fill: Fill::Pattern,
                    pattern: *pattern,
                    ..plain.clone()
                },
            ),
        ));
    }
    let leaf = &board::board()[0];
    let table = leaf
        .objects
        .iter()
        .find(|o| matches!(o.body, Body::Data(_)));
    let mut table = Object::clone(table.unwrap());
    table.frame = Frame::around([20.0, 20.0, 180.0, 20.0 + table.frame.size[1]]);
    all.push(("table", vec![table]));
    all
}

/// The app's own painting and the one from the drawing steps are the same picture.
#[test]
fn steps_paint_what_the_board_paints() {
    // Letters are drawn for their size, so lines may break elsewhere at another one.
    const ZOOM: f64 = 1.0;
    const SIZE: [usize; 2] = [200, 150];
    let around = [0.0, 0.0, 200.0, 150.0];
    let mut painter = Painter::new();
    let mut far = Vec::new();
    for (i, (name, objects)) in gallery().into_iter().enumerate() {
        let items: Vec<Item> = objects
            .iter()
            .filter_map(|o| painter.object(o, Color::BLACK))
            .collect();
        let mut canvas = Canvas::new(SIZE);
        canvas.fill(Color::WHITE.into());
        canvas.draw(&items, &Matrix::scaled([ZOOM; 2]), &AtomicBool::new(false));
        let ours = canvas.pixels().rgba;
        let objects: Vec<Arc<Object>> = objects.into_iter().map(Arc::new).collect();
        let theirs = board::try_painted(&objects, 0xff_ffff, around, ZOOM);
        // Its painter without a graphics card has no colours that fade across a triangle.
        let known = theirs.is_some() && !["soft ink", "grainy ink"].contains(&name);
        let theirs = theirs.map_or(vec![255; SIZE[0] * SIZE[1] * 3], |image| image.rgb);
        let off: u64 = ours
            .chunks_exact(4)
            .zip(theirs.chunks_exact(3))
            .flat_map(|(a, b)| (0..3).map(move |k| u64::from(a[k].abs_diff(b[k]))))
            .sum();
        let off = off as f64 / (SIZE[0] * SIZE[1] * 3) as f64;
        if let Ok(to) = std::env::var("INFINITY_OUT") {
            let rows = ours.chunks_exact(800).zip(theirs.chunks_exact(600));
            let side: Vec<u8> = rows
                .flat_map(|(a, b)| {
                    let b = b.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]);
                    a.iter().copied().chain(b).collect::<Vec<u8>>()
                })
                .collect();
            let png = rune::encode_png_rgba8(400, 150, &side).unwrap();
            std::fs::write(format!("{to}-{i:02}.png"), png).unwrap();
        }
        if known {
            far.push((name, off));
        }
    }
    let wrong: Vec<_> = far
        .iter()
        .filter(|(name, off)| {
            *off > if ["gradient", "pattern", "shrink"].contains(name) {
                4.0
            } else {
                1.5
            }
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}\nof {far:?}");
}

#[test]
fn every_page_pattern_has_its_lines() {
    use crate::pages::paper::{Model, Paper};
    let theme = crate::interface::theme::Theme::default();
    for model in Model::ALL {
        for infinite in [true, false] {
            let paper = Paper {
                infinite,
                size: [400.0, 500.0],
                color: Some(0xff_ffff),
                model,
                cell: model.usual(96),
                ..Paper::default()
            };
            let area = [-200.0, -250.0, 200.0, 250.0];
            let items = marks(&paper, &theme, area);
            assert_eq!(items.is_empty(), model == Model::None, "{model:?}");
            // Far out and very fine it is still no more than can be drawn.
            let fine = Paper {
                cell: [0.01, 0.01],
                ..paper
            };
            let steps = marks(&fine, &theme, [1e6, 1e6, 1.01e6, 1.01e6]);
            let count: usize = steps
                .iter()
                .map(|item| match item {
                    Item::Line(path, ..) => path.0.len(),
                    _ => 0,
                })
                .sum();
            assert!(count < 6_000_000, "{model:?} {count}");
            if let Ok(to) = std::env::var("INFINITY_OUT") {
                let mut canvas = Canvas::new([400, 500]);
                canvas.fill(Color::WHITE.into());
                let place = Matrix::moved([200.0, 250.0]);
                canvas.draw(&items, &place, &AtomicBool::new(false));
                let png = rune::encode_png_rgba8(400, 500, &canvas.pixels().rgba).unwrap();
                let name = format!("{to}-{:02}-{infinite}.png", model as u8);
                std::fs::write(name, png).unwrap();
            }
        }
    }
}
