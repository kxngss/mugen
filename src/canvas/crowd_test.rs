//! A board with ten thousand things on it, timed. Run it with
//! `cargo test --release crowd -- --ignored --nocapture`.

use crate::app_settings::{self, Set};
use crate::canvas::{self, Canvas};
use crate::file::mugen_format;
use crate::object::frame::Frame;
use crate::object::ink::Stroke;
use crate::object::shape::{Bind, Look, ShapeBody, entry, set_ends, walls};
use crate::object::{Body, Object};
use crate::tools::{Tool, select};
use rune::{Env, Runtime, WheelEvent};
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

const SIDE: usize = 100;
const STEP: f64 = 160.0;

fn attached(id: &str, all: &[Arc<Object>], a: usize, b: usize) -> Arc<Object> {
    let bind = |i: usize| {
        Some(Bind {
            object: all[i].id,
            at: None,
        })
    };
    let body = Body::Shape(ShapeBody::new(entry(id), Look::default()));
    let mut line = Object::new(Frame::default(), body);
    set_ends(
        &mut line,
        [[0.0; 2]; 2],
        [bind(a), bind(b)],
        all,
        &walls(all),
    );
    Arc::new(line)
}

/// 9000 shapes and strokes in a grid, and 1000 elbows between shapes with others in the way.
fn crowd() -> Vec<Arc<Object>> {
    let mut all: Vec<Arc<Object>> = (0..SIDE * (SIDE - 10))
        .map(|i| {
            let [x, y] = [i % SIDE, i / SIDE].map(|v| v as f64 * STEP);
            Arc::new(if i % 2 == 0 {
                let id = ["rect", "ellipse", "rhombus"][i % 3];
                Object::new(
                    Frame::around([x, y, x + 100.0, y + 60.0]),
                    Body::Shape(ShapeBody::new(entry(id), Look::default())),
                )
            } else {
                let mut stroke = Stroke::new([x, y], None, 1.0, 0.0);
                for k in 1..40 {
                    let t = f64::from(k);
                    let at = [x + t * 2.5, y + 30.0 + (t * 0.4).sin() * 30.0];
                    stroke.extend(at, None, 1.0);
                }
                Object::ink(stroke)
            })
        })
        .collect();
    for n in 0..1000 {
        let from = n / 47 * 4 * SIDE + n % 47 * 2;
        all.push(attached("elbow-arrow", &all, from, from + 4 * SIDE + 4));
    }
    all
}

