//! The shortcuts: what each does, the keys it has, and the ones it usually has.

use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use rune::prefs::Prefs;
use rune::{Key, KeyEvent, PhysicalKeyCode};
use std::cell::RefCell;
use std::fmt;

/// A key by what it types, or by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// Lower case.
    Char(char),
    Function(u8),
    Named(&'static str),
}

const NAMED: [(Key, &str); 14] = [
    (Key::Enter, "Enter"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Del"),
    (Key::Left, "Left"),
    (Key::Right, "Right"),
    (Key::Up, "Up"),
    (Key::Down, "Down"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "PgUp"),
    (Key::PageDown, "PgDn"),
    (Key::Insert, "Ins"),
    (Key::Tab, "Tab"),
    (Key::Escape, "Esc"),
];
const SPACE: Stroke = Stroke::Char(' ');

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub stroke: Stroke,
}

impl Stroke {
    fn of(key: &Key) -> Option<Self> {
        let typed = match key {
            Key::Command(c) => *c,
            Key::Text(text) => {
                let mut chars = text.chars();
                let first = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                first
            }
            Key::Function(n) => return Some(Self::Function(*n)),
            _ => {
                let (_, name) = NAMED.iter().find(|(named, _)| named == key)?;
                return Some(Self::Named(name));
            }
        };
        typed.to_lowercase().next().map(Self::Char)
    }

    fn name(self) -> String {
        match self {
            SPACE => "Space".into(),
            Self::Char(c) => c.to_uppercase().collect(),
            Self::Function(n) => format!("F{n}"),
            Self::Named(name) => name.into(),
        }
    }

    fn read(name: &str) -> Option<Self> {
        if name == "Space" {
            return Some(SPACE);
        }
        if let Some((_, known)) = NAMED.iter().find(|(_, known)| *known == name) {
            return Some(Self::Named(known));
        }
        let mut chars = name.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return c.to_lowercase().next().map(Self::Char);
        }
        let n = name.strip_prefix('F')?.parse().ok()?;
        (1..=24).contains(&n).then_some(Self::Function(n))
    }

    /// Whether a control the keyboard is on has a use for it.
    pub fn presses(self) -> bool {
        self == SPACE || matches!(self, Self::Named(_))
    }
}

impl Chord {
    pub fn of(ev: &KeyEvent, physical: Option<PhysicalKeyCode>) -> Option<Self> {
        if ev.mods.logo {
            return None;
        }
        let mut stroke = Stroke::of(&ev.key)?;
        if ev.mods.shift {
            // By position: what Shift with a digit types differs between layouts.
            let digit = physical.and_then(digit).filter(|_| !ev.mods.cmd);
            stroke = match (digit, stroke) {
                (Some(digit), _) => Stroke::Char(digit),
                (_, Stroke::Char('{')) => Stroke::Char('['),
                (_, Stroke::Char('}')) => Stroke::Char(']'),
                _ => stroke,
            };
        }
        Some(Self {
            ctrl: ev.mods.cmd,
            shift: ev.mods.shift,
            alt: ev.mods.alt,
            stroke,
        })
    }

    fn read(text: &str) -> Option<Self> {
        // In this order, so what is left is the key, even if that is a plus.
        let (ctrl, text) = part(text, "Ctrl+");
        let (alt, text) = part(text, "Alt+");
        let (shift, text) = part(text, "Shift+");
        let stroke = Stroke::read(text)?;
        Some(Self {
            ctrl,
            shift,
            alt,
            stroke,
        })
    }

    /// Its keys one by one, as tooltips show them.
    pub fn caps(self) -> Vec<String> {
        [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, name)| name.to_owned())
        .chain([self.stroke.name()])
        .collect()
    }

    /// Escape always leaves what is open, and Tab always goes from control to control.
    pub fn reserved(self) -> bool {
        matches!(self.stroke, Stroke::Named("Esc" | "Tab"))
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.caps().join("+"))
    }
}

fn part<'a>(text: &'a str, name: &str) -> (bool, &'a str) {
    text.strip_prefix(name)
        .map_or((false, text), |rest| (true, rest))
}

