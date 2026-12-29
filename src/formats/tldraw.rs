//! `.tldr` files: pages of records as JSON, version 1 of the format, from any version of the
//! records in it.

mod path;
mod theme;
mod words;
mod write;

pub use write::write;

use super::excalidraw::{held, kit_crop, missing};
use super::json_values::{self, P, flag, num, number, point};
use super::object_builders::{self, Groups, HAND, MONO, Pictures, SERIF, apart};
use super::{Brought, Kind, MOST_OBJECTS, Notes, Refused, Sheet, round_trip_notes, simple_strokes};
use crate::file::Stored;
use crate::file::progress::{self, Doing};
use crate::object::blend::Blend;
use crate::object::frame::{Frame, join};
use crate::object::image::{self, Picture};
use crate::object::link::Link;
use crate::object::shape::{
    Dash, Fill, Head, Look as ShapeLook, Pattern, ShapeBody, entry, remap, set_ends, walls,
};
use crate::object::text::{Look as TextLook, Sizing};
use crate::object::{AlignX, AlignY, Body, Object};
use crate::pages::paper::Paper;
use rune::rune_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use theme::{Ink, LABELS, LINE_GAP, LINES, NOTE, ON_ARROWS, ROOM, TEXTS};

/// Where a record keeps what other programs have to say.
const HOLDER: &str = "meta";
/// Groups inside groups deeper than this are not from any drawing.
const DEEPEST: usize = 64;

/// The parts of a shape that say whether it was changed since Mugen wrote it.
fn seen(shape: &Value) -> Vec<Value> {
    let own = ["type", "opacity"].map(|key| shape.get(key).cloned().unwrap_or_default());
    let props = shape.get("props").and_then(Value::as_object);
    // Upgrades add fields, so only those are looked at that say what it is.
    const FIELDS: [&str; 24] = [
        "geo",
        "dash",
        "w",
        "h",
        "scale",
        "color",
        "fill",
        "size",
        "richText",
        "font",
        "bend",
        "start",
        "end",
        "arrowheadStart",
        "arrowheadEnd",
        "kind",
        "spline",
        "points",
        "segments",
        "crop",
        "align",
        "textAlign",
        "verticalAlign",
        "labelColor",
    ];
    let field = |key: &str| {
        let found = props.and_then(|all| all.iter().find(|(name, _)| name == key));
        let value = found.map(|(_, value)| value.clone()).unwrap_or_default();
        // It adds which way words run once they are clicked into.
        if key == "richText" {
            told(&value)
        } else {
            value
        }
    };
    own.into_iter().chain(FIELDS.map(field)).collect()
}

/// A tree of words without its attributes.
fn told(tree: &Value) -> Value {
    let props = Value::Object(vec![("richText".into(), tree.clone())]);
    let (text, parts) = words::read(&props, &mut Notes::default());
    Value::Array(vec![text.into(), parts.store()])
}

/// A shape where it lies on its page.
struct Item<'a> {
    /// With its place and turn on the page, whatever groups it is in.
    shape: Value,
    /// The outermost group it is in, and the one Mugen made for the parts of one thing.
    group: Option<&'a str>,
    own: Option<&'a str>,
    /// Whether that group has the one it is in inside it.
    nested: bool,
    locked: bool,
    /// What the groups around it leave of its opacity.
    fade: f64,
}

pub fn read(bytes: &[u8], name: &str) -> Result<Brought, Refused> {
    let root = json_values::parse(bytes, Kind::Tldraw)?;
    let Some(version) = number(&root, "tldrawFileFormatVersion") else {
        // Its first years had files of another kind under the same name.
        let old = root
            .get("document")
            .is_some_and(|d| d.get("pages").is_some());
        return Err(if old {
            Refused::Older(Kind::Tldraw)
        } else {
            Refused::Not(Kind::Tldraw)
        });
    };
    if version > 1.0 {
        return Err(Refused::Newer(Kind::Tldraw));
    }
    let records = root.get("records").and_then(Value::as_array);
    let records = records.ok_or(Refused::Damaged)?;
    if records.len() > MOST_OBJECTS * 2 {
        return Err(Refused::Huge);
    }
    let of = |kind: &'static str| {
        let all = records.iter();
        all.filter(move |record| json_values::words(record, "typeName") == kind)
    };
    let mut inside: HashMap<&str, Vec<&Value>> = HashMap::new();
    for shape in of("shape") {
        inside
            .entry(json_values::words(shape, "parentId"))
            .or_default()
            .push(shape);
    }
    for shapes in inside.values_mut() {
        shapes.sort_by_key(|shape| json_values::words(shape, "index"));
    }
    let mut pages: Vec<&Value> = of("page").collect();
    pages.sort_by_key(|page| json_values::words(page, "index"));
    if pages.is_empty() {
        return Err(Refused::Empty);
    }
    let laid: Vec<Vec<Item>> = pages
        .iter()
        .map(|page| laid(json_values::words(page, "id"), &inside))
        .collect();
    let mut bindings: HashMap<&str, [Option<&Value>; 2]> = HashMap::new();
    for binding in of("binding") {
        let props = json_values::within(binding, "props");
        let end = usize::from(json_values::words(props, "terminal") == "end");
        bindings.entry(json_values::words(binding, "fromId")).or_default()[end] = Some(binding);
    }
    let all = laid.iter().flatten().map(|item| &item.shape);
    let mut reader = Reader {
        assets: of("asset").map(|a| (json_values::words(a, "id"), a)).collect(),
        bindings,
        kept: round_trip_notes::Kept::find(all, HOLDER, seen),
        pictures: Pictures::new(),
        decoded: HashMap::new(),
        groups: Groups::default(),
        places: HashMap::new(),
        old_ids: HashMap::new(),
        whole: HashSet::new(),
        notes: Notes::default(),
    };
    let mut sheets = Vec::new();
    let count = laid.iter().map(Vec::len).sum();
    let mut before = 0;
    for (page, items) in pages.iter().zip(&laid) {
        sheets.push(reader.page(page, items, name, [before, count])?);
        before += items.len();
    }
    Ok(Brought {
        sheets,
        notes: reader.notes,
    })
}