fn timed(what: &str, times: usize, mut run: impl FnMut(usize)) {
    let mut all: Vec<f64> = (0..times)
        .map(|i| {
            let start = Instant::now();
            run(i);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    all.sort_by(f64::total_cmp);
    let (middle, most) = (all[times / 2], all[times - 1]);
    println!("{what:<44} median {middle:>9.3} ms   worst {most:>9.3} ms");
}

/// What is found must be what going through all objects finds.
fn same(c: &Canvas, spot: impl Fn(usize) -> [f32; 2]) {
    let slack = 5.0 / c.zoom();
    let mut met = 0;
    for at in (0..300).map(|i| c.world(spot(i))) {
        let mut all = c.objects().iter().rev();
        let slow = all.find(|o| c.reaches(o) && o.shows(at, slack));
        met += usize::from(slow.is_some());
        assert_eq!(select::top(c, at).map(|o| o.rev), slow.map(|o| o.rev));
    }
    assert!(met > 0);
}

/// How many elbows run through the box of something else than ink.
fn pierced(all: &[Arc<Object>]) -> usize {
    let (things, elbows) = all.split_at(SIDE * (SIDE - 10));
    let boxes = walls(things);
    let through = |o: &&Arc<Object>| {
        o.lines()[0].windows(2).any(|p| {
            let [a, b] = [p[0], p[1]];
            boxes.iter().any(|w| {
                (0..2).all(|i| a[i].min(b[i]) < w[i + 2] - 1.0 && a[i].max(b[i]) > w[i] + 1.0)
            })
        })
    };
    elbows.iter().filter(through).count()
}

#[test]
#[ignore = "takes a while and is for reading the times"]
fn ten_thousand_objects() {
    let mut list = Vec::new();
    timed("build the board", 1, |_| list = crowd());
    assert_eq!(list.len(), 10_000);
    println!("elbows through something: {} of 1000", pierced(&list));
    let mut app = Runtime::new(
        Canvas::default(),
        canvas::window_view::view,
        (1200.0, 800.0),
        Env::new(true, 1.0),
    );
    app.poll = Some(canvas::frame_loop::poll);
    app.frame(0.0);
    timed("put it on the page", 1, |_| {
        app.state.commit_objects(std::mem::take(&mut list));
    });
    app.state.set_tool(Tool::Select);
    // The left end of an ellipse in the middle of the crowd, and where it is in the window.
    let (there, at) = ([8000.0, 7070.0], [500.0f32, 400.0]);
    let look = |app: &mut Runtime<Canvas>, zoom: f64| {
        let page = &mut app.state.guest_pages()[0];
        page.origin = [0, 1].map(|i| f64::from(at[i]) - there[i] * zoom);
        page.zoom = zoom;
        app.frame(1.0 / 60.0);
        app.frame(1.0 / 60.0);
    };
    for zoom in [1.0, 0.05] {
        println!("-- zoom {zoom}");
        look(&mut app, zoom);
        let spot = |i: usize| {
            let at = |by: usize, most: usize| (300 + i * by % most) as f32;
            [at(37, 600), at(23, 300)]
        };
        let c = &app.state;
        timed("find what is under the pointer", 500, |i| {
            black_box(select::top(c, c.world(spot(i))));
        });
        timed("find nothing under the pointer", 500, |i| {
            black_box(select::top(c, [-5000.0 - i as f64, -5000.0]));
        });
        timed("frame, nothing happens", 60, |_| {
            app.frame(1.0 / 60.0);
        });
        timed("frame, pointer moving over the board", 60, |i| {
            let [x, y] = spot(i);
            app.pointer_move(x, y);
            app.frame(1.0 / 60.0);
        });
        timed("frame, wheel panning", 60, |_| {
            app.wheel_event(WheelEvent::new(0.0, 20.0).at(500.0, 400.0));
            app.frame(1.0 / 60.0);
        });
        for _ in 0..60 {
            app.frame(1.0 / 60.0);
        }
        look(&mut app, zoom);
        app.state.selection.clear();
        timed("press", 1, |_| {
            app.pointer_down(at[0], at[1]);
            app.frame(1.0 / 60.0);
        });
        assert_eq!(app.state.selection.len(), 1);
        timed("frame, dragging one", 60, |i| {
            app.pointer_move(at[0] + 5.0 + i as f32, at[1] + i as f32);
            app.frame(1.0 / 60.0);
        });
        same(&app.state, spot);
        timed("let go", 1, |_| {
            app.pointer_up(at[0] + 64.0, at[1] + 59.0);
            app.frame(1.0 / 60.0);
        });
        app.state.undo();
        app.state.selection.clear();
        app.frame(1.0 / 60.0);
        assert_eq!(app.state.objects().len(), 10_000);
        same(&app.state, spot);
    }
    println!("-- zoom 1 without the layers panel");
    app_settings::show(Set::LayersPanel, 0.0);
    look(&mut app, 1.0);
    app.pointer_down(at[0], at[1]);
    app.frame(1.0 / 60.0);
    timed("frame, dragging one", 30, |i| {
        app.pointer_move(at[0] + 5.0 + i as f32, at[1] + i as f32);
        app.frame(1.0 / 60.0);
    });
    app.pointer_up(at[0] + 34.0, at[1] + 29.0);
    app.frame(1.0 / 60.0);
    app.state.undo();
    app.state.selection.clear();
    look(&mut app, 0.05);
    // From beside the crowd, over half of it.
    app.pointer_down(920.0, 400.0);
    timed("frame, marking an area", 10, |i| {
        app.pointer_move(800.0 - 30.0 * i as f32, 300.0 - 10.0 * i as f32);
        app.frame(1.0 / 60.0);
    });
    app.pointer_up(500.0, 200.0);
    println!("   selected: {}", app.state.selection.len());
    app.state.selection = app.state.objects().iter().map(|o| o.id).collect();
    timed("frame, pointer moving, all selected", 5, |i| {
        app.pointer_move(400.0 + i as f32, 300.0);
        app.frame(1.0 / 60.0);
    });
    app.state.selection.clear();
    println!("-- file");
    let path = std::env::temp_dir().join(format!("mugen-test-{}-crowd.mugen", std::process::id()));
    timed("save", 1, |_| {
        mugen_format::write(&app.state.board(), &path).unwrap();
    });
    timed("open", 1, |_| {
        black_box(mugen_format::read(&path).unwrap().pages.len());
    });
    std::fs::remove_file(&path).unwrap();
}
