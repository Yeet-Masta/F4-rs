# 1-umbra: what the camera cannot see (R3a)

No new dependency. Besides the brief's game files (`exe plugins base meshes`), `dlc` was used for the maps of the add-ons and `pdb` for names.

## Result

- **`f4_formats::visibility::VisibilityMap::read`** reads the editor's visibility data (`.uvd`): boxes of space (tiles) with more or less detail, the parts of empty space in them (cells), the openings between those, doors, objects with the distances from which they are shown, rooms and the ways between them, and what is at the sides of a map to join it with others.
- **`f4_render::visibility::Visible::new`** says which objects of such a map a camera can see. `Visible::sees` says the same of any box, for what the map does not know: people, and things that were moved.
- Nothing uses it yet. Joining it to `f4 view` is the next slice.

## How objects are numbered

`ObjectId` has what the game does with an ID. The highest byte says what it is:

| Highest byte | Is | Found by |
|---|---|---|
| 0 | An object that the first plugin places | Its form ID |
| 0xfd | A combined mesh | Column and row of its exterior cell, modulo 32, and its number there |
| Any other | An object that another plugin places | The lower 24 bits, in all plugins: the map does not say which one |

Doors have 0xfe and the lower 24 bits. A door that is open lets one see through. Whoever joins this to the cells has to ask each door, and has to ask again when one opens.

## Proof

`crates/f4-oracle/tests/visibility.rs`, all ignored as they need the executable or the archives:

- **B, `every_map_can_be_read`:** all 1,422 maps (966 of the base game, the rest of add-ons) are read without an unread byte, and their checksums are right. Numbers that are in a file twice are compared.
- **C1, `nothing_that_the_game_sees_is_missing`:** the game's own library looks at the same maps with the same cameras. 8,000 looks in 200 cells: no object that it sees is missing, and the list is the same in 7,416. It sees 559,685 of 8,348,970 objects, we 561,977 (0.4 % more). Of 159,900 boxes, each asked of both, none that it sees is missing, and we see 231 more.
  Cameras are anywhere in the empty space, turned in any way, half of them with other settings than the game's own, with doors open and closed by chance.
- **Once, not in the repository:** the same with 1,146 cells and four other starts of the random numbers, 137,520 looks and 1.37 million boxes. Nothing was missing, and we saw 0.6 % more objects.
- **`only_a_lack_of_room_makes_the_game_see_more`**: see below.
- Without the game: 9 tests of the reader with a map that was made by hand, in which each byte is damaged in turn, and 11 of the query, 8 of them mostly with two rooms whose lines of sight one can work out on paper.

**Speed**, in release on one thread of the machine that ran the tests: 0.41 ms for all four quarters, where the game's library takes 0.19 ms. The quarters do not depend on each other, so they could run side by side.

**Planted errors:** 39, one at a time, in the reader, the query and the tests. 31 were found at once, and 4 more after tests were added for them: a camera right before a plane, openings with several doors, tiles before the nearest plane of the view, and the least distance of objects. 2 turned out to change nothing but the order of work.
**2 are still not found by the tests here**, as what they break is rare:

- leaving out the tile with less detail when the camera is exactly at the distance where the game could take either
- leaving out that one sees at least as far as to where the view begins (`Eye::farthest`), which matters for things that move right at the camera if it is tilted. It was found by a comparison of the depths pixel by pixel, which is not in the repository.

## What the original does, and what was decided

1. **The library runs out of room.** It draws into 1,024 pieces of 32 bytes. A look through many openings needs more (1,850 was the most seen), and then it takes cells as seen in the whole picture. It sees objects behind walls then, which costs time and is never visible. We have no such limit. This happened in 2 of 275,000 looks.
   The comparison gives the library more room, so that it does not depend on which cells come up. `only_a_lack_of_room_makes_the_game_see_more` shows with one camera that it sees 81 objects more than we do as it is, and none more with enough room.
