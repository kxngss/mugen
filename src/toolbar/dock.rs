//! What the bar holds and in which order, how it is laid out, and which of its menus is open.

use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::interface::color_wheel::Hsv;
use crate::interface::layout::Edge;
use crate::tools::{Tool, Value};
use rune::TextEdit;
use crate::app::features::Part;
use rune::prefs::Prefs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Tool(Tool),
    /// Starts a mind map.
    Mind,
    Undo,
    Redo,
    Zoom,
    /// A separator, numbered to tell several apart.
    Gap(u32),
}

impl Item {
    const START: [Self; 15] = [
        Self::Tool(Tool::Pencil),
        Self::Tool(Tool::Eraser),
        Self::Tool(Tool::Text),
        Self::Tool(Tool::Shapes),
        Self::Tool(Tool::Math),
        Self::Tool(Tool::Data),
        Self::Mind,
        Self::Tool(Tool::Select),
        Self::Tool(Tool::Hand),
        Self::Tool(Tool::Laser),
        Self::Gap(1),
        Self::Undo,
        Self::Redo,
        Self::Gap(2),
        Self::Zoom,
    ];

    pub fn id(self) -> String {
        match self {
            Self::Tool(tool) => tool.key().into(),
            Self::Mind => "mind-map".into(),
            Self::Undo => "undo".into(),
            Self::Redo => "redo".into(),
            Self::Zoom => "zoom".into(),
            Self::Gap(n) => format!("gap-{n}"),
        }
    }

    fn read(id: &str) -> Option<Self> {
        if let Some(n) = id.strip_prefix("gap-") {
            return n.parse().ok().map(Self::Gap);
        }
        // Math took the place pictures had in the bar.
        let id = if id == Tool::Image.key() {
            Tool::Math.key()
        } else {
            id
        };
        Self::START.into_iter().find(|item| item.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Tool(tool) => tool.name(),
            Self::Mind => tr!("settings.keys.mind_map"),
            Self::Undo => tr!("edit.undo"),
            Self::Redo => tr!("edit.redo"),
            Self::Zoom => tr!("settings.zoom"),
            Self::Gap(_) => tr!("toolbar.dock.separator"),
        }
    }
}

/// A row of the bar's list in the settings being dragged.
#[derive(Clone)]
pub struct Lift {
    pub from: usize,
    pub to: usize,
    pub by: f32,
}

/// The size that goes by how much of its screen the window fills.
pub const AUTO: usize = 3;
/// Until the system tells.
const SCREEN: (f32, f32) = (1920.0, 1040.0);