/// All shapes in a page, group or frame from the lowest up, with those in groups in place of the
/// group.
fn laid<'a>(page: &'a str, inside: &HashMap<&'a str, Vec<&'a Value>>) -> Vec<Item<'a>> {
    /// A shape still to be placed, and what is around it.
    struct Next<'a> {
        shape: &'a Value,
        at: P,
        angle: f64,
        deep: usize,
        group: Option<&'a str>,
        own: Option<&'a str>,
        nested: bool,
        locked: bool,
        fade: f64,
    }
    let mut items = Vec::new();
    let mut visited: HashSet<&str> = HashSet::new();
    let shapes = |id: &str| inside.get(id).into_iter().flatten().rev().copied();
    let start = |shape| Next {
        shape,
        at: [0.0; 2],
        angle: 0.0,
        deep: 0,
        group: None,
        own: None,
        nested: false,
        locked: false,
        fade: 1.0,
    };
    let mut next: Vec<Next> = shapes(page).map(start).collect();
    while let Some(up) = next.pop() {
        let id = json_values::words(up.shape, "id");
        if !visited.insert(id) || up.deep > DEEPEST {
            continue;
        }
        let own_at = [num(up.shape, "x", 0.0), num(up.shape, "y", 0.0)];
        let turned = object_builders::turn(own_at, [0.0; 2], up.angle);
        let at = [up.at[0] + turned[0], up.at[1] + turned[1]];
        let angle = up.angle + num(up.shape, "rotation", 0.0);
        let locked = up.locked || flag(up.shape, "isLocked");
        let fade = num(up.shape, "opacity", 1.0).clamp(0.0, 1.0);
        let grouped = json_values::words(up.shape, "type") == "group";
        let (mut group, mut own, mut nested) = (up.group, up.own, up.nested);
        if grouped && round_trip_notes::is_own(up.shape, HOLDER) {
            own = Some(id);
        } else if grouped {
            nested |= group.is_some();
            group = group.or(Some(id));
        }
        next.extend(shapes(id).map(|shape| Next {
            shape,
            at,
            angle,
            deep: up.deep + 1,
            group,
            own,
            nested,
            locked,
            // A frame does not fade what is in it, but a group does.
            fade: if grouped { up.fade * fade } else { up.fade },
        }));
        if !grouped {
            let mut shape = up.shape.clone();
            for (key, to) in [("x", at[0]), ("y", at[1]), ("rotation", angle)] {
                match shape.get_mut(key) {
                    Some(value) => *value = to.store(),
                    None => {
                        if let Some(all) = shape.as_object_mut() {
                            all.push((key.into(), to.store()));
                        }
                    }
                }
            }
            items.push(Item {
                shape,
                group,
                own,
                nested,
                locked,
                fade: up.fade,
            });
        }
    }
    items
}

struct Reader<'a> {
    assets: HashMap<&'a str, &'a Value>,
    bindings: HashMap<&'a str, [Option<&'a Value>; 2]>,
    kept: round_trip_notes::Kept,
    pictures: Pictures,
    decoded: HashMap<&'a str, Option<Arc<Picture>>>,
    groups: Groups,
    /// Where tldraw has a shape, and what it became.
    places: HashMap<String, (Frame, Option<u64>)>,
    old_ids: HashMap<u64, u64>,
    whole: HashSet<u64>,
    notes: Notes,
}

/// What an end of an arrow is attached to, whichever way the file says it.
struct Hold {
    target: String,
    anchor: P,
    exact: bool,
}

impl<'a> Reader<'a> {
    /// `placed` is how many shapes came before those of this page, and how many there are.
    fn page(
        &mut self,
        page: &Value,
        items: &[Item<'a>],
        name: &str,
        placed: [usize; 2],
    ) -> Result<Sheet, Refused> {
        let note = page.get(HOLDER).and_then(|h| h.get(round_trip_notes::KEY));
        let note = note.and_then(|note| note.get("page"));
        let paper = note
            .and_then(|page| page.get("paper"))
            .and_then(Paper::restore);
        let title = json_values::words(page, "name");
        if items.iter().any(|item| item.nested) {
            self.notes.add(tr!(
                "infinity.excalidraw.groups_inside_groups_became_one_group"
            ));
        }
        let is_arrow = |item: &Item, kept: &round_trip_notes::Kept| {
            json_values::words(&item.shape, "type") == "arrow" && !kept.has(&item.shape, HOLDER)
        };
        let mut made: Vec<Vec<Arc<Object>>> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            progress::tell(Doing::Objects, placed[0] + i, placed[1]);
            let paper = round_trip_notes::is_paper(&item.shape, HOLDER);
            // Arrows need everything else in its place.
            if paper || is_arrow(item, &self.kept) {
                made.push(Vec::new());
                continue;
            }
            let objects = self.made(item);
            let id = json_values::words(&item.shape, "id").to_owned();
            let place = place(&item.shape, objects.first());
            let first = objects.first().map(|object| object.id);
            self.places.insert(id, (place, first));
            made.push(objects.into_iter().map(Arc::new).collect());
        }
        self.group_places(items);
        let all: Vec<Arc<Object>> = made.iter().flatten().cloned().collect();
        for (item, made) in items.iter().zip(&mut made) {
            if is_arrow(item, &self.kept) {
                let arrow = self.arrow(item, &all);
                let arrow = self.finished(arrow, item, false);
                made.extend(arrow.into_iter().map(Arc::new));
            }
        }
        let mut objects: Vec<Arc<Object>> = made.into_iter().flatten().collect();
        for object in &mut objects {
            let bound =
                matches!(&object.body, Body::Shape(s) if s.binds.iter().any(Option::is_some));
            if bound && self.whole.contains(&object.id) {
                *object = object.with(|o| remap(o, &self.old_ids));
            }
        }
        if objects.len() > MOST_OBJECTS {
            return Err(Refused::Huge);
        }
        Ok(Sheet {
            name: if title.is_empty() { name } else { title }.to_owned(),
            paper: paper.unwrap_or_else(|| object_builders::board(theme::PAGE)),
            objects,
            stack: Default::default(),
            tint: Default::default(),
            talk: Default::default(),
        })
    }

