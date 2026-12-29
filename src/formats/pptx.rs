//! `.pptx` files: a presentation as Mugen pages, one for each slide, in the slide's proportions.
//!
//! A slide says little by itself. What it leaves out is on the layout it was made from, then on the
//! master of that layout, and colours, fonts and effects go by numbers and names of a theme.

mod form;
mod pack;
mod paint;
mod words;

use super::excalidraw::{held, kit_crop, missing};
use super::object_builders::{self, Pictures};
use super::{Brought, Kind, MOST_OBJECTS, Notes, Refused, Sheet};
use crate::object::data::{self, DataBody, Lines, MAX_COLS, MAX_ROWS};
use crate::object::image::{self, Picture};
use crate::object::shape::{
    Cap, Dash, Fill, Head, Join, Look as ShapeLook, Pattern, Ramp, ShapeBody, ends, entry,
};

use crate::file::progress::{self, Doing};
use crate::object::frame::Frame;
use crate::object::{AlignX, AlignY, Body, Object, fresh};
use crate::pages::paper::{Model, Paper, SIDE};
use crate::pages::present::Talk;
use form::{Form, drawn, joined, preset};
use pack::{Node, Pack, Part};
use paint::{Ink, Paint, Palette, UNIT};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use words::{Say, Setting, Voice};

/// The longest name a page takes from its title, in letters.
const LONGEST: usize = 80;
/// The style tables have where the file does not say what a style of PowerPoint's own is.
const TABLE: &str = r#"<a:tblStyle xmlns:a="a">
<a:wholeTbl><a:tcTxStyle><a:schemeClr val="dk1"/></a:tcTxStyle><a:tcStyle><a:tcBdr>
<a:insideH><a:ln w="12700"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:insideH>
<a:insideV><a:ln w="12700"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:insideV>
</a:tcBdr><a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="20000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>
<a:band1H><a:tcStyle><a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="40000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1H>
<a:firstCol><a:tcTxStyle b="on"><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:firstCol>
<a:firstRow><a:tcTxStyle b="on"><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:firstRow>
</a:tblStyle>"#;

pub fn read(bytes: &[u8], name: &str) -> Result<Brought, Refused> {
    read_first(bytes, name, usize::MAX).map(|(brought, _)| brought)
}

/// The first slides, at most `most`, and how many there are.
pub fn read_first(bytes: &[u8], name: &str, most: usize) -> Result<(Brought, usize), Refused> {
    let mut pack = Pack::open(bytes)?;
    let path = pack.main()?;
    let deck = pack.part(&path)?.ok_or(Refused::Damaged)?;
    if deck.root.name != "presentation" {
        return Err(Refused::Not(Kind::PowerPoint));
    }
    let size = deck.root.child("sldSz");
    let size = [("cx", 9_144_000.0), ("cy", 6_858_000.0)].map(|(key, usual)| {
        let own = size.and_then(|size| size.number(key));
        (own.unwrap_or(usual) * UNIT).clamp(*SIDE.start(), *SIDE.end())
    });
    let listed = deck.root.child("sldIdLst");
    let paths: Vec<String> = (listed.into_iter().flat_map(|list| list.all("sldId")))
        .filter_map(|one| Some(deck.relation(one.get("r:id")?)?.target.clone()))
        .collect();
    if paths.is_empty() {
        return Err(Refused::Empty);
    }
    let styles = match deck.leads("tableStyles") {
        Some(path) => pack.part(path)?,
        None => None,
    };
    let mut reader = Reader {
        pages: paths.iter().map(|path| path.to_lowercase()).zip(0..).collect(),
        pack,
        under: HashMap::new(),
        pictures: Pictures::new(),
        decoded: HashMap::new(),
        deck: Rc::new(deck),
        styles: styles.map(Rc::new),
        size,
        notes: Notes::default(),
    };
    let (mut sheets, mut count) = (Vec::new(), 0);
    for (i, path) in paths.iter().take(most).enumerate() {
        progress::tell(Doing::Pages, i, paths.len());
        let usual = match paths.len() {
            1 => name.to_owned(),
            _ => format!("{name} {}", i + 1),
        };
        let sheet = reader.slide(path, usual)?;
        count += sheet.objects.len();
        if count > MOST_OBJECTS {
            return Err(Refused::Huge);
        }
        sheets.push(sheet);
    }
    let brought = Brought {
        sheets,
        notes: reader.notes,
    };
    Ok((brought, paths.len()))
}

struct Reader<'b> {
    pack: Pack<'b>,
    /// Layouts, masters and themes, which many slides share.
    under: HashMap<String, Option<Rc<Part>>>,
    pictures: Pictures,
    decoded: HashMap<String, Option<Arc<Picture>>>,
    /// Which slide a part is.
    pages: HashMap<String, usize>,
    deck: Rc<Part>,
    styles: Option<Rc<Part>>,
    size: [f64; 2],
    notes: Notes,
}

/// A slide, a layout or a master with what lies under it.
struct Scene<'a> {
    part: &'a Part,
    palette: Palette<'a>,
    layout: Option<&'a Part>,
    master: Option<&'a Part>,
}

/// A group something is in: where it lies, and where the space of what is in it does.
struct Group {
    place: Frame,
    inside: Frame,
    paint: Option<Paint>,
}

/// What has been made of the shapes of a slide.
#[derive(Default)]
struct Made {
    objects: Vec<Object>,
    /// What a shape became, by its number on the slide.
    ids: HashMap<String, u64>,
    /// Lines and the numbers of what they are attached to.
    bound: Vec<(u64, [Option<String>; 2])>,
}

fn tree(part: &Part) -> Option<&Node> {
    part.root.down(&["cSld", "spTree"])
}

/// What an element says about itself: its number and name, and its part in the layout.
fn about(node: &Node) -> [Option<&Node>; 2] {
    let head = node.kids.iter().find(|kid| kid.name.starts_with("nv"));
    ["cNvPr", "nvPr"].map(|name| head.and_then(|head| head.child(name)))
}

fn role(node: &Node) -> Option<&Node> {
    about(node)[1]?.child("ph")
}

/// Kinds of placeholders that take after the same one of a master.
fn kind(role: &Node) -> &str {
    match role.get("type").unwrap_or("obj") {
        "title" | "ctrTitle" => "title",
        kind @ ("dt" | "ftr" | "sldNum" | "hdr") => kind,
        _ => "body",
    }
}

