//! Copying how one object looks and giving it to others. One of the same kind gets all of it, and
//! one of another kind what both have: a colour, a line, a background, a shadow, letters. What an
//! object says, how large it is and where it lies stay its own.

use crate::canvas::Canvas;
use crate::object::blend::Blend;
use crate::object::shape::Fill;
use crate::object::{Body, Object, data, math, text};
use crate::together;
use std::sync::Arc;

/// What objects of different kinds have in common. None is what the one copied from lacks.
#[derive(Clone, Default)]
struct Common {
    letters: Option<text::Look>,
    /// The main colour, the width and the strength of its lines.
    line: Option<(Option<u32>, f64, f64)>,
    /// The colour and the strength of its background, or that it has none.
    fill: Option<Option<(Option<u32>, f64)>>,
    radius: Option<f64>,
    shadow: Option<Shadow>,
    opacity: f64,
    blend: Blend,
}

#[derive(Clone, Copy)]
struct Shadow {
    on: bool,
    color: Option<u32>,
    opacity: f64,
    blur: f64,
    x: f64,
    y: f64,
}

/// A shadow from a look that has all of its settings.
macro_rules! shadow {
    ($look:expr) => {
        Some(Shadow {
            on: $look.shadow,
            color: $look.shadow_color,
            opacity: $look.shadow_opacity,
            blur: $look.shadow_blur,
            x: $look.shadow_x,
            y: $look.shadow_y,
        })
    };
}

/// Gives a shadow to a look that has all of its settings, or only the usual ones.
macro_rules! shade {
    ($look:expr, $shadow:expr) => {
        if let Some(shadow) = $shadow {
            $look.shadow_color = shadow.color;
            $look.shadow_x = shadow.x;
            shade!(some $look, Some(shadow));
        }
    };
    (some $look:expr, $shadow:expr) => {
        if let Some(shadow) = $shadow {
            $look.shadow = shadow.on;
            $look.shadow_opacity = shadow.opacity;
            $look.shadow_blur = shadow.blur;
            $look.shadow_y = shadow.y;
        }
    };
}

/// A background that is there once it can be seen.
fn seen(color: Option<u32>, opacity: f64) -> Option<Option<(Option<u32>, f64)>> {
    Some((opacity > 0.0).then_some((color, opacity)))
}

impl Common {
    fn of(object: &Object) -> Self {
        let mut own = object.clone();
        let (opacity, blend) = own.look_mut();
        let base = Self {
            opacity: *opacity,
            blend: *blend,
            ..Self::default()
        };
        let chart = |look: &data::Look| Self {
            letters: Some(look.text.clone()),
            line: Some((look.border_color, look.border, 100.0)),
            fill: seen(look.fill, look.fill_opacity),
            radius: Some(look.radius),
            shadow: Some(Shadow {
                on: look.shadow,
                color: Some(0),
                opacity: look.shadow_opacity,
                blur: look.shadow_blur,
                x: 0.0,
                y: look.shadow_y,
            }),
            ..base.clone()
        };
        match &object.body {
            Body::Ink { stroke, .. } => Self {
                line: Some((stroke.look.color, stroke.look.size, 100.0)),
                ..base
            },
            Body::Text(body) => {
                let look = &body.look;
                Self {
                    letters: Some(text::Look {
                        // The font of code makes it code.
                        font: match body.lang {
                            Some(_) => String::new(),
                            None => look.font.clone(),
                        },
                        ..look.clone()
                    }),
                    line: Some((look.border_color, look.border, 100.0)),
                    fill: Some(look.fill.then_some((look.fill_color, look.fill_opacity))),
                    radius: Some(look.radius),
                    shadow: shadow!(look),
                    ..base
                }
            }
            Body::Shape(body) => {
                let look = &body.look;
                let width = if look.stroke { look.width } else { 0.0 };
                let filled = look.fill != Fill::None;
                Self {
                    letters: Some(look.text.clone()),
                    line: Some((look.stroke_color, width, look.stroke_opacity)),
                    // A line has no background to give.
                    fill: (!body.entry.is_line())
                        .then_some(filled.then_some((look.color, look.fill_opacity))),
                    radius: body.entry.radius.is_some().then_some(body.radius),
                    shadow: shadow!(look),
                    ..base
                }
            }
            Body::Image(body) => Self {
                line: Some((body.look.border_color, body.look.border, 100.0)),
                radius: Some(body.look.radius),
                shadow: shadow!(body.look),
                ..base
            },
            Body::Data(body) => chart(&body.look),
            Body::Graph(body) => chart(&body.look.chart),
            Body::Math(body) => {
                let look = &body.look;
                Self {
                    letters: Some(text::Look {
                        size: look.size,
                        color: look.color,
                        ..text::Look::default()
                    }),
                    line: Some((look.border_color, look.border, 100.0)),
                    fill: seen(look.fill, look.fill_opacity),
                    radius: Some(look.radius),
                    shadow: Some(Shadow {
                        on: look.shadow,
                        color: Some(0),
                        opacity: look.shadow_opacity,
                        blur: look.shadow_blur,
                        x: 0.0,
                        y: look.shadow_y,
                    }),
                    ..base
                }
            }
            Body::Audio(body) => Self {
                fill: seen(body.look.fill, body.look.fill_opacity),
                radius: Some(body.look.radius),
                ..base
            },
        }
    }

