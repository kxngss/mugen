//! Draws what is on the page, layer by layer, and what the tools show over it.

use super::Canvas;
use super::cursors::{erasing, nib};
use crate::app_settings::{self, Set};
use crate::object::frame::View;
use crate::object::{self, Object};
use crate::pages::find;
use crate::together;
use crate::tools::mind_map;
use crate::tools::{self, Work, data, eraser, image, math, select, shapes, text};
use rune::{Color, El, Shape, Transition, el, memo};
use std::sync::Arc;

/// What every drawing depends on besides its objects.
pub(super) fn drawn_with(view: &View, ink: Color) -> [u64; 9] {
    let [r, g, b, a] = [ink.r, ink.g, ink.b, ink.a].map(|v| f64::from(v).to_bits());
    let [[x, y], [w, h]] = [view.origin, view.size].map(|v| v.map(f64::to_bits));
    [x, y, w, h, view.zoom.to_bits(), r, g, b, a]
}

/// Objects folded into one drawing at most, so a change redraws only its own part.
const CHUNK: usize = 64;

/// Everything on the page, the lowest first, with what is being drawn on top of its layer.
/// Objects that blend with what lies under them have to be layers of the board itself, next to
/// the paper, unless their own layer sets them apart from it.
pub(super) fn stacked(canvas: &Canvas, clip: [f64; 4]) -> Vec<El> {
    let (stack, view) = (canvas.stack(), canvas.board_view());
    let mut all = Vec::new();
    let mut count = 0;
    for layer in stack.all.iter().filter(|layer| canvas.sees(layer)) {
        let bare = !layer.plain();
        let own = stack.on(canvas.objects(), layer.id);
        let mut drawn = layers(canvas, own, clip, bare, count);
        count += drawn.len();
        if layer.id == stack.active {
            drawn.extend(coming(canvas, clip, bare));
        }
        if bare && !drawn.is_empty() {
            let over = layer.over(&view, drawn);
            all.push(
                over.key(format!("layer-{}", layer.id))
                    .transition(Transition::none()),
            );
        } else {
            all.extend(drawn);
        }
    }
    // What others are drawing lies on top until it is done.
    for ink in together::cursors::inks(canvas) {
        let key = format!("live-{}", ink.id);
        let live = layers(canvas, &[ink], clip, false, 0);
        all.extend(live.into_iter().map(|layer| layer.key(key.clone())));
    }
    all.extend(math::solution_player::scene(canvas).map(|scene| {
        inside(clip, canvas.board_view().size, scene)
            .key("solving")
            .transition(Transition::none())
    }));
    all
}

/// What is being drawn and is not on the page yet.
pub(super) fn coming(canvas: &Canvas, clip: [f64; 4], bare: bool) -> Vec<El> {
    let mut all = Vec::new();
    let drawn = shapes::draft(canvas).or_else(|| data::draft(canvas));
    if let Some(object) = drawn.or_else(|| math::place_graph::draft(canvas)) {
        let draft = layers(canvas, std::slice::from_ref(object), clip, bare, 0);
        all.extend(draft.into_iter().map(|layer| layer.key("draft")));
    }
    if let (Some(stroke), Work::Pencil(state)) = (&canvas.live, &canvas.work) {
        let mut object = Object::ink(stroke.clone());
        object.id = state.id;
        let live = layers(canvas, &[Arc::new(object)], clip, bare, 0);
        all.extend(live.into_iter().map(|layer| layer.key("live")));
    }
    all
}

/// Objects as layers, the lowest first. `clip` is the part of the window the page shows in, `bare`
/// tells whether there may be nothing under them, and `count` how many layers there are already.
fn layers(
    canvas: &Canvas,
    objects: &[Arc<Object>],
    clip: [f64; 4],
    bare: bool,
    count: usize,
) -> Vec<El> {
    let view = canvas.board_view();
    let ink = canvas.paper().ink(&canvas.theme);
    let look = (drawn_with(&view, ink), clip.map(f64::to_bits));
    let editing = canvas.editing.as_ref().map(|e| (e.id, e.cell));
    let mut layers = Vec::new();
    let mut run: Vec<&Arc<Object>> = Vec::new();
    let flush = |run: &mut Vec<&Arc<Object>>, layers: &mut Vec<El>| {
        for chunk in run.chunks(CHUNK) {
            let revs: Vec<u64> = chunk.iter().map(|o| o.rev).collect();
            let nth = count + layers.len();
            let drawing = memo(format!("ink-{nth}"), (revs, look), || {
                let shape = chunk
                    .iter()
                    .fold(Shape::new(), |shape, o| o.paint(shape, &view, ink));
                el().absolute(0.0, 0.0).w_full().h_full().shape(shape)
            });
            layers.push(
                inside(clip, view.size, drawing)
                    .key(format!("clip-ink-{nth}"))
                    .transition(Transition::none()),
            );
        }
        run.clear();
    };
    for o in objects {
        // It moves over the board instead.
        if math::solution_player::hides(canvas, o) || o.veiled() {
            continue;
        }
        if o.plain() {
            run.push(o);
            continue;
        }
        if !view.shows(o.bounds()) {
            continue;
        }
        flush(&mut run, &mut layers);
        // The field shows the words being typed.
        let typed = editing.filter(|(id, _)| *id == o.id);
        let shown = if let Some((_, cell)) = typed {
            o.wordless(cell)
        } else {
            o.clone()
        };
        let key = format!("object-{}", o.id);
        let layer = if o.blend() == object::blend::Blend::Normal {
            let sharp = match &o.body {
                object::Body::Image(body) => {
                    let art = body.picture.art.as_ref();
                    art.map(|art| u64::from(art.made()))
                }
                object::Body::Graph(_) => Some(object::graph::plot::made()),
                object::Body::Audio(_) => Some(crate::audio::player::stamp(o.id)),
                _ => None,
            };
            let drawing = memo(key.clone(), (o.rev, typed, look, sharp), || {
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .children(shown.layer(&view, clip, ink, bare))
            });
            el().absolute(0.0, 0.0).w_full().h_full().child(drawing)
        } else {
            match shown.layer(&view, clip, ink, bare) {
                Some(layer) => layer,
                None => continue,
            }
        };
        layers.push(layer.key(key).transition(Transition::none()));
    }
    flush(&mut run, &mut layers);
    layers
}

