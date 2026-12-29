//! `.excalidraw` files: one endless canvas as JSON, version 2 of the format.

mod write;

pub use write::write;

use super::json_values::{self, P, finite, flag, num, number, point, words};
use super::object_builders::{self, Groups, HAND, MONO, Pictures, SERIF, apart, tint, turn};
use super::{Brought, Kind, MOST_OBJECTS, Notes, Refused, Sheet, color, round_trip_notes};
use crate::file::Stored;
use crate::file::progress::{self, Doing};
use crate::object::frame::{Frame, around};
use crate::object::link::Link;
use crate::object::shape::{
    Bind, Dash, Fill, Head, Look as ShapeLook, Pattern, ShapeBody, entry, remap,
};
use crate::object::text::{Look as TextLook, Sizing};
use crate::object::{AlignX, AlignY, Body, Object, image};
use crate::pages::paper::{Model, Paper};
use rune::rune_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Where an element keeps what other programs have to say.
const HOLDER: &str = "customData";
/// What it draws with if a colour makes no sense.
const INK: u32 = 0x1e1e1e;
/// Room between a sticky note's edge and its words.
const NOTE_ROOM: f64 = 16.0;

/// The radius of pressure-sensitive ink, as a share of the width it is given: an ease from a third
/// of the most at no pressure to all of it.
fn swell(pressure: f64) -> f64 {
    4.25 * ((0.2 + 0.6 * pressure.clamp(0.0, 1.0)) * std::f64::consts::FRAC_PI_2).sin()
}

/// The pressure that gives a radius.
fn squeeze(share: f64) -> f64 {
    let angle = (share / 4.25).clamp(0.0, 1.0).asin() / std::f64::consts::FRAC_PI_2;
    ((angle - 0.2) / 0.6).clamp(0.0, 1.0)
}

/// The radius of ink that is as wide everywhere, as a share of the width it is given.
const EVEN: f64 = 1.4;

/// The parts of an element that say whether it was changed since Mugen wrote it.
fn seen(e: &Value) -> Vec<Value> {
    const FIELDS: [&str; 13] = [
        "type",
        "strokeColor",
        "backgroundColor",
        "fillStyle",
        "strokeWidth",
        "strokeStyle",
        "opacity",
        "originalText",
        "fontSize",
        "fontFamily",
        "textAlign",
        "startArrowhead",
        "endArrowhead",
    ];
    let mut all: Vec<Value> = FIELDS
        .iter()
        .map(|key| e.get(key).cloned().unwrap_or_default())
        .collect();
    // Excalidraw measures its words anew, so the size of a text says nothing.
    if words(e, "type") != "text" {
        all.extend(["width", "height"].map(|key| e.get(key).cloned().unwrap_or_default()));
    }
    let points = e.get("points").and_then(Value::as_array).unwrap_or(&[]);
    all.push(Value::from(points.len()));
    all.extend(points.iter().skip(1).step_by(7).cloned());
    all.extend(points.last().cloned());
    all.push(e.get("crop").cloned().unwrap_or_default());
    all
}