fn frame(place: &Node) -> Option<Frame> {
    let pair = |name: &str, keys: [&str; 2]| {
        let node = place.child(name)?;
        Some([node.number(keys[0])? * UNIT, node.number(keys[1])? * UNIT])
    };
    let (at, size) = (pair("off", ["x", "y"])?, pair("ext", ["cx", "cy"])?);
    Some(Frame {
        center: [0, 1].map(|i| at[i] + size[i] / 2.0),
        size: size.map(|v| v.max(0.0)),
        angle: place.number("rot").unwrap_or(0.0).to_radians() / 60_000.0,
        flip: ["flipH", "flipV"].map(|key| place.flag(key) == Some(true)),
    })
}

/// Where something in groups comes to lie, the innermost of them last.
fn outward(groups: &[Group], mut frame: Frame) -> Frame {
    for Group { place, inside, .. } in groups.iter().rev() {
        let by = [0, 1].map(|i| match inside.size[i] > 1e-9 {
            true => place.size[i] / inside.size[i],
            false => 1.0,
        });
        let away = [0, 1].map(|i| (frame.center[i] - inside.center[i]) * by[i]);
        // Something on its side is as wide as it was high.
        let lying = frame.angle.sin().abs() > std::f64::consts::FRAC_1_SQRT_2;
        let by = if lying { [by[1], by[0]] } else { by };
        let mirrored = place.flip[0] != place.flip[1];
        frame = Frame {
            center: place.to_world(away),
            size: [0, 1].map(|i| frame.size[i] * by[i]),
            angle: place.angle + if mirrored { -frame.angle } else { frame.angle },
            flip: [0, 1].map(|i| frame.flip[i] != place.flip[i]),
        };
    }
    frame
}

/// What a slide has in place of something another version of PowerPoint knows.
fn known(node: &Node) -> &[Node] {
    let filled = |name: &str| node.child(name).filter(|one| !one.kids.is_empty());
    filled("Fallback").or_else(|| filled("Choice")).map_or(&[], |one| &one.kids)
}

/// The words of a box as they are, a line for each paragraph.
fn plain(body: &Node) -> String {
    let line = |paragraph: &Node| -> String {
        let piece = |one: &Node| match one.name.as_str() {
            "br" => "\n".to_owned(),
            _ => one.child("t").map_or(String::new(), |t| t.text.replace("_x000B_", "\n")),
        };
        paragraph.kids.iter().map(piece).collect()
    };
    body.all("p").map(line).collect::<Vec<_>>().join("\n")
}

