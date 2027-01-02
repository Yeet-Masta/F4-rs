# F4-rs

A Rust rewrite of the Fallout 4 (PC, version 1.10.163) decompilation in [`f4_decomp`](https://github.com/Yeet-Masta/f4_decomp).

The goal is a program that runs the game without any C++ being compiled or linked. The Rust is written to read as if a person designed it: the behaviour of the original is carried over, but not its decompiled shape. Bug fixes and a faster program are welcome where files, mods and saves keep working; deliberate differences are listed in [`CHANGES.md`](CHANGES.md).

The decompiled C++ is not portable code, and it is not compiled into the program or translated line by line. It is read to learn what the game does, and the Rust is written from that. Clang and the original `Fallout4.exe` are used only by tools and tests; the finished program calls neither.

> This is an unofficial fan project. It is not affiliated with or endorsed by Bethesda Game Studios or ZeniMax. Fallout is a trademark of its owners.

## Status

| Milestone | State |
|---|---|
| **M0** Repository, tools, ledger, first slice | Done |
| **M1** `f4-core`: CRC, random numbers, names, text, settings, formulas, maths | Done, except what needs types from later milestones |
| **M2** `f4-formats`: archives, plugins, strings, meshes, scripts, materials, textures, sounds | Done, except formats that wait for later milestones |
| **M3** `f4-forms`: records, load order, file lookup | Begun: load order, conditions and all 133 types of records in the game's files can be read |
| **M4** `f4-scene`, `f4-render`: window, scene, renderer | Begun: rooms and places outside are drawn with the game's own shaders, see below |
| **M5**–**M10** Scripts, animation and physics, world and AI, UI and audio, gameplay and saves | Not started |

The game cannot be played yet. What works is looking at its world: `f4 view` draws a place into a picture, and `f4 walk` shows it in a window where one moves around and time goes on. There are materials, land, water, sky, sun and lamps with shadows, effects and fog, and the colors that the game gives each place.

Not drawn yet: smoke, steam and dust (their movement is ported and checked, drawing them is next), people, grass and distant land. Nothing is animated.

The renderer uses [`wgpu`](https://wgpu.rs). The game should run on Linux without Proton in the end, and so far everything is developed and tested there. Windows has not been tried yet.

Each slice is checked against the original. Where the original is available, the tests call the game's own code or compare with the decompiled C++; otherwise they compare with known values. Planted errors are used to confirm that the tests catch mistakes.

The full plan, the rules and the reasons behind design choices are in [`HANDOFF.md`](HANDOFF.md), [`PROGRESS.md`](PROGRESS.md) and [`DECISIONS.md`](DECISIONS.md).

## Repository layout

| Path | Contents |
|---|---|
| `crates/f4-core` | Rules and arithmetic that need no engine state: CRC, random numbers, names, text, maths, settings and the game's formulas. No `unsafe` code. |
| `crates/f4-formats` | Readers for the game's files: `.ba2` archives, plugins (`.esp`, `.esm`, `.esl`), string tables, `.nif` meshes, compiled scripts, materials, `.dds` textures, sounds, voice files and face data. No `unsafe` code. |
| `crates/f4-forms` | Game records (forms) built on `f4-core` and `f4-formats`: load order, the store of all forms, conditions and record types. |
| `crates/f4-platform` | Finding files: which archive or loose file wins. |
| `crates/f4-scene` | What there is to draw at a place: things, lamps, land, water, sky and particles. |
| `crates/f4-render` | Draws it with `wgpu` and the game's shaders, which are translated when the program runs. |
| `crates/f4-flash` | Runs the game's menus, which are Flash movies, in [our copy of Ruffle](https://github.com/Yeet-Masta/ruffle/tree/scaleform). |
| `crates/f4` | The `f4` command-line program: `inspect` shows what is in a file or archive, `view` and `walk` show places. |
| `crates/f4-oracle` | Tests that compare the Rust with the original. Never a dependency of a shipped crate. |
| `xtask` | Project tools, run with `cargo xtask`. |
| `ledger/` | One CSV file per folder of the original's source, with the status of every function. |
| `reference/f4_decomp` | Git submodule: the decompiled C++, used as read-only reference. |

## Requirements

- The nightly Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml). `rustup` installs it automatically.
- Clang 21 (`clang-21`) to build the C++ that some tests compare against. Ubuntu 26.04 has it in its repositories.
- Java 8 or later (`java` in the `PATH`), only to build. The Flash player for the menus, [Ruffle](https://github.com/ruffle-rs/ruffle), and our crate `f4-flash` have parts in ActionScript, whose compiler is a Java program that comes with Ruffle. The finished program does not need it. On Ubuntu: `apt install default-jre-headless`; on Windows: `winget install EclipseAdoptium.Temurin.21.JRE`.
- For the tests that use the game itself: a copy of the owner's Fallout 4 files. See below.

## Getting started

Clone with the submodule:

```bash
git clone --recurse-submodules https://github.com/Yeet-Masta/F4-rs.git
cd F4-rs
```

If you cloned without it:

```bash
git submodule update --init --recursive
```

Turn on the hook that keeps binary files out of pushes:

```bash
git config core.hooksPath .githooks
```

Run the checks:

```bash
cargo fmt --all --check
cargo xtask tidy
cargo xtask ledger
cargo xtask oracle          # builds the C++ used by the tests
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
```

Inspect a file from the game:

```bash
cargo run --release -p f4 -- inspect <file>
cargo run --release -p f4 -- inspect <archive.ba2> <path inside the archive>
```

Look at a place. This needs the game's `Data` folder, which is only read, and a Vulkan driver:

```bash
cargo run --release -p f4 -- view <Data folder> <cell> <picture.bmp>
cargo run --release -p f4 -- walk <Data folder> <cell>
```

Without arguments, the program says what a cell can be called, how to choose where to stand and at which hour, and which keys `walk` uses.

## Tools

`cargo xtask <command>`:

| Command | What it does |
|---|---|
| `where <address or name> [--all]` | Everything the decompilation knows about one address |
| `class <name> [--all]` | All definitions of a C++ class, merged by offset |
| `oracle [<source file>...]` | Builds C++ objects for the tests; without files, those the tests need |
| `ledger [--add-missing]` | Checks the ledger and prints progress per subsystem |
| `mark <status> <rust_path or note> <address>...` | Records what became of functions in the ledger. For `ported`, the path is followed by the test that proves it |
| `tidy` | Finds leftovers of decompilation in the shipped crates, and files that could be the game's |

`cargo peek <address> <kind>` prints values from the running game's memory, for example `cargo peek 0x143844420 f32`.

## Tests that use the owner's game

Some tests need the original game. They are marked `#[ignore]` and are not run by CI.

- They read the executable from `private/kit/game/Fallout4.exe`, or from the path in the `F4_EXE` environment variable.
- They read game data from `private/data`, or from the folder in `F4_DATA`. Tests only read these files.
- Run them with:

  ```bash
  cargo test -- --include-ignored
  ```

`private/` is git-ignored. Nothing from the game is stored in this repository.

## Rules for contributors

- **Pull requests only.** Nobody pushes to `main`. Somebody other than the author checks a pull request and merges it when CI is green.
- **No game content in the repository.** Do not commit or share the game's executable, assets, saves, anything extracted from them in bulk, or a build that contains game code. Keep such files in the git-ignored `private/` folder.
- **No bulk tables from the game.** Settings and constants the code needs are declared where they are used. Bulk data is loaded at run time from the owner's own copy.
- **No copy protection work.** Never touch a real game folder or real saves; use a copy.
- **No decompilation traces in shipped code.** No addresses, offsets, `unk_` or `field_` names, or padding. Where a function came from is recorded in the ledger.
- **Every public item has a doc comment.** Comments explain game behaviour, not syntax.
- **Check the work against the original.** Each change needs a test that compares with the original, and that was seen to fail when the code was broken. Say what was not tested.
- **Port first, fix afterwards.** A deliberate difference gets its own commit, a test and a row in `CHANGES.md`. See section 3 of `HANDOFF.md`.

## Licence

No licence has been chosen yet. Until one is added, all rights are reserved by the author.
