//! The pages as they will come out: one that is large and can be looked at closely, or all in a
//! grid.

use super::preview_images::{Info, Want};
use super::{Dialog, area, pick, shown, tell};
use crate::canvas::Canvas;
use crate::interface::dialog_controls::icon;
use crate::interface::dialog_parts::{PANEL, SMALL};
use crate::interface::motion::{HOVER, Paced, SLIDE};
use crate::interface::panel_controls::{CHECK, label, pressable};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use crate::interface::theme::area::Area;
use crate::object::image::art;
use crate::pages::paper::Unit;
use rune::{
    Color, Cursor, Drag, El, GrowthSpec, MagnifyEvent, Phase, ScrollSpec, TextStyle, Transition,
    Tx, WheelEvent, col, el, row, text,
};
use std::ops::RangeInclusive;

/// The large page, which the arrow keys flip.
pub const SHEET: &str = "export-page";
/// The line under the large page.
const STRIP: f32 = 48.0;
/// Around the large page.
const AIR: f32 = 28.0;
/// Points of the window in a point of paper, which a sheet is measured in.
const ZOOM: RangeInclusive<f64> = 0.05..=32.0;
/// Of the window's points, as many as an inch on paper has.
pub const REAL: f64 = 96.0 / 72.0;
/// The longest side of a picture of all of a sheet, in pixels. Closer up there is one of what is
/// in view.
const LONGEST: f64 = 2000.0;
/// Those begin and end at multiples of this many pixels, so moving a little needs no new one.
const STEP: f64 = 256.0;
/// Turning the wheel this far goes to another page.
const TURN: f32 = 60.0;
const LEAST: f32 = 168.0;
const APART: f32 = 18.0;
const NAME: f32 = 36.0;

/// How large everything of a sheet fits.
fn fit(size: [f64; 2], [w, h]: [f32; 2]) -> f64 {
    let room = [w - 2.0 * AIR, h - 2.0 * AIR].map(|v| f64::from(v.max(1.0)));
    (room[0] / size[0].max(1.0))
        .min(room[1] / size[1].max(1.0))
        .clamp(*ZOOM.start(), *ZOOM.end())
}

impl Dialog {
    pub fn sheet(&self) -> Option<&Info> {
        self.preview.sheets.get(self.look.at)
    }

    /// How large the sheet is shown.
    pub fn scale(&self) -> f64 {
        let fits = |info: &Info| fit(info.size, self.look.room.get());
        let whole = self.sheet().map_or(1.0, fits);
        self.look.zoom.unwrap_or(whole)
    }

    /// Zooms by a factor, keeping what is at a place in view, which is given from the middle.
    pub fn magnify(&mut self, by: f64, at: [f64; 2]) {
        if self.look.grid || self.sheet().is_none() {
            return;
        }
        let from = self.scale();
        let to = (from * by).clamp(*ZOOM.start(), *ZOOM.end());
        self.look.zoom = Some(to);
        let pan = self.look.pan;
        self.look.pan = [0, 1].map(|i| at[i] + (pan[i] - at[i]) * to / from);
        self.hold();
    }

    /// Keeps the sheet from leaving the room.
    fn hold(&mut self) {
        let scale = self.scale();
        let Some(size) = self.sheet().map(|info| info.size) else {
            return;
        };
        let room = self.look.room.get().map(f64::from);
        for i in 0..2 {
            let over = (size[i] * scale - room[i]) / 2.0 + f64::from(AIR);
            let most = over.max(0.0);
            self.look.pan[i] = self.look.pan[i].clamp(-most, most);
        }
    }

    /// Whether some of the sheet is out of view.
    fn spills(&self) -> bool {
        let scale = self.scale();
        let room = self.look.room.get();
        self.sheet()
            .is_some_and(|info| (0..2).any(|i| info.size[i] * scale > f64::from(room[i]) - 1.0))
    }
}

