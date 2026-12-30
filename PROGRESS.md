# Progress

| Milestone | State |
|---|---|
| **M0** Repository, tools, ledger, first slice | Done locally. CI has not run on GitHub yet: nothing was pushed |
| **M1** `f4-core` | In progress: checksum, random numbers, names, text |

`cargo xtask ledger` prints the numbers per subsystem.

## Next slice

**M1: `SettingT` and the settings table.** Check all names and defaults against the game. The default values of `TargetScoring` (0.1, 100, 400, 0.5) are so far only in the oracle test and
belong there.

Then:

1. The rest of `src/shared/formulas`, one original file at a time
2. `src/gamebryo/corelibs/nimain`: vectors, matrices and transforms, with `glam`

## Done

### M0

- Repository with submodule, porting skill, pinned nightly, CI file, `deny.toml`.
- `cargo xtask where`, `class`, `oracle`, `ledger`, `tidy`.
- Ledger with one row for each of the 269,826 functions.
- First slice: how combat AI scores a target (`f4_core::formulas::combat`). It matches the C++ bit for bit for 20,000 ordinary inputs and 20,000 of any kind
  (negative, infinite, NaN), in debug and release. The test failed for each of
  four planted errors: `abs` for `max`, a swapped setting, a changed constant, a dropped term.

### M1

- `crc`: equal to the game for text in all case modes, text with a replacement table, bytes and numbers.
- `random`: equal to the game over sequences of 1,500 mixed draws from 40 seeds.
- `name`: the same names are equal and have the same spelling as in the game.
- `text`: white space and trimming.

Each of these tests failed for at least one planted error.

## Not tested

- CI on GitHub. The same commands pass here with Clang 21.1.8.
- The game's `Data` folder: nothing reads them yet.
- Functions that need `msvcr110.dll` for their maths: see DECISIONS.md, M1.

## Questions for the owner

1. Havok: is porting what the game uses, behind a `Physics` trait, fine? Needed before M6.
2. Bethesda.net: last and off by default, or drop it?
3. Will this repository become public? It is private now. The decompilation's CC0 licence covers its contributors' work only.

## Open questions about the C++

None so far.
