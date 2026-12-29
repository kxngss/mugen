//! The presets of the picked tool, and keeping the present settings as a new one.

use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::motion::{GLIDE, LEAVE, PRESS, Paced, RELEASE};
use crate::interface::panel_controls::{CHECK, CLOSE as CROSS, KEEP, hairline, pressable, well};
use crate::interface::pointers::dress;
use crate::interface::surfaces::words;
use crate::tools::Tool;
use rune::{Anim, Cursor, El, Key, KeyEvent, TextEdit, TextStyle, Transition, Tx, row, text_input};

/// Named styles: a click takes one, and the last button keeps the settings as a new one.
pub(super) fn presets(c: &Canvas, tool: Tool, width: f32) -> El {
    let t = c.theme();
    let chip = |key: String, name: String| {
        row()
            .key(key)
            .role("button")
            .label(name.clone())
            .focusable(true)
            .hit()
            .focus_ring(1.5, 0.0, t.focus)
            .cursor(dress(Cursor::Pointer))
            .items_center()
            .h(28.0)
            .px(10.0)
            .gap(6.0)
            .radius(14.0)
            .fill(well(t))
            .border(1.0, hairline(t))
            .hover_fill(t.highlight.alpha(0.09))
            .press_fill(t.highlight.alpha(0.14))
            .hover_motion(Anim::INSTANT, LEAVE)
            .press_scale(0.95)
            .press_motion(PRESS, RELEASE)
            .transition(Transition::scale(0.7).paced(GLIDE, LEAVE))
            .child(words(name, 12.0, t.ink))
    };
    let all = c.kit.presets_of(tool).into_iter().map(|(preset, own)| {
        let name = preset.name.clone();
        let remove = own.then(|| {
            let name = name.clone();
            pressable(
                format!("forget-{name}"),
                tr!("export.menus.delete_name", name = name),
                t,
                move |c, _| {
                    c.delete_preset(tool, &name);
                },
            )
            .size(16.0, 16.0)
            .center()
            .radius(8.0)
            .child(line_icon(CROSS, 9.0, t.quiet))
        });
        chip(
            format!("preset-{}-{name}", u8::from(own)),
            if own {
                name
            } else {
                crate::interface::i18n::label(&name).to_owned()
            },
        )
        .on_press(move |c: &mut Canvas| c.use_preset(&preset))
        .children(remove)
    });
    let save = match &c.dock.naming {
        None => chip("preset-save".into(), tr!("file.save").into())
            .help(tr!("toolbar.panel.save_these_settings_as_a_preset"))
            .on_press(|c: &mut Canvas, tx: &mut Tx| {
                c.dock.naming = Some(TextEdit::default());
                tx.focus_when_shown("type-preset", false);
            })
            .child(line_icon(KEEP, 12.0, t.icon)),
        Some(edit) => row()
            .key("preset-naming")
            .items_center()
            .gap(4.0)
            .transition(Transition::scale(0.8).paced(GLIDE, LEAVE))
            .child(
                text_input(edit, TextStyle::new(12.0, 500.0))
                    .single_line()
                    .key("type-preset")
                    .label(tr!("settings.preset_name"))
                    .placeholder(tr!("export.groups.name"), t.quiet)
                    .size(130.0, 28.0)
                    .padding(6.0)
                    .radius(14.0)
                    .color(t.ink)
                    .fill(t.canvas)
                    .border(1.0, t.focus)
                    .on_edit_opt(|c: &mut Canvas| c.dock.naming.as_mut())
                    .on_submit(move |c: &mut Canvas, tx: &mut Tx| keep(c, tool, tx))
                    .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                        let escape = key.key == Key::Escape;
                        if escape {
                            c.dock.naming = None;
                            tx.focus_when_shown("preset-save", true);
                        }
                        escape
                    }),
            )
            .child(
                pressable(
                    "preset-keep",
                    tr!("settings.save_preset"),
                    t,
                    move |c, tx| keep(c, tool, tx),
                )
                .size(28.0, 28.0)
                .center()
                .radius(14.0)
                .press_scale(0.9)
                .child(line_icon(CHECK, 14.0, t.icon)),
            ),
    };
    row()
        .key("tool-presets")
        .role("group")
        .label(tr!("export.window.presets"))
        .w(width)
        .flex_wrap()
        .gap(6.0)
        .children(all)
        .children(features::places::has("preset-save").then_some(save))
}

fn keep(c: &mut Canvas, tool: Tool, tx: &mut Tx) {
    let name = c.dock.naming.as_ref().map(|edit| edit.text.clone());
    if name.is_some_and(|name| c.save_preset(tool, &name)) {
        c.dock.naming = None;
        tx.focus_when_shown("preset-save", false);
    }
}
