# 2-solids: make solid shapes, and weigh them (M6.3, slice 4)

No new dependency. The branch began at `claude/2-train5`, which is in `main` now.

## Who in the game asks for what

Found by following calls and tables of virtual functions in the executable, and by reading all 23,379 blocks with collision in `Fallout4 - Meshes.ba2`.

| What | Who asks | Done |
|---|---|---|
| A solid around points | The mass of a solid shape without one; `hknpConvexShape::createFromAabb` | `Polyhedron::around` |
| Its sides moved out by a radius | The same mass | `Polyhedron::grown` |
| A block with a radius | Triggers and collision boxes that are placed in cells, water, the edge of the loaded area, a body for each actor | `Shape::block_in` |
| Mass, center and inertia of a shape | Bodies that are joined, taken apart or made to fall (`rebuildMotionMassProperties`, `hknpMotionCinfo`), resized ragdolls | `Mass::of` |
| The simplified form of a solid | Only the block above, so eight corners | Not ported, see below |
| Shrinking, flat hulls, hulls of discs | Nobody, or only the simplified form | Not ported |
| Triangles of a shape, to show it | Nobody: the tables lead only from one shape to the shapes in it | Not ported |

The 23,379 blocks have 28,155 bodies:

| Kind of shape | Bodies | That can move | With a mass in the file |
|---|---:|---:|---:|
| Solid with sides | 6,855 | 4,300 | all |
| Solid, only points | 13 | 0 | all. All 13 are flat |
| Ball | 90 | 58 | none |
| Capsule | 499 | 442 | none |
| Triangles | 18,610 | 1,310 | none |
| Compound | 1,946 | 995 | none |
| Stretched | 142 | 13 | none |

So at run time the game mostly weighs capsules, compounds and triangles. For the last two it takes a block.

## Result

- `f4_physics::Polyhedron`: `around` some points, `grown` by a distance, `corners`, `sides`, `to_shape`.
- `Shape::block_in(bounds, radius)`: a block that keeps its radius inside.
- `Mass::of(&Shape)`: mass, center, inertia and axes if a cubic meter weighs 1 kg, which is what every caller in the game asks for. `Mass::weighing(kilograms)` then gives it another mass.

The original makes everything **half as hard again to turn** as geometry says (`m_inertiaFactor`, 1.5). `Mass::of` does, too. Files have it in their numbers already.

## Proof

All of it is C1, in `crates/f4-oracle/tests/solids.rs`. The numbers are the largest differences.

| What | Compared with | Mass | Center, of the size | Inertia |
|---|---|---:|---:|---:|
| Solids of 250 random sets of points, and 101 of the owner's | `hkgpConvexHull::build` | 0.6 % | 0.02 % | 0.6 % |
| The same, moved out by a radius | `absoluteScale` | 0.3 % | 0.02 % | 0.5 % |
| Solid bodies of the owner's meshes | `buildMassProperties` | 0.07 % | 0.02 % | 0.07 % |
| Balls and capsules of these | the same | 0.0001 % | 0.0003 % | 0.0004 % |
| One to three random points with a radius | the same | 0.0001 % | 0.001 % | 0.003 % |
| Random solids with a radius, and some that are millimeters large | the same | 0.1 % | 0.03 % | 0.2 % |
| Blocks: 400, a quarter of them planes | `createFromAabb`, and the mass that it stores | 0.002 % | 0.01 % | 0.003 % |

- Corners: solids reach as far as the game's in random directions, within 0.0001 % of their size, and 0.04 % once moved out. Blocks are the same within 5 µm.
- For compounds and triangles, the sides of the block are compared: within 0.5 % and 0.1 % of its size.
- **All files** of `Fallout4 - Meshes.ba2` were compared as well (`F4_ALL_SOLIDS=1`, 40 s for each of two tests in release). Of 6,855 solid bodies, 2 differ by more than 1 %: one that is 0.0005 mm thick, and one that is so sharp that it grows from 0.2 m to 29 m (2.6 %). The tests let one of 1,000 be off.
- By hand: a ball, a block (also turned, moved and with a radius), a capsule, a plate, a mesh, a turned mesh in a compound, a tiny solid.
- 154 of 157 solid bodies have the mass in the file that `Mass::of` works out, within 2 %. In all files, 184 of the 6,855 with sides differ by more, 167 of these by more than 10 %. Why is not known.

