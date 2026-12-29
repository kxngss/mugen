//! Mermaid diagrams as shapes, tables and connected lines. Each kind is read into nodes and edges
//! first, which `layout` finds places for. A sequence diagram lays itself out.

mod class;
mod flow;
mod layout;
mod mindmap;
mod scan;
mod sequence;
mod state;

use crate::object::data::{self, DataBody};
use crate::object::frame::Frame;
use crate::object::link::Link;
use crate::object::shape::label::nearest;
use crate::object::shape::{self, Bind, Dash, Fill, Head, ShapeBody, set_ends};
use crate::object::text::{self, TextBody};
use crate::object::{AlignX, AlignY, Body, Object};
use std::collections::HashMap;
use std::sync::Arc;

type P = [f64; 2];

/// The largest diagram that is laid out. Nobody can read a larger one.
const MOST_NODES: usize = 500;
const MOST_EDGES: usize = 1500;
/// How deep groups go into each other.
const DEEPEST: usize = 12;
const LETTERS: f64 = 15.0;
/// Where words in a box break.
const WIDEST: f64 = 240.0;
/// Every kind there is, by the first word of its source.
const KINDS: [&str; 25] = [
    "graph",
    "flowchart",
    "flowchart-elk",
    "sequenceDiagram",
    "classDiagram",
    "classDiagram-v2",
    "stateDiagram",
    "stateDiagram-v2",
    "erDiagram",
    "gantt",
    "pie",
    "mindmap",
    "timeline",
    "journey",
    "gitGraph",
    "quadrantChart",
    "xychart-beta",
    "sankey-beta",
    "block-beta",
    "requirementDiagram",
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
];
/// Those that are ordinary words as well.
const WORDS: [&str; 5] = ["graph", "pie", "timeline", "journey", "gantt"];

/// Why a source was not drawn.
#[derive(Debug, PartialEq)]
enum Fault {
    /// A line of it, counted from 1, that makes no sense.
    Line(usize, String),
    Kind(String),
    Large,
    Empty,
}

impl Fault {
    fn said(&self) -> String {
        match self {
            Self::Line(line, words) => {
                let words: String = words.trim().chars().take(60).collect();
                tr!("mermaid.line_was_not_understood", line = line, words = words)
            }
            Self::Kind(name) => {
                let name: String = name.chars().take(40).collect();
                tr!("mermaid.this_kind_is_not_drawn", name = name)
            }
            Self::Large => tr!("mermaid.the_diagram_is_too_large").into(),
            Self::Empty => tr!("mermaid.the_diagram_is_empty").into(),
        }
    }
}

type Read<T> = Result<T, Fault>;

/// Which way a diagram goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Way {
    #[default]
    Down,
    Up,
    Right,
    Left,
}

impl Way {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "TB" | "TD" | "v" => Self::Down,
            "BT" | "^" => Self::Up,
            "LR" | ">" => Self::Right,
            "RL" | "<" => Self::Left,
            _ => return None,
        })
    }

    /// Whether it goes across the page.
    fn level(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// The side of a box it leaves by, as a share of the box.
    fn out(self) -> P {
        match self {
            Self::Down => [0.0, 0.5],
            Self::Up => [0.0, -0.5],
            Self::Right => [0.5, 0.0],
            Self::Left => [-0.5, 0.0],
        }
    }
}

/// Colours somebody gave.
#[derive(Clone, Debug, Default, PartialEq)]
struct Paint {
    fill: Option<u32>,
    line: Option<u32>,
    words: Option<u32>,
}

impl Paint {
    /// What a list such as `fill:#fff,stroke:#333` says. What is not a colour is left out.
    fn read(&mut self, words: &str) {
        for one in words.split([',', ';']) {
            let Some((key, value)) = one.split_once(':') else {
                continue;
            };
            let color = color(value.trim());
            match key.trim() {
                "fill" => self.fill = color.or(self.fill),
                "stroke" => self.line = color.or(self.line),
                "color" => self.words = color.or(self.words),
                _ => {}
            }
        }
    }

    fn over(&mut self, other: &Self) {
        self.fill = other.fill.or(self.fill);
        self.line = other.line.or(self.line);
        self.words = other.words.or(self.words);
    }
}

