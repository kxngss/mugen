<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/icon-dark.png">
    <img src="docs/images/icon-light.png" alt="Mugen icon" width="112">
  </picture>
</p>

<h1 align="center">Mugen 0.1</h1>

<p align="center">
  An infinite whiteboard with infinite features
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows%20%7C%20Linux-1b1d22?style=for-the-badge" alt="Windows and Linux">
  <img src="https://img.shields.io/badge/Written%20in%20Rust-d08443?style=for-the-badge&logo=rust&logoColor=white" alt="Written in Rust">
  <img src="https://img.shields.io/badge/13%20languages-4a78cf?style=for-the-badge" alt="13 languages">
</p>

<p align="center">
  <a href="#solve-math"><b>Solve math</b></a> ·
  <a href="#features"><b>Features</b></a> ·
  <a href="#install"><b>Install</b></a> ·
  <a href="#shortcuts">Shortcuts</a> ·
  <a href="#file-formats">File formats</a> ·
  <a href="#development">Development</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/solving-dark.gif">
    <img src="docs/images/solving-light.gif" alt="The handwritten differential equation y prime equals y times 1 minus y becomes a formula, is solved in nine steps from its right-click menu, and a second right-click draws the answer as an S-shaped curve" width="100%">
  </picture>
</p>

> [!WARNING]
> **Beta:** Mugen is still in early development, so expect a lot of bugs. If you want to contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).

> [!NOTE]
> **AI:** The development of Mugen is assisted by AI. Using Mugen doesn't require AI, though: everything is built in, and the math solver works by rules. Only handwriting recognition, speech to text and reading aloud use AI models. They are optional downloads that run on your own computer. If AI-assisted development is not to your liking, then don't use Mugen. It is your choice.

## Solve math

Write an equation by hand. Mugen reads it, and with a right-click it solves it step by step or draws the answer as a graph. The one in the animation describes how a population grows until there is no more room. Each step comes with its reason, and answers are checked with numbers before they are shown. Mugen can't solve every problem, and it can misread handwriting.

Math is off at first. To turn it on:

1. Open the settings with <kbd>Ctrl</kbd> <kbd>,</kbd> and go to **Features**.
2. Turn on **Math**.
3. Press <kbd>M</kbd> for the Math tool, and right-click it to open its settings. Choose **Trace** to write by hand, or **LaTeX** to type.
4. Select the formula and choose **Solve**.

Trace needs a download of about 200 MB, once, which the same settings offer. After that it works offline, on your own processor. Typed formulas need no download.

## Features

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/board-dark.png">
    <img src="docs/images/board-light.png" alt="A board that plans a mission to Mars: a rocket on its way from Earth to Mars, a formula and its graph, a flowchart, a mind map, code, sticky notes, a bar chart and a table" width="100%">
  </picture>
</p>

- **Pens:** eight ready-made ones, with settings for pressure, smoothing, taper and texture.
- **Shapes:** over 100, from arrows and flowchart symbols to speech bubbles. A rough shape becomes a clean one when you hold still.
- **Math:** write a formula by hand or type LaTeX, see it solved step by step, or plot it.
- **Diagrams and data:** mind maps, tables and eight kinds of charts.
- **Text and code:** paste Markdown or Mermaid, and color code in 186 languages.
- **Paper:** 15 kinds, such as graph, isometric, Cornell and music. Pages are endless or a fixed size.
- **Together:** share a board live, with votes, timers and everyone's pointers.
- **Presenting:** full-screen slides, a laser pointer, and notes only you see.
- **Audio:** recordings on the board, speech to text, and text read aloud.
- **13 languages** for the interface.

Mugen starts with a few tools. Most of the rest is off until you turn it on. [See the full list](docs/FEATURES.md).

### Arrange

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/shapes-dark.png">
    <img src="docs/images/shapes-light.png" alt="A wall of colorful shapes, from rectangles and arrows to clouds, hearts and gears" width="49%">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/charts-dark.png">
    <img src="docs/images/charts-light.png" alt="Column, area, donut, radar and bar charts beside a table" width="49%">
  </picture>
</p>

### Share

Send a code, and others join. The connection is encrypted. It goes straight from one computer to the other where it can, and otherwise over a relay, which can't read the board but does see your address.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/sharing-dark.gif">
    <img src="docs/images/sharing-light.gif" alt="Four people on one board at the same time: Ada draws a rover, Lin writes sticky notes, Sam moves tasks to Done and Mia fills in a bar chart" width="100%">
  </picture>
