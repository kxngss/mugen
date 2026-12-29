//! A scene for each part of Mugen, which shows what it adds. Every part has one: the list has no
//! line for the rest, so a new part does not compile without its own.
//!
//! A scene begins on a new board with the part on. It must not reach outside of that board: it
//! presses nothing that writes a file, prints, opens a web page, plays a sound or keeps a setting.

use super::super::super::window::{open_at, tell};
use super::scene_objects::*;
use super::{Act, HAND, SMALL, Script, Spot};
use crate::app::features::{Part, on_and_off};
use crate::app::pomodoro;
use crate::app_settings::{Set, Tab, get};
use crate::canvas::Canvas;
use crate::file::prompts::BUTTON;
use crate::interface::{auto_hide, layout};
use crate::interface::pointers::Look;
use crate::interface::theme::area;
use crate::object::blend::Blend;
use crate::object::data::{Form, Stack};
use crate::object::graph::GraphBody;
use crate::object::ink::{Grain, Line, Tip};
use crate::object::math::Highlight;
use crate::object::shape::{Fill, Pattern, Ramp};
use crate::object::text::{Case, Overflow};
use crate::object::{Body, Object, shape as shapes};
use crate::math::solver::Task;
use crate::pages::layers::{self, Merge, panel};
use crate::pages::page_tint::Tint;
use crate::pages::paper::Model;
use crate::pages::{find, page_tint, pages_bar, present};
use crate::together::make_believe::{self, ADA, LIN};
use crate::together::rules::{Lead, Tally, Timer, Vote};
use crate::tools::math::{latex_editor, place_graph, solution_player};
use crate::tools::select::arrange::Action;
use crate::tools::tool_options::Tools;
use crate::tools::{
    EraserMode, Handles, Outline, Region, Tool, clipboard, code, components, copy_style,
    hide_objects, laser, link, mind_map,
};
use rune::Key;
use std::f64::consts::PI;
use std::sync::Arc;

fn all<const N: usize>(objects: [Object; N]) -> Vec<Arc<Object>> {
    objects.into_iter().map(Arc::new).collect()
}

/// Changes how a shape looks.
fn styled(object: &mut Object, act: impl FnOnce(&mut shapes::Look)) {
    if let Body::Shape(body) = &mut object.body {
        act(&mut body.look);
    }
}

/// Changes how words look.
fn lettered(object: &mut Object, act: impl FnOnce(&mut crate::object::text::Look)) {
    if let Body::Text(body) = &mut object.body {
        act(&mut body.look);
    }
}

fn pictured(object: &mut Object, act: impl FnOnce(&mut crate::object::image::Look)) {
    if let Body::Image(body) = &mut object.body {
        act(&mut body.look);
    }
}

/// Grows a chart to this share of its numbers.
fn charted(object: &mut Object, names: &[&str], lines: &[(&str, &[f64])], share: f64) {
    if let Body::Data(body) = &mut object.body {
        let grown: Vec<Vec<f64>> = (lines.iter())
            .map(|(_, all)| all.iter().map(|v| v * share).collect())
            .collect();
        let lines: Vec<(&str, &[f64])> = (lines.iter().zip(&grown))
            .map(|((name, _), all)| (*name, &all[..]))
            .collect();
        body.put(rows(names, &lines));
    }
}

const NAMES: [&str; 3] = ["2024", "2025", "2026"];
const NUMBERS: [(&str, &[f64]); 3] = [
    ("A", &[24.0, 38.0, 52.0]),
    ("B", &[40.0, 31.0, 46.0]),
    ("C", &[15.0, 27.0, 63.0]),
];

impl Script {
    /// Draws with what is in hand, along places of the page.
    fn stroke(&mut self, way: &[P], long: f64) {
        self.held(way, long);
        self.act(Act::Up);
        self.wait(0.2);
    }

    /// The same, and the button stays down.
    fn held(&mut self, way: &[P], long: f64) {
        let Some(first) = way.first() else { return };
        self.lead(Spot::World(first[0], first[1]));
        self.act(Act::Down);
        let each = long / way.len() as f64;
        for [x, y] in &way[1..] {
            self.act(Act::Lead(Spot::World(*x, *y), each));
            self.wait(each);
        }
    }

    /// Pulls from one place of the page to another.
    fn pull(&mut self, from: P, to: P) {
        self.stroke(&corners(&[from, to]), 0.7);
    }

    fn tap(&mut self, at: P) {
        self.lead(Spot::World(at[0], at[1]));
        self.press();
        self.wait(0.25);
    }

    fn take(&mut self, tool: Tool) {
        self.run(move |c, _| c.set_tool(tool));
    }

    fn empty(&mut self) {
        self.lay(Vec::new);
    }

    /// A line without the part, and one below it with what the part adds.
    fn brush(&mut self, size: f64, set: fn(&mut Tools)) {
        self.brushes(size, wave, set);
    }

    fn brushes(&mut self, size: f64, way: fn(f64) -> Vec<P>, set: fn(&mut Tools)) {
        self.empty();
        self.run(move |c, _| {
            let ink = &mut c.kit.now.ink;
            (ink.size, ink.color) = (size, Some(GREY));
        });
        self.stroke(&way(-100.0), 0.9);
        self.run(move |c, _| {
            c.kit.now.ink.color = Some(BLUE);
            set(&mut c.kit.now);
        });
        self.stroke(&way(40.0), 1.3);
    }