fn digit(key: PhysicalKeyCode) -> Option<char> {
    Some(match key {
        PhysicalKeyCode::Digit0 => '0',
        PhysicalKeyCode::Digit1 => '1',
        PhysicalKeyCode::Digit2 => '2',
        PhysicalKeyCode::Digit3 => '3',
        PhysicalKeyCode::Digit4 => '4',
        PhysicalKeyCode::Digit5 => '5',
        PhysicalKeyCode::Digit6 => '6',
        PhysicalKeyCode::Digit7 => '7',
        PhysicalKeyCode::Digit8 => '8',
        PhysicalKeyCode::Digit9 => '9',
        _ => return None,
    })
}

macro_rules! commands {
    ($($group:literal { $($command:ident $id:literal $name:literal [$($usual:literal),*];)* })*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Command { $($($command,)*)* }

        pub const ALL: &[Command] = &[$($(Command::$command,)*)*];

        impl Command {
            pub fn name(self) -> &'static str {
                match self { $($(Self::$command => crate::interface::i18n::label($name),)*)* }
            }

            pub fn group(self) -> &'static str {
                match self { $($(Self::$command => $group,)*)* }
            }

            /// Its name in the store.
            pub fn key(self) -> &'static str {
                match self { $($(Self::$command => concat!("app.key.", $id),)*)* }
            }

            fn usual(self) -> Vec<Chord> {
                let names: &[&str] = match self { $($(Self::$command => &[$($usual),*],)*)* };
                names.iter().filter_map(|name| Chord::read(name)).collect()
            }
        }
    };
}

/// A sheet with a plus.
pub const NEW: [&str; 2] = [
    "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6",
    "M12 11.5v6M9 14.5h6",
];
/// A disk.
pub const SAVE: [&str; 1] = ["M5 4h11l4 4v12H4V5a1 1 0 0 1 1-1ZM8 4v5h7V4M8 20v-6h8v6"];

