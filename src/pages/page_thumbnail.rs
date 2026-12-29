//! A page as a small picture, for the pages bar and the overview.

use crate::canvas::Page;
use crate::interface::theme::Theme;
use crate::object::frame::View;
use crate::object::{self, Object};
use rune::{Color, El, el};
use std::sync::Arc;

/// A small picture of a page: its ink, or the whole sheet with the ink where it lies on it. With
/// `only` it is that of one layer, as it lies among the others.
pub fn thumbnail(p: &Page, [width, height]: [f32; 2], only: Option<u64>, t: &Theme) -> El {
    let card = el()
        .size(width, height)
        .radius(9.0)
        .border(1.0, t.rim_base.alpha(0.20));
    let fill = p.paper.fill(t);
    let Some(sheet) = p.paper.sheet() else {
        // All that shows, in the middle of 72 by 48, or smaller.
        let size = [width, height].map(f64::from);
        let all = if only.is_some() {
            object::extent(&p.objects)
        } else {
            object::extent(&p.shown())
        };
        let view = all.map(|[l, t, r, b]| {
            let zoom = (size[0] * 60.0 / 72.0 / (r - l)).min(size[1] * 0.75 / (b - t));
            View {
                origin: [
                    size[0] / 2.0 - (l + r) * zoom / 2.0,
                    size[1] / 2.0 - (t + b) * zoom / 2.0,
                ],
                zoom,
                size,
            }
        });
        return card.fill(fill).children(
            view.map(|view| small(p, &view, only, t))
                .into_iter()
                .flatten(),
        );
    };
    let [w, h] = p.paper.size;
    let zoom = (f64::from(width - 12.0) / w).min(f64::from(height - 10.0) / h);
    let view = View {
        origin: [-sheet[0] * zoom, -sheet[1] * zoom],
        zoom,
        size: [w * zoom, h * zoom],
    };
    card.fill(t.desk).center().child(
        el().size(view.size[0] as f32, view.size[1] as f32)
            .fill(fill)
            .clip_rounded(0.0)
            .children(small(p, &view, only, t)),
    )
}

/// Objects in lines and patches, except for images, which are drawn as they are.
pub fn pictured(list: &[Arc<Object>], view: &View, ink: Color) -> Vec<El> {
    let [w, h] = view.size.map(|v| v as f32);
    let image = |o: &Object| o.kind() == object::Kind::Image;
    let runs = list.chunk_by(|a, b| !image(a) && !image(b));
    let drawn = runs.filter_map(|run| {
        if image(&run[0]) {
            return run[0].layer(view, [0.0, 0.0, view.size[0], view.size[1]], ink, true);
        }
        let sketch = object::sketch(run, view.origin, view.zoom, ink);
        Some(el().absolute(0.0, 0.0).size(w, h).shape(sketch))
    });
    drawn.collect()
}

/// What is on a page in lines and patches, through a view of it.
fn small(p: &Page, view: &View, only: Option<u64>, t: &Theme) -> Vec<El> {
    let ink = p.paper.ink(t);
    let draw = |list: &[Arc<Object>], _| {
        let sketch = object::sketch(list, view.origin, view.zoom, ink);
        let [w, h] = view.size.map(|v| v as f32);
        vec![el().absolute(0.0, 0.0).size(w, h).shape(sketch)]
    };
    match only {
        Some(id) => pictured(p.stack.on(&p.objects, id), view, ink),
        None => p.stack.drawn(&p.objects, view, draw),
    }
}
