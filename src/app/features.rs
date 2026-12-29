//! What Mugen can do beyond a plain canvas, in one place: the sections of the Features page, the
//! features in them, the parts those are made of, and which part everything else belongs to.
//!
//! The toolbar, the menus, the palette, the shortcuts, the tools' settings and the settings window
//! all ask here whether something shows, and the page of a feature lists what a part adds by asking
//! the same. To add a feature, add it to the table below and send what it brings to it in `home`, in
//! `features/owners.rs`.
//!
//! This is only about controls. What is on a board opens, shows, exports and syncs whatever is on.

pub(crate) mod on_and_off;
pub(crate) mod owners;
pub(crate) mod places;

use crate::app_settings::categories::tab_icon;
use crate::app_settings::Tab;
use crate::commands::cog_menu;
use crate::interface::icons;
use crate::tools::select::arrange::Action;
use crate::tools::Tool;
use on_and_off::NOW;

macro_rules! features {
    ($($section:literal { $($feature:ident $key:literal $name:literal $about:literal {
        $($part:ident $id:literal $called:literal $does:literal;)*
    })* })*) => {
        /// Something people would recognise by its name.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Feature { $($($feature,)*)* }

        /// What a feature is made of. Each can be on without the others.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Part { $($($($part,)*)*)* }

        impl Feature {
            pub const ALL: &'static [Self] = &[$($(Self::$feature,)*)*];

            /// The title it stands under.
            pub fn section(self) -> &'static str {
                match self { $($(Self::$feature => $section,)*)* }
            }

            /// Its name in the store.
            pub fn key(self) -> &'static str {
                match self { $($(Self::$feature => $key,)*)* }
            }

            /// What its line in the settings goes by.
            pub fn row(self) -> &'static str {
                match self { $($(Self::$feature => concat!("feature-", $key),)*)* }
            }

            pub fn name(self) -> &'static str {
                match self { $($(Self::$feature => crate::interface::i18n::label($name),)*)* }
            }

            pub fn about(self) -> &'static str {
                match self { $($(Self::$feature => crate::interface::i18n::label($about),)*)* }
            }

            pub fn parts(self) -> &'static [Part] {
                match self { $($(Self::$feature => &[$(Part::$part,)*],)*)* }
            }
        }

        impl Part {
            pub const ALL: &'static [Self] = &[$($($(Self::$part,)*)*)*];

            pub fn feature(self) -> Feature {
                match self { $($($(Self::$part => Feature::$feature,)*)*)* }
            }

            /// Its name in the store.
            pub fn key(self) -> &'static str {
                match self { $($($(Self::$part => $id,)*)*)* }
            }

            /// What its line in the settings goes by.
            pub fn row(self) -> &'static str {
                match self { $($($(Self::$part => concat!("part-", $id),)*)*)* }
            }

            pub fn name(self) -> &'static str {
                match self { $($($(Self::$part => crate::interface::i18n::label($called),)*)*)* }
            }

            pub fn about(self) -> &'static str {
                match self { $($($(Self::$part => crate::interface::i18n::label($does),)*)*)* }
            }
        }
    };
}

/// The features whose settings go on applying while they are hidden.
const YOURS: &str = "Make it yours";

