//! The outlines of a presentation's shapes: which of Mugen's own a preset is, and the points of one
//! that was drawn by hand.

use super::pack::Node;
use crate::object::outline::{Outline, Run};
use crate::object::shape::{Entry, entry};

/// One of Mugen's shapes in the place of a preset.
pub struct Form {
    pub entry: &'static Entry,
    pub values: [f64; 3],
    pub radius: f64,
    /// Whether it only comes close.
    pub close: bool,
}

/// The shape a preset is, for a box of this size.
pub fn preset(holder: &Node, [w, h]: [f64; 2]) -> Form {
    let name = holder.get("prst").unwrap_or("rect");
    let given = |key: &str| {
        let mut all = holder.child("avLst")?.all("gd");
        let formula = all.find(|one| one.get("name") == Some(key))?.get("fmla")?;
        let value: f64 = formula.strip_prefix("val ")?.trim().parse().ok()?;
        value.is_finite().then_some(value)
    };
    // The first handle of a shape with only one goes by a name of its own.
    let handle = |n: usize, usual: f64| {
        let own = given(&format!("adj{n}"));
        own.or_else(|| given("adj").filter(|_| n == 1)).unwrap_or(usual)
    };
    let least = w.min(h).max(1e-6);
    let (wide, high) = (least / w.max(1e-6), least / h.max(1e-6));
    let percent = |n: usize, usual: f64| handle(n, usual) / 1000.0;
    let degrees = |n: usize, usual: f64| handle(n, usual) / 60_000.0;
    let sweep = |from: f64, to: f64| match (to - from).rem_euclid(360.0) {
        0.0 => 360.0,
        by => by,
    };
    let round = |share: f64| (share / 100.0 * least).clamp(0.0, least / 2.0);
    let mut radius = 0.0;
    let mut close = false;
    // What a shape of ours does not take from here stays as it usually is.
    let mut some: [Option<f64>; 3] = [None; 3];
    let id = match name {
        "rect" => "rect",
        "roundRect" => {
            radius = round(percent(1, 16_667.0));
            "rounded"
        }
        "round2SameRect" => {
            some[0] = Some((percent(1, 16_667.0) / 2.0).clamp(0.0, 25.0));
            "tab"
        }
        "round1Rect" | "round2DiagRect" | "snipRoundRect" | "plaque" => {
            (radius, close) = (round(percent(1, 16_667.0)), true);
            "rounded"
        }
        "snip1Rect" | "snip2SameRect" | "snip2DiagRect" => {
            (some[0], close) = (Some(percent(1, 16_667.0)), true);
            "snip"
        }
        "octagon" => {
            some[0] = Some(percent(1, 29_289.0));
            "snip"
        }
        "ellipse" => "ellipse",
        "triangle" => {
            some[0] = Some(percent(1, 50_000.0));
            "triangle"
        }
        "rtTriangle" => "right-triangle",
        "parallelogram" => {
            some[0] = Some(percent(1, 25_000.0) * wide);
            "parallelogram"
        }
        "trapezoid" => {
            some[0] = Some(percent(1, 25_000.0) * wide);
            "trapezoid"
        }
        "diamond" => "rhombus",
        "pentagon" => "pentagon",
        "hexagon" => "hexagon",
        "heptagon" => "heptagon",
        "decagon" => "decagon",
        "dodecagon" => "dodecagon",
        "homePlate" => {
            some[0] = Some(percent(1, 50_000.0) * high);
            "pointer"
        }
        "chevron" => {
            some[0] = Some(percent(1, 50_000.0) * high);
            "chevron"
        }
        "pie" | "chord" | "arc" => {
            let usual = match name {
                "pie" => [0.0, 16_200_000.0],
                "chord" => [2_700_000.0, 16_200_000.0],
                _ => [16_200_000.0, 0.0],
            };
            let (from, to) = (degrees(1, usual[0]), degrees(2, usual[1]));
            some = [Some(from), Some(sweep(from, to)), None];
            name
        }
        "teardrop" => {
            close = true;
            "drop"
        }
        "frame" | "bevel" => {
            some[0] = Some(percent(1, 12_500.0) * 2.0);
            close = name == "bevel";
            "frame"
        }
        "corner" => {
            some[0] = Some(percent(1, 50_000.0));
            "l-shape"
        }
        "plus" => {
            some[0] = Some(100.0 - 2.0 * percent(1, 25_000.0));
            "cross"
        }
        "mathPlus" => {
            some[0] = Some(percent(1, 23_520.0));
            "cross"
        }
        "mathMultiply" => "x-mark",
        "mathEqual" => "equals",
        "can" | "flowChartMagneticDisk" => {
            let usual = if name == "can" { 25_000.0 } else { 33_333.0 };
            some[0] = Some(percent(1, usual) * high);
            "flow-database"
        }
        "cube" => {
            some[0] = Some(percent(1, 25_000.0));
            "cube"
        }
        "donut" => {
            some[0] = Some(percent(1, 25_000.0) * 2.0 * wide);
            "ring"
        }
        "noSmoking" => "ban",
        "heart" => "heart",
        "lightningBolt" => "lightning",
        "sun" => "sun",
        "moon" => "moon",
        "cloud" => "cloud",
        "smileyFace" => "smile",
        "leftBracket" => "bracket-left",
        "rightBracket" => "bracket-right",
        "bracketPair" => "brackets",
        "leftBrace" => "brace-left",
        "rightBrace" => "brace-right",
        "bracePair" => "braces",
        "rightArrow" | "leftArrow" | "leftRightArrow" | "notchedRightArrow" | "stripedRightArrow" => {
            some = [
                Some(percent(2, 50_000.0) * high),
                Some(percent(1, 50_000.0)),
                None,
            ];
            match name {
                "leftArrow" => "arrow-left",
                "leftRightArrow" => "arrow-left-right",
                "notchedRightArrow" => "arrow-notched",
                _ => {
                    close = name == "stripedRightArrow";
                    "arrow-right"
                }
            }
        }
        "upArrow" | "downArrow" | "upDownArrow" => {
            some = [
                Some(percent(2, 50_000.0) * wide),
                Some(percent(1, 50_000.0)),
                None,
            ];
            match name {
                "upArrow" => "arrow-up",
                "downArrow" => "arrow-down",
                _ => "arrow-up-down",
            }
        }
        "quadArrow" => "arrow-four",
        "bentArrow" | "bentUpArrow" => {
            close = true;
            "arrow-bent"
        }
        "uturnArrow" => "arrow-u-turn",
        "circularArrow" | "leftCircularArrow" => {
            close = true;
            "arrow-circular"
        }
        "star4" | "star6" | "star8" | "star12" => {
            let (id, usual) = match name {
                "star4" => ("star-4", 12_500.0),
                "star6" => ("star-6", 28_868.0),
                "star8" => ("star-8", 37_500.0),
                _ => ("star-12", 37_500.0),
            };
            some[0] = Some(100.0 - 2.0 * percent(1, usual));
            id
        }
        "star5" | "star7" | "star10" | "star16" | "star24" | "star32" => {
            let points: f64 = name[4..].parse().unwrap_or(5.0);
            let usual = match name {
                "star5" => 19_098.0,
                "star7" => 34_601.0,
                "star10" => 42_533.0,
                _ => 37_500.0,
            };
            some = [Some(points), Some(100.0 - 2.0 * percent(1, usual)), None];
            if points > 12.0 { "burst" } else { "star" }
        }
        "irregularSeal1" | "irregularSeal2" => {
            close = true;
            "shout"
        }
        "wave" | "doubleWave" | "flowChartPunchedTape" => {
            close = name == "doubleWave";
            "flow-tape"
        }
        "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" | "cloudCallout" => {
            some = [
                Some(50.0 + percent(1, -20_833.0)),
                Some(50.0 + percent(2, 62_500.0)),
                None,
            ];
            match name {
                "wedgeRectCallout" => "speech",
                "wedgeRoundRectCallout" => {
                    radius = round(percent(3, 16_667.0));
                    "speech-round"
                }
                "wedgeEllipseCallout" => "speech-oval",
                _ => "thought",
            }
        }
        "borderCallout1" | "callout1" | "accentCallout1" | "accentBorderCallout1" => {
            some = [
                Some(percent(4, -38_333.0)),
                Some(percent(3, 112_500.0)),
                None,
            ];
            close = name != "borderCallout1";
            "callout-line"
        }
        "flowChartProcess" => "flow-process",
        "flowChartAlternateProcess" => {
            radius = round(16.667);
            "flow-alternate"
        }
        "flowChartDecision" => "flow-decision",
        "flowChartInputOutput" => "flow-data",
        "flowChartPredefinedProcess" => "flow-predefined",
        "flowChartInternalStorage" => "flow-storage",
        "flowChartDocument" => "flow-document",
        "flowChartMultidocument" => "flow-documents",
        "flowChartTerminator" => "flow-terminator",
        "flowChartPreparation" => "flow-preparation",
        "flowChartManualInput" => "flow-manual-input",
        "flowChartManualOperation" => "flow-manual-operation",
        "flowChartConnector" => "ellipse",
        "flowChartOffpageConnector" => "flow-offpage",
        "flowChartPunchedCard" => "flow-card",
        "flowChartSummingJunction" => "flow-sum",
        "flowChartOr" => "flow-or",
        "flowChartCollate" => "flow-collate",
        "flowChartSort" => "flow-sort",
        "flowChartExtract" => "triangle",
        "flowChartMerge" => "flow-merge",
        "flowChartOnlineStorage" => "flow-stored-data",
        "flowChartDelay" => "flow-delay",
        "flowChartDisplay" => "flow-display",
        "gear6" | "gear9" => {
            some[0] = name[4..].parse().ok();
            close = true;
            "gear"
        }
        _ => {
            close = true;
            "rect"
        }
    };
    let entry = entry(id);
    let mut values = entry.defaults();
    for (value, own) in values.iter_mut().zip(some) {
        *value = own.map_or(*value, |own| own.clamp(-1000.0, 1000.0));
    }
    Form {
        entry,
        values,
        radius,
        close,
    }
}