/// A layer the size of the window that only shows inside `clip`.
pub(super) fn inside([l, t, r, b]: [f64; 4], size: [f64; 2], layer: El) -> El {
    let [l, t, r, b] = [l, t, r, b].map(|v| v as f32);
    el().absolute(l, t)
        .size((r - l).max(0.0), (b - t).max(0.0))
        .clip_rounded(0.0)
        .instant_changes()
        .child(
            el().absolute(-l, -t)
                .size(size[0] as f32, size[1] as f32)
                .child(layer),
        )
}

/// What tools show over the page: selections, areas, corners, the nib and sizes.
pub(super) fn overlays(canvas: &Canvas) -> Vec<El> {
    let view = canvas.board_view();
    if canvas.stage.show.is_some() {
        return tools::laser::view(canvas, &view).into_iter().collect();
    }
    let mut over = Vec::new();
    over.extend(text::field(canvas, &view));
    over.extend(image::overlay(canvas, &view).into_iter().flatten());
    over.extend(crate::pages::layers::panel::highlight::glow(canvas, &view));
    let mut marks = select::handles::overlay(canvas, &view);
    let accent = canvas.theme.accent;
    if let Work::Erase(eraser::Erasing::Area { from, path }) = &canvas.work {
        let region = canvas.kit.now.eraser.region;
        let area = eraser::area(region, *from, path);
        marks = Some(select::handles::marked(
            marks.unwrap_or_default(),
            &area,
            region,
            &view,
            (canvas.kit.now.eraser.outline_color)
                .map_or(canvas.paper().ink(&canvas.theme), Color::srgb),
        ));
    }
    if let Work::Text(work) = &canvas.work {
        let area = eraser::area(tools::Region::Rect, work.from, &[work.to]);
        marks = Some(select::handles::marked(
            marks.unwrap_or_default(),
            &area,
            tools::Region::Rect,
            &view,
            accent,
        ));
    }
    if let Work::Area(marking) = &canvas.work {
        let region = canvas.kit.now.math.area.region;
        marks = Some(select::handles::marked(
            marks.unwrap_or_default(),
            &marking.outline(region),
            region,
            &view,
            accent,
        ));
    }
    over.extend(marks.map(|shape| {
        select::handles::layer(shape)
            .key("marks")
            .transition(Transition::none())
    }));
    over.extend(
        shapes::overlay(canvas, &view).map(|el| el.key("corners").transition(Transition::none())),
    );
    over.extend(tools::link::badges(canvas, &view));
    over.extend(tools::hide_objects::markers(canvas, &view));
    over.extend(mind_map::node_controls::knobs(canvas, &view));
    over.extend(find::mark(canvas, &view));
    over.extend(tools::laser::view(canvas, &view));
    over.extend(together::marks::view(canvas, &view));
    over.extend(together::cursors::view(canvas, &view));
    if !together::marks::votes(canvas) {
        over.extend(nib(canvas));
        over.extend(erasing(canvas));
    }
    over.extend(canvas.dropping.then(|| {
        // Letting go here puts the files on the board.
        el().key("drop-here")
            .absolute(6.0, 6.0)
            .size(view.size[0] as f32 - 12.0, view.size[1] as f32 - 12.0)
            .radius(12.0)
            .border(2.0, accent)
            .fill(accent.alpha(0.06))
    }));
    let words = app_settings::on(Set::SizeLabels)
        .then(|| select::handles::readout(canvas).or_else(|| shapes::readout(canvas)))
        .flatten();
    if let (Some(words), Some([x, y])) = (words, canvas.hover) {
        let t = &canvas.theme;
        over.push(
            el().key("readout")
                .absolute(x + 16.0, y + 18.0)
                .px(7.0)
                .py(3.0)
                .radius(6.0)
                .fill(t.surface.alpha(0.92))
                .child(
                    rune::text(words)
                        .font(rune::TextStyle::new(11.5, 500.0).features("'tnum' 1"))
                        .color(t.readout),
                )
                .instant_changes()
                .transition(Transition::none()),
        );
    }
    over
}
