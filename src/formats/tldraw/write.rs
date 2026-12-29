//! Pages as a tldraw file. It opens only if every field of every record is there and right, so
//! all of them are written, in the version of the format this module was made for.

use super::path;
use super::theme::{self, INKS, Ink, LABELS, LINE_GAP, LINES, NOTE, SIZES, TEXTS, closest};
use super::{HOLDER, pressed, seen, words};
use crate::file::Stored;
use crate::formats::color::{apart, between};
use crate::formats::json_values::P;
use crate::formats::object_builders::{self, Face};
use crate::formats::{Drawn, Leaf, Notes, Options, json_values, round_trip_notes, simple_strokes};
use crate::object::blend::Blend;
use crate::object::data::rgb;
use crate::object::frame::{Frame, around};
use crate::object::image::ImageBody;
use crate::object::link::Link;
use crate::object::shape::{self, Dash, Fill, Form, Head, Look as ShapeLook, Route, ShapeBody};
use crate::object::text::{Look as TextLook, Sizing, TextBody, parts::Parts};
use crate::object::{AlignX, AlignY, Body, Object, extent, fresh};
use crate::pages::paper::Model;
use rune::Color;
use rune::rune_json::{Value, json, to_vec};
use std::collections::HashMap;

pub fn write(leaves: &[Leaf], options: Options, drawn: &Drawn) -> Option<(Vec<u8>, Notes)> {
    let mut writer = Writer {
        options,
        drawn,
        records: Vec::new(),
        assets: HashMap::new(),
        notes: Notes::default(),
        ink: 0,
        fill: 0,
    };
    writer.records.push(json!({
        "gridSize": 10,
        "name": "",
        "meta": {},
        "id": "document:document",
        "typeName": "document",
    }));
    for (i, leaf) in leaves.iter().enumerate() {
        writer.leaf(leaf, i);
    }
    let file = json!({
        "tldrawFileFormatVersion": 1,
        "schema": schema(),
        "records": Value::Array(writer.records),
    });
    Some((to_vec(&file).ok()?, writer.notes))
}

/// The versions of the records as they are written here.
fn schema() -> Value {
    json!({ "schemaVersion": 2, "sequences": {
        "com.tldraw.store": 5,
        "com.tldraw.asset": 1,
        "com.tldraw.camera": 1,
        "com.tldraw.document": 2,
        "com.tldraw.instance": 26,
        "com.tldraw.instance_page_state": 5,
        "com.tldraw.page": 1,
        "com.tldraw.instance_presence": 6,
        "com.tldraw.pointer": 1,
        "com.tldraw.shape": 4,
        "com.tldraw.user": 1,
        "com.tldraw.asset.image": 6,
        "com.tldraw.asset.video": 5,
        "com.tldraw.asset.bookmark": 2,
        "com.tldraw.shape.group": 0,
        "com.tldraw.shape.text": 4,
        "com.tldraw.shape.bookmark": 4,
        "com.tldraw.shape.draw": 5,
        "com.tldraw.shape.geo": 14,
        "com.tldraw.shape.note": 15,
        "com.tldraw.shape.line": 5,
        "com.tldraw.shape.frame": 1,
        "com.tldraw.shape.arrow": 8,
        "com.tldraw.shape.highlight": 4,
        "com.tldraw.shape.embed": 4,
        "com.tldraw.shape.image": 7,
        "com.tldraw.shape.video": 6,
        "com.tldraw.binding.arrow": 1,
    } })
}

/// Sets a field, whether it is there or not.
fn put(value: &mut Value, key: &str, to: impl Into<Value>) {
    if let Some(all) = value.as_object_mut() {
        match all.iter_mut().find(|(name, _)| name == key) {
            Some((_, old)) => *old = to.into(),
            None => all.push((key.into(), to.into())),
        }
    }
}

/// How much of a shape shows, with what its line or fill lets through if it has only one of them.
fn shown(shape: &ShapeBody) -> f64 {
    let look = &shape.look;
    look.opacity
        * match (shape.stroked(), shape.filled()) {
            (true, false) => look.stroke_opacity / 100.0,
            (false, true) => look.fill_opacity / 100.0,
            _ => 1.0,
        }
}

/// Some of a colour over another.
fn mixed(rgb: u32, under: u32, share: f64) -> u32 {
    [16, 8, 0]
        .into_iter()
        .map(|by| {
            let [a, b] = [rgb, under].map(|c| f64::from(c >> by & 255));
            ((b + (a - b) * share).round() as u32) << by
        })
        .sum()
}

/// Lengths that must not be nothing.
fn some(v: f64) -> f64 {
    v.max(0.01)
}

const ALONG: [&str; 3] = ["start", "middle", "end"];

fn along(align: AlignX) -> &'static str {
    ALONG[align as usize]
}

fn down(align: AlignY) -> &'static str {
    ALONG[align as usize]
}