/// The points of an outline drawn by hand, in a box of this size, and whether each is filled and
/// drawn along. `None` if it does not say where its points are.
pub fn drawn(custom: &Node, size: [f64; 2]) -> Option<Vec<(Run, bool, bool)>> {
    let mut all = Vec::new();
    for path in custom.child("pathLst")?.all("path") {
        let whole = ["w", "h"].map(|key| path.number(key).filter(|v| *v > 0.0));
        let by = [0, 1].map(|i| {
            // Without a measure of its own a path is in the units of the slide.
            whole[i].map_or(super::paint::UNIT, |whole| size[i] / whole)
        });
        let point = |node: &Node| Some([node.number("x")? * by[0], node.number("y")? * by[1]]);
        let mut outline = Outline::default();
        let mut at = [0.0; 2];
        for step in &path.kids {
            let points: Option<Vec<[f64; 2]>> = step.all("pt").map(point).collect();
            let points = points?;
            match (step.name.as_str(), &points[..]) {
                ("moveTo", [to]) => outline = outline.m(to[0], to[1]),
                ("close", []) => outline = outline.z(),
                _ if outline.0.is_empty() => return None,
                ("lnTo", [to]) => outline = outline.l(to[0], to[1]),
                ("cubicBezTo", [a, b, to]) => outline = outline.c(*a, *b, *to),
                ("quadBezTo", [a, to]) => {
                    let near = |end: &[f64; 2]| [0, 1].map(|i| end[i] + (a[i] - end[i]) * 2.0 / 3.0);
                    outline = outline.c(near(&at), near(to), *to);
                }
                ("arcTo", []) => {
                    let r = [step.number("wR")? * by[0], step.number("hR")? * by[1]];
                    let [from, sweep] =
                        ["stAng", "swAng"].map(|key| step.number(key).map(|v| v / 60_000.0));
                    let (from, to) = (from?, from? + sweep?.clamp(-360.0, 360.0));
                    let on = |deg: f64| [r[0] * deg.to_radians().cos(), r[1] * deg.to_radians().sin()];
                    let middle = [0, 1].map(|i| at[i] - on(from)[i]);
                    outline = outline.arc(middle, r, from, to);
                    at = [0, 1].map(|i| middle[i] + on(to)[i]);
                }
                _ => return None,
            }
            at = points.last().copied().unwrap_or(at);
        }
        let filled = path.get("fill") != Some("none");
        let lined = path.flag("stroke") != Some(false);
        let near = (size[0].hypot(size[1]) / 8000.0).clamp(0.02, 0.5);
        let runs = outline.flatten(near).into_iter();
        all.extend(runs.filter(|run| run.points.len() > 1).map(|run| (run, filled, lined)));
    }
    (!all.is_empty()).then_some(all)
}

/// One outline that has the inside of all: they are joined at their beginnings, and what is gone
/// along twice does not count.
pub fn joined<'a>(runs: impl Iterator<Item = &'a Run>) -> Vec<[f64; 2]> {
    let mut all: Vec<[f64; 2]> = Vec::new();
    let mut first = None;
    for run in runs {
        let start = *first.get_or_insert(run.points[0]);
        all.extend(&run.points);
        all.push(run.points[0]);
        all.push(start);
    }
    all
}