features! {
    "Drawing and style" {
        BrushLab "brush-lab" "Brush lab" "Tune how your pens feel and what their lines look like" {
            BrushTip "brush-tip" "Tip shape" "Flat, round or slanted tips";
            BrushFlow "brush-flow" "Flow and hardness" "Soft edges, and ink that builds up";
            BrushSmoothing "brush-smoothing" "Smoothing" "Steadies a shaky line";
            BrushPressure "brush-pressure" "Pressure and speed" "Lines that change with how hard and how fast you draw";
            BrushTaper "brush-taper" "Taper" "Lines that start and end thin";
            BrushTexture "brush-texture" "Texture" "Grain like paper or chalk";
            BrushDabs "brush-dabs" "Dabs" "Strokes made of scattered dots";
            BrushDashes "brush-dashes" "Dashed lines" "Dashes and dots instead of a solid line";
            BrushSteps "brush-steps" "Straight-line steps" "Choose the angles straight lines keep to";
            CleanShapes "clean-shapes" "Clean shapes" "Hold still, and a rough shape becomes a neat one";
        }
        EraserModes "eraser-modes" "Eraser modes" "More ways to erase than rubbing out bit by bit" {
            EraseStrokes "erase-strokes" "Whole strokes" "One touch takes the whole line";
            EraseObjects "erase-objects" "Whole objects" "One touch takes the whole object";
            EraseAreas "erase-areas" "Areas" "Draw around what should go";
            EraserTip "eraser-tip" "Tip and pressure" "Its shape, softness, strength and pen pressure";
            EraserFilter "eraser-filter" "What gets erased" "Leave text, pictures or other things alone";
        }
        MoreShapes "more-shapes" "More shapes" "Shapes for diagrams, notes and decoration" {
            Polygons "polygons" "Polygons" "From pentagons up, and outlines of your own";
            Stars "stars" "Stars" "Stars, bursts and seals";
            Flowchart "flowchart" "Flowchart" "Steps, decisions and other flowchart symbols";
            Callouts "callouts" "Callouts" "Speech and thought bubbles";
            Brackets "brackets" "Brackets" "Brackets, parentheses and braces";
            Symbols "symbols" "Symbols" "Hearts, clouds, check marks and more";
        }
        Effects "effects" "Effects" "Make text, shapes and pictures stand out" {
            Gradients "gradients" "Gradients" "Fill shapes with one color fading into another";
            Patterns "patterns" "Patterns" "Fill shapes with lines, dots or bricks";
            Shadows "shadows" "Shadows" "A soft shadow behind objects";
            BlendModes "blend-modes" "Blend modes" "Mix the colors of objects that overlap";
            LetterOutlines "letter-outlines" "Letter outlines" "A line around every letter";
            Transparency "transparency" "Transparency" "Let what is behind text, shapes and pictures show through";
        }
        TextLayout "text-layout" "Text layout" "Fine control over how text is set" {
            TextSpacing "text-spacing" "Spacing" "Room between lines, letters and paragraphs";
            LetterCase "letter-case" "Letter case" "UPPER, lower and Title Case without retyping";
            TextBoxes "text-boxes" "Fixed boxes" "Text boxes of a set size, and what happens to text that does not fit";
            TextBackdrop "text-backdrop" "Background and border" "Put text on a colored card";
            TextRotation "text-rotation" "Rotation" "Set the angle of text";
        }
        PictureEditing "picture-editing" "Picture editing" "Improve pictures without leaving the board" {
            PictureAdjust "picture-adjust" "Brightness and color" "Brightness, contrast, warmth and more";
            PictureFrame "picture-frame" "Corners and border" "Round the corners and add a frame";
        }
        CopyFormatting "copy-formatting" "Copy formatting" "Make one object look like another" {
            CopyLook "copy-look" "Copy and paste a look" "Take the style of one object and give it to others";
        }
        MyPresets "my-presets" "My presets" "Keep the styles and shapes you use most" {
            ToolPresets "tool-presets" "Own tool presets" "Save the settings of a tool under a name";
            FavoriteShapes "favorite-shapes" "Favorite shapes" "Mark shapes to find them at the top";
        }
    }
    "Organizing" {
        Layers "layers" "Layers" "Draw on separate sheets that lie on top of each other" {
            LayersPanel "layers-panel" "Layers panel" "Add, order, hide and lock layers";
            LayerBlending "layer-blending" "Blending and opacity" "Fade a whole layer or mix it with those below";
            LayerMerging "layer-merging" "Merging" "Turn several layers into one";
        }
        PreciseLayout "precise-layout" "Precise layout" "Line things up exactly" {
            Aligning "aligning" "Align and distribute" "Put objects in line or at equal distances";
            ExactPlace "exact-place" "Exact position and size" "Type numbers, and see measures while you drag";
            Snapping "snapping" "Snapping and guides" "Choose what objects snap to as you move them";
            Lasso "lasso" "Lasso and combined selections" "Select with a free line, and add to a selection or take from it";
            SelectFilter "select-filter" "What can be selected" "Pick only ink, only text or other kinds";
            SelectLook "select-look" "Look of the selection" "Handles, outline and color around what is selected";
        }
        Components "components" "Components" "Save something you made and use it again" {
            OwnComponents "own-components" "Component library" "Keep a selection and place copies on any board";
        }
        Links "links" "Links" "Jump somewhere with a click" {
            WebLinks "web-links" "Links to websites" "Open a web address from the board";
            PageLinks "page-links" "Links to pages" "Go to another page of this board";
        }
        Replace "replace" "Replace" "Swap one word for another" {
            ReplaceHere "replace-here" "On one canvas" "Replace words on the open page";
            ReplaceAll "replace-all" "On all canvases" "Replace words on every page at once";
        }
        CommandPalette "command-palette" "Command palette" "Type what you want to do instead of looking for it" {
            Palette "palette" "Search for commands" "One box that finds every tool, command and setting";
        }
    }
    "Pages and paper" {
        SpecialPaper "special-paper" "Special paper" "Paper for a subject, beyond blank, dots, lines and grid" {
            GraphPaper "graph-paper" "Graph and crosses" "For plots and careful drawing";
            AnglePaper "angle-paper" "Isometric and polar" "For drawing in 3D and around a center";
            ChemistryPaper "chemistry-paper" "Chemistry" "Hexagons and pentagons for molecules";
            WritingPaper "writing-paper" "Writing" "Notebook, Cornell, handwriting and calligraphy lines";
            MusicPaper "music-paper" "Music" "Staves for notes";
        }
        PageSetup "page-setup" "Page setup" "Pages with real sizes, such as A4" {
            PageSize "page-size" "Page size and orientation" "Give a page edges instead of endless space";
            Resolution "resolution" "Resolution and units" "Measure in millimeters or inches, and set how sharp pages are";
            PaperPresets "paper-presets" "Paper presets" "Ready papers, and your own under a name";
        }
        PageOrganizer "page-organizer" "Page organizer" "Keep boards with many pages in order" {
            Overview "overview" "Overview of all pages" "See every page at once and move them around";
            PageColors "page-colors" "Colors in the pages bar" "Mark pages to tell them apart";
            ClearPages "clear-pages" "Clearing canvases" "Empty a canvas, or delete those with nothing on them";
        }
        SplitView "split-view" "Split view" "Look at two places of a board at once" {
            SplitBeside "split-beside" "Side by side" "Two views next to each other";
            SplitBelow "split-below" "One above the other" "Two views on top of each other";
        }
    }
    "Subjects and work" {
        Math "math" "Math" "Write, solve and draw formulas" {
            TypedMath "typed-math" "Typed formulas" "Type LaTeX, with symbols to pick from";
            HandMath "hand-math" "Handwriting to formula" "Write by hand and get a clean formula";
            ReadMath "read-math" "Read from the board" "Mark handwriting or a picture and get its formula";
            SolveMath "solve-math" "Step-by-step solving" "See how a formula is solved, one step at a time";
            Graphs "graphs" "Function graphs" "Draw the curve of a function";
            MathLetters "math-letters" "Letters in a formula" "Give letters a value, a color or a meaning";
            MathCommands "math-commands" "Own commands" "Short names for LaTeX you type often";
        }
        Data "data" "Data" "Tables and charts you can edit on the board" {
            Tables "tables" "Tables" "Rows and columns to type in";
            BarCharts "bar-charts" "Column and bar charts" "Compare amounts";
            LineCharts "line-charts" "Line and area charts" "Show how something changes";
            PieCharts "pie-charts" "Pie and donut charts" "Show shares of a whole";
            PointCharts "point-charts" "Scatter and radar charts" "Show how values relate";
        }
        Maps "maps" "Maps" "Lay out ideas and how they belong together" {
            MindMaps "mind-maps" "Mind maps" "Branches that grow from one idea";
        }
        Code "code" "Code" "Code that is easy to read" {
            CodeBlocks "code-blocks" "Code blocks" "Colored code in many languages";
        }
        Markup "markup" "Markdown and diagrams" "Bring in text and diagrams written as code" {
            PasteMarkdown "paste-markdown" "Paste Markdown" "Pasted Markdown becomes headings, lists, tables and formulas";
            CopyMarkdown "copy-markdown" "Copy as Markdown" "Take text from the board to other apps";
            PasteMermaid "paste-mermaid" "Paste Mermaid diagrams" "A pasted diagram becomes shapes you can move";
        }
        Audio "audio" "Audio" "Sounds and voices on the board" {
            BoardSounds "board-sounds" "Sounds on the board" "Place recordings and music next to your notes";
            SpeechToText "speech-to-text" "Speech to text" "Write down what is said in a recording";
            TextToSpeech "text-to-speech" "Text to speech" "Have text read aloud";
        }
    }
    "Showing and sharing" {
        Presenting "presenting" "Presenting" "Show your board to an audience" {
            PresentMode "present-mode" "Presentation mode" "Your pages as full-screen slides";
            PresentNotes "present-notes" "Presenter notes" "Notes only you see, with a view of your own";
            LaserPointer "laser-pointer" "Laser pointer" "Point at things with light that fades";
            HideMarker "hide-marker" "Hide behind a marker" "Cover an answer until you click it";
        }
        Together "together" "Realtime collaboration" "Work on one board with other people" {
            HostJoin "host-join" "Host and join" "Share a board, or join someone else's";
            TogetherTimer "together-timer" "Timers" "A countdown everybody sees";
            TogetherVote "together-vote" "Votes" "Let people vote on what is on the board";
            TogetherFreeze "together-freeze" "Freezing" "Stop guests from changing the board for a while";
            TogetherLead "together-lead" "Leading and following" "Bring everyone to what you look at";
            TogetherPrivate "together-private" "Private mode" "Everybody sees only their own new notes at first";
            AuthorLabels "author-labels" "Author labels" "Show who made what";
        }
        OtherFormats "other-formats" "Other formats" "Export for other drawing apps" {
            ToExcalidraw "to-excalidraw" "Excalidraw" "Save a file that Excalidraw opens";
            ToTldraw "to-tldraw" "tldraw" "Save a file that tldraw opens";
            ToSvg "to-svg" "SVG" "Save pictures that stay sharp at any size";
        }
        Printing "printing" "Printing" "Put pages on paper" {
            PrintPages "print-pages" "Print" "Send the page to a printer";
            CropMarks "crop-marks" "Bleed and crop marks" "What a print shop asks for";
            PageNumbers "page-numbers" "Page numbers" "Number the pages of a PDF";
            Contents "contents" "Table of contents" "The names of the pages, in the reader's sidebar";
            ExportPresets "export-presets" "Export presets" "Keep export settings under a name";
        }
    }
    "Focus and time" {
        Focus "focus" "Focus" "Fewer things around your drawing" {
            FocusMode "focus-mode" "Focus mode" "Only the board, until you press Esc";
            HidingBars "hiding-bars" "Bars that hide or fade" "The bars get out of the way while you draw";
        }
        Pomodoro "pomodoro" "Pomodoro timer" "Work and rest in turn" {
            PomodoroTimer "pomodoro-timer" "Focus and break timer" "Counts down your work, then your break";
        }
        DateTime "date-time" "Date and time" "Put today's date on the board" {
            PasteDate "paste-date" "Paste date or time" "Write the date or the time with one command";
            DateStyle "date-style" "How they are written" "Choose the order of the date, and 12 or 24 hours";
        }
    }
    "Quality of life" {
        ToolPanel "tool-panel" "Tool settings panel" "Arrange a tool's settings your way" {
            FoldAll "fold-all" "Expand and collapse all" "Open or fold every section at once";
            KeepSections "keep-sections" "Remember open sections" "Sections stay as you left them";
            PanelHeight "panel-height" "Adjustable height" "Drag the panel higher or lower";
            SectionReset "section-reset" "Reset a section" "Put back one section's settings";
            PinSettings "pin-settings" "Pinned settings" "Keep favorite settings at the top";
            ScrollSize "scroll-size" "Scroll to change size" "Turn the wheel over a tool";
        }
        FeatureList "feature-list" "Feature list" "Get around the Features page faster" {
            KeepFilter "keep-filter" "Remember the filter" "The list stays as you left it";
            UndoAll "undo-all" "Undo turning all on or off" "Bring your switches back";
        }
        BoardHelpers "board-helpers" "Drawing helpers" "Small shortcuts while you draw" {
            Eyedropper "eyedropper" "Eyedropper" "Take a color from the board";
            RecentColors "recent-colors" "Recent colors" "The last colors under the swatches";
            PreviousTool "previous-tool" "Previous tool" "One key to go back and forth";
            ZoomSelection "zoom-selection" "Zoom to selection" "Fill the view with what is selected";
            Minimap "minimap" "Minimap" "The whole page in a corner";
            CopyPicture "copy-picture" "Copy selection as picture" "Paste a few objects into other apps";
            ViewBack "view-back" "Back to the view before" "Return after a jump or a zoom";
            SavedViews "saved-views" "Saved views" "Keep spots on the board and jump to them";
            LockZoom "lock-zoom" "Lock zoom" "No zooming by accident";
            EvenSpacing "even-spacing" "Equal spacing guides" "Snap objects evenly between others";
            Ruler "ruler" "Ruler" "Draw straight lines along its edges";
            OnTop "on-top" "Always on top" "Stay above other windows";
        }
    }
    "Make it yours" {
        BarLayout "bar-layout" "Toolbar and layout" "Choose what is where in the window" {
            ArrangeBar "arrange-bar" "Arrange the toolbar" "Move, hide and separate its tools";
            BarPlaces "bar-places" "Where the bars are" "Put each bar at another edge or corner";
            BarSizes "bar-sizes" "Size of the bars" "Smaller or larger bars, with or without names";
            BoardMessages "board-messages" "Messages on the board" "How long they stay, and when to offer the way back";
        }
        Pointers "pointers" "Pointers" "Change what the mouse pointer looks like" {
            ToolPointers "tool-pointers" "Pointer for each tool" "Pick a drawing for every tool";
            PointerSize "pointer-size" "Pointer size" "Make drawn pointers larger or smaller";
            BrushOutline "brush-outline" "Brush outline" "The ring that shows how wide you draw or erase";
        }
        WindowLook "window-look" "Window look" "Colors and pictures around your work" {
            BackColor "back-color" "Background color" "The color behind settings, Export and Import";
            BackPicture "back-picture" "Background picture" "Your own picture or video behind them";
            ColorfulPanels "colorful-panels" "Colorful panels" "A color of its own for every panel";
            TitleBar "title-bar" "Title bar" "When the window buttons show, and the light under the pointer";
        }
        Motions "motions" "Animations" "Tune how things move" {
            MotionSpeed "motion-speed" "Animation speed" "Make everything faster or slower";
            WindowEffects "window-effects" "Opening and closing effects" "How the window comes and goes";
            EachMotion "each-motion" "Each animation by itself" "Turn single animations on or off";
        }
        Sounds "sounds" "Sounds" "What you hear from Mugen itself" {
            OwnSounds "own-sounds" "Opening and closing sounds" "Pick the sounds Mugen starts and ends with";
            SoundVolume "sound-volume" "Sound volume" "How loud those sounds are";
        }
        Shortcuts "shortcuts" "Shortcuts" "Use the keys you prefer" {
            OwnKeys "own-keys" "Change keyboard shortcuts" "Give any command other keys";
        }
        Mouse "mouse" "Mouse and trackpad" "Fit moving and zooming to your hand" {
            WheelSpeeds "wheel-speeds" "Speed and direction" "How far a turn or a swipe goes, and which way";
            SmoothScroll "smooth-scroll" "Smooth scrolling" "Glide instead of jumping";
            ZoomSteps "zoom-steps" "Zoom steps" "How much a zoom button zooms, and how zoom to fit frames the page";
            PanWays "pan-ways" "Other ways to pan" "Move the board with Space or the right button";
        }
    }
}

