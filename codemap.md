# Mugen code map

Read this first. It says which file to open for a change. Paths in the sections are relative to `src/`.

## What Mugen is

Mugen is a whiteboard for the desktop, written in Rust on the Rune UI library. A board has pages; a page has paper and layers of objects: ink, shapes, text, pictures, tables, charts, formulas, graphs and sounds. Boards are saved as `.mugen` files, traded with other formats, and can be shared live.

How an edit travels:

1. **Input.** `main.rs` hands keys to `commands/shortcuts.rs`. Pointer input arrives in `canvas/window_view.rs`, which composes the window.
2. **Tool.** `tools::drag` in `tools.rs` passes a press or drag on the board to the picked tool in `tools/`. While it lasts, the unfinished gesture is `Canvas::work`, and changes are only tried (`try_objects`).
3. **Canvas.** When the gesture ends, the tool commits (`commit_objects` in `canvas/page_content.rs`), and `canvas/history.rs` records an `Edit` for undo.
4. **Drawing.** The next frame runs `canvas/frame_loop.rs`, then `canvas/window_view.rs`. `canvas/board_drawing.rs` draws the objects, each painted by its file in `object/`, over the paper of `pages/paper_shader.rs`.
5. **Saving.** `file.rs` sees the unsaved change and saves or autosaves through `file/mugen_format.rs`. `file/recovery.rs` keeps a copy in the meantime.
6. **Sharing.** In a session, `canvas/shared_edits.rs` turns the edit into operations on `together/shared_document.rs`. `together/room.rs` orders them, and `together/net.rs` with `together/wire.rs` carries them.

Export and import go beside this path: `export/` and `file/import/` are the windows, and `formats/` translates.

## Folders

```
build.rs          Windows icon and version; bundles languages/*.json
languages/        the words of the interface, one JSON file per language
assets/           built into the program: icon/, sounds/, tables/ (countries, flags, words of the formula model),
                  the licenses and the Windows manifest
AGENTS.md         how agents work here: commands, conventions, limits
design.md         how windows and controls look
docs/             FEATURES.md, the list of everything Mugen can do, and images/, the pictures of README.md
installer/        the Windows installer, built by the release workflow in .github/workflows/
scripts/          commands for checking and cleaning up, see "Scripts"
src/
  main.rs         starts the app
  canvas/         the open board: its state, history, camera, frame loop, drawing the window
  tools/          what the pointer does on the board, tool settings, bars and menus of a selection
  object/         the kinds of things on a page: data, geometry, painting
  pages/          pages bar, overview, paper, page settings, layers, find, presenting
  toolbar/        the toolbar and the panel with the settings of a tool
  commands/       shortcuts, key bindings, cogwheel menu, command palette
  app_settings/   the settings window, its table of settings, its preview
  file/           opening, saving, recovery, import picker
  export/         export window, preview, writing files, printing
  formats/        reading and writing Excalidraw, tldraw, PDF, PowerPoint, SVG, Markdown, Mermaid
  together/       live sharing: session, network, rules, cursors
  math/           solving formulas step by step, recognizing handwritten ones
  audio/          decoding and playing sounds, speech to text and back
  app/            window, opening and closing effects, features that can be hidden, timers, downloads
  interface/      shared: colors, motion, words, icons, menus, controls, dialogs, pointers
```

`x.rs` beside `x/` is the root of that folder; there is no `mod.rs`. Tests are in a `tests` module at the end of a file, or in `tests.rs` in its folder.

## To change this, start here

| To | Start in | Then |
| --- | --- | --- |
| Add a tool | `tools.rs` (`Tool`, last in `ALL`; `fields`, `drag`, `Work`) | a file in `tools/`; `tools/tool_options.rs`, `tools/setting_tables.rs`, `tools/presets.rs`; `interface/icons.rs`; `toolbar/dock.rs`, `toolbar.rs`, `toolbar/panel/sample_drawing.rs`; `commands/key_bindings.rs` and `commands/shortcuts.rs`; `canvas/cursors.rs`; `app/features/owners.rs` |
| Change how a tool behaves | its file in `tools/` | `tools/select/` for selections, `tools/math/` for formulas |
| Add a setting to a tool | `tools/setting_tables.rs` | `tools/tool_options.rs` for the value, `app/features/owners.rs` (`setting`), `tools/setting_notes.rs` for what it does if it belongs to a part. Panel, search, reset and storage follow from the table |
| Add an app setting | `app_settings.rs` (`settings!`) | `app_settings/preview/demo_scripts.rs` for its clip if there is something to see of it, `app/features/owners.rs`, `languages/*.json`. Window, search and storage follow from the table |
| Add a page or paper setting | `pages/page_settings/sections.rs` | `pages/paper.rs`, `file/mugen_format.rs`, `together/wire.rs` |
| Add a paper pattern | `pages/paper.rs` (`Model`) | `pages/paper_shader.rs` and `.wgsl` for the screen, `formats/scene/paper_patterns.rs` for export, `pages/paper_presets.rs`, `app/features/owners.rs` |
| Add an export format | `export/choices.rs` (`Format`) | the writer in `formats/`; `export/write_files.rs`, `export/option_cards.rs`, `export/window.rs`; `interface/format_logos.rs`; `app/features/owners.rs` |
| Add an import format | `formats.rs` (`Kind`) | the reader in `formats/`; `export/choices.rs`, whose `Format` the picker sorts files by; `file/import/folder_scan.rs`; `interface/format_logos.rs` |
| Change what is in a `.mugen` file | `file/mugen_format.rs` | `together/wire.rs`, which sends the same things; tests in `file/tests.rs` |
| Add a kind of object | `object.rs` (`Body`) | a file in `object/`; `file/mugen_format.rs`; `together/wire.rs`; `formats/scene/draw_objects.rs`; `canvas/board_drawing.rs`; `tools/tool_options.rs`. The compiler lists the other `match`es |
| Add a shape | `object/shape/catalog.rs` | |
| Change a shortcut, or add a command | `commands/key_bindings.rs` (`commands!`) | `commands/shortcuts.rs` does it; `app/features/owners.rs` |
| Add an entry to the cogwheel menu | `commands/cog_menu/entries.rs` | `app/features/places.rs`. The palette lists it by itself |
| Add an action on a selection | `tools/select/arrange.rs` (`Action`) | `interface/icons.rs`, `app/features/owners.rs` |
| Change a color | `interface/theme.rs` | `interface/theme/area.rs` for the settings window |
| Change a timing or an animation | `interface/motion.rs` | `canvas/page_morph.rs` between pages, `app/window_effects/` for opening and closing |
| Add an icon | `interface/icons.rs` | |
| Add or change a translated string | `languages/en.json`, used as `tr!("key")` | the same key in every other file of `languages/`. A test compares them |
| Add a language | `interface/languages.rs`, with a number that was never used | `languages/<tag>.json` |
| Change how windows and dialogs look | `design.md` | `interface/dialog_parts.rs`, `interface/dialog_controls.rs`, `interface/dialog_frame.rs` |
| Make something hideable, or add a feature | `app/features.rs` (`features!`) | `app/features/owners.rs` for tools, commands and settings, `app/features/places.rs` for buttons and menu entries, `app_settings/preview/demo_scripts/feature_scripts.rs` for the clip every part has |
| Change undo | `canvas/history.rs` | `canvas/shared_edits.rs` on shared boards |
| Change saving, autosave or asking before closing | `file.rs` | `file/prompts.rs`, `file/recovery.rs`, `file/previous_versions.rs` |
| Change what guests may do | `together/rules.rs`, `together/room.rs` | `together/host_controls.rs` for the buttons, `tools.rs` and `canvas.rs` for what is blocked here |
| Change zooming or panning | `canvas/camera.rs` | |
| Do something every frame or after a delay | `canvas/frame_loop.rs` | |
| Change a drawn pointer | `interface/pointers/art.rs` | `app_settings/pointer_gallery.rs` |

