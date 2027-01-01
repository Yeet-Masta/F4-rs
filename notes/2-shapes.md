# 2-shapes: shapes and questions to them (M6.3)

No new dependency. `f4-scene` and, for its tests, `f4-oracle` now depend on `f4-physics`.

## Result

- `f4_scene::collision::system` turns the Havok data of a mesh into `f4_physics::System`: bodies, shapes, surfaces, filters, masses, triggers and joints, in the units of the game. All 180,000 blocks in the meshes of the base game read without an error, in 13 s on four cores together with unpacking them.
- `f4_physics::World` holds bodies that stand still and answers the questions of the trait `Physics`: `ray`, `ray_all`, `sweep`, `sweep_all`, `closest` and `bodies_in`, with the signatures of the trait. Bodies can be added, taken out and put elsewhere.
- Shapes: balls, capsules, solid shapes without hollows (also stretched ones), triangles with solid shapes among them, and compounds. What asks can be any of them, too.
- `Layers::collide` and `Layers::finds` decide as the game's `bhkCollisionFilter` and its filter for questions that name layers.
- A `Hit` names the body, the part of a compound, the triangle or the solid shape among triangles, and the surface.

`World` does not implement `Physics`. Half of that trait needs time (`step`, `steer`, `drive`), and functions that do nothing would look finished. The engine of M6.4 can hold a `World` and pass the questions on.

## Proof

All of it is C1, in `crates/f4-oracle/tests/havok/`. Our world and one of the game's get the same bodies of a sample of the owner's meshes, at random places, and are asked the same. All hits are compared, not only the first one: the same body, part, triangle and surface.

| Question | Compared | Found by both | Found by one |
|---|---:|---:|---:|
| Rays | 86,000 rays | 46,032 hits, up to 0.05 mm apart (1.3 mm for solids without sides) | 9 |
| Moving shapes | 15,000 ways | 78,135 hits, see below | 222 |
| What is near | 34,000 places | 431,886 answers, up to 1.4 mm apart (6 mm with capsules) | 2 |
| Bodies in a box | 37,000 boxes | 43,516 bodies | 347, all by the game |
| What collides with what | 200,000 pairs of filters, and all pairs of limbs | the same | none |

Places and masses were compared for 7,291 bodies: place, mass, center, inertia and its axes.

**Tolerances, and why**

- **Rays: 0.1 mm.** Havok divides with approximate reciprocals, and we do not. For solid shapes that are known by points only, 2 mm: both stop somewhere in the last millimeter before the radius is reached.
- **Moving shapes: 3 mm**, measured as how far the shape is from the piece when the game says that it stops. Havok's distances between shapes are good to about 1 mm. What only one of both finds is a graze: the shape never comes more than 2 mm deeper than where it starts to count.
- **Quads: 3 cm.** For moving shapes, the game takes two triangles of the file for one solid shape if they are almost in one plane. That fills the hollow between them where they are not quite. We ask each triangle, so we also say which of them was met, and the game always says the first. The largest difference seen was 1.6 cm.
- **Capsules: 1 cm**, for moving shapes and what is near. Havok takes eight points that the file has around the line of a capsule for the line itself, so its capsules are some millimeters thicker there than for rays.
- **Boxes:** the game's are larger than ours, those of compounds by up to meters. So it finds some bodies more. Ours never miss one of theirs that is hit.
- The 8 rays that only ours meet pass an edge by less than the 0.2 mm that count as met, but outside of the game's box around the triangle. Ours have a margin.

Joints have nothing in the game to be compared with in a test. The test shows that the two places of a joint are together where the file has the bodies: 128 of 170 within 5 cm, and 7 if the frames are swapped. The others belong to skeletons and the like that lie in a pose. All 128 angles of cones are within their limits.

**A mistake that the comparison found:** two shapes deep in each other counted as apart where four corners lie on a plane, once in some 10,000 tries. The unit tests now ask for a proof with each distance, as the gap along its normal has to be the same, and 3 million random pairs passed.

## Speed

One thread, release, 400 buildings in a space of 60 m, 50,000 questions. Run `questions_in_a_second` with `--release --nocapture`.

