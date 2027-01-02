# 2-worlds: worlds, cells and land (W10)

Dependencies: none that is new. Two flags of worlds and the bits that scripts change in cells are constants in `f4_world::world`, as `f4_forms` was not to be changed.

Files beyond the brief: `crates/f4-scene/src/grass/surface.rs` is `land/surface.rs` now, with what this slice adds. So there is one version of how high land is, and `grass.rs` and `grass/bed.rs` changed in a few lines to use it from there.

## What there is

| What | Where |
|---|---|
| A world with its parents: climate, water here and far away, height of land and water, map with its picture, what one may do there | `f4_world::world::Worldspace` |
| Which cell a place is in, the corners of a world, places on the map and back | `cell_at`, `corners`, `to_map`, `from_map`, `on_same_map` |
| How high one has to fly somewhere, and where one can | `highest_at`, `flight_height`, `flight_places` |
| A cell as it is now: name, water, music, sky, look, beams of light, hidden land, distance; whether one may be, wait or travel there; whose it is, and who trespasses | `f4_world::world::cell::CellNow` |
| The bits of a cell that scripts change | `CellState::set_public`, `set_public_for_now`, `set_warning`, `set_travel` |
| What is large, which squares it reaches into, and whether it is shown | `f4_world::world::large` |
| What the player saw for the local map, with saves | `f4_world::seen::SeenCells` |
| Height, normal, color and kind of ground at a place, lowest and highest point of a quarter | `f4_scene::land::surface::Surface` |

Locations, areas with enemies and borders were there already, in `f4_world::places`, and are used from here. Light and fog of rooms were there in `f4_scene::light`, and are compared now.

## For whoever uses it

- **Somebody in a cell** is the trait `Visitor`: their person, their own owner, ranks in factions, and whether the player is welcome. `f4_gameplay::factions` and `crime` have all of it. For the player, `is_trespass` only counts while crimes do.
- **The music** of the region where the player is comes in as a parameter: `places::regions::Surroundings` has it.
- **`SeenCells::look`** is for each frame with the player. Whether the map of a room is turned (a marker for north stands in it) is a parameter, as nobody reads these markers yet.
- **`SeenCells::saved` and `load`** use the types of `f4_save`. `2-save-load` keeps what a save says about it until the game is saved again. It can use these two instead, with the bit `IS_ALL_SEEN` in the flags of the cell.
- **`flight_height`** takes what one must not fly through as a function, as shapes in the sky are not there yet.
- **`f4::view::scene::from`** only looks at the parent of a world, and not at a parent of that. It also takes the climate and the water without looking whether they exist. `Worldspace` does both.
- **Large references** are off in the game if no file says otherwise (`bDisableLargeRefs`). Nothing calls them yet.

## Proof

`crates/f4-oracle/tests/worlds.rs`. The game reads the records and links them with its own `InitItemImpl`.

| Test | What it compares |
|---|---|
| `worlds_of_plugins_are_the_same` | All 13 worlds of the owner, with 200 points and 20 places of the map for each |
| `cells_of_plugins_are_the_same` | All 62,394 cells of the owner with 8 points each, and light and fog of all 1,411 rooms |
| `made_up_worlds_are_the_same` | The same for 60 made-up plugins with 5 worlds and about 120 cells each, which have what the owner's do not |
| `cells_belong_to_the_same_people` | 2,000 times somebody in a cell: whose it is, and whether they trespass |
| `people_fly_as_high` | The highest thing at a place, the height to fly at, and the places for that, in 60 made-up worlds |
| `the_same_places_were_seen` | 40 games with walks through a world and two rooms, one of them turned, with other settings: how bright the map is, and the bits for a save |
| `large_things_reach_as_far` | 20 worlds with buildings: what is large, where it reaches, and whether it is shown |
| `the_ground_is_as_high` | Height, normal, color, kind and extent of one in 8 lands of the owner at 12 places each. With `F4_ALL_LAND` set, all 43,784 lands and 506,052 places were the same (24 s in debug) |

All are bit for bit, but for the color of the sun in rooms: the game multiplies by 1/255, and the port divides.

## Decisions

- **A world takes the height of its water from where its land comes from**, and the kind of water from elsewhere. That is so in the original, and it may be a mistake there. It is kept, as what the owner's worlds look like follows from it.
- **The picture of the map never comes from a parent of the parent**, unlike all else. Kept.
- **Colors of the ground to the south and west of the middle of a world** are mixed with negative shares in the original. Kept, as it is a small difference in dust; it belongs to whoever draws that.
- **Links to something that does not exist** count as none, as after the game's `InitItemImpl`.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| The local map outdoors, once 248 of the 256 points of a square were seen | The square goes dark again but for what one sees now, as the points are forgotten and nothing asks for the mark that all was seen | It stays bright | Who explores all of a square | `a_square_stays_bright_once_enough_of_it_was_seen` in `crates/f4-world/src/seen.rs` |
| The local map in rooms, near the eastern or northern end of a section of 4,096 units | What is beyond counts as seen only once one goes there | It counts as in all other directions | Who looks at the map near such a line, which nobody sees in the room | `one_sees_beyond_all_ends_of_a_section`, the same file |
| How far a place is from a square of land to its west | Less than 0, from the wrong end | The distance | Nobody: the original only looks at a few more cells | `a_cell_knows_what_is_hidden_and_how_far_it_is` in `crates/f4-world/src/world/tests.rs` |
| Worlds that are parents of each other | Never ends | Ends after as many steps as there are worlds | Nobody: the game hangs | none |

## Not tested

- The running game, and a picture of the local map.
- `GetImageSpaceLUTData`, `TESObjectCELL::GetLandHeight` and `LoadVerticesIntoArrays` were read, not compared.
- Heights that only the world knows (`MaxHeights::at`) where the original takes the other half of a cell to the west or south: `f4_forms` has that on purpose, so worlds with such heights are left out where no cell knows better.
- Squares around the player without a record: the game makes cells for them, and the test only walks where records are.
- `flight_height` with something to avoid, against the game.
- What the game does with land whose ground does not exist (`AdjustTextureArrays`), which only mods can have: it is not ported.