## Scripts

Run them from the main folder. They need Python 3.9 or newer and nothing else. Each explains itself at its top.

| Command | What it does |
| --- | --- |
| `python scripts/check.py` | Run after every change: compiles the app and its tests, and checks this file. `--test` runs the tests too, `--test find::` only some |
| `python scripts/codemap.py --fix` | Adds new files to this file with their `//!` header and drops those that are gone. Then read what it added |
| `python scripts/clean.py` | Frees the space of old builds and keeps the newest. `--all` removes all builds, `--dry-run` only tells. Use it instead of `cargo clean`, which also deletes what else is in `target/` |

## Files

- `../build.rs`: Bundles the languages and embeds the Windows icon, manifest, product name and version in the executable.
- `main.rs`: Starts Rune with the saved window placement, registers input and window callbacks, warms shaders and arranges shutdown. Declares the feature folders.

### canvas/: The open board

The one piece of state everything else works on, and what is done with it. Start here to follow an edit.

- `canvas.rs`: The state: `Canvas` (pages, camera, tool, selection, history, dialogs) and `Page`, how they are made, and small questions about them. What happens to that state is in the files below.
- `canvas/board_drawing.rs`: Draws the objects of the page layer by layer and what the tools show over them.
- `canvas/camera.rs`: Converts between window and world; zooms, pans, frames and glides.
- `canvas/crowd_test.rs`: Times board operations on ten thousand objects in an opt-in performance test.
- `canvas/cursors.rs`: Picks the pointer over the page and beside it and draws the outlines of the eraser and the nib.
- `canvas/frame_loop.rs`: `poll`, run at the start of every frame: gives everything with pending work its step. A new thing that must act over time is called from here.
- `canvas/helpers.rs`: Small aids for looking and drawing: locking the zoom, going back to the view before, saved views, the ruler and keeping the window on top.
- `canvas/history.rs`: `Edit`, everything that can be undone, and `record`, `undo`, `redo` and `flip`.
- `canvas/minimap.rs`: A small picture of the whole page in a corner. A click or a drag on it goes there.
- `canvas/notices.rs`: The one message at a time: what was deleted with its Undo, something said, or something offered.
- `canvas/page_content.rs`: Reads, tries out and commits changes to the objects and layers of the open page: `try_objects`, `commit_objects`, `commit_pages`.
- `canvas/page_list.rs`: Adds, shows, renames, tints, reorders, clears and deletes pages.
- `canvas/page_morph.rs`: Pairs strokes across pages and interpolates their position, rotation, size and shape, splitting or merging when counts differ.
- `canvas/page_paper.rs`: Tries, sets and shares a page's paper settings and fits the page to its ink.
- `canvas/shared_edits.rs`: Converts between canvas pages and the shared document and tracks what local edits did so undo can survive intervening remote changes.
- `canvas/split_view.rs`: Two views of the board in one window. The view in use is the open page with its camera; the other is only drawn and trades places with it once it is used.
- `canvas/tests.rs`: Drives the whole window: undo, pages, camera, ink, tools, pasting and typing.
- `canvas/window_view.rs`: `view`: composes the window from the board, the bars and panels around it and the dialogs over it, and hands pointer input and dropped files on.

### tools/: Drawing and editing tools

What a press or drag on the board does, what each tool can be set to, and the small bars and menus of what is selected.

- `tools.rs`: `Tool`, the list of tools with names, commands and keys. Starts gestures (`drag`), says which setting table a tool has (`fields`) and applies a changed setting to the selection.
- `tools/audio.rs`: Opens audio files, handles play and the waveform on the board and applies the defaults for new sounds.
- `tools/clipboard.rs`: Transfers board objects internally and exchanges pictures, page snapshots and text with other apps.
- `tools/code.rs`: Code is a text with a language: its colours, and its keys, language list and copy button.
- `tools/components.rs`: The user's components, each a small `.mugen` file in Mugen's data folder. Keeps, reads, renames and deletes them, and puts copies on a page.
- `tools/components/panel.rs`: The panel that shows them, with search, names and dragging onto the page.
- `tools/components/tests.rs`: Checks that joins, links and pages survive the way into a file and back.
- `tools/convert_speech.rs`: Queues conversions and model downloads, offers the menu of sounds and text and places results beside what they were made from.
- `tools/copy_style.rs`: Copies the look of an object to others and maps what different kinds have in common.
- `tools/data.rs`: Places tables and charts, edits their cells and adds, moves and removes rows and columns.
- `tools/data/cell_controls.rs`: The bar of the open cells, the sheet with a chart's numbers and the buttons that add rows and columns.
- `tools/eraser.rs`: Tracks the eraser footprint and commits or cancels partial cuts, whole-object removal and area erasure.
- `tools/eyedropper.rs`: Taking a colour from an object on the board, and the colours that were used last.
- `tools/field.rs`: Describes each setting once for the controls, search, reset, presets and saved preferences.
- `tools/hide_objects.rs`: Hiding objects behind a marker and showing them again. `Stack::shown` puts markers in for everything that is not the board itself.
- `tools/image.rs`: Loads pictures and sounds from files, drops or pastes and handles crop grips and previews on the board.
- `tools/image/picture_menu.rs`: Opens the context menu and live property controls for a picture already on the page.
- `tools/kept_settings.rs`: `Kit`: the tools' settings, the user's presets, favorites and recent choices, as kept between runs.
- `tools/laser.rs`: The laser pointer: dot, ring or spotlight, and its fading ink and shapes, all in flat colour, here and from the others. Never part of the board. Settings are `Tools.laser`.
- `tools/link.rs`: Offers the box for adding a link and the bar and badge of linked objects, and opens links.
- `tools/math.rs`: Coordinates formula input modes, model setup, recognition results, corrections and placement on the board.
- `tools/math/formula_menu.rs`: Provides the formula context menu for changing variables, appearance and other object properties.
- `tools/math/handwriting.rs`: Groups handwritten strokes and requests recognition once the pen pauses.
- `tools/math/latex_editor.rs`: Manages the LaTeX entry box, live preview, template insertion and reopening an existing formula.
- `tools/math/place_graph.rs`: Places a graph with a formula to start from, or beside a formula that is there.
- `tools/math/read_area.rs`: Tracks a dragged region and submits its contents for formula recognition.
- `tools/math/solution_animation.rs`: Matches glyphs between solution lines and animates them around a stable anchor.
- `tools/math/solution_player.rs`: Previews a solution step by step on the original formula and waits for a choice before changing the board.
- `tools/math/symbols.rs`: Supplies insertable signs, letters and LaTeX templates with blanks to fill.
- `tools/math/tests.rs`: Checks recognition decisions, preservation of existing content, undo and reopening typed formulas.
- `tools/mind_map.rs`: Mind maps made of marked shapes and bound curves: their keys, growing new nodes, folding and hanging a branch elsewhere.
- `tools/mind_map/layout.rs`: `Forest`, how the nodes hang together, and `tidy`, which puts them in order with every change to a page.
- `tools/mind_map/node_controls.rs`: The bar of the picked node and the `+` and fold buttons on the nodes.
- `tools/mind_map/tests.rs`: Checks layout, growing, folding, moving, copying and maps that go in a ring.
- `tools/pencil.rs`: Turns pen drags into live ink, smooths input and recognizes straight lines and cleaner shapes.
- `tools/presets.rs`: The presets Mugen comes with for each tool, and which settings a preset leaves alone.
- `tools/select.rs`: Picking, the drag of a selection from press to release, selecting all, and copy and paste of the selection.
- `tools/select/arrange.rs`: `Action`, what can be done with a selection: align, spread, stack, group, duplicate and so on.
- `tools/select/handles.rs`: The handles, the pointer over them, the outline and the size readout.
- `tools/select/tests.rs`: Checks picking, moving, scaling, snapping, aligning and stacking.
- `tools/select/transform.rs`: The geometry of that: stretching, mirroring, turning and snapping to neighbors.
- `tools/setting_notes.rs`: What each setting of a tool does, in a sentence. The page of a feature tells it for the settings that come with a part. The words are looked up in `languages/`.
- `tools/setting_tables.rs`: The table of settings of each tool: id, name, section, search words and control. Ids are stored, so they never change.
- `tools/shapes.rs`: Previews and commits shapes placed by clicking, dragging, setting endpoints or adding successive points.
- `tools/tests.rs`: Checks the tables, presets, storage and how settings reach objects.
- `tools/text.rs`: Places text boxes and manages in-place typing in boxes and shapes.
- `tools/tool_options.rs`: `Tools`: the present settings of every tool, how they start, and reading them from and writing them to an object.
- `tools/word_format_bar.rs`: Offers a floating formatting bar for just the selected words in a text editor.

