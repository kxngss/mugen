//! What another format cannot hold travels along in the place it has for other programs' notes, so
//! a board comes back as it was. Every element also carries a sum over how it was written: one that
//! was changed over there is read for what it is now, and only untouched ones are taken from here.

use super::json_values::{finite, flag, num};
use super::object_builders::turn;
use crate::file::Stored;
use crate::object::data::DataBody;
use crate::object::frame::Frame;
use crate::object::graph::GraphBody;
use crate::object::math::MathBody;
use crate::object::shape::ShapeBody;
use crate::object::text::TextBody;
use crate::object::{Body, Object, image};
use rune::rune_json::{Value, json};
use std::collections::HashMap;

/// The name of the note.
pub const KEY: &str = "mugen";
/// Goes up when notes written before can no longer be read. Those are then left alone.
const VERSION: u64 = 1;

/// Numbers in a look that would hang or break the board if they were far off.
const RANGES: [(&str, f64, f64); 13] = [
    ("size", 0.1, 4000.0),
    ("width", 0.0, 4000.0),
    ("line_gap", 10.0, 1000.0),
    ("pattern_gap", 1.0, 4000.0),
    ("pattern_weight", 0.1, 4000.0),
    ("gap", 0.0, 1000.0),
    ("dash_on", 0.0, 100.0),
    ("dash_off", 0.1, 100.0),
    ("grain_size", 5.0, 1000.0),
    ("weight", 1.0, 1000.0),
    ("opacity", 0.0, 100.0),
    ("bar", 1.0, 4000.0),
    ("marker", 1.0, 1000.0),
];

/// How an element was written, over the parts of it the other program leaves alone.
fn sum(element: &Value, seen: fn(&Value) -> Vec<Value>) -> String {
    fn put(value: &Value, out: &mut String) {
        match value {
            Value::Array(all) => {
                out.push('[');
                all.iter().for_each(|v| put(v, out));
            }
            Value::Object(all) => {
                out.push('{');
                for (key, v) in all {
                    out.push_str(key);
                    put(v, out);
                }
            }
            Value::String(text) => out.push_str(text),
            Value::Null => out.push('-'),
            _ => match (value.as_bool(), value.as_f64()) {
                (Some(on), _) => out.push(if on { 'y' } else { 'n' }),
                // Programs differ in the last digits they write.
                (_, Some(n)) => out.push_str(&format!("{:.1};", n + 0.0)),
                _ => {}
            },
        }
    }
    let mut out = String::new();
    seen(element).iter().for_each(|v| put(v, &mut out));
    format!("{:016x}", crate::file::sum(out.as_bytes()))
}

/// The object as it is, or nothing for one the element says all of.
fn body(object: &Object, shift: [f64; 2]) -> Value {
    let (kind, body) = match &object.body {
        Body::Ink { stroke, .. } => {
            let drawn = object.stroke().unwrap_or_else(|| (**stroke).clone());
            ("ink", drawn.look_at_full_size().store())
        }
        Body::Text(text) => ("text", text.store()),
        Body::Shape(shape) => ("shape", shape.store()),
        Body::Image(image) => ("image", image.look.store()),
        Body::Data(data) => ("data", data.store()),
        Body::Math(math) => ("math", math.store()),
        Body::Graph(graph) => ("graph", graph.store()),
        // Its picture stands for it, so no note is ever written.
        Body::Audio(audio) => ("audio", audio.look.store()),
    };
    let frame = Frame {
        center: [0, 1].map(|i| object.frame.center[i] + shift[i]),
        ..object.frame
    };
    json!({ "kind": kind, "body": body, "frame": frame.store() })
}

/// The note on one element of `count` that together are `object`, but for its sum. `shift` is how
/// far from its place on the page the object was written.
pub fn note(object: &Object, i: usize, count: usize, shift: [f64; 2]) -> Value {
    let mut note = json!({ "v": VERSION, "id": object.id, "part": i, "of": count });
    if i == 0
        && let Some(all) = note.as_object_mut()
    {
        all.push(("object".into(), body(object, shift)));
    }
    note
}

