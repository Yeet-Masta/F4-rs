# 2-particle-forces: particles that follow animations, skins, things that move, and many places

No new dependency. Begun at `claude/2-train11`.

`crates/f4-oracle/tests/particles.rs` is not among the files of the brief and got one line: the game did not load `NiBoolTimelineInterpolator` there, and we left it out as well. Ours has it now, so the test needs it too.

## What meshes need

In the base game: 1,370 systems in 572 meshes. What was still missing of their forces, emitters and modifiers, by the number of blocks:

| What | Blocks | Meshes | Now |
|---|---:|---:|---|
| `NiPSysEmitterCtlr` that waits for a sequence | 804 | 260 | yes |
| `NiPSysModifierActiveCtlr` in sequences, or with a timeline | of 3,165 | of 474 | yes |
| `BSPSysMultiTargetEmitterCtlr`, in a `BSMasterParticleSystem` | 190 | 138 | yes |
| `BSPSysInheritVelocityModifier` | 148 | 92 | yes |
| `NiPSysEmitterInitialRadiusCtlr` | 109 | 56 | yes |
| `NiPSysEmitterLifeSpanCtlr` | 50 | 26 | yes |
| First angle from the camera (flag 2 of `aspect_flags`), with angles | 37 | 20 | yes |
| `BSPSysRecycleBoundModifier` | 20 | 10 | yes |
| `NiPSysMeshEmitter` without a shape, for the skin of somebody | 17 | 10 | yes |
| `BSParentVelocityModifier` | 7 | 2 | yes |
| `NiPSysEmitterDeclinationCtlr` and `...VarCtlr` | 6 and 3 | 6 and 1 | yes |
| `NiPSysInitialRotSpeedCtlr` and `...VarCtlr` | 2 and 2 | 1 | yes |
| `NiPSysEmitterPlanarAngleCtlr` | 1 | 1 | yes |
| `NiPSysSpawnModifier`, particles that make others | 1,370 | 572 | never used: each one that could ask for it has `spawn` off |

**No mesh has trails** (`BSStripParticleSystem`), particles that are meshes, the fields (`NiPSys...FieldModifier`), `NiPSysGrowFadeModifier`, `NiPSysColorModifier`, `BSPSysArrayEmitter` or `BSPSysHavokUpdateModifier`. They stay `todo`, as slice 43 of the map has them. `particles_of_meshes_need_nothing_else` fails if a mesh has something that we leave out, such as an emitter at edges.

## Done

- **`System::in_scene`** is a system whose mesh has animations. `System::follow` takes the changes of `moving::Moving`: emitters that sequences turn on, modifiers that go on and off, all nine numbers, and whether one sees the system. `System::move_to` takes new `Places`: emitters, forces, colliders and boxes go along. `System::look_from` says where the camera looks.
- **`Places`** says where all objects of a mesh are. `Places::seen_from` also turns what faces the camera, in which many blasts and flames have their emitters. `Places::set` is for bones that something else moves.
- **`Master`** is the mesh of an addon node (`ADDN`): its emitters visit all places that have it.
- **`BodyParticles`** are the particles of an effect shader (`EFSH`) on a `Body`: they come from its skin as the bones have it now and take over its speed. Effects that go by the size of the body make more and larger ones. `stop` lets those that there are live on.
- Repaired, ours: a modifier that a timeline (`NiBoolTimelineInterpolator`) turns on and off stayed as it was. Emitters without keys made no particles.

`System::new` is as before for who calls it, and `f4 view` was not changed.

## Proof

All against the game's own functions (C1), with the same random numbers, in every step: as many particles, in the same order, at the same places, with the same speed, color, size, angle and frame.

| Test in `particle_forces` | What | Result |
|---|---|---|
| `particles_follow_animations_and_things_that_move` | All 435 meshes with systems of their own fly around, turn, and play one sequence after the other for 200 steps, with wind, a camera that turns and one that goes away | 1,180 systems, 62,184 particles, 8 go another way |
| `many_places_share_particles_as_in_the_game` | All 138 addon meshes with 1, 12 and 33 places, some of which go | 570 systems, 395,007 particles, none goes another way |
| `particles_come_from_skins_as_in_the_game` | All 10 meshes without a shape of their own, on a man, a brahmin, a radroach and a thing without bones, which run and bend all bones. The game attaches them itself, and the effect ends | 96 systems, 3,460 particles, 1 goes another way |
| `a_place_far_away_does_not_hide_others` | The fix below | 4 and 0 particles in the game, 4 and 4 here |

By default, they look at a part of the meshes, which takes 11 seconds in debug. The numbers are those with `F4_ALL_MESHES` set, which takes 41 seconds in release.

"Another way" is where the last bit of a number decides: at the edge of a rectangle, or in a plane that pulls from both sides. The tests allow one in a thousand, and a few in each system.