| A second | The game | Ours |
|---|---:|---:|
| Rays, first hit | 490,000 to 650,000 | 380,000 to 460,000 |
| Moving balls, all hits | 44,000 to 64,000 | 34,000 to 43,000 |
| Moving balls, first hit | not measured | 127,000 to 160,000 |

The numbers vary by 20 % from run to run, as other programs ran beside. The 400 systems are read in 10 ms and added in 32 ms.

Bodies that are added one by one made a poor tree: 290,000 rays a second, against 490,000 for a tree that is made at once. Exchanging neighbors when one is added (`Tree::exchange`) brought that to 460,000.

Not done, as nothing needs it yet: boxes of four children at once with SIMD, which the original has.

## Planted errors

22, one at a time. "By hand" are the tests that need no game files.

| Error | By hand | Against the game |
|---|---|---|
| Links of a chain with the same number do not collide | no, a case was added | yes |
| Only two bodies without a group always collide | yes | yes |
| Rays meet triangles up to 2 cm beyond an edge | yes | yes |
| The last side that a ray leaves through counts, not the first | yes | yes |
| A tenth of a capsule's side is missing | no | yes |
| Moving shapes stop 6 mm deep | yes | yes |
| A node of the tree has the box of one child only | yes | yes |
| Parts are counted from 1 | yes | yes |
| Normals are not turned with the body | no | no. Both compare normals now, and both find it |
| Shapes in each other only count as touching | yes | yes |
| Corners are taken one place further | no | yes |
| Small corners of solid pieces in the wrong order | no | yes |
| Boxes of nodes with steps of 1/225 and not 1/226 | no | yes |
| Solid pieces measured in a box that is 1 cm larger | no | yes |
| The second triangle of a quad has other corners | no | yes |
| Sides of stretched shapes stretched the wrong way | no | yes |
| Stretched shapes are not moved | no | yes |
| The number of a surface that a compound gives a part is ignored | no | **no**: all 117,435 parts in the files have none |
| The frames of joints swapped | no | yes |
| Angles measured from a right angle taken as they are | no | yes |
| The axes of the inertia not put into the body | no | yes |
| Distances where corners lie on a plane, as it was before the repair | yes | yes |

## Decisions, with reasons

- **Our own tree for each mesh, not the one of the file.** It is made in 80 µs for a building, one kind of tree serves meshes, compounds and the world, and `Mesh` stays a plain list of triangles that a mod or a test can make. The brief can be read as if the file's tree should be used: `Mesh` would need a field for it then.
- **One recursion for all questions** (`question::Question`): a line, a moving shape and a shape with neighbors differ only in how far a box is and what they ask a single piece.
- **Distances are our own algorithm**, GJK and then EPA with 64 bits, and not Havok's `hkcdGsk`, which does the same with 32 bits and approximate roots. The answer is a fact of geometry, and ours is the more exact one.
- **Moving shapes stop 1 mm after they touch**, and go through what they graze less deeply. That is what the original does with the accuracy that the game gives it.
- **`Filter` of a triangle counts only if its body is in the layer `CharacterController` (30).** This is what `hknpBSShapeCodec::decode` does. No mesh of the base game has such a body with triangles, so the 2,604 meshes with several filters behave as with one.
- **Bodies without a group are found by every question**, whatever its layers, and all bodies of meshes are without one in the files. The game gives them a group when it adds them to a world (`bhkWorld`, not ported here). Whoever adds systems has to do that, too.

## What was added to the types of `f4_physics`

| Type | New | For |
|---|---|---|
| `Shape::Sphere` | `center` | 51 balls that are not at the origin |
| `Shape::Convex` | `sides` | Rays meet the sides moved out by the radius. `Shape::block` makes one by hand |
| `Mesh` | `solids`, `radius` | Solid shapes among the triangles, and how far other shapes stay away |
| `Material` | `filter` | See above |
| `Body` | `is_trigger`, `top_speed` | Bodies that only notice, and those with another highest speed |
| `Joint` | `lean`, `length`, `stiffness`, `friction`, `motor` | Cones, springs, soft limits, friction, motors |
| `Hit` | `part`, `solid` | Which piece it is |
| `Bounds` | functions | |