/// What a shape is called there, if it has it.
fn native(shape: &ShapeBody) -> Option<&'static str> {
    Some(match shape.entry.id {
        "rect" | "rounded" | "square" | "flow-process" | "flow-alternate" => "rectangle",
        "ellipse" | "circle" | "flow-connector" => "ellipse",
        "capsule" | "flow-terminator" => "oval",
        "rhombus" | "flow-decision" => "diamond",
        "triangle" => "triangle",
        "parallelogram" | "flow-data" => "rhombus",
        "trapezoid" => "trapezoid",
        "pentagon" => "pentagon",
        "hexagon" => "hexagon",
        "octagon" => "octagon",
        "star" if shape.values[0] == 5.0 => "star",
        "arrow-right" => "arrow-right",
        "arrow-left" => "arrow-left",
        "arrow-up" => "arrow-up",
        "arrow-down" => "arrow-down",
        "cloud" => "cloud",
        "heart" => "heart",
        _ => return None,
    })
}

struct Writer<'a> {
    options: Options,
    drawn: &'a Drawn,
    records: Vec<Value>,
    /// Pictures by the sum of their bytes, so each is there once.
    assets: HashMap<u64, String>,
    notes: Notes,
    /// Of the page at hand.
    ink: u32,
    fill: u32,
}