commands! {
    "Tools" {
        Pencil "pencil" "Pencil" ["P", "D"];
        Text "text" "Text" ["T"];
        Eraser "eraser" "Eraser" ["E"];
        Select "select" "Select" ["V"];
        Shapes "shapes" "Shapes" ["S"];
        Image "image" "Image" ["I"];
        Audio "audio" "Audio" ["A"];
        Data "data" "Data" ["G"];
        Math "math" "Math" ["M"];
        Hand "hand" "Hand" ["H"];
        Laser "laser" "Laser pointer" ["L"];
        LendHand "lend-hand" "Hold for the Hand" ["Space"];
    }
    "Zoom" {
        ZoomIn "zoom-in" "Zoom in" ["Ctrl++", "Ctrl+="];
        ZoomOut "zoom-out" "Zoom out" ["Ctrl+-"];
        ResetZoom "zoom-reset" "Reset zoom to 100%" ["Ctrl+0"];
        Fit "zoom-fit" "Zoom to fit" ["Shift+1"];
        SplitBeside "split-beside" "Two views side by side" ["Alt+2"];
        SplitBelow "split-below" "Two views one above the other" ["Alt+3"];
        OtherView "other-view" "Go to the other view" ["F6"];
    }
    "File" {
        NewBoard "new-board" "New board" ["Ctrl+N"];
        Save "save" "Save" ["Ctrl+S"];
        SaveAs "save-as" "Save as" ["Ctrl+Shift+S"];
    }
    "Pages and settings" {
        PreviousPage "page-previous" "Previous page" ["Ctrl+PgUp"];
        NextPage "page-next" "Next page" ["Ctrl+PgDn"];
        Present "present" "Present from the first page" ["F5"];
        PresentHere "present-here" "Present from this page" ["Shift+F5"];
        Notes "notes" "Presenter notes" ["Alt+N"];
        LeaveOut "leave-out" "Leave out of the presentation" [];
        PageColor "page-color" "Page color" ["Alt+P"];
        Settings "settings" "Settings" ["Ctrl+,"];
        Palette "palette" "Command palette" ["Ctrl+K"];
        ZoomSelection "zoom-selection" "Zoom to selection" ["Shift+2"];
        Minimap "minimap" "Show or hide the minimap" ["Alt+M"];
        Eyedropper "eyedropper" "Pick a color from the board" ["Shift+I"];
        PreviousTool "previous-tool" "Previous tool" ["X"];
        CopyPicture "copy-picture" "Copy selection as a picture" ["Alt+Shift+S"];
        ViewBack "view-back" "Back to the view before" ["Shift+B"];
        SaveView "save-view" "Save this view" ["Alt+V"];
        LockZoom "lock-zoom" "Lock or unlock zoom" ["Alt+Z"];
        Ruler "ruler" "Show or hide the ruler" ["Alt+R"];
        OnTop "on-top" "Keep on top of other windows" ["Alt+T"];
    }
    "Edit" {
        Undo "undo" "Undo" ["Ctrl+Z"];
        Redo "redo" "Redo" ["Ctrl+Shift+Z", "Ctrl+Y"];
        Copy "copy" "Copy" ["Ctrl+C"];
        Cut "cut" "Cut" ["Ctrl+X"];
        Paste "paste" "Paste" ["Ctrl+V"];
        SelectAll "select-all" "Select all" ["Ctrl+A"];
        Replace "replace" "Find and replace" ["Ctrl+H"];
        CopyLook "copy-look" "Copy formatting" ["Ctrl+Shift+C"];
        CopyMarkdown "copy-markdown" "Copy as Markdown" ["Alt+Shift+C"];
        Stamp "date-time" "Paste date and time" ["Alt+Shift+D"];
        Code "code" "Insert code" ["C"];
        MindMap "mind-map" "Mind map" ["Shift+M"];
        Fold "fold" "Collapse or expand a branch" ["Ctrl+/"];
        Hide "hide" "Hide behind a marker" ["Alt+H"];
        GiveLook "paste-look" "Paste formatting" ["Ctrl+Shift+V"];
        Duplicate "duplicate" "Duplicate" ["Ctrl+D"];
        Delete "delete" "Delete" ["Del", "Backspace"];
        Edit "edit" "Edit words, crop or finish a shape" ["Enter"];
        Properties "properties" "Image properties" ["Alt+Enter"];
        Link "link" "Add or edit a link" ["Ctrl+Shift+K"];
        OpenLink "link-open" "Open the link" ["Alt+O"];
    }
    "Move and flip" {
        NudgeLeft "nudge-left" "Move left, further with Shift" ["Left"];
        NudgeRight "nudge-right" "Move right, further with Shift" ["Right"];
        NudgeUp "nudge-up" "Move up, further with Shift" ["Up"];
        NudgeDown "nudge-down" "Move down, further with Shift" ["Down"];
        FlipX "flip-x" "Flip across" ["Shift+H"];
        FlipY "flip-y" "Flip down" ["Shift+V"];
    }
    "Groups and layers" {
        Group "group" "Group" ["Ctrl+G"];
        Ungroup "ungroup" "Ungroup" ["Ctrl+Shift+G"];
        Lock "lock" "Lock or unlock" ["Ctrl+L"];
        Front "front" "Bring to front" ["Ctrl+Shift+]"];
        Forward "forward" "Bring forward" ["Ctrl+]"];
        Backward "backward" "Send backward" ["Ctrl+["];
        Back "back" "Send to back" ["Ctrl+Shift+["];
        Keep "component-keep" "Save as component" ["Alt+Shift+K"];
        Components "components" "Components" ["Alt+K"];
    }
    "Layers" {
        NewLayer "layer-new" "New layer" ["Ctrl+Shift+N"];
        LayerAbove "layer-above" "Go to the layer above" ["Alt+]"];
        LayerBelow "layer-below" "Go to the layer below" ["Alt+["];
        RenameLayer "layer-rename" "Rename layer" [];
        DuplicateLayer "layer-duplicate" "Duplicate layer" ["Ctrl+J"];
        DeleteLayer "layer-delete" "Delete layer" [];
        RaiseLayer "layer-raise" "Move layer up" [];
        LowerLayer "layer-lower" "Move layer down" [];
        HideLayer "layer-hide" "Hide or show layer" [];
        LockLayer "layer-lock" "Lock or unlock layer" [];
        SoloLayer "layer-solo" "Show only this layer" [];
        SelectLayer "layer-select" "Select all on the layer" [];
        ToLayer "layer-take" "Move selection to the active layer" [];
        MergeDown "layer-merge-down" "Merge layer down" ["Ctrl+E"];
        MergePicked "layer-merge-picked" "Merge picked layers" [];
        MergeVisible "layer-merge-visible" "Merge visible layers" ["Ctrl+Shift+E"];
        LayersPanel "layers-panel" "Show or hide the layers panel" [];
    }
}

