//! Checks frames, hits, cuts, blending and what each kind of object paints.

use super::blend::Blend;
use super::blend::Pass;
use super::frame::Frame;
use super::frame::View;
use super::*;

/// What `blend.wgsl` makes of a colour.
fn passed([r, g, b, a]: [f32; 4], pass: Pass) -> [f32; 4] {
    let each = |by: fn(f32, f32) -> f32| [by(r, a), by(g, a), by(b, a), a];
    match pass {
        Pass::Whole => [r, g, b, a],
        Pass::Under(grey) => [a * grey, a * grey, a * grey, a],
        Pass::Darker => each(|c, a| (c + 1.0 - a).min(1.0)),
        Pass::Dark => each(|c, a| (2.0 * c).min(a)),
        Pass::Light => each(|c, a| (2.0 * c - a).max(0.0)),
    }
}

#[test]
fn the_passes_of_a_mode_add_up_to_it() {
    let colors = [[0.9, 0.2, 0.5], [0.1, 0.6, 1.0], [0.0, 0.5, 0.8]];
    for (blend, mix) in [
        (Blend::Multiply, (|s, d| s * d) as fn(f32, f32) -> f32),
        (Blend::Screen, |s, d| s + d - s * d),
        (Blend::Lighten, f32::max),
        (Blend::Darken, f32::min),
        (Blend::HardLight, |s, d| {
            if s <= 0.5 {
                2.0 * s * d
            } else {
                1.0 - 2.0 * (1.0 - s) * (1.0 - d)
            }
        }),
    ] {
        for [r, g, b] in colors {
            for under in colors {
                let on = |under: [f32; 4], bare: bool| {
                    let layer = [r, g, b, 1.0];
                    blend
                        .passes(bare)
                        .into_iter()
                        .fold(under, |d, (mode, pass)| {
                            mode.blend_premul_f32(passed(layer, pass), d)
                        })
                };
                let [x, y, z] = under;
                let got = on([x, y, z, 1.0], true);
                let want = [mix(r, x), mix(g, y), mix(b, z)];
                // With nothing under it, it is itself.
                let bare = on([0.0; 4], true);
                for i in 0..3 {
                    assert!(
                        (got[i] - want[i]).abs() < 1e-5,
                        "{blend:?} {got:?} {want:?}"
                    );
                    assert!((bare[i] - [r, g, b][i]).abs() < 1e-5, "{blend:?} {bare:?}");
                }
            }
        }
    }
}

fn line() -> Object {
    let mut stroke = Stroke::new([0.0, 0.0], None, 1.0, 0.0);
    stroke.extend([100.0, 0.0], None, 1.0);
    Object::ink(stroke)
}

#[test]
fn frames_go_there_and_back() {
    let frame = Frame {
        center: [30.0, -4.0],
        size: [10.0, 20.0],
        angle: 0.7,
        flip: [true, false],
    };
    let [x, y] = frame.to_local(frame.to_world([3.0, 8.0]));
    assert!((x - 3.0).abs() < 1e-9 && (y - 8.0).abs() < 1e-9);
}

#[test]
fn a_moved_and_turned_stroke_is_hit_where_it_went() {
    let line = line();
    assert!(line.hit([50.0, 1.0], 1.0) && !line.hit([50.0, 20.0], 1.0));
    let moved = line.with(|o| {
        o.frame.center = [200.0, 200.0];
        o.frame.angle = std::f64::consts::FRAC_PI_2;
    });
    assert!(moved.hit([200.0, 160.0], 1.0) && !moved.hit([50.0, 0.0], 1.0));
    assert!(moved.rev != line.rev && moved.id == line.id);
    let [l, t, r, b] = moved.bounds();
    assert!(l > 190.0 && r < 210.0 && t < 151.0 && b > 249.0);
}

#[test]
fn cuts_follow_the_object_and_finish_it_off() {
    let line = line();
    let cut = |from: f64, to: f64| {
        let mut path = Stroke::new([from, 0.0], None, 1.0, 0.0);
        path.extend([to, 0.0], None, 1.0);
        Cut {
            path: Arc::new(path.mapped(|[x, y, _]| [x, y, 8.0])),
            home: line.frame,
        }
    };
    let half = line.with(|o| o.cuts.push(cut(-10.0, 50.0)));
    assert!(!half.erased() && !half.plain());
    assert!(half.shows([80.0, 0.0], 2.0) && !half.shows([20.0, 0.0], 2.0));
    // Both ends gone leaves the middle of a straight line.
    let ends = line.with(|o| o.cuts = vec![cut(-10.0, 20.0), cut(80.0, 110.0)]);
    assert!(!ends.erased() && ends.shows([50.0, 0.0], 2.0));
    let gone = half.with(|o| o.cuts.push(cut(40.0, 110.0)));
    assert!(gone.erased());
    assert!(gone.with(|o| o.frame.center = [900.0, 10.0]).erased());
}

