# Mugen window design

How the Settings, Export, Import and Realtime collaboration windows look, and why. New windows and
controls of this kind follow it. The toolbar, title bar, board and intro have their own look.

## Idea

A serious desktop tool: calm, neutral, precise. Nothing is there only to decorate.

- **Neutral first.** Surfaces, lines, text and controls are greys. Color means something.
- **Flat.** One solid surface for the window, without gradients, rims or gloss.
- **Hierarchy from type and space.** Size, weight, alignment and even gaps do the work, not boxes
  and color.
- **Quiet, not bare.** Every control has finished hover, pressed, selected, disabled and focused
  states.

## Where it lives

| What | Where |
| --- | --- |
| Colors | `src/interface/theme/area.rs`, on `Area` |
| Corners, bar heights, titles, fields, buttons, groups, lists | `src/interface/dialog_parts.rs` |
| Icon buttons, switches, dropdown surfaces | `src/interface/dialog_controls.rs` |
| The slider, the same in the whole app | `slide` in `src/interface/slider.rs` |
| The window's frame and how it opens | `src/interface/dialog_frame.rs` |
| Timings | `src/interface/motion.rs` |

Use these before writing anything new. Color values stay in `src/interface/theme.rs` and `src/interface/theme/area.rs`.

## Color

Each window has two colors of its own: a *paper* (the background) and an *ink* (the accent).
"Colorful panels" gives every area its own pair. Without it, all use "Background color", and the ink
is made from that. Its default, `ALIKE`, is the surface color of the toolbar, pages bar and layers
panel. Only the paper and the accent may have a hue.

The neutrals are white laid thinly over dark paper, or black over light paper, so they work on any
background:

| Name | Strength | For |
| --- | --- | --- |
| `card()` | 4% | Trays of settings, rows of people |
| `control()` | 8 / 13 / 18% | Secondary buttons: rest, hover, pressed |
| `line()` | 10% | Every border and separator |
| `track()` | 16% | The empty part of progress bars |
| `edge()` | 26% | The border when hovered, open or selected |

`sunk(share)` is a shadow instead: it darkens fields, segmented controls and side panes.

Text has three levels: `ink` for names and titles, `readout` for values, `quiet` for explanations.
All of them are adjusted to a contrast of at least 4.5 on the window's surfaces.

"Background image" lays the user's own picture over the paper, at "Image opacity" (30% unless
changed). It is off by default. Text colors still go by the paper, so nothing may rely on the picture.

### Where the accent goes

- The main button, one per window (`main()`)
- What is selected: its fill (`picked()`) and its icon or check mark
- Switches that are on, and the filled part of progress bars
- Dots that mark a changed setting

Nowhere else. In particular, not in borders, headings or category icons.

The one exception is the Features list. Each of its sections has a color of its own
(`Area::section`), on its title and icon and on the icons of its features, which fade while off. The
page of a feature shows its icon in that color too.

### Errors and warnings

- `danger` for what is wrong: the border of an invalid field, or a box with `alarm()` behind the
  words and a `danger` border.
- `warning` for what to know about: short lines of text, and the icon of a damaged file.

## Borders

One pixel, solid, neutral. Never colored, never a gradient; `danger` and the focus color are the
exceptions, because they carry a state. Leave the border out where spacing or a slight change of
surface already separates things: trays and side panes have none.

## Corners

| Name | Radius | For |
| --- | --- | --- |
| `ROUND` | 12 | Windows |
| `PANEL` | 8 | Panels, trays, fields, buttons, menus, cards |
| `SMALL` | 6 | Small controls, and whatever lies inside a panel |

Only switches, dots, thin bars and the finish swatches are round. There are no pill
buttons. Drawn sheets of paper have corners of 3 or less, as paper does.

## Type

| Size, weight | For |
| --- | --- |
| 24, 600 | The title of a settings area |
| 20, 600 | The title of a window, or of an area in a small one |
| 15, 600 | Categories, groups and messages |
| 14, 500 | Names of settings |
| 13.5, 500 | Fields, lists and values. Buttons are 13 to 13.5 |
| 12 to 12.5 | Explanations, details and captions, in `quiet` |

The selected item in a navigation list goes to weight 600.

## Layout

- Export, Import and Realtime collaboration have two areas: what there is to choose, and a pane that
  shows the real thing it is about. The bar under the pane says what will happen. A narrow window
  has one column.