</p>

### Set it up your way

Every feature has its own switch, and a short clip shows what it does. Right-click a tool to open its settings, and a sample shows the result as you change them. In the second picture, all features are on.

<p align="center">
  <img src="docs/images/features.gif" alt="The Features page scrolling through its eight groups, with a switch for each feature" width="49%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/draw-dark.gif">
    <img src="docs/images/draw-light.gif" alt="A right-click on the pencil opens its settings. The size, color and texture change, the sample shows the result, and then a line is drawn with it" width="49%">
  </picture>
</p>

## Install

Downloads for Windows and Linux are on the [releases page](https://github.com/kxngss/mugen/releases). On Windows, run the setup file, or unpack the zip. On Linux, unpack the archive. Mugen is developed and used on Windows.

To build it yourself instead, follow the steps below.

You need [Rust](https://rustup.rs) and [Git](https://git-scm.com). The right version of Rust is picked for you.

```sh
git clone https://github.com/kxngss/mugen.git
cd mugen
cargo run --release
```

The first build takes a while, later ones are much faster. On Windows you can also double-click `build.bat`.

<details>
<summary><b>On Linux, install these packages first</b></summary>

The names are for Ubuntu.

```sh
sudo apt-get install libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev libgtk-3-dev
```

</details>

## Shortcuts

| Tool | Key | Action | Key |
| --- | --- | --- | --- |
| Pencil | <kbd>P</kbd> | Move the board | hold <kbd>Space</kbd> |
| Eraser | <kbd>E</kbd> | Zoom to fit | <kbd>Shift</kbd> <kbd>1</kbd> |
| Select | <kbd>V</kbd> | Undo | <kbd>Ctrl</kbd> <kbd>Z</kbd> |
| Text | <kbd>T</kbd> | Redo | <kbd>Ctrl</kbd> <kbd>Y</kbd> |
| Shapes | <kbd>S</kbd> | Command palette | <kbd>Ctrl</kbd> <kbd>K</kbd> |
| Math | <kbd>M</kbd> | Present | <kbd>F5</kbd> |
| Data | <kbd>G</kbd> | Settings | <kbd>Ctrl</kbd> <kbd>,</kbd> |

Some belong to a feature you turn on first. You can change them in the settings. [Every shortcut](docs/FEATURES.md) is at the end of the full list.

## File formats

- **Open and save:** Mugen, PDF, Excalidraw, tldraw
- **Open only:** PowerPoint, Markdown
- **Save only:** PNG, SVG

## Privacy and saving

- **Files** stay where you save them. Nothing connects to other people unless you share a board.
- **Handwriting and speech** are worked out on your own processor. The models are downloaded from Hugging Face.
- **Unsaved changes** are copied aside, for after a crash or a power cut. Autosave and older versions are off until you turn them on.

## Languages

বাংলা · Deutsch · English · Español · Français · हिन्दी · Bahasa Indonesia · Italiano · 日本語 · 한국어 · Português (Brasil) · Русский · 简体中文

## Development

Mugen is written in Rust on [Rune](https://github.com/anomalyco/rune), a UI library that draws on the graphics card.

- [`codemap.md`](codemap.md) says which file to open for a change.
- [`design.md`](design.md) describes how windows and controls look.
- `python scripts/check.py` compiles the app and its tests, and checks the code map.
- `cargo test pages::find` runs only the tests of one module.

## License

Mugen is free and open source under the [GNU General Public License v3.0](LICENSE). Copyright © 2026 kxngss.

You may use, study, change and share it, for any purpose. If you share Mugen or your own version of it, pass on the source code under the same license, so that it stays free for everyone.

<p align="center">
  ⭐ <b>If you like Mugen, please give it a star. It would make me really happy!</b> ⭐
</p>

## Credits

Mugen uses the work of others. Their licenses are in [`assets/licenses.txt`](assets/licenses.txt).

<sub>The pictures were rendered with Mugen, with made-up content, the people on the shared board are simulated, and the mouse pointers were drawn in afterwards. One shape was moved to fill a gap, and the solving animation is sped up, up to 5 times, with shorter pauses. Its pen strokes were drawn by a script and read by the real recognizer, and the range of its graph was set beforehand.</sub>