impl Reader<'_> {
    /// What a part takes after.
    fn beneath(&mut self, part: Option<&Rc<Part>>, kind: &str) -> Result<Option<Rc<Part>>, Refused> {
        let Some(path) = part.and_then(|part| part.leads(kind)) else {
            return Ok(None);
        };
        if let Some(known) = self.under.get(path) {
            return Ok(known.clone());
        }
        let read = self.pack.part(path)?.map(Rc::new);
        self.under.insert(path.to_owned(), read.clone());
        Ok(read)
    }

    fn slide(&mut self, path: &str, usual: String) -> Result<Sheet, Refused> {
        let slide = Rc::new(self.pack.part(path)?.ok_or(Refused::Damaged)?);
        let layout = self.beneath(Some(&slide), "slideLayout")?;
        let master = self.beneath(layout.as_ref(), "slideMaster")?;
        let theme = self.beneath(master.as_ref(), "theme")?.unwrap_or_default();
        let names = master.as_ref().and_then(|master| master.root.child("clrMap"));
        const OTHER: [&str; 2] = ["clrMapOvr", "overrideClrMapping"];
        let laid = layout.as_ref().and_then(|layout| layout.root.down(&OTHER)).or(names);
        let map = slide.root.down(&OTHER).or(laid);
        let scene = |part, map| Scene {
            part,
            palette: Palette::new(&theme, map),
            layout: layout.as_deref(),
            master: master.as_deref(),
        };

        // What lies under the slide shows unless it says otherwise.
        let mut scenes = vec![(scene(&slide, map), true)];
        if let Some(layout) = layout.as_deref() {
            let shows = slide.root.flag("showMasterSp") != Some(false);
            scenes.push((scene(layout, laid), shows));
            if let Some(master) = master.as_deref() {
                let shows = shows && layout.root.flag("showMasterSp") != Some(false);
                scenes.push((scene(master, names), shows));
            }
        }
        let mut objects = Vec::new();
        let mut color = 0xff_ffff;
        let backs = scenes.iter().find_map(|(scene, _)| {
            Some((scene, scene.part.root.down(&["cSld", "bg"])?))
        });
        if let Some((scene, back)) = backs {
            let paint = match (back.child("bgPr"), back.child("bgRef")) {
                (Some(own), _) => scene.palette.paint(own, None),
                (None, Some(theme)) => scene.palette.from_theme(theme),
                _ => None,
            };
            color = self.back(scene, back, paint, &mut objects)?;
        }
        for (scene, _) in scenes.iter().skip(1).rev().filter(|(_, shows)| *shows) {
            let mut made = Made::default();
            for node in tree(scene.part).into_iter().flat_map(|tree| &tree.kids) {
                if role(node).is_none() {
                    self.settle(scene, node, &mut made)?;
                }
            }
            objects.extend(bind(made));
        }
        // As in PowerPoint, what comes with the layout is not in the way on the slide.
        objects.iter_mut().for_each(|object| object.locked = true);
        let mut made = Made::default();
        for node in tree(&slide).into_iter().flat_map(|tree| &tree.kids) {
            self.settle(&scenes[0].0, node, &mut made)?;
        }
        objects.extend(bind(made));

        let moves = slide.root.child("timing").is_some_and(|timing| timing.holds("cBhvr"));
        if moves || slide.root.holds("transition") {
            self.notes.add(tr!("infinity.pptx.an_animation_or_a_transition_was_left"));
        }
        let titled = |node: &&Node| role(node).is_some_and(|role| kind(role) == "title");
        let title = tree(&slide).and_then(|tree| tree.kids.iter().find(titled));
        let title = title.and_then(|node| node.child("txBody")).map(plain).unwrap_or_default();
        let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let title: String = title.chars().filter(|c| !c.is_control()).take(LONGEST).collect();
        let talk = Talk {
            notes: self.spoken(&slide)?,
            left_out: slide.root.flag("show") == Some(false),
        };
        Ok(Sheet {
            name: if title.is_empty() { usual } else { title },
            paper: Paper {
                infinite: false,
                size: self.size,
                center: self.size.map(|v| v / 2.0),
                dpi: 96,
                color: Some(color),
                model: Model::None,
                ..Paper::default()
            },
            objects: objects.into_iter().map(Arc::new).collect(),
            stack: Default::default(),
            tint: Default::default(),
            talk: talk.tidy(),
        })
    }

    /// What is written under a slide for whoever presents it.
    fn spoken(&mut self, slide: &Part) -> Result<String, Refused> {
        let Some(path) = slide.leads("notesSlide") else {
            return Ok(String::new());
        };
        let Some(notes) = self.pack.part(path)? else {
            return Ok(String::new());
        };
        let shapes = tree(&notes).into_iter().flat_map(|tree| tree.all("sp"));
        let body = |node: &&Node| role(node).is_some_and(|role| role.get("type") == Some("body"));
        let words = shapes.filter(body).filter_map(|node| node.child("txBody")).map(plain);
        Ok(words.collect::<Vec<_>>().join("\n").trim().to_owned())
    }

    /// Lays the background of a slide, and gives the colour of its paper.
    fn back(
        &mut self,
        scene: &Scene,
        back: &Node,
        paint: Option<Paint>,
        objects: &mut Vec<Object>,
    ) -> Result<u32, Refused> {
        let whole = Frame::around([0.0, 0.0, self.size[0], self.size[1]]);
        Ok(match paint {
            Some(Paint::Solid(ink)) => over(ink, 0xff_ffff),
            Some(Paint::Picture(id)) => {
                let fill = back.down(&["bgPr", "blipFill"]);
                if let Some(picture) = self.picture(scene.part, &id)? {
                    let mut look = image::Look::default();
                    look.set_crop(cut(fill));
                    objects.push(object_builders::picture(picture, whole, look));
                }
                0xff_ffff
            }
            Some(paint @ (Paint::Ramp(..) | Paint::Pattern(..))) => {
                let mut look = ShapeLook {
                    stroke: false,
                    ..ShapeLook::default()
                };
                self.fill(&mut look, &paint);
                let color = look.color.unwrap_or(0xff_ffff);
                let body = ShapeBody::new(entry("rect"), look);
                objects.push(Object::new(whole, Body::Shape(body)));
                color
            }
            Some(Paint::None | Paint::Group) | None => 0xff_ffff,
        })
    }

    /// Makes objects of an element of a slide. Those of a group stay together, and so does what
    /// one shape had to be made of.
    fn settle(&mut self, scene: &Scene, node: &Node, made: &mut Made) -> Result<(), Refused> {
        let from = made.objects.len();
        self.place(scene, node, &mut Vec::new(), made)?;
        let own = &mut made.objects[from..];
        if own.len() > 1 {
            let group = Some(fresh());
            own.iter_mut().for_each(|object| object.group = group);
        }
        Ok(())
    }

    fn place(
        &mut self,
        scene: &Scene,
        node: &Node,
        groups: &mut Vec<Group>,
        made: &mut Made,
    ) -> Result<(), Refused> {
        if made.objects.len() > MOST_OBJECTS {
            return Err(Refused::Huge);
        }
        let [name, more] = about(node);
        if name.is_some_and(|name| name.flag("hidden") == Some(true)) {
            return Ok(());
        }
        let from = made.objects.len();
        match node.name.as_str() {
            "sp" | "cxnSp" => self.shape(scene, node, groups, made)?,
            "pic" => {
                let media = ["videoFile", "audioFile", "wavAudioFile", "quickTimeFile", "audioCd"];
                if more.is_some_and(|more| media.iter().any(|kind| more.child(kind).is_some())) {
                    self.notes.add(tr!("infinity.pptx.a_video_or_a_sound_was_left"));
                }
                self.photo(scene, node, groups, made)?;
            }
            "grpSp" => {
                if !groups.is_empty() {
                    self.notes.add(tr!("infinity.excalidraw.groups_inside_groups_became_one_group"));
                }
                let props = node.child("grpSpPr");
                let place = props.and_then(|props| props.child("xfrm"));
                let whole = Frame::around([0.0, 0.0, 1.0, 1.0]);
                let own = place.and_then(frame).unwrap_or(whole);
                let inside = place.and_then(|place| {
                    let pair = |name: &str, keys: [&str; 2]| {
                        let node = place.child(name)?;
                        Some([node.number(keys[0])? * UNIT, node.number(keys[1])? * UNIT])
                    };
                    let (at, size) = (pair("chOff", ["x", "y"])?, pair("chExt", ["cx", "cy"])?);
                    Some(Frame::around([at[0], at[1], at[0] + size[0], at[1] + size[1]]))
                });
                let paint = props.and_then(|props| scene.palette.paint(props, None));
                groups.push(Group {
                    inside: inside.unwrap_or(Frame {
                        angle: 0.0,
                        flip: [false; 2],
                        ..own
                    }),
                    place: own,
                    paint: match paint {
                        Some(Paint::Group) => groups.last().and_then(|over| over.paint.clone()),
                        paint => paint,
                    },
                });
                for kid in &node.kids {
                    self.place(scene, kid, groups, made)?;
                }
                groups.pop();
            }
            "graphicFrame" => self.framed(scene, node, groups, made)?,
            "AlternateContent" => {
                for kid in known(node) {
                    self.place(scene, kid, groups, made)?;
                }
                return Ok(());
            }
            "contentPart" => {
                self.notes.add(tr!("infinity.excalidraw.something_mugen_does_not_know_was_left"));
            }
            _ => return Ok(()),
        }
        let own = &mut made.objects[from..];
        if let (Some(id), Some(first)) = (name.and_then(|name| name.get("id")), own.first()) {
            made.ids.entry(id.to_owned()).or_insert(first.id);
        }
        if let Some(name) = name.filter(|name| name.child("hlinkClick").is_some()) {
            let voice = self.voice(scene, Vec::new());
            let mut notes = Notes::default();
            let link = voice.link(name, &mut notes);
            self.notes.extend(notes);
            for object in own.iter_mut().filter(|object| object.link.is_none()) {
                object.link = link.clone();
            }
        }
        Ok(())
    }

    fn voice<'a>(&'a self, scene: &'a Scene, says: Vec<Say<'a>>) -> Voice<'a> {
        Voice {
            says,
            palette: &scene.palette,
            part: scene.part,
            pages: &self.pages,
        }
    }

    fn picture(&mut self, part: &Part, id: &str) -> Result<Option<Arc<Picture>>, Refused> {
        let Some(relation) = part.relation(id).filter(|one| !one.outside) else {
            self.notes.add(tr!("infinity.excalidraw.a_picture_that_is_not_in_the"));
            return Ok(None);
        };
        if let Some(known) = self.decoded.get(&relation.target) {
            return Ok(known.clone());
        }
        let bytes = self.pack.bytes(&relation.target)?;
        let picture = bytes.and_then(|bytes| self.pictures.decode(bytes));
        self.decoded.insert(relation.target.clone(), picture.clone());
        Ok(picture)
    }

    /// The picture in a fill: the drawing it was made from if there is one, as that stays sharp.
    fn shown(&mut self, scene: &Scene, fill: &Node) -> Result<Option<Arc<Picture>>, Refused> {
        let Some(blip) = fill.child("blip") else {
            return Ok(None);
        };
        let more = blip.child("extLst").into_iter().flat_map(|list| &list.kids);
        let sharp = more.filter_map(|one| one.child("svgBlip")?.get("r:embed")).next();
        if let Some(picture) = sharp.map(|id| self.picture(scene.part, id)).transpose()?.flatten() {
            return Ok(Some(picture));
        }
        match blip.get("r:embed") {
            Some(id) => self.picture(scene.part, id),
            None => {
                self.notes.add(tr!("infinity.excalidraw.a_picture_that_is_not_in_the"));
                Ok(None)
            }
        }
    }

    /// Has a shape filled with something that is no picture.
    fn fill(&mut self, look: &mut ShapeLook, paint: &Paint) {
        match paint {
            Paint::Solid(ink) => {
                look.fill = if ink.alpha > 0.0 { Fill::Solid } else { Fill::None };
                (look.color, look.fill_opacity) = (Some(ink.rgb), ink.alpha * 100.0);
            }
            Paint::Ramp([a, b], angle, round, more) => {
                look.fill = Fill::Gradient;
                (look.color, look.color2) = (Some(a.rgb), Some(b.rgb));
                look.fill_opacity = (a.alpha + b.alpha) * 50.0;
                look.ramp = if *round { Ramp::Radial } else { Ramp::Linear };
                look.ramp_angle = *angle;
                if *more || a.alpha != b.alpha {
                    self.notes.add(tr!("infinity.pptx.a_gradient_became_one_of_two_colours"));
                }
            }
            Paint::Pattern(name, [front, back]) => {
                look.fill = Fill::Pattern;
                look.pattern_color = Some(front.rgb);
                (look.pattern_back, look.color) = (back.alpha > 0.0, Some(back.rgb));
                (look.pattern_gap, look.pattern_weight) = (8.0, 1.0);
                let has = |part: &str| name.contains(part);
                look.pattern = match () {
                    _ if has("Brick") => Pattern::Bricks,
                    _ if has("wave") => Pattern::Waves,
                    _ if has("zigZag") => Pattern::Zigzag,
                    _ if has("Check") => Pattern::Checks,
                    _ if has("pct") || has("dot") || has("Confetti") => Pattern::Dots,
                    _ if has("Cross") || has("cross") || has("Grid") || has("trellis") => Pattern::Cross,
                    _ => Pattern::Lines,
                };
                look.pattern_angle = match () {
                    _ if has("horz") || has("Horz") => 0.0,
                    _ if has("vert") || has("Vert") => 90.0,
                    _ if has("UpDiag") || has("upDiag") => -45.0,
                    _ if has("Grid") || name == "cross" => 0.0,
                    _ => 45.0,
                };
            }
            Paint::None | Paint::Picture(_) | Paint::Group => look.fill = Fill::None,
        }
    }

    /// How a shape is drawn along its edge, and its shadow. `props` are its own properties and
    /// those of what it takes after, the strongest first.
    fn edge(&mut self, scene: &Scene, props: &[&Node], style: Option<&Node>) -> ShapeLook {
        let palette = &scene.palette;
        let mut look = ShapeLook {
            stroke: false,
            cap: Cap::Flat,
            head_start: Head::None,
            head_end: Head::None,
            ..ShapeLook::default()
        };
        let own: Vec<&Node> = props.iter().filter_map(|props| props.child("ln")).collect();
        let reference = style.and_then(|style| style.child("lnRef"));
        let at = reference.and_then(|one| one.number("idx")).unwrap_or(0.0) as usize;
        let from_theme = |list: &str, at: usize| {
            palette.format()?.child(list)?.kids.get(at.checked_sub(1)?)
        };
        let usual = from_theme("lnStyleLst", at);
        let open = reference.and_then(|one| palette.color(one, None));
        let paint = (own.iter().find_map(|line| palette.paint(line, None)))
            .or_else(|| palette.paint(usual?, open));
        let ink = match paint {
            Some(Paint::Solid(ink)) => Some(ink),
            Some(Paint::Ramp([ink, _], ..) | Paint::Pattern(_, [ink, _])) => Some(ink),
            _ => None,
        };
        if let Some(ink) = ink.filter(|ink| ink.alpha > 0.0) {
            look.stroke = true;
            (look.stroke_color, look.stroke_opacity) = (Some(ink.rgb), ink.alpha * 100.0);
        }
        let all: Vec<&Node> = own.into_iter().chain(usual).collect();
        let width = all.iter().find_map(|line| line.number("w")).unwrap_or(9525.0);
        look.width = (width * UNIT).clamp(0.5, 1000.0);
        let first = |name: &str| all.iter().find_map(|line| line.child(name));
        look.dash = match first("prstDash").and_then(|dash| dash.get("val")) {
            Some("dot" | "sysDot") => Dash::Dotted,
            Some("dash" | "sysDash") => Dash::Dashed,
            Some("lgDash") => Dash::Long,
            Some("dashDot" | "lgDashDot" | "lgDashDotDot" | "sysDashDot" | "sysDashDotDot") => {
                Dash::DashDot
            }
            Some(_) => Dash::Solid,
            None if first("custDash").is_some() => Dash::Dashed,
            None => Dash::Solid,
        };
        look.cap = match all.iter().find_map(|line| line.get("cap")) {
            Some("rnd") => Cap::Round,
            Some("sq") => Cap::Square,
            _ => Cap::Flat,
        };
        look.join = match () {
            _ if first("miter").is_some() => Join::Sharp,
            _ if first("bevel").is_some() => Join::Bevel,
            _ => Join::Round,
        };
        let mut longest: f64 = 0.0;
        let heads = ["headEnd", "tailEnd"].map(|name| {
            let end = first(name)?;
            let head = match end.get("type")? {
                "triangle" => Head::Triangle,
                "stealth" => Head::Barbed,
                "arrow" => Head::Arrow,
                "diamond" => Head::Diamond,
                "oval" => Head::Circle,
                _ => return None,
            };
            longest = longest.max(match end.get("len") {
                Some("sm") => 2.0,
                Some("lg") => 5.0,
                _ => 3.0,
            });
            Some(head)
        });
        [look.head_start, look.head_end] = heads.map(|head| head.unwrap_or(Head::None));
        // Thin lines have heads as long as those of lines of two points.
        look.head_size = (longest * (2.67 / look.width.max(1.5)).max(1.0)).clamp(1.0, 40.0);

        let own = props.iter().find_map(|props| props.child("effectLst"));
        if own.is_some_and(|own| own.kids.iter().any(|kid| kid.name != "outerShdw"))
            || props.first().is_some_and(|own| own.child("sp3d").is_some())
        {
            self.notes.add(tr!("infinity.pptx.a_glow_reflection_or_other_effect_was"));
        }
        let reference = style.and_then(|style| style.child("effectRef"));
        let at = reference.and_then(|one| one.number("idx")).unwrap_or(0.0) as usize;
        let effects = own.or_else(|| from_theme("effectStyleLst", at)?.child("effectLst"));
        if let Some(shadow) = effects.and_then(|effects| effects.child("outerShdw")) {
            let open = reference.and_then(|one| palette.color(one, None));
            let ink = palette.color(shadow, open).unwrap_or(Ink { rgb: 0, alpha: 0.35 });
            let length = |key: &str| shadow.number(key).unwrap_or(0.0) * UNIT;
            let (sin, cos) = (shadow.number("dir").unwrap_or(0.0) / 60_000.0).to_radians().sin_cos();
            look.shadow = ink.alpha > 0.0;
            (look.shadow_color, look.shadow_opacity) = (Some(ink.rgb), ink.alpha * 100.0);
            look.shadow_blur = length("blurRad").clamp(0.0, 200.0);
            (look.shadow_x, look.shadow_y) = (length("dist") * cos, length("dist") * sin);
        }
        look
    }

    /// What a placeholder takes after: those of the layout and the master that stand for it.
    fn lineage<'a>(&self, scene: &Scene<'a>, node: &Node) -> Vec<&'a Node> {
        let Some(own) = role(node) else {
            return Vec::new();
        };
        let all = |part: Option<&'a Part>| {
            let shapes = part.and_then(tree).into_iter().flat_map(|tree| &tree.kids);
            shapes.filter_map(|node| Some((node, role(node)?))).collect::<Vec<_>>()
        };
        let laid = all(scene.layout);
        let index = own.get("idx");
        let twin = |(_, role): &&(&Node, &Node)| index.is_some() && role.get("idx") == index;
        let like = |(_, role): &&(&Node, &Node)| kind(role) == kind(own);
        let found = laid.iter().find(twin).or_else(|| laid.iter().find(like));
        let sort = found.map_or(kind(own), |(_, role)| kind(role));
        let over = all(scene.master);
        let over = over.iter().find(|(_, role)| kind(role) == sort);
        found.into_iter().chain(over).map(|(node, _)| *node).collect()
    }

    fn shape(
        &mut self,
        scene: &Scene,
        node: &Node,
        groups: &[Group],
        made: &mut Made,
    ) -> Result<(), Refused> {
        let above = self.lineage(scene, node);
        let line: Vec<&Node> = std::iter::once(node).chain(above).collect();
        let props: Vec<&Node> = line.iter().filter_map(|node| node.child("spPr")).collect();
        let body = node.child("txBody").filter(|body| !plain(body).trim().is_empty());
        let place = props.iter().find_map(|props| frame(props.child("xfrm")?));
        let place = match place {
            Some(place) => outward(groups, place),
            None if body.is_some() => {
                let [w, h] = self.size;
                Frame::around([w * 0.05, h * 0.05, w * 0.95, h * 0.95])
            }
            None => return Ok(()),
        };
        let style = line.iter().find_map(|node| node.child("style"));
        let mut look = self.edge(scene, &props, style);
        let shape = props.iter().find_map(|props| {
            props.kids.iter().find(|kid| matches!(kid.name.as_str(), "prstGeom" | "custGeom"))
        });
        let called = shape.and_then(|shape| shape.get("prst")).unwrap_or_default();
        if node.name == "cxnSp" || called == "line" || called.contains("Connector") {
            self.line(node, shape, place, look, made);
            return Ok(());
        }

        let paint = (props.iter().find_map(|props| scene.palette.paint(props, None)))
            .or_else(|| scene.palette.from_theme(style?.child("fillRef")?));
        let paint = match paint {
            Some(Paint::Group) => groups.last().and_then(|group| group.paint.clone()),
            paint => paint,
        };
        if let Some(paint) = &paint {
            self.fill(&mut look, paint);
        }
        let from = made.objects.len();
        let custom = shape.filter(|shape| shape.name == "custGeom");
        let runs = custom.and_then(|custom| drawn(custom, place.size));
        let usual = Node::default();
        let form = match (&runs, custom) {
            (None, Some(_)) => Form {
                close: true,
                ..preset(&usual, place.size)
            },
            _ => preset(shape.unwrap_or(&usual), place.size),
        };
        let filled = props.iter().find_map(|props| props.child("blipFill"));
        if let (Some(Paint::Picture(_)), Some(fill)) = (&paint, filled) {
            match self.shown(scene, fill)? {
                Some(picture) => {
                    let mut own = image::Look {
                        radius: rounding(&form, place.size),
                        opacity: seen(fill),
                        ..image::Look::default()
                    };
                    own.set_crop(cut(Some(fill)));
                    made.objects.push(object_builders::picture(picture, place, own));
                    let boxed = matches!(form.entry.id, "rect" | "rounded" | "ellipse");
                    if runs.is_some() || !boxed {
                        self.notes.add(tr!("infinity.pptx.a_picture_in_a_shape_became_a"));
                    }
                }
                None => self.notes.add(tr!("infinity.pptx.a_picture_mugen_cannot_read_became_a")),
            }
        }
        if look.fill != Fill::None || look.stroke {
            match runs {
                Some(runs) => made.objects.extend(outlined(&runs, place, &look)),
                None => {
                    if form.close {
                        self.notes.add(tr!("infinity.pptx.a_shape_became_the_closest_one"));
                    }
                    let mut shape = ShapeBody::new(form.entry, look);
                    (shape.values, shape.radius) = (form.values, form.radius);
                    made.objects.push(Object::new(place, Body::Shape(shape)));
                }
            }
        }

        let Some(body) = body else {
            return Ok(());
        };
        let bodies: Vec<&Node> = line.iter().filter_map(|node| node.child("txBody")).collect();
        let settings: Vec<&Node> = bodies.iter().filter_map(|body| body.child("bodyPr")).collect();
        let mut says: Vec<Say> = (bodies.iter())
            .filter_map(|body| body.child("lstStyle").map(Say::Levels))
            .collect();
        says.extend(style.and_then(|style| style.child("fontRef")).map(Say::Style));
        let sort = match role(node).map(kind) {
            Some("title") => "titleStyle",
            Some("body") => "bodyStyle",
            _ => "otherStyle",
        };
        let deck = self.deck.clone();
        let usual = deck.root.child("defaultTextStyle").map(Say::Levels);
        if sort == "otherStyle" {
            says.extend(usual);
        }
        let texts = scene.master.and_then(|master| master.root.child("txStyles"));
        says.extend(texts.and_then(|texts| texts.child(sort)).map(Say::Levels));
        says.extend(usual);
        // Words are never mirrored, but stand on their head in something that is upside down.
        let upright = Frame {
            angle: place.angle + if place.flip[1] { std::f64::consts::PI } else { 0.0 },
            flip: [false; 2],
            ..place
        };
        let mut notes = Notes::default();
        let held = made.objects[from..].last_mut().filter(|_| !place.flip[1]);
        let texts = self.voice(scene, says).say(
            body,
            upright,
            &Setting::of(&settings),
            held,
            &mut notes,
        );
        self.notes.extend(notes);
        made.objects.extend(texts);
        Ok(())
    }

    fn line(
        &mut self,
        node: &Node,
        shape: Option<&Node>,
        place: Frame,
        look: ShapeLook,
        made: &mut Made,
    ) {
        if place.size[0].hypot(place.size[1]) < 1e-6 || !look.stroke {
            self.notes.add(tr!("infinity.excalidraw.a_line_without_a_length_was_left"));
            return;
        }
        let turn = |n: usize| {
            let mut all = shape?.child("avLst")?.all("gd");
            let own = all.find(|one| one.get("name") == Some(&format!("adj{n}")))?;
            let share: f64 = own.get("fmla")?.strip_prefix("val ")?.trim().parse().ok()?;
            Some((share / 100_000.0).clamp(-20.0, 20.0))
        };
        let (a, b, c) = (turn(1).unwrap_or(0.5), turn(2).unwrap_or(0.5), turn(3).unwrap_or(0.5));
        // Shares of the box, from its top left corner to its bottom right one.
        let (id, points): (_, Vec<[f64; 2]>) = match shape.and_then(|s| s.get("prst")).unwrap_or("line") {
            "bentConnector2" => ("elbow", vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
            "bentConnector3" => ("elbow", vec![[0.0, 0.0], [a, 0.0], [a, 1.0], [1.0, 1.0]]),
            "bentConnector4" => (
                "elbow",
                vec![[0.0, 0.0], [a, 0.0], [a, b], [1.0, b], [1.0, 1.0]],
            ),
            "bentConnector5" => (
                "elbow",
                vec![[0.0, 0.0], [a, 0.0], [a, b], [c, b], [c, 1.0], [1.0, 1.0]],
            ),
            "curvedConnector2" => ("curve", vec![[0.0, 0.0], [0.55, 0.0], [1.0, 0.45], [1.0, 1.0]]),
            name if name.starts_with("curvedConnector") => {
                ("curve", vec![[0.0, 0.0], [a, 0.0], [a, 1.0], [1.0, 1.0]])
            }
            _ => ("line", vec![[0.0, 0.0], [1.0, 1.0]]),
        };
        let world: Vec<[f64; 2]> = (points.iter())
            .map(|p| place.to_world([0, 1].map(|i| (p[i] - 0.5) * place.size[i])))
            .collect();
        let mut body = ShapeBody::new(entry(id), look);
        body.look.bend = (a * 100.0).clamp(0.0, 100.0);
        body.radius = 0.0;
        let mut frame = Frame::default();
        body.place(&mut frame, &world);
        let object = Object::new(frame, Body::Shape(body));
        let about = node.kids.iter().find(|kid| kid.name.starts_with("nv"));
        let about = about.and_then(|about| about.child("cNvCxnSpPr"));
        let to = ["stCxn", "endCxn"].map(|name| Some(about?.child(name)?.get("id")?.to_owned()));
        if to.iter().any(Option::is_some) {
            made.bound.push((object.id, to));
        }
        made.objects.push(object);
    }

    fn photo(
        &mut self,
        scene: &Scene,
        node: &Node,
        groups: &[Group],
        made: &mut Made,
    ) -> Result<(), Refused> {
        let above = self.lineage(scene, node);
        let line = std::iter::once(node).chain(above);
        let props: Vec<&Node> = line.filter_map(|node| node.child("spPr")).collect();
        let Some(place) = props.iter().find_map(|props| frame(props.child("xfrm")?)) else {
            return Ok(());
        };
        let place = outward(groups, place);
        let Some(fill) = node.child("blipFill") else {
            return Ok(());
        };
        let Some(picture) = self.shown(scene, fill)? else {
            self.notes.add(tr!("infinity.pptx.a_picture_mugen_cannot_read_became_a"));
            let name = about(node)[0].and_then(|name| name.get("name")).unwrap_or_default();
            made.objects.push(missing(place, name.to_owned()));
            return Ok(());
        };
        let usual = Node::default();
        let shape = props.iter().find_map(|props| props.child("prstGeom")).unwrap_or(&usual);
        let form = preset(shape, place.size);
        if !matches!(form.entry.id, "rect" | "rounded" | "ellipse")
            || props.first().is_some_and(|own| own.child("custGeom").is_some())
        {
            self.notes.add(tr!("infinity.pptx.a_picture_in_a_shape_became_a"));
        }
        let changed = ["duotone", "clrChange", "biLevel", "grayscl", "lum", "clrRepl"];
        if fill.child("blip").is_some_and(|blip| changed.iter().any(|one| blip.child(one).is_some())) {
            self.notes.add(tr!("infinity.excalidraw.write.a_picture_lost_its_adjustments"));
        }
        let edge = self.edge(scene, &props, node.child("style"));
        let mut look = image::Look {
            radius: rounding(&form, place.size),
            border: if edge.stroke { edge.width } else { 0.0 },
            border_color: edge.stroke_color,
            shadow: edge.shadow,
            shadow_color: edge.shadow_color,
            shadow_opacity: edge.shadow_opacity,
            shadow_blur: edge.shadow_blur,
            shadow_x: edge.shadow_x,
            shadow_y: edge.shadow_y,
            opacity: seen(fill),
            ..image::Look::default()
        };
        look.set_crop(cut(Some(fill)));
        made.objects.push(object_builders::picture(picture, place, look));
        Ok(())
    }

    /// Tables, and what other programs drew for PowerPoint.
    fn framed(
        &mut self,
        scene: &Scene,
        node: &Node,
        groups: &mut Vec<Group>,
        made: &mut Made,
    ) -> Result<(), Refused> {
        let Some(place) = node.child("xfrm").and_then(frame) else {
            return Ok(());
        };
        let place = outward(groups, place);
        let data = node.down(&["graphic", "graphicData"]);
        if let Some(table) = data.and_then(|data| data.child("tbl")) {
            made.objects.extend(self.table(scene, table, place));
            return Ok(());
        }
        // Something of another program has a picture of itself along.
        fn pictured(node: &Node) -> Option<&Node> {
            let own = node.kids.iter().find(|kid| kid.name == "pic");
            own.or_else(|| node.kids.iter().find_map(pictured))
        }
        if let Some(picture) = data.and_then(pictured) {
            self.notes.add(tr!("infinity.pptx.something_of_another_program_became_a_picture"));
            return self.photo(scene, picture, groups, made);
        }
        self.notes.add(tr!("infinity.pptx.a_chart_or_diagram_became_an_empty"));
        let name = about(node)[0].and_then(|name| name.get("name")).unwrap_or_default();
        made.objects.push(missing(place, name.to_owned()));
        Ok(())
    }

    fn table(&mut self, scene: &Scene, table: &Node, place: Frame) -> Option<Object> {
        let palette = &scene.palette;
        let props = table.child("tblPr");
        let on = |key: &str| props.and_then(|props| props.flag(key)) == Some(true);
        let styles = self.styles.clone();
        let called = props.and_then(|props| props.child("tableStyleId")).map(|id| id.text.trim());
        let own = styles.as_ref().and_then(|styles| {
            styles.root.all("tblStyle").find(|style| called.is_some() && style.get("styleId") == called)
        });
        let usual = called.is_some().then(|| pack::tree(TABLE.as_bytes()).ok()).flatten();
        let style = own.or(usual.as_ref());

        let widths: Vec<f64> = (table.child("tblGrid")?.all("gridCol"))
            .map(|col| (col.number("w").unwrap_or(0.0) * UNIT).max(1.0))
            .collect();
        let rows: Vec<&Node> = table.all("tr").collect();
        if rows.is_empty() || widths.is_empty() {
            return None;
        }
        if rows.len() > MAX_ROWS || widths.len() > MAX_COLS {
            self.notes.add(tr!("infinity.pptx.a_table_was_larger_than_mugen_allows"));
        }
        let (count, wide) = (rows.len().min(MAX_ROWS), widths.len().min(MAX_COLS));
        let mut body = DataBody::new(data::Look {
            rows: count as f64,
            cols: wide as f64,
            header_row: on("firstRow"),
            header_col: on("firstCol"),
            header_opacity: 0.0,
            header_weight: 400.0,
            numbers: false,
            lines: Lines::None,
            ..data::Look::default()
        });
        let heights: Vec<f64> = (rows[..count].iter())
            .map(|row| (row.number("h").unwrap_or(0.0) * UNIT).max(1.0))
            .collect();
        body.measured(&widths[..wide], &heights);

        let mut notes = Notes::default();
        // How often each look of the words comes, those of the first row apart.
        let mut looks: Vec<(words::Plain, bool, usize)> = Vec::new();
        let mut edges = [None, None];
        for (r, row) in rows[..count].iter().enumerate() {
            for (c, cell) in row.all("tc").take(wide).enumerate() {
                let part = |name: &str| style.and_then(|style| style.child(name));
                // Those parts of the style that a cell is in, the strongest first.
                let parts: Vec<&Node> = [
                    (r == 0 && on("firstRow"), "firstRow"),
                    (r + 1 == rows.len() && on("lastRow"), "lastRow"),
                    (c == 0 && on("firstCol"), "firstCol"),
                    (c + 1 == widths.len() && on("lastCol"), "lastCol"),
                    (on("bandRow") && (r + usize::from(!on("firstRow"))) % 2 == 1, "band1H"),
                    (on("bandCol") && (c + usize::from(!on("firstCol"))) % 2 == 1, "band1V"),
                    (true, "wholeTbl"),
                ]
                .into_iter()
                .filter_map(|(is, name)| is.then(|| part(name)).flatten())
                .collect();
                let own = cell.child("tcPr");
                let paint = own.and_then(|own| palette.paint(own, None)).or_else(|| {
                    parts.iter().find_map(|part| {
                        let style = part.child("tcStyle")?;
                        (style.child("fill").and_then(|fill| palette.paint(fill, None)))
                            .or_else(|| palette.from_theme(style.child("fillRef")?))
                    })
                });
                for (i, names) in [["lnB", "lnT"], ["lnR", "lnL"]].into_iter().enumerate() {
                    let inside = ["insideH", "insideV"][i];
                    let line = names.iter().find_map(|name| own?.child(name)).or_else(|| {
                        let borders = parts.iter().filter_map(|part| part.down(&["tcStyle", "tcBdr", inside]));
                        borders.filter_map(|border| border.child("ln")).next()
                    });
                    let ink = line.and_then(|line| Some((palette.paint(line, None)?, line)));
                    if let (None, Some((Paint::Solid(ink), line))) = (&edges[i], ink) {
                        edges[i] = Some((ink, line.number("w").unwrap_or(12_700.0) * UNIT));
                    }
                }
                let span = |key: &str| cell.number(key).unwrap_or(1.0) > 1.0;
                if span("gridSpan") || span("rowSpan") {
                    notes.add(tr!("infinity.pptx.merged_cells_came_apart"));
                }
                let Some(target) = body.cell_mut([r, c]) else {
                    continue;
                };
                target.back = match paint {
                    Some(Paint::Solid(ink) | Paint::Ramp([ink, _], ..)) if ink.alpha > 0.0 => {
                        Some(over(ink, 0xff_ffff))
                    }
                    _ => None,
                };
                let Some(said) = cell.child("txBody") else {
                    continue;
                };
                let deck = &self.deck;
                let says = (said.child("lstStyle").map(Say::Levels).into_iter())
                    .chain(parts.iter().filter_map(|part| part.child("tcTxStyle")).map(Say::Style))
                    .chain(deck.root.child("defaultTextStyle").map(Say::Levels))
                    .collect();
                let voice = Voice {
                    says,
                    palette,
                    part: scene.part,
                    pages: &self.pages,
                };
                let bold = parts.iter().find_map(|part| part.child("tcTxStyle")?.flag("b"));
                if let Some(plain) = voice.plain(said, &mut notes) {
                    target.words.clone_from(&plain.words);
                    target.bold = plain.bold || bold == Some(true);
                    target.align = (plain.align != AlignX::Left).then_some(plain.align);
                    let header = r == 0 && on("firstRow");
                    let same = |one: &&mut (words::Plain, bool, usize)| {
                        one.1 == header && one.0.like(&plain)
                    };
                    match looks.iter_mut().find(same) {
                        Some(known) => known.2 += 1,
                        None => looks.push((plain, header, 1)),
                    }
                }
            }
        }
        let usual = |header: bool| {
            let own = looks.iter().filter(|(_, is, _)| *is == header);
            own.max_by_key(|(.., times)| *times).map(|(plain, ..)| plain)
        };
        let lead = usual(false).or(usual(true));
        if looks.iter().filter(|(_, header, _)| !header).count() > 1 {
            notes.add(tr!("infinity.pptx.words_in_a_table_that_looked_apart"));
        }
        if let Some(lead) = lead {
            (body.look.text.font, body.look.text.size) = (lead.font.clone(), lead.size);
            body.look.text.color = Some(lead.ink.rgb);
        }
        body.look.header_ink = usual(true).map(|plain| plain.ink.rgb);
        body.look.text.line_gap = 120.0;
        body.look.text.padding = 6.0;
        body.look.text.down = AlignY::Middle;
        body.look.lines = match edges {
            [Some(_), Some(_)] => Lines::All,
            [Some(_), None] => Lines::Rows,
            [None, Some(_)] => Lines::Columns,
            [None, None] => Lines::None,
        };
        if let Some((ink, width)) = edges[0].or(edges[1]) {
            (body.look.line_color, body.look.line_width) = (Some(ink.rgb), width.clamp(0.5, 20.0));
            body.look.line_opacity = ink.alpha * 100.0;
        }
        self.notes.extend(notes);
        // The box a file gives for a table is often not the one its columns make.
        let corner = place.to_world(place.size.map(|v| -v / 2.0));
        let size = [widths[..wide].iter().sum(), heights.iter().sum()];
        let mut own = Frame {
            size,
            flip: [false; 2],
            ..place
        };
        let now = own.to_world(size.map(|v| -v / 2.0));
        own.center = [0, 1].map(|i| own.center[i] + corner[i] - now[i]);
        let frame = body.fit(&own);
        Some(Object::new(frame, Body::Data(body)))
    }
}

