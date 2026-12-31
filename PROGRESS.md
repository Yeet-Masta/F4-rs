# Progress

| Milestone | State |
|---|---|
| **M0** Repository, tools, ledger, first slice | Done locally. CI has not run on GitHub yet: nothing was pushed |
| **M1** `f4-core` | Done but for what needs types of later milestones, see below |
| **M2** `f4-formats` | Done but for formats that wait for later milestones, see `DECISIONS.md` |
| **M3** `f4-forms` | Begun: load order, the store of all forms, and 11 of about 130 types of records. File lookup (`f4-platform`) is there too |

`cargo xtask ledger` prints the numbers per subsystem.

## Next slice

**M3**: actor values, conditions and scripts' properties, which many forms have, then the records of the other types. What is left of `bsresource`, `fileio` and `bssystem` (caches, reading in the background) comes when something needs it.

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

### M3, begun

- `load_order`: sorting by masters and the conversion of form numbers are equal to the game's for random plugins. The owner's seven load in the expected order. The rest of the order (times of files,
  `Plugins.txt`, `Fallout4.ccc`) follows the original's code and has unit tests only. The tests caught 6 of 6 planted errors.
- `files`: 502,020 files of the owner's archives are found; for 1,880 that add-ons replace, the contents are the last add-on's. Which copy wins, and loose files, are tested with small made-up archives.
  Tests caught 7 of 7 planted errors.

- `store`: settings (`GMST`) and `GLOB`, `KYWD`, `LCRT`, `AACT`, `AORU`, `FLST`, `OTFT`, `RELA`, `TRNS`, `VTYP`. All 11,037 forms of these ten types load from the owner's seven plugins, with no field unread,
  and are those of the last plugin that has them. For seven of the types the values are equal to what the game's own `Load` makes of the same records and changed ones, 22,633 in all. Of 13 planted
  errors the tests at first missed five; they catch all of them now.

## Not tested

- Against the game: what `KYWD`, `LCRT`, `AACT` and `GMST` mean, as the game keeps that outside the form. Resolving links and replacing forms are not compared with the game either.
- Load order and file lookup against a running game, or with the owner's mods: there are none.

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
