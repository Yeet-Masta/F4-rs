# 2-pose-tools: from one skeleton to another

No new dependency. In files of `2-animations`, one function of `pose.rs` became `pub(crate)`, and `lib.rs` has the lines for the new modules.

## Result

| For | In `f4_animation` |
|---|---|
| From an actor to its ragdoll and back | `Mapping::read(object)` takes a `hkaSkeletonMapper`. `Mapping::pose(pose, local, distances)` gives the pose of the other skeleton, with chains, bones without a partner, and bones whose distance is locked |
| Left and right swapped | `Mirror::read(object, skeleton)` takes the `hkbMirroredSkeletonInfo` of a character. `Mirror::pose` and `Mirror::motion` swap the sides |
| Moving single bones | `reach::MovingPose`: ask for a bone and move it, in the space of its parent or of the model. Its children follow or stay. Only what is asked for is worked out |
| The world | `Pose::at(place)`, and back with `Placement::inverse` and `MovingPose::from_model` |
| Arms and legs | `reach::Limb::reach`: a limb with a hinge bends and turns until its end is at a goal, within limits, in part or in full |
| Looking at something | `reach::Gaze::look_at`: within a cone, or with a limit for each side, and from an eye that is beside the bone |
| Feet on the ground | `feet::Foot::place`, once for each frame. It feels for the ground below heel and toe, turns the foot with the slope, and can hold it still |
| Families of bones | `Skeleton::chain`, `descendants`, `ancestors` |

**What it takes from others:** the ground. `Foot::place` gets a function from the start and end of a line in the world to where it meets the ground (`feet::Ground`). `2-shapes` has the rays, and the one who connects them leaves out what the foot may not stand on.
Everything else comes as plain data: the numbers of `Limb`, `Leg`, `Gaze` and `Step` are in the classes of behavior (`hkbFootIkDriverInfo`, `hkbHandIkDriverInfo` and others), which step E of `notes/2-behavior-start.md` ports.

## What the files have

- 86 mappings in 43 files, two for each skeleton with a ragdoll. All are of the kind for ragdolls, have at most 6 chains, and keep bones without a partner beside their parents. None has partitions.
- 328 characters have a mirror, all along x. Only 39 have a list of pairs; in the others each bone is its own. 326 are in folders for characters and were read with their skeletons.
- 284 skeletons in `.hkx` files. All of them took part in the tests with random bones.

## Left out, as nothing in the game calls it

| What | Why |
|---|---|
| Chains of bones of any length that reach a goal (CCD) | The executable has no such solver |
| Mappings for animations of another skeleton (`mapPoseLocalSpace`) | Only the clip generator asks for them, by the names of files that a character lists, and the lists of all 328 are empty. No file has a mapping of this kind. `Mapping::read` refuses them with an error |
| Making a mapping from two skeletons (`hkaSkeletonMapperUtils`) | Nothing calls `createMapping`. The one function for scaling a mapping belongs to `hkbProjectAssetManager::loadProject`, which nothing calls either |
| Checks of mappings and poses, pairs of bones by their names, mirroring of whole poses in `hkaMirroredSkeleton` | No caller and no table with their address |
| Partitions | No file has them |

`hkaLookAtIkSolver` is different: only `hkbLookAtModifier` calls it, a class that no file of the game has, but that is registered, so that a behavior of a mod can have it. It was ported as the brief names it.
The game's own `BSLookAtModifier` turns bones with functions of its own in `src/Havok/behavior/custom`.

## Proof

`crates/f4-oracle/tests/pose_tools/` has 10 tests, all ignored as they need the game or its files. `f4_animation` has 34 new ones that need nothing. `original.rs` calls the game, `main.rs` compares.

