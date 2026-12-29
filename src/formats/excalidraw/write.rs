//! Pages as an Excalidraw canvas. Clean lines without hand-drawn wobble, and only fields that
//! Excalidraw itself writes, besides our note in the place it keeps for others.

use super::{HOLDER, seen, squeeze, swell};
use crate::file::Stored;
use crate::formats::json_values::P;
use crate::formats::object_builders::{self, Face};
use crate::formats::{
    Drawn, Leaf, Notes, Options, color, json_values, round_trip_notes, simple_strokes,
};
use crate::object::blend::Blend;
use crate::object::data::rgb;
use crate::object::frame::{Frame, around};
use crate::object::image::ImageBody;
use crate::object::link::Link;
use crate::object::shape::{Dash, Fill, Form, Head, Pattern, Route, ShapeBody};
use crate::object::text::{Look as TextLook, Sizing, TextBody, parts::Parts};
use crate::object::{Body, Object, extent, fresh};
use crate::pages::paper::Model;
use rune::Color;
use rune::rune_json::{Value, json, to_vec};
use std::collections::HashMap;
use std::sync::Arc;

/// Room between pages that lie side by side, and around the things on an endless one.
const BETWEEN: f64 = 160.0;
const AROUND: f64 = 40.0;

/// All of `leaves` in one file: a single endless page as the canvas itself, others in a frame
/// each, side by side.
pub fn write(leaves: &[Leaf], options: Options, drawn: &Drawn) -> Option<(Vec<u8>, Notes)> {
    let mut writer = Writer {
        options,
        drawn,
        elements: Vec::new(),
        files: Vec::new(),
        notes: Notes::default(),
        ink: 0,
        back: 0,
        shift: [0.0; 2],
        frame: Value::Null,
    };
    let back = match leaves.first() {
        Some(leaf) if options.paper => leaf.fill,
        _ => 0xff_ffff,
    };
    let bare = match leaves {
        [leaf] if leaf.paper.sheet().is_none() => Some(leaf),
        _ => None,
    };
    let mut x = 0.0;
    for (i, leaf) in leaves.iter().enumerate() {
        (writer.ink, writer.back) = (leaf.ink, leaf.fill);
        if bare.is_some() {
            writer.leaf(leaf);
            break;
        }
        let [l, t, r, b] = leaf.paper.sheet().unwrap_or_else(|| {
            let [l, t, r, b] = extent(&leaf.objects).unwrap_or([0.0, 0.0, 800.0, 600.0]);
            [l - AROUND, t - AROUND, r + AROUND, b + AROUND]
        });
        writer.shift = [x - l, -t];
        writer.frame = format!("page-{i}").into();
        let size = [r - l, b - t];
        if options.paper && leaf.fill != back {
            let mut sheet = writer.element("rectangle", Frame::around([l, t, r, b]), 100.0);
            put(&mut sheet, "backgroundColor", color::write(leaf.fill, 1.0));
            put(&mut sheet, "strokeColor", "transparent");
            put(&mut sheet, "locked", true);
            if options.keep {
                put(&mut sheet, HOLDER, json!({ round_trip_notes::KEY: { "paper": true } }));
            }
            writer.elements.push(sheet);
        }
        writer.leaf(leaf);
        let mut frame = writer.element("frame", Frame::around([l, t, r, b]), 100.0);
        put(&mut frame, "id", writer.frame.clone());
        put(&mut frame, "frameId", Value::Null);
        put(&mut frame, "name", &*leaf.name);
        put(&mut frame, "strokeColor", "#bbbbbb");
        if options.keep {
            let at = [l, t].store();
            let page = json!({ "name": &*leaf.name, "paper": leaf.paper.store(), "at": at });
            put(&mut frame, HOLDER, json!({ round_trip_notes::KEY: { "page": page } }));
        }
        writer.elements.push(frame);
        x += size[0] + BETWEEN;
    }
    for (i, element) in writer.elements.iter_mut().enumerate() {
        put(element, "index", json_values::index(i));
    }
    let grid = bare
        .filter(|leaf| options.paper && leaf.paper.model == Model::Grid)
        .map(|leaf| leaf.paper.cell[0]);
    let mut root = json!({
        "type": "excalidraw",
        "version": 2,
        "source": "https://excalidraw.com",
        "elements": Value::Array(writer.elements),
        "appState": {
            "viewBackgroundColor": color::write(back, 1.0),
            "gridSize": grid.map_or(20.0, |cell| cell.round().clamp(1.0, 100.0)),
            "gridStep": 5,
            "gridModeEnabled": grid.is_some(),
        },
        "files": Value::Object(writer.files),
    });
    if let Some(leaf) = bare.filter(|_| options.keep) {
        let page = json!({ "name": &*leaf.name, "paper": leaf.paper.store() });
        put(&mut root, round_trip_notes::KEY, page);
    }
    Some((to_vec(&root).ok()?, writer.notes))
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

/// To a ten thousandth of a point, which no one can see.
fn short(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

/// The kinds that are one element there, which can hold words.
fn native(shape: &ShapeBody, size: [f64; 2]) -> Option<&'static str> {
    // Rounder corners than these are not to be had.
    let radius = shape.radius <= size[0].min(size[1]) * 0.25 + 0.01;
    match shape.entry.id {
        "rect" | "rounded" | "square" | "flow-process" | "flow-alternate" if radius => {
            Some("rectangle")
        }
        "rhombus" | "flow-decision" if shape.radius <= 0.0 => Some("diamond"),
        "ellipse" | "circle" | "flow-connector" => Some("ellipse"),
        _ => None,
    }
}

struct Writer<'a> {
    options: Options,
    drawn: &'a Drawn,
    elements: Vec<Value>,
    files: Vec<(String, Value)>,
    notes: Notes,
    /// Of the page at hand.
    ink: u32,
    back: u32,
    shift: P,
    frame: Value,
}

