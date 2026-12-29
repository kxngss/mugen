//! The color of a page in the pages bar, or none, and the row of them in its menu.

use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::motion::{HOVER, LEAVE, PRESS, RELEASE};
use crate::interface::pointers::dress;
use crate::interface::theme::Theme;
use rune::{Color, Cursor, El, el, row};

crate::tools::field::choices! {
    /// The color a page has in the pages bar.
    Tint {
        None = "None", Red = "Red", Orange = "Orange", Yellow = "Yellow", Green = "Green",
        Teal = "Teal", Blue = "Blue", Violet = "Violet", Pink = "Pink", Grey = "Grey",
    }
}

impl Tint {
    pub fn color(self) -> Option<Color> {
        Some(Color::srgb(match self {
            Self::None => return None,
            Self::Red => 0xe5484d,
            Self::Orange => 0xf0803c,
            Self::Yellow => 0xe2b714,
            Self::Green => 0x3fa866,
            Self::Teal => 0x22a6a1,
            Self::Blue => 0x3e8bf0,
            Self::Violet => 0x8a63e6,
            Self::Pink => 0xe0579c,
            Self::Grey => 0x8b909a,
        }))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => tr!("settings.none"),
            Self::Red => tr!("theme.red"),
            Self::Orange => tr!("theme.orange"),
            Self::Yellow => tr!("theme.yellow"),
            Self::Green => tr!("theme.green"),
            Self::Teal => tr!("tools.data.teal"),
            Self::Blue => tr!("theme.blue"),
            Self::Violet => tr!("theme.violet"),
            Self::Pink => tr!("theme.pink"),
            Self::Grey => tr!("theme.grey"),
        }
    }

    /// The mark next to a page's name.
    pub fn dot(self, side: f32) -> Option<El> {
        let dot = |color| el().size(side, side).radius(side / 2.0).fill(color);
        self.color().map(dot)
    }
}

/// The key of a color in the menu of a page.
pub fn key(tint: Tint) -> String {
    format!("page-color-{}", tint as usize)
}

/// All colors for page `id`, which has `now`.
pub fn swatches(id: usize, now: Tint, t: &Theme) -> El {
    let swatch = |&tint: &Tint| {
        let on = tint == now;
        let dot = el()
            .key(key(tint))
            .role("menuitemradio")
            .label(tint.name())
            .help(tint.name())
            .checked(on)
            .focusable(true)
            .hit()
            .focus_ring(1.5, 2.0, t.focus)
            .cursor(dress(Cursor::Pointer))
            .size(23.0, 23.0)
            .radius(11.5)
            .center()
            .fill(tint.color().unwrap_or(t.canvas))
            .border(
                if on { 2.0 } else { 1.0 },
                if on { t.ink } else { t.highlight.alpha(0.18) },
            )
            .motion(HOVER.spring())
            .hover_scale(1.1)
            .press_scale(0.88)
            .hover_motion(HOVER, LEAVE)
            .press_motion(PRESS, RELEASE)
            .on_press(move |c: &mut Canvas| {
                c.sidebar.shut_menu();
                c.tint_page(id, tint);
            });
        if tint == Tint::None {
            dot.child(line_icon(&["M5 19L19 5"], 13.0, t.quiet))
        } else {
            dot
        }
    };
    row()
        .key("page-colors")
        .role("group")
        .label(tr!("settings.keys.page_color"))
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .px(10.0)
        .py(7.0)
        .children(Tint::ALL.iter().map(swatch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_color_through_undo_and_a_file() {
        let mut c = Canvas::default();
        let id = c.active_page_id();
        c.tint_page(id, Tint::Teal);
        let bytes = crate::file::mugen_format::encode(&c.board()).unwrap();
        let board = crate::file::mugen_format::decode(&bytes).unwrap();
        assert_eq!(board.pages[0].tint, Tint::Teal);
        c.undo();
        assert_eq!(c.page().tint, Tint::None);
        c.redo();
        assert_eq!(c.page().tint, Tint::Teal);
    }
}
