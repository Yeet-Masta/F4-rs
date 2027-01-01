# 2-grass: which grass grows where (R2b)

No new dependency. `crates/f4-scene/src/lib.rs` has one new line, `pub mod grass;`, which was not in the brief.

## Result

`f4_scene::grass` chooses and places grass. Nothing calls it yet, as drawing is the next slice.

- **`Site::new`** takes the cell, its land and the world that the heights come from.
- **`grow`** goes over each quarter in 64 beds of 256 by 256 units. In each bed it looks which sorts of ground there are, which grass they have (at most three sorts each, and 16 together), and puts plants into untidy rows.
  It gives a `Growth` for each sort, with a `Patch` of plants and the box around them for each quarter.
- **`Plant`** has the place, the brightness, the three axes and the stretch, as the half floats that the game gives to its shaders. `Plant::numbers` has them in the order of the game's buffers.
- **`Visibility`** says whether there is grass at all, where it fades, and which cells lose theirs when the player goes on.

### What decides

| | By |
|---|---|
| Sort | `GNAM` of the ground (`LTEX`). Ground on top needs more than 25 of 255 at one of the bed's nine points, and each point more than `fTexturePctThreshold` |
| How dense | `density` at the nine points, smoothed between them. This is the only part with new random numbers |
| Where | The middle of its place in the row, moved by up to half a row. Rows are `position_range` apart, but at least `iMinGrassSize` |
| Not there | Too flat or steep, or at the wrong height above or below the water |
| Turn | Up to half a turn, and with the slope of the triangle if the sort has `FITS_SLOPE` |
| Size | `height_range`, up or down |
| Color | One number: the color of the nearest point of the land, as gray, and `color_range` |

Apart from the density, the random numbers are `f4_core::random::fixed_unit`, counted from east times north of the cell. Every bed of a cell starts with the same number, and each plant takes the next five.
Places that stay empty take none, so thin grass differs each time it grows. Whoever wants the same grass at each visit can give `grow` a `Random` with a seed from the cell.

## Proof

Tests are in `crates/f4-oracle/tests/grass.rs`, against the game's own `BGSGrassManager::AddCellGrass` with everything below it, also the class that collects plants and makes boxes around them.
Only the loading of the mesh, the renderer's buffer, the lookup of a form and the cell's list are stand-ins. The sorts of grass are forms that the game read itself. The land is filled in from our reader, which `land.rs` and `forms.rs` compare with the game.

**All numbers of all plants are the same bits**: the order of sorts, patches and plants, the boxes, and how many random numbers were used.

| Test | What it compares |
|---|---|
| `the_same_grass_grows_in_real_cells` | All 43,778 cells with land of `Fallout4.esm`, `DLCCoast.esm` and `DLCNukaWorld.esm`, with their 107 sorts: 6,627 cells have grass, with 13,616,988 plants, 12,250,910 of them leaning |
| `the_same_grass_grows_on_made_up_land` | 400 made-up cells: land, layers with gaps, kinds of water from 0 to 8, hidden quarters, and other settings |
| `grass_is_seen_from_as_far_away` | `UpdateGrassRadius` and `SetEnabled` with other settings |

12 tests in `f4-scene` need nothing.

**Time**, release build, one thread, on the cloud machine: 6.3 s for all 43,778 cells, where the game's code takes 7.1 s. That is about 1 ms for a cell with grass, and 5.5 ms for the slowest. Cells do not depend on each other, so they can grow side by side, if each has its own `Random`.

**Planted errors**: 35, one at a time: other limits, borders, constants, orders and corners of triangles in each of the four files. 33 make a test with the game fail.

- Three of these were missed at first. The tests now also try other values of `fTexturePctThreshold`, and few loaded cells.
- One changed nothing at all, and showed that a step of the code was not needed. It is gone.
- One is still missed: a cosine for the steepest and the flattest slope that is off by 0.0000001. Another error in the same line is found.

## Not tested

- `Visibility::is_left_behind`, as the original has it inside of `TES::HandleQueuedLoadedAreaShift`, which needs the loaded world. Its test has values worked out from the C++.
- Two threads in the original, which can change the order of its random numbers for the density. So no two runs of the original have the same plants.
- A layer whose ground is missing in all plugins. The original leaves the layer out, so what is below it counts as more. Here the layer stays, and has no grass.
- How any of it looks.

## What drawing needs