### object/: What is on a page

The kinds of objects: their data, geometry, hit testing and painting. An edit replaces an object, so undo can keep the old one. Gestures are in `tools/`.

- `object.rs`: `Object` and `Body`, the kinds of things on a page: identity, hit testing, erasure and painting across them.
- `object/audio.rs`: Stores a sound with its name, waveform and playback settings and draws it.
- `object/blend.rs`: Blend modes and the passes that draw them.
- `object/blend.wgsl`: Implements blend passes that need special handling for partially transparent layers.
- `object/data.rs`: The cell grid that tables and charts share: its look, sizing, sorting and painting of marks.
- `object/data/cells.rs`: Parses typed numbers and quoted tabular clipboard data and writes cells back as delimited text.
- `object/data/chart.rs`: Interprets headings and numeric cells and draws chart series, axes, ticks and legends.
- `object/data/table.rs`: Table geometry and painting: rows, columns, borders and their dragging.
- `object/data/tests.rs`: Checks cells, sizes, sorting and painting.
- `object/frame.rs`: `Frame`, where an object lies, with boxes and the `View` it is drawn through.
- `object/graph.rs`: Graphs of formulas: keeps the LaTeX and the look and draws them on number lines.
- `object/graph/plot.rs`: Works out on a thread which range a formula shows and the points of its curves and regions.
- `object/image.rs`: Stores pictures and their visible crop and handles on-board display, sampling and adjustments.
- `object/image.wgsl`: Applies brightness, contrast, saturation, warmth and inversion to image pixels.
- `object/image/art.rs`: Keeps a base image of single-page PDF artwork and renders closer views of visible regions as the user zooms.
- `object/ink.rs`: Builds smooth variable-width strokes from pointer samples and keeps their positions and radii fixed in board coordinates.
- `object/ink/brush.rs`: Turns stroke samples into ribbons or stamped dabs and accounts for nib shape, taper, dashes and texture when painting or testing contact.
- `object/ink/grain.wgsl`: Varies ink opacity with board-aligned noise to simulate a textured surface.
- `object/link.rs`: Holds the address or page that words or an object lead to and refuses addresses that must not be opened.
- `object/math.rs`: Stores LaTeX and appearance, fits formulas to their frames and draws them at the requested scale.
- `object/math/letters.rs`: Finds and highlights variables and rewrites their occurrences for renaming or substitution.
- `object/math/set.rs`: Uses RaTeX layout and font outlines to typeset formulas, cache results and explain invalid input.
- `object/math/tags.rs`: Encodes source positions as temporary colors during typesetting so displayed glyphs can be traced back to LaTeX.
- `object/outline.rs`: Represents contours as lines and curves, rounds corners and flattens them into points for geometry operations.
- `object/shape.rs`: Builds and paints framed shapes, including fills, patterns, outlines, arrowheads and text, and tests where they can be picked.
- `object/shape/catalog.rs`: Defines stable saved shape IDs, searchable names, adjustable parameters and the geometry of each shape.
- `object/shape/label.rs`: The words on a line, where they lie along it and the gap it leaves.
- `object/shape/route.rs`: Snaps connectors to objects, routes elbows around obstacles and updates attachments as objects move or are copied.
- `object/tests.rs`: Checks frames, hits, cuts, blending and what each kind of object paints.
- `object/text.rs`: Measures, wraps and paints styled text for standalone boxes and labels inside shapes.
- `object/text/code.rs`: Code is a text with a language: its colours, and its keys, language list and copy button.
- `object/text/parts.rs`: Tracks formatting on ranges of text and adjusts those ranges as words are typed or restyled.

### pages/: Pages, paper and layers

Everything about pages other than what is drawn on them.