    /// Gives an object what it has a place for. `plain` tells that the letters are those of a
    /// formula, of which only the size and the colour are known.
    fn give(&self, object: &mut Object, plain: bool) {
        let (opacity, blend) = object.look_mut();
        (*opacity, *blend) = (self.opacity, self.blend);
        let letters = |own: &mut text::Look| {
            let Some(look) = &self.letters else {
                return;
            };
            (own.size, own.color) = (look.size, look.color);
            if !plain {
                if !look.font.is_empty() && own.font != text::code::FONT {
                    own.font.clone_from(&look.font);
                }
                own.weight = look.weight;
                own.italic = look.italic;
                own.underline = look.underline;
                own.strike = look.strike;
            }
        };
        match &mut object.body {
            Body::Ink { stroke, .. } => {
                // A border of no width has no colour to speak of.
                if let Some((color, width, _)) = self.line.filter(|line| line.1 > 0.0) {
                    let look = crate::object::ink::Look {
                        color,
                        size: width,
                        ..stroke.look.clone()
                    };
                    *stroke = Arc::new(stroke.restyled(look));
                }
            }
            Body::Text(body) => {
                let look = &mut body.look;
                letters(look);
                if let Some((color, width, _)) = self.line {
                    (look.border_color, look.border) = (color, width);
                }
                if let Some(fill) = self.fill {
                    look.fill = fill.is_some();
                    if let Some((color, opacity)) = fill {
                        (look.fill_color, look.fill_opacity) = (color, opacity);
                    }
                }
                look.radius = self.radius.unwrap_or(look.radius);
                shade!(look, self.shadow);
            }
            Body::Shape(body) => {
                let line = body.entry.is_line();
                let look = &mut body.look;
                letters(&mut look.text);
                if let Some((color, width, opacity)) = self.line
                    // A line that is all there is of it must not vanish.
                    && (width > 0.0 || !line && self.fill.is_some_and(|fill| fill.is_some()))
                {
                    look.stroke = width > 0.0;
                    if look.stroke {
                        (look.stroke_color, look.width) = (color, width);
                        look.stroke_opacity = opacity;
                    }
                }
                if let Some(fill) = self.fill.filter(|_| !line) {
                    look.fill = if fill.is_some() { Fill::Solid } else { Fill::None };
                    if let Some((color, opacity)) = fill {
                        (look.color, look.fill_opacity) = (color, opacity);
                    }
                }
                if body.entry.radius.is_some() {
                    body.radius = self.radius.unwrap_or(body.radius);
                }
                shade!(look, self.shadow);
            }
            Body::Image(body) => {
                let look = &mut body.look;
                if let Some((color, width, _)) = self.line {
                    (look.border_color, look.border) = (color, width);
                }
                look.radius = self.radius.unwrap_or(look.radius);
                shade!(look, self.shadow);
            }
            Body::Data(body) => {
                letters(&mut body.look.text);
                self.boxed(&mut body.look);
            }
            Body::Graph(body) => {
                letters(&mut body.look.chart.text);
                self.boxed(&mut body.look.chart);
            }
            Body::Math(body) => {
                let look = &mut body.look;
                if let Some(letters) = &self.letters {
                    (look.size, look.color) = (letters.size, letters.color);
                }
                if let Some((color, width, _)) = self.line {
                    (look.border_color, look.border) = (color, width);
                }
                if let Some(fill) = self.fill {
                    look.fill_opacity = fill.map_or(0.0, |(_, opacity)| opacity);
                    look.fill = fill.map_or(look.fill, |(color, _)| color);
                }
                look.radius = self.radius.unwrap_or(look.radius);
                shade!(some look, self.shadow);
            }
            Body::Audio(body) => {
                let look = &mut body.look;
                if let Some((color, opacity)) = self.fill.flatten() {
                    (look.fill, look.fill_opacity) = (color, opacity);
                }
                if let Some(letters) = &self.letters {
                    look.color = letters.color;
                }
                look.radius = self.radius.unwrap_or(look.radius);
            }
        }
    }