impl Command {
    /// Whether holding Shift as well makes no difference to whether it runs.
    fn loose(self) -> bool {
        matches!(
            self,
            Self::ZoomIn
                | Self::ZoomOut
                | Self::PreviousPage
                | Self::NextPage
                | Self::Delete
                | Self::Edit
                | Self::NudgeLeft
                | Self::NudgeRight
                | Self::NudgeUp
                | Self::NudgeDown
        )
    }

    /// Whether `own`, one of its chords, answers to `pressed`.
    fn answers(self, own: Chord, pressed: Chord) -> bool {
        own == pressed
            || self.loose()
                && pressed.shift
                && own
                    == Chord {
                        shift: false,
                        ..pressed
                    }
    }
}

thread_local! {
    static NOW: RefCell<Vec<Vec<Chord>>> = RefCell::new(usual());
}

fn usual() -> Vec<Vec<Chord>> {
    ALL.iter().map(|command| command.usual()).collect()
}

/// Reads the keys of every shortcut. One whose keys make no sense has its usual ones.
pub fn load(prefs: &Prefs) {
    let all = ALL.iter().map(|command| {
        let names: Option<Vec<String>> = prefs.get(command.key());
        names
            .and_then(|names| names.iter().map(|name| Chord::read(name)).collect())
            .filter(|chords: &Vec<Chord>| !chords.iter().any(|chord| chord.reserved()))
            .unwrap_or_else(|| command.usual())
    });
    let all = all.collect();
    NOW.with(|now| *now.borrow_mut() = all);
}

pub fn chords(command: Command) -> Vec<Chord> {
    NOW.with(|now| now.borrow()[command as usize].clone())
}

/// The first of a shortcut's keys, for a tooltip.
pub fn caps(command: Command) -> Vec<String> {
    let first = chords(command).first().copied();
    first.map(Chord::caps).unwrap_or_default()
}

/// Whether `search` is about a shortcut: by its name, its group, or its keys. Once it names Ctrl, Alt
/// or Shift the rest of it is keys too, so "ctrl z" is not everything that zooms.
pub fn matches(command: Command, search: &str) -> bool {
    let search = search.to_lowercase();
    // The plus between keys is not one of them, unless it stands alone.
    let words: Vec<&str> = search
        .split_whitespace()
        .flat_map(|word| match word.strip_suffix("++") {
            Some(rest) => vec![rest, "+"],
            None if word == "+" => vec![word],
            None => word.split('+').filter(|part| !part.is_empty()).collect(),
        })
        .collect();
    let keys = words.iter().any(|w| matches!(*w, "ctrl" | "alt" | "shift"));
    let named =
        format!("{} {}", command.name(), crate::interface::i18n::label(command.group())).to_lowercase();
    let spoken = |word: &str| {
        let word = word.trim_end_matches('%');
        let mut parts = named.split(|c: char| !c.is_alphanumeric());
        !keys && parts.any(|part| part.starts_with(word))
    };
    let mut chords: Vec<Vec<String>> = chords(command).into_iter().map(Chord::caps).collect();
    // One without keys can still be found by its name.
    chords.push(Vec::new());
    chords.iter().any(|caps| {
        words
            .iter()
            .all(|word| spoken(word) || caps.iter().any(|cap| cap.to_lowercase() == *word))
    })
}

pub fn altered(command: Command) -> bool {
    chords(command) != command.usual()
}

pub fn put(c: &mut Canvas, command: Command, chords: Vec<Chord>) {
    let prefs = c.presets.prefs_mut();
    if chords != command.usual() {
        let names: Vec<String> = chords.iter().map(Chord::to_string).collect();
        let _ = prefs.set(command.key(), &names);
    } else if prefs.contains(command.key()) {
        let _ = prefs.remove(command.key());
    }
    NOW.with(|now| now.borrow_mut()[command as usize] = chords);
}

