# 1-havok-start: the game's own Havok in the test process

No new dependency. No ledger rows: nothing is ported. This is the first part of M6.0, and it answers what M6.3 and M6.4 need of it.

## Result

`f4_oracle::havok` starts the Havok of the owner's executable and lets tests use it. `Game::havok` gives a `Havok`, which makes shapes and worlds and loads the collision of meshes:

| Needed | Works? | With |
|---|---|---|
| Start Havok | Yes, also in a process that loads scenes, before or after them | `Game::havok` |
| A world with the game's gravity (9.81 m/s², down along z), stepped on one thread | Yes | `Havok::world`, `World::step` |
| Balls, blocks, fixed and moving bodies | Yes, made by Havok's own constructors | `Havok::ball`, `Havok::block`, `World::add_fixed`, `World::add_moving` |
| **Shapes from the owner's files** | Yes: the game's own `bhkPhysicsSystem::LoadBinary` reads the block. All that were tried load, also those of combined meshes | `Havok::load_collision`, `Collision::shapes`, `World::add_collision` |
| **Rays**, against a single shape and in a world | Yes | `Shape::cast_ray`, `World::cast_ray` |
| The triangles of a shape, as the game itself makes them | Yes, with the limits below | `Shape::triangles` |
| **Single steps from a given state** | Yes, bit for bit the same each time | a new world, `World::add_moving` with a `Motion`, one `World::step`, `World::motion` |

So **M6.3 (rays) and M6.4 (single steps) can be proven with C1**. Nothing found so far needs a recording of the running game (C2) for them.

## Proof

Tests are in `crates/f4-oracle/tests/havok/`: 12, all ignored, as they need the executable. Those for the owner's shapes need the archives with meshes too.

- **The ball falls at the world's gravity.** Speed and height are as worked out by hand in each of 120 steps, if Havok divides each step into four parts. It lands, never sinks in by more than 1 cm, and rests within 1 mm of where it should.
- **Two runs give the same numbers**: 300 steps of a tumbling block, compared bit by bit. Two processes, and the builds for debug and release, gave the same too (checked by hand on one machine).
- **Rays hit where the triangles are**, in two ways:
  - Five meshes of the owner that collide where one sees them. The expected hit comes from the visible triangles, which our own reader takes from the file, and the factor between the units of the game and of Havok. This needs nothing of Havok. Of 2,000 rays each, at most 10 may differ by more than 2 mm.
  - About one in 100 of the owner's meshes, with every kind of shape, against the triangles that the game makes of them. For meshes the key of the hit names the same triangle. They come from the two archives of the game itself, and the test goes on with more of them until more than 50 rays have hit each kind that it asks for.
- **A ball dropped on a roof of the owner's** rests on the visible roof.
- `imports.rs`: the new stand-ins with logic of their own have tests that need no game.

## What M6.3 and M6.4 have to know

1. **A ray hits a triangle a little beyond its edges.** In a sample of 34,113 hits on meshes, 15 were more than 1 mm outside of the triangle; all but one of these by less than 1 cm. The one was 18 cm, and its cause was not looked for. A port that is exact at edges will differ there.
2. **Rays hit convex shapes at their sides moved out by the radius**, not at their stored corners.
3. At sharp edges these moved sides meet far away from the shape: 5.7 m for a part of a shotgun. Rays do not hit such spikes outside of the box stored for the part. The triangles that the game makes have them.
4. **For compressed meshes with convex shapes among them, and for scaled shapes, the game's triangles are not exactly what rays hit**, most often by less than 6 cm, in single cases by more than 1 m. Compare rays with rays there, and not with triangles. `Kind::MixedMesh` names these meshes.
5. **Shape queries take the ray in the space of the shape.** The place that `hknpShapeQueryInterface::castRay` gets is used for the hit only.
6. **Bodies have to be placed first and added second**, as the game does. Otherwise rays in the world miss them until the next step.
7. **The state that one can read is not all that the solver knows.** In flight, a step from a state that was read goes on as the first world did (positions and speeds equal, turns within 2e-4, as the game stores them with fewer bits).
   During contact it does not: speeds differed by up to 1.5 m/s at the first impact and up to 0.9 m/s after it, as the first world remembers its contacts. So give the port and the game the same state in a new world, and compare the one step. That is exact.
8. Havok uses instructions for approximate reciprocals (`rcpps`), whose last bits can differ between makers of processors. Numbers of the game should be made when the test runs, not stored in it.

## What differs from the sketch and from HANDOFF.md section 5

- The sketch gave its bodies the material number 0xffff, which is outside of Havok's list. The result was arbitrary: no friction, and not the same from run to run. Bodies are now made by the constructor of `hknpBodyCinfo`, which has material 0 with a friction of 0.5.
- `NiStream_RegisterLoader` need not be replaced. Two functions that set up what it needs are called first, if no scene was loaded before.
- Havok switches the processor to take numbers that are almost 0 for 0. The game then runs like that, but Rust's code must not. So this is switched on only within calls of Havok that do arithmetic.

## Stand-ins for the next task

All of the ordinary C and Windows functions of the sketch are in `imports.rs`, written anew. With them, Scaleform starts and seven menus (main menu, HUD, Pip-Boy, loading, dialogue, container, lockpicking) are read and run for 30 frames each. That was tried with the sketch and is not in the repository: U0a adds it.
`towupper` changes plain letters only, as Microsoft's does in the "C" locale; the sketch's changed all.

## Not tested, or not possible yet

- **The game's own `bhkWorld`.** It is made for several threads, with a task queue, a collision filter, its own quality settings and modifiers. Here the world is a plain `hknpWorld` with Havok's defaults, the gravity of the game and no filter. Before M6.4 compares whole scenes, it should be tried whether a `bhkWorld` runs on one thread.
- Several threads. C1 cannot show them. If their results matter, that needs C2.
- Sweeps of shapes and closest points, constraints, ragdolls, characters, triggers, cloth. M6.3 needs the first two: the functions are `hknpWorld::castShape` and those of `hknpShapeQueryInterface`, and should work like rays.
- `.hkx` files, animations and behaviour graphs (H0b).
- Whether the numbers are those of the running game. Nothing here was compared with it.
- That numbers almost 0 count as 0 during a step: no test notices if that is left out.
- Shapes and systems stay in memory until the process ends. How much a test needs that loads all meshes was not measured.
- The meshes of the add-ons.

## Repaired beside the task, as the review asked

The test program `layers` crashed when its 11 tests shared a process. The test of effect materials replaced the game's `BSShaderProperty::SetMaterial` for good, and the constructor of `BSSkyShaderProperty` then called the stand-in without a material.
`Game::with_replaced` is new: it puts the game's function back when its action ends, also after a panic. That test uses it now, and `layers` passes in 12 random orders. `Game::replace` still lasts as long as the process, as many tests of records need that.

## Slices that should follow

1. H0b: an `.hkx` file, a sampled animation and a behaviour graph.
2. U0a: Scaleform, with the stand-ins above.
3. Sweeps and closest points in `f4_oracle::havok`, and a trial of `bhkWorld` on one thread, before M6.3 and M6.4.

## Rows for CHANGES.md

None.

## `mark` commands

None.