**Why there is a tolerance.** The game rounds each point to one of 16,383 places along each axis, and then goes on with the rounded ones. We decide with the same places which points are corners, and keep the points themselves.

**Mistakes that the comparison found.** `grown` first used numbers that were too coarse, and lost sides of thin solids. A corner then became a spike of up to 4 m. I took the difference for a mistake of the original at first. A third way, which tries each three sides, showed that the original was right. The numbers are exact now, and a test by hand looks for it.

The run over all files showed two more that the sample had missed: compounds with turned meshes in them, whose blocks were up to 31 % too small, and what counts as too small to be trusted.

## Planted errors

28 errors, one at a time. "By hand" are the tests that need no game files.

| Error | By hand | Against the game |
|---|---|---|
| Points on the grid one step off | yes | yes |
| Triangles look inward | yes | yes |
| Rim wrong way round | yes | yes |
| Coplanar points are seen | yes | no |
| Sides joined up to 8 degrees | yes | yes |
| Side through first corner, not the farthest | yes | yes |
| Grown by double | yes | yes |
| Coarse grid for sides | yes | yes |
| Block shrinks by a half | yes | yes |
| Block does not shrink | yes | yes |
| Flat block stays flat | yes | no |
| Ball with 2/3 | yes | yes |
| Capsule: middle of half a ball | yes | yes |
| Capsule: cylinder across | yes | yes |
| Plate without thickness in inertia | yes | yes |
| Plate twice as thick | yes | yes |
| Tetrahedra: products of corners left out | yes | yes |
| Tiny solids are trusted | no, a case was added | no, a case was added |
| Factor 1.5 missing | yes | yes |
| Axes the wrong way | yes | yes |
| Inertia not moved to the center | yes | yes |
| Radius left out of solids | yes | yes |
| Box of parts ignores radius | no, a case was added | yes |
| Center in meters | yes | yes |
| Turned meshes in compounds are measured exactly | yes | only over all files |
| A fan of triangles without its last one | yes | yes |
| Trust in small solids measured from the center of mass | **no** | **no**: over all files it is 2 of 5,974, which the tests let pass |
| No smallest volume for that trust | **no** | **no** |

The last two are right by comparison, but no test holds them. The last only matters for needles that are about a meter long and 0.2 mm thick.

## Decisions, with reasons

- **Our own way to the hull**, one point after the other with whole numbers, and not the original's, which is made for speed with pools and links. What comes out is a fact of geometry.
- **Sides are moved out through the dual solid**: each side becomes a point, and the triangles around those are the new corners. The original tries all three sides with all others, which takes n⁴ steps.
- **`Polyhedron` is no `Shape`.** It has triangles and double precision, which nothing but mass and growing needs.
- **The density is no parameter.** All callers in the game take 1 kg for a cubic meter and then scale the result.

## Rows for CHANGES.md

| What | Original | Here |
|---|---|---|
| Blocks that are made at run time and are 1 to 20 mm thick, such as a very thin trigger | Simplified: two corners can become one, and now and then half of the plate is missing (up to 27 of 1,000). The planes that the game itself makes are 0.3 mm thick and are not hit: 0 of 1,000 | All corners stay |
| Mass of stretched shapes without one in the file | That of a block around them, up to ten times as much | That of the shape. `Shape` does not say that it was stretched |
| Inertia of flat shapes with more than three corners | 1.5 times for each triangle, but not for their way around the center | 1.5 times for all of it |
| Flat shapes with four corners | Always weigh 2 kg, whatever their size, and have no factor | As all others |
| Triangles that lie diagonally and are thick | Inertia and center are partly those of a block | Their own |

The last three are in no file: the 13 flat bodies are fixed and have their mass from the file. So nobody can notice them, but they are mistakes of the original that are not kept, and **the owner should know**. The second one concerns 13 bodies that can move, and can be as in the original once `Shape` says that it is stretched.

## Not tested, or left

- Stretched shapes: the game's block was not compared.
- Add-ons, and `Fallout4 - MeshesExtra.ba2`, which has combined meshes that stand still.
- Flat shapes that are not quite flat: the original sometimes weighs next to nothing there, and ours takes a block.
- **The mass in the files is not read.** `f4_scene::collision` reads what a body weighs, but not what its shape does (property `0xf100`, `hknpShapeMassProperties`). The game uses that when bodies are joined or taken apart. For 97 % it is what `Mass::of` says.