    /// Where groups are, for arrows to them: around everything in them.
    fn group_places(&mut self, items: &[Item]) {
        let mut around: HashMap<&str, [f64; 4]> = HashMap::new();
        for item in items {
            let id = json_values::words(&item.shape, "id");
            let Some((frame, _)) = self.places.get(id) else {
                continue;
            };
            let bounds = frame.bounds(0.0);
            for group in [item.group, item.own].into_iter().flatten() {
                let all = around.entry(group).or_insert(bounds);
                *all = join(*all, bounds);
            }
        }
        for (id, bounds) in around {
            self.places
                .insert(id.to_owned(), (Frame::around(bounds), None));
        }
    }

    /// The objects for anything but an arrow.
    fn made(&mut self, item: &Item<'a>) -> Vec<Object> {
        let shape = &item.shape;
        let whole = self.kept.has(shape, HOLDER);
        let kind = json_values::words(shape, "type");
        let notes = self.notes.clone();
        let plain = if !whole || matches!(kind, "draw" | "image") {
            self.plain(shape)
        } else {
            Vec::new()
        };
        if whole {
            let mut plain = plain;
            let corner = [num(shape, "x", 0.0), num(shape, "y", 0.0)];
            let taken = self.kept.take(shape, HOLDER, corner, || plain.pop());
            // Nothing is lost if it comes back whole.
            self.notes = notes;
            if let Some(object) = taken {
                return self.finished(Vec::from_iter(object), item, true);
            }
            let plain = self.plain(shape);
            return self.finished(plain, item, false);
        }
        self.finished(plain, item, false)
    }

    /// Gives objects their group, lock and opacity.
    fn finished(&mut self, mut objects: Vec<Object>, item: &Item, noted: bool) -> Vec<Object> {
        let own = (objects.len() > 1).then(crate::object::fresh);
        let group = match (item.group, item.own) {
            (Some(group), _) => Some(self.groups.id(group)),
            (None, Some(own)) if !noted => Some(self.groups.id(own)),
            _ => own,
        };
        let address = json_values::words(json_values::within(&item.shape, "props"), "url");
        let link = Link::typed(address);
        if !address.is_empty() && link.is_none() {
            self.notes
                .add(tr!("infinity.excalidraw.a_link_was_left_out"));
        }
        for object in &mut objects {
            object.group = group;
            object.locked = item.locked;
            object.link = object.link.take().or_else(|| link.clone());
            if item.fade < 1.0 {
                match &mut object.body {
                    Body::Ink { stroke, .. } => {
                        Arc::make_mut(stroke).look.opacity *= item.fade;
                    }
                    Body::Text(text) => text.look.opacity *= item.fade,
                    Body::Shape(shape) => shape.look.opacity *= item.fade,
                    Body::Image(image) => image.look.opacity *= item.fade,
                    Body::Data(data) => data.look.opacity *= item.fade,
                    Body::Math(math) => math.look.opacity *= item.fade,
                    Body::Graph(graph) => graph.look.chart.opacity *= item.fade,
                    Body::Audio(audio) => audio.look.opacity *= item.fade,
                }
            }
        }
        if let Some(first) = objects.first() {
            if noted {
                self.whole.insert(first.id);
            }
            if let Some(old) = round_trip_notes::id(&item.shape, HOLDER) {
                self.old_ids.entry(old).or_insert(first.id);
            }
        }
        objects
    }

    fn plain(&mut self, shape: &Value) -> Vec<Object> {
        let props = json_values::within(shape, "props");
        match json_values::words(shape, "type") {
            "geo" => self.geo(shape, props),
            "note" => vec![self.note(shape, props)],
            "text" => vec![self.text(shape, props)],
            "draw" => self.draw(shape, props),
            "highlight" => self.highlight(shape, props),
            "line" => self.line(shape, props),
            "image" => vec![self.image(shape, props)],
            "frame" => self.frame(shape, props),
            "bookmark" | "embed" => {
                self.notes.add(tr!(
                    "infinity.excalidraw.an_embedded_page_became_a_box_with"
                ));
                vec![missing(place(shape, None), json_values::words(props, "url").into())]
            }
            "video" => {
                self.notes
                    .add(tr!("infinity.tldraw.a_video_became_an_empty_box"));
                vec![missing(place(shape, None), "Video".into())]
            }
            _ => {
                self.notes.add(tr!(
                    "infinity.excalidraw.something_mugen_does_not_know_was_left"
                ));
                Vec::new()
            }
        }
    }

