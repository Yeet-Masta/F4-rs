# 2-distant-land: what is beyond the loaded cells (R2a)

No new dependency. `lib.rs` of `f4-scene` has one line more (`pub mod distant`), which was not in the brief.

## Result

`f4_scene::distant` chooses the blocks of land, buildings and trees for a place. It reads no files and draws nothing:

- `Distant::new` takes the `.lod` of a world. The reader for that was there (`f4_formats::terrain`), so there is no `lod_settings.rs`.
- `Distant::update` goes on by a frame. It gets the place, the loaded cells, what can be seen, and a function that says whether a file is missing, waiting or ready.
- `Distant::wanted` lists the files to load or to keep. `Distant::blocks` lists what to draw, with how much of it while it fades.
- `Block::path` gives the file. `.btr` and `.bto` are meshes that `Nif::read` reads already.
- `read_trees` and `read_tree_looks` read `.btt` and `.lst`.

How the original chooses, in short:

- A world is a square that is divided into four, again and again. Squares of 32, 16, 8 and 4 cells have blocks.
- Land is divided if one is nearer than 0.75 times the distance from the middle of the square to its corner (`fSplitDistanceMult`).
- Buildings have fixed distances for each size (`fBlockLevel0Distance` and so on), times a factor of the world and one of the region. Beyond `fBlockMaximumDistance` there are none.
- Whatever touches the loaded cells is divided down to 4 cells.
- In each frame, one of the squares of 32 cells is looked at, in the Commonwealth one of 64. If other cells are loaded, all buildings are looked at.
- Four small blocks take the place of a large one only when the files of all of them are loaded. Land changes at once, buildings fade for a second.

## What drawing needs (the next slice)

- **Land (`.btr`)** has its corner at 0: move it to the south-western corner of its square. The shape `Land` is the ground, `WATER` the water.
- **Buildings (`.bto`)** are where they belong in the world already.
- **Leave out of land** all that is inside of `LoadedCells::bounds`. The original gives that rectangle to the shader (`BSShaderManager::SetLoadedRange`).
- **Leave out of buildings** the group of triangles of a cell, in the order of `Square::cells`, if the real cell is attached, its combined meshes are there and the time for which they fade in is over (`TESObjectCELL::QReadyToHideLOD`). While a loading screen is shown, attached is enough. Only blocks of 4 cells have such groups, and fewer than 16 if the last cells are empty.
- **Leave out of water** the group of a cell that is loaded and whose precomputed visibility is in use.
- **Hide a shape** of a `.bto` if `needed_reference` names a reference that is disabled.
- **Fading** is a pattern of points on the screen. The one that disappears has the inverted pattern (`ShownBlock::is_appearing`).
- Blocks with `is_seen: false` are loaded, but not drawn.
- `Sight::Everything` is for rooms, and for a camera more than `fCameraAboveMaxHeightThreshold` (2048) above the highest thing at that place, except for the free camera. `GetMaxHeightAtPoint` of a cell is not ported.
- Whoever loads the files calls `Distant::hurry` when one with land or trees is ready.

## Proof

`crates/f4-oracle/tests/distant.rs`, all ignored, as they need the game:

| Test | What it compares |
|---|---|
| `ways_through_the_commonwealth_show_the_same_blocks` | 6 ways of 1,500 frames, with journeys, rooms, and files that take up to 30 frames. In each frame, the game's own `BGSTerrainManager::Update` shows the same blocks at the same sizes, equally faded, to the last bit. The files are those that the archives have |
| `missing_files_leave_the_same_blocks` | 40 ways of 500 frames in a made-up world where up to 70 % of the files are missing, half of them with other settings |
| `cells_know_the_same_blocks_to_be_visible` | 30 such ways where cells know what can be seen, 20 of them in the world of Diamond City |
| `files_have_the_same_names` | The paths that the game writes |
| `groups_of_triangles_are_of_the_same_cells` | The order of cells in a block |
| `looks_of_trees_are_the_same`, `trees_are_in_the_same_places` | 50 made-up files each, read by the game |
| `every_block_has_its_place_and_groups_for_its_cells` | All 8,271 `.btr` and 802 `.bto`, with those of the add-ons: read completely, with the name that we look for. All 121,832 triangles of water are in the cell of their group, and 91 % of those of buildings; the rest belongs to objects that reach into the next cell |