impl Writer<'_> {
    fn leaf(&mut self, leaf: &Leaf, i: usize) {
        (self.ink, self.fill) = (leaf.ink, leaf.fill);
        let page = format!("page:mugen-{i}");
        let mut meta = json!({});
        if self.options.keep {
            let page = json!({ "name": &*leaf.name, "paper": leaf.paper.store() });
            meta = json!({ round_trip_notes::KEY: { "page": page } });
        }
        self.records.push(json!({
            "meta": meta,
            "id": &*page,
            "name": &*leaf.name,
            "index": json_values::index(i),
            "typeName": "page",
        }));
        let mut top = 0;
        let mut shapes: Vec<Value> = Vec::new();
        if self.options.paper {
            if leaf.paper.model != Model::None {
                self.notes.add(tr!(
                    "infinity.excalidraw.write.the_lines_printed_on_a_page_were"
                ));
            }
            if let Some(sheet) = self.sheet(leaf) {
                shapes.push(settle(sheet, &page, top));
                top += 1;
            }
        }
        // The group an object is in, by the number of the group.
        let mut groups: HashMap<u64, String> = HashMap::new();
        let mut inside: HashMap<String, (Vec<Value>, Vec<[f64; 4]>)> = HashMap::new();
        let count = |group: Option<u64>| {
            let all = leaf.objects.iter();
            all.filter(|o| group.is_some() && o.group == group).count()
        };
        let mut stands: HashMap<u64, (String, bool)> = HashMap::new();
        for object in &leaf.objects {
            let mut made = self.object(object);
            let many = made.len();
            // Only a formula or its graph is always drawn, and the LaTeX is in the note.
            let drawn = self.drawn.contains_key(&object.id)
                && !matches!(object.body, Body::Math(_) | Body::Graph(_) | Body::Audio(_));
            let kept = self.options.keep && object.cuts.is_empty() && !drawn;
            for (k, shape) in made.iter_mut().enumerate() {
                put(shape, "isLocked", object.locked);
                if kept {
                    put(
                        shape,
                        HOLDER,
                        json!({ round_trip_notes::KEY: round_trip_notes::note(object, k, many, [0.0; 2]) }),
                    );
                    round_trip_notes::seal(shape, HOLDER, seen);
                }
            }
            if let Some(first) = made.first() {
                let id = json_values::words(first, "id").to_owned();
                let line = matches!(json_values::words(first, "type"), "arrow" | "line" | "draw");
                stands.insert(object.id, (id, line));
            }
            let bounds = object.frame.bounds(0.0);
            // The parts of one thing are a group of their own.
            let own = (many > 1).then(|| {
                let id = format!("shape:group-{}", fresh());
                let mut group = group(&id, bounds);
                put(&mut group, HOLDER, json!({ round_trip_notes::KEY: { "own": true } }));
                put(&mut group, "isLocked", object.locked);
                (id, group)
            });
            let outer = object.group.filter(|_| count(object.group) > 1);
            let holder = outer.map(|number| {
                let next = groups.len();
                groups
                    .entry(number)
                    .or_insert_with(|| format!("shape:group-{i}-{next}"))
                    .clone()
            });
            if let Some(id) = &holder
                && !inside.contains_key(id)
            {
                // Its place is known once everything in it is.
                shapes.push(settle(group(id, [0.0; 4]), &page, top));
                top += 1;
            }
            let mut give = |shape: Value| match &holder {
                Some(id) => {
                    let (all, boxes) = inside.entry(id.clone()).or_default();
                    boxes.push(bounds);
                    let at = all.len();
                    all.push(settle(shape, id, at));
                }
                None => {
                    shapes.push(settle(shape, &page, top));
                    top += 1;
                }
            };
            match own {
                Some((id, group)) => {
                    give(group);
                    let corner = [bounds[0], bounds[1]];
                    for (k, mut shape) in made.into_iter().enumerate() {
                        shift(&mut shape, corner);
                        shapes.push(settle(shape, &id, k));
                    }
                }
                None => made.into_iter().for_each(give),
            }
        }
        for (id, (mut all, boxes)) in inside {
            let bounds = boxes.into_iter().reduce(crate::object::frame::join);
            let [l, t, ..] = bounds.unwrap_or_default();
            if let Some(group) = shapes.iter_mut().find(|s| json_values::words(s, "id") == id) {
                put(group, "x", l);
                put(group, "y", t);
            }
            all.iter_mut().for_each(|shape| shift(shape, [l, t]));
            shapes.append(&mut all);
        }
        self.records.append(&mut shapes);
        self.bind(leaf, &stands);
    }

    /// The paper of a page that has edges or a colour of its own.
    fn sheet(&mut self, leaf: &Leaf) -> Option<Value> {
        // No use in a box that is no closer to the colour than the page there already is.
        let off = |rgb: u32| apart(rgb, leaf.fill);
        let plain = off(closest(leaf.fill, |ink| ink.line).0.line) > off(theme::PAGE) * 0.5;
        let bounds = match leaf.paper.sheet() {
            Some(sheet) => sheet,
            None if plain => return None,
            None => {
                let [l, t, r, b] = extent(&leaf.objects)?;
                [l - 200.0, t - 200.0, r + 200.0, b + 200.0]
            }
        };
        let look = ShapeLook {
            fill: Fill::Solid,
            color: Some(leaf.fill),
            stroke: false,
            ..ShapeLook::default()
        };
        let paper = ShapeBody::new(shape::entry("rect"), look);
        let mut sheet = self.geo(&paper, "rectangle", Frame::around(bounds));
        put(&mut sheet, "isLocked", true);
        if self.options.keep {
            put(&mut sheet, HOLDER, json!({ round_trip_notes::KEY: { "paper": true } }));
        }
        Some(sheet)
    }

    fn bind(&mut self, leaf: &Leaf, stands: &HashMap<u64, (String, bool)>) {
        for object in &leaf.objects {
            let (Body::Shape(body), Some(ends)) = (&object.body, shape::ends(object)) else {
                continue;
            };
            let Some((from, _)) = stands.get(&object.id) else {
                continue;
            };
            for (i, terminal) in ["start", "end"].into_iter().enumerate() {
                let Some(bind) = body.binds[i] else { continue };
                let target = leaf.objects.iter().find(|o| o.id == bind.object);
                let (Some((to, false)), Some(target)) = (stands.get(&bind.object), target) else {
                    self.notes.add(tr!(
                        "infinity.tldraw.write.a_line_let_go_of_something_tldraw"
                    ));
                    continue;
                };
                // Exactly where it ends, unless it only aims at the middle.
                let still = Frame {
                    flip: [false; 2],
                    ..target.frame
                };
                let at = still.to_local(ends[i]);
                let share = |k: usize| match bind.at {
                    Some(_) => 0.5 + at[k] / some(target.frame.size[k]),
                    None => 0.5,
                };
                self.records.push(json!({
                    "meta": {},
                    "id": format!("binding:mugen-{}", fresh()),
                    "type": "arrow",
                    "fromId": &**from,
                    "toId": &**to,
                    "props": {
                        "isPrecise": bind.at.is_some(),
                        "isExact": bind.at.is_some(),
                        "normalizedAnchor": { "x": share(0), "y": share(1) },
                        "snap": "none",
                        "terminal": terminal,
                    },
                    "typeName": "binding",
                }));
            }
        }
    }

    fn shapes(&mut self, object: &Object) -> Vec<Value> {
        if let Some((picture, bounds)) = self.drawn.get(&object.id) {
            self.notes.add(match &object.body {
                Body::Image(b) if b.picture.art.is_some() => {
                    tr!("infinity.excalidraw.write.vector_artwork_became_a_picture")
                }
                Body::Math(_) => tr!("infinity.excalidraw.write.a_formula_became_a_picture"),
                Body::Graph(_) => tr!("infinity.excalidraw.write.a_graph_became_a_picture"),
                Body::Audio(_) => tr!("export.layer.a_sound_became_a_still_picture"),
                _ => tr!("infinity.tldraw.write.something_with_effects_tldraw_does_not_have"),
            });
            let body = ImageBody {
                picture: picture.clone(),
                look: Default::default(),
            };
            return vec![self.image(&body, Frame::around(*bounds))];
        }
        if object.blend() != Blend::Normal {
            self.notes.add(tr!(
                "infinity.excalidraw.write.blending_with_what_lies_below_was_left"
            ));
        }
        if !object.cuts.is_empty() && !matches!(object.body, Body::Ink { .. }) {
            self.notes
                .add(tr!("infinity.excalidraw.write.rubbed_out_parts_show_again"));
        }
        match &object.body {
            Body::Ink { .. } => self.drawing(object),
            Body::Text(text) if text.lang.is_some() => {
                self.notes.add(tr!("infinity.code_became_text_in_one_colour"));
                let mut plain = text.clone();
                plain.lang = None;
                let ink = text.code_ink(Color::srgb(self.ink));
                plain.look.color = plain.look.color.or(ink);
                vec![self.text_box(&plain, object.frame)]
            }
            Body::Text(text) => vec![self.text_box(text, object.frame)],
            Body::Shape(shape) => self.shape(shape, object),
            Body::Image(image) => vec![self.image(image, object.frame)],
            Body::Data(data) => {
                self.notes.add(tr!(
                    "infinity.excalidraw.write.a_table_or_chart_became_shapes_and"
                ));
                let ink = Color::srgb(self.ink);
                let pieces = data.taken_apart(&object.frame, ink);
                pieces.iter().flat_map(|piece| self.object(piece)).collect()
            }
            // Always a picture, unless there is nothing to see.
            Body::Math(_) | Body::Graph(_) | Body::Audio(_) => Vec::new(),
        }
    }

    /// The shapes for an object with where it leads.
    fn object(&mut self, object: &Object) -> Vec<Value> {
        let mut all = self.shapes(object);
        let address = object.link.as_ref().and_then(Link::address);
        let mut kept = object.link.is_none();
        if let Some(address) = address {
            for props in all.iter_mut().filter_map(|shape| shape.get_mut("props")) {
                // Drawings and plain text cannot lead anywhere there.
                if props.get("url").is_some() {
                    put(props, "url", Value::from(address));
                    kept = true;
                }
            }
        }
        let drawn = self.drawn.contains_key(&object.id);
        let lost = |link: &Link| drawn || link.address().is_none();
        if !kept || object.word_links().iter().any(|(link, _)| lost(link)) {
            self.notes
                .add(tr!("infinity.excalidraw.a_link_was_left_out"));
        }
        all
    }

    fn named(&mut self, rgb: u32, of: fn(&Ink) -> u32) -> &'static str {
        let (ink, exact) = closest(rgb, of);
        if !exact {
            self.notes.add(tr!(
                "infinity.tldraw.write.colours_became_the_closest_ones_tldraw_has"
            ));
        }
        ink.name
    }

    fn font(&mut self, name: &str) -> &'static str {
        match object_builders::face(name) {
            Face::Hand => "draw",
            Face::Mono => "mono",
            Face::Serif => "serif",
            Face::Sans => "sans",
        }
    }

    fn dash(&mut self, look: &ShapeLook) -> &'static str {
        match look.dash {
            Dash::Solid => "solid",
            Dash::Dotted => "dotted",
            Dash::Dashed => "dashed",
            Dash::DashDot | Dash::Long | Dash::Custom => {
                self.notes
                    .add(tr!("infinity.tldraw.write.a_dashed_line_got_tldraw_s_own"));
                "dashed"
            }
        }
    }

    /// The colour and fill that together come closest to a shape's.
    fn dressed(&mut self, shape: &ShapeBody) -> (&'static str, &'static str) {
        let look = &shape.look;
        let line = look.stroke_color.unwrap_or(self.ink);
        if !shape.filled() {
            return (self.named(line, |ink| ink.line), "none");
        }
        // One opacity is for all of a shape, so a fill lighter than its line gets a lighter colour.
        let thin = look.fill_opacity < 100.0 && shape.stroked();
        let shown = |rgb: u32| {
            if thin {
                mixed(rgb, self.fill, look.fill_opacity / 100.0)
            } else {
                rgb
            }
        };
        let fill = shown(look.color.unwrap_or(self.ink));
        let (fill, tones): (u32, &[(&str, fn(&Ink) -> u32)]) = match look.fill {
            Fill::Pattern => (
                look.pattern_color.unwrap_or(self.ink),
                &[("pattern", |ink| ink.hatch)],
            ),
            Fill::Gradient => {
                self.notes.add(tr!(
                    "infinity.excalidraw.write.a_gradient_became_one_colour"
                ));
                let all: &[(&str, fn(&Ink) -> u32)] = &[
                    ("fill", |ink| ink.line),
                    ("lined-fill", |ink| ink.lined),
                    ("solid", |ink| ink.pale),
                ];
                (between(fill, look.color2.unwrap_or(self.ink)), all)
            }
            _ => (
                fill,
                &[
                    ("semi", |_| theme::SEMI),
                    ("fill", |ink| ink.line),
                    ("lined-fill", |ink| ink.lined),
                    ("solid", |ink| ink.pale),
                ],
            ),
        };
        let cost = |ink: &Ink, tone: u32| {
            let around = if shape.stroked() {
                apart(ink.line, line)
            } else {
                0.0
            };
            // There is more of the fill to see than of the line.
            apart(tone, fill) * 60.0 + around
        };
        let best = INKS
            .iter()
            .flat_map(|ink| tones.iter().map(move |(name, of)| (ink, *name, of(ink))))
            .min_by(|a, b| cost(a.0, a.2).total_cmp(&cost(b.0, b.2)));
        let Some((ink, name, tone)) = best else {
            return ("black", "none");
        };
        if cost(ink, tone) > 1e-6 {
            self.notes.add(tr!(
                "infinity.tldraw.write.colours_became_the_closest_ones_tldraw_has"
            ));
        }
        (ink.name, name)
    }

    fn shape(&mut self, shape: &ShapeBody, object: &Object) -> Vec<Value> {
        let frame = object.frame;
        if shape.look.shadow {
            self.notes.add(tr!(
                "infinity.excalidraw.write.shadows_and_outlines_were_left_out"
            ));
        }
        if shape.entry.has_ends() {
            let mut made = self.line(shape, object);
            let on = made.first().is_some_and(|first| json_values::words(first, "type") == "arrow");
            if !shape.words.is_empty() && (!on || shape.look.label_side != crate::object::shape::label::Side::On) {
                self.notes
                    .add(tr!("infinity.words_beside_a_line_became_a_text"));
                let ink = rgb(shape.text_ink(Color::srgb(self.ink)));
                let place = shape.text_frame(&frame);
                let look = &shape.look.text;
                made.extend(self.words(&shape.words, &shape.parts, look, place, ink));
            }
            return made;
        }
        if let Some(kind) = native(shape) {
            if shape.radius > 1.0 && !matches!(kind, "oval" | "ellipse") {
                self.notes
                    .add(tr!("infinity.tldraw.write.round_corners_became_sharp_ones"));
            }
            return vec![self.geo(shape, kind, frame)];
        }
        // Anything else is drawn line by line.
        let flat = shape.flat(frame.size, simple_strokes::detail(frame.size));
        let closed: Vec<_> = flat.runs.iter().filter(|run| run.closed).collect();
        let world =
            |points: &[P]| -> Vec<P> { points.iter().map(|p| frame.to_world(*p)).collect() };
        let (color, fill) = self.dressed(shape);
        let dash = if shape.stroked() {
            self.dash(&shape.look)
        } else {
            "none"
        };
        let mut made = Vec::new();
        let apart = closed.len() > 1 && shape.filled();
        let style = |fill, dash| Style {
            color,
            fill,
            dash,
            width: shape.look.width,
            opacity: shown(shape),
        };
        if apart {
            let points = world(&simple_strokes::joined(&closed));
            made.push(straight(&points, true, style(fill, "none")));
        }
        for run in &flat.runs {
            if !run.closed || !apart || shape.stroked() {
                let fill = if run.closed && !apart { fill } else { "none" };
                made.push(straight(&world(&run.points), run.closed, style(fill, dash)));
            }
        }
        if !shape.words.is_empty() {
            let ink = rgb(shape.text_ink(Color::srgb(self.ink)));
            let place = shape.text_frame(&frame);
            let look = &shape.look.text;
            made.extend(self.words(&shape.words, &shape.parts, look, place, ink));
        }
        made
    }

    /// The marks of a whole text, and a word about what gets lost.
    fn marks(&mut self, text: &str, parts: &Parts, look: &TextLook) -> [bool; 3] {
        let lost = |style: crate::object::text::parts::Style| {
            style.color.is_some() || style.back.is_some() || style.underline
        };
        if look.underline || parts.within(0, text.len()).any(|(.., style)| lost(style)) {
            self.notes.add(tr!(
                "infinity.tldraw.write.coloured_highlighted_and_underlined_words_became_plain"
            ));
        }
        [look.weight >= 600.0, look.italic, look.strike]
    }

    /// Words as tldraw has them. Lists and cases are written out, which moves the styled parts.
    fn rich(&mut self, text: &str, parts: &Parts, look: &TextLook) -> Value {
        let marks = self.marks(text, parts, look);
        let plain = object_builders::written(look, text, parts);
        if plain == text {
            words::write(text, parts, marks)
        } else {
            if parts.linked() {
                self.notes
                    .add(tr!("infinity.excalidraw.a_link_was_left_out"));
            }
            words::write(&plain, &Parts::default(), marks)
        }
    }

    fn geo(&mut self, shape: &ShapeBody, kind: &str, frame: Frame) -> Value {
        let look = &shape.look;
        let (color, fill) = self.dressed(shape);
        let dash = if shape.stroked() {
            self.dash(look)
        } else {
            "none"
        };
        let text = &look.text;
        // One scale is for both the line and the letters. Letters win, as they have to fit.
        let (size, scale) = if shape.words.is_empty() {
            (1, look.width / LINES[1])
        } else {
            (0..4)
                .map(|i| (i, text.size / LABELS[i]))
                .min_by(|a, b| {
                    let off = |(i, by): (usize, f64)| (LINES[i] * by / some(look.width)).ln().abs();
                    off(*a).total_cmp(&off(*b))
                })
                .unwrap_or((1, 1.0))
        };
        let ink = rgb(shape.text_ink(Color::srgb(self.ink)));
        let label = if shape.words.is_empty() {
            "black"
        } else {
            self.named(text.color.unwrap_or(ink), |ink| ink.line)
        };
        let [w, h] = frame.size.map(some);
        let mut element = self.element("geo", frame, shown(shape));
        put(
            &mut element,
            "props",
            json!({
                "geo": kind,
                "dash": dash,
                "url": "",
                "w": w,
                "h": h,
                "growY": 0,
                "scale": some(scale),
                "flipX": frame.flip[0],
                "flipY": frame.flip[1],
                "labelColor": label,
                "color": color,
                "fill": fill,
                "size": SIZES[size],
                "font": self.font(&text.font),
                "align": along(text.align),
                "verticalAlign": down(text.down),
                "richText": self.rich(&shape.words, &shape.parts, text),
            }),
        );
        element
    }

    fn text_box(&mut self, body: &TextBody, frame: Frame) -> Value {
        let look = &body.look;
        if look.shadow && !look.fill || look.outline > 0.0 {
            self.notes.add(tr!(
                "infinity.excalidraw.write.shadows_and_outlines_were_left_out"
            ));
        }
        let [w, h] = frame.size;
        if !look.fill && look.border <= 0.0 {
            let words = self.words(&body.words, &body.parts, look, frame, self.ink);
            return words.unwrap_or_else(|| self.element("text", frame, look.opacity));
        }
        let fill = look.fill_color.unwrap_or(self.ink);
        if look.border <= 0.0 && h >= w - 1.0 && look.fill_opacity >= 100.0 {
            let scale = some(w / NOTE);
            let fitted = look.rows(&body.words, &body.parts, frame.size);
            let size = fitted.first().map_or(look.size, |row| row.size);
            let mut note = self.element("note", frame, look.opacity);
            put(
                &mut note,
                "props",
                json!({
                    "color": self.named(fill, |ink| ink.note),
                    "labelColor": self.named(look.color.unwrap_or(self.ink), |ink| ink.line),
                    "size": "m",
                    "font": self.font(&look.font),
                    "fontSizeAdjustment": some(size / scale / LABELS[1]),
                    "align": along(look.align),
                    "verticalAlign": down(look.down),
                    "growY": (h / scale - NOTE).max(0.0),
                    "url": "",
                    "richText": self.rich(&body.words, &body.parts, look),
                    "scale": scale,
                    "textLastEditedBy": null,
                }),
            );
            return note;
        }
        // A box with words in it.
        let shape = ShapeLook {
            fill: if look.fill { Fill::Solid } else { Fill::None },
            color: Some(fill),
            fill_opacity: look.fill_opacity,
            stroke: look.border > 0.0,
            stroke_color: look.border_color,
            width: if look.border > 0.0 { look.border } else { 2.0 },
            opacity: look.opacity,
            text: TextLook {
                color: Some(look.color.unwrap_or(self.ink)),
                ..look.clone()
            },
            ..ShapeLook::default()
        };
        let mut shape = ShapeBody::new(shape::entry("rect"), shape);
        (shape.words, shape.parts) = (body.words.clone(), body.parts.clone());
        self.geo(&shape, "rectangle", frame)
    }

    /// Words by themselves, where they are in the box they are in.
    fn words(
        &mut self,
        text: &str,
        parts: &Parts,
        look: &TextLook,
        frame: Frame,
        ink: u32,
    ) -> Option<Value> {
        let rows = look.rows(text, parts, frame.size);
        let first = rows.first()?;
        let free = look.sizing == Sizing::Auto;
        let pad = first.left;
        let room = some(frame.size[0] - 2.0 * pad);
        let wide = if free {
            look.measure(text, parts, None)[0]
        } else {
            room
        };
        let left = pad + (room - wide) * [0.0, 0.5, 1.0][look.align as usize];
        // Its lines are as far apart as they always are, so the middle of them all stays.
        let tall = rows.len() as f64 * first.size * LINE_GAP;
        let ours = rows.len() as f64 * first.size * look.line_gap / 100.0;
        let top = first.top + (ours - tall) * [0.0, 0.5, 1.0][look.down as usize];
        let still = Frame {
            flip: [false; 2],
            ..frame
        };
        let middle = [
            left + wide / 2.0 - frame.size[0] / 2.0,
            top + tall / 2.0 - frame.size[1] / 2.0,
        ];
        let place = Frame {
            center: still.to_world(middle),
            size: [wide, tall],
            ..still
        };
        let mut element = self.element("text", place, look.opacity);
        put(
            &mut element,
            "props",
            json!({
                "color": self.named(look.color.unwrap_or(ink), |ink| ink.line),
                "size": "m",
                "font": self.font(&look.font),
                "textAlign": along(look.align),
                "w": some(wide),
                "richText": self.rich(text, parts, look),
                "scale": some(first.size / TEXTS[1]),
                "autoSize": free,
            }),
        );
        Some(element)
    }

    fn drawing(&mut self, object: &Object) -> Vec<Value> {
        let Some(stroke) = object.stroke() else {
            return Vec::new();
        };
        if simple_strokes::is_fancy(object) {
            self.notes.add(tr!(
                "infinity.excalidraw.write.soft_grainy_and_dabbed_ink_became_plain"
            ));
        }
        let color = self.named(stroke.look.color.unwrap_or(self.ink), |ink| ink.line);
        let mut made = Vec::new();
        for ribbon in simple_strokes::ribbons(object) {
            let widest = ribbon.iter().map(|p| p[2]).fold(0.0, f64::max).max(0.01);
            let even = ribbon.iter().all(|p| p[2] > widest * 0.95);
            // A pen's line is never thinner than this at its widest.
            let size = widest / pressed(1.0);
            let pen = !even && size > 1.05;
            let width = if pen {
                (size - 1.0) / 1.2
            } else {
                widest * 2.0
            };
            let dots: Vec<path::Dot> = ribbon
                .iter()
                .map(|p| {
                    let pressure = if pen { pressure(p[2] / size) } else { 0.5 };
                    [p[0], p[1], pressure]
                })
                .collect();
            let style = Style {
                color,
                fill: "none",
                dash: if pen { "draw" } else { "solid" },
                width,
                opacity: stroke.look.opacity,
            };
            made.push(drawn(&[&dots], "free", false, pen, style));
        }
        made
    }

    fn line(&mut self, shape: &ShapeBody, object: &Object) -> Vec<Value> {
        let look = &shape.look;
        let (points, smooth) = simple_strokes::way(shape, object);
        let heads = shape.heads();
        let elbow = matches!(shape.entry.form, Form::Line(Route::Elbow, _));
        let bound = shape.binds.iter().any(Option::is_some);
        let bare = heads.iter().all(|head| *head == Head::None);
        let [a, .., b] = points[..] else {
            return Vec::new();
        };
        // How far its middle is off to the side, if it swings to one side only.
        let chord = object_builders::apart(a, b).max(1e-9);
        let off = |p: P| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / chord;
        let sides: Vec<f64> = points.iter().map(|p| off(*p)).collect();
        let most = sides
            .iter()
            .copied()
            .fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a });
        let one = sides.iter().all(|v| v * most >= -0.01 * most * most);
        let arc = points.len() > 2 && smooth && one;
        if elbow || points.len() == 2 || bound || arc && !bare {
            if points.len() > 2 && !elbow && !arc {
                self.notes
                    .add(tr!("infinity.tldraw.write.a_bent_arrow_became_a_round_one"));
            }
            return vec![self.arrow(shape, [a, b], if elbow { 0.0 } else { most }, elbow)];
        }
        let color = self.named(look.stroke_color.unwrap_or(self.ink), |ink| ink.line);
        let bounds = around(points.iter().copied()).unwrap_or_default();
        let mut line = self.element("line", Frame::around(bounds), shown(shape));
        let mut dict = json!({});
        for (i, p) in points.iter().enumerate() {
            let index = json_values::index(i);
            let point = json!({
                "id": &*index,
                "index": &*index,
                "x": p[0] - bounds[0],
                "y": p[1] - bounds[1],
            });
            put(&mut dict, &index, point);
        }
        put(
            &mut line,
            "props",
            json!({
                "color": color,
                "dash": self.dash(look),
                "size": "m",
                "spline": if smooth { "cubic" } else { "line" },
                "points": dict,
                "scale": some(look.width / LINES[1]),
            }),
        );
        let mut made = vec![line];
        // Lines have no heads there, so they are drawn at its ends.
        let flat = shape.flat(object.frame.size, 1.0);
        for head in &flat.heads {
            let points: Vec<P> = head
                .points
                .iter()
                .map(|p| object.frame.to_world(*p))
                .collect();
            let style = Style {
                color,
                fill: if head.filled { "fill" } else { "none" },
                dash: "solid",
                width: look.width,
                opacity: shown(shape),
            };
            made.push(straight(&points, head.closed, style));
        }
        made
    }

    fn arrow(&mut self, shape: &ShapeBody, [a, b]: [P; 2], bend: f64, elbow: bool) -> Value {
        let look = &shape.look;
        let bounds = around([a, b]).unwrap_or_default();
        let mut arrow = self.element("arrow", Frame::around(bounds), shown(shape));
        let on = !shape.words.is_empty() && look.label_side == crate::object::shape::label::Side::On;
        let (label, font, ink) = if on {
            (
                self.rich(&shape.words, &shape.parts, &look.text),
                self.font(&look.text.font),
                self.named(rgb(shape.text_ink(Color::srgb(self.ink))), |ink| ink.line),
            )
        } else {
            (words::write("", &Parts::default(), [false; 3]), "sans", "black")
        };
        let heads = shape.heads().map(|head| self.head(head));
        put(
            &mut arrow,
            "props",
            json!({
                "kind": if elbow { "elbow" } else { "arc" },
                "labelColor": ink,
                "color": self.named(look.stroke_color.unwrap_or(self.ink), |ink| ink.line),
                "fill": "none",
                "dash": self.dash(look),
                "size": "m",
                "arrowheadStart": heads[0],
                "arrowheadEnd": heads[1],
                "font": font,
                "start": { "x": a[0] - bounds[0], "y": a[1] - bounds[1] },
                "end": { "x": b[0] - bounds[0], "y": b[1] - bounds[1] },
                "bend": bend,
                "richText": label,
                "labelPosition": if on { (look.label_at / 100.0).clamp(0.0, 1.0) } else { 0.5 },
                "scale": some(look.width / LINES[1]),
                "elbowMidPoint": (look.bend / 100.0).clamp(0.0, 1.0),
            }),
        );
        arrow
    }

    fn head(&mut self, head: Head) -> &'static str {
        match head {
            Head::Auto | Head::None => "none",
            Head::Arrow => "arrow",
            Head::Triangle => "triangle",
            Head::Circle => "dot",
            Head::Square => "square",
            Head::Diamond => "diamond",
            Head::Bar => "bar",
            _ => {
                self.notes.add(tr!(
                    "infinity.tldraw.write.an_arrowhead_became_the_closest_one_tldraw"
                ));
                match head {
                    Head::TriangleOpen | Head::Barbed => "triangle",
                    Head::CircleOpen => "dot",
                    Head::SquareOpen => "square",
                    Head::DiamondOpen => "diamond",
                    Head::Many | Head::OneMany => "inverted",
                    _ => "arrow",
                }
            }
        }
    }

    fn image(&mut self, body: &ImageBody, frame: Frame) -> Value {
        let look = &body.look;
        let toned = [look.brightness, look.contrast, look.saturation, look.warmth];
        if toned.iter().any(|v| *v != 0.0) || look.invert {
            self.notes.add(tr!(
                "infinity.excalidraw.write.a_picture_lost_its_adjustments"
            ));
        }
        let [w, h] = frame.size;
        let round = (w - h).abs() < 1.0 && look.radius >= w / 2.0 - 1.0 && w > 2.0;
        if look.border > 0.0 || look.shadow || look.radius > 0.0 && !round {
            self.notes.add(tr!(
                "infinity.tldraw.write.a_picture_lost_its_border_shadow_or"
            ));
        }
        let bytes = &body.picture.bytes;
        let sum = crate::file::sum(bytes);
        let records = &mut self.records;
        let asset = self.assets.entry(sum).or_insert_with(|| {
            let id = format!("asset:mugen-{sum:016x}");
            let mime = json_values::mime(bytes);
            let url = rune_base64::STANDARD.encode(bytes);
            let [w, h] = body.picture.size;
            records.push(json!({
                "id": &*id,
                "type": "image",
                "typeName": "asset",
                "props": {
                    "name": "picture",
                    "src": format!("data:{mime};base64,{url}"),
                    "w": w,
                    "h": h,
                    "fileSize": bytes.len(),
                    "mimeType": mime,
                    "isAnimated": false,
                },
                "meta": {},
            }));
            id
        });
        let asset = asset.clone();
        let mut cut = look.crop().map(|v| v / 100.0);
        for i in 0..2 {
            if frame.flip[i] {
                cut.swap(i, i + 2);
            }
        }
        let crop = if round || cut.iter().any(|v| *v > 0.0) {
            let mut crop = json!({
                "topLeft": { "x": cut[0], "y": cut[1] },
                "bottomRight": { "x": 1.0 - cut[2], "y": 1.0 - cut[3] },
            });
            if round {
                put(&mut crop, "isCircle", true);
            }
            crop
        } else {
            Value::Null
        };
        let mut element = self.element("image", frame, look.opacity);
        put(
            &mut element,
            "props",
            json!({
                "w": some(w),
                "h": some(h),
                "playing": true,
                "url": "",
                "assetId": asset,
                "crop": crop,
                "flipX": frame.flip[0],
                "flipY": frame.flip[1],
                "altText": "",
            }),
        );
        element
    }

    fn element(&self, kind: &str, frame: Frame, opacity: f64) -> Value {
        element(kind, frame, opacity)
    }
}

