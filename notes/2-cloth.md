# 2-cloth: hair and clothes of an actor (M6.7, slice 26)

`f4-scene` now depends on `f4-animation`, for the skeleton that each cloth has. `2-view-animations` adds the same line. Nothing is new to the workspace.

Files of others that this changes: `SceneObject::address` in `crates/f4-oracle/src/scenes.rs`, which has the same text in `2-view-animations`.

## Result

| Module | What it does |
|---|---|
| `f4_oracle::havok::cloth` | Runs the game's own cloth in tests: loads it, puts it on a skeleton, and does steps as a whole, as a job of the game, or operator by operator. All that operators read and write can be changed |
| `f4_physics::cloth::fabric` | `Fabric` is what a file has: particles, triangles, colliders, rules and operators, with all numbers checked. `Rule::softened` says how stiff a rule is in a part of a step |
| `f4_physics::cloth` | `Cloth` is one that somebody wears. It is made, teleported, put into another mode and bounded here, and `Cloth::step` goes through the operators |
| `f4_physics::cloth::{skin, solver}` | Empty, for the slices 27 and 28 |
| `f4_scene::cloth` | `Garment::read` reads a `BSClothExtraData`. `Worn` hangs a fabric on the bones of a body, and `Worn::frame` lets a frame go by |

Nobody calls it yet, and **nothing falls yet**: what an operator does to vertices comes from the caller, in the closure `run` of `Worn::frame`.

Whoever has an actor would do this:

1. `Garment::read` with the data of the mesh, and a `Worn::new` for each of its fabrics. All who wear the mesh share the garment.
2. In each frame, after animations: `Worn::frame` with the places of the body's bones. `Garment::skeleton` has their names and numbers.
3. `Worn::moved_bones` are places in the world of bones that only the cloth has. The mesh of the hair or coat hangs on them by name, like on all others.

## What the files have

The game and its add-ons have 409 meshes with cloth (three of them in two archives), with 144 different contents. These have 448 pieces of cloth, of which 183 are different. 384 meshes have one piece, and no mesh more than four. The numbers below count all 448; `files_have_no_other_cloth` checks them.

| Operators | Number |
|---|---|
| `hclObjectSpaceSkinPNOperator` | 450 |
| `hclMoveParticlesOperator` | 448 |
| `hclSimulateOperator` | 448 |
| `hclSimpleMeshBoneDeformOperator` | 448 |
| `hclCopyVerticesOperator` | 317 |
| `hclGatherAllVerticesOperator` | 129 |
| `hclGatherSomeVerticesOperator` | 2 |

| Rules | Number |
|---|---|
| `hclStandardLinkConstraintSet` | 446 |
| `hclStretchLinkConstraintSet` | 441 |
| `hclBendStiffnessConstraintSet` | 421 |
| `hclLocalRangeConstraintSet` | 317 |
| `hclVolumeConstraintMx` | 26 |
| `hclBonePlanesConstraintSet` | 4 |
| `hclBendLinkConstraintSet` | 2 |
| `hclCompressibleLinkConstraintSet` | 2 |

| Colliders | Number |
|---|---|
| `hclTaperedCapsuleShape` | 832 |
| `hclCapsuleShape` | 450 |

Facts for the slices 27 and 28:

- **Cloth never moves the corners of a mesh, only bones.** Each piece has one buffer for its particles and one or two for vertices that exist only during a step. So "the result in vertices" is the ordinary skinning of a mesh, and everything for `BSTriShapeBuffer` is dropped.
- Each piece has one simulated part, one skeleton and one pose. 446 can fall and follow (`Simulate` and `Animate`), and 2 can only fall. Those are the coats of the trappers in Far Harbor.
- The order of rules is always given, and ends with the colliders. What is in files twice, such as the inverse of a mass, always fits.
- Nothing tells cloth where the ground is. Nine pieces want it, but the functions for it are not called.
- Pinching never happens, as no piece has a collider that pinches.
- Stiffness always follows the model for slow motion, as the game sets it in each frame. `hclSimulateOperator::m_adaptConstraintStiffness` is only for another model.
- Lengths are in units of the game, and speeds in units in a second.

## What others need to know