    fn ink(&mut self, props: &Value, key: &str) -> &'static Ink {
        let name = json_values::words(props, key);
        theme::named(name).unwrap_or_else(|| {
            if !name.is_empty() {
                self.notes
                    .add(tr!("infinity.kit.a_colour_mugen_does_not_know_became"));
            }
            &theme::INKS[0]
        })
    }

    /// How a shape is drawn, and how it is filled.
    fn look(&mut self, shape: &Value, props: &Value) -> ShapeLook {
        let ink = self.ink(props, "color");
        let width = LINES[theme::size(json_values::words(props, "size"))] * scale(props);
        let dash = json_values::words(props, "dash");
        // Ink is meant to look like that.
        if dash == "draw" && json_values::words(shape, "type") != "draw" {
            self.notes.add(tr!(
                "infinity.excalidraw.lines_that_looked_drawn_by_hand_became"
            ));
        }
        let mut look = ShapeLook {
            stroke: dash != "none",
            stroke_color: Some(ink.line),
            width,
            dash: match dash {
                "dashed" => Dash::Dashed,
                "dotted" => Dash::Dotted,
                _ => Dash::Solid,
            },
            opacity: opacity(shape),
            ..ShapeLook::default()
        };
        let solid = match json_values::words(props, "fill") {
            "semi" => theme::SEMI,
            "solid" => ink.pale,
            "fill" => ink.line,
            "lined-fill" => ink.lined,
            "pattern" => {
                look.fill = Fill::Pattern;
                look.pattern = Pattern::Lines;
                look.pattern_color = Some(ink.hatch);
                look.pattern_gap = 5.5 * scale(props);
                look.pattern_weight = (2.0 * scale(props)).max(0.5);
                look.pattern_angle = 135.0;
                return look;
            }
            _ => return look,
        };
        (look.fill, look.color) = (Fill::Solid, Some(solid));
        look
    }

    /// How words look, with letters as large as given.
    fn letters(&mut self, props: &Value, size: f64, color: &str) -> TextLook {
        let (name, wanted): (&str, &[&str]) = match json_values::words(props, "font") {
            "sans" => ("IBM Plex Sans", &["IBM Plex Sans"]),
            "serif" => ("IBM Plex Serif", &SERIF),
            "mono" => ("IBM Plex Mono", &MONO),
            _ => ("Shantell Sans", &HAND),
        };
        let all: Vec<&str> = [name].iter().chain(wanted).copied().collect();
        let font = object_builders::font(&all);
        if font != name {
            self.notes.add(tr!(
                "infinity.excalidraw.a_font_this_computer_does_not_have"
            ));
        }
        let align = match props.get("textAlign") {
            Some(_) => json_values::words(props, "textAlign"),
            None => json_values::words(props, "align"),
        };
        TextLook {
            font: font.into(),
            size: size.clamp(1.0, 4000.0),
            line_gap: LINE_GAP * 100.0,
            color: Some(self.ink(props, color).line),
            align: match align {
                "start" | "start-legacy" => AlignX::Left,
                "end" | "end-legacy" => AlignX::Right,
                _ => AlignX::Center,
            },
            down: match json_values::words(props, "verticalAlign") {
                "start" => AlignY::Top,
                "end" => AlignY::Bottom,
                _ => AlignY::Middle,
            },
            padding: 0.0,
            sizing: Sizing::Auto,
            ..TextLook::default()
        }
    }

    fn geo(&mut self, shape: &Value, props: &Value) -> Vec<Object> {
        let mut frame = place(shape, None);
        frame.flip = [flag(props, "flipX"), flag(props, "flipY")];
        let [w, h] = frame.size;
        let least = w.min(h).max(1e-6);
        // Its proportions, in the shares our shapes have.
        let slant = 38.0 * least / w.max(1e-6);
        let along = |across: f64| [38.0 * least / across.max(1e-6), 68.0, 0.0];
        let (id, values) = match json_values::words(props, "geo") {
            "ellipse" => ("ellipse", None),
            "triangle" => ("triangle", None),
            "diamond" => ("rhombus", None),
            "pentagon" => ("pentagon", None),
            "hexagon" => ("hexagon", None),
            "octagon" => ("octagon", None),
            "star" => ("star", Some([5.0, 50.0, 0.0])),
            "rhombus" => ("parallelogram", Some([slant, 0.0, 0.0])),
            "rhombus-2" => {
                frame.flip[0] = !frame.flip[0];
                ("parallelogram", Some([slant, 0.0, 0.0]))
            }
            "oval" => ("capsule", None),
            "trapezoid" => ("trapezoid", Some([slant, 0.0, 0.0])),
            "arrow-right" => ("arrow-right", Some(along(h))),
            "arrow-left" => ("arrow-left", Some(along(h))),
            "arrow-up" => ("arrow-up", Some(along(w))),
            "arrow-down" => ("arrow-down", Some(along(w))),
            "cloud" => ("cloud", None),
            "heart" => ("heart", None),
            _ => ("rect", None),
        };
        let mut look = self.look(shape, props);
        let size = LABELS[theme::size(json_values::words(props, "size"))] * scale(props);
        let (text, parts) = words::read(props, &mut self.notes);
        if !text.is_empty() {
            look.text = self.letters(props, size, "labelColor");
        }
        let mut body = ShapeBody::new(entry(id), look);
        if let Some(values) = values {
            body.values = values;
        }
        (body.words, body.parts) = (text, parts);
        // Its words have the same room all around, ours a share of the shape and then some.
        let room = body.text_frame(&frame).size;
        let edge = ((w - room[0]) / 2.0).min((h - room[1]) / 2.0);
        body.look.text.padding = (ROOM * scale(props) - edge).max(0.0);
        let [wide, _] = body.look.text.measure(&body.words, &body.parts, None);
        let wraps = wide > w - 2.0 * ROOM * scale(props);
        let line = ShapeLook {
            fill: Fill::None,
            text: TextLook::default(),
            ..body.look.clone()
        };
        let mut object = Object::new(frame, Body::Shape(body));
        object_builders::label(&mut object, wraps);
        // The marks in a crossed or ticked box are lines of their own.
        let marks: &[&[P]] = match json_values::words(props, "geo") {
            "x-box" => &[&[[-0.5, -0.5], [0.5, 0.5]], &[[0.5, -0.5], [-0.5, 0.5]]],
            "check-box" => &[&[[-0.16, 0.11], [0.04, 0.41], [0.41, -0.19]]],
            _ => &[],
        };
        let mut objects = vec![object];
        let crossed = marks.len() > 1;
        for mark in marks {
            let points: Vec<P> = mark
                .iter()
                .map(|p| {
                    let by = if crossed { frame.size } else { [least; 2] };
                    frame.to_world([p[0] * by[0], p[1] * by[1]])
                })
                .collect();
            objects.push(lined(&points, line.clone(), false));
        }
        objects
    }

    fn note(&mut self, shape: &Value, props: &Value) -> Object {
        let by = scale(props);
        let size = LABELS[theme::size(json_values::words(props, "size"))];
        // Words shrink to fit. Files have the share that is left, older ones the size itself.
        let size = match num(props, "fontSizeAdjustment", 1.0) {
            v if v <= 0.0 => size,
            v if v <= 2.0 => size * v,
            v => v,
        };
        let fill = self.ink(props, "color").note;
        let (text, parts) = words::read(props, &mut self.notes);
        let letters = self.letters(props, size * by, "labelColor");
        let look = TextLook {
            // Black words on a note are really black.
            color: letters
                .color
                .map(|c| if c == theme::INKS[0].line { 0 } else { c }),
            fill: true,
            fill_color: Some(fill),
            padding: ROOM * by,
            sizing: Sizing::Fixed,
            shadow: true,
            shadow_opacity: 18.0,
            shadow_blur: 8.0 * by,
            shadow_y: 4.0 * by,
            opacity: opacity(shape),
            ..letters
        };
        let frame = place(shape, None);
        if text.is_empty() {
            let look = ShapeLook {
                fill: Fill::Solid,
                color: Some(fill),
                stroke: false,
                shadow: true,
                shadow_opacity: 18.0,
                shadow_blur: look.shadow_blur,
                shadow_y: look.shadow_y,
                opacity: look.opacity,
                ..ShapeLook::default()
            };
            return Object::new(frame, Body::Shape(ShapeBody::new(entry("rect"), look)));
        }
        let mut object = object_builders::text_in(text, look, frame);
        if let Body::Text(text) = &mut object.body {
            text.parts = parts;
        }
        object
    }

    fn text(&mut self, shape: &Value, props: &Value) -> Object {
        let size = TEXTS[theme::size(json_values::words(props, "size"))] * scale(props);
        let free = props.get("autoSize").and_then(Value::as_bool) != Some(false);
        let look = TextLook {
            sizing: if free { Sizing::Auto } else { Sizing::Height },
            down: AlignY::Top,
            opacity: opacity(shape),
            ..self.letters(props, size, "color")
        };
        let (text, parts) = words::read(props, &mut self.notes);
        let mut body = crate::object::text::TextBody::new(text, look);
        body.parts = parts;
        let frame = body.fit(&place(shape, None));
        Object::new(frame, Body::Text(body))
    }

    /// The pieces of a drawn line in the world, one after the other.
    fn dots(&mut self, shape: &Value, props: &Value) -> Vec<path::Dot> {
        let by = [num(props, "scaleX", 1.0), num(props, "scaleY", 1.0)];
        let (corner, angle) = corner(shape);
        let segments = props.get("segments").and_then(Value::as_array);
        let mut all: Vec<path::Dot> = Vec::new();
        for segment in segments.unwrap_or(&[]) {
            let Some(dots) = path::read(segment) else {
                self.notes
                    .add(tr!("infinity.tldraw.a_damaged_part_of_a_drawing_was"));
                continue;
            };
            for [x, y, z] in dots {
                let at = [corner[0] + x * by[0], corner[1] + y * by[1]];
                let [x, y] = object_builders::turn(at, corner, angle);
                // Segments begin where the one before ended.
                if all.last().is_none_or(|last| last[..2] != [x, y]) {
                    all.push([x, y, z]);
                }
            }
        }
        all
    }

    fn draw(&mut self, shape: &Value, props: &Value) -> Vec<Object> {
        let dots = self.dots(shape, props);
        if dots.is_empty() {
            return Vec::new();
        }
        let look = self.look(shape, props);
        let places: Vec<P> = dots.iter().map(|d| [d[0], d[1]]).collect();
        let closed = flag(props, "isClosed") && places.len() > 3;
        // Straight lines with a pen are shapes someone built, and so is anything dashed.
        let segments = props
            .get("segments")
            .and_then(Value::as_array)
            .unwrap_or(&[]);
        let straight = segments.iter().all(|s| json_values::words(s, "type") == "straight");
        if straight || look.dash != Dash::Solid || !look.stroke {
            let places = simple_strokes::thinned(&places, 0.01);
            return vec![lined(&places, look, closed)];
        }
        let radii = widths(&dots, props, look.width);
        let samples: Vec<[f64; 3]> = places
            .iter()
            .zip(&radii)
            .map(|(p, r)| [p[0], p[1], *r])
            .collect();
        let ink = crate::object::ink::Look {
            size: 2.0 * radii.iter().sum::<f64>() / radii.len() as f64,
            color: look.stroke_color,
            opacity: look.opacity,
            ..crate::object::ink::Look::default()
        };
        let stroke = object_builders::ink(ink, &samples);
        // Ink has no inside in Mugen, so what filled a loop is a shape under it.
        let under = (closed && look.fill != Fill::None).then(|| {
            self.notes
                .add(tr!("infinity.excalidraw.the_inside_of_closed_ink_became_a"));
            let look = ShapeLook {
                stroke: false,
                ..look
            };
            lined(&places, look, true)
        });
        under.into_iter().chain(stroke).collect()
    }

    fn highlight(&mut self, shape: &Value, props: &Value) -> Vec<Object> {
        let dots = self.dots(shape, props);
        let width = TEXTS[theme::size(json_values::words(props, "size"))] * 1.12 * scale(props) + 1.0;
        let samples: Vec<[f64; 3]> = dots.iter().map(|d| [d[0], d[1], width / 2.0]).collect();
        let look = crate::object::ink::Look {
            size: width,
            color: Some(self.ink(props, "color").marker),
            // It lies partly under and partly over everything. This looks the same.
            opacity: opacity(shape) * 0.82,
            blend: Blend::Multiply,
            ..crate::object::ink::Look::default()
        };
        object_builders::ink(look, &samples).into_iter().collect()
    }

    fn line(&mut self, shape: &Value, props: &Value) -> Vec<Object> {
        let (corner, angle) = corner(shape);
        // Points by name, in a list, or as the handles of the first versions.
        let held = props.get("points").or_else(|| props.get("handles"));
        let mut points: Vec<(&str, P)> = match held {
            Some(Value::Array(all)) => all.iter().filter_map(|p| Some(("", point(p)?))).collect(),
            Some(Value::Object(all)) => all
                .iter()
                .filter_map(|(_, p)| Some((json_values::words(p, "index"), point(p)?)))
                .collect(),
            _ => Vec::new(),
        };
        points.sort_by_key(|(index, _)| *index);
        let points: Vec<P> = points
            .into_iter()
            .map(|(_, [x, y])| object_builders::turn([corner[0] + x, corner[1] + y], corner, angle))
            .collect();
        if points.len() < 2 {
            self.notes
                .add(tr!("infinity.excalidraw.a_line_without_a_length_was_left"));
            return Vec::new();
        }
        let points = if json_values::words(props, "spline") == "cubic" {
            object_builders::spline(&points, false)
        } else {
            points
        };
        let look = self.look(shape, props);
        vec![lined(&points, look, false)]
    }

    fn image(&mut self, shape: &Value, props: &Value) -> Object {
        let mut frame = place(shape, None);
        let id = json_values::words(props, "assetId");
        let picture = match self.assets.get_key_value(id) {
            None => None,
            Some((id, asset)) => {
                let pictures = &self.pictures;
                let found = self.decoded.entry(id).or_insert_with(|| {
                    let url = json_values::words(asset.get("props")?, "src");
                    pictures.decode(json_values::data_url(url)?.0)
                });
                found.clone()
            }
        };
        let Some(picture) = picture else {
            self.notes
                .add(tr!("infinity.excalidraw.a_picture_that_is_not_in_the"));
            return missing(frame, String::new());
        };
        frame.flip = [flag(props, "flipX"), flag(props, "flipY")];
        let mut look = image::Look {
            opacity: opacity(shape),
            ..image::Look::default()
        };
        if let Some(crop) = props.get("crop").filter(|crop| !crop.is_null()) {
            let corner =
                |key: &str, usual: f64| crop.get(key).and_then(point).unwrap_or([usual; 2]);
            let ([l, t], [r, b]) = (corner("topLeft", 0.0), corner("bottomRight", 1.0));
            let mut cut = [l, t, 1.0 - r, 1.0 - b];
            // It mirrors what is left, we mirror the picture and then cut.
            for i in 0..2 {
                if frame.flip[i] {
                    cut.swap(i, i + 2);
                }
            }
            look.set_crop(kit_crop(cut));
            if flag(crop, "isCircle") {
                look.radius = frame.size[0].min(frame.size[1]) / 2.0;
            }
        }
        object_builders::picture(picture, frame, look)
    }

    fn frame(&mut self, shape: &Value, props: &Value) -> Vec<Object> {
        self.notes
            .add(tr!("infinity.excalidraw.a_frame_became_a_box_with_its"));
        let look = ShapeLook {
            fill: Fill::Solid,
            color: Some(0xff_ffff),
            stroke_color: Some(0x71_7171),
            width: 1.0,
            opacity: opacity(shape),
            ..ShapeLook::default()
        };
        let frame = place(shape, None);
        let name = json_values::words(props, "name");
        let letters = TextLook {
            size: 12.0,
            color: Some(0x71_7171),
            padding: 0.0,
            ..TextLook::default()
        };
        let [w, h] = frame.size;
        let over = Frame {
            center: frame.to_world([5.0 - w / 2.0, -h / 2.0 - 12.0]),
            size: [10.0, 16.0],
            ..frame
        };
        vec![
            Object::new(frame, Body::Shape(ShapeBody::new(entry("rect"), look))),
            object_builders::text_in(
                if name.is_empty() { "Frame" } else { name }.to_owned(),
                letters,
                over,
            ),
        ]
    }

    /// What the ends of an arrow are attached to.
    fn holds(&self, shape: &Value, props: &Value) -> [Option<Hold>; 2] {
        let id = json_values::words(shape, "id");
        let bindings = self.bindings.get(id).copied().unwrap_or_default();
        [("start", 0), ("end", 1)].map(|(key, i)| {
            let (target, said) = match bindings[i] {
                Some(binding) => (json_values::words(binding, "toId"), binding.get("props")?),
                // Before there were records for it, an end said so itself.
                None => {
                    let end = props.get(key)?;
                    (json_values::words(end, "boundShapeId"), end)
                }
            };
            let exact = flag(said, "isExact");
            let aimed = said
                .get("isPrecise")
                .is_none_or(|p| p.as_bool() == Some(true));
            let anchor = said.get("normalizedAnchor").and_then(point);
            self.places.contains_key(target).then(|| Hold {
                target: target.to_owned(),
                anchor: anchor.filter(|_| aimed || exact).unwrap_or([0.5; 2]),
                exact,
            })
        })
    }

    fn arrow(&mut self, item: &Item, all: &[Arc<Object>]) -> Vec<Object> {
        let shape = &item.shape;
        let props = json_values::within(shape, "props");
        let (corner, angle) = corner(shape);
        let holds = self.holds(shape, props);
        let mut ends = [("start", 0), ("end", 1)].map(|(key, i)| match &holds[i] {
            Some(hold) => {
                let (frame, _) = self.places[&hold.target];
                let still = Frame {
                    flip: [false; 2],
                    ..frame
                };
                still.to_world([0, 1].map(|k| (hold.anchor[k] - 0.5) * frame.size[k]))
            }
            None => {
                let at = props.get(key).and_then(point).unwrap_or_default();
                object_builders::turn([corner[0] + at[0], corner[1] + at[1]], corner, angle)
            }
        });
        let mut look = self.look(shape, props);
        look.fill = Fill::None;
        let heads = ["arrowheadStart", "arrowheadEnd"].map(|key| self.head(json_values::words(props, key)));
        [look.head_start, look.head_end] = heads;
        let targets: [Option<Arc<Object>>; 2] = [0, 1].map(|i| {
            let (_, id) = self.places.get(&holds[i].as_ref()?.target)?;
            let found = id.and_then(|id| all.iter().find(|o| o.id == id));
            if found.is_none() {
                self.notes
                    .add(tr!("infinity.tldraw.an_arrow_let_go_of_a_group"));
            }
            found.cloned()
        });
        let elbow = json_values::words(props, "kind") == "elbow";
        let bend = num(props, "bend", 0.0);
        let mut points = if elbow {
            vec![ends[0], ends[1]]
        } else {
            object_builders::arc(ends[0], ends[1], -bend)
        };
        // An end that only aims at something stops a little before it.
        for i in 0..2 {
            let Some(hold) = holds[i].as_ref().filter(|hold| !hold.exact) else {
                continue;
            };
            let gap = if heads[i] == Head::None {
                0.0
            } else {
                10.0 * scale(props) + look.width
            };
            let frame = self.places[&hold.target].0;
            if i == 1 {
                points.reverse();
            }
            points = left(points, &frame, targets[i].as_deref(), gap);
            if i == 1 {
                points.reverse();
            }
        }
        (ends[0], ends[1]) = (points[0], points[points.len() - 1]);
        let length: f64 = points.windows(2).map(|p| apart(p[0], p[1])).sum();
        // As long as three times the width, and never more than a fifth of the arrow.
        let head = (length / 5.0).clamp(look.width, look.width * 3.0);
        look.head_size = (head * 1.07 / look.width.max(1.5)).max(1.0);
        look.gap = 0.0;
        let binds = [0, 1].map(|i| Some(held(targets[i].as_deref()?, ends[i])));
        let mut object = if elbow && length > 1e-6 {
            self.notes
                .add(tr!("infinity.tldraw.an_arrow_with_right_angles_found_its"));
            look.bend = num(props, "elbowMidPoint", 0.5).clamp(0.0, 1.0) * 100.0;
            let body = ShapeBody::new(entry("elbow"), look);
            let mut object = Object::new(Frame::default(), Body::Shape(body));
            set_ends(&mut object, ends, binds, all, &walls(all));
            object
        } else {
            let mut object = lined(&points, look, false);
            if let Body::Shape(body) = &mut object.body
                && binds.iter().any(Option::is_some)
            {
                // Only lines with two ends hold on to things. They keep their bends.
                body.entry = entry("line");
                body.binds = binds;
            }
            object
        };
        object.frame.angle = 0.0;
        let (text, parts) = words::read(props, &mut self.notes);
        if let Body::Shape(body) = &mut object.body
            && !text.is_empty()
        {
            let size = ON_ARROWS[theme::size(json_values::words(props, "size"))] * scale(props);
            body.look.text = TextLook {
                align: AlignX::Center,
                down: AlignY::Middle,
                sizing: Sizing::Auto,
                padding: 4.0 * scale(props),
                ..self.letters(props, size, "labelColor")
            };
            body.look.label_at = num(props, "labelPosition", 0.5).clamp(0.0, 1.0) * 100.0;
            (body.words, body.parts) = (text, parts);
        }
        vec![object]
    }

    fn head(&mut self, kind: &str) -> Head {
        match kind {
            "none" | "" => Head::None,
            "triangle" => Head::Triangle,
            "square" => Head::Square,
            "dot" => Head::Circle,
            "diamond" => Head::Diamond,
            "bar" | "pipe" => Head::Bar,
            "arrow" => Head::Arrow,
            _ => {
                self.notes.add(tr!(
                    "infinity.excalidraw.an_arrowhead_became_the_closest_one_mugen"
                ));
                Head::Triangle
            }
        }
    }
}