pub fn read(bytes: &[u8], name: &str) -> Result<Brought, Refused> {
    let root = json_values::parse(bytes, Kind::Excalidraw)?;
    let elements = root.get("elements").and_then(Value::as_array);
    let elements = match (words(&root, "type"), elements) {
        ("excalidraw" | "", Some(elements)) => elements,
        ("excalidraw", None) => return Err(Refused::Damaged),
        _ => return Err(Refused::Not(Kind::Excalidraw)),
    };
    if elements.len() > MOST_OBJECTS {
        return Err(Refused::Huge);
    }
    let mut notes = Notes::default();
    if number(&root, "version").is_some_and(|v| v > 2.0) {
        notes.add(tr!(
            "infinity.excalidraw.a_newer_excalidraw_saved_this_file_so"
        ));
    }
    let state = root.get("appState").cloned().unwrap_or_default();
    let back = color::read(words(&state, "viewBackgroundColor"))
        .filter(|tint| tint.alpha > 0.0)
        .map_or(0xff_ffff, |tint| tint.rgb);

    let live: Vec<&Value> = elements.iter().filter(|e| !flag(e, "isDeleted")).collect();
    let mut reader = Reader {
        by_id: live.iter().map(|e| (words(e, "id"), *e)).collect(),
        labels: HashMap::new(),
        files: root.get("files"),
        kept: round_trip_notes::Kept::find(live.iter().copied(), HOLDER, seen),
        pictures: Pictures::new(),
        decoded: HashMap::new(),
        groups: Groups::default(),
        ids: HashMap::new(),
        old_ids: HashMap::new(),
        whole: HashSet::new(),
        notes,
        back,
    };
    for e in &live {
        let holder = words(e, "containerId");
        if words(e, "type") == "text"
            && reader
                .by_id
                .get(holder)
                .is_some_and(|c| can_hold(words(c, "type")))
        {
            reader.labels.insert(holder, e);
        }
    }

    // Frames that Mugen wrote are pages. Everything else is on one.
    let mut sheets: Vec<(Sheet, Option<[f64; 4]>, &str, P)> = Vec::new();
    for e in &live {
        let page = e
            .get(HOLDER)
            .and_then(|h| h.get(round_trip_notes::KEY))
            .and_then(|n| n.get("page"));
        let Some(page) = page.filter(|_| words(e, "type") == "frame") else {
            continue;
        };
        let [x, y, w, h] = ["x", "y", "width", "height"].map(|key| num(e, key, 0.0));
        let at = page.get("at").and_then(P::restore).unwrap_or([x, y]);
        let paper = page.get("paper").and_then(Paper::restore);
        let title = words(e, "name");
        sheets.push((
            Sheet {
                name: if title.is_empty() {
                    words(page, "name")
                } else {
                    title
                }
                .to_owned(),
                paper: paper.unwrap_or_else(|| object_builders::board(back)),
                objects: Vec::new(),
                stack: Default::default(),
                tint: Default::default(),
                talk: Default::default(),
            },
            Some([x, y, x + w, y + h]),
            words(e, "id"),
            [at[0] - x, at[1] - y],
        ));
    }
    let framed = sheets.len();
    let mut rest = Sheet {
        name: name.to_owned(),
        paper: plain_paper(&root, &state, back),
        objects: Vec::new(),
        stack: Default::default(),
        tint: Default::default(),
        talk: Default::default(),
    };
    if let Some(title) = root
        .get(round_trip_notes::KEY)
        .map(|page| words(page, "name"))
        .filter(|t| !t.is_empty())
    {
        rest.name = title.to_owned();
    }

    // Lines are bound once everything has its number.
    let mut bound: Vec<(usize, usize, &Value)> = Vec::new();
    for (i, e) in live.iter().enumerate() {
        progress::tell(Doing::Objects, i, live.len());
        let id = words(e, "id");
        if words(e, "type") == "frame" && sheets.iter().any(|(_, _, frame, _)| *frame == id)
            || round_trip_notes::is_paper(e, HOLDER)
        {
            continue;
        }
        let place = sheets[..framed]
            .iter()
            .position(|(_, _, frame, _)| *frame == words(e, "frameId") && !frame.is_empty())
            .unwrap_or(framed);
        let made = reader.element(e);
        let shift = sheets.get(place).map_or([0.0; 2], |sheet| sheet.3);
        let objects = match sheets.get_mut(place) {
            Some(sheet) => &mut sheet.0.objects,
            None => &mut rest.objects,
        };
        for mut object in made {
            object.frame.center = [0, 1].map(|i| object.frame.center[i] + shift[i]);
            if let Body::Ink { stroke, home } = &mut object.body {
                *stroke = Arc::new(stroke.mapped(|[x, y, r]| [x + shift[0], y + shift[1], r]));
                *home = object.frame;
            }
            if words(e, "type") == "arrow" && matches!(object.body, Body::Shape(_)) {
                bound.push((place, objects.len(), e));
            }
            objects.push(Arc::new(object));
        }
    }
    let mut all: Vec<Sheet> = sheets.into_iter().map(|(sheet, ..)| sheet).collect();
    if framed == 0 || !rest.objects.is_empty() {
        all.push(rest);
    }
    for (sheet, at, e) in bound {
        let sheet = sheet.min(all.len() - 1);
        reader.bind(e, &mut all[sheet].objects, at);
    }
    // Lines that came back whole still name what they were attached to by its old number.
    for object in all.iter_mut().flat_map(|sheet| &mut sheet.objects) {
        let bound = matches!(&object.body, Body::Shape(s) if s.binds.iter().any(Option::is_some));
        if bound && reader.whole.contains(&object.id) {
            *object = object.with(|o| remap(o, &reader.old_ids));
        }
    }
    if all.iter().map(|s| s.objects.len()).sum::<usize>() > MOST_OBJECTS {
        return Err(Refused::Huge);
    }
    Ok(Brought {
        sheets: all,
        notes: reader.notes,
    })
}