- **Slice 27** (`skin`): `Operator::{Skin, Copy, Hold, MoveBones}`. `operators_are_read_like_in_the_game` has each of them in a few plain lines, which only check the reader.
- **Slice 28** (`solver`): `Operator::Simulate` and `Rule`. `Cloth::step` already does a part of `hclSimulateOperator::notifyPreExecution`: it adapts speeds if the length of a part changes, and sets the carrier before the first fall. The rest is open: the damping that depends on that length, and the list of actions. `Cloth::frames` is for volumes, `Cloth::carried_from` for `Carrier`.
- **Wind** belongs to slice 28. Each new cloth of the game gets a `hclBSClothParameterizedWindAction` from a pool (`hclClothInstance::addAction`, still open in the ledger). The tests have one that does not blow.
- **Slice 15** (the world of Havok) has `bhkWorld::InitializeClothJobs`, which makes what `Frame` has: the time that is left, at most 6 steps in a frame and at least one, `slowdown` as 1 divided by the speed of time.
- **Actors and heads**: `Worn::set_mode` for somebody far away, `Worn::settles` for the player, `Worn::restart` after somebody was not seen, `Worn::set_sizes` for the sliders of a body, and `Worn::follow` with `head_skin` after a new head was made.
- `tests/cloth/pair.rs` lets the game's operators work in our cloth. Put your own operator there in place of one of them, and all tests of this slice compare it.

## Proof

Against the game (C1), for all 183 different pieces:

- **New cloth**: places of particles, normals, colliders and the cloth's own bones, and the box around it. A quarter of them is put on a mirelurk, which lacks almost all of their bones.
- **Moving**: 1,152 frames in which the body moves and all of its bones turn, some with bones of another size. Compared are the matrices of bones that operators get, and where the cloth's own bones are in the end.
- **Jumps**: 1,152 frames with ways from 30 to 40,000 units, turns, three settings, slow motion and fast time.
- **Modes**: 1,440 frames with falling, following and starting anew in any order, with the game's own job (`BSClothJobs::SolveClothJob`). Also cloth that is to hang still at first, and cloth that was torn to pieces.
- **Following a bone** that was elsewhere, as for a new head.
- **Stiffness** of all eight kinds of rules, bit for bit.
- **The reader**: what skin, copies, held particles and bones on triangles do to the same vertices. Broken files give errors.

Bones may be 0.01 units apart, and 0.1 after jumps (0.25 when a bone is followed), where somebody is 40,000 units or more from the middle of the world. The game turns its rotations into four numbers and back with approximations, so bits cannot be the same.

After a step, particles may be 0.1 units apart, and more in 3 of 100 frames. Here the game does the work on both sides, and the difference is only what it makes of the rounding of bones.

All of these need the owner's files, so CI does not run them. 18 tests in `f4-physics` and `f4-scene` need nothing, and check made-up cloth with numbers by hand.

The game's tests (13 in `crates/f4-oracle/tests/cloth/`) take 45 seconds in debug and 18 in release, for all files.

**Planted errors:** 33, one after the other, in the reader, the bones, the modes and the teleport. The tests against the game found 32. The last one, colliders whose speed does not turn when somebody is teleported, is found by `a_teleport_keeps_the_speed` in `f4-physics`. In the game the next step works out their speeds anew, so it changes nothing there.

**Not tested**

- Nothing was seen in the running game or drawn, as no cloth falls yet.
- The numbers of rules, the forms of colliders and the flips of triangles are read by their names in the file, but not compared with the game. That comes with slice 28.
- `bhkWorld::InitializeClothJobs`, `BSClothExtraData::SetWorld` and the move of the middle of the space are done by hand in the tests, with the functions that they call. They need the world of Havok.
- Changing `bAnimClothLOD` while somebody wears cloth. Here the cloth falls then; in the game it stays as it is until it gets to another world.

## Decisions

- **`Cloth` and `Worn` are apart.** `f4-physics` knows nothing of somebody's skeleton or frames, and `f4-scene` nothing of particles.
- **Operators are an enum, and `run` is a closure.** So both other slices can begin at once, and tests can put the game's operators in.
- **The data of a file is checked once, in `Garment::read`.** After that, all numbers of particles, bones and rules are known to fit. Cloth that needs something no file has is refused with an error, not half shown.
- Cloth keeps its units of the game, like the files. The original does this, too.

## Found, and kept

- `TeleportToMatchBoneTransform` takes the way around the middle of the world also if the cloth has its middle elsewhere. So hair of somebody who is more than 30,000 units from there flies in from a wrong place after they get a new head. The repair is one line in `Bones::follow`, but it changes what one sees, so it needs its own commit and the owner.
- Some jumps tear cloth to pieces, such as Piper's coat in slow motion. It follows the bones from then on, until its mode is set again. The original does the same.

There are no rows for `CHANGES.md`.

## Ledger

Done with `cargo xtask mark -`: 42 functions are ported and 123 dropped. `main` dropped 7 of these itself meanwhile, and its reasons stayed. The rows say how. Still open of the original files of this slice is only `hclClothInstance::addAction` (`0x141ddc850`), for the wind.

## Slices that should follow

- 27 and 28, in any order. Without both, `Worn` must not be used: its bones would stay where they were.
- Then whoever has an actor in the scene: calling `Worn::frame`, and letting meshes hang on `Worn::moved_bones`.
