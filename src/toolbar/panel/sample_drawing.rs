//! The sample at the top of the panel: what the picked tool draws with its present settings.

use super::PREVIEW;
use crate::canvas::Canvas;
use crate::interface::panel_controls::hairline;
use crate::object::audio::{self, AudioBody};
use crate::object::data::DataBody;
use crate::object::frame::{Frame, View};
use crate::object::graph::GraphBody;
use crate::object::image::{ImageBody, Picture};
use crate::object::ink::Stroke;
use crate::object::math::MathBody;
use crate::object::shape::{ShapeBody, ends, set_ends};
use crate::object::text::TextBody;
use crate::object::{Body, Cut, Kind, Object};
use crate::tools::tool_options::Tools;
use crate::tools::{EraserMode, Side, Tool, math, select};
use rune::{El, Shape, el};
use std::sync::Arc;

/// What the settings do, on a piece of the page's own paper.
pub(super) fn preview(c: &Canvas, tool: Tool, tools: &Tools, width: f32) -> El {
    let t = c.theme();
    let ink = c.paper().ink(t);
    let (w, h) = (f64::from(width), f64::from(PREVIEW));
    let mut view = View {
        origin: [0.0; 2],
        zoom: 1.0,
        size: [w, h],
    };
    let mut objects: Vec<Object> = Vec::new();
    let mut marks = Shape::new();
    match tool {
        Tool::Pencil => {
            let stroke = sample(tools.ink.clone(), w, h);
            // At the end of its way.
            if let Some(at) = stroke.points().last() {
                marks = crate::tools::pencil::outline(marks, tools, tools.ink.size, at, ink);
            }
            objects.push(Object::ink(stroke));
        }
        Tool::Eraser => {
            let set = &tools.eraser;
            let look = &set.look;
            for i in [0.3, 0.7] {
                // A whole one goes at a touch, so the upper is on its way out.
                let going = i < 0.5 && !matches!(set.mode, EraserMode::Pixel | EraserMode::Area);
                let plain = crate::object::ink::Look {
                    size: 26.0,
                    opacity: if going { 14.0 } else { 55.0 },
                    ..Tools::default().ink
                };
                let stroke = line(
                    plain,
                    (0..=20).map(|k| [w * (0.08 + 0.042 * f64::from(k)), h * i]),
                );
                objects.push(Object::ink(stroke));
            }
            match set.mode {
                EraserMode::Pixel => {
                    let path = line(
                        look.clone(),
                        (0..=20).map(|k| {
                            let u = f64::from(k) / 20.0;
                            [w * (0.3 + 0.4 * u), h * (0.5 + 0.34 * (u * 6.3).sin())]
                        }),
                    );
                    let path = Arc::new(path);
                    for object in &mut objects {
                        object.cuts.push(Cut {
                            path: path.clone(),
                            home: object.frame,
                        });
                    }
                }
                EraserMode::Area => {
                    let corners = [[0.35, 0.12], [0.65, 0.12], [0.65, 0.5], [0.35, 0.5]];
                    let area = corners.map(|[x, y]| [x * w, y * h]);
                    let color = set.outline_color.map_or(ink, rune::Color::srgb);
                    marks = select::handles::marked(marks, &area, set.region, &view, color);
                }
                _ => {}
            }
            // At the end of its way, over the last of what it takes.
            let at = match set.mode {
                EraserMode::Pixel => [w * 0.7, h * (0.5 + 0.34 * 6.3_f64.sin())],
                _ => [w * 0.5, h * 0.3],
            };
            marks = crate::tools::eraser::outline(marks, set, look.size, at, ink);
        }
        Tool::Text => {
            let look = tools.text.clone();
            // Large letters are shown smaller, not cut off.
            view.zoom = (30.0 / look.size).min(1.0);
            let mut text = TextBody::new(tr!("toolbar.panel.the_quick_brown_fox").into(), look);
            text.look.sizing = crate::object::text::Sizing::Auto;
            let mut frame = text.fit(&Frame::around([0.0, 0.0, 10.0, 10.0]));
            frame.center = [w / 2.0 / view.zoom, h / 2.0 / view.zoom];
            objects.push(Object::new(frame, Body::Text(text)));
        }
        Tool::Shapes => {
            let set = &tools.shapes;
            let mut body = ShapeBody::new(set.entry(), set.look.clone());
            (body.values, body.radius) = set.form();
            let size = set.entry().size;
            view.zoom = ((h - 26.0) / size[1].max(1.0))
                .min(w * 0.5 / size[0].max(1.0))
                .min(1.0);
            let middle = [w / 2.0 / view.zoom, h / 2.0 / view.zoom];
            let rect = [
                middle[0] - size[0] / 2.0,
                middle[1] - size[1] / 2.0,
                middle[0] + size[0] / 2.0,
                middle[1] + size[1] / 2.0,
            ];
            let mut object = Object::new(Frame::around(rect), Body::Shape(body));
            if let crate::object::shape::Form::Points { .. } = set.entry().form {
                let points = [[0.0, 0.7], [0.3, 0.0], [0.6, 0.5], [1.0, 0.2], [0.8, 1.0]]
                    .map(|[x, y]| [rect[0] + x * size[0], rect[1] + y * size[1]]);
                if let Body::Shape(body) = &mut object.body {
                    body.place(&mut object.frame, &points);
                }
            } else if set.entry().is_line() {
                let y = [middle[1] + 14.0 / view.zoom, middle[1] - 14.0 / view.zoom];
                set_ends(
                    &mut object,
                    [[rect[0], y[0]], [rect[2], y[1]]],
                    [None; 2],
                    &[],
                    &[],
                );
                debug_assert!(ends(&object).is_some());
            }
            objects.push(object);
        }
        Tool::Image => {
            let selected = c.selected();
            let own = selected.iter().find_map(|o| match &o.body {
                Body::Image(image) => Some(image.picture.clone()),
                _ => None,
            });
            let mut look = tools.image.clone();
            look.set_crop([0.0; 4]);
            let picture = own.unwrap_or_else(landscape);
            let size = picture.size;
            // Borders and shadows keep the size they have beside a picture on the board.
            view.zoom = ((h - 20.0) / 160.0).min(1.0);
            let by = (160.0 / size[1]).min(w * 0.7 / view.zoom / size[0]);
            let frame = Frame {
                center: [w, h].map(|v| v / 2.0 / view.zoom),
                size: size.map(|v| v * by),
                angle: 0.0,
                flip: [false; 2],
            };
            objects.push(Object::new(frame, Body::Image(ImageBody { picture, look })));
        }
        Tool::Data => {
            let selected = c.selected();
            let own = selected.iter().find(|o| o.kind() == Kind::Data);
            let object = own.map(|o| Object::clone(o)).unwrap_or_else(|| {
                let mut body = DataBody::starter(tools.data.clone());
                if body.is_table() {
                    let rows = [
                        ["", tr!("settings.cursor.size"), tr!("toolbar.panel.count")],
                        [tr!("toolbar.panel.one"), "12", "340"],
                        [tr!("toolbar.panel.two"), "8", "95"],
                    ];
                    body.put(rows.map(|row| row.map(str::to_owned).to_vec()).to_vec());
                }
                let size = if body.is_table() {
                    [360.0, 1.0]
                } else {
                    [420.0, 230.0]
                };
                let frame = body.fit(&Frame::around([0.0, 0.0, size[0], size[1]]));
                Object::new(frame, Body::Data(body))
            });
            let [ow, oh] = object.frame.size;
            view.zoom = ((h - 14.0) / oh).min((w - 28.0) / ow).min(1.0);
            let mut object = object;
            object.frame = Frame {
                center: [w, h].map(|v| v / 2.0 / view.zoom),
                angle: 0.0,
                ..object.frame
            };
            object.cuts.clear();
            objects.push(object);
        }
        Tool::Audio => {
            let selected = c.selected();
            let own = selected.iter().find_map(|o| o.sound());
            let sound = own.map_or_else(audio::sample, |body| body.sound.clone());
            let look = tools.audio.clone();
            let [wide, high] = audio::SIZE;
            view.zoom = ((h - 14.0) / high).min((w - 28.0) / wide).min(1.0);
            let mut frame = Frame::around([0.0, 0.0, wide, high]);
            frame.center = [w, h].map(|v| v / 2.0 / view.zoom);
            objects.push(Object::new(frame, Body::Audio(AudioBody { sound, look })));
        }
        Tool::Math if tools.math.side == Side::Visualization => {
            let look = tools.math.graph.clone();
            let body = GraphBody::new("y = x^2 - 3", &[], math::solution_player::style(), look);
            let (wide, high) = (420.0, 230.0);
            view.zoom = ((h - 14.0) / high).min((w - 28.0) / wide).min(1.0);
            let mut frame = Frame::around([0.0, 0.0, wide, high]);
            frame.center = [w, h].map(|v| v / 2.0 / view.zoom);
            objects.push(Object::new(frame, Body::Graph(body)));
        }
        Tool::Math => {
            let selected = c.selected();
            let own = selected.iter().find_map(|o| match &o.body {
                Body::Math(body) => Some(body.clone()),
                _ => None,
            });
            let body = own.unwrap_or_else(|| {
                let sample =
                    r"\int_0^1 \frac{x^2}{\sqrt{1 + x}} \, dx = \sum_{n=1}^{\infty} \alpha_n";
                MathBody::new(sample, &[], tools.math.look.clone())
            });
            let frame = body.fit(&Frame::around([0.0; 4]));
            let [ow, oh] = frame.size;
            view.zoom = ((h - 12.0) / oh).min((w - 28.0) / ow).min(1.0);
            let frame = Frame {
                center: [w, h].map(|v| v / 2.0 / view.zoom),
                ..frame
            };
            objects.push(Object::new(frame, Body::Math(body)));
        }
        Tool::Select => {
            let rect = [
                w / 2.0 - 60.0,
                h / 2.0 - 18.0,
                w / 2.0 + 60.0,
                h / 2.0 + 18.0,
            ];
            marks = select::handles::sample(c, marks, &Frame::around(rect), &view);
        }
        Tool::Laser => marks = crate::tools::laser::sample(marks, &tools.laser, &view, ink),
        Tool::Hand => {}
    }
    el().key("preview")
        .label(tr!("export.window.preview"))
        .size(width, PREVIEW)
        .radius(12.0)
        .clip_rounded(12.0)
        .fill(c.paper().fill(t))
        .children(
            objects
                .iter()
                .filter_map(|o| o.layer(&view, [0.0, 0.0, w, h], ink, false)),
        )
        .child(select::handles::layer(marks))
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(12.0)
                .border(1.0, hairline(t)),
        )
}