/// The one page of a file, with its grid if that is on.
fn plain_paper(root: &Value, state: &Value, back: u32) -> Paper {
    if let Some(paper) = root
        .get(round_trip_notes::KEY)
        .and_then(|page| page.get("paper"))
        .and_then(Paper::restore)
        .filter(|paper| paper.color.is_none_or(|color| color == back))
    {
        return paper;
    }
    let mut paper = object_builders::board(back);
    if flag(state, "gridModeEnabled") {
        let size = num(state, "gridSize", 20.0);
        paper.model = Model::Grid;
        paper.cell = [size.clamp(4.0, 800.0); 2];
    }
    paper
}

fn can_hold(kind: &str) -> bool {
    matches!(
        kind,
        "rectangle" | "diamond" | "ellipse" | "stickynote" | "arrow"
    )
}

struct Reader<'a> {
    by_id: HashMap<&'a str, &'a Value>,
    /// The words in a shape or on an arrow, by what holds them.
    labels: HashMap<&'a str, &'a Value>,
    files: Option<&'a Value>,
    kept: round_trip_notes::Kept,
    pictures: Pictures,
    decoded: HashMap<&'a str, Option<Arc<crate::object::image::Picture>>>,
    groups: Groups,
    /// What an element became, and the number it had when Mugen wrote it.
    ids: HashMap<&'a str, u64>,
    old_ids: HashMap<u64, u64>,
    /// What came back from its note.
    whole: HashSet<u64>,
    notes: Notes,
    back: u32,
}