/// A sheet's size, as people say it.
pub fn told(size: [f64; 2], unit: Unit) -> String {
    let [w, h] = size.map(|v| match unit {
        Unit::Mm => format!("{:.0}", v / 72.0 * 25.4),
        _ => unit.show(v / super::PIXEL, 96),
    });
    format!("{w} × {h} {}", unit.name())
}

/// A box to tick.
fn tick(
    key: String,
    name: String,
    on: bool,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let mark = icon(CHECK, 13.0, a.deep)
        .opacity(if on { 1.0 } else { 0.0 })
        .opacity_motion(HOVER);
    let edge = if on {
        a.accent
    } else {
        a.highlight.alpha(0.34)
    };
    pressable(key, name, a, press)
        .role("checkbox")
        .checked(on)
        .size(28.0, 28.0)
        .radius(SMALL)
        .center()
        .child(
            el().size(18.0, 18.0)
                .center()
                .radius(SMALL)
                .fill(if on { a.accent } else { Color::TRANSPARENT })
                .motion(HOVER.spring())
                .border(1.5, edge)
                .child(mark),
        )
}

fn include(dialog: &Dialog, info: &Info, key: &str, a: &Area) -> El {
    let page = info.spot.0;
    let on = dialog.picked.get(page) == Some(&true);
    let name = tr!("export.stage.include_name", name = info.name);
    tick(
        format!("{key}-{page}-{}", info.spot.1),
        name,
        on,
        a,
        move |c, _| {
            pick(c, page);
        },
    )
}

/// A sheet's picture on something that looks like paper.
pub fn paper(shown: [f32; 2], picture: Option<El>, t: &Theme) -> El {
    let [w, h] = shown;
    let blank = el()
        .absolute(0.0, 0.0)
        .size(w, h)
        .fill(t.highlight.alpha(0.06));
    surfaces::floating(el(), 14.0, t)
        .size(w, h)
        .child(match picture {
            Some(picture) => picture
                .key("there")
                .transition(Transition::opacity().paced(HOVER, HOVER)),
            None => blank,
        })
        .child(
            el().absolute(0.0, 0.0)
                .size(w, h)
                .border(1.0, t.highlight.alpha(0.12))
                .a11y_hidden(),
        )
}

/// What lies on the desk.
pub fn view(c: &Canvas, dialog: &Dialog, size: [f32; 2], a: &Area) -> El {
    if dialog.look.grid {
        grid(dialog, size)
    } else {
        large(c, dialog, size, a)
    }
}