Left out of the comparison: where particles of systems with balls are (a mistake that `2-particles-rest` fixed; `tests/particles.rs` compares them), and `SwanWaterSplash.nif` after the two do not have as many any more. What turns to the camera is where the game has it in the test, as the game turns it when it draws; `Places::seen_from` has a test of its own, and `facing.rs` is proven elsewhere.

Planted errors: 25. 22 were found at once, two of them only with `F4_ALL_MESHES`. Three were missed, and each has a test now that finds it: how much the speed of a turn varies (`animations_change_the_number_that_they_mean`), timelines taken for plain switches (`timelines_do_not_miss_keys_between_two_looks`), and systems that an animation hides (`animations_hide_particles_and_stop_modifiers`).

Run in debug and release: `cargo test --locked`, and with `--include-ignored` the programs `particle_forces` and `particles`. In debug also the tests `effects` of `layers`. Clippy, `fmt`, `xtask tidy` and `xtask ledger` pass. Profiles: `exe base meshes plugins`.

## Decisions

- **Objects are where they are now.** In the game, what comes after a system in the scene is where it was in the last picture. The test gives ours the same places as the game.
- **`follow` and `update` are two calls.** In all meshes, the controller that moves the particles is the last one, so nothing can come between.
- `Carried` and `Inherited` take the speed in the world for that of the particles, also if the system is turned, as the original does.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Particles that many places share, such as small flames | Goes through the places until the first one that is more than 10,000 units away, and leaves out all after it, if there are not more than it can visit | Leaves out only those that are too far away | Flames that were missing | `a_place_far_away_does_not_hide_others` in `crates/f4-scene/src/particles/master.rs` and `crates/f4-oracle/tests/particle_forces/masters.rs` |
| New particles on a large body, for effects that go by its size | Looks for the ages of the additional ones behind the end of the list | The ages start over | Nobody | `large_bodies_get_more_particles` in `crates/f4-scene/src/particles/emit.rs` |

Found, and not changed:

- Where particles fly off at a right angle to a skin, the original does not turn that direction with the bones: fire flies off as in the pose that the mesh was made in.
- An emitter without particles ends the turn of its system. So speed is not measured then, and the first particles of a blast that moves get none of it.
- The box of `BSPSysRecycleBoundModifier` is in the world, and the places of particles are taken for places in the world, also if the system is larger or moves them along.

## Not done and not tested

- **Nothing was compared with the running game** (oracle D), and nothing calls the new functions yet outside of tests.
- Particles at the corners of a skin (`EmitFromSkinnedVertex`), and those that start along an axis or anywhere: no mesh has them.
- The manager of shared particles (`BSParticleSystemManager`): who loads the mesh of an addon node, when it goes, and which places have it, is for who has the cells. `Master::update` takes the places as plain data.
- Loading the mesh of an effect, and which shapes of somebody it is on, are for who has the magic: `Body::new` takes parts of a mesh. That the particles are as large on every body (`Transform::scale` 1) was read and not run.
- `BodyParticles` does not turn to the camera what faces it.
- Starting anew when time goes back, and `fGlobalEmissionScaleS`, stay left out (DECISIONS.md).
- `System::bound` has no test against the game.
- `BSCurrent` is the push of water on bodies and belongs to the physics.
- The profile `dlc` was not used: meshes of the add-ons were not run.

## Slices that should follow

1. **Particles in `f4 view` and the game**: `Clouds` should use `System::in_scene` with one `Moving` for each thing, and `Places::seen_from`. 804 systems wait for that.
2. **Addon nodes**: find the `BSValueNode`s of what is there, look up their `ADDN`, and keep one `Master` for each.
3. **Effect shaders on people**: `BodyParticles` for the hit effects that `2-casters` knows, with the bones of the actor.
4. `particle_number` is in `moving/build.rs` and in `particles/build.rs`, as the first belongs to another task. One of them can go.

## Rows of the ledger

193, all by `cargo xtask mark -`: 54 `ported`, each with its test, 137 `generated` and 2 `dropped`. `generated` are copies, constructors, questions for the class and where a controller has its interpolators, of classes that we have, as in `2-node-animations`. What writes files and what registers links for that (`SaveBinary`, `RegisterStreamables`) stays `todo` until it is decided whether `TestSave.nif` may go.

## Checked against the skill rust-port

Categories: `own-`, `err-`, `num-`, `type-`, `api-`, `pat-`, `name-`, `doc-`, `coll-`, `mem-`, `closure-`, `test-`, `unsafe-`, `conv-`, `perf-`, `lint-` and `anti-`, and the house style.

- Repaired, `test-no-tautological`: the nine numbers, bones, and what carries particles have tests with values worked out by hand.
- Repaired, house style: a method that did not use `self` is a function, and the rest of half a particle at the start has a name.
- Left aside, `num-float-compare`: positions keep the tolerance of `tests/particles.rs`, as the game has faster but less exact roots and sines. Speeds are compared with the highest one that a particle had.
- Left aside, `own-borrow-over-clone`: `BodyParticles` keeps a copy of its mesh, as animations move the objects in it.