- `pages.rs`: Declares the files of the folder, nothing else.
- `pages/find.rs`: Searches text on one or all pages, moves the highlight to the current match and replaces one or all of them.
- `pages/layers.rs`: Keeps each layer’s objects together in drawing order and manages active, hidden and locked layers, reordering and merging.
- `pages/layers/panel.rs`: The layers panel itself: its state, opening it and putting its parts together.
- `pages/layers/panel/highlight.rs`: Lights up on the board what the pointer is on in the panel.
- `pages/layers/panel/menu.rs`: The menu of a layer with blending and merging.
- `pages/layers/panel/placement.rs`: Where the panel lies: its corner, dragging, nudging and folding.
- `pages/layers/panel/row_input.rs`: Presses, keys and drags on the rows.
- `pages/layers/panel/rows.rs`: Draws the row of each layer and of the objects on an unfolded one.
- `pages/layers/panel/tests.rs`: Checks placement, menus, renaming, reordering and picking.
- `pages/layers/tests.rs`: Checks layer history, edit restrictions, object order, merging and appearance after saving or exporting.
- `pages/overview.rs`: Shows a grid of page previews for switching pages by sight or keyboard.
- `pages/page_settings.rs`: The panel beside the pages bar: its state, opening and closing, and live edits to the paper.
- `pages/page_settings/color_picker.rs`: Which color of the page is being changed, its swatches, and turning a live drag into one undoable change. The wheel is `interface/color_wheel.rs`.
- `pages/page_settings/menus.rs`: Builds paper size, resolution and preset menus with previews and inline preset naming.
- `pages/page_settings/sections.rs`: The cards of the panel: size, pattern, colors, presets.
- `pages/page_settings/size_fields.rs`: The fields for lengths: what is typed in them, units and limits.
- `pages/page_settings/tests.rs`: Checks editing sizes, patterns, colors and presets.
- `pages/page_thumbnail.rs`: The small picture of a page or of some objects, for the pages bar and the layers panel.
- `pages/page_tint.rs`: The colors a page can have in the pages bar.
- `pages/pages_bar.rs`: Draws the strip of pages and handles renaming, reordering, deleting and the menu of a page.
- `pages/pages_bar/tests.rs`: Checks the strip: opening, dragging, renaming, menus and keys.
- `pages/paper.rs`: Defines paper sizes, units, resolution, colors and printed patterns and converts measurements for the board.
- `pages/paper_presets.rs`: Supplies built-in paper presets and persists user presets and preferred units between sessions.
- `pages/paper_shader.rs`: Prepares GPU parameters for the paper and times the wave that changes patterns between pages.
- `pages/paper_shader.wgsl`: Shades the desk, page border and paper markings and blends the outgoing and incoming designs.
- `pages/present.rs`: Presenting: the slides, their keys and clicks, the second window with the notes, the next slide and the time, and the card the notes are written on. Also what a page keeps for it.

### toolbar/: The toolbar

The bar with the tools, and the panel with the settings of the picked one.

- `toolbar.rs`: Composes the bar along its window edge: tools, actions and zoom.
- `toolbar/controls.rs`: Draws the control for each kind of setting in the tool tables: numbers, switches, colors, choices.
- `toolbar/dock.rs`: Stores item order, fits the bar to available space and tracks rearrangement, open menus and the one unfolded section of the settings.
- `toolbar/fonts.rs`: Shows the selected font in its own face and lets users search and preview alternatives.
- `toolbar/messages.rs`: The messages beside the bar: what was deleted or said, files on their way in, and Back to content.
- `toolbar/panel.rs`: The panel the bar grows into: all settings of the picked tool in sections, of which one is unfolded at a time.
- `toolbar/panel/math_modes.rs`: The switch between what the Math tool does, and downloading the reader of handwriting.
- `toolbar/panel/preset_list.rs`: The presets of the tool and keeping a new one.
- `toolbar/panel/sample_drawing.rs`: The sample at the top: what the tool draws with its present settings.
- `toolbar/panel/section_icons.rs`: The icon that each section of a tool's settings goes by, after Lucide's.
- `toolbar/picker.rs`: Displays searchable shape categories and handles favorites and selection.
- `toolbar/props.rs`: Draws pens, erasers and shape cards that reflect the current preset, selection and bar orientation.
- `toolbar/tests.rs`: Checks buttons, order, edges, messages and narrow windows.

### commands/: Running commands

The three ways to run a command, and which keys do what.

- `commands.rs`: Declares the files of the folder, nothing else.
- `commands/cog_menu.rs`: Opens the nested cogwheel menu, follows the pointer and keys through it and draws it.
- `commands/cog_menu/entries.rs`: The entries of that menu: name, icon, command, what each does and when it is idle.
- `commands/cog_menu/tests.rs`: Checks the entries, following the pointer, and keys.
- `commands/command_palette.rs`: Handles command search input, highlighted results, keyboard navigation and execution.
- `commands/command_palette/entries.rs`: Collects available actions from shortcuts, menus, selection, pages and preferences and connects results to their handlers.
- `commands/command_palette/rank.rs`: Scores names by whole words, prefixes and likely typing mistakes.
- `commands/command_palette/tests.rs`: Checks search results, contextual actions, keyboard focus, scrolling and settings shortcuts.
- `commands/key_bindings.rs`: Defines default key bindings, matches commands and detects reserved or conflicting shortcuts during reassignment.
- `commands/shortcuts.rs`: Gives open dialogs and editors first claim on keys, then runs board commands and handles temporary tools such as holding Space to pan.

### app_settings/: The settings window

The app-wide preferences and their window. The clips of settings and of the parts of features, and the board the bars are arranged on, are a second canvas that never touches the open board.

- `app_settings.rs`: `settings!`, the table of every app setting (area, group, name, range, usual value), and reading, changing, resetting and storing them.
- `app_settings/area_face.rs`: Chooses the title, icon and colors for an area, search results or changed settings.
- `app_settings/arrange_layout.rs`: Lets users reposition bars, layers, window buttons and toolbar items directly on the preview by dragging or using arrow keys.
- `app_settings/categories.rs`: Gives categories their icons and descriptions and controls how groups expand.
- `app_settings/color.rs`: Shows a color sample and code and opens a picker with a sample panel to change the preference.
- `app_settings/features_page.rs`: Draws the Features list and the page of each feature, each with its search, and the cards of the parts: unfolded, one shows its clip and the settings it brings.
- `app_settings/nav.rs`: Builds the search field and navigation for areas, categories and changed preferences.
- `app_settings/pointer_gallery.rs`: Organizes pointer designs by role and finish and previews each under the cursor.
- `app_settings/preview.rs`: Runs the isolated canvas and coordinates scripted gestures and window effects, for clips and for arranging the bars.
- `app_settings/preview/compositor.rs`: Renders the second canvas into a texture and composites it and window effects into its place among the settings.
- `app_settings/preview/compositor.wgsl`: Places and clips the preview texture, preserving exact pixels at native size and smoothing scaled images.
- `app_settings/preview/demo_scripts.rs`: Which settings have a clip, and the pointer movements, clicks, drags, keys and zooms clips are made of.
- `app_settings/preview/demo_scripts/feature_scripts.rs`: The scripted scene of every part of the features. A part without one does not compile.
- `app_settings/preview/demo_scripts/scene_objects.rs`: Builds the shapes, words, charts and pencil lines those scenes are played with.
- `app_settings/preview/sample_board.rs`: Draws and frames the shed and boat pages used in demonstrations.
- `app_settings/rows.rs`: Lays out collapsible groups and connects individual settings to their editors, reset actions and clips.
- `app_settings/setting_list.rs`: Combines the table with toolbar options, sounds and shortcuts into the one searchable list, with change and reset.
- `app_settings/tests.rs`: Checks clips, search, editing, shortcut recording and saved appearance choices.
- `app_settings/toolbar_editor.rs`: Lets users reorder toolbar items and choose which ones appear.
- `app_settings/window.rs`: Coordinates the settings dialog, navigation, the setting at hand, its clip, keyboard input and shortcut recording.

### file/: Boards on disk, and the import picker

Opening, saving, recovery and picking files. What other formats hold is translated in `formats/`.

