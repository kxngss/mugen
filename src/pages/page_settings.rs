//! The panel that sets up the current page. It docks to the side the pages bar is on while the other
//! controls make way, and everything it changes shows on the page at once.

pub mod color_picker;
pub mod menus;
mod sections;
mod size_fields;

use crate::canvas::Canvas;
use crate::interface::color_wheel::Hsv;
use crate::interface::icons::line_icon;
use crate::interface::layout::{self, Corner};
use crate::interface::motion::{DOCK, Paced, UNDOCK};
use crate::interface::panel_controls::*;
use crate::interface::pointers::dress;
use crate::interface::settings_card::inside;
use crate::interface::theme::Theme;
use crate::interface::surfaces;
use crate::pages::paper::Paper;
use color_picker::Target;
use rune::{
    Align, Cursor, Drag, El, HelpLook, Key, KeyEvent, MagnifyEvent, PointerButton, ScrollSpec,
    Shadow, TextEdit, TextStyle, Transition, Tx, col, el, row, text,
};
use sections::categories;
use size_fields::{FIELDS, Field, commit, value};

pub const WIDTH: f32 = 340.0;
const PAD: f32 = 20.0;
/// Room beside the cards.
const EDGE: f32 = 12.0;

const HEADER: f32 = 94.0;
const FOOTER: f32 = 104.0;

/// A menu or picker over the panel. One is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Popup {
    Presets,
    Format,
    Dpi,
    Color(Target),
}

impl Popup {
    /// Key of the control it hangs from.
    fn key(self) -> &'static str {
        match self {
            Self::Presets => "presets",
            Self::Format => "format",
            Self::Dpi => "dpi",
            Self::Color(target) => target.key(),
        }
    }
}

/// A preset's name being typed: a new one's, or that of the preset at `index`.
struct Naming {
    index: Option<usize>,
    edit: TextEdit,
    focused: bool,
    /// The name was turned down: empty, or another preset has it.
    refused: bool,
}

/// The open panel.
pub struct Panel {
    drafts: [TextEdit; FIELDS.len()],
    /// What each draft was last filled with, so typing is told apart from the page changing.
    shown: [String; FIELDS.len()],
    typing: Option<Field>,
    popup: Option<Popup>,
    naming: Option<Naming>,
    /// The preset just deleted, while its menu stays open.
    removed: Option<(usize, crate::pages::paper_presets::Preset)>,
    hsv: Hsv,
    /// Width and height of the model's cell change together.
    linked: bool,
    /// The length a scrubbed label started from.
    scrub: f64,
    page: usize,
}

impl Panel {
    fn new(c: &Canvas) -> Self {
        let [a, b] = c.paper().cell;
        Self {
            drafts: Default::default(),
            shown: Default::default(),
            typing: None,
            popup: None,
            naming: None,
            removed: None,
            hsv: Hsv::default(),
            linked: a == b,
            scrub: 0.0,
            page: c.active_page_id(),
        }
    }

    /// Whether a field has the keyboard, so keys belong to it.
    pub fn typing(&self) -> bool {
        self.typing.is_some() || self.naming.as_ref().is_some_and(|n| n.focused)
    }

    /// Whether a menu or the colour picker is open over the panel.
    pub fn has_popup(&self) -> bool {
        self.popup.is_some()
    }
}

/// Refills the fields whose value changed under them: by a control, undo or another page.
pub fn sync(c: &mut Canvas) -> bool {
    if c.settings.is_none() {
        return false;
    }
    let page = c.active_page_id();
    let values = FIELDS.map(|field| value(c, field));
    let [a, b] = c.paper().cell;
    let picked = match c.settings.as_ref().and_then(|p| p.popup) {
        Some(Popup::Color(target)) => Some(target.shown(c.paper(), c.theme())),
        _ => None,
    };
    let Some(panel) = &mut c.settings else {
        return false;
    };
    let mut changed = false;
    if panel.page != page {
        (panel.page, panel.popup, panel.naming) = (page, None, None);
        panel.linked = a == b;
        changed = true;
    }
    if let Some(rgb) = picked {
        panel.hsv = panel.hsv.follow(rgb);
    }
    for (i, value) in values.into_iter().enumerate() {
        if panel.shown[i] != value {
            panel.drafts[i].replace_text(&value);
            panel.shown[i] = value;
            changed = true;
        }
    }
    changed
}

/// Changes one thing about the current page, as one edit.
fn change(c: &mut Canvas, edit: impl FnOnce(&mut Paper)) {
    c.settle_paper();
    let mut paper = *c.paper();
    edit(&mut paper);
    c.set_paper(paper);
    sync(c);
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    c.app_settings = None;
    if c.stock.is_open() {
        crate::tools::components::shut(c, tx);
    }
    crate::pages::pages_bar::settle(c);
    c.sidebar.menu = None;
    c.layers.forget();
    let panel = Panel::new(c);
    c.refit(|c| c.settings = Some(panel));
    sync(c);
    tx.focus("settings-done", tx.focus_visible());
}

