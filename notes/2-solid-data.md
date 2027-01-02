# 2-solid-data: what the files know of solid things (M6, H12b)

No new dependency. Begun at `claude/2-train12`, which is in `main` now.

**Changed outside of the slice's own files:** the shared type `Shape` has two new fields, since the brief asks where this data should live. `Shape::Convex` has `corners`, and `Mesh` has `seams`. What makes a `Shape::Convex` by hand needs one more line, `corners: Vec::new()`. So `f4-physics` has small changes in `shape.rs`, `size.rs`, `hull.rs`, `mass.rs`, `question.rs` and `form.rs`. Neither `Found` nor `Contact` has changed.

## What there is

| What | Where |
|---|---|
| `Corners`: the corners of a side, and how far it may turn (`spread`) | `f4_physics::shape`, read by `f4_scene::collision::shape` |
| `Seams`: which triangles are one piece with the next one, and which lie inside of a surface | `f4_physics::shape`, read by `f4_scene::collision::mesh` |
| `Shape::ROUND_PART_OF_CAPSULE` | 0.99, see below |

**Nobody tells the engine anything.** A shape brings its data along, whichever way its body comes in: in a `System`, through `Bodies`, in another size or joined. `know_corners`, `know_seams` and the two tables behind them are gone. Without corners or seams, contacts find them as before.

## Capsules: more than the brief said

Files have 99 % of the radius, but the original does not use the whole one everywhere. Dividing in the reader alone would have made rays and masses wrong:

| | Capsule of its own or in a compound | One of the solids of a mesh |
|---|---|---|
| Contacts, sweeps, what is near | whole | as in the file |
| Rays | 99 % | as in the file |
| Weight | 99 % | none of its own |

`Shape::Capsule` has the whole radius, and rays and weights take 99 % of it. Joining puts the 99 % into the mesh, as in the game: over all meshes 550 of 527,510 rays differ, as before this slice, and 1,427 would with the whole radius. Rays at capsules are 0.005 mm off at most.

## Solids in another size

45,367 bodies of the base game are a `hknpScaledConvexShape`, and 100,097 with the add-ons. In the base game, all but 13 files have them fixed. They have the corners of the solid that they are made from. Their angle is 0 unless they grow by the same along all axes, as `getSupportingFace` gives it. Two other choices were tried against the game, with 11,000 contacts:

| Angle | Contacts that only one world keeps | At other points |
|---|---|---|
| 0 | 1 | 231 |
| By `getFaceInfo`, which makes it smaller | 1,111 | 299 |
| That of the solid that it is made from | 1,279 | 419 |

The same holds for `System::for_size`.

## Proof

Profiles `exe base meshes`, `plugins` for the tests of ground, and `dlc` for all meshes. All in `crates/f4-oracle/tests/`.

| Test | What is compared |
|---|---|
| `contacts/steps.rs` (C1) | The scenes of `2-contacts`, only with data from our reader: the same pairs, contacts and points as with what the test read itself |
| `contacts/steps.rs::solid_bodies_touch_stretched_ones_at_the_same_points` (C1, new) | 1,430 contacts in both, 1 in one only, 0 kept by one only, 55 at other points |
| `contacts/known.rs` (new) | Corners, angles and seams against the files, which the test reads in its own way |
| `scene_bodies/sides.rs` (C1, new) | Corners and angles against `getFaceVertices` and `getSupportingFace` of the game's own shapes, in four sizes |

With `F4_ALL`, `known.rs` takes all 277,686 collisions of the base game and its add-ons (17 seconds in release, profile `dlc`), and nothing differs:

| | |
|---|---|
| Solids, those without sides | 220,592, 110 |
| Stretched ones, those by the same along all axes | 100,097, 131 |
| Sides, those with an angle of 0 in a solid that is not stretched | 8,418,756, 259,656 |
| Meshes, those without triangles | 169,582, 559 |
| Meshes that have no bits at all for pairs, for triangles inside | **none, none** |
| Meshes with triangles in which no pair is set, no triangle is inside | 3,203, 65,950 |
| Triangles, pairs, triangles inside | 95,721,590, 20,619,332, 24,431,197 |
| Capsules, stretched ones | 4,313, 71 |