- `file.rs`: Coordinates opening, saving, autosave and adding imported pages. Tracks unsaved edits and asks before discarding them or quitting.
- `file/import.rs`: Tracks navigation, filtering, selection and keyboard input and hands off the chosen file for opening.
- `file/import/file_thumbnails.rs`: Paints file and folder thumbnails from actual page samples and shows broken files distinctly.
- `file/import/folder_scan.rs`: Discovers drives, lists folders and reads file types and preview pages on workers.
- `file/import/tests.rs`: Checks browsing, previewing, failed reads, keyboard access and loading that outlasts the picker.
- `file/import/window.rs`: Lays out locations, breadcrumbs, file tiles, page previews, details and action buttons.
- `file/mugen_format.rs`: Encodes and validates versioned .mugen boards with a checksum, JSON metadata and binary ink, pictures and sounds. Stages writes beside the destination before replacing it.
- `file/previous_versions.rs`: Keeps previous versions when saving over a board and prunes them according to retention settings.
- `file/progress.rs`: Carries file reading status through nested readers on the worker thread so the window can report progress.
- `file/prompts.rs`: Draws confirmation prompts, page previews and the waiting screen while opening a board.
- `file/recovery.rs`: Writes unsaved changes to a recovery copy per running instance and uses locks to identify abandoned copies to offer on startup.
- `file/tests.rs`: Checks round trips, invalid input, unsaved work prompts, background operations, backups and recovery.

### export/: Export and printing

The export window, its preview and the writing of files. The formats themselves are written in `formats/`.

- `export.rs`: Coordinates dialog state, page ranges, preset naming, destination selection and the running export job.
- `export/choices.rs`: Defines which options apply to each format and saves, restores and validates presets and recent choices.
- `export/menus.rs`: Draws sheet size and preset lists and exposes actions on saved presets.
- `export/option_cards.rs`: Builds collapsible option cards and input controls for the selected format.
- `export/output_sheets.rs`: Places board pages on output sheets and passes foreign formats through conversion so the preview reflects conversion losses.
- `export/preview_images.rs`: Renders preview images on a worker that switches to the latest choices when settings change.
- `export/preview_pane.rs`: Shows one zoomable sheet or a grid of selectable pages and handles preview navigation.
- `export/print.rs`: Renders a page offscreen at print resolution and sends the image to the system print dialog.
- `export/tests.rs`: Checks page selection, presets, keyboard navigation, window sizing and exporting without replacing the original board.
- `export/window.rs`: Arranges the options, page controls, output summary and action buttons in the export window.
- `export/write_files.rs`: Names and writes output files in the background and reports completion or failure.

### formats/: Other file formats

Turns the bytes of other formats into pages and objects and back, without a window. `scene` is a common set of drawing instructions for PDF, SVG and pixels.

- `formats.rs`: Dispatches preview, read and write requests by `Kind` for Excalidraw, tldraw, PDF, PowerPoint, Markdown and Mermaid and defines shared limits and conversion reports.
- `formats/color.rs`: Reads CSS color names and numeric forms and converts color and opacity for other formats.
- `formats/excalidraw.rs`: Reads an Excalidraw canvas into board objects, resolving labels, attachments and embedded images and reporting unsupported elements.
- `formats/excalidraw/tests.rs`: Checks imported geometry, bindings, old files and edits made outside Mugen.
- `formats/excalidraw/write.rs`: Converts pages to Excalidraw elements and links shapes to labels and arrows.
- `formats/json_values.rs`: Takes checked values out of JSON that may hold anything, and the keys and `data:` addresses both JSON formats use.
- `formats/markdown.rs`: Tells Markdown from plain words, turns it into texts, tables and code on the board and writes objects as Markdown.
- `formats/mermaid.rs`: Tells Mermaid diagrams apart and turns them into joined shapes, tables and lines. What it cannot read stays code.
- `formats/mermaid/class.rs`: Class diagrams, each class a table.
- `formats/mermaid/flow.rs`: Flowcharts.
- `formats/mermaid/layout.rs`: Places nodes in ranks so that few edges cross.
- `formats/mermaid/mindmap.rs`: Mind maps, handed over to Mugen's own in `tools/mind_map.rs`.
- `formats/mermaid/scan.rs`: Reads a line piece by piece and cleans the words in it.
- `formats/mermaid/sequence.rs`: Sequence diagrams, which lay themselves out.
- `formats/mermaid/state.rs`: State diagrams, where a state with others in it is a group.
- `formats/mermaid/tests.rs`: Checks what becomes of each kind of diagram.
- `formats/object_builders.rs`: Builds pictures, text, labels, groups, curves and ink that the board can use from what a file says.
- `formats/pdf.rs`: Defines PDF pages, output settings, progress and cancellation and wraps standalone vector artwork in a single-page file.
- `formats/pdf/font.rs`: Builds a compact TrueType font from the glyph outlines and metrics needed by the output.
- `formats/pdf/pixels.rs`: Prepares image bytes, opacity masks and soft effects for PDF and SVG, downsamples where needed and strips camera metadata from reusable JPEGs.
- `formats/pdf/read.rs`: Walks the page tree for previews or full imports and recognizes Mugen’s own embedded page data.
- `formats/pdf/read/arrange.rs`: Groups marks into editable paragraphs, shapes, ink and pictures and preserves the rest as artwork.
- `formats/pdf/read/cff.rs`: Extracts glyph naming information from compact fonts that the renderer can draw but cannot identify by name.
- `formats/pdf/read/cmap.rs`: Decodes character maps that associate PDF text codes with glyphs or Unicode strings.
- `formats/pdf/read/color.rs`: Converts PDF color spaces and sample values to screen RGB.
- `formats/pdf/read/content.rs`: Interprets page drawing operators and graphics state to produce drawing instructions and positioned words.
- `formats/pdf/read/fax.rs`: Decodes run-length and row-relative CCITT data for monochrome scans.
- `formats/pdf/read/file.rs`: Locates and resolves objects using cross-reference tables and scans for them when the tables are broken.
- `formats/pdf/read/filter.rs`: Decompresses stream data and reverses row predictors to restore the original bytes.
- `formats/pdf/read/fixtures/fonts.pdf`: The file the tests read fonts from.
- `formats/pdf/read/font.rs`: Resolves font programs, widths, character mappings and substitute outlines for imported text.
- `formats/pdf/read/function.rs`: Evaluates PDF numeric functions used to calculate colors and shading.
- `formats/pdf/read/names.rs`: Maps standard font encodings and glyph names to characters, including dingbats.
- `formats/pdf/read/picture.rs`: Decodes image samples and masks into pictures the board can open.
- `formats/pdf/read/script.rs`: Reconstructs reading order for right-to-left text and normalizes contextual letter forms.
- `formats/pdf/read/shade.rs`: Reads gradients and meshes and calculates the colors they paint.
- `formats/pdf/read/syntax.rs`: Parses PDF tokens into values, dictionaries, references and streams.
- `formats/pdf/read/tests.rs`: Checks editable object recovery, font decoding, native round trips and handling of damaged or arbitrary input.
- `formats/pdf/read/type1.rs`: Reads Type 1 font encodings and interprets glyph programs to recover outlines.
- `formats/pdf/tests.rs`: Checks PDF output with and without text outlines, progress and cancellation.
- `formats/pdf/write.rs`: Builds the PDF object tree, page streams and resources for paths, transparency, fonts and images.
- `formats/pptx.rs`: Turns the slides of a PowerPoint file into pages, with what they inherit from their layout, master and theme, and reports what was left out.
- `formats/pptx/form.rs`: Matches preset shapes to the shape catalog and flattens hand-drawn outlines.
- `formats/pptx/pack.rs`: Opens the zip and its XML parts under size and nesting limits and resolves the relations between parts.
- `formats/pptx/paint.rs`: Resolves theme colors, their modifiers and fills.
- `formats/pptx/tests.rs`: Checks inheritance, group transforms, connectors, theme colors and the refusal of damaged or hostile files.
- `formats/pptx/words.rs`: Turns text boxes into texts, finding each property along the chain of styles.
- `formats/print_layout.rs`: Fits board content to paper, applies output options and adds page numbers and crop marks.
- `formats/round_trip_notes.rs`: Stores details foreign formats cannot represent in element metadata. Checksums let imports honor edits made in the other app.
- `formats/scene.rs`: Defines paths, transforms, paints, text, photos and compositing groups and calculates their bounds.
- `formats/scene/draw_objects.rs`: Turns board objects into drawing instructions using the canvas measurements and styles.
- `formats/scene/letters.rs`: Shapes text into positioned glyphs and extracts outlines and color layers for offscreen drawing.
- `formats/scene/paper_patterns.rs`: Recreates the screen shader’s paper patterns as printable marks.
- `formats/scene/pixels.rs`: Paints drawing instructions into pixels for previews, image output and effects PDF cannot express directly.
- `formats/scene/tests.rs`: Checks object rendering and coverage of the available paper patterns.
- `formats/simple_strokes.rs`: Breaks complex objects into simpler paths and ink segments, accounting for dashes and erased gaps.
- `formats/svg.rs`: Writes the drawing instructions of one page as an SVG that browsers, Figma and Inkscape draw alike. Soft effects become pictures.
- `formats/svg/font.rs`: Packs a font as a web font with only the outlines a file uses and with its tables for joining letters.
- `formats/svg/tests.rs`: Checks that everything the board draws makes a well-formed file and that words stay words.
- `formats/tests.rs`: Exercises whole-board round trips and rejection of damaged files.
- `formats/tldraw.rs`: Reconstructs pages from tldraw records, applying parent transforms and resolving arrow targets and assets.
- `formats/tldraw/path.rs`: Packs drawing coordinates and pressure into base64 and reads both delta-encoded and older point formats.
- `formats/tldraw/tests.rs`: Checks group transforms, arrow placement, legacy records and malformed or cyclic inputs.
- `formats/tldraw/theme.rs`: Matches board styles to tldraw’s limited colors, sizes and fonts.
- `formats/tldraw/words.rs`: Translates paragraphs, lists and inline formatting to and from tldraw rich text trees.
- `formats/tldraw/write.rs`: Emits the tldraw schema and complete records for pages, shapes, groups, bindings and images.

