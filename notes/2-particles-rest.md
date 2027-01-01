# 2-particles-rest: what was left of particles, and effects that change

No new dependency.

## Done

1. **Four mistakes of the original are fixed**, each in a commit of its own. See the rows for CHANGES.md below.
2. **Looks change with time** (`f4_scene::particles::LookChanges`), for particles and for other effects: ten numbers and the color. What waits for a sequence still does.
   Keys with tension, continuity and bias were taken for straight lines before. They are curves now, also for particles.
3. **Effects without a material file are drawn** (`Look::of_mesh` with `Look::with_layout`): 17,123 shapes in the meshes, such as the lights in ceilings of the Institute, glowing buttons and flowing water.
4. How a particle becomes a `Sprite` has a test (`particles_are_seen_as_they_are` in `view/clouds.rs`).
5. The comments at `ParticleData::aspect` and `fast_aspect` say what they are: the width as a part of the height.

## Proof

| What | How | Test |
|---|---|---|
| Particles move as before | The game runs 1,083 systems for 6.8 seconds, now also with a camera that goes away. Before each step, the factor that it mixes up is set right, so that every system has to have the same number of particles in every step | `particles_move_as_in_the_game` in `tests/particles.rs` |
| The mistake with the distance | The same without setting it right: while the camera goes away, the game has 21,547 new particles and ours 32,613, and 39,377 and 32,513 while it comes nearer | `emitters_go_on_when_the_distance_changes`, there |
| The ball | Only particles whose way in the game goes through the ball may be somewhere else, which are 23, and ours are never in it | `particles_move_as_in_the_game` |
| Order and axes | Each particle alone has the corners of the game, and ours have them in the order of the world. All together, the game's corners are exactly what its two mistakes make of ours. 5,000 clouds | `corners_of_particles_match` in `tests/layers/effects.rs` |
| Looks that change | The game loads the meshes and runs 1,039 shapes and 96 systems of particles for 17 seconds. All 13 numbers are the same bit for bit in each of 100 steps. Keys with tension get other numbers for it, as most have 0 | `looks_change_as_in_the_game`, there |
| Looks without a material file, and their technique | The game loads 7,898 shapes and 1,022 systems of particles | `effects_of_meshes_have_the_same_look`, there. It was `particles_of_meshes_have_the_same_look` |
| Their shaders | 321 looks, of which 317 can be drawn | `effects_without_material_files_have_their_shaders` in `tests/drawing/particles.rs` |

Planted errors: 23 in the number of births, the ball, the axes, the order, the curves, the numbers of looks, the colors of vertices and the size of particles. 21 were found. Two were missed, and each has a test now that finds it: a particle that is put below the surface of a ball (`particles_at_a_ball_do_not_get_in`), and colors at the very start of a vertex (`colors_at_the_start_of_a_vertex_are_none`).

Run, in debug and release: `cargo fmt --check`, clippy with `-D warnings`, `xtask tidy`, `xtask ledger`, `cargo test --locked`, and with `--include-ignored` the programs `particles`, `layers` and `drawing`.
Profiles: `exe base meshes plugins textures-1`, for pictures `textures-2` to `textures-9`, and `dlc`, without which `every_mesh_has_its_shaders` finds too few shapes and fails. The other tests that need the game were not run, as nothing that they use has changed.

Pictures of seven rooms were looked at or compared with those of before. In `InstituteBioScience` the lights in the ceiling shine, in `InstituteConcourse` lamps, buttons and water are there, and `WarehouseIndustrialMachines`, which has no such thing in view, is the same to the pixel.

## Decisions

- **What changes with time is in `view/clouds.rs`, and not in `Things`**, which stay as they are from picture to picture. So effects whose look changes are there beside particles, and `canvas.rs`, `library.rs` and `window.rs`, which belong to another task, did not have to change. `Squares::mesh` is an `Rc` for that, as their triangles stay the same.
- **`LookChanges` is in `f4_scene::particles`**, as it needs the clocks and keys from there and this task has no other place in that crate.
- **A particle that flies exactly at the camera is not seen**, as in the original. It has no direction on the picture. Only what comes after it was wrong.
- **Particles that hit a ball are put a little above it**, by 0.001 divided by its size and what rounding can change. Otherwise they could be in it after the next step, and would then bounce off its inside, as those that start there should.
- If a material file cannot be read, the effect looks as its mesh says. Before, it was not drawn.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| How many particles are born while the camera moves, if there are fewer in the distance | Takes those until now with the factor of now, less those until the last time with the factor of then. So it makes a third less while one walks away, and a fifth more while one comes nearer | Takes the factor of now for both | Smoke and fire do not thin out or puff while one walks. Standing still, nothing changes | `emitters_go_on_when_the_distance_changes` in `crates/f4-scene/src/particles/emit.rs` and in `crates/f4-oracle/tests/particles.rs` |
| Particles that hit a ball | Takes the time at which they would leave it, so that they fly in and turn on the far side | They bounce off the near side | Falling stones of two meshes, `FXFallingDebrisStone256` and `...512` | `particles_bounce_off_the_near_side_of_a_ball` in `crates/f4-scene/src/particles/collide.rs`, `particles_move_as_in_the_game` in `crates/f4-oracle/tests/particles.rs` |
| Particles that point where they fly, after one that flies exactly at the camera or stands still | Keeps the axes of that one, which are 0, so that all nearer ones disappear | Each has its own | Sparks that did not show | `particles_that_fly_at_the_camera_do_not_hide_others` in `crates/f4-render/src/effect_pass/sprites.rs`, `corners_of_particles_match` in `crates/f4-oracle/tests/layers/effects.rs` |
| The order in which the particles of a turned system are drawn | Compares their places in the system with where the camera looks in the world | Compares both in the same space | Near smoke is in front of far smoke | `the_farthest_particle_of_a_turned_system_comes_first` in `crates/f4-render/src/effect_pass/sprites.rs`, `corners_of_particles_match` |

