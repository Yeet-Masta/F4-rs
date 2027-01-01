# 2-animations: skeletons and compressed animations (M6.2)

No new dependency from outside. `f4-animation` depends on `f4-core`, `f4-formats` and `glam`, and `f4-oracle` on `f4-animation`: one line each in `Cargo.toml`, `crates/f4-oracle/Cargo.toml` and `Cargo.lock`.

## Result

`f4_animation` reads skeletons and animations out of a `Packfile` and samples them at any time.

- `Contents::read(&packfile)` gives the skeletons and animations of a file. `Skeleton::read(object)` also takes those of ragdolls and cloth in meshes.
- `Animation::pose(time, &skeleton)` gives a `Pose`: a place, rotation and size for each bone, in the space of its parent. Bones without a track are at rest.
- `Animation::slots` does the same for the numbers beside the bones, which 4 animations change.
- `Animation::motion()` gives the `Motion` of the whole actor: `at(time)`, and `between(from, to, loops, cut)` for one step of a clip.
- `Pose::apply(&other, layer, weight)` puts one pose over another: in its place, or added to it. `apply_to_bones` has a weight for each bone.
- `Pose::in_model(&skeleton)` goes from local space to that of the model, as Havok does it.

**What `f4 view` needs:** `skeleton.bones()` has the names, which are those of the nodes in the skeleton's mesh, and `pose.transforms()` has a `Transform` for each bone in the same order.
These are local: multiply them down the tree of the scene. Do not use `in_model` for showing, as there the size of a bone does not move its children.

## What the files have

16,147 animations, 15,062 as splines and 1,085 without loss. All can be read and sampled.

- Translations and sizes always have 16 bits. Rotations have 40 bits, in some animations 48. No size of a bone moves along a spline.
- 15,098 animations replace a pose, 941 add to it in the space of the bone, and 108 in that of its parent.
- 195 have a list that says which bone each track moves. In all others track and bone have the same number.
- 15,190 have a motion of the actor.
- 284 skeletons are in `.hkx` files and 600 in meshes. Parents always come first.

The other packings of rotations, and translations with 8 bits, are in no file, but the tool that makes animations can choose them. They are ported too, because files of mods may have them, and are compared with the game by writing such curves into a copy of a real file in memory.

## Proof

`crates/f4-oracle/tests/animations.rs` has 14 tests, all ignored as they need the game, and `f4_animation` has 27 that need nothing. The functions that call the game are in `f4_oracle::havok::animation`.

| Test | Oracle | What it shows |
|---|---|---|
| `every_animation_gives_the_same_poses` | C1 | Each animation at 8 times: start, end, beyond both, on a frame, and between frames. 11,525,672 placements |
| `every_animation_gives_the_same_poses_with_exact_roots` | C1 | The same, but the game unpacks rotations with our code, so that the rest can be compared more closely |
| `packed_rotations_are_the_same` | C1 | 200,000 random rotations for each of the six packings |
| `curves_of_all_kinds_give_the_same_poses` | C1 | 300 files with random curves of every degree, packing and precision |
| `actors_move_the_same_way` | C1 | Every motion at 8 times, and from there to another time with up to three loops in both directions, with and without something cut off |
| `tracks_move_the_same_bones`, `tracks_change_the_same_numbers` | C1 | Which track is which bone and number, by the functions of the clip generator |
| `bones_are_at_the_same_places_in_the_model`, `bones_have_the_same_names` | C1 | All 284 skeletons, at rest and in a random pose |
| `poses_are_mixed_the_same_way` | C1 | Blending with one weight and one for each bone, and both ways of adding |
| `scenes_get_the_same_transforms` | C1 | `BShkbUtils::SyncSceneGraphs`, which puts a pose into a scene |
| `skeletons_in_meshes_can_be_read` | B | Ragdolls and cloth |
| `broken_animations_never_panic` | | Real files with a changed byte |
| `time_of_a_pose` | | Measures |

### Tolerance

The same bits are not possible. The original starts divisions and roots from an estimate of the processor (`rcpps`, `rsqrtps`), which differs between makers of processors. The Rust divides and takes real roots, which is more exact and the same everywhere.

| What | May be off by | Why |
|---|---|---|
| The one part of a rotation that is not stored | 1.5 / 4096 of itself | The original does not improve its estimate of the root. The stored parts agree to 1e-7 |
| Everything else of a rotation, and sizes | 2e-6 | Rounding |
| Translations | 1e-4 game units, or 1e-4 of the length if it is more than 1 | Rounding of the points that are mixed |
| Time | 4 / 2^23 of itself, and once more the change in that time | The division of the time by the duration. It shows where something moves fast, and where a block of 255 frames ends |