fn large(c: &Canvas, dialog: &Dialog, [w, h]: [f32; 2], a: &Area) -> El {
    let room = [w, (h - STRIP).max(1.0)];
    dialog.look.room.set(room);
    let Some(info) = dialog.sheet() else {
        return el().size(w, h);
    };
    let on = dialog.picked.get(info.spot.0) == Some(&true);
    let scale = dialog.scale();
    let shown = info.size.map(|v| (v * scale) as f32);
    let place = [0, 1].map(|i| (room[i] - shown[i]) / 2.0 + dialog.look.pan[i] as f32);
    let dense = f64::from(art::dense());
    let full = info.size.map(|v| v * scale * dense);
    let small = (LONGEST / full[0].max(full[1])).min(1.0);
    let pixels = |v: f64| (v.round() as u32).max(1);
    let shot = dialog.preview.shot(Want {
        spot: info.spot,
        size: full.map(|v| pixels(v * small)),
        part: None,
    });
    let mut picture = shot.map(|shot| {
        el().absolute(0.0, 0.0)
            .size(shown[0], shown[1])
            .pixels(shot.image.pixels())
    });
    if small < 1.0 {
        let part = [0, 1].map(|i| {
            let from = (f64::from(-place[i]) * dense).max(0.0);
            let to = (f64::from(room[i] - place[i]) * dense).min(full[i]);
            let from = (from / STEP).floor() * STEP;
            let to = ((to / STEP).ceil() * STEP).min(full[i].round());
            [from as u32, (to - from).max(1.0) as u32]
        });
        let close = dialog.preview.close(Want {
            spot: info.spot,
            size: full.map(pixels),
            part: Some([part[0][0], part[1][0], part[0][1], part[1][1]]),
        });
        // The part it has, wherever the sheet has gone since.
        let close = close.and_then(|shot| {
            let [x, y, w, h] = shot.want.part?.map(|v| (f64::from(v) / dense) as f32);
            Some(el().absolute(x, y).size(w, h).pixels(shot.image.pixels()))
        });
        picture = picture.map(|under| {
            el().absolute(0.0, 0.0)
                .size(shown[0], shown[1])
                .child(under)
                .children(close)
        });
    }
    let count = dialog.preview.sheets.len();
    let told = tr!(
        "export.stage.current_total_of_count",
        current = info.name,
        total = dialog.look.at + 1,
        count = count
    );
    let spills = dialog.spills();
    let sheet = paper(shown, picture, a)
        .opacity(if on { 1.0 } else { 0.35 })
        .opacity_motion(HOVER);
    let sheet = el()
        .key(format!("export-sheet-{}-{}", info.spot.0, info.spot.1))
        .absolute(place[0], place[1])
        .size(shown[0], shown[1])
        .instant_changes()
        .transition(
            Transition::offset(30.0 * dialog.look.dir, 0.0)
                .combined(Transition::opacity())
                .paced(SLIDE, HOVER),
        )
        .a11y_hidden()
        .child(sheet);
    let desk = el()
        .key(SHEET)
        .role("img")
        .label(told)
        .focusable(true)
        .focus_ring(1.5, -3.0, a.focus)
        .size(room[0], room[1])
        .radius(PANEL)
        .clip_rounded(0.0)
        .hit()
        .cursor(dress(if spills {
            Cursor::Grab
        } else {
            Cursor::Default
        }))
        .on_drag(|c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            tell(c, |dialog| {
                if d.phase == Phase::Down {
                    dialog.look.held = dialog.look.pan;
                }
                let by = [d.dx, d.dy].map(f64::from);
                dialog.look.pan = [0, 1].map(|i| dialog.look.held[i] + by[i]);
                dialog.hold();
            });
        })
        .on_wheel(|c: &mut Canvas, wheel: WheelEvent, _: &mut Tx| {
            tell(c, |dialog| {
                let room = dialog.look.room.get();
                let at = [wheel.x - room[0] / 2.0, wheel.y - room[1] / 2.0].map(f64::from);
                if wheel.mods.cmd {
                    dialog.magnify((-f64::from(wheel.dy) * 0.004).exp(), at);
                } else if dialog.spills() && dialog.look.zoom.is_some() {
                    dialog.look.pan[0] -= f64::from(wheel.dx);
                    dialog.look.pan[1] -= f64::from(wheel.dy);
                    dialog.hold();
                } else {
                    dialog.look.wheel += wheel.dy;
                    if dialog.look.wheel.abs() >= TURN {
                        dialog.flip(if dialog.look.wheel > 0.0 { 1 } else { -1 });
                        dialog.look.wheel = 0.0;
                    }
                }
            });
            true
        })
        .on_magnify(|c: &mut Canvas, pinch: MagnifyEvent, _: &mut Tx| {
            tell(c, |dialog| {
                let room = dialog.look.room.get();
                let at = [pinch.x - room[0] / 2.0, pinch.y - room[1] / 2.0].map(f64::from);
                dialog.magnify(f64::from(1.0 + pinch.delta).max(0.05), at);
            });
            true
        })
        .child(sheet);
    let size = self::told(info.size, c.presets.unit());
    let strip = row()
        .size(w, STRIP)
        .px(12.0)
        .gap(6.0)
        .items_center()
        .justify_center()
        .child(include(dialog, info, "export-include", a))
        .child(
            text(info.name.clone())
                .font(TextStyle::new(13.5, 540.0))
                .color(if on { a.ink } else { a.quiet })
                .shrink()
                .truncate(),
        )
        .child(label(size, 12.5, a.quiet).ml(6.0))
        .children((!on).then(|| label(tr!("export.stage.not_included"), 12.5, a.quiet).ml(6.0)));
    col().size(w, h).child(desk).child(strip)
}

