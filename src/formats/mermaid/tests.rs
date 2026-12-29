//! Checks what becomes of Mermaid diagrams, and that what cannot be read stays code.

use super::*;
use crate::object::shape::Form;

fn all(source: &str) -> Vec<Arc<Object>> {
    let (all, said) = draw(source);
    assert_eq!(said, None, "{source}");
    all
}

fn shape(o: &Object) -> Option<&ShapeBody> {
    match &o.body {
        Body::Shape(body) => Some(body),
        _ => None,
    }
}

/// The object that says this.
fn named<'a>(all: &'a [Arc<Object>], words: &str) -> &'a Object {
    let found = all.iter().find(|o| match &o.body {
        Body::Shape(body) => !body.entry.is_path() && body.words == words,
        Body::Data(body) => body.cell([0, 0]).is_some_and(|cell| cell.words == words),
        _ => false,
    });
    found.unwrap_or_else(|| panic!("nothing says {words}"))
}

/// The lines between things, as the words on them and what they hold on to.
fn joined(all: &[Arc<Object>]) -> Vec<(String, [u64; 2])> {
    let ends = |body: &ShapeBody| Some([body.binds[0]?.object, body.binds[1]?.object]);
    let lines = all.iter().filter_map(|o| shape(o));
    lines
        .filter(|body| matches!(body.entry.form, Form::Line(..)))
        .filter_map(|body| Some((body.words.clone(), ends(body)?)))
        .collect()
}

#[test]
fn a_flowchart_becomes_joined_shapes() {
    let all = all("flowchart TD\n  A[Start] --> B{Is it<br/>\"fine\"?}\n  B -->|Yes| C([Done]); B -- No --> A\n  \
         A -.-> D & E\n  style C fill:#f96,color:white");
    let (start, asks, done) = (named(&all, "Start"), named(&all, "Is it\n\"fine\"?"), named(&all, "Done"));
    assert_eq!(shape(asks).unwrap().entry.id, "flow-decision");
    assert_eq!(shape(done).unwrap().look.color, Some(0xff9966));
    let lines = joined(&all);
    assert_eq!(lines.len(), 5);
    assert!(lines.contains(&("Yes".into(), [asks.id, done.id])));
    assert!(lines.contains(&("No".into(), [asks.id, start.id])));
    assert!(start.frame.center[1] < asks.frame.center[1]);
    assert!(asks.frame.center[1] < done.frame.center[1]);
}

#[test]
fn nothing_lies_on_anything_else() {
    let all = all("graph LR\nsubgraph one [First]\na-->b\nend\nsubgraph two\nc==>d-->e\nend\none-->two\nb---->d\ne-->a");
    let nodes: Vec<_> = ["a", "b", "c", "d", "e"].map(|id| named(&all, id).frame.bounds(0.0)).into();
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            assert!(!crate::object::frame::overlap(*a, *b));
        }
    }
    let group = named(&all, "First").frame.bounds(0.0);
    assert!(nodes[..2].iter().all(|n| n[0] > group[0] && n[1] > group[1] && n[2] < group[2] && n[3] < group[3]));
    assert!(nodes[2..].iter().all(|n| !crate::object::frame::overlap(*n, group)));
    let one = named(&all, "First").id;
    assert!(joined(&all).contains(&(String::new(), [one, named(&all, "two").id])));
}

#[test]
fn classes_become_tables() {
    let all = all("classDiagram\nclass Animal {\n  <<abstract>>\n  +int age\n  +run() bool\n}\nAnimal <|-- Duck : is\n\
         Duck \"1\" o-- \"many\" Egg\nDuck : +List~int~ feathers");
    let table = |o: &Object| match &o.body {
        Body::Data(body) => (0..3).filter_map(|r| Some(body.cell([r, 0])?.words.clone())).collect::<Vec<_>>(),
        _ => panic!("no table"),
    };
    let animal = named(&all, "«abstract»\nAnimal");
    assert_eq!(table(animal)[1..], ["+int age", "+run() bool"]);
    assert_eq!(table(named(&all, "Duck"))[1], "+List<int> feathers");
    let lines = joined(&all);
    assert_eq!(lines[0], ("is".into(), [animal.id, named(&all, "Duck").id]));
    assert_eq!(lines[1].0, "1  many");
}