pub fn close(c: &mut Canvas, tx: &mut Tx) {
    dismiss(c);
    settle(c);
    c.refit(|c| c.settings = None);
    let back = if c.sidebar.is_open() {
        "page-settings"
    } else {
        "page-settings-closed"
    };
    tx.focus(back, tx.focus_visible());
}

/// Takes what is being typed in the panel.
pub fn settle(c: &mut Canvas) {
    if let Some(field) = c.settings.as_ref().and_then(|p| p.typing) {
        commit(c, field);
    }
}

fn show(c: &mut Canvas, popup: Popup) {
    c.settle_paper();
    let color = match popup {
        Popup::Color(target) => target.shown(c.paper(), c.theme()),
        _ => 0,
    };
    if let Some(panel) = &mut c.settings {
        panel.popup = Some(popup);
        panel.naming = None;
        panel.hsv = panel.hsv.follow(color);
    }
    sync(c);
}

/// Closes the open popup, keeping what was typed or dragged in it.
fn dismiss(c: &mut Canvas) {
    if c.settings
        .as_ref()
        .is_some_and(|p| p.typing == Some(Field::Hex))
    {
        commit(c, Field::Hex);
    }
    c.settle_paper();
    if let Some(panel) = &mut c.settings
        && panel.popup.take().is_some()
    {
        panel.typing = None;
        panel.naming = None;
        panel.removed = None;
    }
}

fn dismiss_to(c: &mut Canvas, _: &mut Tx) {
    dismiss(c);
}

/// Starts naming the current page's settings, or renames the preset at `index`.
fn start_naming(c: &mut Canvas, index: Option<usize>, tx: &mut Tx) {
    let name = match index {
        Some(i) => c.presets.saved().get(i).map(|p| p.name.clone()),
        None => Some(c.page().name.clone()),
    };
    let (Some(name), Some(panel)) = (name, &mut c.settings) else {
        return;
    };
    // All of it selected, so typing replaces it.
    let mut edit = TextEdit::new(name);
    edit.anchor = 0;
    panel.naming = Some(Naming {
        index,
        edit,
        focused: true,
        refused: false,
    });
    tx.focus_when_shown("preset-name", true);
}

fn stop_naming(c: &mut Canvas) {
    if let Some(panel) = &mut c.settings {
        panel.naming = None;
    }
}

fn finish_naming(c: &mut Canvas, tx: &mut Tx) {
    let paper = *c.paper();
    let Some(naming) = c.settings.as_mut().and_then(|p| p.naming.as_mut()) else {
        return;
    };
    let name = naming.edit.text.to_owned();
    let index = naming.index;
    let done = match index {
        Some(i) => c.presets.rename(i, &name),
        None => c.presets.save(&name, paper),
    };
    if done {
        stop_naming(c);
        let back = index.map_or("presets".to_owned(), |i| format!("preset-{i}"));
        tx.focus_when_shown(back, tx.focus_visible());
    } else if let Some(naming) = c.settings.as_mut().and_then(|p| p.naming.as_mut()) {
        naming.refused = true;
    }
}

/// Where the panel is, its width, and where its content starts: under the window buttons if they
/// reach it.
fn place(viewport: (f32, f32)) -> [f32; 3] {
    let panel = layout::settings(viewport);
    let buttons = layout::buttons(layout::buttons_left(), viewport);
    let top = if layout::overlap(panel, buttons) {
        crate::app::titlebar::BAND
    } else {
        0.0
    };
    [panel[0], panel[2], top]
}

/// The page's name over what it is. Dragging it moves the window, as the strip under it would.
fn header(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    row()
        .size(width, HEADER)
        .pl(PAD)
        .pr(PAD - 8.0)
        .items_center()
        .window_drag_thresholded()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(3.0)
                .child(
                    text(c.page().name.clone())
                        .font(TextStyle::new(23.0, 380.0).tracking(-0.4))
                        .text_gradient(headline(t))
                        .role("heading")
                        .truncate(),
                )
                .child(changing(
                    c.paper().summary(c.presets.unit()),
                    12.5,
                    t.quiet,
                    Align::Start,
                )),
        )
        .child(
            icon_button(
                "settings-done",
                tr!("settings.close_page_settings"),
                CLOSE,
                36.0,
                t,
                close,
            )
            .help_keys(["Esc"]),
        )
}