/// How many cards go beside each other, and how large they are.
fn cards(width: f32) -> (usize, [f32; 2]) {
    let room = (width - 2.0 * AIR).max(1.0);
    let columns = (((room + APART) / (LEAST + APART)) as usize).max(1);
    let wide = ((room + APART) / columns as f32 - APART).floor().max(1.0);
    (columns, [wide, (wide * 1.12).floor()])
}

fn grid(dialog: &Dialog, [w, h]: [f32; 2]) -> El {
    let (columns, card) = cards(w);
    let pitch = card[1] + NAME + APART;
    let rows = dialog.preview.sheets.len().div_ceil(columns);
    let wide = columns as f32 * (card[0] + APART) - APART;
    let all = col()
        .key("export-cards")
        .w(wide)
        .growth(GrowthSpec::default())
        .virtual_rows(
            rows,
            pitch,
            |_: &Canvas, i| format!("export-row-{i}").into(),
            move |c: &Canvas, i| {
                let line = row().size(wide, pitch).gap(APART).items_start();
                let Some(dialog) = shown(c) else {
                    return line;
                };
                let all = dialog.preview.sheets.iter().enumerate();
                let some = all.skip(i * columns).take(columns);
                line.children(some.map(|(at, info)| small(dialog, at, info, card)))
            },
        );
    col()
        .key("export-grid")
        .role("list")
        .label(tr!("export.pages"))
        .size(w, h)
        .px(((w - wide) / 2.0).max(0.0).floor())
        .pt(AIR)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(20.0)
        .child(all)
}

fn small(dialog: &Dialog, at: usize, info: &Info, [w, h]: [f32; 2]) -> El {
    let a = &area();
    let on = dialog.picked.get(info.spot.0) == Some(&true);
    let room = [w - 24.0, h - 24.0].map(f64::from);
    let scale = (room[0] / info.size[0].max(1.0)).min(room[1] / info.size[1].max(1.0));
    let shown = info.size.map(|v| ((v * scale) as f32).max(1.0));
    let dense = art::dense();
    let shot = dialog.preview.shot(Want {
        spot: info.spot,
        size: shown.map(|v| ((v * dense).round() as u32).max(1)),
        part: None,
    });
    let picture = shot.map(|shot| {
        el().absolute(0.0, 0.0)
            .size(shown[0], shown[1])
            .pixels(shot.image.pixels())
    });
    let here = at == dialog.look.at;
    let name = tr!("export.stage.look_at_name", name = info.name);
    let button = pressable(format!("export-card-{at}"), name, a, move |c, tx| {
        tell(c, |dialog| {
            dialog.go(at);
            dialog.look.grid = false;
        });
        tx.focus_when_shown(SHEET, tx.focus_visible());
    })
    .press_on_return()
    .size(w, h)
    .radius(PANEL)
    .center()
    .fill(if here {
        a.highlight.alpha(0.07)
    } else {
        Color::TRANSPARENT
    })
    .child(
        paper(shown, picture, a)
            .opacity(if on { 1.0 } else { 0.35 })
            .opacity_motion(HOVER),
    );
    col().w(w).child(button).child(
        row()
            .size(w, NAME)
            .items_center()
            .child(include(dialog, info, "export-tick", a))
            .child(
                text(info.name.clone())
                    .font(TextStyle::new(12.5, 500.0))
                    .color(if on { a.readout } else { a.quiet })
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(label((at + 1).to_string(), 12.0, a.quiet).pr(6.0)),
    )
}