## Not tested, or not possible yet

- A surface that a compound gives one of its parts (`shapeTag`): no file has one.
- **Ground (`Shape::Heights`)**: no question finds it. It can be added, and the documentation of `World` says so.
- **What the numbers of joints mean to a solver**: signs of angles, the strength of joints that break (taken for a force), friction and motors. M6.4 will show it. `Limit` of an axis and `Lean` are as in the file.
- Bodies in another size (`Transform::scale`) only have tests by hand, as Havok's bodies cannot be scaled: the game makes other shapes then.
- Compounds and meshes that ask. They are taken apart into their solid pieces, and only solid shapes were compared.
- Meshes of add-ons: only the base game was read. `1-hkx` has read all of them, and no class is new in those.
- Ragdolls in `.hkx` files: `system` should read them, but was not tried.
- Parts of compounds that the running game switches off or moves. Files have none that are off.
- Whether the game itself asks with other settings than Havok's defaults somewhere.
- Several threads. `World` is `Sync`, and questions take `&self`.

## Rows for CHANGES.md

| What | Original | Here |
|---|---|---|
| Shapes that move against two triangles in almost one plane | Stop up to some centimeters before them where there is a hollow | Stop at the triangles |
| Capsules against moving shapes | Some millimeters thicker than their radius | As thick as their radius, as for rays |
| Boxes around compounds | Up to meters too large | Closer, so fewer bodies are looked at |

## For the main session

- **Dependencies:** lines were added to `crates/f4-scene/Cargo.toml` and `crates/f4-oracle/Cargo.toml`, and `pub mod collision` to `crates/f4-scene/src/lib.rs`. My brief does not name these files, but its module cannot exist without them.
- **`f4_oracle::havok`** has rays only and hides its addresses, and is not mine to change. So `tests/havok/original.rs` makes its own world. The two should become one.
- **Rows of `bshavok`** are not mine to mark. These two are ported:
  `cargo xtask mark ported "f4_physics::layers::Layers::collide crates/f4-oracle/tests/havok/filters.rs::filters_decide_as_in_the_game" 0x141d88e60`
  `cargo xtask mark ported "f4_physics::layers::Layers::finds crates/f4-oracle/tests/havok/filters.rs::filters_decide_as_in_the_game" 0x141d8b950`
- DECISIONS.md, "What M6.3 and M6.4 have to know", number 1: rays count as met up to 0.2 mm beyond an edge, whatever the distance. Along a flat triangle that can be far.

## Slices that should follow

1. Ground: `hknpHeightFieldShape` and `bhkHeightField`, as a `Shape::Heights` that questions find.
2. The layers of the plugins: `Layers` from the `COLL` records (`BGSCollisionLayer`), and the groups that `bhkWorld` gives to what it adds.
3. M6.4: bodies that move, on top of `World`.
4. Use it: the camera of `f4 walk` against walls.

## `mark` commands

With `T=crates/f4-oracle/tests/havok/shapes.rs`:

```
cargo xtask mark ported "f4_physics::world::World::ray $T::rays_meet_the_same" 0x14151fc50 0x14178c1d0
cargo xtask mark ported "f4_physics::world::World::sweep $T::moving_shapes_meet_the_same" 0x14151fd40 0x14178c460
cargo xtask mark ported "f4_physics::world::World::closest $T::what_is_near_is_the_same" 0x14151ff30 0x14178d920
cargo xtask mark ported "f4_physics::world::World::bodies_in $T::boxes_have_the_same_bodies" 0x14151f470 0x14178b900
cargo xtask mark ported "f4_physics::cast::ball $T::rays_meet_balls_at_the_same_place" 0x1415e8300
cargo xtask mark ported "f4_physics::cast::capsule $T::rays_meet_the_same" 0x1415e7870
cargo xtask mark ported "f4_physics::cast::triangle $T::rays_meet_the_same" 0x1417b85c0
cargo xtask mark ported "f4_physics::cast::points $T::rays_meet_the_same" 0x14150e650 0x14150eb00 0x141511bb0
cargo xtask mark ported "f4_physics::question::Line::ask_solid $T::rays_meet_the_same" 0x14164f9a0 0x1416e0120
cargo xtask mark ported "f4_physics::form::Form::ask $T::rays_meet_the_same" 0x14157cd30 0x1415227b0 0x141542610
cargo xtask mark ported "f4_physics::form::Form::ask $T::moving_shapes_meet_the_same" 0x14157cfe0 0x141522cc0 0x141542e30
cargo xtask mark ported "f4_physics::form::Form::ask $T::what_is_near_is_the_same" 0x1415807a0 0x141523020 0x141543450
cargo xtask mark ported "f4_physics::form::Form::ask_piece $T::rays_meet_the_same" 0x1415ef770 0x1415f1cf0 0x14152caa0 0x141551d50
cargo xtask mark ported "f4_physics::form::Form::ask_piece $T::what_is_near_is_the_same" 0x1415f4270 0x14152c5d0 0x141551210
cargo xtask mark ported "f4_physics::form::Form::ask_piece $T::moving_shapes_meet_the_same" 0x14152aa80 0x14154db80
cargo xtask mark ported "f4_physics::form::Form::bounds_at $T::boxes_have_the_same_bodies" 0x14164e960 0x1416df4c0 0x1415268e0 0x141546c60
cargo xtask mark ported "f4_physics::distance::closest $T::what_is_near_is_the_same" 0x1414c25d0 0x141508400 0x14150b4e0
cargo xtask mark ported "f4_physics::distance::meeting $T::moving_shapes_meet_the_same" 0x1414c3620
cargo xtask mark ported "f4_scene::collision::mesh::Tables::solid $T::rays_meet_the_same" 0x1415e17d0 0x1415e28d0 0x14159a5b0 0x14159a750
cargo xtask mark ported "f4_scene::collision::mesh::Section::bounds_of $T::rays_meet_the_same" 0x1418030c0
cargo xtask mark merged 0x1414c25d0 0x1414e9aa0 0x141520060 0x1415241d0 0x141543e80 0x141578bd0 0x141581470 0x1416031b0 0x14165ed60 0x141e0a600 0x141e0c750 0x141e0e670 0x141e106c0
```

47 rows are `ported` and 12 `merged`. The machine code of the 12 is the same but for addresses; three more that look like copies (`0x14178e8a0`, `0x1417bc110`, `0x141994ef0`) differ a little and stay `todo`.
About 340 other rows of the same area stay `todo`: templates of the trees for each question, the parts of `hkcdGsk`, and versions with a mask of parts or that only ask whether anything is there. Most can become `merged` or `dropped`, but each has to be looked at.

## Review against the skill `rust-port`

Over the whole diff: `own-`, `err-`, `mem-`, `num-`, `api-`, `type-`, `trait-`, `conv-`, `const-`, `pat-`, `closure-`, `coll-`, `name-`, `doc-`, `test-`, `unsafe-`, `lint-`, `proj-`, `perf-`, `anti-`, and `references/house-style.md`.

Repaired:

- A compound that has itself as a part, or a breakable joint that wraps itself, would have been read without an end. Both are errors now (`err-result-over-panic`).
- `pat-exhaustive-enum`: two `_` hid kinds of shapes.
- `api-types-send`: `World` is proven to be `Send + Sync` when it is compiled.
- `anti-over-abstraction` and house style: a parameter for a unit that was always 1.
- `type-no-stringly`, `clippy::type_complexity`: pairs of a surface and its filter became the struct `Surface`.
- `test-no-tautological`: distances are checked by what their normal proves, not by the code that found them.
- `perf-profile-first`: the tree was changed after measuring, with the numbers above.

Left aside, with the reason:

- `type-no-stringly` for the names of Havok's classes and members: as in `notes/1-hkx.md`. They end in `collision::fields`.
- `test-criterion-bench`: one test that prints numbers of both engines says what was asked, without a new dependency.
- `test-proptest-properties`: the other tests against the game use `f4_core::random` with fixed seeds, and so do these.
- `num-cast-try-from` for `u32` to `usize`, as everywhere in the repository, and for members that the file has in 32 bits.
- `unsafe-miri-ci`: the only `unsafe` code calls the game.