    fn boxed(&self, look: &mut data::Look) {
        if let Some((color, width, _)) = self.line {
            (look.border_color, look.border) = (color, width);
        }
        if let Some(fill) = self.fill {
            look.fill_opacity = fill.map_or(0.0, |(_, opacity)| opacity);
            look.fill = fill.map_or(look.fill, |(color, _)| color);
        }
        look.radius = self.radius.unwrap_or(look.radius);
        shade!(some look, self.shadow);
    }
}

/// How a table or chart looks, with what the other one says and shows.
fn charted(from: &data::Look, own: &data::Look) -> data::Look {
    let own = own.clone();
    data::Look {
        form: own.form,
        rows: own.rows,
        cols: own.cols,
        title: own.title,
        header_row: own.header_row,
        header_col: own.header_col,
        min: own.min,
        max: own.max,
        title_x: own.title_x,
        title_y: own.title_y,
        before: own.before,
        after: own.after,
        ..from.clone()
    }
}

/// `object` with the look of `from`.
fn dressed(from: &Object, object: &Arc<Object>) -> Arc<Object> {
    object.with(|o| {
        match (&from.body, &mut o.body) {
            (Body::Ink { stroke: from, .. }, Body::Ink { stroke, .. }) => {
                *stroke = Arc::new(stroke.restyled(from.look.clone()));
            }
            (Body::Text(from), Body::Text(body)) if from.lang.is_some() == body.lang.is_some() => {
                body.look = text::Look {
                    sizing: body.look.sizing,
                    overflow: body.look.overflow,
                    angle: body.look.angle,
                    ..from.look.clone()
                };
            }
            (Body::Shape(from), Body::Shape(body))
                if from.entry.is_line() == body.entry.is_line() =>
            {
                let own = &body.look;
                body.look = crate::object::shape::Look {
                    // They make up the way a line takes.
                    gap: own.gap,
                    bend: own.bend,
                    label_at: own.label_at,
                    label_side: own.label_side,
                    ..from.look.clone()
                };
                if from.entry.radius.is_some() && body.entry.radius.is_some() {
                    body.radius = from.radius;
                }
            }
            (Body::Image(from), Body::Image(body)) => {
                let own = &body.look;
                body.look = crate::object::image::Look {
                    left: own.left,
                    top: own.top,
                    right: own.right,
                    bottom: own.bottom,
                    ..from.look.clone()
                };
            }
            (Body::Data(from), Body::Data(body)) => {
                body.look = charted(&from.look, &body.look);
            }
            (Body::Graph(from), Body::Graph(body)) => {
                body.look.chart = charted(&from.look.chart, &body.look.chart);
            }
            (Body::Math(from), Body::Math(body)) => {
                body.look = math::Look {
                    style: body.look.style,
                    ..from.look.clone()
                };
            }
            (Body::Audio(from), Body::Audio(body)) => {
                let own = &body.look;
                body.look = crate::object::audio::Look {
                    speed: own.speed,
                    reverse: own.reverse,
                    looped: own.looped,
                    volume: own.volume,
                    ..from.look.clone()
                };
            }
            _ => Common::of(from).give(o, matches!(from.body, Body::Math(_))),
        }
        // A box that is as large as its words follows them.
        match &mut o.body {
            Body::Text(body) => o.frame = body.fit(&o.frame),
            Body::Data(body) => o.frame = body.fit(&o.frame),
            Body::Math(body) => o.frame = body.fit(&o.frame),
            _ => {}
        }
    })
}