2. **A camera in a wall.** The library finds no cell then, and sees nothing or reports an error. In the game everything that the map knows would be gone. `Visible::new` gives nothing instead, which means that all has to be drawn. That was decided by the rule that we may see more, but not less.
3. **One look is four.** The game asks for each quarter of the picture on a thread of its own, and puts the answers together. What is seen differs a little from asking once, because openings are drawn larger than they are. We ask for four quarters too, one after another.
4. **Where we see more.** The library divides by an estimate of the processor, and computes with places in the world, which have few digits after the point far from the middle. We divide exactly and count from the camera. So that nothing gets lost, all shapes are larger by what the original can be off. At ties, such as a camera on a plane, we take both sides.
5. **A mistake of the library** is not copied: when it makes a box smaller at the sides of the view, it mixes up which sides it has to look at, and the box can get too small. We leave boxes whole.
6. **Left out** is what the game never asks for: the library's own ray tracer, pictures to find errors with, ways through rooms, lines and regions, and writing maps.

## Not tested, not known

- Nothing was compared with the running game, only with its library, called as the C++ of `BSPrecomputedVisibility` does it. Its two special cases were tried among the settings: the leeway of 18 that it takes for a power armor, and looking from the near side of the view, as in dialogues.
- `unknown_lengths` of a door between rooms are two lengths that neither the game nor the library reads.
- Whether a mod has maps of another version. The library refuses them, and so does the reader, with an error that says so.
- Rooms, passages and borders are read and checked against themselves, but no function of the game was compared for them, as only joining uses them.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A camera in a wall, where the visibility data of a cell has nothing | Sees none of the objects that the data knows | Sees all of them | Who looks from a free camera that went through a wall | `nothing_is_known_from_within_a_wall` in `crates/f4-render/src/visibility/tests.rs` |
| Cells with many openings in view | Runs out of memory for its pictures, and draws things behind walls | Draws only what can be seen | Nobody | `only_a_lack_of_room_makes_the_game_see_more` in `crates/f4-oracle/tests/visibility.rs` |
| How exactly visibility is computed | Estimates when it divides | Divides exactly, and takes what the original could be off as seen | Nobody: about 0.5 % more objects are drawn, all of them behind something | `nothing_that_the_game_sees_is_missing` in `crates/f4-oracle/tests/visibility.rs` |

## Ledger

`cargo xtask mark -` with 358 lines: of 503 `todo` rows of `Umbra`, 84 are `ported`, 17 `generated`, 7 `crate` (glam), 250 `dropped`, and **145 stay `todo`**.

- **Bulk rule for 205 of the dropped ones**, "nothing that the game calls leads to it": the calls were followed by disassembly from every function of `BSPrecomputedVisibility`, through the library and tables of functions. The rest is named only by functions that nothing refers to, or by the lists that Windows uses after an exception. All functions that seem to refer to one of them were disassembled too, and each of those is dead itself.
- The other 45 have reasons of their own: the ray tracer (17), pictures to find errors with (10), the library's memory (9), loading parts of a map on demand (5), and four single ones.

What stays `todo`: 121 functions that only joining maps needs (`TomeCollection`, `RuntimeTomeGenerator`), and 24 for shadows (`queryStaticShadowCasters`, `ShadowCullerExt`, `ReceiverMask`).

## Slices that should follow

1. **Join it to `f4 view`** for interiors, which have one map each: `ObjectId` to references and combined meshes, doors by whether they are open, `Visible::sees` for everything that moves. Everything that the map does not name has to be asked as a box.
2. **Join the maps of exterior cells** (`TomeCollection::build`). The game does that when cells are loaded, and only asks the joined one. The reader has all that it needs: `Tile::borders`, `Tile::coarse_cells`, `VisibilityMap::rooms`.
3. **Which objects throw shadows into what one sees** (`queryStaticShadowCasters`, `buildMaskShadowCuller`).
4. `uvd` can move from `LATER` to `READ` in `crates/f4-oracle/tests/kinds.rs`, which was not among the files of this task.