use Part::*;

/// What a part cannot do without, and turns on with it.
pub fn needs(part: Part) -> &'static [Part] {
    match part {
        LayerBlending | LayerMerging => &[LayersPanel],
        SolveMath | MathLetters | MathCommands => &[TypedMath],
        // It is about the drawn pointers, and only the tools have those.
        PointerSize => &[ToolPointers],
        SpeechToText | TextToSpeech => &[BoardSounds],
        PresentNotes => &[PresentMode],
        TogetherTimer | TogetherVote | TogetherFreeze | TogetherLead | TogetherPrivate
        | AuthorLabels => &[HostJoin],
        DateStyle => &[PasteDate],
        _ => &[],
    }
}

/// The parts that are on in the same feature and cannot do without this one.
pub fn needed_by(part: Part) -> Vec<Part> {
    let all = Part::ALL.iter().copied();
    all.filter(|other| other.is_on() && needs(*other).contains(&part)).collect()
}

impl Part {
    pub fn is_on(self) -> bool {
        NOW.get().on[self as usize]
    }

    /// Whether every word of `search` is about it. Those of its feature help, but are not enough.
    pub fn found(self, search: &str) -> bool {
        let own = format!("{} {}", self.name(), self.about()).to_lowercase();
        let feature = self.feature().name().to_lowercase();
        let search = search.to_lowercase();
        let mut words = search.split_whitespace();
        words.clone().any(|word| own.contains(word))
            && words.all(|word| own.contains(word) || feature.contains(word))
    }
}