/// How something drawn point by point looks.
#[derive(Clone, Copy)]
struct Style {
    color: &'static str,
    fill: &'static str,
    dash: &'static str,
    width: f64,
    opacity: f64,
}

/// What every shape has, with its corner where the frame's is once it is turned.
fn element(kind: &str, frame: Frame, opacity: f64) -> Value {
    let still = Frame {
        flip: [false; 2],
        ..frame
    };
    let [x, y] = still.to_world(frame.size.map(|v| -v / 2.0));
    json!({
        "x": x,
        "y": y,
        "rotation": frame.angle,
        "isLocked": false,
        "opacity": (opacity / 100.0).clamp(0.0, 1.0),
        "meta": {},
        "id": format!("shape:mugen-{}", fresh()),
        "type": kind,
        "props": {},
        "parentId": "",
        "index": "a0",
        "typeName": "shape",
    })
}

fn group(id: &str, bounds: [f64; 4]) -> Value {
    let mut group = element("group", Frame::around(bounds), 100.0);
    put(&mut group, "id", id);
    group
}

/// Puts a shape in its page or group, `at` places from the bottom.
fn settle(mut shape: Value, parent: &str, at: usize) -> Value {
    put(&mut shape, "parentId", parent);
    // Some versions want the first key to be past the very lowest.
    put(&mut shape, "index", json_values::index(at + 1));
    shape
}