### Time of a pose

Release build, 129,176 poses with 89 bones on average: 3.8 to 4.0 µs each, and 6.1 to 6.5 µs in the game's code. Reading an animation takes 18 to 20 µs, without unpacking the archive.

### Planted errors

32, one at a time. The tests against the game found 31, and the tests without it 21 of them:

- **Curves:** the points of the next span, knots one byte later, a missing alignment, 65,536 and 256 steps instead of one less, blocks one frame longer, the wrong block for the last moment, a size of 0 at rest, the wrong bits for the kind of a number.
- **Rotations:** the sign of the missing part, which part is missing, a middle that is off by one, two wrong alignments.
- **Time:** the first moment before the start, frames counted instead of the distances between them.
- **Tracks:** the two kinds of additions swapped, the order of an addition, no list of bones, the kinds of sources and the next number in animations without loss.
- **Poses:** rotations the long way round, children that move with the size of their parent, size along y, rotations not made as long as 1, a wrong parent.
- **Motion:** loops that count from the start, turns that add up, turns to the other side, an end that is not cut, loops backwards.

**Missed:** the span after a knot taken for the one before it, if the time is exactly on the knot. That is no error, as both curves have the same value there.

After that, four more tests without the game were added, for four of those that only the game had found.

## Decisions

- **Exact division and roots** instead of the processor's estimates, for the reasons above. Precision is free (HANDOFF.md, section 3).
- **Everything is checked while reading**, so that sampling cannot fail: curves keep the bytes of the file and know where their knots and points are.
- **Kept as in the original**, each with a comment and a test:
  - A time before the start gives the last moment, not the first.
  - After a loop, the motion of an actor counts from the origin, even if the animation does not start there, unless something is cut off at the start.
  - If the goal is turned like one whole cycle, loops do not add up turns.
  - The size of a bone does not move its children in the space of the model. In a scene it does.
- **Packed rotations between two keys are not exactly as long as 1**, as in the game. `Placement::transform` makes them so, as the game does for scenes.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Rotations of animations | The largest part is off by up to 1 in 2,700, and how much depends on the processor | Exact | Nobody: it is less than a tenth of a degree | `packed_rotations_are_the_same` in `crates/f4-oracle/tests/animations.rs` |
| Broken animations: knots out of order, curves beyond the data, tracks without a value | Reads other memory, or never ends | The file is refused with an error | Mods with broken files | `unusable_curves_are_errors` in `crates/f4-animation/src/animation/spline.rs`, `broken_animations_never_panic` in `crates/f4-oracle/tests/animations.rs` |
| A rotation of four zeros, which the packing with 4 bits can have | Is not a number, and the bone is gone | No rotation | Nobody: no tool writes it | `four_parts_are_made_as_long_as_1` in `crates/f4-animation/src/animation/packed.rs` |
| Animations for consoles | Turns the order of the bytes | The file is refused | Nobody: the game's files have none | none |

## Check against the skill's rules

Categories: `api-`, `closure-`, `coll-`, `conv-`, `doc-`, `err-`, `mem-`, `name-`, `num-`, `own-`, `pat-`, `perf-`, `proj-`, `lint-`, `test-`, `type-`, `unsafe-`, then `anti-`.

- **Repaired:** comments that claimed more than was measured, such as what locked bones and the numbers beside the bones are for, and how many motions do not start at the origin (`doc-`, "what is not known is said");
  an axis that is both fixed and moves was read in another way than in the game, and is an error now (`err-result-over-panic`); four cases had no test that runs without the game (`test-no-tautological`).
- **Left aside:** `mem-reuse-collections`. Each pose is a new `Vec`, as that is the simpler interface and a pose takes 4 µs with it. Change it if a full scene shows that it matters.
- **Left aside:** `type-newtype-ids` for the numbers of bones. They are places in `Skeleton::bones`, and only used for that.

## Not tested, and not done

- The `f4 view` part of M6.2, which is not in this brief.
- Partitions of skeletons, mappings between two skeletons (ragdolls) and mirrored skeletons. No file has partitions.
- Annotations of animations (names of events at times) are not read. Clips of behavior graphs may need them.
- The path of a whole clip through the game (`hkbClipGenerator`): only its functions for tracks and motions were called.
- Not run in the cloud: tests of `shader_results`. Nothing here touches them.

## For the main session