fn scale(props: &Value) -> f64 {
    num(props, "scale", 1.0).clamp(0.001, 1000.0)
}

fn opacity(shape: &Value) -> f64 {
    num(shape, "opacity", 1.0).clamp(0.0, 1.0) * 100.0
}

/// The top left corner of a shape before it was turned, and by how much it was.
fn corner(shape: &Value) -> (P, f64) {
    let angle = num(shape, "rotation", 0.0) % std::f64::consts::TAU;
    ([num(shape, "x", 0.0), num(shape, "y", 0.0)], angle)
}

/// Where tldraw has a shape. Shapes without a size of their own are where their `object` is.
fn place(shape: &Value, object: Option<&Object>) -> Frame {
    let props = json_values::within(shape, "props");
    let side = |key: &str| num(props, key, 0.0).abs();
    let size = match (json_values::words(shape, "type"), object) {
        ("note", _) => {
            let by = scale(props);
            [NOTE * by, (NOTE + side("growY")) * by]
        }
        ("geo", _) => [side("w"), side("h") + side("growY")],
        ("image" | "frame" | "bookmark" | "embed" | "video", _) => [side("w"), side("h")],
        (_, Some(object)) => return object.frame,
        _ => [side("w"), 0.0],
    };
    let ([x, y], angle) = corner(shape);
    let upright = Frame::around([x, y, x + size[0], y + size[1]]);
    Frame {
        center: object_builders::turn(upright.center, [x, y], angle),
        angle,
        ..upright
    }
}