Also with `F4_ALL`, `sides.rs` has compared 426,408 sides: all have the same corners. 6 are up to 5 mm elsewhere, in thin solids in another size (`size.rs`, not new). For 84, only one world has an angle, as rounding decides whether a cube grows by the same along all axes. Plates thinner than 0.01 mm are left out of that.

### Errors that were planted

16, one at a time. The tests without the game are those of `f4-physics` and `f4-scene`.

| Error | Without the game | Beside the game or files |
|---|---|---|
| Capsules keep the radius of the file | no | contacts, rays, weights |
| Rays meet all of a capsule | yes | rays |
| Rays meet 99 % of capsules in meshes | yes | rays |
| Capsules weigh as much as their whole radius | yes | weights |
| Joined capsules keep the whole radius | no; `capsules_lose_the_block_inside_once` was added and finds it | only with `F4_ALL` |
| Corners begin one place later | no | `known`, `sides`, five scenes |
| Angles of stretched solids stay | yes | `known`, `sides`, the new scene |
| Angles of evenly stretched solids go | yes | no |
| Known corners are not used | yes | two scenes |
| Sections with twice the numbers | no | `known`, both scenes with meshes |
| The second triangle lies inside if the first does | no | `known`, both scenes with meshes |
| A single triangle can begin a pair | no | **no**: no file sets that bit |
| Pairs the other way round | no | `known`, both scenes with meshes |
| Triangles inside are like any other | yes | both scenes with meshes |
| Pairs are found from corners, whatever the file says | yes | both scenes with meshes |
| Joined meshes forget their seams | yes | no |

## What was not tested

- **Seams of joined meshes against the game.** The original works out anew for the whole which triangles lie inside (`flagInteriorTriangles`). Ours keep what each mesh knew, so the edge between two joined floors is still felt.
- **Stretched things that move on a mesh.** The original probably takes triangles inside of a surface as any other for these, as their class is not made for it. Ours does not. Few files have one that moves, and things that are placed in another size.
- The 71 stretched capsules: only by what the class does.

## Found in other files

- All tests of `havok` together take 5 minutes in debug on 4 threads. `shapes::moving_shapes_meet_the_same` and `what_is_near_is_the_same` alone take more than 2. This slice added none there.
- `several_bodies_become_one_of_the_same_shape` did not start Havok, and crashed if it ran first. Repaired, in a commit of its own.
- `notes/2-objects.md` says 366 rays at another surface for joined bodies. It is 561 at `2-train12` already, before this slice.
- The test of the game's rays allowed shapes near capsules to be 10 mm off. Now it is 3 mm.

## Review by the rules of `rust-port`

Checked: `own`, `err`, `num`, `api`, `type`, `name`, `doc`, `test`, `unsafe`, `coll`, `anti`. Repaired: a limit in `sides.rs` that no longer counted, and a comment about files without bits, of which there are none. Left aside: `test-proptest-properties` for the corners, as every file there is has been compared.

## Decisions, with reasons

- **In the shape, and not in `System` or a table beside it.** Shapes are also made from others (another size, joined), and `Bodies` gives them to the engine in several ways. A table would have to follow all of these.
- **Seams are an `Option`.** A mesh that a file describes knows that it has no pairs; one that we make does not know.
- **All corners of a solid count or none.** No file has sides that cannot be right.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Boxes around stretched solids | Boxes around turned boxes, so that things count as near that are not | Fit the solid | Nobody: it takes less time | `solid_bodies_touch_stretched_ones_at_the_same_points` |

## Ledger

No row was marked, as the brief names none. These could be, with the tests above:

```
ported	f4_physics::shape::Corners::stretched crates/f4-oracle/tests/scene_bodies/sides.rs::sides_have_the_same_corners_in_any_size	0x1416dfe50 0x1416dfaf0
ported	f4_physics::engine::contact::solid::Solid::capsule crates/f4-oracle/tests/contacts/steps.rs::solid_bodies_touch_at_the_same_points	0x141658f90
```

## Slices that should follow

Small: triangles inside of joined meshes (0x14157e250, `flagInteriorTriangles`, 130 lines), once `2-stacks` or `2-combined` puts something on joined floors.