| Test | Oracle | What it shows |
|---|---|---|
| `every_mapping_gives_the_same_poses` | C1 | All 86 mappings with 20 poses each: at rest, bent, and random, with each of the three ways to keep distances. 218,640 placements |
| `moved_bones_are_at_the_same_places` | C1 | All 284 skeletons: 6 poses each, whose bones are moved and asked for 30 times in any order, with children that follow or stay |
| `poses_are_the_same_in_the_world` | C1 | Model, parents and world in all directions, and one bone alone |
| `bones_have_the_same_families` | C1 | Chains, and the bones below and above |
| `mirrored_poses_are_the_same` | C1 | All skeletons, with the pairs as they are and random ones, along x and any other axis, for poses, additions and motions |
| `mirrors_of_all_characters_can_be_read` | B | 326 characters with the skeletons that they name |
| `limbs_reach_the_same_places` | C1 | 5,013 random limbs, goals, limits, strengths, grips and twist bones. Each eighth has its goal exactly the other way |
| `heads_look_at_the_same_places` | C1 | 200,000 random looks, also whether the target is in range |
| `feet_stand_on_the_ground_in_the_same_way` | C1 | 117 legs walk 60 frames each over tiles with random heights, slopes and holes, many of them equally steep. Both have to feel for the ground at the same places, as often, and in the same order |
| `feet_have_the_same_speed_at_first` | C1 | The numbers that a foot begins with |

### Tolerance

As in `notes/2-animations.md`, the same bits are not possible, as the original starts roots and divisions from an estimate of the processor.

| What | May be off by | Why |
|---|---|---|
| Moved and mirrored bones, the world | 3e-6 | Rounding |
| Mapped poses | 3e-5 | Chains turn by a rotation that is made of two roots |
| Limbs | What the test's `doubt` says: a few units in the last place, divided by the sine of the angle at the hinge | An angle comes from its cosine, which says little near 1 and -1. All 5,013 were within 1e-4 |
| Looks | 1e-3, and with an eye beside the bone what `eye_doubt` says | The same, and the original makes the correction for the eye out of fourth powers of the distance. 124,244 were within 1e-5 |
| Feet | 1e-3, and 5e-3 game units for where they stand | The two above together, and it adds up over the frames |

Left out of the comparison: limbs of which two bones are at the same place. There the original bends by an angle that is not a number, or any, and ours does not bend.

### Planted errors

67, one at a time. The tests against the game found 65, and the tests without it 36. Each was found by at least one of them:

- **Mappings (10):** the order of a product, both kinds of distances, a chain that does not turn, turns on the wrong side or goes through its bones the wrong way, its end without what is beside it, bones without a partner left out.
- **Turns and points (6):** the size of a bone left out for a point, the axis of half a turn, a part of the way taken for all of it.
- **Moved bones (5):** the wrong direction between two spaces, children that stay taken for those that follow, places that are out of date.
- **Limbs (10):** the parts along the hinge added, no smallest or largest angle, bending the wrong way, strengths and the largest step left out, grip and twist bones mixed up.
- **Looks (8):** the strength, the eye on the other side, sides swapped, the widest angle, the order of both turns.
- **Mirrors (6):** the sign, additions, how near a rotation by quarters is and which ones there are, the partner, the axis.
- **Feet (22):** the steepest slope, which of two floors counts, the slope between them, every speed, when a foot is held and let go, both limits of the height, and everything that it remembers.

**Missed by the game's tests:** a chain whose end is exactly the other way, and a pose from the model with too few bones, which the original cannot have. Tests without the game find both.
At first four more were missed. So limbs got goals that are exactly the other way, and the floor got tiles that are equally steep.

## Decisions