### together/: Working on a board together

The host orders edits to a common document. Each person keeps their own page selection, camera and tools.

- `together.rs`: Runs the session lifecycle and passes edits and incoming network events between the canvas and the room.
- `together/country.rs`: Looks up a peer’s country and flag from bundled tables so addresses stay local.
- `together/cursors.rs`: Tracks and paints other people’s named pointers and strokes in progress.
- `together/follow_host.rs`: Tells guests where the host looks and takes them there: always, by choice or once.
- `together/host_controls.rs`: Presents the settings for one's own screen, the shared actions and the host's controls in the window.
- `together/make_believe.rs`: A shared board with people who are not there, for clips. Nothing is connected.
- `together/marks.rs`: Shows authors, votes and host locks on objects, and turns clicks into votes.
- `together/net.rs`: Runs encrypted iroh connections on a worker thread: what the board asks and hears (`Ask`, `News`), starting, and sending frames.
- `together/net/host_hub.rs`: The host's side: who is let in, and passing on edits and live activity to those who may see them.
- `together/net/join_code.rs`: The code that others join with.
- `together/net/joiner.rs`: The side of someone who joined: reaching the host and following it.
- `together/room.rs`: Checks permissions and orders edits on the host. Reconciles each participant’s pending edits with the host’s answers.
- `together/rules.rs`: Holds what applies to everybody: the host's rules, the freeze, the timer and votes. The host's copy decides who may do what and what each person learns of it.
- `together/shared_document.rs`: Describes shared pages and edits by stable IDs and computes, applies and rebases changes across board versions.
- `together/status_chips.rs`: Shows the timer, the vote, the freeze, private mode who is followed and the user's own Pomodoro timer in chips at the top of the board.
- `together/tests.rs`: Checks what a session does to the board, without a connection.
- `together/window.rs`: Presents hosting and joining beside a picture of the open page with everybody's pointers, then the code, who is there and what each may do.
- `together/wire.rs`: Frames and validates messages and sends shared image and ink data once so later messages can refer to it.

### math/: Solving and reading formulas

No interface here: that is in `tools/math/`, and a formula as an object is `object/math.rs`.