- **The mesh** of each sort: the first shape of `grass.data.model`. All plants of a patch are one instanced draw. The renderer may have to split large patches, as the original does.
- **Per plant**: `Plant::numbers`, 16 half floats. The place counts from `grass::origin` for the cell, which the draw adds.
- **Flags of the sort**: `Plant::VERTEX_LIGHTING`, `UNIFORM_SCALE` and `FITS_SLOPE` are `Features::GRASS_VERTEX_LIGHTING`, `GRASS_UNIFORM_SCALE` and `GRASS_FIT_SLOPE`. `UNIFORM_SCALE` gives a constant of (1, 1, 1, 1), otherwise (0, 0, 1, 1), by which the stretch is multiplied.
- **Wind**, for a whole sort and not for each plant: the angle of the wind, 0, and the time of the last and of this frame, each as seconds / 600 * 6.28318 * `wave_period`; then the least and the greatest speed of the wind, each times 300, and its frequency.
  Read in `BSDFPrePassShader::SetupGeometry`, not compared. `fGrassWindMagnitudeMin` and `fGrassWindMagnitudeMax` are settings that no code of the decompilation reads.
- **Fading**: the constant (0, 0, `fade().start`, `fade().end - fade().start`).
- **Culling**: the box of each patch against the camera's volume, with its far plane moved to `fade().end`.
- **People bend grass** (`Technique::GRASS`): four places of actors for the shader, `actorVegetationCollisionsS`. Not looked at.
- **When to grow**: once a cell is attached and has land, in the background. Not while the player flies fast, as in a vertibird: then it waits until that ends. `Visibility::shows_grass` must be true.

## For CHANGES.md

Found and kept, as this slice ports first. 
| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Grass that should grow above water, at least so far away (kind 0) | Also grows below the water, down to that distance | The same | Mods, if they set a distance. Of the 65 sorts of this kind in the three plugins, 64 have the distance 0, and one has 1 | `water_keeps_grass_away` in `crates/f4-scene/src/grass/bed.rs` |
| Kinds 6 and 7 ("both sides, and above" or "below at most") | Do nothing: the height does not matter | The same | 35 sorts have them, so a change would take away grass | `water_keeps_grass_away` |
| The slope of land for grass | Is that of the triangle, but that of the point close to the middle of each cell | The same | Nobody, as far as known | `the_same_grass_grows_in_real_cells` in `crates/f4-oracle/tests/grass.rs` |

One thing differs: with `iMinGrassSize` below 0, the original writes behind its memory. Here nothing grows then.

## `mark` commands

```
cargo xtask mark ported "f4_scene::grass::grow crates/f4-oracle/tests/grass.rs::the_same_grass_grows_in_real_cells" 0x14018ff20 0x141cc3430
cargo xtask mark ported "f4_scene::grass::bed::Bed::covers crates/f4-oracle/tests/grass.rs::the_same_grass_grows_on_made_up_land" 0x1403a2f70 0x14039dbd0
cargo xtask mark ported "f4_scene::grass::bed::Bed::plants crates/f4-oracle/tests/grass.rs::the_same_grass_grows_in_real_cells" 0x140191e10
cargo xtask mark ported "f4_scene::grass::bed::Cover::has_plant crates/f4-oracle/tests/grass.rs::the_same_grass_grows_in_real_cells" 0x140192830
cargo xtask mark ported "f4_scene::grass::Patch::new crates/f4-oracle/tests/grass.rs::the_same_grass_grows_in_real_cells" 0x141cc3820
cargo xtask mark ported "f4_scene::grass::visibility::Visibility::fade crates/f4-oracle/tests/grass.rs::grass_is_seen_from_as_far_away" 0x140191d60
cargo xtask mark ported "f4_scene::grass::visibility::Visibility::shows_grass crates/f4-oracle/tests/grass.rs::grass_is_seen_from_as_far_away" 0x140191d20
cargo xtask mark dropped "plants are collected in a Vec" 0x141cc33c0 0x141cc3650
cargo xtask mark dropped "the record itself is passed on" 0x142825230
```

Left `todo` in `BGSGrassManager.cpp`: making and removing shapes, the queue for the renderer, and grass from files.

## Slices that should follow

1. Drawing grass, with the list above. It takes over `LoadGrassType`, `RemoveCellGrass`, `ProcessAttachQueue` and the rest of `BSMultiStreamInstanceTriShape`.
2. Grass from files (`Grass\<world>x0000y0000.gid`): `AddCellGrassFromFile`, and `AddCellGrassFromBuffer`. Only if `bAllowLoadGrass` is set, which it is not by default. Mods may bring such files.
