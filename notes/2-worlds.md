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
| `large_things_reach_as_far` | 30 worlds with buildings: what is large, where it reaches, and whether it is shown |
| `made_up_ground_is_as_high` | The same as the next one for 300 made-up lands with steep hills and many layers |
| `the_ground_is_as_high` | Height, normal, color, kind and extent of one in 8 lands of the owner at 12 places each. With `F4_ALL_LAND` set, all 43,784 lands and about 506,000 places were the same (24 s in debug) |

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
- `flight_height` with something to avoid, and `on_same_map`, against the game.
- What the game does with land whose ground does not exist (`AdjustTextureArrays`), which only mods can have: it is not ported.

## Planted errors

31, one at a time, in both crates, with the tests against the game. 27 were found at once. Of the other four:

- Two are found since the tests know more: a place that is exactly as high as allowed, and squares without a record into which something large reaches.
- Two change nothing, as far as could be worked out: rounding a place in a room before or after the sections are moved by half of one, and taking a layer of the ground if there is exactly as much of what is below. With two layers, no amounts give that.

## Review with the skill rust-port

Categories: `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `trait-`, `num-`, `coll-`, `test-`, `unsafe-`, `doc-`, `lint-`, `anti-`. Repaired: loops over squares whose number came from a distance (`num-overflow-explicit`), which go over the cells of the world now; a getter for the owner that forgot the record; a glob import in tests; a test with ten ideas.
Left aside: `coll-map-choice`, as the two `HashMap`s in `seen.rs` and those in `large.rs` are only asked by key, or changed in all entries alike. `num-cast-try-from` for squares as `i16`: the original keeps that much of the numbers.

## Ledger

155 rows, by `cargo xtask mark -` with the lines at the end: 139 of the 387 that were open in slices 14 and 17, nine of large references (slice 13), two of extra data, and five of `SeenData`. What is read only from the loaded world or drawn stays open, as listed below.

## Not done: slices that should follow

1. **Doors and arrival** (about 15 rows): doors that lead away from a cell, those near a place and those of the local map, a random one, and where one comes out with `coc` (`DetermineCOCPlacement`). They need only `References` and `Cells::contents`. Also the markers on the map: `Worldspace::on_same_map` says in which worlds they are.
2. **The local map** (39 rows): its camera, its picture, and the dark parts, for which `SeenCells::brightness` is there. It needs the renderer and the Pip-Boy.
3. **The height of water at a place** (`GetWaterHeight`): `CellNow::water_height` is there, and what is missing are placed waters, which need shapes.
4. **The cell of the sky** (9 rows), which large references go into, with its number in saves. `LargeReferences::hold` and `let_go` say when.
5. **Turned maps**: read the marker for north of a room (`0x3`), for `SeenCells::look`, the compass and the local map.
6. **Light and fog of rooms that scripts change** (`Cell.SetFogColor`, `SetFogPlanes`, `SetFogPower`). `CellState` has no light yet.
7. **Grass that comes and goes, trees and plants that one picks** (`BGSGrassManager`, `TESFlora`, `TESObjectTREE`; 85 rows). `f4::view::far` does a part of the first.
8. **Portals and multibounds of a world, landing places (`FindClosestLandingZone`), and land with ground that does not exist.**

Large references in the running game also need `HandleCellAttachDetach`, `PromoteLargeRefsForCell` and `DemoteLargeRefsForCell`, which show and hide models. They were read, and stay open.

## Commands for the ledger

```text
ported	f4_world::world::Worldspace::climate crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493020
ported	f4_world::world::Worldspace::water crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493910
ported	f4_world::world::Worldspace::far_water crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493970
ported	f4_world::world::Worldspace::land_height crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x1404933b0
ported	f4_world::world::Worldspace::water_height crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493400
ported	f4_world::world::Worldspace::allows_travel crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493160
ported	f4_world::world::Worldspace::allows_waiting crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x1404931a0
ported	f4_world::world::Worldspace::has_far_water crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x1404932b0
ported	f4_world::world::Worldspace::has_sky crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493330
ported	f4_world::world::Worldspace::has_grass crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493370
ported	f4_world::world::Worldspace::map crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493610
ported	f4_world::world::Worldspace::map_image crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493690
ported	f4_world::world::Worldspace::is_on_map crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140493650
ported	f4_world::world::Worldspace::to_map crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x1404936d0
ported	f4_world::world::Worldspace::corners crates/f4-oracle/tests/worlds.rs::made_up_worlds_are_the_same	0x140492e90 0x140492f00
ported	f4_world::world::Worldspace::cell_at crates/f4-oracle/tests/worlds.rs::worlds_of_plugins_are_the_same	0x140493df0
ported	f4_world::places::square_at crates/f4-oracle/tests/worlds.rs::worlds_of_plugins_are_the_same	0x140493d80
ported	f4_world::world::Worldspace::highest_at crates/f4-oracle/tests/worlds.rs::people_fly_as_high	0x1403b6930
ported	f4_world::world::Worldspace::flight_height crates/f4-oracle/tests/worlds.rs::people_fly_as_high	0x1404974f0
ported	f4_world::world::Worldspace::flight_places crates/f4-oracle/tests/worlds.rs::people_fly_as_high	0x1404976f0 0x1403b6a10
ported	f4_world::world::cell::CellNow::name crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403af3f0
ported	f4_world::world::cell::CellNow::description crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403afa20 0x140490a90
ported	f4_world::world::cell::CellNow::water_height crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b4d40
ported	f4_world::world::cell::CellNow::water crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b53d0
ported	f4_world::world::cell::CellNow::music crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b50f0 0x1404939d0
ported	f4_world::world::cell::CellNow::sky_region crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5240
ported	f4_world::world::cell::CellNow::image_space crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5280
ported	f4_world::world::cell::CellNow::image_space untested: the same choice as for the numbers of the look, in front of another part of the record	0x1403b5300
ported	f4_world::world::cell::CellNow::god_rays crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5390
ported	f4_world::world::cell::CellNow::is_public crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b55c0
ported	f4_world::world::cell::CellNow::allows_waiting crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5690
ported	f4_world::world::cell::CellNow::allows_travel crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b56f0
ported	f4_world::world::cell::CellState::set_public crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5560
ported	f4_world::world::cell::CellState::set_public_for_now crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5590
ported	f4_world::world::cell::CellState::set_warning crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b55f0
ported	f4_world::world::cell::CellState::set_travel crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b5740
ported	f4_world::world::cell::CellNow::land_shown_at crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b58e0
ported	f4_world::world::cell::CellNow::distance crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403bc8e0
ported	f4_world::world::cell::CellNow::contains crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403bce30
ported	f4_forms::cell::Cell::position crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b1040 0x1403b1060 0x1403b1080 0x1403b10b0 0x1403b10d0 0x1403b10f0
ported	f4_scene::light::room crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b01c0 0x1403b0270 0x1403b02e0 0x1403b1160
ported	f4_scene::light::fog crates/f4-oracle/tests/worlds.rs::cells_of_plugins_are_the_same	0x1403b0b00 0x1403b0b70 0x1403b0be0 0x1403b0c50 0x1403b0cc0 0x1403b0d30 0x1403b0da0 0x1403b0e10 0x1403b0e80
ported	f4_world::world::cell::CellNow::belongs_to crates/f4-oracle/tests/worlds.rs::cells_belong_to_the_same_people	0x1403af7b0 0x1403af8e0 0x1403af940
ported	f4_world::world::cell::CellNow::is_trespass crates/f4-oracle/tests/worlds.rs::cells_belong_to_the_same_people	0x1403af860
ported	f4_world::seen::SeenCells::look crates/f4-oracle/tests/worlds.rs::the_same_places_were_seen	0x1403c10f0 0x1403c13f0 0x1403c19d0 0x140d56cd0 0x140d56e80
ported	f4_world::seen::SeenCells::brightness crates/f4-oracle/tests/worlds.rs::the_same_places_were_seen	0x1403c1b20 0x140d56bc0 0x140d56f90
generated		0x140d56b70 0x140d57110 0x142aa3b20 0x140374600 0x140374640
ported	f4_world::world::large::Largeness::is_large crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x140374f70
ported	f4_world::world::large::LargeReferences::add crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x1403749a0 0x140374de0
ported	f4_world::world::large::LargeReferences::remove crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x140374be0
ported	f4_world::world::large::LargeReferences::is_shown crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x140375030
ported	f4_world::world::large::LargeReferences::hold crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x1400897f0
ported	f4_world::world::large::LargeReferences::let_go crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x140089910
ported	f4_scene::land::surface::Surface::height_at crates/f4-oracle/tests/worlds.rs::the_ground_is_as_high	0x1403a37e0 0x1403a3930 0x1403a2390 0x1403a0730 0x1403a0790
ported	f4_scene::land::surface::Surface::height_at untested: it only hands on to the land, or says that there is none	0x1403b4b60
ported	f4_scene::land::surface::Surface::normal_near crates/f4-oracle/tests/worlds.rs::the_ground_is_as_high	0x1403a5350 0x1403a53c0 0x1403a6f20
ported	f4_scene::land::surface::Surface::color_at crates/f4-oracle/tests/worlds.rs::the_ground_is_as_high	0x1403a3d00 0x1403a4560
ported	f4_scene::land::surface::Surface::kind_at crates/f4-oracle/tests/worlds.rs::the_ground_is_as_high	0x14039d760 0x14039d7b0 0x1403a6e40
ported	f4_scene::land::surface::Surface::extent crates/f4-oracle/tests/worlds.rs::the_ground_is_as_high	0x1403a3ab0
ported	f4_scene::land::lowest crates/f4-oracle/tests/worlds.rs::the_ground_is_as_high	0x1403a3b70
ported	f4_scene::land::surface::Surface::at crates/f4-oracle/tests/grass.rs::the_same_grass_grows_in_real_cells	0x1403a4750
ported	f4_forms::land::Land untested: reads the same fields as Load, which record_values compares	0x1403a09e0
dropped	returns at once, and does nothing	0x1403b8b50 0x1403b8b80 0x1403a8020
dropped	a square without a record is named by its place, and has no object	0x1403b1120
dropped	the heights of a world stay in memory with its record	0x140497150 0x1404972a0 0x140497300
dropped	the field of the record is read where it is needed	0x1404935e0 0x140495a00 0x1403b4bb0
dropped	CellRecords finds all cells when the plugins are loaded, so nobody looks for their places in a file	0x140491ef0 0x140492160 0x140492270 0x140492370 0x1404924d0 0x140492d60 0x1404981f0 0x1404982b0 0x140498410 0x14049e420
dropped	loaded land is a value, and there is no pool of it	0x1403a7ad0 0x1403a7be0 0x1403a61c0 0x1403a7850
generated		0x1403a7d70 0x1403a7e40 0x14039c4c0 0x1403a9ee0 0x1403aa2c0 0x1403aa540
crate	half	0x1403aa990
dropped	only an editor writes plugins	0x14039d030 0x14039d0a0
ported	f4_forms::landscape::Grass untested: a getter of a field that record_values compares	0x14031afd0 0x14031afe0 0x14031aff0 0x14031b000 0x14031b030 0x14031b040 0x14031b060 0x14031b070 0x14031b090 0x14031b0d0 0x14031b0e0 0x14031b0f0 0x14031b100 0x14031b110
dropped	the game never asks for a bag with lost items: the question whether one is needed always says no	0x1403bd5e0 0x1403bd270 0x1403bd370 0x1403bd4b0
```