impl<'a> Reader<'a> {
    fn element(&mut self, e: &'a Value) -> Vec<Object> {
        let id = words(e, "id");
        let kind = words(e, "type");
        // What a label says is part of what holds it.
        if self
            .labels
            .get(words(e, "containerId"))
            .is_some_and(|l| std::ptr::eq(*l, e))
            && !self.kept.has(e, HOLDER)
        {
            return Vec::new();
        }
        let middle = middle(e);
        let whole = self.kept.has(e, HOLDER);
        let notes = self.notes.clone();
        let plain = if !whole || matches!(kind, "freedraw" | "image") {
            self.plain(e)
        } else {
            Vec::new()
        };
        let mut plain = Some(plain);
        let taken = self
            .kept
            .take(e, HOLDER, middle, || plain.as_mut().and_then(Vec::pop));
        let noted = taken.is_some();
        if whole {
            // Nothing is lost if it comes back whole.
            self.notes = notes;
        }
        let mut objects = match taken {
            Some(object) => Vec::from_iter(object),
            None => match plain.filter(|_| !whole) {
                Some(plain) => plain,
                None => self.plain(e),
            },
        };
        let groups = e.get("groupIds").and_then(Value::as_array).unwrap_or(&[]);
        // The parts Mugen broke something into are one thing again if they came back whole.
        let groups: Vec<&str> = groups
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| !noted || !name.starts_with("own-"))
            .collect();
        if groups
            .iter()
            .filter(|name| !name.starts_with("own-"))
            .count()
            > 1
        {
            self.notes.add(tr!(
                "infinity.excalidraw.groups_inside_groups_became_one_group"
            ));
        }
        let group = groups.last().map(|name| self.groups.id(name));
        let address = words(e, "link");
        // Over there one may lead to another element, which has no like here.
        let link = Link::typed(address);
        if !address.is_empty() && link.is_none() {
            self.notes
                .add(tr!("infinity.excalidraw.a_link_was_left_out"));
        }
        // What one element had to be made of stays together.
        let own = (objects.len() > 1).then(crate::object::fresh);
        for object in &mut objects {
            object.group = group.or(own);
            object.locked = flag(e, "locked");
            // One that came back whole knows which of its words it is on.
            if !object.parts().is_some_and(|parts| parts.linked()) {
                object.link = object.link.take().or_else(|| link.clone());
            }
        }
        if let Some(first) = objects.first() {
            self.ids.insert(id, first.id);
            if noted {
                self.whole.insert(first.id);
            }
            if let Some(old) = round_trip_notes::id(e, HOLDER) {
                self.old_ids.entry(old).or_insert(first.id);
            }
        }
        objects
    }

    fn plain(&mut self, e: &'a Value) -> Vec<Object> {
        match words(e, "type") {
            "rectangle" | "diamond" | "ellipse" => vec![self.shape(e)],
            "stickynote" => vec![self.sticky(e)],
            "text" => vec![self.text(e)],
            "arrow" | "line" | "draw" => self.line(e),
            "freedraw" => self.ink(e),
            "image" => vec![self.image(e)],
            "frame" | "magicframe" => self.frame(e),
            "iframe" | "embeddable" => vec![self.embedded(e)],
            "selection" => Vec::new(),
            _ => {
                self.notes.add(tr!(
                    "infinity.excalidraw.something_mugen_does_not_know_was_left"
                ));
                Vec::new()
            }
        }
    }

    /// How an element is drawn, and how it is filled.
    fn look(&mut self, e: &Value) -> ShapeLook {
        let line = tint(words(e, "strokeColor"), INK, &mut self.notes);
        let fill = tint(words(e, "backgroundColor"), 0xff_ffff, &mut self.notes);
        let width = num(e, "strokeWidth", 2.0).clamp(0.0, 1000.0);
        if num(e, "roughness", 0.0) > 0.0 && line.alpha > 0.0 {
            self.notes.add(tr!(
                "infinity.excalidraw.lines_that_looked_drawn_by_hand_became"
            ));
        }
        let style = words(e, "fillStyle");
        let mut look = ShapeLook {
            stroke: line.alpha > 0.0 && width > 0.0,
            stroke_color: Some(line.rgb),
            stroke_opacity: line.alpha * 100.0,
            width: width.max(0.1),
            dash: match words(e, "strokeStyle") {
                "dashed" => Dash::Dashed,
                "dotted" => Dash::Dotted,
                _ => Dash::Solid,
            },
            opacity: num(e, "opacity", 100.0).clamp(0.0, 100.0),
            fill_opacity: fill.alpha * 100.0,
            color: Some(fill.rgb),
            ..ShapeLook::default()
        };
        look.fill = match style {
            _ if fill.alpha <= 0.0 => Fill::None,
            "solid" => Fill::Solid,
            _ => {
                look.pattern = match style {
                    "cross-hatch" => Pattern::Cross,
                    "zigzag" | "zigzag-line" => Pattern::Zigzag,
                    "dots" => Pattern::Dots,
                    _ => Pattern::Lines,
                };
                look.pattern_color = Some(fill.rgb);
                look.pattern_gap = (width * 4.0).max(4.0);
                look.pattern_weight = (width / 2.0).max(0.5);
                look.pattern_angle = 139.0;
                Fill::Pattern
            }
        };
        look
    }

    fn shape(&mut self, e: &'a Value) -> Object {
        let frame = frame(e);
        let mut look = self.look(e);
        let arc = e.get("arc").and_then(|arc| {
            Some([
                number(arc, "start")?.to_degrees(),
                number(arc, "sweep")?.to_degrees(),
            ])
        });
        let id = match (words(e, "type"), arc) {
            ("diamond", _) => "rhombus",
            ("ellipse", Some([_, sweep])) if sweep < 359.9 => "pie",
            ("ellipse", _) => "ellipse",
            _ => "rect",
        };
        let label = self.labels.get(words(e, "id")).copied();
        if let Some(label) = label {
            look.text = self.letters(label);
            look.text.padding = 0.0;
        }
        let mut body = ShapeBody::new(entry(id), look);
        if let (Some([start, sweep]), "pie") = (arc, id) {
            body.values = [start, sweep.clamp(1.0, 360.0), 0.0];
        }
        body.radius = radius(e, frame.size);
        let mut object = Object::new(frame, Body::Shape(body));
        if let (Some(label), Body::Shape(body)) = (label, &mut object.body) {
            body.words = said(label);
            if body.entry.has_text() {
                object_builders::label(&mut object, broke(label));
            }
        }
        object
    }

    fn sticky(&mut self, e: &'a Value) -> Object {
        let label = self.labels.get(words(e, "id")).copied();
        let Some(label) = label.filter(|label| !said(label).is_empty()) else {
            let mut object = self.shape(e);
            if let Body::Shape(body) = &mut object.body {
                body.look.stroke = false;
                (body.look.shadow, body.look.shadow_opacity) = (true, 16.0);
            }
            return object;
        };
        let fill = tint(words(e, "backgroundColor"), 0xff_ec99, &mut self.notes);
        let look = TextLook {
            fill: fill.alpha > 0.0,
            fill_color: Some(fill.rgb),
            fill_opacity: fill.alpha * 100.0,
            padding: NOTE_ROOM,
            sizing: Sizing::Fixed,
            shadow: true,
            shadow_opacity: 16.0,
            shadow_blur: 6.0,
            shadow_y: 3.0,
            ..self.letters(label)
        };
        object_builders::text_in(said(label), look, frame(e))
    }

    /// How the words of a text element look.
    fn letters(&mut self, e: &Value) -> TextLook {
        let ink = tint(words(e, "strokeColor"), INK, &mut self.notes);
        TextLook {
            font: self.font(e.get("fontFamily")).into(),
            size: num(e, "fontSize", 20.0).clamp(1.0, 4000.0),
            line_gap: (num(e, "lineHeight", 1.25) * 100.0).clamp(50.0, 500.0),
            color: Some(ink.rgb),
            opacity: num(e, "opacity", 100.0).clamp(0.0, 100.0) * ink.alpha,
            align: match words(e, "textAlign") {
                "center" => AlignX::Center,
                "right" => AlignX::Right,
                _ => AlignX::Left,
            },
            down: match words(e, "verticalAlign") {
                "middle" => AlignY::Middle,
                "bottom" => AlignY::Bottom,
                _ => AlignY::Top,
            },
            padding: 0.0,
            sizing: Sizing::Auto,
            ..TextLook::default()
        }
    }

    fn font(&mut self, family: Option<&Value>) -> &'static str {
        let own;
        let (name, close): (&str, &[&str]) = match family {
            Some(Value::String(name)) => {
                own = name.split_once(':').map_or(&**name, |(_, name)| name);
                (own, &[])
            }
            family => match family.and_then(finite).unwrap_or(5.0) as u32 {
                1 => ("Virgil", &HAND),
                2 => ("Helvetica", &["Helvetica Neue", "Arial", "Liberation Sans"]),
                3 => ("Cascadia Code", &MONO),
                6 => ("Nunito", &["Nunito Sans", "Segoe UI", "Verdana"]),
                7 => ("Lilita One", &["Impact", "Arial Black"]),
                8 => ("Comic Shanns", &["Comic Mono", "Comic Sans MS"]),
                9 => ("Liberation Sans", &["Arial", "Helvetica"]),
                10 => ("Assistant", &["Segoe UI", "Open Sans"]),
                _ => ("Excalifont", &HAND),
            },
        };
        let mut wanted = vec![name];
        wanted.extend(close);
        if object_builders::face(name) == object_builders::Face::Serif {
            wanted.extend(SERIF);
        }
        let font = object_builders::font(&wanted);
        if !font.eq_ignore_ascii_case(name) {
            self.notes.add(tr!(
                "infinity.excalidraw.a_font_this_computer_does_not_have"
            ));
        }
        font
    }

    fn text(&mut self, e: &Value) -> Object {
        let look = TextLook {
            sizing: if e.get("autoResize").and_then(Value::as_bool) == Some(false) {
                Sizing::Height
            } else {
                Sizing::Auto
            },
            ..self.letters(e)
        };
        object_builders::text_in(said(e), look, frame(e))
    }

    fn line(&mut self, e: &'a Value) -> Vec<Object> {
        let (mut points, _) = places(e);
        if points.len() < 2 {
            self.notes
                .add(tr!("infinity.excalidraw.a_line_without_a_length_was_left"));
            return Vec::new();
        }
        let mut look = self.look(e);
        let arrow = words(e, "type") == "arrow";
        let ends = ["startArrowhead", "endArrowhead"].map(|key| match e.get(key) {
            None if arrow && key == "endArrowhead" => Head::Arrow,
            Some(Value::String(kind)) => self.head(kind),
            _ => Head::None,
        });
        [look.head_start, look.head_end] = ends;
        let last = points.len() - 1;
        // Heads are as long whatever the width, but never longer than half the last stretch.
        let reach = [
            apart(points[0], points[1]),
            apart(points[last], points[last - 1]),
        ];
        let long = |i: usize| {
            let usual = if ends[i] == Head::Arrow { 25.0 } else { 15.0 };
            if ends[i] == Head::None {
                0.0
            } else {
                f64::min(usual, reach[i] / 2.0)
            }
        };
        look.head_size = (long(0).max(long(1)) / look.width.max(1.5)).clamp(1.0, 40.0);
        let round = !e.get("roundness").unwrap_or(&Value::Null).is_null();
        let elbow = flag(e, "elbowed");
        let loops = !arrow && points.len() > 3 && apart(points[0], points[last]) < 8.0;
        let bound = ["startBinding", "endBinding"]
            .iter()
            .any(|key| self.target(e, key).is_some());
        if loops {
            points.pop();
        }
        if round && !elbow {
            points = object_builders::spline(&points, loops);
        }
        let id = match () {
            _ if loops => "freeform",
            _ if elbow && points.len() > 2 => "elbow",
            _ if bound || points.len() == 2 => "line",
            _ => "polyline",
        };
        if !loops {
            look.fill = Fill::None;
        }
        let mut body = ShapeBody::new(entry(id), look);
        if elbow {
            body.radius = if round { 16.0 } else { 0.0 };
        }
        let mut frame = Frame::default();
        body.place(&mut frame, &points);
        let label = (self.labels.get(words(e, "id")).copied()).filter(|l| !said(l).is_empty());
        if let Some(label) = label.filter(|_| body.entry.is_path()) {
            body.look.text = TextLook {
                align: AlignX::Center,
                down: AlignY::Middle,
                sizing: Sizing::Auto,
                padding: 4.0,
                ..self.letters(label)
            };
            body.words = said(label);
        }
        let named = !body.words.is_empty();
        let mut objects = vec![Object::new(frame, Body::Shape(body))];
        if let Some(label) = label.filter(|_| !named) {
            self.notes
                .add(tr!("infinity.excalidraw.words_on_an_arrow_became_a_text"));
            let mut object = self.text(label);
            if let Body::Text(text) = &mut object.body {
                // They stand in a gap of the arrow.
                (text.look.fill, text.look.fill_color) = (true, Some(self.back));
            }
            objects.push(object);
        }
        objects
    }

    fn head(&mut self, kind: &str) -> Head {
        match kind {
            "arrow" => Head::Arrow,
            "triangle" => Head::Triangle,
            "triangle_outline" => Head::TriangleOpen,
            "circle" | "dot" => Head::Circle,
            "circle_outline" => Head::CircleOpen,
            "diamond" => Head::Diamond,
            "diamond_outline" => Head::DiamondOpen,
            "bar" | "cardinality_one" | "crowfoot_one" => Head::Bar,
            "cardinality_many" | "crowfoot_many" => Head::Many,
            "cardinality_one_or_many" | "crowfoot_one_or_many" => Head::OneMany,
            _ => {
                self.notes.add(tr!(
                    "infinity.excalidraw.an_arrowhead_became_the_closest_one_mugen"
                ));
                match kind {
                    "cardinality_zero_or_many" => Head::Many,
                    "cardinality_exactly_one" | "cardinality_zero_or_one" => Head::Bar,
                    _ => Head::Arrow,
                }
            }
        }
    }

    /// What an end of an arrow is attached to.
    fn target(&self, e: &Value, key: &str) -> Option<(&'a Value, &'a str)> {
        let id = words(e.get(key)?, "elementId");
        let (id, target) = self.by_id.get_key_value(id)?;
        let lies = matches!(
            words(target, "type"),
            "arrow" | "line" | "freedraw" | "draw"
        );
        (!lies).then_some((*target, *id))
    }

    /// Attaches the ends of an arrow where the other program had them, without moving them.
    fn bind(&mut self, e: &Value, objects: &mut [Arc<Object>], at: usize) {
        if self.kept.has(e, HOLDER) {
            return;
        }
        let Some(ends) = crate::object::shape::ends(&objects[at]) else {
            return;
        };
        let binds = ["startBinding", "endBinding"];
        let binds = [0, 1].map(|i| {
            let (_, id) = self.target(e, binds[i])?;
            // The words in a shape belong to it.
            let id = words(self.by_id.get(id)?, "containerId");
            let id = if id.is_empty() {
                self.target(e, binds[i])?.1
            } else {
                id
            };
            let id = *self.ids.get(id)?;
            let target = objects.iter().find(|o| o.id == id)?;
            Some(held(target, ends[i]))
        });
        if binds.iter().any(Option::is_some) {
            objects[at] = objects[at].with(|o| {
                if let Body::Shape(shape) = &mut o.body {
                    shape.binds = binds;
                    shape.look.gap = 0.0;
                }
            });
        }
    }

    fn ink(&mut self, e: &Value) -> Vec<Object> {
        let (points, which) = places(e);
        if points.is_empty() {
            return Vec::new();
        }
        let ink = tint(words(e, "strokeColor"), INK, &mut self.notes);
        let width = num(e, "strokeWidth", 1.0).clamp(0.01, 1000.0);
        let pressures = e.get("pressures").and_then(Value::as_array).unwrap_or(&[]);
        let pressures: Vec<f64> = which
            .iter()
            .map(|&i| pressures.get(i).and_then(finite).unwrap_or(0.5))
            .collect();
        let even = e
            .get("strokeOptions")
            .is_some_and(|options| words(options, "variability") == "constant");
        let guess = e.get("simulatePressure").and_then(Value::as_bool) != Some(false)
            || pressures.is_empty();
        let radii: Vec<f64> = if even {
            vec![width * EVEN; points.len()]
        } else if guess {
            kit_pressure(&points, width * 4.25)
                .into_iter()
                .map(|p| width * swell(p))
                .collect()
        } else {
            pressures.iter().map(|p| width * swell(*p)).collect()
        };
        let look = crate::object::ink::Look {
            size: 2.0
                * if even {
                    width * EVEN
                } else {
                    width * swell(0.5)
                },
            color: Some(ink.rgb),
            opacity: num(e, "opacity", 100.0).clamp(0.0, 100.0) * ink.alpha,
            ..crate::object::ink::Look::default()
        };
        let samples: Vec<[f64; 3]> = points
            .iter()
            .zip(&radii)
            .map(|(p, r)| [p[0], p[1], *r])
            .collect();
        let stroke = object_builders::ink(look, &samples);
        // Ink has no inside in Mugen, so what filled a loop is a shape under it.
        let fill = color::read(words(e, "backgroundColor")).is_some_and(|fill| fill.alpha > 0.0);
        let closed = points.len() > 3 && apart(points[0], points[points.len() - 1]) < 8.0;
        let under = (fill && closed).then(|| {
            self.notes
                .add(tr!("infinity.excalidraw.the_inside_of_closed_ink_became_a"));
            let look = ShapeLook {
                stroke: false,
                ..self.look(e)
            };
            let mut body = ShapeBody::new(entry("freeform"), look);
            let mut frame = Frame::default();
            body.place(&mut frame, &points);
            Object::new(frame, Body::Shape(body))
        });
        under.into_iter().chain(stroke).collect()
    }

    fn image(&mut self, e: &'a Value) -> Object {
        let id = words(e, "fileId");
        let (files, pictures) = (self.files, &self.pictures);
        let picture = self.decoded.entry(id).or_insert_with(|| {
            let url = words(files?.get(id)?, "dataURL");
            pictures.decode(json_values::data_url(url)?.0)
        });
        let mut frame = frame(e);
        let Some(picture) = picture.clone() else {
            self.notes
                .add(tr!("infinity.excalidraw.a_picture_that_is_not_in_the"));
            return missing(frame, String::new());
        };
        let scale = e.get("scale").and_then(point).unwrap_or([1.0; 2]);
        frame.flip = scale.map(|v| v < 0.0);
        let mut look = image::Look {
            opacity: num(e, "opacity", 100.0).clamp(0.0, 100.0),
            radius: radius(e, frame.size),
            ..image::Look::default()
        };
        if let Some(crop) = e.get("crop").filter(|crop| !crop.is_null()) {
            let [x, y, w, h] = ["x", "y", "width", "height"].map(|key| num(crop, key, 0.0));
            let [full, tall] =
                ["naturalWidth", "naturalHeight"].map(|key| num(crop, key, 0.0).max(1.0));
            let cut = [
                x / full,
                y / tall,
                1.0 - (x + w) / full,
                1.0 - (y + h) / tall,
            ];
            look.set_crop(kit_crop(cut));
        }
        object_builders::picture(picture, frame, look)
    }

    fn frame(&mut self, e: &Value) -> Vec<Object> {
        self.notes
            .add(tr!("infinity.excalidraw.a_frame_became_a_box_with_its"));
        let look = ShapeLook {
            stroke_color: Some(0xbb_bbbb),
            width: 2.0,
            ..ShapeLook::default()
        };
        let mut body = ShapeBody::new(entry("rect"), look);
        body.radius = 8.0;
        let frame = frame(e);
        let mut objects = vec![Object::new(frame, Body::Shape(body))];
        let name = words(e, "name");
        let look = TextLook {
            size: 14.0,
            color: Some(0x99_9999),
            padding: 0.0,
            ..TextLook::default()
        };
        let [l, t, ..] = frame.bounds(0.0);
        objects.push(object_builders::text_in(
            if name.is_empty() { "Frame" } else { name }.to_owned(),
            look,
            Frame::around([l, t - 22.0, l + 10.0, t - 4.0]),
        ));
        objects
    }

    fn embedded(&mut self, e: &Value) -> Object {
        self.notes.add(tr!(
            "infinity.excalidraw.an_embedded_page_became_a_box_with"
        ));
        missing(frame(e), words(e, "link").to_owned())
    }
}