/// A colour that lets something through, on that.
fn over(ink: Ink, under: u32) -> u32 {
    let mix = |by: u32| {
        let (a, b) = (f64::from(ink.rgb >> by & 0xff), f64::from(under >> by & 0xff));
        ((a * ink.alpha + b * (1.0 - ink.alpha)).round() as u32) << by
    };
    mix(16) | mix(8) | mix(0)
}

/// How much of a picture shows through nothing, in percent.
fn seen(fill: &Node) -> f64 {
    let share = fill.down(&["blip", "alphaModFix"]).and_then(|one| one.share("amt"));
    share.unwrap_or(1.0).clamp(0.0, 1.0) * 100.0
}

/// The corners of a picture that has the outline of a shape.
fn rounding(form: &Form, [w, h]: [f64; 2]) -> f64 {
    match form.entry.id {
        "ellipse" => w.min(h) / 2.0,
        "rounded" => form.radius,
        _ => 0.0,
    }
}

/// What a fill cuts off its picture, as the board keeps it.
fn cut(fill: Option<&Node>) -> [f64; 4] {
    let sides = |node: Option<&Node>| {
        ["l", "t", "r", "b"].map(|key| node.and_then(|node| node.share(key)).unwrap_or(0.0))
    };
    let own = sides(fill.and_then(|fill| fill.child("srcRect"))).map(|v| v.max(0.0));
    let laid = sides(fill.and_then(|fill| fill.down(&["stretch", "fillRect"])));
    kit_crop([0, 1, 2, 3].map(|i| {
        let axis = i % 2;
        // A picture laid out past the shape loses what is past it.
        let span = (1.0 - laid[axis] - laid[axis + 2]).max(1e-6);
        let left = (1.0 - own[axis] - own[axis + 2]).max(0.0);
        own[i] + (-laid[i] / span).max(0.0) * left
    }))
}