The row for `PackDynamicParticleData` under "Found, and not changed yet" in `notes/1-particles-draw.md` is done with the last one.

## Not done and not tested

- **Nothing was compared with the running game** (oracle D).
- Seven shapes that move with bones have a look that changes. They stay as they start, and `f4 view` says so: `Squares` has no bones.
- Four looks without a material file are not drawn. The game has no shader for one, and the others have soft edges on the surface of something else. Shapes whose positions are not among their vertices (`BSDynamicTriShape`) are not drawn either, as before.
- Looks of surfaces that change (`BSLightingShaderPropertyFloatController` and `...ColorController`) and thresholds (`BSNiAlphaPropertyTestRefController`).
- No real color that changes by itself has keys that jump (`Curve::Step`).
- In the game, controllers also run on a look from a material file. That was read and not run: the test has only looks of meshes.
- How much time the new effects take in a picture was not measured, and `f4 walk` was not run: its time reaches the looks by the same function as that of `f4 view`.

## Rows of the ledger

```
cargo xtask mark ported "f4_scene::particles::look::LookChanges::apply crates/f4-oracle/tests/layers/effects.rs::looks_change_as_in_the_game" 0x1428c5e30 0x1428c6410 0x141baaf40 0x1427cc150
cargo xtask mark ported "f4_scene::particles::look::Number::new crates/f4-oracle/tests/layers/effects.rs::looks_change_as_in_the_game" 0x1428c5f40
cargo xtask mark ported "f4_scene::particles::clock::value crates/f4-oracle/tests/layers/effects.rs::looks_change_as_in_the_game" 0x141c42db0 0x141c2e6f0 0x141c4c140 0x141c4c370 0x141c52970 0x141c53780 0x141c56c80 0x141c56d30
cargo xtask mark ported "f4_scene::particles::clock::with_directions crates/f4-oracle/tests/layers/effects.rs::looks_change_as_in_the_game" 0x141c52a30 0x141c52b40 0x141c53a20 0x141c53cb0
cargo xtask mark generated "" 0x1428c5b20 0x1428c6140 0x1428c6070 0x1428c6640 0x142b4fbe0 0x142b4fc00
```

23 rows are not `todo` any more. `SetupGeometry` (0x1427cab60) and `UpdatePropertyControllers` (0x141bb0ed0) stay `todo`: each does more that is not ported.

## Slices that should follow

1. In `library.rs`, `PartLook` should keep the links to the shader and the alpha. `Painter::add` looks for the shapes of effects once more now, for each thing that is placed.
2. `Thing` needs only the tiling and the two sides of an effect's material. `add_effect` makes an empty material for these two.
3. Clocks, keys and `LookChanges` should move out of `f4_scene::particles` into a module of their own when lamps and surfaces change with time, and `Clouds` and `Squares` need wider names then.
4. Bones for effects whose look changes.

## Checked against the skill rust-port

Categories: `own-`, `err-`, `num-`, `type-`, `trait-`, `api-`, `pat-`, `name-`, `doc-`, `coll-`, `mem-`, `perf-`, `closure-`, `test-`, `unsafe-`, `lint-`, `proj-` and `anti-`, and the house style.

- Repaired, `err-result-over-panic` and `anti-empty-catch`: `add_effect` dropped an error without a word. It is in the report of `f4 view` now.
- Repaired, `num-float-compare`: the first test of changing looks had a tolerance. The order of operations was the reason, on straight lines and in clocks that do not start at 0. Both are as in the original now, and the tolerance is gone.
- Repaired, `test-no-tautological`: changing looks and curves also have tests with numbers worked out by hand, which run without the game.
- Left aside, `perf-collect-once`: `Painter::add` goes through the parts of a mesh once more for its effects, as `library.rs` belongs to another task. See the first slice above.
- Left aside, `num-float-compare`, for the corners of particles: they keep their tolerance, for the reason in `notes/1-particles-draw.md`.