/// An end of a line that is attached to `target` where it lies now.
pub(super) fn held(target: &Object, end: P) -> Bind {
    let at = target.frame.to_local(end);
    Bind {
        object: target.id,
        at: Some([0, 1].map(|i| at[i] / target.frame.size[i].max(1e-6))),
    }
}

/// A box in the place of something Mugen cannot show.
pub(super) fn missing(frame: Frame, words: String) -> Object {
    let look = ShapeLook {
        stroke_color: Some(0x99_9999),
        width: 1.0,
        dash: Dash::Dashed,
        ..ShapeLook::default()
    };
    let mut body = ShapeBody::new(entry("rect"), look);
    body.look.text.color = Some(0x80_8080);
    body.words = words;
    Object::new(frame, Body::Shape(body))
}

/// Pressure for ink from a mouse: the faster it went, the lighter.
pub(super) fn kit_pressure(points: &[P], size: f64) -> Vec<f64> {
    let mut now = 0.5;
    let mut all = vec![now];
    for pair in points.windows(2) {
        let speed = (apart(pair[0], pair[1]) / size.max(1e-6)).min(1.0);
        now += (1.0 - speed - now) * speed * 0.275;
        all.push(now);
    }
    // It settles in only after a few points.
    if let Some(settled) = all.get(4).copied() {
        all[..4].fill(settled);
    }
    all
}

