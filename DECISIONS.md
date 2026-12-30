# Decisions

What a later session needs to know and cannot see from the code. Newest last.

## Defaults from HANDOFF.md, section 4

None has been reached yet. Tell the owner when one is: Havok (M6), Scaleform or Ruffle (M8), renderer (M4), Umbra (M4), audio (M8), Bethesda.net (M10).

## M0, 30 December 2026

- **Crates are created with their first slice.** So far `f4-core` and `f4-oracle` exist. Empty crates would only be scaffolding.
- **`xtask` has no index.** Reading all of `build/units` and the JSON lists takes 0.4 s, so each run reads them anew and nothing can go stale.
- **`cargo xtask` always builds in release mode** (`.cargo/config.toml`), because of that reading.
- **`xtask class` uses Clang, not a parser of its own.** Definitions use inheritance, templates and size expressions. Clang reads the unmodified source for
  `x86_64-pc-windows-msvc`, with Linux system headers, `xtask/headers/` for types whose size differs, and empty files for headers that are missing.
  Measured on 1,500 random files: 425 of the source's 435 own size and offset assertions hold; the other 10 are in 5 files. Known causes of wrong offsets:
  - classes listed in `clang/layouts.json` (the tool warns);
  - members that are containers of the C++ standard library, held by value;
  - members of a Windows type that `xtask/headers/windows.h` does not have: Clang leaves them out.
- **Ledger files are one per folder of `src/`**, and per subfolder for `game`, `gamebryo`, `Havok`, `lib` and `shared` (98 files). All rows start as `todo`; no bulk rule has been used.
- **`rust_path` is the path where the item is defined**, such as `f4_core::formulas::combat::TargetScoring::initial_score`, not a re-export. `xtask ledger` looks it up in the code.
  It does not see items that a macro creates; name the macro's file or module for those.
- **Oracle objects** are in `private/oracle/`. The tests link the files listed in `crates/f4-oracle/units.txt`. They are built again when the submodule moves.
- **Compare floats bit for bit first, and hide settings from the optimizer.** With a constant exponent of 0.5, release builds replace `powf` with a square root, which differs from it in the last
  bit for some inputs. The game reads its settings at run time, so tests pass them through `std::hint::black_box`.
- **Miri is not in CI yet.** The only `unsafe` code calls C++, which Miri cannot run. Add it with the first shipped crate that has `unsafe`.
- **No `#![feature]` is in use.**

## M1

- **The game itself is the main oracle.** `f4_oracle::game` maps the owner's `Fallout4.exe` into the test process and calls its functions, so code, tables, constants and settings are
  the game's own. It runs the game's 24,634 start-up functions once, but not `WinMain`: there is no window, device, file or second thread. Imports go to stand-ins in
  `imports.rs`; one that is missing ends the test with its name and caller. The heap is ours, not the game's.
- **Tests that need the executable are `#[ignore]`d.** Run them with `cargo test -- --include-ignored`. They read `private/kit/game/Fallout4.exe`, or the file in `F4_EXE`. CI cannot run
  them, so each module also has a few plain tests with known values.
- **Maths functions such as `powf` and `sin` come from Rust in that process**, not from Microsoft's `msvcr110.dll`. Results that depend on them can differ from the real game in the last bit,
  and these tests cannot see it.
- `cargo peek <address> <kind>` prints values of the game's memory after its start.
- **Clang is pinned to 21** (`CLANG` in `xtask/src/main.rs`); CI uses `ubuntu-26.04`, which has it.
- **`crc32` is 20 lines of our own.** The `crc` crate takes slices, but the game folds case and replaces letters on the way, which an iterator does without a buffer.
- **`Name` never frees its text.** The game frees a name when its last user is gone, and the next user then sets the spelling anew. Here the first spelling stays until the program ends.
  Papyrus strings are also `BSFixedString` in the game: M9 has to decide whether they become `Name`s.
- **Names whose case matters** (`BSFixedStringCS`) become plain text, and there is no wide variant.
- **A planted error has to change results.** One in `Name` did not, as the hash kept the names apart that the comparison no longer did.

## Corrections to HANDOFF.md

- Trap 4: `clang/names.json` gives names and addresses only. It does not say which inline bodies are wrong.
- `symbols` in `build/units` can give a list of addresses for one name (a string constant with several copies).
- Section 5: Clang 21.1.8 also builds the oracle objects.