fn color(words: &str) -> Option<u32> {
    let named = [
        ("white", 0xffffff),
        ("black", 0),
        ("red", 0xff0000),
        ("green", 0x008000),
        ("blue", 0x0000ff),
        ("yellow", 0xffff00),
        ("orange", 0xffa500),
        ("pink", 0xffc0cb),
        ("gray", 0x808080),
        ("grey", 0x808080),
        ("purple", 0x800080),
        ("lightblue", 0xadd8e6),
        ("lightgreen", 0x90ee90),
        ("lightgrey", 0xd3d3d3),
        ("lightgray", 0xd3d3d3),
    ];
    if let Some((_, rgb)) = named.iter().find(|(name, _)| *name == words) {
        return Some(*rgb);
    }
    let hex = words.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    match hex.len() {
        3 => {
            let one = u32::from_str_radix(hex, 16).ok()?;
            let twice = |v: u32| (v & 15) * 17;
            Some(twice(one >> 8) << 16 | twice(one >> 4) << 8 | twice(one))
        }
        6 => u32::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct Node {
    id: String,
    words: String,
    /// The id of its shape in the catalog. Empty for the table of a class.
    shape: &'static str,
    /// The rows of such a table: the name, what it has and what it does.
    rows: Vec<String>,
    group: Option<usize>,
    paint: Paint,
    link: Option<Link>,
    /// How large it is where words do not tell.
    size: Option<P>,
    /// It is as dark as the ink, like the point a state diagram begins at.
    solid: bool,
}

impl Node {
    fn new(id: &str, words: &str, shape: &'static str) -> Self {
        Self {
            id: id.into(),
            words: words.into(),
            shape,
            rows: Vec::new(),
            group: None,
            paint: Paint::default(),
            link: None,
            size: None,
            solid: false,
        }
    }
}

/// What an edge begins or ends at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum End {
    Node(usize),
    Group(usize),
}

#[derive(Clone, Debug)]
struct Edge {
    ends: [End; 2],
    words: String,
    heads: [Head; 2],
    dash: Dash,
    width: f64,
    /// It only keeps two things apart.
    unseen: bool,
    /// Over how many ranks it goes at least.
    long: usize,
}

#[derive(Clone, Debug)]
struct Group {
    id: String,
    words: String,
    parent: Option<usize>,
    way: Option<Way>,
    paint: Paint,
}

/// A diagram of nodes and edges.
#[derive(Clone, Debug, Default)]
struct Chart {
    way: Way,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    groups: Vec<Group>,
    /// The nodes by their ids, as large sources ask for them all the time.
    known: HashMap<String, usize>,
}

impl Chart {
    /// The node with an id. One that is new begins as a box that says its id.
    fn node(&mut self, id: &str, shape: &'static str, group: Option<usize>) -> usize {
        if let Some(at) = self.known.get(id) {
            return *at;
        }
        self.nodes.push(Node {
            group,
            ..Node::new(id, id, shape)
        });
        self.known.insert(id.into(), self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    /// Ids that name a group stand for it, wherever it was named.
    fn tidy(&mut self) {
        let groups: HashMap<&str, usize> =
            (self.groups.iter().enumerate()).map(|(i, g)| (g.id.as_str(), i)).collect();
        let stands: Vec<Option<usize>> =
            self.nodes.iter().map(|n| groups.get(n.id.as_str()).copied()).collect();
        if stands.iter().all(Option::is_none) {
            return;
        }
        let mut next = Vec::new();
        let mut places = vec![0; self.nodes.len()];
        for (i, node) in std::mem::take(&mut self.nodes).into_iter().enumerate() {
            if stands[i].is_none() {
                places[i] = next.len();
                next.push(node);
            }
        }
        self.nodes = next;
        self.known.clear();
        for edge in &mut self.edges {
            edge.ends = edge.ends.map(|end| match end {
                End::Node(i) => stands[i].map_or(End::Node(places[i]), End::Group),
                group => group,
            });
        }
    }

    fn depth(&self, mut group: Option<usize>) -> usize {
        let mut depth = 0;
        while let Some(g) = group {
            depth += 1;
            group = self.groups[g].parent;
        }
        depth
    }
}

/// The lines of a source that say something, with their numbers. Comments, settings and the part
/// before the diagram are left out.
fn lines(source: &str) -> Vec<(usize, &str)> {
    let mut all = Vec::new();
    let mut aside = false;
    let mut front = false;
    for (i, line) in source.lines().enumerate() {
        let mut line = line.trim();
        if line == "---" && all.is_empty() {
            front = !front;
            continue;
        }
        if aside || line.starts_with("%%{") {
            aside = !line.contains("}%%");
            line = line.split_once("}%%").map_or("", |(_, rest)| rest.trim());
        }
        if !front && !line.is_empty() && !line.starts_with("%%") {
            all.push((i + 1, line));
        }
    }
    all
}

fn first(line: &str) -> &str {
    line.split([' ', '\t', ';', ':']).next().unwrap_or(line)
}

/// Whether words from the clipboard are a diagram and not some text that begins like one.
pub fn looks(words: &str) -> bool {
    if words.len() > 1 << 20 {
        return false;
    }
    let lines = lines(words);
    let [(_, head), (_, next), ..] = lines[..] else {
        return false;
    };
    let kind = first(head);
    let rest = head[kind.len()..].trim().trim_end_matches(';');
    if !KINDS.contains(&kind) {
        return false;
    }
    match kind {
        "graph" => Way::named(rest).is_some(),
        "flowchart" => rest.is_empty() || Way::named(rest).is_some(),
        "pie" => rest.is_empty() && next.contains(':') || rest.starts_with("title"),
        _ if WORDS.contains(&kind) => {
            rest.is_empty() && ["title", "section", "dateFormat"].contains(&first(next))
        }
        _ => true,
    }
}

/// A source as objects around no place in particular. Where that does not work, it stays a block
/// of code and the words say why.
pub fn draw(source: &str) -> (Vec<Arc<Object>>, Option<String>) {
    match drawn(source) {
        Ok(all) => (all, None),
        Err(fault) => {
            let words = source.replace("\r\n", "\n").trim_end().to_owned();
            let mut body = TextBody::code(words, "mermaid", LETTERS);
            let frame = body.fit(&Frame::around([0.0, 0.0, 1.0, 1.0]));
            let code = Arc::new(Object::new(frame, Body::Text(body)));
            (vec![code], Some(fault.said()))
        }
    }
}

fn drawn(source: &str) -> Read<Vec<Arc<Object>>> {
    let lines = lines(source);
    let Some((number, head)) = lines.first().copied() else {
        return Err(Fault::Empty);
    };
    let mut chart = match first(head) {
        "graph" | "flowchart" | "flowchart-elk" => flow::read(&lines)?,
        "classDiagram" | "classDiagram-v2" => class::read(&lines)?,
        "stateDiagram" | "stateDiagram-v2" => state::read(&lines)?,
        "sequenceDiagram" => return sequence::draw(&lines),
        "mindmap" => return mindmap::draw(source, &lines),
        kind if KINDS.contains(&kind) => return Err(Fault::Kind(kind.into())),
        _ => return Err(Fault::Line(number, head.into())),
    };
    chart.tidy();
    if chart.nodes.is_empty() && chart.groups.is_empty() {
        return Err(Fault::Empty);
    }
    if chart.nodes.len() + chart.groups.len() > MOST_NODES || chart.edges.len() > MOST_EDGES {
        return Err(Fault::Large);
    }
    if (0..chart.groups.len()).any(|g| chart.depth(Some(g)) > DEEPEST) {
        return Err(Fault::Large);
    }
    built(&chart)
}

/// How words in a diagram look.
fn letters() -> text::Look {
    text::Look {
        size: LETTERS,
        padding: 6.0,
        ..shape::Look::default().text
    }
}

/// A shape with words in it, as large as they need. `at` is its middle.
fn boxed(node: &Node) -> (ShapeBody, P) {
    let entry = shape::entry(node.shape);
    let mut look = shape::Look {
        text: letters(),
        stroke_color: node.paint.line,
        ..shape::Look::default()
    };
    if node.solid || node.paint.fill.is_some() {
        (look.fill, look.color) = (Fill::Solid, node.paint.fill);
    }
    look.text.color = node.paint.words;
    let mut body = ShapeBody::new(entry, look);
    body.words.clone_from(&node.words);
    if entry.id == "ring" && !node.solid {
        body.values[0] = 10.0;
    }
    let size = node.size.unwrap_or_else(|| {
        let look = &body.look.text;
        let mut words = look.measure(&body.words, &body.parts, None);
        if words[0] > WIDEST {
            words = look.measure(&body.words, &body.parts, Some(WIDEST));
        }
        let [l, t, r, b] = entry.text;
        // Half a point more, so that what fits exactly does not break.
        let room = words.map(|v| v + 2.0 * look.padding + 0.5);
        let size = [
            (room[0] / (r - l)).max(72.0),
            (room[1] / (b - t)).max(44.0),
        ];
        if entry.id.contains("circle") || entry.id == "ring" {
            [size[0].max(size[1]); 2]
        } else {
            size
        }
    });
    (body, size.map(f64::ceil))
}

/// The table of a class.
fn table(node: &Node) -> (DataBody, P) {
    let mut look = data::Look {
        form: data::Form::Table,
        ..data::Look::default()
    };
    (look.header_row, look.header_col) = (true, false);
    let mut body = DataBody::new(look);
    let rows: Vec<Vec<String>> = node.rows.iter().map(|row| vec![row.clone()]).collect();
    let count = rows.len();
    body.put(rows);
    for row in 0..count {
        if let Some(cell) = body.cell_mut([row, 0]) {
            cell.align = Some(if row == 0 { AlignX::Center } else { AlignX::Left });
        }
    }
    let wide = body.natural().max(110.0);
    let frame = body.fit(&Frame::around([0.0, 0.0, wide, 1.0]));
    (body, frame.size)
}

/// The box around a group, which lets through what is below it.
fn holder(words: &str, paint: &Paint, rect: [f64; 4]) -> Object {
    let mut look = shape::Look {
        fill: Fill::Solid,
        color: paint.fill,
        fill_opacity: if paint.fill.is_some() { 60.0 } else { 5.0 },
        stroke_color: paint.line,
        width: 1.0,
        text: letters(),
        ..shape::Look::default()
    };
    look.text.down = AlignY::Top;
    look.text.weight = 600.0;
    look.text.padding = 0.0;
    look.text.color = paint.words;
    let mut body = ShapeBody::new(shape::entry("rounded"), look);
    body.radius = 8.0;
    body.words = words.into();
    Object::new(Frame::around(rect), Body::Shape(body))
}

fn built(chart: &Chart) -> Read<Vec<Arc<Object>>> {
    enum Made {
        Shape(ShapeBody),
        Table(DataBody),
    }
    let made: Vec<(Made, P)> = (chart.nodes.iter())
        .map(|node| {
            if node.shape.is_empty() {
                let (body, size) = table(node);
                (Made::Table(body), size)
            } else {
                let (body, size) = boxed(node);
                (Made::Shape(body), size)
            }
        })
        .collect();
    let sizes: Vec<P> = made.iter().map(|(_, size)| *size).collect();
    let label = letters();
    let words: Vec<P> = (chart.edges.iter())
        .map(|edge| match edge.words.is_empty() || edge.unseen {
            true => [0.0; 2],
            false => label.measure(&edge.words, &Default::default(), None),
        })
        .collect();
    let laid = layout::lay(chart, &sizes, &words)?;

    let mut all: Vec<Arc<Object>> = Vec::new();
    // Outer groups lie under the ones in them.
    let mut order: Vec<usize> = (0..chart.groups.len()).collect();
    order.sort_by_key(|g| chart.depth(Some(*g)));
    let mut group_ids = vec![0; chart.groups.len()];
    for g in order {
        let group = &chart.groups[g];
        let object = holder(&group.words, &group.paint, laid.groups[g]);
        group_ids[g] = object.id;
        all.push(Arc::new(object));
    }
    let mut node_ids = Vec::new();
    for (i, (body, size)) in made.into_iter().enumerate() {
        let frame = Frame {
            center: laid.nodes[i],
            size,
            ..Frame::default()
        };
        let body = match body {
            Made::Shape(body) => Body::Shape(body),
            Made::Table(body) => Body::Data(body),
        };
        let mut object = Object::new(frame, body);
        object.link.clone_from(&chart.nodes[i].link);
        node_ids.push(object.id);
        all.push(Arc::new(object));
    }

    let id = |end: End| match end {
        End::Node(i) => node_ids[i],
        End::Group(g) => group_ids[g],
    };
    let walls = shape::walls(&all[chart.groups.len()..]);
    let mut lines = Vec::new();
    for (i, edge) in chart.edges.iter().enumerate().filter(|(_, edge)| !edge.unseen) {
        let look = shape::Look {
            head_start: edge.heads[0],
            head_end: edge.heads[1],
            dash: edge.dash,
            width: edge.width,
            text: letters(),
            ..shape::Look::default()
        };
        let mut body = ShapeBody::new(shape::entry("elbow"), look);
        body.words.clone_from(&edge.words);
        let mut object = Object::new(Frame::default(), Body::Shape(body));
        let bind = |k: usize| {
            Some(Bind {
                object: id(edge.ends[k]),
                at: Some(laid.sides[i][k]),
            })
        };
        set_ends(&mut object, [[0.0; 2]; 2], [bind(0), bind(1)], &all, &walls);
        if let (Body::Shape(body), Some(at)) = (&mut object.body, laid.labels[i]) {
            let at = object.frame.to_local(at);
            let share = nearest(&body.track(object.frame.size), at);
            // Room for the head and the corner next to it.
            body.look.label_at = (share * 100.0).round().clamp(15.0, 85.0);
        }
        lines.push(Arc::new(object));
    }
    all.extend(lines);
    Ok(all)
}

#[cfg(test)]
mod tests;