Of the game, only what is outside of the choice is replaced: loading, attaching, the scene, and looking up cells. Cells and the world are the game's own objects. The files are the same table for both sides.
Two functions of the game are replaced by repaired ones, for the changes below. **Before these repairs, the ways agreed with the unchanged game**: commit "Compare distant blocks with the game on ways with missing files and hidden squares".

### Planted errors

31, one at a time. 30 were found by these tests. Not found: `wanted` without the files that are still to come. `it_lists_all_files_that_it_needs` in `distant.rs` finds it now.

## Not tested

- The running game, and a picture of any of this. Nothing draws it yet.
- Which triangles the game hides at which moment. Only the order of cells was compared, and the conditions above were read.
- Real `.btt` and `.lst` with something in them: no world of the owner's files has any. Mods can.
- The unusual case that `uGridsToLoad` is an even number.
- Loading screens: the original throws away blocks before it loads others. `Distant` does not, and keeps them until the new ones are there.
- How long `update` takes. It was not measured.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Large and small blocks of buildings in the same place | If one goes away from a divided square and comes back, a block of 32 cells can stay together with one of 16 inside of it | The square counts as empty once it is left, and only one of them is there | Everybody, far away: flickering surfaces | `blocks_never_stay_in_the_same_place` in `crates/f4-scene/src/distant.rs` |
| Blocks of buildings that disappear | Begin anew whenever the game looks at them, and then fade faster each time. With more than 60 frames in a second they blink | Fade once | Players with high frame rates | `a_block_fades_once`, same file |
| A block of buildings that is there already and is asked for a second time | Disappears and fades in again | Stays | Rarely anybody | `missing_files_leave_the_same_blocks` in `crates/f4-oracle/tests/distant.rs` |
| A missing file of land | The list of what waits for files gets another entry whenever the game looks, without end | One entry | Worlds of mods with missing files: the game gets slower | The same |

## Ledger

95 rows, by `cargo xtask mark -` with these lines:

```text
ported	f4_scene::distant::Distant::new crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c0ec0 0x1407c7070
ported	f4_scene::distant::Distant::update crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c1800 0x1407c3b80
ported	f4_scene::distant::Distant::hurry crates/f4-oracle/tests/distant.rs::missing_files_leave_the_same_blocks	0x1407c1fe0 0x1407c6070 0x1407c62c0
ported	f4_scene::distant::Distant::look_at crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c51b0
ported	f4_scene::distant::squares::Squares::add crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c4e50 0x1407c7110
ported	f4_scene::distant::changes::Layer::fade crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c2390 0x1407c5c20
ported	f4_scene::distant::changes::Layer::end crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c5ad0 0x1407c7ef0
ported	f4_scene::distant::changes::Layer::leave crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c5bc0 0x1407c5d30 0x1407c5f20
ported	f4_scene::distant::changes::Layer::update crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c5470 0x1407c5600
ported	f4_scene::distant::changes::Layer::should_divide crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c7210 0x1407c72f0
ported	f4_scene::distant::changes::Layer::ask_for crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c91a0 0x1407c9330 0x1407c96b0 0x1407c8870 0x1407c8ee0 0x1407ca8d0 0x1407ca8e0 0x1407ca8f0 0x1407ca900 0x1407ca910 0x1407ca920
ported	f4_scene::distant::changes::Layer::divide crates/f4-oracle/tests/distant.rs::missing_files_leave_the_same_blocks	0x1407c8530 0x1407c8b00
ported	f4_scene::distant::changes::Layer::is_ready crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c8600 0x1407c88d0 0x1407c8a00 0x1407c8c10 0x1407c8f40 0x1407c9080
ported	f4_scene::distant::changes::Layer::make crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c8680 0x1407c8900 0x1407c8a30 0x1407c8cb0 0x1407c8f70 0x1407c90b0
ported	f4_scene::distant::changes::Layer::fits crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407ca6b0 0x1407ca6d0 0x1407ca730 0x1407ca790 0x1407ca7b0 0x1407ca800
ported	f4_scene::distant::changes::Layer::finish crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c91c0 0x1407c8780 0x1407c8980 0x1407c8de0 0x1407c9000 0x1407ca690 0x1407ca6a0
ported	f4_scene::distant::trees::Trees::update crates/f4-oracle/tests/distant.rs::missing_files_leave_the_same_blocks	0x1407c5790
ported	f4_scene::distant::LoadedCells::touch crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c5fa0
ported	f4_scene::distant::Square::distance_squared crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c8090
ported	f4_scene::distant::Square::cells crates/f4-oracle/tests/distant.rs::groups_of_triangles_are_of_the_same_cells	0x1407c7720
ported	f4_scene::distant::Sight::is_seen_around crates/f4-oracle/tests/distant.rs::cells_know_the_same_blocks_to_be_visible	0x1407c7450
ported	f4_scene::distant::is_seen crates/f4-oracle/tests/distant.rs::cells_know_the_same_blocks_to_be_visible	0x1407cb2f0
ported	f4_scene::distant::Block::path crates/f4-oracle/tests/distant.rs::files_have_the_same_names	0x1407caae0 0x1407cac40 0x1407cad10
ported	f4_scene::distant::tree_files::read_trees crates/f4-oracle/tests/distant.rs::trees_are_in_the_same_places	0x1407b04b0
ported	f4_scene::distant::tree_files::read_tree_looks crates/f4-oracle/tests/distant.rs::looks_of_trees_are_the_same	0x1407b0670
generated		0x1407c9ad0 0x1407c9b30 0x1407c9b90 0x1407c9bf0 0x1407c9c50 0x1407c9cb0 0x1407c45c0 0x1407c4cc0 0x1407c9f40 0x1407c9fc0 0x1407ca040 0x1407ca0e0 0x1407ca160 0x1407ca1f0 0x1407ca3c0 0x1407ca420 0x1407ca480 0x1407ca4e0 0x1407ca540 0x1407ca5a0 0x1407ca5f0 0x142a67840
dropped	memory for the squares; `Vec` does its work	0x1407c3940 0x1407c39e0 0x1407c2db0
```

Still `todo` in `shared-distantterrain`: the tables of files and how they are loaded (most of the 494), attaching and drawing, which groups of triangles are hidden, blocks for the map, and culling by the camera.

## For DECISIONS.md

- **The game is repaired in the test, too**, so that the comparison goes on after a change: `start_fade` and `can_appear` in the test stand for the original's functions with the same repair.
- **The caller loads files.** `Distant` only asks about them, so it has no handles, and a test can decide when a file is there.
- **Readers of `.btt` and `.lst` are in `f4_scene::distant`**, as the brief gave no other file in `f4-formats`. They belong there, for example into `terrain.rs`. Then `f4 inspect` can show them, and `lst` can move from `LATER` to `READ` in `tests/kinds.rs`.

## Slices that should follow

1. R2b: load and draw the blocks, with the list above and the shaders `DISTANT_LAND_BLEND`.
2. Culling of blocks by the camera (`RecomputeQuickCullData`, `CheckNodeIntersectsViewFrustum2D`), if the general one is not enough.
3. `SetMapMode` and `LoadMapData`: find out first whether the game still uses them. `WorldCameraMode` calls them.