/// Save to all pages, and what it will do. Once every page matches it says so instead.
fn footer(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let inner = width - 2.0 * PAD;
    let saved = c.saved_to_all();
    let others = c
        .pages()
        .iter()
        .filter(|page| !page.paper.same(c.paper()))
        .count();
    let hint = match (saved, others) {
        (true, _) => tr!("settings.new_pages_start_like_this_one").into(),
        (_, 0) => tr!("settings.makes_new_pages_start_like_this_one").into(),
        (_, 1) => tr!("settings.changes_1_other_page_and_new_ones").into(),
        (_, n) => tr!("settings.changes_n_other_pages_and_new_ones", n = n),
    };
    let (words, icon, color) = if saved {
        (tr!("settings.all_pages_match"), CHECK, t.quiet)
    } else {
        (tr!("settings.save_to_all_pages"), LAYERS, t.ink)
    };
    let [rest, hover, press] = if saved { [well(t); 3] } else { picked_fill(t) };
    let save = pressable("save-to-all", words, t, |c, _| {
        c.save_to_all();
        sync(c);
    })
    .grow(1.0)
    .h(40.0)
    .border(1.0, hairline(t))
    .fill(rest)
    .hover_fill(hover)
    .press_fill(press)
    .child(
        row()
            .key(words)
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .gap(9.0)
            .transition(Transition::blur_replace().paced(SLIDE, HOVER))
            .child(line_icon(icon, 16.0, color))
            .child(text(words).font(TextStyle::new(13.5, 580.0)).color(color)),
    );
    let save = if saved {
        save.disabled(true).cursor(dress(Cursor::Default))
    } else {
        save
    };
    let plain = Paper::default().same(c.paper());
    col()
        .size(width, FOOTER)
        .px(PAD)
        .pt(14.0)
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], hairline(t))
        .child(changing(hint, 12.0, t.quiet, Align::Start).w(inner))
        .child(
            row()
                .gap(8.0)
                .child(
                    off(
                        icon_button(
                            "settings-reset",
                            tr!("settings.reset_this_page"),
                            RESET,
                            40.0,
                            t,
                            |c, _| {
                                change(c, |p| *p = Paper::default());
                            },
                        ),
                        plain,
                    )
                    .border(1.0, hairline(t)),
                )
                .child(save),
        )
}

pub fn view(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    let t = c.theme();
    let panel = c.settings.as_ref()?;
    let [x, width, top] = place(viewport);
    let out = if Corner::now().right() { 1.0 } else { -1.0 };
    let height = viewport.1;
    let body = col()
        .key("settings-body")
        .size(width, (height - top - HEADER - FOOTER).max(0.0))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(28.0)
        .child(
            col()
                .w(width)
                .px(EDGE)
                .pt(4.0)
                .pb(PAD)
                .gap(10.0)
                .children(categories(c, panel, width - 2.0 * EDGE)),
        );
    Some(
        col()
            .key("settings")
            .role("dialog")
            .label(tr!("settings.page_settings"))
            .absolute(x, 0.0)
            .size(width, height)
            .pt(top)
            .box_shadow(Shadow {
                x: -12.0 * out,
                y: 0.0,
                blur: 48.0,
                spread: 0.0,
                color: t.shade.alpha(0.42),
                inset: false,
            })
            .hit()
            .cursor(dress(Cursor::Default))
            .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
            .on_drag(|_: &mut Canvas, _: &mut Drag, _: &mut Tx| {})
            .on_magnify(|_: &mut Canvas, _: MagnifyEvent, _: &mut Tx| true)
            .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                if key.key != Key::Escape {
                    return false;
                }
                // In a field, Escape drops what was typed. Anywhere else it closes the panel.
                let Some(panel) = &mut c.settings else {
                    return false;
                };
                if panel.naming.is_some() {
                    return false;
                }
                let Some(field) = panel.typing else {
                    close(c, tx);
                    return true;
                };
                let i = field as usize;
                panel.drafts[i].replace_text(&panel.shown[i]);
                c.drop_paper();
                sync(c);
                tx.focus("settings-done", true);
                true
            })
            .transition(Transition::offset(out * (width + 40.0), 0.0).paced(DOCK, UNDOCK))
            .child(surfaces::glass(1.0, t))
            .child(header(c, width))
            .child(body)
            .child(footer(c, width))
            .child(
                el().absolute(if out > 0.0 { 0.0 } else { width - 1.0 }, 0.0)
                    .size(1.0, height)
                    .fill(t.rim_light.alpha(0.20))
                    .a11y_hidden(),
            ),
    )
}

/// Square tooltips, like everything else in the panel.
pub fn tooltips(t: &Theme) -> HelpLook {
    HelpLook::system(true)
        .fill(t.raised)
        .ink(t.ink)
        .ring(1.0, t.highlight.alpha(0.2))
        .radius(0.0)
        .padding(9.0, 6.0)
        .font(TextStyle::new(12.0, 500.0))
}

/// The open menu or colour picker.
pub fn popup(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    menus::view(c, inside(place(viewport)[1] - 2.0 * EDGE, true))
}

#[cfg(test)]
mod tests;
