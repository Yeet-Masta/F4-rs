# 2-far-draw: grass, and what is far away (R2b)

The branches `2-grass` and `2-distant-land` are merged in. No new dependency from outside: `f4-oracle` has `half` among its dependencies for tests now, which the workspace has already. That is one line each of its `Cargo.toml` and of `Cargo.lock`.

Small changes outside of the files of the brief, each needed to draw this:

- `f4-forms`: `World::HAS_NO_FAR_WATER`.
- `f4-scene`: new `grass/gusts.rs` and `distant/groups.rs`, with their lines in `grass.rs` and `distant.rs`.
- `f4-render`: `mesh.rs`, `camera.rs`, `resources.rs`, `surface.rs`, `water_pass.rs`, and a few lines in `effect_pass/draw.rs` and `forward_pass/draw.rs`.
- Tests: `drawing/far.rs`, and more cases in `surfaces.rs` and `layers/water.rs`.

## Result

`f4 view` and `f4 walk` show grass around the camera, and land, buildings and water to the horizon.

- **Loading** is done by two threads (`view/far/loader.rs`), which read files, make meshes and textures, and let grass grow. Each picture takes at most four finished things. `f4 view` waits until all is there.
- **Distant land** sinks by 230 where cells are loaded, in the game's own shader, and so lies below the real land. Its constants change with the camera, in buffers that all blocks share.
- **Buildings far away** lose the groups of triangles of loaded cells. Blocks that take each other's place fade with opposite patterns, so that the picture has no holes.
- **Water far away** is one draw, with what it mirrors of the sky.
- **Grass** is one instanced draw for each patch that the camera sees, up to the distance where all of it has faded. The wind of the weather moves it.

## Proof

| Test | What it shows |
|---|---|
| `far_draw` `grass_gets_the_same_numbers` | The constants of grass are those of the game's `SetupGeometry`, for random winds, times, distances, walkers and cameras |
| `far_draw` `distant_land_gets_the_same_numbers` | Those of distant land, by `SetLoadedRange` and `SetupTechnique` |
| `far_draw` `weather_has_the_same_gusts` | The wind of a weather, by `Sky::UpdateWind` |
| `far_draw` `cameras_see_the_same_patches` | Which patches are seen, by `CullGroups`, for 20,000 cameras and boxes |
| `surfaces` `constants_match` | Now with distant land too |
| `layers`, tests of water | Number of the shader, constants and states of distant water |
| `drawing` `grass_fades_with_the_distance`, `wind_bends_grass` | Made-up plants on `llvmpipe`: near ones are whole, far ones gone, and wind moves only their upper corners |
| `drawing` `real_land_hides_distant_land` | Each half of distant land is seen exactly if no cells are loaded there. Spots repeat |
| `drawing` `blocks_that_change_places_fill_the_picture` | Each pixel has one of the two blocks, never both or none |
| `drawing` `distant_water_mirrors_the_sky` | Water has the computed color and marks nothing |

Tests without the game: groups of triangles and broken groups, gusts, patches, and which cells count for what one can see.

**Planted errors**: 21, one at a time. 18 were found at once. Three were missed at first: the sampler of spots that repeat, the shine of distant land, and the pattern of what disappears. The tests now find them.

**Looked at** (pictures stay out of the repository): Sanctuary from the street, from above and from the east; cell 0000D861, which has the most grass of those sampled; and `f4 walk` there in a virtual display, where grass moves and blocks fade in.

## Draws and time

Release build on the cloud machine with 4 cores. `llvmpipe` draws on the processor, so a whole picture says little about a graphics card.

| | Sanctuary, east | 0000D861 |
|---|---|---|
| Parts of blocks | 41 | 27 |
| Grass: sorts, draws, plants | 12, 52, 6,824 | 2, 24, 20,354 |
| A whole picture of 1280 by 720, with and without all this | 1.17 s and 1.02 s | 1.15 s and 0.60 to 0.70 s |

**Moving**: a camera went 45,000 units to the east in 1,500 steps, while blocks were loaded.

| Each step, on the thread of the picture | Middle | 99 of 100 | Longest |
|---|---|---|---|
| Sanctuary: taking and choosing blocks | 0.14 ms | 0.74 ms | 3.8 ms |
| Sanctuary: preparing what is drawn | 0.21 ms | 0.53 ms | 1.1 ms |
| 0000D861: taking and choosing blocks | 0.15 ms | 0.69 ms | 1.5 ms |
| 0000D861: preparing what is drawn | 0.17 ms | 0.33 ms | 1.7 ms |

This was measured with code that is not in the branch.

## Not tested

