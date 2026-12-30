# Progress

| Milestone | State |
|---|---|
| **M0** Repository, tools, ledger, first slice | Done locally. CI has not run on GitHub yet: nothing was pushed |
| **M1** `f4-core` | Next |

`cargo xtask ledger` prints the numbers per subsystem: 1 of 269,826 functions is ported, all others are `todo`.

## Next slice

**M1: `src/bscore/BSCRC32.cpp`** (7 functions) as `f4_core::crc`. HANDOFF.md, section 4, names the traps: reflected polynomial `0xEDB88320`, the caller gives the start value,
no final inversion, case folding on signed chars. Try the `crc` crate first.

Then, in this order, as later slices build on earlier ones:

1. `src/bscore/BSRandom*` and its folder (28 functions)
2. `src/bscore/BSStringUtilities.cpp` (6) and the `Name` type for `BSFixedString`
3. `SettingT` and the settings table. The default values of `TargetScoring` (0.1, 100, 400, 0.5) are so far only in the oracle test and belong there
4. The rest of `src/shared/formulas`, one original file at a time
5. `src/gamebryo/corelibs/nimain`: vectors, matrices and transforms, with `glam`

## Done

### M0

- Repository with submodule, porting skill, pinned nightly, CI file, `deny.toml`.
- `cargo xtask where`, `class`, `oracle`, `ledger`, `tidy`.
- Ledger with one row for each of the 269,826 functions.
- First slice: how combat AI scores a target (`f4_core::formulas::combat`). It matches the C++ bit for bit for 20,000 ordinary inputs and 20,000 of any kind
  (negative, infinite, NaN), in debug and release. The test failed for each of
  four planted errors: `abs` for `max`, a swapped setting, a changed constant, a dropped term.

## Not tested

- CI on GitHub, and with its Clang 18. The same commands pass here with Clang 21.1.8.
- Anything that needs the game's files or its executable.
- C++ files that include `windows.h` or DirectX headers: they need `F4_MSVC_ROOT`, which is not set on this machine.

## Questions for the owner

1. Where are the game files (1.10.163)? They are needed from M2 on, as a copy.
2. Havok: is porting what the game uses, behind a `Physics` trait, fine? Needed before M6.
3. Bethesda.net: last and off by default, or drop it?
4. Will this repository become public? It is private now. The decompilation's CC0 licence covers its contributors' work only.

## Open questions about the C++

None so far.
