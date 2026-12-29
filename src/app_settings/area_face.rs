//! What the window is showing: its name, its icon and its colours.

use super::Tab;
use super::categories::{SEARCH, tab_icon};
use crate::interface::dialog_parts::Icon;
use crate::interface::panel_controls::RESET;
use crate::interface::theme::area::{PAPERS, PLAIN};
use rune::Color;

/// What the window is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Area(Tab),
    Found,
    Changed,
}

impl Face {
    pub fn name(self) -> &'static str {
        match self {
            Self::Area(tab) => tab.name(),
            Self::Found => "Found",
            Self::Changed => "Changed",
        }
    }

    /// Its paper and its ink.
    pub fn colors(self) -> [Color; 2] {
        let own = match self {
            Self::Area(tab) => PAPERS[tab as usize],
            _ => PLAIN,
        };
        super::colors(own)
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Area(tab) => tab_icon(tab),
            Self::Found => SEARCH,
            Self::Changed => RESET,
        }
    }
}