#[derive(Clone)]
pub struct Dock {
    pub items: Vec<(Item, bool)>,
    /// Icon size: small, medium, large or `AUTO`.
    pub size: usize,
    /// What a window that fills its screen has, in points.
    pub screen: (f32, f32),
    pub labels: bool,
    /// Whether it is grown into the settings of the picked tool.
    pub open: bool,
    /// Frames the bar waits before it opens, while its settings are made.
    pub waits: u8,
    /// How often it opened. Opened again while it folds, it brings new settings, and the ones on
    /// their way out go on leaving.
    pub times: u32,
    /// The sections that are unfolded, by tool and title. Another one folds the one there is, but
    /// where all were unfolded at once they stay.
    sections: Vec<String>,
    pub search: TextEdit,
    pub shape_search: TextEdit,
    /// The colour setting whose picker is open.
    pub color: Option<(&'static str, Hsv)>,
    pub hex: TextEdit,
    /// The font setting whose list is open.
    pub fonts: Option<&'static str>,
    pub font_search: TextEdit,
    /// The row of that list the arrow keys are on, and the search it belongs to.
    pub font_at: Option<(String, usize)>,
    /// The setting whose number is being typed.
    pub typing: Option<(&'static str, TextEdit)>,
    /// The name of a preset being saved.
    pub naming: Option<TextEdit>,
    /// A setting's value when a drag of its control began.
    pub held: Option<Value>,
    pub lift: Option<Lift>,
    /// How high the user has made the panel of a tool's settings, if they have.
    pub height: Option<f32>,
    /// Whether that is being dragged, for which the bar follows at once.
    pub sizing: bool,
    /// What a trackpad has turned over a tool that is not a whole step yet.
    pub scrolled: f32,
    /// The colours used last, the newest first.
    pub recent: Vec<u32>,
    /// Whether the next click on the board takes a colour.
    pub dropping: bool,
    /// Whether the small picture of the page shows.
    pub minimap: bool,
    /// Where the user moved it to, and where it was when it was taken hold of.
    pub minimap_at: Option<[f32; 2]>,
    pub minimap_grip: [f32; 2],
    /// Its zoom and origin while the view is being dragged on it.
    pub minimap_fit: Option<(f64, [f64; 2])>,
    /// The settings pinned to the top of their tool's panel, by tool and id.
    pins: Vec<String>,
}

type Stored = (Vec<(String, bool)>, f64, bool);
/// Where the height of the panel is kept. Zero stands for the usual one.
const HEIGHT: &str = "bar-panel-height";
const SECTIONS: &str = "bar-panel-sections";
const PINS: &str = "bar-panel-pins";
const RECENT: &str = "bar-recent-colors";
const MINIMAP: &str = "bar-minimap";
const MINIMAP_AT: &str = "bar-minimap-at";
/// How many colours are remembered.
const COLORS: usize = 8;

impl Dock {
    pub fn read(prefs: &Prefs) -> Self {
        let (items, size, labels): Stored = prefs
            .get("bar")
            .unwrap_or_else(|| (Vec::new(), AUTO as f64, false));
        let mut kept: Vec<(Item, bool)> = Vec::new();
        for (id, shown) in &items {
            if let Some(item) = Item::read(id)
                && !kept.iter().any(|(other, _)| *other == item)
            {
                kept.push((item, *shown));
            }
        }
        // Whatever a later version adds joins at the end. Separators only come back by hand.
        for item in Item::START {
            let known = kept.iter().any(|(other, _)| *other == item);
            if !known && (items.is_empty() || !matches!(item, Item::Gap(_))) {
                kept.push((item, true));
            }
        }
        Self {
            items: kept,
            size: if size >= 0.0 {
                (size as usize).min(AUTO)
            } else {
                AUTO
            },
            screen: SCREEN,
            labels,
            open: false,
            waits: 0,
            times: 0,
            sections: prefs.get(SECTIONS).unwrap_or_default(),
            search: TextEdit::default(),
            shape_search: TextEdit::default(),
            color: None,
            hex: TextEdit::default(),
            fonts: None,
            font_search: TextEdit::default(),
            font_at: None,
            typing: None,
            naming: None,
            held: None,
            lift: None,
            height: prefs.get::<f64>(HEIGHT).map(|height| height as f32).filter(|h| *h > 0.0),
            sizing: false,
            scrolled: 0.0,
            recent: prefs.get(RECENT).unwrap_or_default(),
            dropping: false,
            minimap: prefs.get(MINIMAP).unwrap_or(true),
            minimap_at: prefs.get(MINIMAP_AT),
            minimap_grip: [0.0; 2],
            minimap_fit: None,
            pins: prefs.get(PINS).unwrap_or_default(),
        }
    }

    /// Writes the layout. It holds for this run even if the disk refuses.
    pub fn save(&self, prefs: &mut Prefs) {
        let items = self.items.iter().map(|(item, shown)| (item.id(), *shown));
        let stored: Stored = (items.collect(), self.size as f64, self.labels);
        let _ = prefs.set("bar", &stored);
    }

    pub fn save_height(&self, prefs: &mut Prefs) {
        let _ = prefs.set(HEIGHT, &f64::from(self.height.unwrap_or(0.0)));
    }

    /// The height the user gave the panel, while that is on.
    pub fn set_height(&self) -> Option<f32> {
        self.height.filter(|_| Part::PanelHeight.is_on())
    }

    pub fn remember_color(&mut self, rgb: u32, prefs: &mut Prefs) {
        self.recent.retain(|one| *one != rgb);
        self.recent.insert(0, rgb);
        self.recent.truncate(COLORS);
        let _ = prefs.set(RECENT, &self.recent);
    }

    pub fn show_minimap(&mut self, on: bool, prefs: &mut Prefs) {
        self.minimap = on;
        let _ = prefs.set(MINIMAP, &on);
    }

    pub fn keep_minimap_at(&mut self, prefs: &mut Prefs) {
        if let Some(at) = self.minimap_at {
            let _ = prefs.set(MINIMAP_AT, &at);
        }
    }

    pub fn save_sections(&self, prefs: &mut Prefs) {
        let _ = prefs.set(SECTIONS, &self.sections);
    }

    pub fn pinned(&self, tool: Tool, id: &str) -> bool {
        self.pins.contains(&format!("{}/{id}", tool.key()))
    }

    pub fn pin(&mut self, tool: Tool, id: &str, prefs: &mut Prefs) {
        let name = format!("{}/{id}", tool.key());
        let had = self.pins.len();
        self.pins.retain(|one| *one != name);
        if self.pins.len() == had {
            self.pins.push(name);
        }
        let _ = prefs.set(PINS, &self.pins);
    }

    /// Puts the items back as they come.
    pub fn put_back(&mut self) {
        self.items = Item::START.map(|item| (item, true)).to_vec();
    }

    pub fn rearranged(&self) -> bool {
        self.items != Item::START.map(|item| (item, true))
    }

    /// How large a tool is in a window of this size when there is room.
    fn tool(&self, viewport: (f32, f32)) -> f32 {
        if self.size != AUTO {
            return [36.0, 40.0, 48.0][self.size];
        }
        self.fitting(viewport)
    }

    /// The same with `AUTO`.
    pub fn fitting(&self, (w, h): (f32, f32)) -> f32 {
        // Large from nine tenths of the screen, and a step less for each fifth below that. Steps of
        // four keep tools and icons on whole points.
        let share = (w / self.screen.0).min(h / self.screen.1);
        36.0 + 4.0 * ((share - 0.4) / 0.2).round().clamp(0.0, 3.0)
    }

    /// The items with the one being dragged where it would be dropped.
    pub fn order(&self) -> Vec<(Item, bool)> {
        let mut items = self.items.clone();
        if let Some(lift) = &self.lift {
            let item = items.remove(lift.from);
            items.insert(lift.to, item);
        }
        items
    }

    /// What shows of them. Where something is off, no two separators are left side by side, and
    /// none at an end.
    fn seen(&self) -> Vec<Item> {
        let gap = |item: Option<&Item>| matches!(item, Some(Item::Gap(_)));
        let mut all: Vec<Item> = Vec::new();
        // Something was here, after the last item that shows.
        let mut lost = false;
        for (item, _) in self.order().into_iter().filter(|(_, shown)| *shown) {
            if !item.allowed() {
                lost = true;
            } else if !gap(Some(&item)) {
                lost = false;
                all.push(item);
            } else if !lost || !(all.is_empty() || gap(all.last())) {
                all.push(item);
            }
        }
        if lost && gap(all.last()) {
            all.pop();
        }
        all
    }

    pub fn add_gap(&mut self) {
        let last = self.items.iter().filter_map(|(item, _)| match item {
            Item::Gap(n) => Some(*n),
            _ => None,
        });
        let next = last.max().unwrap_or(0) + 1;
        self.items.push((Item::Gap(next), true));
    }

    pub fn unfolded(&self, tool: Tool, section: &str) -> bool {
        self.sections.contains(&format!("{}/{section}", tool.key()))
    }

    /// Unfolds a section in place of the one that is, or folds them all.
    pub fn unfold(&mut self, tool: Tool, section: Option<&str>) {
        let own = format!("{}/", tool.key());
        self.sections.retain(|one| !one.starts_with(&own));
        self.unfold_too(tool, section.as_slice());
    }

    /// Unfolds sections beside those that are.
    pub fn unfold_too(&mut self, tool: Tool, sections: &[&str]) {
        let names = sections.iter().map(|section| format!("{}/{section}", tool.key()));
        self.sections.extend(names);
    }

    pub fn fold(&mut self, tool: Tool, section: &str) {
        let name = format!("{}/{section}", tool.key());
        self.sections.retain(|one| *one != name);
    }

    /// Whether more than one is unfolded, which only unfolding all brings about.
    pub fn several_unfolded(&self, tool: Tool) -> bool {
        let own = format!("{}/", tool.key());
        self.sections.iter().filter(|one| one.starts_with(&own)).count() > 1
    }

    /// Lets go of what belongs to an open menu.
    pub fn close(&mut self) {
        self.open = false;
        if !Part::KeepSections.is_on() {
            self.sections.clear();
        }
        self.color = None;
        self.fonts = None;
        self.typing = None;
        self.naming = None;
        self.lift = None;
        self.search = TextEdit::default();
        self.shape_search = TextEdit::default();
    }
}

/// Changes the bar and keeps it.
pub fn change(c: &mut Canvas, by: impl FnOnce(&mut Dock)) {
    by(&mut c.dock);
    c.dock.save(c.presets.prefs_mut());
}

pub const PAD: f32 = 5.0;
const GAP: f32 = 3.0;
/// A separator with the room around it.
pub const SEPARATOR: f32 = 11.0;
const LABEL: f32 = 13.0;
/// Length of the zoom's number along a level bar and an upright one.
const READOUT: [f32; 2] = [50.0, 30.0];

/// Where everything in the bar goes, in points from its corner. `layout` puts it in the window.
#[derive(Clone)]
pub struct Plan {
    pub edge: Edge,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// From where to where it may reach along its edge.
    pub span: [f32; 2],
    pub radius: f32,
    /// Its own corners, from the top left clockwise: square where it touches the window's edge.
    pub corners: [f32; 4],
    pub tool: [f32; 2],
    pub icon: f32,
    pub readout: [f32; 2],
    /// The buttons that zoom, which stay small when names widen the others.
    pub step: [f32; 2],
    /// Whether zoom out and in have room. Keys, wheel and pinch still zoom.
    pub steps: bool,
    pub labels: bool,
    /// Rows of a level bar, columns of an upright one.
    pub lines: usize,
    pub places: Vec<(Item, [f32; 2])>,
    pub cog: [f32; 2],
}

impl Plan {
    /// Lays the bar out for an edge of the window, along which it has the room from one end of `span`
    /// to the other.
    pub fn new(dock: &Dock, edge: Edge, span: [f32; 2], viewport: (f32, f32)) -> Self {
        let room = (span[1] - span[0]).max(160.0) - 2.0 * PAD;
        let upright = edge.upright();
        let items = dock.seen();
        let full = dock.tool(viewport);
        let label_width = if dock.labels {
            items
                .iter()
                .filter(|item| matches!(item, Item::Tool(_) | Item::Mind | Item::Undo | Item::Redo))
                .map(|item| item.name())
                .chain([tr!("toolbar.menu")])
                .map(|name| crate::interface::i18n::width(name, 10.0) + 8.0)
                .fold(52.0, f32::max)
        } else {
            52.0
        };
        // What a narrow window gives up, one after another, before the bar takes a second row.
        let tries = [
            (full, dock.labels, true),
            (full, dock.labels, false),
            (full, false, true),
            (full, false, false),
            (34.0, false, false),
            (30.0, false, false),
        ];
        let long = |item: Item, (tool, labels, steps): (f32, bool, bool)| {
            let readout = READOUT[usize::from(upright)];
            match item {
                Item::Gap(_) => SEPARATOR,
                Item::Zoom if steps => readout + 2.0 * tool,
                Item::Zoom => readout,
                _ if labels && upright => tool + LABEL,
                _ if labels => f32::max(tool, label_width),
                _ => tool,
            }
        };
        let total = |config| {
            let all: f32 = items.iter().map(|&item| long(item, config) + GAP).sum();
            all + long(Item::Undo, config)
        };
        let found = tries.into_iter().find(|&config| total(config) <= room);
        let wraps = found.is_none();
        let config = found.unwrap_or((34.0, false, false));
        let (tool, labels, steps) = config;
        let button = long(Item::Undo, config);
        let deep = full.max(38.0).min(tool.max(40.0));
        let control = match (labels, upright) {
            (true, true) => deep.max(label_width),
            (true, false) => deep + LABEL,
            _ => deep,
        };

        let mut rows: Vec<Vec<(Item, f32)>> = vec![Vec::new()];
        let mut x = 0.0;
        for &item in &items {
            if wraps && matches!(item, Item::Gap(_)) {
                continue;
            }
            let wide = long(item, config);
            if wraps && x + wide > room {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push((item, x));
            x += wide + GAP;
        }
        if wraps && x + button > room {
            rows.push(Vec::new());
            x = 0.0;
        }
        let ends: Vec<f32> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                if i + 1 == rows.len() {
                    x + button
                } else {
                    row.last().map_or(0.0, |&(item, x)| x + long(item, config))
                }
            })
            .collect();
        let inner = ends.iter().copied().fold(0.0, f32::max);
        let line = |i: usize| PAD + i as f32 * (control + GAP);
        let start = |i: usize| PAD + ((inner - ends[i]) / 2.0).round();
        let last = rows.len() - 1;
        // From along the bar and across it to the window's own directions.
        let turned = |[along, across]: [f32; 2]| {
            if upright {
                [across, along]
            } else {
                [along, across]
            }
        };
        let places = rows
            .iter()
            .enumerate()
            .flat_map(|(i, row)| {
                row.iter()
                    .map(move |&(item, x)| (item, turned([start(i) + x, line(i)])))
            })
            .collect();
        let [width, height] = turned([inner + 2.0 * PAD, line(last) + control + PAD]);
        let radius = (control + 2.0 * PAD) / 2.0;
        Self {
            edge,
            x: 0.0,
            y: 0.0,
            width,
            height,
            span,
            radius,
            corners: [radius; 4],
            tool: turned([button, control]),
            icon: if tool < 34.0 { 16.0 } else { full / 2.0 - 2.0 },
            readout: turned([READOUT[usize::from(upright)], control]),
            step: turned([tool, control]),
            steps,
            labels,
            lines: rows.len(),
            places,
            cog: turned([start(last) + x, line(last)]),
        }
    }

    /// Puts it in the middle of its edge, or as close to that as its span lets it.
    pub fn settle(&mut self, (vw, vh): (f32, f32)) {
        let [from, to] = self.span;
        let (at, long, all) = if self.edge.upright() {
            (&mut self.y, self.height, vh)
        } else {
            (&mut self.x, self.width, vw)
        };
        *at = ((all - long) / 2.0).min(to - long).max(from);
    }

    /// Its corners are square where it stands against the top of the window.
    pub fn against_edge(mut self) -> Self {
        self.corners[..2].fill(0.0);
        self
    }

    pub fn rect(&self) -> [f32; 4] {
        [self.x, self.y, self.width, self.height]
    }

    /// Where the cogwheel's button is in the window.
    pub fn cog_rect(&self) -> [f32; 4] {
        [
            self.x + self.cog[0],
            self.y + self.cog[1],
            self.tool[0],
            self.tool[1],
        ]
    }

    /// Where a tool in the line along the bar's inner side starts, in points along the bar.
    pub fn on_inner(&self, tool: Tool) -> Option<f32> {
        let across = usize::from(!self.edge.upright());
        let first = matches!(self.edge, Edge::Bottom | Edge::Right);
        let line = if first {
            PAD
        } else {
            self.rect()[2 + across] - PAD - self.tool[across]
        };
        self.places
            .iter()
            .find(|(item, at)| *item == Item::Tool(tool) && (at[across] - line).abs() < 0.5)
            .map(|(_, at)| at[1 - across])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many items there are, separators aside.
    fn all() -> usize {
        let items = Item::START.iter();
        items.filter(|item| !matches!(item, Item::Gap(_))).count()
    }

    #[test]
    fn the_layout_survives_a_restart_and_nonsense() {
        let mut prefs = Prefs::memory();
        let mut dock = Dock::read(&prefs);
        dock.items.swap(0, 5);
        dock.items[1].1 = false;
        dock.add_gap();
        (dock.size, dock.labels) = (2, true);
        dock.save(&mut prefs);
        let again = Dock::read(&prefs);
        assert_eq!(again.items, dock.items);
        assert_eq!((again.size, again.labels), (2, true));

        let odd: Stored = (
            vec![
                ("tool-hand".into(), true),
                ("tool-hand".into(), true),
                ("???".into(), true),
            ],
            -3.0,
            false,
        );
        prefs.set("bar", &odd).unwrap();
        let dock = Dock::read(&prefs);
        assert_eq!(dock.size, AUTO);
        assert_eq!(dock.items[0], (Item::Tool(Tool::Hand), true));
        assert_eq!(dock.items.len(), all(), "every tool is there once");
    }

    #[test]
    fn math_is_where_the_image_tool_was() {
        let mut prefs = Prefs::memory();
        let order = ["tool-hand", "tool-image", "tool-pencil", "zoom"];
        for shown in [true, false] {
            let old: Stored = (order.map(|id| (id.into(), shown)).to_vec(), 1.0, false);
            prefs.set("bar", &old).unwrap();
            let dock = Dock::read(&prefs);
            assert_eq!(dock.items[1], (Item::Tool(Tool::Math), shown));
            assert_eq!(dock.items[0].0, Item::Tool(Tool::Hand));
            assert_eq!(dock.items.len(), all(), "and nowhere else");
            // From then on it is stored under its own name.
            dock.save(&mut prefs);
            assert_eq!(Dock::read(&prefs).items, dock.items);
        }
        let fresh = Dock::read(&Prefs::memory());
        assert_eq!(fresh.items[4], (Item::Tool(Tool::Math), true));
    }

    #[test]
    fn every_window_keeps_every_item() {
        crate::app::features::on_and_off::only(crate::app::features::Part::ALL);
        let mut dock = Dock::read(&Prefs::memory());
        for (size, labels) in [(0, false), (1, false), (2, true), (AUTO, true)] {
            (dock.size, dock.labels) = (size, labels);
            for (room, edge) in [220.0, 260.0, 480.0, 800.0, 1600.0]
                .into_iter()
                .flat_map(|room| [Edge::Bottom, Edge::Left].map(|edge| (room, edge)))
            {
                let plan = Plan::new(&dock, edge, [12.0, room - 12.0], (room, room));
                let long = if edge.upright() {
                    plan.height
                } else {
                    plan.width
                };
                assert!(long <= room, "{room}: {long}");
                let shown = plan
                    .places
                    .iter()
                    .filter(|(i, _)| !matches!(i, Item::Gap(_)));
                assert_eq!(shown.count(), all());
                for (_, [x, y]) in &plan.places {
                    assert!(*x >= 0.0 && *x < plan.width && *y >= 0.0 && *y < plan.height);
                }
                assert!(plan.cog[0] + plan.tool[0] <= plan.width);
                assert!(plan.cog[1] + plan.tool[1] <= plan.height);
            }
        }
    }

    #[test]
    fn auto_goes_by_how_much_of_the_screen_the_window_fills() {
        let mut dock = Dock::read(&Prefs::memory());
        for screen in [(1366.0, 728.0), (2560.0, 1400.0)] {
            dock.screen = screen;
            let tool = |w: f32, h: f32| dock.tool((screen.0 * w, screen.1 * h));
            assert_eq!(tool(1.0, 1.0), 48.0);
            // A screen without its taskbar is more than all there was.
            assert_eq!(tool(1.0, 1.1), 48.0);
            assert_eq!(
                [0.8, 0.6, 0.4, 0.1].map(|v| tool(v, v)),
                [44.0, 40.0, 36.0, 36.0]
            );
            assert_eq!((tool(0.6, 1.0), tool(1.0, 0.6)), (40.0, 40.0));
        }
        dock.size = 2;
        assert_eq!(dock.tool((300.0, 300.0)), 48.0);
    }

    #[test]
    fn a_dragged_item_shows_where_it_would_land() {
        let mut dock = Dock::read(&Prefs::memory());
        let first = dock.items[0];
        dock.lift = Some(Lift {
            from: 0,
            to: 2,
            by: 60.0,
        });
        assert_eq!(dock.order()[2], first);
        assert_eq!(dock.items[0], first);
    }
}