/// The colours of the middle row of a white page of 120 by 40 with `object` on it.
fn painted(object: Arc<Object>) -> Vec<[u8; 3]> {
    use rune::render::cpu_boot::{Scene, Target, paint};
    const W: u32 = 120;
    const H: u32 = 40;
    let (w, h) = (W, H);
    let view = |object: &Arc<Object>, _: &mut rune::Cx<Arc<Object>>| {
        let view = View {
            origin: [10.0, 20.0],
            zoom: 1.0,
            size: [f64::from(W), f64::from(H)],
        };
        let clip = [0.0, 0.0, f64::from(W), f64::from(H)];
        el().size(W as f32, H as f32)
            .fill(Color::WHITE)
            .children(object.layer(&view, clip, Color::srgb(0xff0000), false))
    };
    let mut app = rune::Runtime::new(
        object,
        view,
        (w as f32, h as f32),
        rune::Env::new(true, 1.0),
    );
    app.frame(0.0);
    let mut pixels = vec![0; (w * h * 4) as usize];
    let scene = Scene::new(
        app.instances(),
        &app.text.atlas,
        &app.images,
        (w, h),
        [0.0; 4],
    )
    .spatial_nodes(app.spatial_nodes());
    paint(&scene, &mut Target::new(&mut pixels, w, h), 1).unwrap();
    pixels[(20 * w * 4) as usize..(21 * w * 4) as usize]
        .chunks(4)
        .map(|p| [p[2], p[1], p[0]])
        .collect()
}

#[test]
fn a_pattern_stays_inside_its_shape() {
    use shape::{Fill, Look, ShapeBody, entry};
    let look = Look {
        fill: Fill::Pattern,
        ..Look::default()
    };
    let body = ShapeBody::new(entry("rect"), look);
    let row = painted(Arc::new(Object::new(
        Frame::around([20.0, -30.0, 60.0, 30.0]),
        Body::Shape(body),
    )));
    assert_eq!([row[10], row[90]], [[255; 3]; 2]);
    assert!(row[32..68].iter().any(|&p| p != [255; 3]));
}

#[test]
fn a_picture_shows_the_part_it_is_cropped_to_and_its_mirror_image() {
    let row = |crop: [f64; 4], flip: bool| {
        let mut look = image::Look {
            pixels: true,
            ..image::Look::default()
        };
        look.set_crop(crop);
        let picture = image::tests::sample();
        let mut frame = Frame::around([0.0, -10.0, 80.0, 10.0]);
        frame.flip[0] = flip;
        let body = Body::Image(ImageBody { picture, look });
        let row = painted(Arc::new(Object::new(frame, body)));
        // The middle of each quarter, past the ten points before the board begins.
        let name = |x: usize| match row[x] {
            [255, 0, 0] => 'r',
            [0, 255, 0] => 'g',
            [0, 0, 255] => 'b',
            [255, 255, 255] => 'w',
            _ => '?',
        };
        assert_eq!([name(4), name(96)], ['w'; 2], "nothing beside it");
        [20, 40, 60, 80].map(name).iter().collect::<String>()
    };
    assert_eq!(row([0.0; 4], false), "rgbw");
    assert_eq!(row([0.0; 4], true), "wbgr");
    assert_eq!(row([25.0, 0.0, 25.0, 0.0], false), "ggbb");
    assert_eq!(row([0.0, 0.0, 50.0, 0.0], true), "ggrr");
}

#[test]
fn a_chart_paints_its_columns_and_a_table_its_cells() {
    let look = data::Look {
        form: data::Form::Columns,
        hue: Some(0xff_0000),
        palette: data::Palette::Single,
        legend: data::Legend::None,
        ..data::Look::default()
    };
    let mut body = DataBody::new(look);
    let rows = |words: &str| data::cells::tabbed(words).unwrap();
    body.put(rows("\tA\nx\t1"));
    let frame = Frame::around([0.0, -40.0, 80.0, 40.0]);
    // One column in the middle of the plot, which starts right of the scale's numbers.
    let red = |row: &[[u8; 3]]| row.iter().filter(|p| **p == [255, 0, 0]).count();
    let row = painted(Arc::new(Object::new(frame, Body::Data(body))));
    assert!((2..=24).contains(&red(&row)), "{}", red(&row));

    let mut body = DataBody::new(data::Look {
        header_opacity: 0.0,
        ..data::Look::default()
    });
    body.put(rows("\t\n\t"));
    body.cell_mut([0, 1]).unwrap().back = Some(0xff_0000);
    let frame = body.fit(&Frame::around([0.0, -10.0, 80.0, 10.0]));
    let row = painted(Arc::new(Object::new(frame, Body::Data(body))));
    assert_eq!(red(&row), 40, "the second half of the first row");
}

#[test]
fn an_erased_part_shows_the_page() {
    let mut path = Stroke::new([40.0, 0.0], None, 1.0, 0.0);
    path.extend([60.0, 0.0], None, 1.0);
    let line = line();
    let cut = Cut {
        path: Arc::new(path.mapped(|[x, y, _]| [x, y, 8.0])),
        home: line.frame,
    };
    let row = painted(line.with(|o| o.cuts.push(cut)));
    assert_eq!(row[20], [255, 0, 0], "ink");
    assert_eq!(row[60], [255; 3], "the page under the cut");
    assert_eq!(row[90], [255, 0, 0], "ink");
}