/// Counts a shape's place from the corner of its group.
fn shift(shape: &mut Value, [x, y]: P) {
    for (key, by) in [("x", x), ("y", y)] {
        let at = json_values::num(shape, key, 0.0);
        put(shape, key, at - by);
    }
}

/// Straight lines through points in the world.
fn straight(points: &[P], closed: bool, style: Style) -> Value {
    let mut points = simple_strokes::thinned(points, 0.02);
    if closed {
        points.extend(points.first().copied());
    }
    let dots: Vec<path::Dot> = points.iter().map(|p| [p[0], p[1], 0.5]).collect();
    let pairs: Vec<&[path::Dot]> = dots.windows(2).collect();
    drawn(&pairs, "straight", closed, false, style)
}

fn drawn(segments: &[&[path::Dot]], kind: &str, closed: bool, pen: bool, style: Style) -> Value {
    let all = segments.iter().copied().flatten().map(|d| [d[0], d[1]]);
    let [l, t, r, b] = around(all).unwrap_or_default();
    let mut shape = element("draw", Frame::around([l, t, r, b]), style.opacity);
    let segments: Vec<Value> = segments
        .iter()
        .map(|dots| {
            let dots: Vec<path::Dot> = dots.iter().map(|[x, y, z]| [x - l, y - t, *z]).collect();
            json!({ "type": kind, "path": path::write(&dots), "dim": 3 })
        })
        .collect();
    put(
        &mut shape,
        "props",
        json!({
            "color": style.color,
            "fill": style.fill,
            "dash": style.dash,
            "size": "m",
            "segments": segments,
            "isComplete": true,
            "isClosed": closed,
            "isPen": pen,
            "scale": some(style.width / LINES[1]),
            "scaleX": 1,
            "scaleY": 1,
        }),
    );
    shape
}

/// The pressure that gives a pen's line some share of its size.
fn pressure(share: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if pressed(middle) < share {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}