- `math.rs`: Declares the files of the folder, nothing else.
- `math/recognition.rs`: Runs recognition jobs off the UI thread and cleans up the returned LaTeX.
- `math/recognition/ink_to_image.rs`: Crops and scales board marks into black-on-white images for recognition.
- `math/recognition/model.rs`: Runs TexTeller 3 to generate LaTeX tokens from an image and detects repeated output.
- `math/recognition/model_files.rs`: Names the files of the recognition model and opens it.
- `math/solver.rs`: Offers tasks for the input and assembles checked solutions with explanations and links between steps.
- `math/solver/area.rs`: Integrals with and without limits, by known rules, substitution, parts and simpler fractions.
- `math/solver/area_waves.rs`: Integrals of powers of sines and cosines, and those in which a letter is written as one of them to get rid of a root.
- `math/solver/branch.rs`: Equations that come apart into several: absolute values, and substitution of a letter for something longer.
- `math/solver/cases.rs`: Inequalities in which another letter decides which way the sign goes, one case after the other.
- `math/solver/check.rs`: Tests results numerically against the original expression, relation, system or derivative.
- `math/solver/clear.rs`: Clears letters from below fraction bars and roots, hands functions on, and leaves out answers that do not fit the original equation.
- `math/solver/complex.rs`: Numbers with an imaginary part: written as `a+bi`, or by their size and angle.
- `math/solver/complex_roots.rs`: All the numbers that solve an equation of powers, the ones with an imaginary part too.
- `math/solver/counting.rs`: Factorials, and how many ways there are to choose some out of many.
- `math/solver/curves.rs`: Two equations in two letters of which at least one is no line.
- `math/solver/differential.rs`: Differential equations: what is asked, those of the first order, and the constants from values that are given.
- `math/solver/differential_check.rs`: Whether the answer to a differential equation is right: it is put back into the equation.
- `math/solver/eigen.rs`: Eigenvalues of small matrices, and the vectors that belong to them.
- `math/solver/equation.rs`: Equations and inequalities in one letter: chooses the way, moves terms across and balances both sides.
- `math/solver/exponents.rs`: Equations with the letter in an exponent or a logarithm.
- `math/solver/factor.rs`: Rewrites sums as products by extracting common factors or splitting quadratic expressions into brackets.
- `math/solver/fractions.rs`: Fractions of sums of powers, in the shape in which they can be integrated: as a sum of simpler ones, with the slope of what is below on top, or with a square below.
- `math/solver/graph.rs`: What a formula looks like in a coordinate system: which letter goes along which axis and what is drawn.
- `math/solver/grids.rs`: Whether answers with matrices are right. Everything is worked out once more with plain numbers, and in other ways than the steps take.
- `math/solver/higher.rs`: Equations of the third degree and up, by taking a root, pulling out factors or substitution.
- `math/solver/improper.rs`: Integrals that go on for ever, or up to where what is inside has no value, as limits.
- `math/solver/inequality.rs`: Quadratic and other inequalities that are no line, by testing the parts between their critical points.
- `math/solver/limit.rs`: Limits, one rule at a time: by putting the number in, cancelling, dividing by the highest power, limits everybody knows and derivatives.
- `math/solver/matrix.rs`: Matrices and vectors: what can be done with them, and how sums, products and determinants of them are worked out.
- `math/solver/mixed.rs`: Equations with derivatives, integrals, limits, long sums and imaginary numbers in them, worked out as numbers.
- `math/solver/more_equations.rs`: Three to five equations with as many letters.
- `math/solver/near.rs`: Finds rounded answers by trying numbers when no rule solves an equation, and looks for answers that are missing.
- `math/solver/node.rs`: Represents expressions and relations as trees with exact rational arithmetic and stable IDs so animations can follow unchanged terms.
- `math/solver/pair.rs`: The values of terms with imaginary numbers, as a real and an imaginary part, and whether answers with them are right.
- `math/solver/quadratic.rs`: Quadratic equations by splitting, completing the square or the formula.
- `math/solver/ranges.rs`: Several conditions for one letter that all have to be true: chains such as `-1 < 2x+1 < 5`, and systems with inequalities in them.
- `math/solver/read.rs`: Parses LaTeX expressions, relations and derivative requests. Allows additional functions when a formula only needs to be drawn.
- `math/solver/read/functions.rs`: A function that is looked for, as in `y'=2y`: its marks, its derivatives as fractions, and its value at one place.
- `math/solver/rows.rs`: Steps with the rows of a matrix: down to steps and ones, to its inverse, and to its determinant.
- `math/solver/second_order.rs`: Linear differential equations of the second order in which every derivative has a plain number.
- `math/solver/series.rs`: The values of derivatives, limits, integrals and long sums as numbers.
- `math/solver/simplify.rs`: Rewrites expressions from the inside out, recording individual changes to sums, products, powers and fractions.
- `math/solver/slope.rs`: Applies differentiation rules one step at a time.
- `math/solver/sums.rs`: Exact values of long sums: arithmetic, geometric and telescoping ones, and those of powers.
- `math/solver/symbolic.rs`: Asks SymPy, a math engine written in Python, where the rules here lead to no exact answer. It is downloaded when somebody wants it, and runs in a process of its own that has only so much time.
- `math/solver/symbolic.py`: What Python runs to ask SymPy: a question in, and the answer as a tree out.
- `math/solver/term.rs`: Separates coefficients from powers to identify like terms and common factors.
- `math/solver/tests.rs`: Checks notation, answers, step continuity, solving methods and refusal of ambiguous problems.
- `math/solver/tests/calculus.rs`: Limits, open integrals, more ways to integrate, exact sums, and partial derivatives.
- `math/solver/tests/differential.rs`: Differential equations of the first and second order, with and without values that are given.
- `math/solver/tests/everyday.rs`: Chains, cases, systems with inequalities or free letters, factorials, and derivatives inside something longer.
- `math/solver/tests/imaginary.rs`: Numbers with an imaginary part, and equations solved with them.
- `math/solver/tests/matrices.rs`: Matrices and vectors: sums, products, determinants, inverses, rows, eigenvalues, and equations.
- `math/solver/two_equations.rs`: Two equations in two letters.
- `math/solver/waves.rs`: Equations with sines, cosines and tangents, and the angles with exact values.
- `math/solver/write.rs`: Formats expressions in the chosen LaTeX notation and records which expression owns each span of output.

### audio/: Sound and speech

A sound on the board keeps its original file; its settings only change how it is played. Models run on this computer.

- `audio.rs`: Decodes audio files off the UI thread, refuses what is damaged or too long with a clear reason and writes WAV files.
- `audio/app_sounds.rs`: Loads and plays built-in or custom opening and closing sounds, makes the bell of the Pomodoro timer and lets the last sound finish after the window disappears.
- `audio/player.rs`: Plays the sounds of the board, follows their settings while they play and keeps their positions.
- `audio/speech.rs`: Describes the speech models, runs conversions on a worker and resamples recordings for them.
- `audio/speech/read_aloud.rs`: Runs Supertonic 3 on cleaned text, sentence by sentence.
- `audio/speech/spectrogram.rs`: Turns samples into the spectrogram the listening model reads.
- `audio/speech/transcribe.rs`: Runs Cohere Transcribe 2, splits long recordings at pauses and stops repeated output.
- `audio/stretch.rs`: Changes speed without changing pitch and plays backwards.

### app/: The app around the board

The window, its opening and closing effects, the features that can be hidden, timers, downloads and crash logs.

- `app.rs`: Declares the files of the folder, nothing else.
- `app/clock.rs`: Converts system time to UTC calendar and clock fields and writes the local date and time as the clock settings say.
- `app/crash_log.rs`: Records Rust panics in a limited set of local logs and opens diagnostic and license information.
- `app/features.rs`: The table of all features and their parts with their names and descriptions, what a part needs, and searching them.
- `app/features/on_and_off.rs`: Which parts are on: storage, turning them on with what they need, and offering what is missing.
- `app/features/owners.rs`: Which part every tool, command, action, format, shape, paper and setting belongs to (`Owned::home`), so it hides with it.
- `app/features/places.rs`: Which part every menu entry, button and panel belongs to, by its key (`SPOTS`), and what a part brings to each place, with what each setting does.
- `app/features/tests.rs`: Fails when a control has no place among the features; checks turning them on and off.
- `app/model_download.rs`: Downloads, checks, opens and deletes what does not come with Mugen: the models for formulas and for speech, and the math engine.
- `app/pomodoro.rs`: The user's own Pomodoro timer: parts of focus and breaks in turn, with a message and a bell at the end of each. Its chip is in `together/status_chips.rs`.
- `app/titlebar.rs`: Draws the window buttons and handles hover and dragging in the caption strip.
- `app/window_close.rs`: Coordinates close requests and Windows shutdown checks. Can shrink a compositor thumbnail when closing without a full intro effect.
- `app/window_effects.rs`: Coordinates the overlay, window capture, sound cues and handoff to or from the real window.
- `app/window_effects/chrome.rs`: Times the liquid metal sequence and directs its movement along the logo and into the window.
- `app/window_effects/chrome.wgsl`: Shades the reflective metal as it traces the logo, grows spikes and flattens into the window.
- `app/window_effects/desktop_picture.rs`: Captures a still desktop image in memory for reflections while the metal effect plays.
- `app/window_effects/gpu.rs`: Sets up textures and rendering passes for the effects and composites depth-tested shards over their shadow.
- `app/window_effects/liquify.rs`: Sets the click origin, droplet positions and timing for the liquid closing effect.
- `app/window_effects/liquify.wgsl`: Distorts the window behind a ripple and separates it into shrinking drops.
- `app/window_effects/paper.rs`: Computes rigid pleats, hinge positions and lighting as the window folds toward a corner like a fan.
- `app/window_effects/shadow.wgsl`: Draws the fading window shadow beneath the breaking fragments.
- `app/window_effects/shards.rs`: Cuts the window around the click and animates the fragments drifting, turning and shrinking.
- `app/window_effects/shards.wgsl`: Textures the triangles for both fragments and folded paper and composites them over the overlay.
- `app/window_effects/silk.rs`: Calculates the pull direction and animation parameters for drawing the window through the clicked point.
- `app/window_effects/silk.wgsl`: Maps window pixels onto a narrowing, folded cloth as it streams toward the exit point.
- `app/window_maximize.rs`: Glides a Windows window between its saved bounds and the monitor work area for maximize and restore.
- `app/window_placement.rs`: Follows where the window stands, keeps that between runs and puts it back.