pub fn reset(c: &mut Canvas, command: Command) {
    for chord in command.usual() {
        while let Some(other) = meeting(command, chord).find(|other| !other.allowed()) {
            take(c, other, command, chord);
        }
    }
    put(c, command, command.usual());
}

/// What `pressed` runs. Keys given exactly come before those that also work with Shift. A command
/// of a feature that is off does nothing, and its keys are free.
pub fn find(pressed: Chord) -> Option<Command> {
    let has =
        |command: &&Command, test: &dyn Fn(Chord) -> bool| {
            command.allowed() && chords(**command).into_iter().any(test)
        };
    let exact = ALL.iter().find(|c| has(c, &|own| own == pressed));
    exact
        .or_else(|| ALL.iter().find(|c| has(c, &|own| c.answers(own, pressed))))
        .copied()
}

/// Another shortcut that `chord` would also run, if `command` had it. Nobody is asked about one
/// that is off, which they do not see.
pub fn clash(command: Command, chord: Chord) -> Option<Command> {
    meeting(command, chord).find(Owned::allowed)
}

fn meeting(command: Command, chord: Chord) -> impl Iterator<Item = Command> {
    let meets =
        move |other: Command, own: Chord| other.answers(own, chord) || command.answers(chord, own);
    ALL.iter()
        .copied()
        .filter(move |other| *other != command)
        .filter(move |other| chords(*other).into_iter().any(|own| meets(*other, own)))
}

/// Takes from `other` what `chord` would also run, if `command` had it.
fn take(c: &mut Canvas, other: Command, command: Command, chord: Chord) {
    let left: Vec<Chord> = chords(other)
        .into_iter()
        .filter(|own| !(other.answers(*own, chord) || command.answers(chord, *own)))
        .collect();
    put(c, other, left);
}

/// Gives `command` a chord in place of its `index`th, or as one more, and takes it from any other,
/// also from one that is off: what was chosen last still holds when that comes back.
pub fn give(c: &mut Canvas, command: Command, index: Option<usize>, chord: Chord) {
    while let Some(other) = meeting(command, chord).next() {
        take(c, other, command, chord);
    }
    let mut own = chords(command);
    match index.and_then(|i| own.get_mut(i)) {
        Some(old) => *old = chord,
        None => own.push(chord),
    }
    // The same keys twice are once.
    let mut seen: Vec<Chord> = Vec::new();
    for chord in own {
        if !seen.contains(&chord) {
            seen.push(chord);
        }
    }
    put(c, command, seen);
}

/// Whether a key coming up is the one that lends the Hand, whatever else is held by now.
pub fn lends(ev: &KeyEvent) -> bool {
    let stroke = Stroke::of(&ev.key);
    stroke.is_some_and(|stroke| {
        chords(Command::LendHand)
            .iter()
            .any(|own| own.stroke == stroke)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_found_by_name_group_and_keys() {
        let found = |search: &str| -> Vec<Command> {
            let all = ALL.iter().copied();
            all.filter(|command| matches(*command, search)).collect()
        };
        assert_eq!(found("").len(), ALL.len());
        assert_eq!(found("ctrl z"), [Command::Undo, Command::Redo]);
        assert_eq!(found("Ctrl+Shift+Z"), [Command::Redo]);
        assert_eq!(found("ctrl++"), [Command::ZoomIn]);
        assert_eq!(found("100%"), [Command::ResetZoom]);
        assert_eq!(found("bring front"), [Command::Front]);
        assert!(found("zoom").len() >= 4 && found("layers").contains(&Command::Lock));
        assert!(found("p").contains(&Command::Pencil));
        assert!(found("nothing").is_empty());
    }

    #[test]
    fn no_two_commands_come_with_the_same_keys() {
        let all = || ALL.iter().flat_map(|command| command.usual().into_iter().map(move |k| (k, *command)));
        for (keys, command) in all() {
            let same: Vec<Command> = all().filter(|(k, _)| *k == keys).map(|(_, it)| it).collect();
            assert_eq!(same, [command], "{keys}");
        }
    }
}
