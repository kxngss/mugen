//! A category of settings: a card that folds. The app's settings and the page's are made of these.

use super::panel_controls::*;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::motion::{HOVER, LEAVE, Paced, SPREAD};
use crate::interface::theme::Theme;
use rune::{El, TextStyle, Transition, col, el, row, text};
use std::f32::consts::PI;

pub struct Card {
    /// What it is remembered by once folded or unfolded.
    pub id: String,
    pub name: &'static str,
    pub icon: &'static [&'static str],
    pub about: &'static str,
    /// Something short at its end, and whether that stands out.
    pub note: Option<String>,
    pub lit: bool,
    /// Whether it can be folded.
    pub folds: bool,
    /// For a narrow panel.
    pub slim: bool,
}

/// The room at the sides of what a card holds.
fn pad(slim: bool) -> f32 {
    if slim { 12.0 } else { 16.0 }
}

/// Width of what a card holds, in one `width` wide.
pub fn inside(width: f32, slim: bool) -> f32 {
    width - 2.0 * pad(slim) - 2.0
}

impl Card {
    /// The card around `body`, which there is only while it is unfolded.
    pub fn view(self, body: Option<El>, width: f32, t: &Theme) -> El {
        let open = body.is_some();
        let pad = pad(self.slim);
        let [high, box_size] = if self.slim {
            [50.0, 28.0]
        } else {
            [56.0, 32.0]
        };
        let words = col()
            .gap(2.0)
            .grow(1.0)
            .shrink()
            .child(
                text(self.name)
                    .font(TextStyle::new(14.0, 580.0))
                    .color(t.ink)
                    .truncate(),
            )
            .children(
                (!self.about.is_empty()).then(|| label(self.about, 12.0, t.quiet).truncate()),
            );
        let head = row()
            .size(width - 2.0, high)
            .px(pad)
            .gap(12.0)
            .items_center()
            .child(
                el().size(box_size, box_size)
                    .center()
                    .fill(t.highlight.alpha(if open { 0.10 } else { 0.05 }))
                    .motion(HOVER.spring())
                    .child(line_icon(
                        self.icon,
                        17.0,
                        if open { t.ink } else { t.icon },
                    )),
            )
            .child(words)
            .children(
                self.note
                    .map(|note| label(note, 12.0, if self.lit { t.readout } else { t.quiet })),
            );
        let head = if self.folds {
            let id = self.id.clone();
            pressable(
                format!("fold-{id}"),
                self.name,
                t,
                move |c: &mut Canvas, _| {
                    c.app_shell.turn(&id);
                },
            )
            .expanded(open)
            .size(width - 2.0, high)
            .child(
                head.child(
                    line_icon(CHEVRON, 15.0, t.icon)
                        .rotate(if open { PI } else { 0.0 })
                        .rotate_motion(SPREAD),
                ),
            )
        } else {
            head
        };
        let body = body.map(|body| {
            col()
                .key("lines")
                .w(width - 2.0)
                .px(pad)
                .pb(if self.slim { pad } else { 8.0 })
                .child(body)
                .transition(
                    Transition::offset(0.0, -10.0)
                        .combined(Transition::opacity())
                        .paced(SPREAD, LEAVE),
                )
        });
        col()
            .key(format!("card-{}", self.id))
            .role("group")
            .label(self.name)
            .w(width)
            .fill(t.highlight.alpha(0.028))
            .border(1.0, hairline(t))
            .child(head)
            .child(
                col()
                    .key("room")
                    .w(width - 2.0)
                    .animated_height_auto(open, SPREAD)
                    .children(body),
            )
    }
}