/// Adds the sum and the place of an element to its note, which is under `holder`.
pub fn seal(element: &mut Value, holder: &str, seen: fn(&Value) -> Vec<Value>) {
    let place = place(element);
    let sum = sum(element, seen);
    if let Some(note) = element
        .get_mut(holder)
        .and_then(|h| h.get_mut(KEY))
        .and_then(Value::as_object_mut)
    {
        note.push(("at".into(), place.store()));
        note.push(("sum".into(), sum.into()));
    }
}

/// Left, top and turn, as both programs write them.
fn place(element: &Value) -> [f64; 3] {
    let angle = num(element, "angle", num(element, "rotation", 0.0));
    // A text is measured anew over there, but stays where it is aligned to.
    let hold = |key: &str, size: &str| match element.get(key).and_then(Value::as_str) {
        Some("center" | "middle") => num(element, size, 0.0) / 2.0,
        Some("right" | "bottom") => num(element, size, 0.0),
        _ => 0.0,
    };
    [
        num(element, "x", 0.0) + hold("textAlign", "width"),
        num(element, "y", 0.0) + hold("verticalAlign", "height"),
        angle,
    ]
}

/// An element with a note, before it is known whether all of them are still there.
struct Part {
    part: usize,
    of: usize,
    whole: bool,
    /// Words in a shape, which the other program puts where it likes.
    loose: bool,
    /// How the element moved and turned since it was written.
    moved: [f64; 3],
    object: Option<Value>,
}

/// The objects whose elements all came back untouched.
#[derive(Default)]
pub struct Kept {
    /// By the id the object had.
    whole: HashMap<u64, (Value, [f64; 3])>,
}

impl Kept {
    pub fn find<'a>(
        elements: impl Iterator<Item = &'a Value>,
        holder: &str,
        seen: fn(&Value) -> Vec<Value>,
    ) -> Self {
        let mut found: HashMap<u64, Vec<Part>> = HashMap::new();
        for element in elements {
            let Some(note) = element.get(holder).and_then(|h| h.get(KEY)) else {
                continue;
            };
            let whole = |key: &str| note.get(key).and_then(Value::as_u64);
            let (Some(VERSION), Some(id), Some(part), Some(of), Some(at)) = (
                whole("v"),
                whole("id"),
                whole("part"),
                whole("of"),
                note.get("at").and_then(<[f64; 3]>::restore),
            ) else {
                continue;
            };
            let now = place(element);
            found.entry(id).or_default().push(Part {
                part: part as usize,
                of: of as usize,
                whole: note.get("sum").and_then(Value::as_str) == Some(&sum(element, seen)),
                loose: element.get("containerId").is_some_and(|id| !id.is_null()),
                moved: [0, 1, 2].map(|i| now[i] - at[i]),
                object: note.get("object").cloned(),
            });
        }
        let whole = found.into_iter().filter_map(|(id, mut parts)| {
            parts.sort_by_key(|part| part.part);
            let moved = parts[0].moved;
            let same = |part: &Part| {
                part.whole
                    && part.of == parts.len()
                    && (part.loose || (0..3).all(|i| (part.moved[i] - moved[i]).abs() < 0.02))
            };
            let all = parts
                .iter()
                .enumerate()
                .all(|(i, p)| p.part == i && same(p));
            // Several that turned together went around a point no one wrote down.
            let turned = moved[2].abs() > 1e-6 && parts.len() > 1;
            (all && !turned && moved.iter().all(|v| v.is_finite()))
                .then(|| Some((id, (parts[0].object.take()?, moved))))?
        });
        Self {
            whole: whole.collect(),
        }
    }

    /// The object an element is part of, if it is whole: for its first element the object, for the
    /// others nothing more to do. `plain` is what the first one looks like without its note, and
    /// `middle` what it turned about.
    pub fn take(
        &self,
        element: &Value,
        holder: &str,
        middle: [f64; 2],
        plain: impl FnOnce() -> Option<Object>,
    ) -> Option<Option<Object>> {
        let note = element.get(holder)?.get(KEY)?;
        let id = note.get("id")?.as_u64()?;
        let (value, moved) = self.whole.get(&id)?;
        if note.get("part")?.as_u64()? > 0 {
            return Some(None);
        }
        restore(value, *moved, middle, plain).map(Some)
    }

    pub fn has(&self, element: &Value, holder: &str) -> bool {
        id(element, holder).is_some_and(|id| self.whole.contains_key(&id))
    }
}