/// A line through points, or a shape around them.
fn lined(points: &[P], look: ShapeLook, closed: bool) -> Object {
    let id = match points.len() {
        _ if closed => "freeform",
        2 => "line",
        _ => "polyline",
    };
    let mut body = ShapeBody::new(entry(id), look);
    body.radius = 0.0;
    let mut frame = Frame::default();
    body.place(&mut frame, points);
    Object::new(frame, Body::Shape(body))
}

/// Half the width of ink at each of its points.
fn widths(dots: &[path::Dot], props: &Value, width: f64) -> Vec<f64> {
    if json_values::words(props, "dash") != "draw" {
        return vec![width / 2.0; dots.len()];
    }
    if flag(props, "isPen") {
        let size = 1.0 + width * 1.2;
        return dots.iter().map(|dot| size * pressed(dot[2])).collect();
    }
    let places: Vec<P> = dots.iter().map(|d| [d[0], d[1]]).collect();
    let bent = |p: f64| ((0.25 + 0.5 * p) * std::f64::consts::FRAC_PI_2).sin();
    super::excalidraw::kit_pressure(&places, width)
        .into_iter()
        .map(|p| width * bent(p))
        .collect()
}

/// The share of its size a pen's line has as radius at a pressure.
fn pressed(pressure: f64) -> f64 {
    let t = 0.5 - 0.62 * (0.5 - pressure.clamp(0.0, 1.0));
    0.65 * t + 0.35 * (t * std::f64::consts::FRAC_PI_2).sin()
}

