# Mugen

A whiteboard app for the desktop: Rust 2024 on the Rune UI library. Windows is where it is developed and used.

**This folder is a git repository, pushed to a private GitHub repository.** Commit or push only when the owner asks. Read a file before you overwrite, move or delete it, and never delete one you did not make without asking.

## Find your way

1. Read `codemap.md` down to `## Files`, about 90 lines. Its table "To change this, start here" names the files for most tasks.
2. Search its file list for a word from your task instead of reading all of it. The list is long.
3. Before you touch saved data, sharing, translations, settings or `build.rs`, read "Rules that cross features" near its end.
4. Before you add or restyle a window or a control, read `design.md`.

Rune is young, so do not write its API from memory. Look for the same thing in `src/` first, then in its source: `~/.cargo/git/checkouts/rune-*/`, in the folder that begins like `rev` in `Cargo.toml`.

## Commands

Run them from this folder.

| Command | When |
| --- | --- |
| `cargo check --all-targets` | While you work. Takes seconds once dependencies are built. |
| `python scripts/check.py` | Before you finish. Compiles the app and its tests and checks `codemap.md`. |
| `python scripts/codemap.py --fix` | After you add, move or delete a file in `src/`. Then correct the line it wrote. |
| `cargo test pages::find` | Only the tests of what you changed, by module path. |
| `cargo run --release` | To start the app. |
| `python scripts/clean.py` | When the disk fills up. Not `cargo clean`: `target/` also holds things that are not builds. |

The owner tries changes by hand. Do not run the whole test suite, start the app or make screenshots unless asked. Say in your last message what you did not check.

## Write code like the code around it

- Change only what the task needs. No refactoring, renaming or reformatting on the side. Do not run `cargo fmt`: many files differ from it, and it would rewrite them.
- Leave no compiler warnings.
- Modules are `foo.rs` beside `foo/`, never `mod.rs`. Every file begins with a `//!` line that says what it is responsible for.
- Visibility is as narrow as it can be: private, then `pub(super)`, then wider.
- Comments are full, plain sentences that say what the code cannot. A shortcut with a known limit is marked `// shortcut: <the limit>, <what to do when it matters>`.
- Some files have Windows line endings. Keep what a file has.
- Words the user sees go through `tr!`, with the key in all 13 files of `languages/`:

  ```rust
  tr!("file.open")                                    // not "Open"
  tr!("audio.name_could_not_be_read", name = name)    // not format!("{name} could not be read")
  ```

- Tests are named as sentences and use the app as a person would, by driving the window: `replacing_all_is_one_step_and_keeps_the_styles`. `src/pages/pages_bar/tests.rs` is a good one to copy from.

## Ask first

- Adding or updating a dependency, or changing `rev` of Rune
- Raising `VERSION` in `src/file/mugen_format.rs` or `src/together/wire.rs`
- Changing what the toolbar holds, or the look described in `design.md`
- Deleting user data, or anything in `target/` other than with `scripts/clean.py`

## Never

- Rename a stored string: ids of settings, commands, features, shapes and presets, or the JSON fields of `.mugen` files. People's boards and preferences depend on them.
- Reorder or insert into a list that is stored by position, such as `Tool::ALL` or the choices of a setting. Add at the end.
- Change an object in place. Use `try_objects` and `commit_objects`, or undo, autosave and shared boards miss it.
- Name an AI tool as the author of anything, in code, documents or commits.

## When something here is wrong

Correct `codemap.md`, `design.md` or this file in the same change. Add a rule here only if an agent got it wrong and nothing else would have told it.