- A real graphics card. How long uploading and drawing take there is not known.
- `view/far.rs` and its loader as a whole have no automatic test: they need the whole game. They were only looked at. What they decide by themselves is tested in parts.
- Comparing a picture with the original's.
- **Grass that people bend**: the constants are compared, but `f4 walk` has nobody who walks.

## Not done

- **Trees far away**: no file of the game or its add-ons has any (`.btt`), so they are read and chosen, but not drawn. The same holds for `BSDistantObjectInstanced`, and its ledger rows stay `todo`.
- **Shadows**: grass and distant blocks cast none. The sun's shadows here reach 3,000 units, and blocks begin farther away. The original lets those of 4 by 4 cells cast some.
- **Near cells** do not change as one walks: `f4 walk` has the 25 from the start, and grass only there. That is `2-cells`. `Far` takes the loaded cells once, and would need a function to change them.
- Blocks for the map.

## Decisions

- **The same grass at each visit.** The seed comes from the cell. In the original, it differs each time.
- **Blocks that are no longer wanted are still loaded** if they were asked for, and then thrown away. That is simpler than taking jobs back, and costs the picture nothing.
- **Textures of land belong to their block**, those of buildings are shared, since all buildings of a world have the same ones.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A full turn for waves in grass | 6.28318 | The nearest number to it | Nobody | `grass_gets_the_same_numbers` |
| Direction of the wind for grass | Changes a little each time the weather does | The middle of its range | Nobody, as far as known | `weather_has_the_same_gusts` |
| Where grass grows within its rows, and how dense | New random numbers at each visit | The same at each visit | Those who come back to a place | None |
| Distant water where cells are loaded | Hidden only if the cell's precomputed visibility is active | Always hidden | Nobody: real water is in the same place | `real_cells_take_the_place_of_their_group` |
| When a camera is high enough to see all blocks | Above the highest thing at its place | Above the highest thing in its cell | Nobody, as far as known: it takes a little longer to see all | `all_can_be_seen_from_high_above` |

## `mark` commands

20 functions, by `cargo xtask mark -` with these lines:

```text
ported	f4_render::distant::Surroundings::of_corners crates/f4-oracle/tests/far_draw/constants.rs::distant_land_gets_the_same_numbers	0x1427d6ef0
ported	f4_scene::grass::gusts::Gusts::wind crates/f4-oracle/tests/far_draw/constants.rs::weather_has_the_same_gusts	0x140650190
ported	f4_render::grass::is_seen crates/f4-oracle/tests/far_draw/choices.rs::cameras_see_the_same_patches	0x141cc4870
ported	f4_render::geometry_pass::grass::Grass::object crates/f4-oracle/tests/drawing/far.rs::grass_fades_with_the_distance	0x141cc45a0
ported	f4_render::grass::vertex_geometry crates/f4-oracle/tests/drawing/far.rs::grass_fades_with_the_distance	0x142825830
ported	f4_render::surface::Look::faded crates/f4-oracle/tests/drawing/far.rs::blocks_that_change_places_fill_the_picture	0x1407a7f20
ported	f4_scene::distant::groups::left_triangles crates/f4-scene/src/distant/groups.rs::real_cells_take_the_place_of_their_group	0x1407c65a0 0x1407c6370
ported	f4::view::far::Far::keep untested: no made-up block has something that a thing is needed for	0x1407a7e20
ported	f4::view::far::Far::keep_grass untested: only looked at in pictures of the game	0x140191c10
ported	f4::view::far::Far::objects untested: only looked at in pictures of the game	0x1407a7ae0 0x1407b9510
ported	f4::view::far::Far::choose untested: only looked at in pictures of the game	0x1407a79a0 0x1407b9780
ported	f4::view::far::loader::Workshop::block untested: only looked at in pictures of the game	0x1407a8330 0x1407b9fb0
ported	f4::view::far::loader::Workshop::block_textures untested: only looked at in pictures of the game	0x1407b9cd0 0x1407b9e30 0x1407b9ef0
ported	f4::view::far::loader::Workshop::grass_model untested: only looked at in pictures of the game	0x140192910
```

Of `BGSGrassManager`, grass from files and giving up cells stay `todo`; of the distant terrain, the tables of files, the map, trees and culling by the camera.

## Slices that should follow

1. `2-cells`: let the loaded cells change, and with them the groups, the grass and the place where land sinks.
2. Shadows of grass and of blocks of 4 by 4 cells.
3. Actors who bend grass, once there are some.
4. Grass from files, only for mods: see `2-grass`.

**Found on the way**: pictures of large places end with a segmentation fault on `llvmpipe`, as `1-particles-draw` says, unless `sysctl vm.max_map_count=1048576` is set. This was so before.