impl Writer<'_> {
    fn leaf(&mut self, leaf: &Leaf) {
        if self.options.paper && !matches!(leaf.paper.model, Model::None | Model::Grid) {
            self.notes.add(tr!(
                "infinity.excalidraw.write.the_lines_printed_on_a_page_were"
            ));
        }
        // Which element stands for an object that lines are attached to.
        let mut stands: HashMap<u64, usize> = HashMap::new();
        let mut attached: Vec<(usize, &Arc<Object>)> = Vec::new();
        for object in &leaf.objects {
            let mut made = self.object(object);
            let (own, count) = (format!("own-{}", object.id), made.len());
            // A shape and the words in it belong together already.
            let labels = made
                .iter()
                .filter(|e| !json_values::words(e, "containerId").is_empty())
                .count();
            let mut groups = Vec::new();
            if count - labels > 1 {
                groups.push(own);
            }
            groups.extend(object.group.map(|group| format!("group-{group}")));
            // What was drawn or rubbed out is no longer the object it was. Only a formula or its
            // graph is always drawn, and the LaTeX is in the note.
            let drawn = self.drawn.contains_key(&object.id)
                && !matches!(object.body, Body::Math(_) | Body::Graph(_) | Body::Audio(_));
            for (i, element) in made.iter_mut().enumerate() {
                put(element, "groupIds", groups.clone());
                put(element, "locked", object.locked);
                if self.options.keep && object.cuts.is_empty() && !drawn {
                    let note = round_trip_notes::note(object, i, count, self.shift);
                    put(element, HOLDER, json!({ round_trip_notes::KEY: note }));
                    round_trip_notes::seal(element, HOLDER, seen);
                }
            }
            if let Some(first) = made.first() {
                match json_values::words(first, "type") {
                    "arrow" => attached.push((self.elements.len(), object)),
                    "rectangle" | "diamond" | "ellipse" | "text" | "image" => {
                        stands.insert(object.id, self.elements.len());
                    }
                    _ => {}
                }
            }
            self.elements.append(&mut made);
        }
        for (at, object) in attached {
            self.bind(at, object, &stands, &leaf.objects);
        }
    }

    fn bind(
        &mut self,
        at: usize,
        object: &Object,
        stands: &HashMap<u64, usize>,
        all: &[Arc<Object>],
    ) {
        let (Body::Shape(shape), Some(ends)) = (&object.body, crate::object::shape::ends(object))
        else {
            return;
        };
        for (i, key) in ["startBinding", "endBinding"].into_iter().enumerate() {
            let Some(bind) = shape.binds[i] else { continue };
            let target = all.iter().find(|o| o.id == bind.object);
            let (Some(&stand), Some(target)) = (stands.get(&bind.object), target) else {
                self.notes.add(tr!(
                    "infinity.excalidraw.write.a_line_let_go_of_something_excalidraw"
                ));
                continue;
            };
            let share = match bind.at {
                Some(at) => at,
                None => [0.0; 2],
            };
            let end = target.frame.to_local(ends[i]);
            let inside = bind.at.is_some()
                && (0..2).all(|k| end[k].abs() < target.frame.size[k] / 2.0 - 1.0);
            // It takes the very middle for a side it may pick itself.
            let fixed = share.map(|v| {
                let v = v + 0.5;
                if (v - 0.5).abs() < 1e-4 {
                    0.5001
                } else {
                    short(v)
                }
            });
            let id = self.elements[stand].get("id").cloned().unwrap_or_default();
            let binding = json!({
                "elementId": id,
                "mode": if inside { "inside" } else { "orbit" },
                "fixedPoint": fixed.store(),
                "focus": 0,
                "gap": shape.look.gap,
            });
            put(&mut self.elements[at], key, binding);
            let arrow = self.elements[at].get("id").cloned().unwrap_or_default();
            add_bound(&mut self.elements[stand], "arrow", arrow);
        }
    }

    /// What every element has.
    fn element(&mut self, kind: &str, frame: Frame, opacity: f64) -> Value {
        let id = fresh();
        let [w, h] = frame.size;
        let at = [0, 1].map(|i| frame.center[i] - frame.size[i] / 2.0 + self.shift[i]);
        json!({
            "id": format!("mugen-{id}"),
            "type": kind,
            "x": short(at[0]),
            "y": short(at[1]),
            "width": short(w),
            "height": short(h),
            "angle": frame.angle.rem_euclid(std::f64::consts::TAU),
            "strokeColor": "#1e1e1e",
            "backgroundColor": "transparent",
            "fillStyle": "solid",
            "strokeWidth": 1,
            "strokeStyle": "solid",
            "roughness": 0,
            "opacity": opacity.round().clamp(0.0, 100.0),
            "groupIds": [],
            "frameId": self.frame.clone(),
            "index": "a0",
            "roundness": null,
            "seed": id % 2_147_483_647,
            "version": 1,
            "versionNonce": 1,
            "isDeleted": false,
            "boundElements": null,
            "updated": 1,
            "link": null,
            "locked": false,
        })
    }

    fn elements(&mut self, object: &Object) -> Vec<Value> {
        if let Some((picture, bounds)) = self.drawn.get(&object.id) {
            self.notes.add(match &object.body {
                Body::Image(b) if b.picture.art.is_some() => {
                    tr!("infinity.excalidraw.write.vector_artwork_became_a_picture")
                }
                Body::Math(_) => tr!("infinity.excalidraw.write.a_formula_became_a_picture"),
                Body::Graph(_) => tr!("infinity.excalidraw.write.a_graph_became_a_picture"),
                Body::Audio(_) => tr!("export.layer.a_sound_became_a_still_picture"),
                _ => {
                    tr!("infinity.excalidraw.write.something_with_effects_excalidraw_does_not_have")
                }
            });
            let body = ImageBody {
                picture: picture.clone(),
                look: Default::default(),
            };
            return self.image(&body, Frame::around(*bounds));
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
            Body::Ink { .. } => self.ink(object),
            Body::Text(text) if text.lang.is_some() => {
                self.notes.add(tr!("infinity.code_became_text_in_one_colour"));
                let mut plain = text.clone();
                plain.lang = None;
                let ink = text.code_ink(Color::srgb(self.ink));
                plain.look.color = plain.look.color.or(ink);
                self.text_box(&plain, object.frame)
            }
            Body::Text(text) => self.text_box(text, object.frame),
            Body::Shape(shape) => self.shape(shape, object),
            Body::Image(image) => self.image(image, object.frame),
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

    /// The elements for an object with where it leads.
    fn object(&mut self, object: &Object) -> Vec<Value> {
        let mut all = self.elements(object);
        // Words have no links of their own there, so the first of them goes for all.
        let mut words = object.word_links().into_iter().map(|(link, _)| link);
        let first = words.next();
        let whole = object.link.clone();
        let lost = words.next().is_some() || whole.is_some() && first.is_some();
        let link = whole.or(first);
        let address = link.as_ref().and_then(Link::address);
        if lost || link.is_some() && address.is_none() {
            self.notes
                .add(tr!("infinity.excalidraw.a_link_was_left_out"));
        }
        if let Some(address) = address {
            for element in &mut all {
                put(element, "link", Value::from(address));
            }
        }
        all
    }

    fn ink(&mut self, object: &Object) -> Vec<Value> {
        let Some(stroke) = object.stroke() else {
            return Vec::new();
        };
        let look = &stroke.look;
        if simple_strokes::is_fancy(object) {
            self.notes.add(tr!(
                "infinity.excalidraw.write.soft_grainy_and_dabbed_ink_became_plain"
            ));
        }
        let tint = color::write(look.color.unwrap_or(self.ink), 1.0);
        let mut made = Vec::new();
        for ribbon in simple_strokes::ribbons(object) {
            let Some(bounds) = around(ribbon.iter().map(|p| [p[0], p[1]])) else {
                continue;
            };
            // Excalidraw makes ink three times as wide at full pressure as at none.
            let widest = ribbon.iter().map(|p| p[2]).fold(0.0, f64::max).max(0.01);
            let even = ribbon.iter().all(|p| p[2] > widest * 0.98);
            let width = widest / swell(if even { 0.5 } else { 1.0 });
            let mut element = self.element("freedraw", Frame::around(bounds), look.opacity);
            let [x, y, _] = ribbon[0];
            put(&mut element, "x", short(x + self.shift[0]));
            put(&mut element, "y", short(y + self.shift[1]));
            put(&mut element, "strokeColor", &*tint);
            put(&mut element, "strokeWidth", width);
            let points = ribbon.iter().map(|p| [short(p[0] - x), short(p[1] - y)]);
            put(&mut element, "points", points.collect::<Vec<_>>().store());
            let pressures = ribbon.iter().map(|p| {
                let share = squeeze(p[2] / width);
                if even {
                    0.5
                } else {
                    (share * 1e3).round() / 1e3
                }
            });
            put(
                &mut element,
                "pressures",
                pressures.collect::<Vec<f64>>().store(),
            );
            put(&mut element, "simulatePressure", false);
            let options = json!({ "variability": "variable", "streamline": 0.5 });
            put(&mut element, "strokeOptions", options);
            made.push(element);
        }
        made
    }

    /// The box of a text if it has one, and its words.
    fn text_box(&mut self, text: &TextBody, frame: Frame) -> Vec<Value> {
        let look = &text.look;
        if look.shadow || look.outline > 0.0 {
            self.notes.add(tr!(
                "infinity.excalidraw.write.shadows_and_outlines_were_left_out"
            ));
        }
        let mut made = Vec::new();
        if look.fill || look.border > 0.0 {
            let mut element = self.element("rectangle", frame, look.opacity);
            if look.fill {
                let fill = look.fill_color.unwrap_or(self.ink);
                let fill = color::write(fill, look.fill_opacity / 100.0);
                put(&mut element, "backgroundColor", fill);
            }
            if look.border > 0.0 {
                let line = look.border_color.unwrap_or(self.ink);
                put(&mut element, "strokeColor", color::write(line, 1.0));
                put(&mut element, "strokeWidth", look.border);
            } else {
                put(&mut element, "strokeColor", "transparent");
            }
            round(&mut element, look.radius);
            made.push(element);
        }
        let words = self.words(&text.words, &text.parts, look, frame, self.ink);
        self.held(&mut made, words);
        made
    }

    /// Puts words in the element before them, if there is one.
    fn held(&mut self, made: &mut Vec<Value>, words: Option<Value>) {
        let Some(mut words) = words else { return };
        if let Some(holder) = made.last_mut() {
            put(
                &mut words,
                "containerId",
                holder.get("id").cloned().unwrap_or_default(),
            );
            let id = words.get("id").cloned().unwrap_or_default();
            add_bound(holder, "text", id);
        }
        made.push(words);
    }

    fn words(
        &mut self,
        words: &str,
        parts: &Parts,
        look: &TextLook,
        frame: Frame,
        ink: u32,
    ) -> Option<Value> {
        let rows = look.rows(words, parts, frame.size);
        let first = rows.first().filter(|_| !words.trim().is_empty())?;
        if look.weight >= 600.0
            || look.italic
            || look.underline
            || look.strike
            || parts.within(0, words.len()).next().is_some()
        {
            self.notes.add(tr!(
                "infinity.excalidraw.write.bold_italic_underlined_and_coloured_words_became"
            ));
        }
        let size = first.size;
        let gap = look.line_gap / 100.0;
        let pad = first.left;
        let room = (frame.size[0] - 2.0 * pad).max(1.0);
        let free = look.sizing == Sizing::Auto;
        let wide = if free {
            look.measure(words, parts, None)[0]
        } else {
            room
        };
        let left = pad + (room - wide) * [0.0, 0.5, 1.0][look.align as usize];
        let tall = rows.len() as f64 * size * gap;
        // The box of the words turns about its own middle, not about the frame's.
        let still = Frame {
            flip: [false; 2],
            ..frame
        };
        let middle = [
            left + wide / 2.0 - frame.size[0] / 2.0,
            first.top + tall / 2.0 - frame.size[1] / 2.0,
        ];
        let place = Frame {
            center: still.to_world(middle),
            size: [wide, tall],
            ..still
        };
        let mut element = self.element("text", place, look.opacity);
        let tint = color::write(look.color.unwrap_or(ink), 1.0);
        put(&mut element, "strokeColor", tint);
        let shown = object_builders::broken(look, words, parts, frame.size);
        put(&mut element, "text", shown);
        put(
            &mut element,
            "originalText",
            object_builders::written(look, words, parts),
        );
        put(&mut element, "fontSize", short(size));
        put(&mut element, "fontFamily", self.font(&look.font));
        let align = ["left", "center", "right"][look.align as usize];
        put(&mut element, "textAlign", align);
        let down = ["top", "middle", "bottom"][look.down as usize];
        put(&mut element, "verticalAlign", down);
        put(&mut element, "containerId", Value::Null);
        put(&mut element, "autoResize", free);
        put(&mut element, "lineHeight", gap);
        Some(element)
    }

    fn font(&mut self, name: &str) -> u32 {
        let own = [
            ("Virgil", 1),
            ("Helvetica", 2),
            ("Arial", 2),
            ("Cascadia Code", 3),
            ("Cascadia Mono", 3),
            ("Excalifont", 5),
            ("Nunito", 6),
            ("Lilita One", 7),
            ("Comic Shanns", 8),
        ];
        if let Some((_, id)) = own.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)) {
            return *id;
        }
        self.notes.add(tr!(
            "infinity.excalidraw.write.a_font_excalidraw_does_not_have_became"
        ));
        match object_builders::face(name) {
            Face::Hand => 5,
            Face::Mono => 3,
            Face::Sans | Face::Serif => 2,
        }
    }

    fn shape(&mut self, shape: &ShapeBody, object: &Object) -> Vec<Value> {
        let (look, frame) = (&shape.look, object.frame);
        if look.shadow {
            self.notes.add(tr!(
                "infinity.excalidraw.write.shadows_and_outlines_were_left_out"
            ));
        }
        if shape.entry.has_ends() {
            let mut made = vec![self.line(shape, object)];
            if !shape.words.is_empty() {
                let ink = rgb(shape.text_ink(Color::srgb(self.ink)));
                let place = shape.text_frame(&frame);
                let words = self.words(&shape.words, &shape.parts, &look.text, place, ink);
                let middle = look.label_side == crate::object::shape::label::Side::On && (look.label_at - 50.0).abs() < 1.0;
                if middle && made[0].get("type").and_then(Value::as_str) == Some("arrow") {
                    self.held(&mut made, words);
                } else {
                    // Words of an arrow are always in its middle there.
                    self.notes
                        .add(tr!("infinity.words_beside_a_line_became_a_text"));
                    made.extend(words);
                }
            }
            return made;
        }
        let own = native(shape, frame.size);
        let mut made = Vec::new();
        if let Some(kind) = own {
            let mut element = self.element(kind, frame, look.opacity);
            self.dress(&mut element, shape);
            if kind == "rectangle" {
                round(&mut element, shape.radius);
            }
            made.push(element);
        } else {
            made = self.outline(shape, frame);
        }
        if !shape.words.is_empty() {
            let ink = rgb(shape.text_ink(Color::srgb(self.ink)));
            let place = shape.text_frame(&frame);
            let words = self.words(&shape.words, &shape.parts, &look.text, place, ink);
            if own.is_some() {
                self.held(&mut made, words);
            } else {
                made.extend(words);
            }
        }
        made
    }

    /// A shape Excalidraw does not have, as lines around it.
    fn outline(&mut self, shape: &ShapeBody, frame: Frame) -> Vec<Value> {
        let fine = simple_strokes::detail(frame.size);
        let flat = shape.flat(frame.size, fine);
        let closed: Vec<_> = flat.runs.iter().filter(|run| run.closed).collect();
        let bare = |look: &crate::object::shape::Look, stroke: bool, fill: bool| {
            let mut only = ShapeBody::new(shape.entry, look.clone());
            if !stroke {
                only.look.stroke = false;
            }
            if !fill {
                only.look.fill = Fill::None;
            }
            only
        };
        let mut made = Vec::new();
        let apart = closed.len() > 1 && shape.filled();
        if apart {
            let inside = bare(&shape.look, false, true);
            made.push(self.path(&simple_strokes::joined(&closed), true, &inside, frame));
        }
        for run in &flat.runs {
            if !run.closed || !apart || shape.stroked() {
                let around = bare(&shape.look, true, run.closed && !apart);
                made.push(self.path(&run.points, run.closed, &around, frame));
            }
        }
        made
    }

    /// Points around the middle of `frame` as a line there.
    fn path(&mut self, points: &[P], closed: bool, shape: &ShapeBody, frame: Frame) -> Value {
        let mut points: Vec<P> = points
            .iter()
            .map(|p| [0, 1].map(|i| if frame.flip[i] { -p[i] } else { p[i] }))
            .collect();
        if closed {
            points.extend(points.first().copied());
        }
        let [l, t, r, b] = around(points.iter().copied()).unwrap_or_default();
        let still = Frame {
            flip: [false; 2],
            ..frame
        };
        let place = Frame {
            center: still.to_world([(l + r) / 2.0, (t + b) / 2.0]),
            size: [r - l, b - t],
            ..still
        };
        let mut element = self.element("line", place, shape.look.opacity);
        self.dress(&mut element, shape);
        self.lay(&mut element, &points, [l, t]);
        put(&mut element, "polygon", closed);
        for key in ["startArrowhead", "endArrowhead"] {
            put(&mut element, key, Value::Null);
        }
        element
    }

    /// Sets the points of a line whose box begins at `corner`.
    fn lay(&self, element: &mut Value, points: &[P], corner: P) {
        let Some(&[x, y]) = points.first() else {
            return;
        };
        // The first point is where the element is.
        for (key, by) in [("x", x - corner[0]), ("y", y - corner[1])] {
            let at = json_values::num(element, key, 0.0);
            put(element, key, short(at + by));
        }
        let points = points.iter().map(|p| [short(p[0] - x), short(p[1] - y)]);
        put(element, "points", points.collect::<Vec<_>>().store());
        for key in ["startBinding", "endBinding", "lastCommittedPoint"] {
            put(element, key, Value::Null);
        }
    }

    fn line(&mut self, shape: &ShapeBody, object: &Object) -> Value {
        let (points, smooth) = simple_strokes::way(shape, object);
        let [l, t, r, b] = around(points.iter().copied()).unwrap_or_default();
        let heads = shape.heads();
        let elbow = matches!(shape.entry.form, Form::Line(Route::Elbow, _));
        let arrow = elbow
            || heads.iter().any(|head| *head != Head::None)
            || shape.binds.iter().any(Option::is_some);
        let kind = if arrow { "arrow" } else { "line" };
        let mut element = self.element(kind, Frame::around([l, t, r, b]), shape.look.opacity);
        self.dress(&mut element, shape);
        put(&mut element, "backgroundColor", "transparent");
        self.lay(&mut element, &points, [l, t]);
        for (key, head) in ["startArrowhead", "endArrowhead"].into_iter().zip(heads) {
            let head = self.head(head);
            put(&mut element, key, head);
        }
        if smooth {
            put(&mut element, "roundness", json!({ "type": 2 }));
        }
        if arrow {
            put(&mut element, "elbowed", elbow);
        } else {
            put(&mut element, "polygon", false);
        }
        if elbow {
            for key in ["fixedSegments", "startIsSpecial", "endIsSpecial"] {
                put(&mut element, key, Value::Null);
            }
        }
        element
    }

    fn head(&mut self, head: Head) -> Value {
        let name = match head {
            Head::Auto | Head::None => return Value::Null,
            Head::Arrow => "arrow",
            Head::Triangle => "triangle",
            Head::TriangleOpen => "triangle_outline",
            Head::Circle => "circle",
            Head::CircleOpen => "circle_outline",
            Head::Diamond => "diamond",
            Head::DiamondOpen => "diamond_outline",
            Head::Bar => "bar",
            Head::Many => "crowfoot_many",
            Head::OneMany => "crowfoot_one_or_many",
            Head::Half | Head::Barbed | Head::Square | Head::SquareOpen => {
                self.notes.add(tr!(
                    "infinity.excalidraw.write.an_arrowhead_became_the_closest_one_excalidraw"
                ));
                match head {
                    Head::Half => "arrow",
                    Head::Barbed => "triangle",
                    Head::Square => "diamond",
                    _ => "diamond_outline",
                }
            }
        };
        name.into()
    }

    /// Lines and fill.
    fn dress(&mut self, element: &mut Value, shape: &ShapeBody) {
        let look = &shape.look;
        if shape.stroked() {
            let line = look.stroke_color.unwrap_or(self.ink);
            put(
                element,
                "strokeColor",
                color::write(line, look.stroke_opacity / 100.0),
            );
            put(element, "strokeWidth", look.width);
            let style = match look.dash {
                Dash::Solid => "solid",
                Dash::Dotted => "dotted",
                Dash::Dashed => "dashed",
                Dash::DashDot | Dash::Long | Dash::Custom => {
                    self.notes.add(tr!(
                        "infinity.excalidraw.write.a_dashed_line_got_excalidraw_s_own"
                    ));
                    "dashed"
                }
            };
            put(element, "strokeStyle", style);
        } else {
            put(element, "strokeColor", "transparent");
        }
        if !shape.filled() {
            return;
        }
        let fill = look.color.unwrap_or(self.ink);
        let (fill, style) = match look.fill {
            Fill::Gradient => {
                self.notes.add(tr!(
                    "infinity.excalidraw.write.a_gradient_became_one_colour"
                ));
                let other = look.color2.unwrap_or(self.ink);
                (color::between(fill, other), "solid")
            }
            Fill::Pattern => {
                let style = match look.pattern {
                    Pattern::Lines => "hachure",
                    Pattern::Cross => "cross-hatch",
                    _ => {
                        self.notes.add(tr!(
                            "infinity.excalidraw.write.a_pattern_became_the_closest_one_excalidraw"
                        ));
                        "cross-hatch"
                    }
                };
                (look.pattern_color.unwrap_or(self.ink), style)
            }
            Fill::Solid | Fill::None => (fill, "solid"),
        };
        put(
            element,
            "backgroundColor",
            color::write(fill, look.fill_opacity / 100.0),
        );
        put(element, "fillStyle", style);
    }

    fn image(&mut self, body: &ImageBody, frame: Frame) -> Vec<Value> {
        let look = &body.look;
        let toned = [look.brightness, look.contrast, look.saturation, look.warmth];
        if toned.iter().any(|v| *v != 0.0) || look.invert {
            self.notes.add(tr!(
                "infinity.excalidraw.write.a_picture_lost_its_adjustments"
            ));
        }
        if look.shadow {
            self.notes.add(tr!(
                "infinity.excalidraw.write.shadows_and_outlines_were_left_out"
            ));
        }
        let bytes = &body.picture.bytes;
        let id = format!("{:016x}", crate::file::sum(bytes));
        if !self.files.iter().any(|(name, _)| *name == id) {
            let mime = json_values::mime(bytes);
            let url = format!("data:{mime};base64,{}", rune_base64::STANDARD.encode(bytes));
            let file = json!({ "mimeType": mime, "id": &*id, "dataURL": url, "created": 1 });
            self.files.push((id.clone(), file));
        }
        let mut element = self.element("image", frame, look.opacity);
        put(&mut element, "strokeColor", "transparent");
        put(&mut element, "status", "saved");
        put(&mut element, "fileId", id);
        let flip = frame.flip.map(|f| if f { -1.0 } else { 1.0 });
        put(&mut element, "scale", flip.store());
        let [l, t, r, b] = look.crop().map(|v| v / 100.0);
        let crop = if [l, t, r, b].iter().any(|v| *v > 0.0) {
            // In pixels of the picture.
            let [w, h] = body.picture.size;
            json!({
                "x": l * w,
                "y": t * h,
                "width": (1.0 - l - r) * w,
                "height": (1.0 - t - b) * h,
                "naturalWidth": w,
                "naturalHeight": h,
            })
        } else {
            Value::Null
        };
        put(&mut element, "crop", crop);
        round(&mut element, look.radius);
        let mut made = vec![element];
        if look.border > 0.0 {
            let mut edge = self.element("rectangle", frame, look.opacity);
            let line = look.border_color.unwrap_or(self.ink);
            put(&mut edge, "strokeColor", color::write(line, 1.0));
            put(&mut edge, "strokeWidth", look.border);
            round(&mut edge, look.radius);
            made.push(edge);
        }
        made
    }
}

fn round(element: &mut Value, radius: f64) {
    if radius > 0.0 {
        put(element, "roundness", json!({ "type": 3, "value": radius }));
    }
}

fn add_bound(element: &mut Value, kind: &str, id: Value) {
    let mut all = element
        .get("boundElements")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .to_vec();
    all.push(json!({ "id": id, "type": kind }));
    put(element, "boundElements", Value::Array(all));
}