## For the main session

- **`2-bodies` has two things twice.** Its `engine::member::inertia_of` is a stand-in that `Mass::of(shape)` with `weighing` should replace: it lacks the factor 1.5 and takes a block for everything. And `engine::weight` has `principal_axes` and `Weight::of_all`, which are `mass::principal_axes` and `Matter` here. It is not finished, so neither could use the other. Whoever is merged second should keep one of each.
- **Rows that `2-bodies` may have marked, too:** `combineMassProperties` 0x141767bd0, `shiftInertiaToCom` 0x141768030, `shiftInertiaFromCom` 0x1417680d0, `convertInertiaTensorToPrincipleAxis` 0x141767e90.
- `lib.rs` of `f4-physics` has `mod hull`, `mod mass` and `pub use hull::Polyhedron`.
- Contacts of blocks may want the corners of each side in order (`generateIndexedFaces`), which `Shape::Convex` does not keep.

## Rows that stay `todo`

| Rows | Belongs to |
|---|---|
| `hkSimplexSolver` (7) | Somebody who walks (slice 17): only characters use it |
| `hkCompressedMassProperties` (3), `hkDiagonalizedMassProperties::unpack` 0x14174e400 | Whoever reads the mass of shapes from files, or `2-bodies` |
| `hknpShapeUtil::calcScalingParameters` 0x1417bb470 | Bodies in another size (slice 14, `Change::Scale`) |
| `hknpShapeUtil::queryPointUsingSphereShape` 0x1417bb6c0 | Questions (slice 3) |
| `octahedronToNormal` 0x141805b00 | `hknpGlobals` (slice 8) |
| `weldVerticesVirtual` 0x14182fe70, and its sorting 0x141835b90 | Meshes that are made at run time (slice 2, `bhkUtilFunctions::GenerateCombinedShape`) |
| 18 functions `init_…Class` in files of geometry | Slice 29 |

## Slices that should follow

1. Read `hknpShapeMassProperties` in `f4_scene::collision`, and give `Shape` or `Body` a place for it.
2. Meshes that the game makes at run time (slice 2).

## `mark` commands

With `T=crates/f4-oracle/tests/solids.rs`, by `cargo xtask mark -`:

```
ported	f4_physics::hull::Polyhedron::around $T::points_make_the_same_solid	0x141811b40 0x141811b90 0x14197f610
ported	f4_physics::hull::wrap $T::points_make_the_same_solid	0x141982370 0x1419817b0
ported	f4_physics::hull::Grid::around $T::points_make_the_same_solid	0x14182c9e0
ported	f4_physics::hull::sides $T::points_make_the_same_solid	0x14181df70 0x141818be0 0x141811850
ported	f4_physics::hull::Polyhedron::grown $T::points_make_the_same_solid	0x141816980 0x141811ec0 0x1418118a0
ported	f4_physics::hull::Polyhedron::corners $T::points_make_the_same_solid	0x14181b090
ported	f4_physics::hull::Polyhedron::sides $T::points_make_the_same_solid	0x14181b1e0
ported	f4_physics::hull::Shape::block_in $T::blocks_are_made_the_same	0x14164de40 0x14164de00 0x14164d0f0 0x14164d170 0x141655e70
ported	f4_physics::mass::Matter::within $T::points_make_the_same_solid	0x14181ed40 0x141818c40 0x14181a170 0x141819ff0 0x141818c90
ported	f4_physics::mass::Mass::of $T::shapes_of_files_weigh_the_same	0x1414d9650 0x1416511d0 0x141658a90 0x1415783b0 0x14165a860
ported	f4_physics::mass::Mass::of untested: the game takes a block for a stretched shape, and ours is exact	0x1416e28a0
ported	f4_physics::mass::Matter::block $T::shapes_of_files_weigh_the_same	0x1417b9f80 0x141765400 0x141765380
ported	f4_physics::mass::Matter::ball $T::shapes_of_any_points_weigh_the_same	0x1417ba080 0x1417652b0
ported	f4_physics::mass::Matter::capsule $T::shapes_of_any_points_weigh_the_same	0x1417ba120 0x141765490
ported	f4_physics::mass::Matter::solid $T::shapes_of_any_points_weigh_the_same	0x1417baa50
ported	f4_physics::mass::Matter::plate $T::shapes_of_any_points_weigh_the_same	0x1417ba220 0x141766260 0x141767590 0x141768140 0x141768230 0x1417685c0 0x141768910 0x141768c50 0x14151e9c0
ported	f4_physics::mass::Matter::polygon $T::flat_shapes_weigh_as_much_but_turn_harder	0x1417ba360 0x1417ba540
ported	f4_physics::mass::principal_axes $T::shapes_of_any_points_weigh_the_same	0x141767e90
ported	f4_physics::mass::Matter::mass $T::shapes_of_any_points_weigh_the_same	0x14174e330
ported	f4_physics::mass::Matter::add $T::shapes_of_any_points_weigh_the_same	0x141767bd0
ported	f4_physics::mass::Matter::new $T::shapes_of_any_points_weigh_the_same	0x141768030 0x1417680d0
dropped	simplifies or shrinks solids; the game only makes them of the eight corners of blocks, which f4_physics::hull makes as they are	0x141812ea0 0x141814820 0x141811a10 0x141827e60 0x141818d90 0x14182bb30 0x141819940 0x1418199a0 0x141819230 0x14182ab70 0x14182adb0 0x14182b5b0 0x14182c3f0 0x141819f60 0x14181a0b0 0x141812380 0x14181b900 0x141812af0 0x141811cf0 0x141811d50 0x141819ab0 0x141819bb0 0x141804960 0x141804b40
dropped	lists the corners of each side, which f4_physics::Shape does not keep	0x14181b2f0 0x141820b20
dropped	makes triangles of a shape to show them, which nothing in the game asks for	0x1417bae20 0x1417bb1e0 0x141815ec0 0x14181b350 0x14182fb50 0x1418319c0 0x141830140 0x1418306b0 0x1418352c0 0x141835570
dropped	a sorting function; that of the standard library takes its place	0x141822140 0x141980da0 0x14181ffc0 0x141821ed0
dropped	finds the plane of flat points, which f4_physics::mass does not need	0x141981ad0
dropped	reads or adds up what a hkgpConvexHull has, which f4_physics::hull::Polyhedron does in place	0x141818c70 0x141818f50 0x141818f60 0x141819290 0x1418192b0 0x141819380 0x141819440 0x141819450 0x141819460 0x141819520 0x141819530 0x141819590 0x1418195a0 0x1418195b0 0x141819680 0x141819690 0x141819750 0x1418198a0 0x141819f20 0x14181a320 0x1418213f0 0x141821470
dropped	only hkgpMesh asks it how far solids are apart, and nothing reaches that	0x1419668c0 0x141968a30 0x14196ed50 0x142ae3480
generated		0x1418118c0 0x141811930 0x141824240 0x141824310 0x141824380 0x141824ce0 0x141825530 0x1418264f0 0x141826860 0x141826900 0x14182d450 0x14182d4e0 0x14182d570 0x14182d590 0x141811b10
dropped	only functions that are dropped read it	0x142ae0980
```

54 rows are `ported`, 68 `dropped` and 15 `generated`. Some are of `hknpShape` and its like, which slice 1 had.

## Review against the skill `rust-port`

Over the whole diff: `own-`, `err-`, `mem-`, `num-`, `api-`, `type-`, `conv-`, `const-`, `pat-`, `closure-`, `coll-`, `name-`, `doc-`, `test-`, `unsafe-`, `lint-`, `proj-`, `perf-`, `anti-`, and `references/house-style.md`.

Repaired:

- `num-overflow-explicit`: the numbers of `Place` are bounded, so that no product can overflow: at most 2³⁷ apart, and 128 bits for products.
- `api-default-impl`: `Matter` had a derived `Default`, whose matrix is not zero. It is a named constant now.
- `type-no-stringly` and house style: kinds of shapes in the test are an enum and not numbers.
- `anti-over-abstraction`: the density was a parameter that every caller gives the same value.
- `test-no-tautological`: whether moved sides are right is checked by their distances, and not by the code that moved them.

Left aside, with the reason:

- `test-proptest-properties`: as in the other tests of physics, `f4_core::random` with fixed seeds.
- `num-float-compare`, equal bits: the game rounds points to a grid, sums with 32 bits and divides with approximate reciprocals. The tolerances are above.
- `perf-ahash`: the `HashMap` and `HashSet` of `hull` hold some hundred edges, and nothing was measured to be slow. Their order reaches nothing.
- `unsafe-miri-ci`: the only `unsafe` code calls the game.
