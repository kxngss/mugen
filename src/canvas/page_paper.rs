//! The paper of the open page: trying, setting and sharing its settings, and fitting it to the ink.

use super::Canvas;
use super::history::Edit;
use crate::app_settings::Set;
use crate::object;
use crate::pages::paper::{self, Paper, Unit};
use crate::pages::paper_shader::Tide;
use rune::Color;

impl Canvas {
    /// `paper` for the page at `index`: a sheet that has just got edges goes around the page's ink,
    /// or else around what is in view. Any other stays where the page's is.
    fn placed(&self, index: usize, mut paper: Paper) -> Paper {
        let page = &self.pages[index];
        paper.center = match object::extent(&page.shown()) {
            _ if !page.paper.infinite || paper.infinite => page.paper.center,
            Some([l, t, r, b]) => [(l + r) / 2.0, (t + b) / 2.0],
            None => {
                let middle = self.middle(self.viewport()).map(f64::from);
                [0, 1].map(|i| (middle[i] - page.origin[i]) / page.zoom)
            }
        };
        paper
    }

    /// Changes the current page's settings, as one edit that undo takes back.
    pub fn set_paper(&mut self, paper: Paper) {
        self.settle_paper();
        self.lay(self.placed(self.active, paper));
    }

    /// `set_paper` for a sheet that has its place already.
    fn lay(&mut self, paper: Paper) {
        if paper == *self.paper() {
            return;
        }
        let page = self.active_page_id();
        let other = self.swap_paper(page, paper);
        self.record(Edit::Paper {
            page,
            others: vec![(page, other)],
            template: None,
        });
    }

    /// Shows settings while a control is being dragged. `settle_paper` makes it one edit.
    pub fn try_paper(&mut self, paper: Paper) {
        self.tries += 1;
        let page = &mut self.pages[self.active];
        self.trying.get_or_insert((page.id, page.paper));
        page.paper = Paper {
            center: page.paper.center,
            ..paper
        };
        self.tide = None;
    }

    /// Whether a control of the page is being dragged or stepped.
    pub fn trying_paper(&self) -> bool {
        self.trying.is_some()
    }

    /// Records what a dragged control has changed, if it changed anything.
    pub fn settle_paper(&mut self) {
        self.settle_stack();
        let Some((page, before)) = self.trying.take() else {
            return;
        };
        let Some(index) = self.page_index(page) else {
            return;
        };
        let paper = self.pages[index].paper;
        if paper == before {
            return;
        }
        if paper.size != before.size
            && let Some(sheet) = paper.sheet()
        {
            self.frame_world(sheet, self.viewport());
        }
        self.record(Edit::Paper {
            page,
            others: vec![(page, before)],
            template: None,
        });
    }

    /// Puts back what was there before a drag that was called off.
    pub fn drop_paper(&mut self) {
        self.tries += 1;
        if let Some((page, before)) = self.trying.take()
            && let Some(index) = self.page_index(page)
        {
            self.pages[index].paper = before;
        }
    }

    /// Gives every page, and those still to come, the current page's settings, as one edit.
    /// Each sheet stays where it is on its own board.
    pub fn save_to_all(&mut self) {
        self.settle_paper();
        if self.saved_to_all() {
            return;
        }
        let paper = *self.paper();
        let mut others = Vec::new();
        for index in 0..self.pages.len() {
            if !self.pages[index].paper.same(&paper) {
                let id = self.pages[index].id;
                let paper = self.placed(index, paper);
                others.push((id, self.swap_paper(id, paper)));
            }
        }
        let template = Paper {
            center: [0.0; 2],
            ..paper
        };
        let template = Some(std::mem::replace(&mut self.template, template));
        let page = self.active_page_id();
        self.record(Edit::Paper {
            page,
            others,
            template,
        });
    }

    /// Whether every page, and those still to come, have the current page's settings.
    pub fn saved_to_all(&self) -> bool {
        let paper = self.paper();
        self.template.same(paper) && self.pages.iter().all(|page| page.paper.same(paper))
    }

    /// Whether ink lies past the edge of the sheet, where it does not show.
    pub fn ink_past_edge(&self) -> bool {
        let ink = object::extent(&self.page().shown());
        matches!((ink, self.paper().sheet()), (Some([l, t, r, b]), Some(sheet))
            if l < sheet[0] || t < sheet[1] || r > sheet[2] || b > sheet[3])
    }

    /// Makes the sheet hold all of the page's ink, with a margin.
    pub fn fit_page_to_ink(&mut self) {
        self.settle_paper();
        if let Some([l, t, r, b]) = object::extent(&self.page().shown()) {
            let margin = 20.0 * Unit::Mm.pixels(self.paper().dpi);
            self.lay(Paper {
                infinite: false,
                size: [r - l, b - t].map(|v| paper::clamp(v + margin, &paper::SIDE)),
                center: [(l + r) / 2.0, (t + b) / 2.0],
                ..*self.paper()
            });
        }
    }

    /// Puts `paper` on a page and returns what was there. A sheet that changed shape is framed.
    pub(super) fn swap_paper(&mut self, id: usize, paper: Paper) -> Paper {
        let Some(index) = self.page_index(id) else {
            return paper;
        };
        let active = index == self.active;
        let from = self.showing();
        let other = std::mem::replace(&mut self.pages[index].paper, paper);
        let reshaped = (other.infinite, other.size) != (paper.infinite, paper.size);
        if let Some(sheet) = paper.sheet().filter(|_| reshaped) {
            if active {
                self.frame_world(sheet, self.viewport());
            } else {
                let camera = self.framing(sheet, self.viewport());
                (self.pages[index].origin, self.pages[index].zoom) = camera;
            }
        }
        // A page change that has not begun to show carries this change along.
        if active
            && self.plays(Set::PaperSettings)
            && !self.tide.as_ref().is_some_and(Tide::waiting)
        {
            let hold = Paper {
                color: paper.color,
                border: paper.border,
                model_color: paper.model_color,
                ..other
            } == paper;
            self.tide = Some(Tide::setting(from, hold));
        }
        other
    }

/// Paper of the one colour gets the other. This is no edit: the preview's board takes on the colour
    /// of the area it is shown in.
    pub fn dye(&mut self, from: u32, to: u32) {
        for page in &mut self.pages {
            if page.paper.color == Some(from) {
                page.paper.color = Some(to);
            }
        }
    }

    pub fn paper(&self) -> &Paper {
        &self.page().paper
    }

    /// The colour around the page: the paper itself where it has no edges.
    pub fn back(&self) -> Color {
        let paper = self.paper();
        if paper.infinite {
            paper.fill(&self.theme)
        } else {
            self.theme.desk
        }
    }
}
