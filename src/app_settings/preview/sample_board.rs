//! What is on the preview's board: a page with a shed and one with a boat, drawn with the pencil.

use crate::canvas::Page;
use crate::file::Board;
use crate::interface::theme::{INKS, starter};
use crate::object::ink::{Look, Stroke};
use crate::object::{self, Object};
use crate::pages::layers::{Layer, Stack};
use crate::pages::paper::{Model, Paper};
use std::f32::consts::PI;
use std::sync::{Arc, LazyLock};

/// Points in every line.
const DOTS: usize = 28;
/// How wide a drawing is. Its middle is the page's.
const WIDE: f32 = 670.0;

type Line = (&'static str, f32, Vec<[f32; 2]>);

fn arc([x, y]: [f32; 2], [rx, ry]: [f32; 2], from: f32, to: f32) -> Vec<[f32; 2]> {
    let turn = |i: usize| from + (to - from) * i as f32 / (DOTS - 1) as f32;
    let at = |i| [x + turn(i).cos() * rx, y + turn(i).sin() * ry];
    (0..DOTS).map(at).collect()
}

fn wave([x, y]: [f32; 2], long: f32, high: f32, times: f32) -> Vec<[f32; 2]> {
    let share = |i: usize| i as f32 / (DOTS - 1) as f32;
    let at = |i| {
        [
            x + long * share(i),
            y + (share(i) * 2.0 * PI * times).sin() * high,
        ]
    };
    (0..DOTS).map(at).collect()
}

/// The same way in `DOTS` even steps, a little off as a hand is.
fn even(points: &[[f32; 2]], seed: f32) -> Vec<[f32; 2]> {
    let far = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let steps: Vec<f32> = points.windows(2).map(|w| far(w[0], w[1])).collect();
    let all: f32 = steps.iter().sum();
    let one = all / (DOTS - 1) as f32;
    let off = (one * 0.16).min(1.5);
    let at = |i: usize| {
        let mut left = one * i as f32;
        let mut step = 0;
        while step + 1 < steps.len() && left > steps[step] {
            left -= steps[step];
            step += 1;
        }
        let share = left / steps[step].max(1e-3);
        let [a, b] = [points[step], points[step + 1]];
        let i = i as f32;
        [
            a[0] + (b[0] - a[0]) * share + (i * 0.8 + seed).sin() * off,
            a[1] + (b[1] - a[1]) * share + (i * 0.6 + seed * 2.0).cos() * off,
        ]
    };
    (0..DOTS).map(at).collect()
}

fn drawing(lines: Vec<Line>) -> Vec<Line> {
    let one = |(i, (ink, width, points)): (usize, Line)| (ink, width, even(&points, i as f32));
    lines.into_iter().enumerate().map(one).collect()
}

static DRAWINGS: LazyLock<[Vec<Line>; 2]> = LazyLock::new(|| {
    let ring = 2.0 * PI;
    let shed: Vec<Line> = vec![
        ("Green", 5.0, wave([-330.0, 132.0], 640.0, 4.0, 3.0)),
        (
            "White",
            4.0,
            vec![
                [-190.0, 130.0],
                [-190.0, -20.0],
                [30.0, -20.0],
                [30.0, 130.0],
            ],
        ),
        (
            "Red",
            6.0,
            vec![[-222.0, -14.0], [-80.0, -128.0], [62.0, -14.0]],
        ),
        (
            "Orange",
            4.0,
            vec![[-60.0, 130.0], [-60.0, 38.0], [-4.0, 38.0], [-4.0, 130.0]],
        ),
        (
            "Blue",
            4.0,
            vec![
                [-160.0, 22.0],
                [-100.0, 22.0],
                [-100.0, 76.0],
                [-160.0, 76.0],
                [-160.0, 22.0],
            ],
        ),
        ("Blue", 3.0, vec![[-130.0, 24.0], [-130.0, 74.0]]),
        (
            "Orange",
            6.0,
            vec![[178.0, 132.0], [182.0, 60.0], [180.0, 20.0]],
        ),
        (
            "Green",
            6.0,
            arc([180.0, -30.0], [62.0, 56.0], -PI * 0.4, PI * 1.7),
        ),
        (
            "Yellow",
            5.0,
            arc([-268.0, -118.0], [30.0; 2], 0.0, PI * 2.1),
        ),
        ("Yellow", 4.0, vec![[-318.0, -60.0], [-300.0, -78.0]]),
        (
            "White",
            3.0,
            vec![
                [-190.0, 164.0],
                [30.0, 164.0],
                [18.0, 156.0],
                [30.0, 164.0],
                [18.0, 172.0],
            ],
        ),
        ("White", 3.0, arc([-10.0, 90.0], [5.0; 2], 0.0, ring)),
    ];
    let boat: Vec<Line> = vec![
        ("Blue", 5.0, wave([-330.0, 118.0], 640.0, 9.0, 5.0)),
        (
            "White",
            4.0,
            vec![
                [-150.0, 60.0],
                [-110.0, 112.0],
                [90.0, 112.0],
                [140.0, 60.0],
                [-150.0, 60.0],
            ],
        ),
        (
            "Red",
            6.0,
            vec![[-6.0, -130.0], [-6.0, 40.0], [-140.0, 40.0], [-6.0, -130.0]],
        ),
        ("Orange", 4.0, vec![[-6.0, 60.0], [-6.0, -146.0]]),
        ("Blue", 4.0, wave([-290.0, 150.0], 420.0, 7.0, 4.0)),
        ("Blue", 3.0, wave([-150.0, 176.0], 380.0, 6.0, 3.0)),
        (
            "Orange",
            6.0,
            vec![[-6.0, -146.0], [44.0, -134.0], [-6.0, -120.0]],
        ),
        (
            "Green",
            6.0,
            vec![[12.0, -106.0], [108.0, 40.0], [12.0, 40.0], [12.0, -106.0]],
        ),
        (
            "Yellow",
            5.0,
            arc([230.0, -100.0], [38.0; 2], 0.0, PI * 2.1),
        ),
        ("Yellow", 4.0, vec![[290.0, -40.0], [308.0, -24.0]]),
        (
            "White",
            3.0,
            vec![
                [-270.0, -96.0],
                [-250.0, -110.0],
                [-234.0, -94.0],
                [-216.0, -110.0],
                [-198.0, -94.0],
            ],
        ),
        (
            "White",
            3.0,
            vec![
                [-216.0, -52.0],
                [-200.0, -64.0],
                [-186.0, -50.0],
                [-172.0, -64.0],
                [-158.0, -50.0],
            ],
        ),
    ];
    [drawing(shed), drawing(boat)]
});

/// One of the drawings as the pencil leaves it. The white lines have the page's own ink.
fn drawn(lines: &[Line], layer: impl Fn(&str) -> u64) -> Vec<Arc<Object>> {
    let one = |(ink, width, points): &Line| {
        let color = INKS.iter().find(|(name, _)| name == ink);
        let look = Look {
            size: f64::from(*width),
            color: color.map(|(_, rgb)| *rgb).filter(|_| *ink != "White"),
            ..Look::default()
        };
        let mut points = points.iter().map(|p| p.map(f64::from));
        let first = points.next().unwrap_or_default();
        let mut stroke = Stroke::styled(look, first, Some(0.5), 1.0, 0.0);
        for point in points {
            stroke.extend(point, Some(0.5), 1.0);
        }
        let mut object = Object::ink(stroke);
        object.layer = layer(ink);
        Arc::new(object)
    };
    lines.iter().map(one).collect()
}

/// Brings the drawings to the middle of the room, as large as it lets them be.
pub fn fit(pages: &mut [Page], [w, h]: [f32; 2]) {
    let zoom = f64::from((w - 60.0) / WIDE).clamp(0.2, 1.0);
    for page in pages {
        (page.origin, page.zoom) = ([w / 2.0, h / 2.0].map(f64::from), zoom);
    }
}

/// The board of the preview: two pages, the first on paper of this colour, in a window this large.
pub fn board(color: u32, room: [f32; 2]) -> Board {
    let [shed, boat] = &*DRAWINGS;
    let mut first = Page::new(
        1,
        Paper {
            color: Some(color),
            ..Paper::default()
        },
    );
    first.stack = Stack::of(
        vec![
            Layer::new(tr!("layers.layer_1").into()),
            Layer::new(tr!("layers.layer_n", n = 2)),
        ],
        1,
    );
    let [under, over] = [0, 1].map(|i| first.stack.all[i].id);
    first.objects = drawn(shed, |ink| if ink == "White" { under } else { over });
    let [paper, dots] = starter::BLUEPRINT;
    let mut second = Page::new(
        2,
        Paper {
            color: Some(paper),
            model: Model::Dots,
            model_color: Some(dots),
            cell: Model::Dots.usual(96),
            ..Paper::default()
        },
    );
    let own = second.stack.active;
    second.objects = drawn(boat, |_| own);
    for page in [&mut first, &mut second] {
        page.stack.settle(&mut page.objects);
        page.version = object::fresh();
    }
    let mut pages = vec![first, second];
    fit(&mut pages, room);
    Board {
        pages,
        active: 0,
        next: 3,
        template: Paper::default(),
    }
}