    /// Lets the tool of the board draw these shapes one after another.
    fn shapes(&mut self, ids: &[&'static str], fill: bool) {
        self.empty();
        self.take(Tool::Shapes);
        let colors = [BLUE, ORANGE, GREEN, RED];
        let each = 560.0 / ids.len() as f64;
        for (i, id) in ids.iter().enumerate() {
            let (id, color) = (*id, colors[i % colors.len()]);
            self.run(move |c, _| {
                let shapes = &mut c.kit.now.shapes;
                (shapes.kind, shapes.then_select) = (id.into(), false);
                (shapes.look.color, shapes.look.stroke_color) = (Some(color), Some(color));
                shapes.look.fill = if fill { Fill::Solid } else { Fill::None };
                shapes.look.width = 5.0;
            });
            let left = -280.0 + each * i as f64;
            let side = (each - 40.0).min(140.0);
            self.pull([left + 20.0, -100.0], [left + 20.0 + side, -100.0 + side]);
        }
    }

    /// Goes through papers, and writes on each.
    fn papers(&mut self, models: &[Model]) {
        self.empty();
        for model in models {
            let model = *model;
            self.run(move |c, _| {
                let mut paper = *c.paper();
                (paper.model, paper.cell) = (model, model.usual(paper.dpi));
                c.set_paper(paper);
            });
            self.wait(0.7);
            self.run(|c, _| c.kit.now.ink.color = Some(BLUE));
            self.stroke(&wave(-20.0), 0.7);
            self.wait(0.5);
            self.empty();
        }
    }

    /// Goes to an area of the settings on the board.
    fn area(&mut self, tab: Tab, set: Option<Set>) {
        self.run(move |c, tx| open_at(c, tab, set, tx));
        self.wait(1.2);
    }

    /// Opens the window for exporting, with something in it to look at.
    fn exports(&mut self) {
        self.run(crate::export::open);
        self.wait(1.3);
    }

    /// Ada and the user are on a board together.
    fn together(&mut self) {
        self.wait(0.1);
        self.run(|c, _| make_believe::gather(c));
        self.wait(0.6);
    }

    /// A formula is solved step by step.
    pub(super) fn solve(&mut self) {
        self.lay(|| all([formula("2x+3=11", [0.0, -60.0], 44.0)]));
        self.wait(0.6);
        self.run(|c, tx| {
            if let Some(object) = c.objects().last().cloned() {
                solution_player::start(c, &object, Task::Solve("x".into()), tx);
            }
        });
        self.wait(9.0 / get(Set::SolveSpeed).max(0.25));
        self.run(|c, _| {
            solution_player::close(c);
        });
    }

    /// Words in a box that lets what they look like be changed.
    fn title(&mut self, size: f64) {
        self.lay(move || all([words("Mugen", [0.0, -20.0], size)]));
        self.wait(0.7);
    }

    fn sheets(&mut self) {
        self.click("show-pages");
        self.wait(0.8);
    }

    /// Unfolds the layers, wherever the user has them folded.
    fn stack(&mut self) {
        self.set(Set::LayersPanel, 1.0);
        self.wait(0.4);
        self.run(|c, _| {
            let window = c.viewport();
            panel::placement::lay(c, (false, None), window);
        });
        self.wait(0.8);
    }

    fn data(&mut self, form: Form) {
        self.lay(move || {
            let mut one = chart(form, rows(&NAMES, &NUMBERS), [0.0, -20.0], [480.0, 270.0]);
            charted(&mut one, &NAMES, &NUMBERS, 0.05);
            all([one])
        });
        self.wait(0.3);
        self.morph(0, 1.2, |o, t| charted(o, &NAMES, &NUMBERS, 0.05 + 0.95 * t));
        self.wait(1.0);
    }

    /// Makes another kind of chart of the same numbers.
    fn reform(&mut self, act: fn(&mut crate::object::data::Look)) {
        self.change(0, move |o| {
            if let Body::Data(body) = &mut o.body {
                act(&mut body.look);
            }
        });
        self.wait(1.5);
    }

    /// Shows what `part` adds.
    pub(super) fn part(&mut self, part: Part) {
        use Part::*;
        // The bars are where the scenes look for them, whatever the user has.
        self.set(Set::HideTools, 0.0);
        self.run(|c, _| c.sidebar = pages_bar::Sidebar::new(false));
        match part {
            BrushTip => self.brush(26.0, |tools| {
                (tools.ink.tip, tools.ink.roundness, tools.ink.angle) = (Tip::Square, 14.0, -45.0);
            }),
            BrushFlow => self.brush(38.0, |tools| {
                (tools.ink.hardness, tools.ink.flow) = (5.0, 30.0);
            }),
            BrushSmoothing => self.brushes(7.0, shaky, |tools| tools.pencil.smoothing = 85.0),
            BrushPressure => {
                self.empty();
                self.run(|c, _| {
                    let ink = &mut c.kit.now.ink;
                    (ink.size, ink.color, ink.pressure) = (30.0, Some(BLUE), 100.0);
                });
                for y in [-90.0, 50.0] {
                    let way = wave(y);
                    self.act(Act::Force(0.05));
                    self.lead(Spot::World(way[0][0], way[0][1]));
                    self.act(Act::Down);
                    for (i, [x, y]) in way.iter().enumerate() {
                        let share = i as f32 / way.len() as f32;
                        self.act(Act::Force(0.05 + 0.95 * (share * 9.0).sin().abs()));
                        self.act(Act::Lead(Spot::World(*x, *y), 0.035));
                        self.wait(0.035);
                    }
                    self.act(Act::Up);
                    self.wait(0.3);
                }
            }
            BrushTaper => self.brush(22.0, |tools| {
                (tools.ink.taper_in, tools.ink.taper_out) = (260.0, 260.0);
            }),
            BrushTexture => self.brush(32.0, |tools| {
                (tools.ink.grain, tools.ink.grain_strength) = (Grain::Chalk, 95.0);
            }),
            BrushDabs => self.brush(20.0, |tools| {
                let ink = &mut tools.ink;
                (ink.spacing, ink.scatter, ink.size_jitter) = (110.0, 90.0, 70.0);
            }),
            BrushDashes => {
                self.brush(8.0, |tools| tools.ink.line = Line::Dashed);
                self.run(|c, _| {
                    (c.kit.now.ink.line, c.kit.now.ink.color) = (Line::Dotted, Some(ORANGE));
                });
                self.stroke(&corners(&[[-250.0, 125.0], [250.0, 125.0]]), 0.6);
            }
            BrushSteps => {
                let end = |i: usize| {
                    let turn = -(i as f64) * PI / 12.0;
                    [-120.0 + 260.0 * turn.cos(), 100.0 + 260.0 * turn.sin()]
                };
                self.lay(move || {
                    let rays = (0..=6).map(|i| {
                        let way = corners(&[[-120.0, 100.0], end(i)]);
                        Arc::new(line(&way, GREY, |look| {
                            (look.size, look.opacity) = (1.5, 45.0);
                        }))
                    });
                    rays.collect()
                });
                self.lead(Spot::World(end(0)[0], end(0)[1]));
                for i in (0..=6).chain((0..6).rev()) {
                    let to = end(i);
                    self.act(Act::Lead(Spot::World(to[0], to[1]), 0.16));
                    self.run(move |c, _| {
                        let mut all = c.objects().to_vec();
                        all.truncate(7);
                        lay(c, all);
                        let way = corners(&[[-120.0, 100.0], to]);
                        add(c, line(&way, BLUE, |look| look.size = 7.0));
                    });
                    self.wait(0.3);
                }
            }
            CleanShapes => {
                self.empty();
                self.run(|c, _| {
                    (c.kit.now.ink.size, c.kit.now.ink.color) = (6.0, Some(BLUE));
                    c.kit.now.pencil.neaten = true;
                });
                let square = [
                    [40.0, -80.0],
                    [204.0, -90.0],
                    [212.0, 62.0],
                    [46.0, 70.0],
                    [40.0, -78.0],
                ];
                for way in [ring([-140.0, -10.0], [90.0, 86.0], 0.05), corners(&square)] {
                    self.held(&way, 1.0);
                    // It is recognized while the hand rests.
                    self.wait(1.2);
                    self.act(Act::Up);
                    self.wait(0.4);
                }
            }
            EraseStrokes => {
                self.rub(EraserMode::Stroke, 14.0);
                self.stroke(&corners(&[[-280.0, 40.0], [60.0, 50.0], [210.0, -80.0]]), 1.6);
            }
            EraseObjects => {
                self.lay(|| {
                    all([
                        shape("rounded", [-190.0, -30.0], [130.0, 110.0], BLUE),
                        words("Mugen", [0.0, -30.0], 38.0),
                        shape("star", [190.0, -30.0], [130.0, 130.0], ORANGE),
                    ])
                });
                self.rub(EraserMode::Object, 14.0);
                self.stroke(&corners(&[[-290.0, 30.0], [290.0, -50.0]]), 1.7);
            }
            EraseAreas => {
                self.rub(EraserMode::Area, 14.0);
                self.run(|c, _| c.kit.now.eraser.region = Region::Lasso);
                self.stroke(&ring([180.0, 20.0], [100.0, 135.0], 0.03), 1.5);
            }
            EraserTip => {
                self.lay(|| {
                    let lines = [-90.0, -50.0, -10.0, 30.0, 70.0];
                    let line = |y| line(&corners(&[[-260.0, y], [260.0, y]]), BLUE, |l| l.size = 30.0);
                    lines.map(line).map(Arc::new).into()
                });
                self.rub(EraserMode::Pixel, 60.0);
                self.stroke(&corners(&[[-190.0, -130.0], [-110.0, 110.0]]), 0.8);
                self.run(|c, _| {
                    let look = &mut c.kit.now.eraser.look;
                    (look.hardness, look.flow) = (0.0, 35.0);
                });
                self.stroke(&corners(&[[-40.0, -130.0], [40.0, 110.0]]), 0.8);
                self.run(|c, _| {
                    let look = &mut c.kit.now.eraser.look;
                    (look.hardness, look.flow) = (100.0, 100.0);
                    (look.tip, look.roundness, look.angle) = (Tip::Square, 25.0, 0.0);
                });
                self.stroke(&corners(&[[120.0, -130.0], [200.0, 110.0]]), 0.8);
            }
            EraserFilter => {
                self.lay(|| {
                    all([
                        line(&shaky(-20.0), ORANGE, |look| look.size = 9.0),
                        line(&wave(-20.0), BLUE, |look| look.size = 9.0),
                        words("Mugen", [0.0, -20.0], 56.0),
                    ])
                });
                self.rub(EraserMode::Object, 20.0);
                self.run(|c, _| c.kit.now.eraser.on.text = false);
                self.stroke(&corners(&[[-280.0, -40.0], [280.0, 0.0]]), 1.6);
            }
            Polygons => self.shapes(&["pentagon", "hexagon", "octagon"], true),
            Stars => self.shapes(&["star", "star-8", "burst"], true),
            Flowchart => self.shapes(&["flow-process", "flow-decision", "flow-data"], true),
            Callouts => self.shapes(&["speech-round", "thought", "shout"], true),
            Brackets => self.shapes(&["braces", "brackets", "parens"], false),
            Symbols => self.shapes(&["heart", "cloud", "lightning", "sun"], true),
            Gradients => {
                self.lay(|| {
                    all([
                        shape("rounded", [-130.0, -20.0], [220.0, 180.0], BLUE),
                        shape("circle", [140.0, -20.0], [180.0, 180.0], ORANGE),
                    ])
                });
                self.wait(0.8);
                self.change(0, |o| {
                    styled(o, |look| {
                        (look.fill, look.color2, look.ramp_angle) = (Fill::Gradient, Some(RED), 0.0);
                    });
                });
                self.change(1, |o| {
                    styled(o, |look| {
                        (look.fill, look.ramp) = (Fill::Gradient, Ramp::Radial);
                        look.color2 = Some(YELLOW);
                    });
                });
                self.wait(0.5);
                self.morph(0, 1.8, |o, t| styled(o, |look| look.ramp_angle = 180.0 * t));
                self.morph(1, 1.2, |o, t| styled(o, |look| look.balance = 50.0 - 35.0 * t));
            }
            Patterns => {
                self.lay(|| all([shape("rounded", [0.0, -20.0], [340.0, 200.0], BLUE)]));
                self.wait(0.6);
                let patterns = [
                    Pattern::Lines,
                    Pattern::Cross,
                    Pattern::Dots,
                    Pattern::Checks,
                    Pattern::Zigzag,
                    Pattern::Waves,
                    Pattern::Bricks,
                ];
                for pattern in patterns {
                    self.change(0, move |o| {
                        styled(o, |look| {
                            (look.fill, look.pattern) = (Fill::Pattern, pattern);
                            (look.pattern_color, look.pattern_back) = (Some(WHITE), true);
                            (look.pattern_gap, look.pattern_weight) = (18.0, 3.0);
                        });
                    });
                    self.wait(0.7);
                }
            }
            Shadows => {
                self.lay(|| {
                    all([
                        shape("rounded", [-120.0, -20.0], [200.0, 150.0], BLUE),
                        shape("star", [140.0, -20.0], [170.0, 170.0], YELLOW),
                    ])
                });
                self.wait(0.6);
                for i in [0, 1] {
                    self.morph(i, 1.1, |o, t| {
                        styled(o, |look| {
                            (look.shadow, look.shadow_opacity) = (true, 70.0);
                            (look.shadow_blur, look.shadow_y) = (34.0 * t, 22.0 * t);
                        });
                    });
                }
            }
            BlendModes => {
                self.lay(|| {
                    all([
                        shape("circle", [-60.0, -60.0], [180.0, 180.0], RED),
                        shape("circle", [60.0, -60.0], [180.0, 180.0], GREEN),
                        shape("circle", [0.0, 40.0], [180.0, 180.0], BLUE),
                    ])
                });
                self.wait(0.8);
                // The others leave little to see on light paper.
                for blend in [Blend::Multiply, Blend::Darken, Blend::HardLight] {
                    for i in 0..3 {
                        self.change(i, move |o| styled(o, |look| look.blend = blend));
                    }
                    self.wait(1.1);
                }
            }
            LetterOutlines => {
                self.title(110.0);
                self.morph(0, 1.2, |o, t| {
                    lettered(o, |look| {
                        (look.outline, look.outline_color) = (6.0 * t, Some(ORANGE));
                    });
                });
            }
            Transparency => {
                self.lay(|| {
                    all([
                        picture([0.0, -20.0], [360.0, 230.0]),
                        shape("circle", [60.0, -20.0], [190.0, 190.0], RED),
                    ])
                });
                self.wait(0.7);
                self.morph(1, 1.2, |o, t| styled(o, |look| look.opacity = 100.0 - 80.0 * t));
                self.wait(0.5);
                self.morph(1, 1.0, |o, t| styled(o, |look| look.opacity = 20.0 + 45.0 * t));
            }
            TextSpacing => {
                self.lay(|| all([words("Mugen\nMugen", [0.0, -20.0], 60.0)]));
                self.wait(0.6);
                self.morph(0, 1.1, |o, t| lettered(o, |look| look.letter_gap = 30.0 * t));
                self.wait(0.4);
                self.morph(0, 1.1, |o, t| lettered(o, |look| look.line_gap = 130.0 + 70.0 * t));
            }
            LetterCase => {
                self.lay(|| {
                    let name = format!("{} & {}", Tool::Pencil.name(), Tool::Eraser.name());
                    all([words(name, [0.0, -20.0], 48.0)])
                });
                self.wait(0.7);
                for case in [Case::Upper, Case::Lower, Case::Title, Case::Sentence] {
                    self.change(0, move |o| lettered(o, |look| look.case = case));
                    self.wait(1.0);
                }
            }
            TextBoxes => {
                self.lay(|| {
                    let names = Tool::ALL.map(|tool| tool.name()).join(" · ");
                    all([boxed(names, [0.0, -20.0], [420.0, 150.0], 30.0)])
                });
                self.wait(0.7);
                for overflow in [Overflow::Clip, Overflow::Ellipsis, Overflow::Shrink] {
                    self.change(0, move |o| lettered(o, |look| look.overflow = overflow));
                    self.morph(0, 0.8, |o, t| o.frame.size = [420.0 - 220.0 * t, 150.0 - 50.0 * t]);
                    self.wait(0.7);
                    self.morph(0, 0.5, |o, t| o.frame.size = [200.0 + 220.0 * t, 100.0 + 50.0 * t]);
                }
            }
            TextBackdrop => {
                self.title(64.0);
                self.morph(0, 1.2, |o, t| {
                    lettered(o, |look| {
                        (look.fill, look.fill_color) = (true, Some(BLUE));
                        (look.fill_opacity, look.color) = (100.0, Some(WHITE));
                        (look.padding, look.radius) = (30.0 * t, 26.0 * t);
                    });
                });
                self.morph(0, 0.7, |o, t| {
                    lettered(o, |look| {
                        (look.border, look.border_color) = (5.0 * t, Some(YELLOW));
                    });
                });
            }
            TextRotation => {
                self.title(80.0);
                for (from, to) in [(0.0, -30.0), (-30.0, 90.0), (90.0, 0.0)] {
                    self.morph(0, 1.0, move |o, t| {
                        let angle = from + (to - from) * t;
                        o.frame.angle = f64::to_radians(angle);
                    });
                    self.wait(0.4);
                }
            }
            PictureAdjust => {
                self.lay(|| all([picture([0.0, -20.0], [420.0, 270.0])]));
                self.wait(0.7);
                self.morph(0, 0.9, |o, t| pictured(o, |look| look.warmth = 70.0 * t));
                self.morph(0, 0.9, |o, t| pictured(o, |look| look.brightness = 25.0 * t));
                self.morph(0, 1.0, |o, t| {
                    pictured(o, |look| look.saturation = -100.0 * t);
                });
                self.wait(0.6);
                self.change(0, |o| pictured(o, |look| look.invert = true));
                self.wait(0.8);
            }
            PictureFrame => {
                self.lay(|| all([picture([0.0, -20.0], [400.0, 260.0])]));
                self.wait(0.7);
                self.morph(0, 0.9, |o, t| pictured(o, |look| look.radius = 60.0 * t));
                self.morph(0, 0.8, |o, t| {
                    pictured(o, |look| {
                        (look.border, look.border_color) = (10.0 * t, Some(ORANGE));
                    });
                });
                self.morph(0, 0.8, |o, t| {
                    pictured(o, |look| {
                        (look.shadow, look.shadow_opacity) = (true, 60.0);
                        (look.shadow_blur, look.shadow_y) = (30.0 * t, 16.0 * t);
                    });
                });
            }
            CopyLook => {
                self.lay(|| {
                    let mut fine = shape("rounded", [-150.0, -20.0], [170.0, 130.0], ORANGE);
                    styled(&mut fine, |look| {
                        (look.fill, look.color2) = (Fill::Gradient, Some(RED));
                        (look.stroke, look.stroke_color, look.width) = (true, Some(YELLOW), 7.0);
                        (look.shadow, look.shadow_opacity) = (true, 60.0);
                    });
                    all([fine, shape("star", [150.0, -20.0], [170.0, 170.0], GREY)])
                });
                self.take(Tool::Select);
                self.tap([-150.0, -20.0]);
                self.run(|c, _| copy_style::copy(c));
                self.wait(0.7);
                self.tap([150.0, -20.0]);
                self.run(|c, _| copy_style::give(c));
            }
            ToolPresets => {
                self.lead(Spot::Key(Tool::Pencil.key()));
                self.run(|c, _| {
                    let ink = &mut c.kit.now.ink;
                    (ink.size, ink.color, ink.opacity) = (24.0, Some(YELLOW), 60.0);
                    crate::toolbar::panel::toggle(c, Tool::Pencil);
                });
                self.wait(1.1);
                self.click("preset-save");
                self.wait(0.5);
                self.typing("Mugen");
                self.click("preset-keep");
            }
            FavoriteShapes => {
                self.lead(Spot::Key(Tool::Shapes.key()));
                self.run(|c, _| {
                    crate::toolbar::panel::toggle(c, Tool::Shapes);
                    c.dock.unfold(Tool::Shapes, Some("Shape"));
                });
                self.wait(1.1);
                self.reach("shape-Basic shapes-circle-love");
                self.wait(0.4);
                // The favourites are above all others.
                self.run(|_, tx| tx.scroll_into_view("shape-Favourites-circle"));
                self.wait(0.6);
            }
            LayersPanel => {
                self.stack();
                let first = |c: &Canvas| format!("eye-{}", c.stack().all[0].id);
                self.lead(Spot::Find(first));
                for _ in 0..2 {
                    self.press();
                    self.wait(1.0);
                }
            }
            LayerBlending => {
                self.stack();
                self.tween(1.3, |c, t| {
                    let id = c.stack().active;
                    layers::change(c, id, |layer| layer.opacity = 100.0 - 75.0 * t);
                });
                self.wait(0.6);
                self.run(|c, _| {
                    let id = c.stack().active;
                    layers::change(c, id, |layer| {
                        (layer.opacity, layer.blend) = (100.0, Blend::Multiply);
                    });
                });
                self.wait(0.8);
            }
            LayerMerging => {
                self.stack();
                self.wait(0.6);
                self.run(|c, _| Merge::Down.run(c));
                self.wait(0.8);
            }
            Aligning => {
                self.lay(|| {
                    all([
                        shape("rounded", [-210.0, -100.0], [110.0, 80.0], BLUE),
                        shape("circle", [-90.0, 60.0], [90.0, 90.0], ORANGE),
                        shape("star", [200.0, -40.0], [110.0, 110.0], GREEN),
                    ])
                });
                self.take(Tool::Select);
                self.pull([-300.0, -170.0], [290.0, 130.0]);
                for action in [Action::Middle, Action::SpreadX, Action::Bottom] {
                    self.wait(0.7);
                    self.run(move |c, _| action.run(c));
                }
            }
            ExactPlace => {
                self.lay(|| all([shape("rounded", [-120.0, -40.0], [170.0, 120.0], BLUE)]));
                self.take(Tool::Select);
                self.run(|c, _| c.kit.now.select.readout = true);
                self.tap([-120.0, -40.0]);
                self.held(&corners(&[[-120.0, -40.0], [90.0, 0.0]]), 1.4);
                self.wait(0.7);
                self.act(Act::Up);
                self.run(|c, _| {
                    let ids = c.selection.clone();
                    crate::toolbar::panel::toggle(c, Tool::Select);
                    c.dock.unfold(Tool::Select, Some("Position and size"));
                    c.selection = ids;
                });
                self.wait(1.0);
            }
            Snapping => {
                self.lay(|| {
                    all([
                        shape("rounded", [-150.0, -60.0], [170.0, 110.0], BLUE),
                        shape("rounded", [150.0, 60.0], [170.0, 110.0], ORANGE),
                    ])
                });
                self.take(Tool::Select);
                self.run(|c, _| {
                    let select = &mut c.kit.now.select;
                    (select.snap, select.guides, select.snap_reach) = (true, true, 12.0);
                });
                self.tap([150.0, 60.0]);
                self.held(&corners(&[[150.0, 60.0], [120.0, -20.0], [90.0, -55.0]]), 1.6);
                self.wait(0.6);
                self.act(Act::Lead(Spot::World(-146.0, 90.0), 1.0));
                self.wait(1.5);
                self.act(Act::Up);
            }
            Lasso => {
                self.take(Tool::Select);
                self.run(|c, _| c.kit.now.select.region = Region::Lasso);
                self.stroke(&ring([180.0, 20.0], [105.0, 140.0], 0.04), 1.6);
                self.wait(0.4);
                self.pull([180.0, 40.0], [120.0, 10.0]);
            }
            SelectFilter => {
                self.lay(|| {
                    all([
                        line(&wave(-20.0), GREY, |look| look.size = 8.0),
                        shape("rounded", [-140.0, -20.0], [130.0, 100.0], BLUE),
                        shape("star", [140.0, -20.0], [130.0, 130.0], ORANGE),
                    ])
                });
                self.take(Tool::Select);
                self.run(|c, _| c.kit.now.select.on.ink = false);
                self.pull([-300.0, -140.0], [300.0, 110.0]);
                self.wait(0.4);
                self.pull([-140.0, -20.0], [-140.0, 40.0]);
            }
            SelectLook => {
                self.lay(|| all([shape("rounded", [0.0, -20.0], [260.0, 160.0], BLUE)]));
                self.take(Tool::Select);
                self.tap([0.0, -20.0]);
                self.wait(0.5);
                self.run(|c, _| {
                    let select = &mut c.kit.now.select;
                    (select.handles, select.outline) = (Handles::Round, Outline::Dashed);
                    select.accent = Some(ORANGE);
                });
                self.tween(1.0, |c, t| {
                    let select = &mut c.kit.now.select;
                    (select.handle, select.weight) = (8.0 + 10.0 * t, 1.0 + 2.5 * t);
                });
            }
            OwnComponents => {
                // The list of components covers the left of the board.
                self.lay(|| {
                    all([
                        shape("rounded", [40.0, -100.0], [150.0, 90.0], BLUE),
                        shape("circle", [100.0, -70.0], [60.0, 60.0], YELLOW),
                    ])
                });
                self.take(Tool::Select);
                self.pull([-60.0, -180.0], [180.0, 0.0]);
                self.run(|c, _| components::pretend(c));
                self.wait(1.1);
                self.lead(Spot::Key("component-clip"));
                self.drag(&[Spot::World(150.0, 40.0), Spot::World(210.0, 80.0)], 0.6);
            }
            WebLinks => {
                self.linked();
                self.typing("example.com");
                self.click("link-give");
                self.wait(0.5);
                self.badge();
            }
            PageLinks => {
                self.linked();
                self.lead(Spot::Find(|c| format!("link-page-{}", c.pages()[1].id)));
                self.press();
                self.wait(0.9);
                self.badge();
                self.press();
                self.wait(0.8);
            }
            ReplaceHere => {
                self.replacing();
                for _ in 0..2 {
                    self.click("find-replace");
                    self.wait(0.6);
                }
            }
            ReplaceAll => {
                self.replacing();
                self.click("find-replace-all");
                self.wait(0.6);
            }
            Palette => {
                self.wait(0.4);
                self.run(crate::commands::command_palette::open);
                self.wait(0.8);
                self.typing(Tool::Eraser.name());
                self.wait(0.6);
                self.key(Key::Enter);
            }
            GraphPaper => self.papers(&[Model::Graph, Model::Cross]),
            AnglePaper => self.papers(&[Model::Isometric, Model::Polar]),
            ChemistryPaper => self.papers(&[Model::Hexagons, Model::Pentagons]),
            WritingPaper => self.papers(&[
                Model::Notebook,
                Model::Cornell,
                Model::Handwriting,
                Model::Calligraphy,
            ]),
            MusicPaper => self.papers(&[Model::Music]),
            PageSize => {
                self.wait(0.5);
                // A5, A4, and back to an endless page.
                for format in [3, 2] {
                    self.run(move |c, _| {
                        let mut paper = *c.paper();
                        paper.infinite = false;
                        paper.set_format(format);
                        c.set_paper(paper);
                        c.zoom_to_fit(c.viewport());
                    });
                    self.wait(1.4);
                }
                self.run(|c, _| {
                    let mut paper = *c.paper();
                    paper.size.swap(0, 1);
                    c.set_paper(paper);
                    c.zoom_to_fit(c.viewport());
                });
                self.wait(0.8);
            }
            Resolution => {
                self.run(|c, _| {
                    let mut paper = *c.paper();
                    (paper.infinite, paper.model) = (false, Model::Grid);
                    paper.set_format(3);
                    c.set_paper(paper);
                    c.zoom_to_fit(c.viewport());
                });
                self.page_settings();
                self.reach("dpi");
                self.wait(0.5);
                self.reach("dpi-300");
                self.run(|c, _| c.zoom_to_fit(c.viewport()));
                self.wait(0.7);
            }
            PaperPresets => {
                self.page_settings();
                for key in ["starter-midnight", "starter-chemistry"] {
                    self.reach("presets");
                    self.wait(0.5);
                    self.reach(key);
                    self.wait(0.9);
                }
            }
            Overview => {
                self.sheets();
                self.click("all-pages");
                self.wait(1.1);
                self.lead(Spot::Find(|c| format!("overview-page-{}", c.pages()[1].id)));
                self.press();
                self.wait(0.8);
            }
            PageColors => {
                self.sheets();
                self.run(pages_bar::pick_color);
                self.wait(0.7);
                self.lead(Spot::Find(|_| page_tint::key(Tint::Orange)));
                self.press();
                self.wait(0.9);
                self.run(|c, _| {
                    let id = c.pages()[1].id;
                    c.tint_page(id, Tint::Teal);
                });
                self.wait(0.6);
            }
            ClearPages => {
                self.click(BUTTON);
                self.wait(0.5);
                for group in ["menu-canvas", "menu-clear"] {
                    self.lead(Spot::Key(group));
                    self.wait(0.6);
                }
                self.click("menu-clear-this");
                self.wait(1.4);
            }
            SplitBeside => self.splits(true),
            SplitBelow => self.splits(false),
            TypedMath => {
                self.empty();
                self.run(|c, tx| latex_editor::open(c, latex_editor::For::New(None), tx));
                self.wait(0.8);
                self.typing(r"\frac{a+b}{2}=\sqrt{x}");
                self.wait(0.5);
                self.click("math-place");
                self.wait(0.6);
            }
            HandMath => {
                self.written();
                self.wait(0.4);
                self.run(|c, _| lay(c, all([formula("x^2+1", [0.0, -20.0], 90.0)])));
            }
            ReadMath => {
                self.lay(|| {
                    let ways = letters().into_iter();
                    ways.map(|way| Arc::new(line(&way, BLUE, |look| look.size = 7.0))).collect()
                });
                self.take(Tool::Select);
                self.wait(0.5);
                self.pull([-230.0, -130.0], [230.0, 90.0]);
                self.wait(0.6);
                self.run(|c, _| {
                    c.selection.clear();
                    lay(c, all([formula("x^2+1", [0.0, -20.0], 90.0)]));
                });
            }
            SolveMath => {
                self.set(Set::SolvePlays, 1.0);
                self.solve();
            }
            Graphs => {
                self.lay(|| all([formula("y=a x^2-2", [-230.0, -20.0], 26.0)]));
                self.wait(0.7);
                self.run(|c, _| {
                    if let Some(object) = c.objects().last().cloned() {
                        place_graph::show(c, &object, Form::Line, &[("a".into(), 0.2)]);
                    }
                });
                self.wait(1.0);
                self.morph(1, 1.8, |o, t| {
                    if let Body::Graph(body) = &mut o.body {
                        let a = ((0.2 + 0.8 * t) * 20.0).round() / 20.0;
                        GraphBody::give(body, "a", a);
                    }
                });
            }
            MathLetters => {
                self.lay(|| all([formula("E=m c^2", [0.0, -20.0], 100.0)]));
                self.wait(0.7);
                for (letter, color) in [("E", ORANGE), ("m", GREEN), ("c", BLUE)] {
                    self.change(0, move |o| {
                        if let Body::Math(body) = &mut o.body {
                            body.highlights.push(Highlight {
                                letter: letter.into(),
                                color,
                            });
                        }
                    });
                    self.wait(0.8);
                }
            }
            MathCommands => {
                self.empty();
                self.run(|c, tx| {
                    c.kit.now.math.latex.macros = r"\half = \frac{1}{2}".into();
                    latex_editor::open(c, latex_editor::For::New(None), tx);
                });
                self.wait(0.8);
                self.typing(r"\half + \half = 1");
                self.wait(0.6);
                self.click("math-place");
                self.wait(0.6);
            }
            Tables => {
                self.lay(|| {
                    let blank = vec![vec![String::new(); 4]; 4];
                    all([chart(Form::Table, blank, [0.0, -20.0], [480.0, 200.0])])
                });
                self.wait(0.5);
                let filled = rows(&NAMES, &NUMBERS);
                for shown in 2..=16 {
                    let mut now = filled.clone();
                    for (i, cell) in now.iter_mut().flatten().enumerate() {
                        if i >= shown {
                            cell.clear();
                        }
                    }
                    self.change(0, move |o| {
                        if let Body::Data(body) = &mut o.body {
                            body.put(now.clone());
                        }
                    });
                    self.wait(0.14);
                }
            }
            BarCharts => {
                self.data(Form::Columns);
                self.reform(|look| look.stack = Stack::Stacked);
                self.reform(|look| look.form = Form::Bars);
            }
            LineCharts => {
                self.data(Form::Line);
                self.reform(|look| look.smooth = true);
                self.reform(|look| look.form = Form::Area);
            }
            PieCharts => {
                self.data(Form::Pie);
                self.reform(|look| look.form = Form::Donut);
            }
            PointCharts => {
                self.data(Form::Scatter);
                self.reform(|look| look.form = Form::Radar);
            }
            MindMaps => {
                self.empty();
                self.run(mind_map::start);
                self.wait(0.5);
                self.typing("Mugen");
                self.key(Key::Tab);
                self.wait(0.4);
                let tools = [Tool::Pencil, Tool::Shapes, Tool::Text, Tool::Math];
                for (i, tool) in tools.iter().enumerate() {
                    self.typing(tool.name());
                    // Once to end it, and once more for the next one beside it.
                    self.key(Key::Enter);
                    if i + 1 < tools.len() {
                        self.key(Key::Enter);
                        self.wait(0.35);
                    }
                }
            }
            CodeBlocks => {
                self.empty();
                self.run(code::place);
                self.wait(0.6);
                self.typing("let a = 20;\nlet b = 22;\nprintln!(\"{}\", a + b)");
                self.wait(0.5);
            }
            PasteMarkdown => {
                const WORDS: &str = "# Mugen\n\n- 2025\n- 2026\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
                self.pasted(WORDS);
            }
            CopyMarkdown => {
                self.empty();
                self.run(|c, _| {
                    // A column of it is as wide as many letters, and half of the view is for this.
                    c.kit.now.text.size = 14.0;
                    let words = "# Mugen\n\n- 2025\n- 2026\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
                    clipboard::words_at(c, words, Some([-130.0, -20.0]));
                });
                self.wait(1.4);
                self.run(|c, _| {
                    let written = crate::formats::markdown::write(c.objects());
                    c.selection.clear();
                    add(c, words(written, [190.0, -20.0], 17.0));
                });
            }
            PasteMermaid => self.pasted("graph LR\nA[1] --> B{2}\nB --> C[3]\nB --> D[4]"),
            BoardSounds => {
                self.lay(|| all([sound([0.0, -20.0])]));
                self.wait(0.6);
                self.lead(Spot::World(-60.0, -20.0));
                self.lead(Spot::World(110.0, -20.0));
                for color in [ORANGE, GREEN, BLUE] {
                    self.change(0, move |o| {
                        if let Body::Audio(body) = &mut o.body {
                            body.look.color = Some(color);
                        }
                    });
                    self.wait(0.6);
                }
            }
            SpeechToText => {
                self.lay(|| all([sound([0.0, -90.0]), words(" ", [0.0, 50.0], 34.0)]));
                self.wait(0.8);
                let spoken = Tool::ALL.map(|tool| tool.name())[..4].join(", ");
                let long = spoken.chars().count();
                self.morph(1, 2.2, move |o, t| {
                    if let Body::Text(body) = &mut o.body {
                        let shown = (long as f64 * t).ceil() as usize;
                        body.words = spoken.chars().take(shown).collect();
                    }
                });
            }
            TextToSpeech => {
                self.lay(|| {
                    let names = Tool::ALL.map(|tool| tool.name())[..4].join(", ");
                    all([words(names, [0.0, -90.0], 34.0)])
                });
                self.take(Tool::Select);
                self.wait(0.4);
                self.tap([0.0, -90.0]);
                self.wait(0.5);
                self.run(|c, _| add(c, sound([0.0, 40.0])));
                self.tween(0.8, |c, t| {
                    change(c, 1, |o| {
                        o.frame.center[1] = 70.0 - 30.0 * t;
                        if let Body::Audio(body) = &mut o.body {
                            body.look.opacity = 100.0 * t;
                        }
                    });
                });
            }
            PresentMode => {
                self.wait(0.4);
                self.run(present::from_first);
                self.wait(1.4);
                self.key(Key::Right);
                self.wait(1.4);
                self.key(Key::Left);
                self.wait(1.2);
                self.run(|c, _| present::finish(c));
                self.wait(0.6);
            }
            PresentNotes => {
                self.wait(0.4);
                self.run(present::write);
                self.wait(1.0);
                self.typing("1. Mugen\n2. ");
                self.typing(Tool::Pencil.name());
            }
            LaserPointer => {
                self.run(|c, _| {
                    let look = &mut c.kit.now.laser;
                    (look.light, look.stays) = (laser::Light::Dot, 1.5);
                });
                self.take(Tool::Laser);
                self.lead(Spot::World(-250.0, -60.0));
                self.stroke(&ring([-80.0, 20.0], [150.0, 100.0], 0.03), 1.3);
                self.wait(0.4);
                self.run(|c, _| c.kit.now.laser.light = laser::Light::Spotlight);
                self.lead(Spot::World(180.0, -30.0));
                self.wait(0.9);
            }
            HideMarker => {
                self.take(Tool::Select);
                self.pull([85.0, -120.0], [300.0, 110.0]);
                self.run(|c, _| hide_objects::hide(c));
                self.wait(1.0);
                self.lead(Spot::Find(|c| {
                    let veil = c.objects().iter().find_map(|o| o.veil.as_ref());
                    format!("veil-{}", veil.map_or(0, |veil| veil.set))
                }));
                self.press();
                self.wait(0.9);
            }
            HostJoin => {
                self.together();
                self.run(|c, _| make_believe::join(c));
                self.wait(0.6);
                self.tween(1.6, |c, t| {
                    make_believe::point(c, ADA, [-250.0 + 300.0 * t, 60.0 - 120.0 * t]);
                    make_believe::point(c, LIN, [260.0 - 180.0 * t, -90.0 + 160.0 * t]);
                });
                self.run(|c, _| {
                    make_believe::bring(c, ADA, words("Mugen", [50.0, -100.0], 40.0));
                    make_believe::bring(c, LIN, shape("heart", [90.0, 90.0], [70.0, 70.0], RED));
                });
                self.wait(0.8);
            }
            TogetherTimer => {
                self.together();
                self.run(|c, _| {
                    make_believe::settle(c, |state| {
                        state.timer = Some(Timer {
                            left: 65_000,
                            running: true,
                        });
                    });
                });
                self.wait(4.0);
            }
            TogetherVote => {
                self.lay(|| {
                    all([
                        shape("rounded", [-190.0, -30.0], [150.0, 110.0], BLUE),
                        shape("rounded", [0.0, -30.0], [150.0, 110.0], ORANGE),
                        shape("rounded", [190.0, -30.0], [150.0, 110.0], GREEN),
                    ])
                });
                self.together();
                self.votes(true, [0, 0, 0]);
                self.tap([0.0, -30.0]);
                self.votes(true, [0, 1, 0]);
                self.wait(0.7);
                self.votes(false, [1, 3, 2]);
                self.wait(1.0);
            }
            TogetherFreeze => {
                self.together();
                self.run(|c, _| make_believe::settle(c, |state| state.frozen = true));
                self.wait(1.0);
                self.stroke(&wave(-20.0), 0.9);
                self.wait(0.4);
                self.run(|c, _| make_believe::settle(c, |state| state.frozen = false));
                self.wait(0.8);
                self.stroke(&wave(-20.0), 0.9);
            }
            TogetherLead => {
                self.together();
                self.run(|c, _| {
                    make_believe::settle(c, |state| state.rules.lead = Lead::Forced);
                });
                for area in [
                    [60.0, -120.0, 320.0, 140.0],
                    [-240.0, -140.0, 80.0, 140.0],
                    [-360.0, -220.0, 360.0, 200.0],
                ] {
                    self.run(move |c, _| make_believe::look(c, area));
                    self.wait(1.4);
                }
            }
            TogetherPrivate => {
                let notes = || {
                    [
                        words("2025", [-190.0, -60.0], 40.0),
                        shape("star", [0.0, 20.0], [110.0, 110.0], YELLOW),
                        words("2026", [190.0, -60.0], 40.0),
                    ]
                };
                self.lay(move || all(notes()));
                self.together();
                self.run(|c, _| {
                    make_believe::settle(c, |state| state.rules.private = true);
                    make_believe::hide(c);
                });
                self.wait(2.0);
                self.run(move |c, _| {
                    make_believe::settle(c, |state| state.rules.private = false);
                    make_believe::reveal(c, notes().into());
                });
                self.wait(0.8);
            }
            AuthorLabels => {
                self.empty();
                self.together();
                self.run(|c, _| {
                    make_believe::join(c);
                    make_believe::choose(c, false, true);
                    make_believe::bring(c, ADA, shape("star", [-150.0, -20.0], [130.0; 2], YELLOW));
                });
                self.wait(1.0);
                self.run(|c, _| {
                    make_believe::bring(c, LIN, words("Mugen", [130.0, -20.0], 48.0));
                });
                self.wait(1.0);
            }
            ToExcalidraw => self.format("export-as-excalidraw"),
            ToTldraw => self.format("export-as-tldr"),
            ToSvg => self.format("export-as-svg"),
            PrintPages => {
                self.click(BUTTON);
                self.wait(0.5);
                self.lead(Spot::Key("menu-file"));
                self.wait(0.6);
                // Pressing it would print.
                self.lead(Spot::Key("menu-print"));
                self.wait(1.2);
            }
            CropMarks => self.mark("export-crop"),
            PageNumbers => self.mark("export-numbers-middle"),
            Contents => {
                self.exports();
                self.unfold("Document");
                self.reach("export-contents");
                self.wait(1.0);
            }
            ExportPresets => {
                self.exports();
                self.reach("export-presets");
                self.wait(1.4);
            }
            FocusMode => {
                self.wait(0.5);
                self.run(|c, tx| auto_hide::focus(c, true, tx));
                self.wait(1.0);
                self.stroke(&wave(60.0), 1.0);
                self.wait(0.4);
                self.run(|c, tx| auto_hide::focus(c, false, tx));
                self.wait(0.6);
            }
            HidingBars => {
                self.set(Set::HideAfter, 0.4);
                self.set(Set::HideTools, 1.0);
                self.lead(Spot::Key(Tool::Text.key()));
                self.wait(0.3);
                self.lead(Spot::Middle(0.0, -30.0));
                self.wait(1.5);
                let [x, y] = layout::Edge::now().out();
                self.lead(Spot::Share(0.5 + 0.49 * x, 0.5 + 0.49 * y));
                self.wait(1.0);
            }
            PomodoroTimer => {
                self.wait(0.3);
                self.run(pomodoro::start);
                self.wait(2.6);
                self.run(pomodoro::skip);
                self.wait(1.6);
            }
            PasteDate => {
                self.empty();
                self.wait(0.4);
                for paste in [clipboard::date, clipboard::time] {
                    self.run(paste);
                    self.wait(1.1);
                    self.empty();
                }
                self.run(clipboard::stamp);
                self.wait(0.6);
            }
            DateStyle => {
                self.wait(0.2);
                for style in 0..4 {
                    self.empty();
                    self.set(Set::DateStyle, f64::from(style));
                    self.run(clipboard::date);
                    self.wait(1.0);
                }
            }
            FoldAll => {
                self.settings_of_pencil(None);
                for _ in 0..2 {
                    self.click("panel-fold-all");
                    self.wait(1.0);
                }
            }
            KeepSections => {
                self.settings_of_pencil(Some("Brush"));
                for _ in 0..2 {
                    self.run(|c, _| crate::toolbar::panel::toggle(c, Tool::Pencil));
                    self.wait(1.0);
                }
            }
            PanelHeight => {
                self.settings_of_pencil(Some("Brush"));
                self.run(|c, _| c.dock.height = Some(240.0));
                self.wait(1.0);
                self.click("panel-reset-height");
                self.wait(1.0);
            }
            SectionReset => {
                self.run(|c, _| c.kit.now.ink.opacity = 40.0);
                self.settings_of_pencil(Some("Brush"));
                self.click("reset-section-Brush");
                self.wait(1.0);
            }
            PinSettings => {
                self.settings_of_pencil(Some("Brush"));
                self.click("pin-ink.size");
                self.wait(1.2);
            }
            ScrollSize => {
                self.lead(Spot::Key(Tool::Pencil.key()));
                for steps in [2.0, 2.0, 2.0, -3.0] {
                    self.run(move |c, _| crate::toolbar::resize(c, Tool::Pencil, steps));
                    self.wait(0.6);
                }
            }
            KeepFilter => {
                self.area(Tab::Features, None);
                self.click("features-show-on");
                self.wait(1.2);
            }
            UndoAll => {
                // Pressing it would change the user's own switches, so the button that takes it
                // back comes by itself, and brings back what is there.
                self.area(Tab::Features, None);
                self.lead(Spot::Key("features-turn-all"));
                self.run(|c, _| {
                    let now = on_and_off::now();
                    tell(c, |d| d.undo = Some([now, now]));
                });
                self.wait(0.9);
                self.click("features-undo-all");
                self.wait(1.0);
            }
            Eyedropper => {
                self.lay(|| all([shape("star", [0.0, -20.0], [170.0, 170.0], ORANGE)]));
                self.run(|c, _| crate::tools::eyedropper::start(c));
                self.tap([0.0, -20.0]);
                self.wait(0.6);
                self.pull([-220.0, 120.0], [220.0, 120.0]);
            }
            RecentColors => {
                self.run(|c, _| c.dock.recent = vec![ORANGE, GREEN, BLUE]);
                self.settings_of_pencil(Some("Brush"));
                self.run(|_, tx| tx.scroll_into_view(format!("recent-{GREEN:06x}-ink.color")));
                self.wait(0.45);
                self.lead(Spot::Find(|_| format!("recent-{GREEN:06x}-ink.color")));
                self.press();
                self.wait(1.0);
            }
            PreviousTool => {
                self.take(Tool::Eraser);
                for _ in 0..3 {
                    self.wait(0.8);
                    self.run(|c, tx| c.pick(c.previous, tx));
                }
                self.wait(0.8);
            }
            ZoomSelection => {
                self.lay(|| all([shape("rounded", [-150.0, -60.0], [90.0, 60.0], BLUE)]));
                self.take(Tool::Select);
                self.tap([-150.0, -60.0]);
                self.wait(0.5);
                self.run(|c, _| c.zoom_to_selection(c.viewport()));
                self.wait(1.2);
            }
            Minimap => {
                self.run(|c, _| c.dock.minimap = true);
                self.lay(|| {
                    all([
                        shape("rounded", [-190.0, -60.0], [110.0, 80.0], BLUE),
                        shape("star", [160.0, 60.0], [110.0, 110.0], ORANGE),
                    ])
                });
                self.wait(0.4);
                self.push([-130.0, -30.0], 0.8);
                self.wait(0.6);
                // A click between the two shapes brings the board back.
                self.lead(Spot::Minimap(0.0, 0.0));
                self.press();
                self.wait(1.0);
            }
            // These two only say what the commands say: a clip must not touch the clipboard or the
            // real window.
            CopyPicture => {
                self.lay(|| all([shape("star", [0.0, 0.0], [150.0, 150.0], ORANGE)]));
                self.take(Tool::Select);
                self.tap([0.0, 0.0]);
                self.wait(0.5);
                self.run(|c, _| {
                    let name = tr!("canvas.helpers.selection");
                    c.say(tr!("tools.clipboard.copied_name_as_png", name = name));
                });
                self.wait(1.5);
            }
            OnTop => {
                self.act(Act::Grow(SMALL));
                self.wait(0.9);
                self.run(|c, _| c.say(tr!("canvas.helpers.on_top")));
                self.wait(1.5);
            }
            ViewBack => {
                self.lay(|| all([shape("rounded", [-150.0, -60.0], [90.0, 60.0], BLUE)]));
                self.run(|c, _| c.zoom_in(c.viewport()));
                self.wait(0.5);
                self.run(|c, _| c.zoom_to_fit(c.viewport()));
                self.wait(1.0);
                self.run(|c, _| c.view_back());
                self.wait(1.0);
            }
            SavedViews => {
                self.lay(|| all([shape("rounded", [-150.0, -60.0], [90.0, 60.0], BLUE)]));
                self.run(|c, _| c.save_view());
                self.wait(0.6);
                self.push([-130.0, -30.0], 0.8);
                self.wait(0.5);
                self.click("view-0");
                self.wait(1.2);
            }
            LockZoom => {
                // The wheel is what zooms here, whatever the user has it do.
                self.set(Set::Wheel, 0.0);
                self.lead(Spot::Middle(-60.0, -40.0));
                self.run(|c, _| c.lock_zoom());
                self.wait(0.6);
                self.turn(1.0, 3);
                self.wait(0.6);
                self.run(|c, _| c.lock_zoom());
                self.wait(0.6);
                self.turn(1.0, 3);
                self.wait(0.6);
            }
            EvenSpacing => {
                self.lay(|| {
                    all([
                        shape("rounded", [-180.0, 0.0], [80.0, 80.0], BLUE),
                        shape("rounded", [180.0, 0.0], [80.0, 80.0], GREEN),
                        shape("star", [20.0, 90.0], [80.0, 80.0], ORANGE),
                    ])
                });
                self.take(Tool::Select);
                // The guides show for as long as it is held.
                self.held(&corners(&[[20.0, 90.0], [3.0, 2.0]]), 0.7);
                self.wait(1.2);
                self.act(Act::Up);
                self.wait(0.4);
            }
            Ruler => {
                self.take(Tool::Pencil);
                self.run(|c, _| c.toggle_ruler());
                self.pull([-180.0, -30.0], [180.0, -10.0]);
                self.wait(1.0);
                self.run(|c, _| c.toggle_ruler());
            }
            ArrangeBar => {
                self.wait(0.5);
                for (from, to) in [(0, 3), (5, 1), (3, 0)] {
                    self.run(move |c, _| {
                        let items = &mut c.dock.items;
                        if from.max(to) < items.len() {
                            let item = items.remove(from);
                            items.insert(to, item);
                        }
                    });
                    self.wait(1.0);
                }
            }
            BarPlaces => {
                self.wait(0.4);
                for at in [1.0, 2.0, 3.0, 0.0] {
                    self.set(Set::ToolbarAt, at);
                    self.wait(1.0);
                }
            }
            BarSizes => {
                self.sheets();
                for size in [0.0, 2.0, 1.0] {
                    self.set(Set::PagesSize, size);
                    self.set(Set::LayersSize, size);
                    self.wait(0.1);
                    self.run(move |c, _| c.dock.size = size as usize);
                    self.wait(1.1);
                }
            }
            BoardMessages => {
                self.set(Set::NoticeSecs, 2.0);
                self.wait(0.4);
                self.run(|c, _| c.delete_page(2));
                self.wait(1.4);
                self.run(|c, _| c.undo());
                self.wait(1.0);
            }
            ToolPointers => {
                self.worn(&[(35, 0), (53, 3), (69, 1), (72, 2)]);
            }
            PointerSize => {
                self.lead(Spot::World(-120.0, 0.0));
                for size in [24.0, 40.0, 60.0, 72.0, 32.0] {
                    self.set(Set::CursorSize, size);
                    self.lead(Spot::World(-140.0 + size * 4.0, (size - 45.0) * 1.5));
                    self.wait(0.35);
                }
            }
            BrushOutline => {
                self.outline();
                self.set(Set::NibWidth, 3.0);
                self.set(Set::NibContrast, 100.0);
                self.outline();
            }
            BackColor => {
                self.area(Tab::Theme, None);
                for color in [area::EXPORT[0], area::TOGETHER[0], area::IMPORT[0]] {
                    self.set(Set::PanelColor, f64::from(color));
                    self.wait(1.1);
                }
            }
            BackPicture => {
                self.area(Tab::Theme, None);
                self.set(Set::Backdrop, 1.0);
                for opacity in [15.0, 30.0, 50.0, 70.0] {
                    self.set(Set::BackdropOpacity, opacity);
                    self.wait(0.8);
                }
            }
            ColorfulPanels => {
                self.set(Set::ColorfulPanels, 1.0);
                self.show(Set::Tabs);
            }
            TitleBar => {
                self.set(Set::TitleLight, 1.0);
                self.set(Set::WindowButtons, 0.0);
                self.wait(0.2);
                self.to_the_top();
                self.set(Set::WindowButtons, 1.0);
                self.wait(0.8);
            }
            MotionSpeed => {
                for speed in [0.5, 2.0] {
                    self.set(Set::Speed, speed);
                    self.wait(0.3);
                    self.show(Set::Speed);
                }
            }
            WindowEffects => {
                self.show(Set::Startup);
                self.show(Set::Closing);
                self.act(Act::Grow(1.0));
                self.act(Act::Show(true));
                self.wait(0.4);
            }
            EachMotion => {
                self.show(Set::Menus);
                self.show(Set::Panel);
                self.maximize(SMALL);
                self.maximize(1.0);
            }
            OwnSounds => {
                self.area(Set::Mute.entry().tab, Some(Set::Mute));
                self.set(Set::Mute, 0.0);
                self.wait(0.6);
                self.lead(Spot::Middle(0.0, 60.0));
                self.lead(Spot::Middle(120.0, 0.0));
                self.wait(0.8);
            }
            SoundVolume => {
                self.set(Set::Mute, 0.0);
                self.area(Set::Volume.entry().tab, Some(Set::Volume));
                self.lead(Spot::Key(Set::Volume.entry().key));
                for volume in (25..=100).chain((40..100).rev()).step_by(5) {
                    self.set(Set::Volume, f64::from(volume));
                    self.wait(0.09);
                }
            }
            OwnKeys => {
                self.area(Tab::Shortcuts, None);
                self.lead(Spot::Middle(80.0, 40.0));
                self.turn(-1.0, 3);
                self.wait(0.5);
                self.turn(1.0, 3);
                self.wait(0.4);
            }
            WheelSpeeds => {
                self.set(Set::Wheel, 0.0);
                for speed in [0.5, 2.0] {
                    self.set(Set::WheelSpeed, speed);
                    self.wheel();
                }
            }
            SmoothScroll => {
                self.set(Set::Wheel, 0.0);
                for smooth in [0.0, 1.0] {
                    self.set(Set::SmoothBoard, smooth);
                    self.wheel();
                }
            }
            ZoomSteps => {
                for step in [1.1, 1.5] {
                    self.set(Set::ZoomStep, step);
                    self.wait(0.2);
                    self.show(Set::ZoomStep);
                }
            }
            PanWays => {
                self.set(Set::RightPans, 1.0);
                self.show(Set::RightPans);
                self.show(Set::PanSpeed);
            }
        }
    }

    /// Opens the settings of the pencil, with a section unfolded.
    fn settings_of_pencil(&mut self, section: Option<&'static str>) {
        self.lead(Spot::Key(Tool::Pencil.key()));
        self.run(move |c, _| {
            crate::toolbar::panel::toggle(c, Tool::Pencil);
            c.dock.unfold(Tool::Pencil, section);
        });
        self.wait(1.1);
    }

    /// Takes the eraser in hand in this way, this large.
    fn rub(&mut self, mode: EraserMode, size: f64) {
        self.wait(0.3);
        self.take(Tool::Eraser);
        self.run(move |c, _| {
            let eraser = &mut c.kit.now.eraser;
            (eraser.mode, eraser.look.size, eraser.outline) = (mode, size, true);
        });
    }

    /// Something is selected, and the box for its link is open.
    fn linked(&mut self) {
        self.lay(|| all([shape("rounded", [0.0, -70.0], [200.0, 110.0], BLUE)]));
        self.take(Tool::Select);
        self.tap([0.0, -70.0]);
        self.run(|c, _| link::open(c));
        self.wait(0.7);
    }

    /// The pointer goes to the sign of a link. Pressing that of a web page would open it.
    fn badge(&mut self) {
        self.lead(Spot::Find(|c| {
            let linked = c.objects().iter().find(|o| o.link.is_some());
            format!("link-{}", linked.map_or(0, |o| o.id))
        }));
        self.wait(0.9);
    }

    /// Looks for a year, to put another in its place.
    fn replacing(&mut self) {
        self.lay(|| {
            all([
                words("Mugen 2025", [-150.0, -90.0], 34.0),
                words("2025 + 1", [120.0, -10.0], 34.0),
                words("1.1.2025", [-130.0, 70.0], 34.0),
            ])
        });
        self.wait(0.3);
        self.run(find::open_replace);
        self.wait(0.8);
        self.typing("2025");
        self.click("type-replace");
        self.typing("2026");
    }

    /// Shows two parts of the board at once, and moves in the second.
    fn splits(&mut self, beside: bool) {
        self.wait(0.5);
        self.run(move |c, _| c.split(beside));
        self.wait(1.1);
        let (x, y) = if beside { (180.0, 0.0) } else { (0.0, 90.0) };
        self.lead(Spot::Middle(x, y));
        self.push([-130.0, -30.0], 0.6);
        self.pinch(0.4, 0.5);
        self.wait(0.8);
        self.run(move |c, _| c.split(beside));
        self.wait(0.7);
    }

    /// Writes a formula by hand.
    fn written(&mut self) {
        self.empty();
        self.run(|c, _| (c.kit.now.ink.size, c.kit.now.ink.color) = (7.0, Some(BLUE)));
        for way in letters() {
            self.stroke(&way, 0.4);
        }
    }

    /// Words as they were written, and then as they are meant.
    fn pasted(&mut self, plain: &'static str) {
        self.lay(move || all([words(plain, [0.0, -20.0], 20.0)]));
        self.wait(1.5);
        self.run(move |c, _| {
            lay(c, Vec::new());
            // A column of it is as wide as many letters.
            c.kit.now.text.size = 18.0;
            clipboard::words_at(c, plain, Some([0.0, -20.0]));
        });
        self.wait(0.8);
    }

    /// A vote goes on or is over, with as many votes for each object.
    fn votes(&mut self, open: bool, counts: [u32; 3]) {
        self.run(move |c, _| {
            let ids: Vec<u64> = c.objects().iter().map(|o| o.id).collect();
            let given = || ids.iter().zip(counts).filter(|(_, count)| *count > 0);
            let mine = given().map(|(id, _)| (*id, 1)).take(1).collect();
            let results = given().map(|(id, count)| Tally {
                object: *id,
                count,
                voters: Vec::new(),
            });
            let vote = Vote {
                id: 1,
                each: 3,
                named: false,
                open,
                mine,
                results: if open { Vec::new() } else { results.collect() },
            };
            make_believe::settle(c, |state| state.vote = Some(vote));
            make_believe::choose(c, open, false);
        });
        self.wait(0.7);
    }

    /// Picks a format to export as.
    fn format(&mut self, key: &'static str) {
        self.exports();
        self.reach(key);
        self.wait(1.4);
    }

    /// Unfolds some of the options, if they are folded. They are when the window comes.
    fn unfold(&mut self, id: &str) {
        let key = format!("Export-{id}");
        self.run(move |c, _| c.app_shell.turn(&key));
        self.wait(0.6);
    }

    /// Turns on something that is printed beside the page.
    fn mark(&mut self, key: &'static str) {
        self.exports();
        self.unfold("Print marks");
        self.reach(key);
        self.wait(1.4);
    }

    /// Has the pencil's pointer look like these drawings, one after another.
    fn worn(&mut self, looks: &[(usize, usize)]) {
        self.set(Set::CursorSize, 48.0);
        for (i, (art, finish)) in looks.iter().enumerate() {
            let look = Look {
                art: *art,
                finish: *finish,
            };
            self.set(Set::PencilCursor, look.value());
            let x = -180.0 + 120.0 * i as f64;
            self.act(Act::Lead(Spot::World(x, if i % 2 == 0 { -50.0 } else { 40.0 }), HAND));
            self.wait(HAND + 0.5);
        }
    }
}

/// How a hand writes x² + 1.
fn letters() -> Vec<Vec<P>> {
    vec![
        corners(&[[-190.0, -40.0], [-110.0, 50.0]]),
        corners(&[[-110.0, -40.0], [-190.0, 50.0]]),
        corners(&[
            [-86.0, -84.0],
            [-68.0, -98.0],
            [-50.0, -84.0],
            [-86.0, -40.0],
            [-46.0, -40.0],
        ]),
        corners(&[[-10.0, 6.0], [70.0, 6.0]]),
        corners(&[[30.0, -34.0], [30.0, 46.0]]),
        corners(&[[116.0, -22.0], [146.0, -48.0], [146.0, 50.0]]),
    ]
}