- Settings has one column, about 700 wide, beside the navigation. What a setting does stands under its
  name. Only what words cannot say gets a picture, in the column itself: the board the bars are
  arranged on, the pointer to try, the sample beside the color picker, and clips.
- A clip shows a setting or a part of a feature at work. It opens under the setting or on the card of
  the part, by the play button or a click on the name, one at a time. Every part has one. The first
  on the page of a feature plays by itself, unless animations are off. Nothing else does. Clips play
  on the paper of the Whiteboard preset, so they stand out from the panel in any color.
- The title bar and the bar over a preview are 56 high, the bar with the buttons 72, a field 36. In
  a large Settings window the bars at the top are 84.
- What stands side by side shares a line: title, search and close button are centered on the same
  height.
- A title starts where the content under it starts.
- The main button is last in the bottom bar, with the way out before it.

## States

| State | Look |
| --- | --- |
| Hover | A thin neutral fill. Bordered fields go from `line()` to `edge()` |
| Pressed | The same fill, a step stronger. Nothing shrinks |
| Selected | `picked()` fill, text in `ink`. Chips and file cards also get an `edge()` border |
| Open | An `edge()` border or a neutral fill, and the chevron turned |
| Disabled | 35% opacity, out of reach of the keyboard |
| Focused | A clear black or white ring; a field gets the same as its border while it is typed in |

## Features

- The list has one flat line for each feature: icon, name, one line on what it is for, chevron,
  switch. The icon is in the color of its section, faded while the feature is off. "3 of 6" stands
  beside the name in `quiet`, and only if some parts are on and some are off.
- A line opens the page of its feature. Only the switch switches.
- A search field stands over the list, and another over the parts on the page of a feature.
- On that page every part is a `card()` tray that is folded to its name, what it is for and its
  switch. One is unfolded at a time. It then shows its clip and under that the settings that come
  with it: each name in a neutral box, what it does beside it in `quiet`. Where the rest of it is
  follows, the place on the left and what is there on the right. Long lists fold after eight names.

## Settings of a tool

- Their sections start folded, and stay as the user left them, also after a restart. Unfolding one
  folds the one that was open, unless all were unfolded at once. A changed section has a reset button
  in its header, and a setting can be pinned to a card at the top.
- A search unfolds every section that has a match.
- The tray's edge away from the bar drags to change its height, which is kept. A reset button shows
  in the header while it is not the usual one.
- Each section is a card with a faint fill and a border, and an icon beside its name
  (`toolbar/panel/section_icons.rs`), with no color. One button unfolds or folds all of them.

## Sliders

There is one slider, as in the page's settings: a box 32 high with the number on the right and a
grey fill behind it as far as it is set. It has no knob. Its name is inside, on the left, unless a
settings row already has it. A click on the number lets one type it.

## Icons and pictures

- Icons are single-color line icons, drawn at a stroke of 1/12 of their size, in `icon`, or in
  `accent` when selected. Reuse those in `src/app_settings/categories.rs`.
- Files and folders are upright and flat. Real thumbnails are always kept. More pages lie behind the
  first, 4 points further right and down each.
- A damaged file is a blank sheet with a warning icon.

## Motion

Motion shows where something came from or that a state changed, and then stops.

- Windows grow out of the cogwheel in 0.52 s and fold back into it in 0.36 s.
- The light under the pointer is there at once and fades in 0.2 s as it leaves. Other hover effects
  take 0.14 s, a switch 0.2 s, menus 0.2 s, folding about 0.4 s.
- Categories, file cards and menus may slide in a short way as they fade in.
- No tilting, nodding, bouncing, lifting on hover, or lines that draw themselves.

Every timing belongs to a switch in the animation settings, so use the ones in `src/interface/motion.rs`.

## Exceptions

These are livelier on purpose:

- The loading mark that paints itself, which the whole app uses
- Pointer drawings and finish swatches, as they show what is being picked
- The colored dot beside each person, which matches their pointer on the board
- The pointers on the board in the Realtime collaboration window, which are those of the people there
- The board in a clip and the one the bars are arranged on, which show the app as it really looks
- A formula being solved, whose terms fly over the equals sign. What moves in a step has one of the
  colors in `STEP_LIGHT` and `STEP_DARK`, the last of which is for what cancels

## Before adding something

1. Is there a helper for it in `dialog_parts.rs` or `dialog_controls.rs`?
2. Does every color come from `Area`, and does the accent mean something here?
3. Does it use one of the three corner sizes?
4. Does it have all its states, including keyboard focus?
5. Does it work on light and dark paper, and in a narrow window?