### interface/: What several features draw with (the shared folder)

Colors, motion, words, icons, menus, controls, dialog frames and pointers. Nothing here belongs to one feature.

- `interface.rs`: Declares the files of the folder, nothing else.
- `interface/auto_hide.rs`: Hides or fades controls while drawing and manages entering and leaving focus mode.
- `interface/color_wheel.rs`: The plane, hue strip and hex field for choosing a color, used by the page settings, the tools and the app settings.
- `interface/color_wheel.wgsl`: Paints the hue strip and the saturation and brightness plane.
- `interface/dialog_backdrop.rs`: Loads and displays a user picture or short video behind the shared dialogs and releases it when disabled.
- `interface/dialog_controls.rs`: Draws buttons, switches, choices and sliders in the current area’s colors.
- `interface/dialog_frame.rs`: Animates dialogs expanding from the toolbar cogwheel and folding back into it.
- `interface/dialog_parts.rs`: Supplies shared dialog titles, fields, panes, buttons and grouped controls.
- `interface/format_logos.rs`: Draws single-color format logos so users can recognize the files of each format.
- `interface/i18n.rs`: Looks words up in `languages/*.json`: the `tr!` macro, `label` for built-in names, and plurals.
- `interface/icons.rs`: Maps tool and action icons to Lucide drawing paths and draws them (`line_icon`).
- `interface/languages.rs`: The list of languages, the number each is saved as and the country of its flag. `build.rs` reads this file too.
- `interface/layout.rs`: Calculates where bars, window buttons and popups fit and which part of the page remains unobstructed.
- `interface/loading_indicator.rs`: Delays the animated logo and progress bar until a read has taken long enough to show them.
- `interface/menu_parts.rs`: Icon buttons, tooltips and menu rows shared by the bars and panels over the board.
- `interface/motion.rs`: Applies animation preferences and speed settings to springs, transitions and delays.
- `interface/mugen_sign.rs`: Defines Mugen’s infinity brushstroke and draws any portion of it for static and animated marks.
- `interface/panel_controls.rs`: Draws shared labels, buttons, segmented selectors and dropdown triggers for settings panels.
- `interface/pointers.rs`: Renders custom cursors at the current display scale and hands them to the operating system for responsive movement.
- `interface/pointers/art.rs`: Defines the layered paths, paints and outlines used to draw each pointer.
- `interface/settings_card.rs`: Wraps a category of page or app settings in a collapsible card.
- `interface/slider.rs`: `slide`, the one slider of the app, with its number that can be typed.
- `interface/surfaces.rs`: Paints shared control surfaces (`card`, `words`) with subtle gradients, rims and background-tinted shadows.
- `interface/theme.rs`: All colors of the interface and the board: derives readable control and ink colors from the background and mixes palettes during transitions. Also the chart and highlight palettes.
- `interface/theme/area.rs`: Colors of the settings window: paper and ink of each area and the shades mixed from them.

## Rules that cross features

- **Stored names never change.** Tool setting ids (`"shapes.bend"`), app setting keys (`"motion.startup"`), command keys, feature part keys, shape ids, preset names and the JSON fields in `file/mugen_format.rs` are in people's files and preferences. Rename the Rust item if you like, not the string.
- **Lists stored by position only grow at the end.** This holds for `Tool::ALL` and the choices of a setting (`Kind::Choice`). Languages are the exception: `LANGUAGES` in `interface/languages.rs` gives each the number it is saved as, which is never changed or used again.
- **Older files must open.** If what a `.mugen` file holds changes, `VERSION` in `file/mugen_format.rs` goes up and every earlier version is still read. `VERSION` in `together/wire.rs` is a separate number for live sessions.
- **Translation keys are fixed strings.** `"canvas.split.close_the_other_view"` looks like a module path but is not one. Keep it when code moves. Never pass text of the user to `i18n::label`. It finds built-in names by their English words, so changing those in `en.json` alone breaks the lookup.
- **Every control has a home.** Tools, commands, actions, formats and settings are placed in `app/features/owners.rs`; buttons, panels and menu entries by key in `app/features/places.rs`. Debug builds and tests fail for a key that nobody placed.
- **Hiding a feature hides controls only.** Boards that use it still open, show, export and sync.
- **Change objects through the canvas.** Try with `try_objects` and finish with `commit_objects` or `commit_pages`, so undo, autosave and shared boards see the edit. An object is replaced, never changed in place.
- **Screen and export are painted twice.** `object/` and `pages/paper_shader.wgsl` draw the screen, `formats/scene/` draws the same for files and print. A change of look needs both.
- **Movements ask `interface/motion.rs`,** which knows whether the user has turned them off.
- **`include_str!` and `include_bytes!` paths are relative to the file they are in.** Fix them when a file moves to another depth.
- **`build.rs` compiles `src/interface/languages.rs` by path,** in a `#[path]` and in a `rerun-if-changed` line. That file must not use anything else from the crate.
- **`interface` stays the first module in `main.rs`, and `i18n` the first in `interface.rs`.** Both carry `#[macro_use]`, and `tr!` exists only below them.
- **Some code is only compiled on one system.** Look for `cfg(windows)` and `cfg(not(windows))` in `main.rs`, `app/window_*.rs` and `file/import/folder_scan.rs` when you rename something. A check on Windows does not see the other half.

## Where a new file goes

- Put it in the folder of the feature it serves. If it helps one file only, put it in the folder beside that file: `tools/select/handles.rs` serves `tools/select.rs`.
- `interface/` is for what several features draw with. Do not add folders or files called utils, helpers, common or misc.
- Name it after what it contains, in words someone would search for.
- Begin it with a `//!` line that says what it is responsible for, and add that line here.
- Past about 800 lines, look for a job that can be named and moved out. A long file with one job may stay long.
- Keep shaders, fixtures and `tests.rs` beside the code they belong to.
- Leave visibility as narrow as it can be: private, then `pub(super)`, then wider.