/// Shares that are cut off at the left, top, right and bottom, as the board keeps them.
pub(super) fn kit_crop(cut: [f64; 4]) -> [f64; 4] {
    let mut cut = cut.map(|v| (v * 100.0).clamp(0.0, 98.0));
    for i in 0..2 {
        if cut[i] + cut[i + 2] > 98.0 {
            cut[i + 2] = 98.0 - cut[i];
        }
    }
    cut
}

/// The words as they were typed, before they were broken into lines.
fn said(e: &Value) -> String {
    let typed = words(e, "originalText");
    let shown = words(e, "text");
    if typed.is_empty() { shown } else { typed }.replace("\r\n", "\n")
}

/// Whether the words broke where no line ends.
fn broke(e: &Value) -> bool {
    words(e, "text").matches('\n').count() > said(e).matches('\n').count()
}

fn frame(e: &Value) -> Frame {
    let [x, y, w, h] = ["x", "y", "width", "height"].map(|key| num(e, key, 0.0));
    let around = [x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)];
    Frame {
        angle: num(e, "angle", 0.0) % std::f64::consts::TAU,
        ..Frame::around(around)
    }
}

/// The points of a line or of ink where they lie on the board, and which of the element's they
/// are.
fn places(e: &Value) -> (Vec<P>, Vec<usize>) {
    let (x, y) = (num(e, "x", 0.0), num(e, "y", 0.0));
    let all = e.get("points").and_then(Value::as_array).unwrap_or(&[]);
    let (which, points): (Vec<usize>, Vec<P>) = all
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, point(p)?)))
        .map(|(i, [px, py])| (i, [x + px, y + py]))
        .unzip();
    let (angle, middle) = (num(e, "angle", 0.0), middle(e));
    let turned = points.into_iter().map(|p| turn(p, middle, angle));
    (turned.collect(), which)
}

/// The point an element turns about.
fn middle(e: &Value) -> P {
    let (x, y) = (num(e, "x", 0.0), num(e, "y", 0.0));
    let points = e.get("points").and_then(Value::as_array).unwrap_or(&[]);
    match around(points.iter().filter_map(point)) {
        Some([l, t, r, b]) => [x + (l + r) / 2.0, y + (t + b) / 2.0],
        None => frame(e).center,
    }
}

/// How round an element's corners are.
fn radius(e: &Value, [w, h]: [f64; 2]) -> f64 {
    let Some(round) = e.get("roundness").filter(|r| !r.is_null()) else {
        // Files from before had a word for it.
        return if words(e, "strokeSharpness") == "round" {
            w.min(h) * 0.25
        } else {
            0.0
        };
    };
    let side = w.min(h);
    if num(round, "type", 0.0) == 3.0 && words(e, "type") != "diamond" {
        side.mul_add(0.25, 0.0)
            .min(num(round, "value", 32.0).max(0.0))
    } else {
        side * 0.25
    }
}

#[cfg(test)]
mod tests;