#[test]
fn states_go_inside_each_other() {
    let all = all("stateDiagram-v2\n[*] --> Idle\nIdle --> Busy : go\nstate Busy {\n  [*] --> Working\n  Working --> [*]\n}\n\
         Busy --> [*]\nnote right of Idle : waits\nstate \"Long name\" as L\nL --> Idle");
    let busy = named(&all, "Busy");
    let inside = named(&all, "Working").frame.center;
    assert!(busy.frame.contains(inside, 0.0));
    assert!(joined(&all).contains(&("go".into(), [named(&all, "Idle").id, busy.id])));
    named(&all, "Long name");
    named(&all, "waits");
}

#[test]
fn messages_hold_on_to_those_they_go_between() {
    let all = all("sequenceDiagram\nautonumber\nparticipant A as Ann\nactor B\nA->>+B: Hello: you\nloop Every day\n\
         B-->>-A: Hi\nend\nA->>A: thinks\nNote over A,B: done");
    let (a, b) = (named(&all, "Ann"), named(&all, "B"));
    let lines = joined(&all);
    assert!(lines.contains(&("1. Hello: you".into(), [a.id, b.id])));
    assert!(lines.contains(&("2. Hi".into(), [b.id, a.id])));
    let line = all.iter().find(|o| shape(o).is_some_and(|s| s.words == "1. Hello: you")).unwrap();
    let ends = crate::object::shape::ends(line).unwrap();
    assert!((ends[0][0] - a.frame.center[0]).abs() < 0.01);
    assert!((ends[0][1] - ends[1][1]).abs() < 0.01 && ends[0][1] > a.frame.bounds(0.0)[3]);
    named(&all, "loop Every day");
}

#[test]
fn what_is_not_understood_stays_code() {
    for (source, says) in [
        ("flowchart TD\nA --> B\nA -->", "3"),
        ("erDiagram\nA ||--o{ B : has", "erDiagram"),
        ("sequenceDiagram\nnonsense", "2"),
    ] {
        let (all, said) = draw(source);
        assert!(said.unwrap().contains(says));
        let [one] = &all[..] else { panic!("more than one") };
        assert!(matches!(&one.body, Body::Text(body) if body.words == source && body.lang.is_some()));
    }
}

#[test]
fn only_diagrams_look_like_diagrams() {
    assert!(looks("graph TD\nA-->B") && looks("---\ntitle: x\n---\nsequenceDiagram\nA->>B: x"));
    for plain in ["graph theory\nis fun", "timeline\nof events", "flowchart TD", "pie\nand cake"] {
        assert!(!looks(plain), "{plain}");
    }
}

/// Boards come from anywhere, so odd sources must neither hang nor crash.
#[test]
fn odd_sources_do_no_harm() {
    let chain: String = (0..400).map(|i| format!("n{i}-->n{}\nn{}-->n{i}\n", i + 1, i * 7 % 400)).collect();
    let deep = "subgraph x\n".repeat(40);
    for source in [
        format!("graph TD\n{chain}"),
        format!("graph TD\n{deep}"),
        "graph TD\nA-->A\nA[é\nB\"".into(),
        "graph TD\n\"\"".into(),
        "classDiagram\nclass {\n}".into(),
        "stateDiagram\n}\n".into(),
        "sequenceDiagram\nend\nelse".into(),
        "graph TD\nsubgraph a\nb\nend\na-->b\nb-->a".into(),
        String::new(),
    ] {
        assert!(!draw(&source).0.is_empty() || source.is_empty());
    }
}

#[test]
fn a_mind_map_hangs_together_as_it_is_moved_in() {
    let all = all("mindmap\n  root((The plan))\n    One\n      a[\"In (short)\"]\n      ::icon(fa fa-book)\n    b)Two(\n");
    let ids = ["The plan", "One", "In (short)", "Two"].map(|words| named(&all, words).id);
    let mut lines: Vec<[u64; 2]> = joined(&all).into_iter().map(|(_, ends)| ends).collect();
    lines.sort_by_key(|[_, to]| ids.iter().position(|id| id == to));
    assert_eq!(lines, [[ids[0], ids[1]], [ids[1], ids[2]], [ids[0], ids[3]]]);
    // A second middle makes no sense.
    assert!(draw("mindmap\n  One\n  Two").1.is_some());
}