- **`MovingPose` asks with `&mut self`**, as it works out what is missing. That is the original's way, without flags that callers see. An enum says which of the two places of a bone are true.
- **A point of a bone moves with the size of the bone, and another bone that hangs from it does not.** The original has both, and the tests show both. `Placement::point` is the first, `parent * child` the second.
- **Limits are angles**, not their cosines, and lengths and strengths are as in the original.
- **Pairs of a mapping are checked when it is read**, so that `pose` cannot fail. Chains know their bones from then on.
- **Functions for `Skeleton` and `Pose` are in `reach/moving.rs`**, as `skeleton.rs` and `pose.rs` belong to another task. They can move there.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A limb whose two bones are at the same place | Bends by an angle that is not a number, or by any | Only points at the goal | Nobody: no skeleton has such a limb | `a_limb_without_length_only_points` in `crates/f4-animation/src/reach/limb.rs` |
| An eye that is beside the line on which a head looks | The correction is off by a degree or so if the eye is near that line | Exact | Nobody: only a class that no file has uses it | `the_eye_looks_at_the_target_and_not_the_neck` in `crates/f4-animation/src/reach/gaze.rs` |
| A leg that is raised as high as it stands | Divides 0 by 0, so that what follows is not known | Counts as raised | Nobody: no such leg is known | `smoothing_depends_on_the_way_and_on_the_foot` in `crates/f4-animation/src/feet.rs` |
| Mappings and mirrors with bones that there are not | Reads other memory | The file is refused with an error | Mods with broken files | none |

Found, and **not** fixed, as how actors move is "feel":

- **Slopes up to 58 degrees count as ground for a foot.** `castFoot` takes the cosine of 45 as if that were radians. It was surely to be 45 degrees.
- **A limb misses its goal a little** if its bones are not at a right angle to the hinge: the parts along the axis are subtracted and not added (`Limb::bend`).
- **A head turns toward what is behind it as if it were in front**, as the angle comes from a sine. `hkbLookAtModifier` turns the look off for such targets.
- **On an edge with equally steep sides, a foot stands on the lower side.**
- For `2-behavior-graph`: without partitions, `hkbMirrorModifierUtils::modifyInternal` mirrors each bone with the axes of the bone itself, and the clip generator with those of its partner. `Mirror::pose` does the latter.

## Check against the skill's rules

Categories: `api-`, `closure-`, `coll-`, `conv-`, `doc-`, `err-`, `mem-`, `name-`, `num-`, `own-`, `pat-`, `perf-`, `proj-`, `lint-`, `test-`, `type-`, `unsafe-`, then `anti-`.

- **Repaired:** comments that gave reasons that nobody knows (`doc-`, "what is not known is said"); children of a moved bone that kept an old place, found by the first test without the game (`test-no-tautological`);
  a division of 0 by 0 and a limb without length (`num-`); objects of the game in memory that was not surely aligned to 16 bytes (`unsafe-sound-abstractions`).
- **Left aside:** `type-newtype-ids` for the numbers of bones, as in `2-animations`: they are places in `Skeleton::bones`. Methods that take one say that they panic (`doc-panics-section`), and `MovingPose::has` asks.
- **Left aside:** `mem-reuse-collections`. Mapping and mirroring give a new `Pose`. Nothing was measured.
- **Left aside:** `test-proptest-properties`. Random skeletons come from files, so that the game can load them, and a fixed seed gives the same cases each time.

## Not tested, and not done

- Nothing was seen: no actor moves in `f4 view` yet.
- No unit test without the game reads a mapping or mirror, as that needs a whole packfile. `every_mapping_gives_the_same_poses` and `mirrors_of_all_characters_can_be_read` read all of the owner's. Their errors for broken files have no test.
- The callers of all this in `src/Havok/behavior` (`hkbFootIkDriver`, `hkbHandIkDriver`, `hkbRagdollDriver`, `BSLookAtModifier`) are not ported. They move the hips, choose the goals and smooth them.
- How long it takes was not measured.

## Slices that should follow

1. Finding the pose of an animation that is nearest to one that lies on the ground, for getting up (`hkaPoseMatchingUtility`, 5 functions, still `todo`). It needs only `Pose`.
2. Feet and hands in behavior graphs: `hkbFootIkDriver` and `hkbHandIkDriver` (step E of `notes/2-behavior-start.md`), with the rays of `2-shapes`.
3. Ragdolls that follow an animation: `hkbRagdollDriver`, with `Mapping`.
4. `BSLookAtModifier`, which is what people look at things with.

## Ledger

Marked with `cargo xtask mark -`:

```text
ported	f4_animation::mapping::Mapping::pose crates/f4-oracle/tests/pose_tools/main.rs::every_mapping_gives_the_same_poses	0x1418733e0
ported	f4_animation::mapping::Chain::apply crates/f4-oracle/tests/pose_tools/main.rs::every_mapping_gives_the_same_poses	0x141876ef0
ported	f4_animation::mapping::Pose::keep_distances crates/f4-oracle/tests/pose_tools/main.rs::every_mapping_gives_the_same_poses	0x1418863a0 0x141886510
generated	f4_animation::mapping::Mapping	0x141873340 0x1418733a0 0x1418777d0 0x141877d70 0x141988850 0x1419888f0 0x141988900
ported	f4_animation::reach::moving::Pose::at crates/f4-oracle/tests/pose_tools/main.rs::poses_are_the_same_in_the_world	0x141885580 0x141885710 0x141885920 0x141885aa0
ported	f4_animation::reach::moving::MovingPose::in_model crates/f4-oracle/tests/pose_tools/main.rs::poses_are_the_same_in_the_world	0x1418853d0 0x1418872c0
ported	f4_animation::reach::moving::MovingPose::from_model crates/f4-oracle/tests/pose_tools/main.rs::poses_are_the_same_in_the_world	0x141885550
ported	f4_animation::reach::moving::Skeleton::chain crates/f4-oracle/tests/pose_tools/main.rs::bones_have_the_same_families	0x141886730
ported	f4_animation::reach::moving::Skeleton::descendants crates/f4-oracle/tests/pose_tools/main.rs::bones_have_the_same_families	0x141886ce0
ported	f4_animation::reach::moving::Skeleton::ancestors crates/f4-oracle/tests/pose_tools/main.rs::bones_have_the_same_families	0x141886f40
ported	f4_animation::reach::moving::MovingPose::new crates/f4-oracle/tests/pose_tools/main.rs::moved_bones_are_at_the_same_places	0x1418bc930
ported	f4_animation::reach::moving::MovingPose::into_pose crates/f4-oracle/tests/pose_tools/main.rs::moved_bones_are_at_the_same_places	0x1418bc8f0 0x1418bca10 0x1418bd750 0x1418bd7b0
ported	f4_animation::reach::moving::MovingPose::into_model crates/f4-oracle/tests/pose_tools/main.rs::moved_bones_are_at_the_same_places	0x1418bc910 0x1418bccc0 0x1418bd780 0x1418bd7f0
ported	f4_animation::reach::moving::MovingPose::set_in_parent crates/f4-oracle/tests/pose_tools/main.rs::moved_bones_are_at_the_same_places	0x1418bce80
ported	f4_animation::reach::moving::MovingPose::set_in_model crates/f4-oracle/tests/pose_tools/main.rs::moved_bones_are_at_the_same_places	0x1418bd380
ported	f4_animation::reach::moving::MovingPose::in_model crates/f4-oracle/tests/pose_tools/main.rs::moved_bones_are_at_the_same_places	0x1418bdd50
ported	f4_animation::skeleton::Skeleton::rest_pose crates/f4-oracle/tests/pose_tools/main.rs::mirrored_poses_are_the_same	0x1418bd830
ported	f4_animation::mirror::Mirror::new crates/f4-oracle/tests/pose_tools/main.rs::mirrored_poses_are_the_same	0x141986bf0 0x141987010 0x1419872d0 0x141987600 0x141987690 0x141988090 0x1419881d0
ported	f4_animation::mirror::Mirror::partner crates/f4-oracle/tests/pose_tools/main.rs::mirrored_poses_are_the_same	0x1419876b0
ported	f4_animation::mirror::Mirror::place crates/f4-oracle/tests/pose_tools/main.rs::mirrored_poses_are_the_same	0x141986e40 0x1419875e0
ported	f4_animation::mirror::Mirror::motion crates/f4-oracle/tests/pose_tools/main.rs::mirrored_poses_are_the_same	0x141986e20
ported	f4_animation::mirror::straightened crates/f4-oracle/tests/pose_tools/main.rs::mirrored_poses_are_the_same	0x1419880b0
generated	f4_animation::mirror::Mirror	0x141986d50 0x141988610
ported	f4_animation::reach::limb::Limb::reach crates/f4-oracle/tests/pose_tools/main.rs::limbs_reach_the_same_places	0x1418be770
ported	f4_animation::reach::gaze::Gaze::look_at crates/f4-oracle/tests/pose_tools/main.rs::heads_look_at_the_same_places	0x142036060
ported	f4_animation::reach::gaze::Range::limit crates/f4-oracle/tests/pose_tools/main.rs::heads_look_at_the_same_places	0x142036d00 0x142036ed0
ported	f4_animation::feet::Foot::place crates/f4-oracle/tests/pose_tools/main.rs::feet_stand_on_the_ground_in_the_same_way	0x14171ed10
ported	f4_animation::feet::Leg::feel crates/f4-oracle/tests/pose_tools/main.rs::feet_stand_on_the_ground_in_the_same_way	0x14171f9f0
ported	f4_animation::feet::Foot::smoothed crates/f4-oracle/tests/pose_tools/main.rs::feet_stand_on_the_ground_in_the_same_way	0x141720020
ported	f4_animation::feet::Foot::in_air crates/f4-oracle/tests/pose_tools/main.rs::feet_stand_on_the_ground_in_the_same_way	0x141720130
ported	f4_animation::feet::Foot::new crates/f4-oracle/tests/pose_tools/main.rs::feet_stand_on_the_ground_in_the_same_way	0x14171ec60
ported	f4_animation::feet::Speed::default crates/f4-oracle/tests/pose_tools/main.rs::feet_have_the_same_speed_at_first	0x14171ec00
generated	f4_animation::feet::Leg	0x14171eb80
generated	f4_animation::feet::Foot	0x1417202b0
dropped	the empty answer of an interface for rays, for which f4_animation::feet::Foot::place takes a function	0x14171eb60 0x14171eb70
dropped	only for animations of another skeleton: no file has such a mapping, and no character names one	0x141874120 0x141874150 0x141874270 0x1418743a0 0x1418743d0 0x1418747c0 0x1418747d0 0x1418749d0 0x141875440 0x141876e40 0x141876f90
dropped	only makes new mappings, which nothing asks for: the files have theirs	0x1419a47e0 0x1419a4ad0 0x1419a4b20 0x1419a52c0 0x1419a85e0 0x1419a8930 0x1419a8990 0x1419a8e30 0x1419a9280 0x1419a93d0 0x1419a9480 0x1419a9690 0x1419a97f0 0x1419a98c0 0x1419a9980 0x1419a9ae0 0x1419a9b30 0x1419aa010 0x1419aa570 0x1419aaa40 0x1419aaa60 0x1419aaa80 0x1419aaaa0 0x1419aad80 0x1419aaed0 0x1419ab080 0x1418869b0
dropped	only hkbProjectAssetManager::loadProject calls it, which nothing calls	0x1419a88a0
dropped	nothing calls it, and no table has it	0x1418742f0 0x141874af0 0x141874d00 0x1418753e0 0x141885380 0x1418861f0 0x141887300 0x141887460 0x1418bd9a0 0x1418be050 0x1419877f0 0x141987a10 0x141987cc0 0x141987ea0 0x141988130
dropped	nothing calls it: its callers have copies of their own, which are compared	0x1418be430 0x1418c0790 0x1418c0970
dropped	only for partitions of a skeleton, which no file has	0x141987620 0x141987640
dropped	only for the original's own reader of files, in whose place f4_formats::hkx::Packfile is	0x1418ba8a0 0x1418ba8d0 0x1418ba8e0 0x1419b3e90 0x1419b3ea0 0x1419b3eb0 0x1419b3ec0 0x1419b3ee0 0x142ae2410 0x142ae2480 0x142ae4d80 0x142ae4de0 0x142ae4e60 0x142ae4e70 0x142ae4ed0
```