/// What is left of a line that begins inside a shape: from where it comes out for good, and a
/// gap further.
fn left(points: Vec<P>, frame: &Frame, target: Option<&Object>, gap: f64) -> Vec<P> {
    let outline: Vec<P> = match target.map(|o| (&o.body, o)) {
        Some((Body::Shape(shape), object)) => {
            let flat = shape.flat(object.frame.size, 1.0);
            let run = flat.runs.iter().find(|run| run.closed);
            let world = |p: &P| object.frame.to_world(*p);
            run.map_or_else(Vec::new, |run| run.points.iter().map(world).collect())
        }
        _ => Vec::new(),
    };
    let outline = if outline.is_empty() {
        frame.corners().to_vec()
    } else {
        outline
    };
    let inside = |p: P| {
        let next = outline.iter().cycle().skip(1);
        let crossed = outline.iter().zip(next).filter(|(a, b)| {
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        });
        crossed.count() % 2 == 1
    };
    let total: f64 = points.windows(2).map(|p| apart(p[0], p[1])).sum();
    let steps = 256;
    let at = |i: f64| along(&points, total * i / f64::from(steps));
    let Some(last) = (0..=steps).rev().find(|&i| inside(at(i.into()))) else {
        return points;
    };
    if last == steps {
        // All of it is in there, so there is nothing to stop before.
        return points;
    }
    let (mut within, mut out) = (f64::from(last), f64::from(last) + 1.0);
    for _ in 0..20 {
        let middle = (within + out) / 2.0;
        if inside(at(middle)) {
            within = middle;
        } else {
            out = middle;
        }
    }
    let from = total * out / f64::from(steps);
    // Something of it stays, however short it is.
    let from = (from + gap).min(from + (total - from) * 0.8);
    let mut gone = 0.0;
    let mut rest = vec![along(&points, from)];
    for pair in points.windows(2) {
        gone += apart(pair[0], pair[1]);
        if gone > from + 1e-9 {
            rest.push(pair[1]);
        }
    }
    if rest.len() < 2 { points } else { rest }
}

/// The point of a line some way along it.
fn along(points: &[P], mut way: f64) -> P {
    for pair in points.windows(2) {
        let length = apart(pair[0], pair[1]);
        if way <= length && length > 0.0 {
            let t = way / length;
            return [0, 1].map(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * t);
        }
        way -= length;
    }
    points.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests;