/// Remembers how the first selected object looks.
pub fn copy(c: &mut Canvas) {
    let Some(first) = c.selected().first().cloned() else {
        return;
    };
    c.manner = Some(first);
    c.say(tr!("tools.manner.formatting_copied"));
}

pub fn can_give(c: &Canvas) -> bool {
    c.manner.is_some() && c.selected().iter().any(|o| !o.locked)
}

/// Gives the look that was copied to everything selected, as one step to undo.
pub fn give(c: &mut Canvas) {
    let Some(from) = c.manner.clone().filter(|_| can_give(c)) else {
        return;
    };
    if together::barred(c) {
        return;
    }
    let next = c.objects().iter().map(|o| {
        if c.selection.contains(&o.id) && !o.locked && o.id != from.id {
            dressed(&from, o)
        } else {
            o.clone()
        }
    });
    c.commit_objects(next.collect());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::frame::Frame;
    use crate::object::shape::{self, ShapeBody, entry};
    use crate::object::text::TextBody;

    fn words() -> Arc<Object> {
        let look = text::Look {
            size: 33.0,
            color: Some(0x112233),
            fill: true,
            fill_color: Some(0x445566),
            sizing: text::Sizing::Fixed,
            ..text::Look::default()
        };
        let body = TextBody::new("one".into(), look);
        let frame = Frame::around([0.0, 0.0, 200.0, 80.0]);
        Arc::new(Object::new(frame, Body::Text(body)))
    }

    #[test]
    fn another_kind_gets_what_both_have() {
        let from = words();
        let mut star = ShapeBody::new(entry("star"), shape::Look::default());
        star.words = "two".into();
        let star = Arc::new(Object::new(
            Frame::around([5.0, 5.0, 105.0, 105.0]),
            Body::Shape(star),
        ));
        let next = dressed(&from, &star);
        let Body::Shape(body) = &next.body else {
            panic!("another kind");
        };
        assert_eq!((next.id, next.frame), (star.id, star.frame));
        assert_eq!((body.words.as_str(), body.entry.id), ("two", "star"));
        assert_eq!((body.look.fill, body.look.color), (Fill::Solid, Some(0x445566)));
        assert_eq!((body.look.text.size, body.look.text.color), (33.0, Some(0x112233)));
        // A text without a border leaves the shape something to be seen by.
        assert!(!body.look.stroke);
    }

    #[test]
    fn the_same_kind_keeps_its_words_and_place() {
        let from = words();
        let body = TextBody::new("other".into(), text::Look::default());
        let own = Frame::around([300.0, 300.0, 340.0, 320.0]);
        let next = dressed(&from, &Arc::new(Object::new(own, Body::Text(body))));
        let Body::Text(body) = &next.body else {
            panic!("another kind");
        };
        assert_eq!((body.words.as_str(), body.look.size), ("other", 33.0));
        assert_eq!(body.look.sizing, text::Look::default().sizing);
    }
}