/// Shapes for an outline that was drawn by hand: one for the inside of all of it, and one for each
/// line along it where the inside alone will not do.
fn outlined(runs: &[(crate::object::outline::Run, bool, bool)], place: Frame, look: &ShapeLook) -> Vec<Object> {
    let object = |points: &[[f64; 2]], closed: bool, look: ShapeLook| {
        let id = if closed { "freeform" } else { "polyline" };
        let mut body = ShapeBody::new(entry(id), look);
        let share = |p: &[f64; 2]| [0, 1].map(|i| p[i] / place.size[i].max(1e-6) - 0.5);
        body.points = points.iter().map(share).collect();
        Object::new(place, Body::Shape(body))
    };
    if let [(run, filled, lined)] = runs
        && run.closed
    {
        let mut look = look.clone();
        look.stroke &= *lined;
        if !filled {
            look.fill = Fill::None;
        }
        return vec![object(&run.points, true, look)];
    }
    let mut all = Vec::new();
    let inside = joined(runs.iter().filter(|(_, filled, _)| *filled).map(|(run, ..)| run));
    if look.fill != Fill::None && inside.len() > 2 {
        let look = ShapeLook {
            stroke: false,
            ..look.clone()
        };
        all.push(object(&inside, true, look));
    }
    for (run, ..) in runs.iter().filter(|(.., lined)| *lined && look.stroke) {
        let look = ShapeLook {
            fill: Fill::None,
            shadow: false,
            ..look.clone()
        };
        all.push(object(&run.points, run.closed, look));
    }
    all
}

/// Attaches lines to what they were attached to, without moving them.
fn bind(made: Made) -> Vec<Object> {
    let Made {
        mut objects,
        ids,
        bound,
    } = made;
    for (line, to) in bound {
        let Some(at) = objects.iter().position(|object| object.id == line) else {
            continue;
        };
        let Some(ends) = ends(&objects[at]) else {
            continue;
        };
        let binds = [0, 1].map(|i| {
            let id = ids.get(to[i].as_ref()?)?;
            let target = objects.iter().find(|object| object.id == *id)?;
            // What was moved by something else than PowerPoint may have left its lines behind.
            let near = target.id != line && target.frame.contains(ends[i], 4.0);
            near.then(|| held(target, ends[i]))
        });
        if let Body::Shape(shape) = &mut objects[at].body
            && binds.iter().any(Option::is_some)
        {
            (shape.binds, shape.look.gap) = (binds, 0.0);
        }
    }
    objects
}

#[cfg(test)]
mod tests;