impl Feature {
    pub fn is_on(self) -> bool {
        self.count() > 0
    }

    /// How many of its parts come on with it.
    pub fn comes(self) -> usize {
        let last = NOW.get().last;
        self.parts().iter().filter(|part| last[**part as usize]).count()
    }

    pub fn found(self, search: &str) -> bool {
        let own = format!("{} {}", self.name(), self.about()).to_lowercase();
        let search = search.to_lowercase();
        search.split_whitespace().all(|word| own.contains(word))
    }

    pub fn icon(self) -> icons::Icon {
        match self {
            Self::BrushLab => icons::tool(Tool::Pencil),
            Self::EraserModes => icons::tool(Tool::Eraser),
            Self::MoreShapes => icons::tool(Tool::Shapes),
            // From Lucide: sparkle, hexagon and file-down.
            Self::Effects => &[
                "M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3z",
            ],
            Self::TextLayout => icons::tool(Tool::Text),
            Self::PictureEditing => icons::PICTURE,
            Self::CopyFormatting => icons::action(Action::CopyLook),
            Self::MyPresets => icons::STAR,
            Self::Layers => crate::interface::panel_controls::LAYERS,
            Self::PreciseLayout => icons::action(Action::Left),
            Self::Components => &crate::tools::components::ICON,
            Self::Links => icons::LINK,
            Self::Replace => &cog_menu::entries::REPLACE,
            Self::CommandPalette => &cog_menu::entries::COMMAND,
            Self::SpecialPaper => &[
                "M21 16V8a2 2 0 0 0-1-1.7l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.7l7 4a2 2 0 0 0 2 0l7-4a2 2 0 0 0 1-1.7z",
            ],
            Self::PageSetup => icons::PAGE,
            Self::PageOrganizer => &cog_menu::entries::ALL,
            Self::SplitView => &cog_menu::entries::BESIDE_VIEWS,
            Self::Math => icons::tool(Tool::Math),
            Self::Data => icons::tool(Tool::Data),
            Self::Maps => &crate::tools::mind_map::ICON,
            Self::Code => &crate::tools::clipboard::CODE,
            Self::Markup => &[
                "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6",
                "M12 11.5v6M9 14.5l3 3 3-3",
            ],
            Self::Audio => icons::tool(Tool::Audio),
            Self::Presenting => &crate::pages::present::ICON,
            Self::Together => &cog_menu::entries::PEOPLE,
            Self::OtherFormats => &cog_menu::entries::EXPORT,
            Self::Printing => &cog_menu::entries::PRINT,
            Self::Focus => &cog_menu::entries::FOCUS,
            Self::Pomodoro => crate::together::status_chips::TIMER,
            Self::DateTime => &cog_menu::entries::CALENDAR,
            Self::ToolPanel => &["M4 7h10M18 7h2M4 17h4M12 17h8", "M16 5v4M10 15v4"],
            Self::FeatureList => crate::interface::panel_controls::UNFOLD_ALL,
            Self::BoardHelpers => icons::STAR,
            Self::BarLayout => tab_icon(Tab::Toolbar),
            Self::Pointers => tab_icon(Tab::Cursor),
            Self::WindowLook => tab_icon(Tab::Theme),
            Self::Motions => tab_icon(Tab::Animations),
            Self::Sounds => tab_icon(Tab::Audio),
            Self::Shortcuts => tab_icon(Tab::Shortcuts),
            Self::Mouse => &["M12 2a6 6 0 0 1 6 6v8a6 6 0 0 1-12 0V8a6 6 0 0 1 6-6zM12 6v4"],
        }
    }

    /// How many of its parts are on.
    pub fn count(self) -> usize {
        self.parts().iter().filter(|part| part.is_on()).count()
    }
}

#[cfg(test)]
mod tests;