/// A small evening over hills, to show the settings on while no picture is selected.
pub fn landscape() -> Arc<Picture> {
    thread_local! {
        static DRAWN: std::cell::OnceCell<Arc<Picture>> = const { std::cell::OnceCell::new() };
    }
    const W: u32 = 240;
    const H: u32 = 150;
    let paint = || {
        let [sky, low, sun, far, near] = crate::interface::theme::LANDSCAPE.map(|rgb| {
            let [_, r, g, b] = rgb.to_be_bytes();
            [r, g, b].map(f32::from)
        });
        let mut rgba = Vec::with_capacity((W * H * 4) as usize);
        for y in 0..H {
            for x in 0..W {
                let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
                let hill = |at: f32, wave: f32, turn: f32| at + 0.09 * (u * wave + turn).sin();
                let color = if v > hill(0.80, 5.0, 2.4) {
                    near
                } else if v > hill(0.64, 7.5, 0.3) {
                    far
                } else if (x as f32 - 162.0).hypot(y as f32 - 62.0) < 21.0 {
                    sun
                } else {
                    [0, 1, 2]
                        .map(|i| sky[i] + (low[i] - sky[i]) * v * 1.4_f32.min(1.0 / v.max(0.01)))
                };
                rgba.extend(color.map(|c| c as u8));
                rgba.push(255);
            }
        }
        let image = rune::ImageCache::new(Arc::new(|| {})).rgba(W, H, rgba);
        let _ = image.wait();
        // It is only ever shown here, so it has no file.
        Arc::new(Picture::new(image, Arc::new([])).expect("pixels need no decoding"))
    };
    DRAWN.with(|drawn| drawn.get_or_init(paint).clone())
}

/// A written line that swells and thins like one drawn with a pen.
fn sample(look: crate::object::ink::Look, w: f64, h: f64) -> Stroke {
    let points = (0..=48).map(|k| {
        let u = f64::from(k) / 48.0;
        [
            w * (0.08 + 0.84 * u),
            h * (0.5 + 0.24 * (u * 9.4).sin() * (1.0 - 0.3 * u)),
        ]
    });
    line(look, points)
}

pub(super) fn line(look: crate::object::ink::Look, points: impl Iterator<Item = [f64; 2]>) -> Stroke {
    let points: Vec<[f64; 2]> = points.collect();
    let last = (points.len() - 1) as f64;
    let press = |i: usize| (0.35 + 0.65 * (i as f64 / last * std::f64::consts::PI).sin()) as f32;
    let mut stroke = Stroke::styled(look, points[0], Some(press(0)), 1.0, 0.0);
    for (i, &p) in points.iter().enumerate().skip(1) {
        stroke.extend(p, Some(press(i)), 1.0);
    }
    stroke
}
