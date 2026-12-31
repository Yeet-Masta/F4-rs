# Progress

| Milestone | State |
|---|---|
| **M0** Repository, tools, ledger, first slice | Done locally. CI has not run on GitHub yet: nothing was pushed |
| **M1** `f4-core` | Done but for what needs types of later milestones, see below |
| **M2** `f4-formats` | In progress: archives, plugins, string tables, meshes, scripts, materials, textures, `f4 inspect` |

`cargo xtask ledger` prints the numbers per subsystem.

## Next slice

**M2 to M3**: what is left of `bsresource`, `fileio` and `bssystem` that files need, then `f4-forms`: the records of each type of form.

Still `todo` from M1's folders, because they need types of later milestones:

- `src/shared/formulas`: what takes weapons, actors, followers or perks (M7).
- `src/gamebryo/corelibs/nimain`: reading and writing files (M2), scene objects (M4), `NiQuatTransform` in `nianimation` (M6), and boxes fitted to points (`EigenSolveSymmetric`), whose users are not
  looked at yet.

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
- `settings`: `settings!` declares groups of them. Names, types and defaults are checked against the game where a group is used.
- `formulas`: all of `src/shared/formulas` that depends on numbers and settings only: combat, movement, locks, experience, difficulty, trade, stealing, persuasion, detection, daily routines,
  derived values, effects and spells. Each is equal to the game, bit for bit, for 10,000 random inputs and settings, and for 100,000 in release mode (`PROPTEST_CASES=100000`).
- `maths`: headings, rotations from and to angles, transforms, planes, spheres and what a camera sees. Equal to the game bit for bit, or within a tolerance that the test states where `glam` uses another
  method, for 200,000 random inputs each in release mode. The tests caught 36 of 39 planted errors; the other 3 change results by rounding at most.

Each of these tests failed for at least one planted error, the formulas for 70 of 71. The one that passed (`>=` for `>` in `Barter::price`) only matters when both results are the same price.

### M2

Tests read every such file of the owner's game, and nothing in them is left unread.

- `archive`: 504,015 files in all archives unpack to their size. Hashes of paths are equal to the game's for 100,000 random paths, and `ba2` agrees on every 40th file.
- `plugin` and `strings`: 7 plugins with about 2.19 million records, and 225 string tables in 11 languages.
- `nif`: 235,115 meshes. Each block uses exactly its size, and links, triangles and bones refer to something that is there. The test caught 6 of 7 planted errors; the seventh changes only
  what no file has, and a unit test covers it.
- `script`: 10,271 compiled scripts. The arguments of all 47 operations are equal to the table in the game.
- `material`: 9,028 materials, five of them JSON.
- `texture`: 41,595 textures have exactly the bytes that their size and format call for.
- `combined`: 69,869 shapes in six `.csg` files, without a gap between them. All 1,755,163 uses of them in meshes agree on vertices, triangles and layout. 2,328,992 entries of `.cdx`
  files: every shape exists; 90 other files that they name are not in the archives.
- `voice`, `sound`: 158,065 spoken lines and 12,364 sounds. Nothing decodes the packed samples yet.
- `face`, `body`, `terrain`: 79 face shapes, 301 emotions, 714 lists of segments, 68 of bone scales, 6 of distant terrain.
- `f4 inspect` shows what is in any of these files.

## Not tested

- CI on GitHub. The same commands pass here with Clang 21.1.8.
- What the numbers in a mesh mean: names of fields come from the original's code, and nothing draws them yet.
- Functions that need `msvcr110.dll` for their maths: see DECISIONS.md, M1.

## Questions for the owner

1. Havok: is porting what the game uses, behind a `Physics` trait, fine? Needed before M6.
2. Bethesda.net: last and off by default, or drop it?
3. Will this repository become public? It is private now. The decompilation's CC0 licence covers its contributors' work only.
4. When an object points straight up or down, the original can turn it to a wrong heading while it converts a rotation to angles. The port does it right. Is that fine, or do you want the bug kept?

## Open questions about the C++

None so far.