/// The id the object of an element had when it was written.
pub fn id(element: &Value, holder: &str) -> Option<u64> {
    element.get(holder)?.get(KEY)?.get("id")?.as_u64()
}

/// The object in a note, if nothing in it is out of bounds.
fn restore(
    value: &Value,
    moved: [f64; 3],
    middle: [f64; 2],
    plain: impl FnOnce() -> Option<Object>,
) -> Option<Object> {
    let mut frame = Frame::restore(value.get("frame")?)?;
    let numbers = frame.center.iter().chain(&frame.size).chain([&frame.angle]);
    if !numbers.into_iter().all(|v| v.abs() < 1e8) || frame.size.iter().any(|v| *v < 0.0) {
        return None;
    }
    frame.center = [0, 1].map(|i| frame.center[i] + moved[i]);
    frame.center = turn(frame.center, middle, moved[2]);
    frame.angle += moved[2];
    let mut from = value.get("body")?.clone();
    tame(&mut from)?;
    let body = match value.get("kind")?.as_str()? {
        "text" => Body::Text(TextBody::restore(&from)?),
        "shape" => {
            let mut shape = ShapeBody::restore(&from)?;
            for (value, (_, usual)) in shape.values.iter_mut().zip(shape.entry.params) {
                // Counts of points and shares of the box alike stay below this in the settings.
                if value.abs() > 400.0 {
                    *value = *usual;
                }
            }
            let far = |p: &[f64; 2]| p.iter().any(|v| v.abs() > 100.0);
            if shape.points.iter().any(far) || shape.points.len() > 100_000 {
                return None;
            }
            Body::Shape(shape)
        }
        "data" => Body::Data(DataBody::restore(&from)?),
        "math" => Body::Math(MathBody::restore(&from)?),
        "graph" => Body::Graph(GraphBody::restore(&from)?),
        "ink" => {
            // The path is in the element, and only the look in the note.
            let mut object = plain()?;
            if let Body::Ink { stroke, .. } = &mut object.body {
                let mut look = crate::object::ink::Look::restore(&from)?;
                // The same word is a kind of line in shapes, so it is not in the list.
                look.dash = look.dash.clamp(0.1, 100.0);
                *stroke = std::sync::Arc::new(crate::object::ink::Stroke::clone(stroke).worn(look));
            }
            return Some(object);
        }
        "image" => {
            let mut object = plain()?;
            if let Body::Image(image) = &mut object.body {
                image.look = image::Look::restore(&from)?;
            }
            object.frame = frame;
            return Some(object);
        }
        _ => return None,
    };
    let mut object = Object::new(frame, body);
    // The pages it knew are those of another board.
    object.relink(|link| link.repaged(|_| None));
    Some(object)
}

/// Brings numbers that came from outside within reason. None if one is no number at all.
fn tame(value: &mut Value) -> Option<()> {
    match value {
        Value::Array(all) => all.iter_mut().try_for_each(tame),
        Value::Object(all) => all.iter_mut().try_for_each(|(key, value)| {
            if let Some((_, low, high)) = RANGES.iter().find(|(name, ..)| name == key)
                && let Some(n) = finite(value)
                && !(*low..=*high).contains(&n)
            {
                *value = n.clamp(*low, *high).store();
            }
            // The id of what an end is attached to is larger than any measure.
            if key == "object" {
                return u64::restore(value).map(|_| ());
            }
            tame(value)
        }),
        // What is written for a number JSON cannot hold.
        Value::String(text) if matches!(&**text, "NaN" | "inf" | "-inf") => None,
        Value::Null | Value::Bool(_) | Value::String(_) => Some(()),
        _ => finite(value).map(|_| ()),
    }
}

/// Whether a note says that a group only holds the parts of one thing.
pub fn is_own(element: &Value, holder: &str) -> bool {
    element
        .get(holder)
        .and_then(|h| h.get(KEY))
        .is_some_and(|note| flag(note, "own"))
}

/// Whether a note says that its element is only there to look right, and is nothing by itself.
pub fn is_paper(element: &Value, holder: &str) -> bool {
    element
        .get(holder)
        .and_then(|h| h.get(KEY))
        .is_some_and(|note| flag(note, "paper"))
}
