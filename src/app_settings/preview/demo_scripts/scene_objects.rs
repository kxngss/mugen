//! What the scenes of the parts are played with: objects as the tools make them, and the ways a
//! pencil goes.

use crate::canvas::Canvas;
use crate::object::data::{self, DataBody};
use crate::object::frame::Frame;
use crate::object::image::{self, ImageBody};
use crate::object::ink::{self, Stroke};
use crate::object::math::{self, MathBody};
use crate::object::shape::{self, Fill, ShapeBody};
use crate::object::text::{self, TextBody};
use crate::object::{Body, Object, audio};
use std::f64::consts::PI;
use std::sync::Arc;

pub type P = [f64; 2];

pub const RED: u32 = 0xc94f4a;
pub const ORANGE: u32 = 0xd08443;
pub const YELLOW: u32 = 0xe3c25a;
pub const GREEN: u32 = 0x3f9468;
pub const BLUE: u32 = 0x4a78cf;
pub const GREY: u32 = 0x8b8f9a;
pub const WHITE: u32 = 0xf7f7fa;

/// Points in a way of the pencil.
const DOTS: usize = 44;

fn frame(center: P, size: P) -> Frame {
    Frame {
        center,
        size,
        angle: 0.0,
        flip: [false; 2],
    }
}

/// A filled shape around `center`.
pub fn shape(id: &str, center: P, size: P, color: u32) -> Object {
    let look = shape::Look {
        fill: Fill::Solid,
        color: Some(color),
        stroke: false,
        ..shape::Look::default()
    };
    let body = ShapeBody::new(shape::entry(id), look);
    Object::new(frame(center, size), Body::Shape(body))
}

/// Words that take the room they need.
pub fn words(words: impl Into<String>, center: P, size: f64) -> Object {
    let look = text::Look {
        size,
        weight: 600.0,
        ..text::Look::default()
    };
    let mut body = TextBody::new(words.into(), look);
    let frame = Frame {
        center,
        ..body.fit(&frame(center, [1.0, 1.0]))
    };
    Object::new(frame, Body::Text(body))
}

/// Words in a box of this size.
pub fn boxed(line: impl Into<String>, center: P, room: P, size: f64) -> Object {
    let mut object = words(line, center, size);
    if let Body::Text(body) = &mut object.body {
        body.look.sizing = text::Sizing::Fixed;
    }
    object.frame.size = room;
    object
}

/// A line of the pencil along these points.
pub fn line(way: &[P], color: u32, change: impl FnOnce(&mut ink::Look)) -> Object {
    let mut look = ink::Look {
        size: 5.0,
        color: Some(color),
        ..ink::Look::default()
    };
    change(&mut look);
    let mut stroke = Stroke::styled(look, way[0], Some(0.5), 1.0, 0.0);
    for at in &way[1..] {
        stroke.extend(*at, Some(0.5), 1.0);
    }
    Object::ink(stroke)
}

pub fn picture(center: P, size: P) -> Object {
    let body = ImageBody {
        picture: crate::toolbar::panel::landscape(),
        look: image::Look::default(),
    };
    Object::new(frame(center, size), Body::Image(body))
}

/// The rows of a table: names on top and at the left, and numbers.
pub fn rows(names: &[&str], lines: &[(&str, &[f64])]) -> Vec<Vec<String>> {
    let top = [""].iter().chain(names).map(|name| (*name).into());
    let line = |(name, all): &(&str, &[f64])| {
        let all = all.iter().map(|number| format!("{number:.0}"));
        [(*name).to_owned()].into_iter().chain(all).collect()
    };
    [top.collect()].into_iter().chain(lines.iter().map(line)).collect()
}

/// A table or a chart of these rows.
pub fn chart(form: data::Form, all: Vec<Vec<String>>, center: P, size: P) -> Object {
    let look = data::Look {
        form,
        ..data::Look::default()
    };
    let mut body = DataBody::new(look);
    body.put(all);
    let frame = Frame {
        center,
        ..body.fit(&frame(center, size))
    };
    Object::new(frame, Body::Data(body))
}

pub fn formula(source: &str, center: P, size: f64) -> Object {
    let look = math::Look {
        size,
        ..math::Look::default()
    };
    let body = MathBody::new(source, &[], look);
    let frame = Frame {
        center,
        ..body.fit(&frame(center, [1.0, 1.0]))
    };
    Object::new(frame, Body::Math(body))
}

/// A sound with nothing to hear.
pub fn sound(center: P) -> Object {
    let body = audio::AudioBody {
        sound: audio::sample(),
        look: audio::Look::default(),
    };
    Object::new(frame(center, audio::SIZE), Body::Audio(body))
}

/// Puts these on the page in the place of all there is.
pub fn lay(c: &mut Canvas, mut all: Vec<Arc<Object>>) {
    c.finish_work();
    c.selection.clear();
    let layer = c.stack().active;
    for object in &mut all {
        *object = object.with(|o| o.layer = layer);
    }
    c.commit_objects(all);
}

/// Adds one on top.
pub fn add(c: &mut Canvas, object: Object) {
    let layer = c.stack().active;
    let mut all = c.objects().to_vec();
    all.push(Arc::new(Object { layer, ..object }));
    c.commit_objects(all);
}

/// Changes the `i`th object from the bottom. What takes the room its contents need gets that.
pub fn change(c: &mut Canvas, i: usize, act: impl FnOnce(&mut Object)) {
    let mut all = c.objects().to_vec();
    let Some(object) = all.get_mut(i) else {
        return;
    };
    *object = object.with(|o| {
        act(o);
        let center = o.frame.center;
        let had = o.frame;
        let fitted = match &mut o.body {
            Body::Text(body) => body.fit(&had),
            Body::Math(body) => body.fit(&had),
            Body::Data(body) => body.fit(&had),
            _ => had,
        };
        o.frame = Frame { center, ..fitted };
    });
    c.commit_objects(all);
}

/// Waves across the page at this height.
pub fn wave(y: f64) -> Vec<P> {
    let at = |i: usize| {
        let share = i as f64 / (DOTS - 1) as f64;
        [500.0 * share - 250.0, y + (share * 4.0 * PI).sin() * 32.0]
    };
    (0..DOTS).map(at).collect()
}

/// The same as a hand draws it that shakes.
pub fn shaky(y: f64) -> Vec<P> {
    let way = wave(y).into_iter().enumerate();
    way.map(|(i, [x, y])| {
        let i = i as f64;
        [x + (i * 2.3).sin() * 5.0, y + (i * 2.9).cos() * 9.0]
    })
    .collect()
}

/// Once around, a little further than where it began. `rough` is how far off a hand is.
pub fn ring([x, y]: P, [rx, ry]: P, rough: f64) -> Vec<P> {
    let at = |i: usize| {
        let turn = 2.05 * PI * i as f64 / (DOTS - 1) as f64 - PI / 2.0;
        let off = 1.0 + rough * (turn * 3.0).sin();
        [x + turn.cos() * rx * off, y + turn.sin() * ry * off]
    };
    (0..DOTS).map(at).collect()
}

/// Straight from corner to corner.
pub fn corners(all: &[P]) -> Vec<P> {
    let steps = 12;
    let side = |pair: &[P]| {
        let (a, b) = (pair[0], pair[1]);
        let at = move |i: usize| {
            let share = i as f64 / steps as f64;
            [0, 1].map(|n| a[n] + (b[n] - a[n]) * share)
        };
        (0..steps).map(at).collect::<Vec<P>>()
    };
    let last = all.last().copied();
    all.windows(2).flat_map(side).chain(last).collect()
}