- These functions of other ledgers were ported and compared too, but their rows are not mine: `hkbClipGeneratorUtils::convertTrackPoseToBonePose` (0x1419ac9f0, `f4_animation::animation::Animation::pose`, test `tracks_move_the_same_bones`), `generateWeightedFloatSlots` with a weight of 1
  (0x1419acdf0, `f4_animation::animation::Animation::slots`, test `tracks_change_the_same_numbers`) and `BShkbUtils::SyncSceneGraphs` (0x141704940, `f4_animation::pose::Placement::transform`, test `scenes_get_the_same_transforms`). The last one also leaves alone what flags of a node forbid, which is not ported.
- Left `todo` in the same files: making animations from others (constructors, packing), sampling single tracks, poses in the space of the world, chains of bones, and constraints between bones. Some of them will turn out to have no caller.

## Slices that should follow

1. An actor that plays an animation in `f4 view`: skeleton mesh, skin, and the nodes by the names of bones.
2. The clip generator with its modes, triggers and speed, as part of behavior graphs.
3. Mappings between the skeletons of actor and ragdoll, and mirrored skeletons.

## Ledger

Marked with `cargo xtask mark -`:

```text
ported	f4_animation::animation::Animation::tracks crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141ec4120 0x141fa2aa0
ported	f4_animation::animation::Animation::read crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141ec4eb0 0x141fa34d0
ported	f4_animation::animation::spline::Spline::transforms crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141ec4150
ported	f4_animation::animation::spline::Block::read crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141fbeb60
ported	f4_animation::animation::spline::VectorTrack::at crates/f4-oracle/tests/animations.rs::curves_of_all_kinds_give_the_same_poses	0x141ec7690 0x141ec7620 0x141ec75c0 0x141ec7560 0x141ec6250 0x141ec5e60
ported	f4_animation::animation::spline::Spline::numbers crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141ec7260 0x141ec72f0
ported	f4_animation::animation::spline::RotationTrack::at crates/f4-oracle/tests/animations.rs::curves_of_all_kinds_give_the_same_poses	0x141ec7510 0x141ec7380 0x141ec73d0 0x141ec7420 0x141ec7470 0x141ec74c0 0x141ec6d50 0x141ec6620 0x141ec6790 0x141ec6900 0x141ec6a70 0x141ec6be0 0x141ec71c0 0x141ec6ec0 0x141ec6f50 0x141ec6ff0 0x141ec7080 0x141ec7120
ported	f4_animation::animation::spline::Knots::read crates/f4-oracle/tests/animations.rs::curves_of_all_kinds_give_the_same_poses	0x141ec55f0
ported	f4_animation::animation::spline::Curve::weights crates/f4-oracle/tests/animations.rs::curves_of_all_kinds_give_the_same_poses	0x141ec5930 0x141ec59a0 0x141ec5ad0
ported	f4_animation::animation::packed::Packing::unpack crates/f4-oracle/tests/animations.rs::packed_rotations_are_the_same	0x141fbf4e0 0x141fbf580 0x141fbf6d0 0x141fbfa10 0x141fbfc40 0x141fbfda0
ported	f4_animation::animation::lossless::Lossless::transforms crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141fa2ad0
ported	f4_animation::animation::lossless::Lossless::stored crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141fa34e0
ported	f4_animation::animation::lossless::Frames::source crates/f4-oracle/tests/animations.rs::every_animation_gives_the_same_poses	0x141fa3810 0x141fa3830 0x141fa3850 0x141fa3870
ported	f4_animation::motion::Motion::at crates/f4-oracle/tests/animations.rs::actors_move_the_same_way	0x141f9ea30
ported	f4_animation::motion::Motion::between crates/f4-oracle/tests/animations.rs::actors_move_the_same_way	0x141f9eb50
ported	f4_animation::motion::Motion::duration crates/f4-oracle/tests/animations.rs::actors_move_the_same_way	0x141f9f2b0
ported	f4_animation::pose::Pose::in_model crates/f4-oracle/tests/animations.rs::bones_are_at_the_same_places_in_the_model	0x1418853a0
ported	f4_animation::pose::Pose::apply crates/f4-oracle/tests/animations.rs::poses_are_mixed_the_same_way	0x141885e10 0x141886090 0x141889350
ported	f4_animation::pose::Pose::apply_to_bones crates/f4-oracle/tests/animations.rs::poses_are_mixed_the_same_way	0x141885f30
ported	f4_animation::animation::Layer::apply crates/f4-oracle/tests/animations.rs::poses_are_mixed_the_same_way	0x14198a850
ported	f4_animation::skeleton::Skeleton::find crates/f4-oracle/tests/animations.rs::bones_have_the_same_names	0x141886610
ported	f4_animation::animation::spline::Curve::weights untested: sampling calls the copies for degree 1, 2 and 3 instead, which are tested	0x141ec5780
```
