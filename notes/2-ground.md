# 2-ground: ground, layers, and a camera that stops at walls (M6.3b)

No new dependency. `f4` uses `f4-physics` now, for the walk.
`claude/2-shapes` (#26) is merged into this branch, as it is not in `main` yet.

## Result

- **Ground** is `Shape::Heights`, and all questions find it: rays, moving shapes, what is near, and boxes. `f4_scene::collision::ground` makes the ground of a cell: one body for each quarter, with the material of each square.
- **39 cells have finer ground** to stand on than what one sees, 32 by 32 squares for each quarter instead of 16 by 16. It is in the field `MPCD` of `LAND`, in a format of Havok that nothing else uses (a "binary tagfile"). `collision::tagfile` reads it.
- **Layers** come from the plugins: `f4_scene::collision::layers` makes `Layers` from the 57 `COLL` records.
- **Groups**: `World::add` gives one to everything that is added at once, as `bhkWorld` does. Trees, water and terrain have shared ones.
- **Meshes**: `collision::of_mesh` has all bodies of a mesh as one `System`, each where the mesh has it. That is not where the file has the body.
- **`f4 walk`** has a `World` with all bodies of the loaded cells. One walks with W, A, S and D, slides along walls, climbs steps up to 36 units and falls. F lets one fly through everything, as it was before.

## What the original does, and is easy to get wrong

- Every square is split from its south-western to its north-eastern corner. The land that one **sees** is split in turns, so both differ where the ground is not flat.
- The material of a square is the one of its north-western corner: the strongest layer, if it is stronger than all that the others leave.
- **A hidden quarter still carries.** One falls through only if the bit for that is set as well (the upper four of `XCLC`). Four quarters in the main plugin are like that. Finer ground carries always.
- A body takes the place of the node that names it. In 605 of 1,667 bodies of a sample, the file has another place for it, such as 7,000 units away for a cliff.
- Nodes of static collections have sizes, but their shapes have that size already.
- A mesh without the second bit of `BSXFlags` has no bodies.

## Proof

All of it is C1, in `crates/f4-oracle/tests/havok/`, unless it says otherwise. The game runs its own `TESObjectLAND::CreateCellHfCollision` for the owner's land, and both worlds are asked the same. Each run has all 39 cells with finer ground and 75 others.

| Question | Compared | Found by both | Found by one |
|---|---:|---:|---:|
| Rays | 22,800 rays | 22,407 triangles, up to 0.02 mm apart | 39 ours, 699 the game's |
| Moving shapes | 3,420 ways | 41,674, up to 2 mm apart (3.6 mm for capsules) | 122, all the game's |
| What is near | 4,560 places | 78,966, up to 0.09 mm apart (2 mm for capsules) | 2 |
| Quarters in a box | 4,560 boxes | 10,250 | 80, all by the game |
| Which layers collide | all 64 | the same | none |
| Groups | 100,000 things, past the last number | the same | none |
| Materials of sorts of ground | all with a material | the same | none |

- The body, the triangle and the material are the same in all of these answers.
- Places, filters, friction and number of squares were compared for every cell with something special and for one of 97 others.
- **Rays that only the game finds** pass beyond the edge of steep triangles. The game measures in squares to the side and in its own units upwards, so what it lets count for rounding becomes up to half a meter on steep ground. The test works that limit out, and all 699 are within it (1.11 times at the most, as its heights are rounded).
- **Tolerances** are those of `2-shapes`: 0.1 mm for rays, 3 mm for moving shapes, 2 mm for what is near, 1 cm for capsules. To them comes what the game loses by keeping heights in 16 bits: a 65,535th of the cell's height, 2.5 mm at the most.
- **Meshes** have no C1. `things.rs` shows that all 769 bodies of a sample of rocks and static collections are within what one sees of their mesh, and that five things of one kind in different sizes have shapes of these sizes (B).
- **The walk** is tested with made-up rooms, and by 24 ways of 10 seconds each through Sanctuary and through a room of Vault 111.

## Speed

One thread, release. Another build ran beside some of these.

| What | Time |
|---|---:|
| Sanctuary, 25 cells: 5,016 bodies added | 50 to 60 ms |
| Reading the bodies of its meshes, each once | 17 to 22 ms |
| A ray of up to 7,000 units there | 2.6 µs |
| A step of the walk there | 11 to 16 µs |
| A room of Vault 111: 1,305 bodies added | 14 to 20 ms |
| A ray there, and a step | 1.2 µs, 50 µs |
| The ground of 25 cells, made and added | 17 ms |

| A second, on the ground of 25 cells | The game | Ours |
|---|---:|---:|
| Rays, first hit | 1,263,000 | 898,000 |
| Moving balls, all hits | 214,000 | 232,000 |

## Planted errors

PLANTED

## Decisions, with reasons

- **The same tree for ground as for all else**, and not the one of lowest and highest heights that the original has. Each square is an item. One kind of tree serves everything, and the numbers above say that it is fast enough.
- **Heights stay as they are.** The original keeps them in 16 bits to save memory.
- **`World::add` gives the groups itself**, so nobody can forget it. What should have a certain group says so in its first body: the original does that with 7 for combined meshes.
- **`collision::tagfile` is in `f4-scene`**, as this brief has no files in `f4-formats`. It would fit there, beside `hkx`.
- **The walk is simple on purpose.** It has one size, no jump and no steepest slope. M6.6 replaces it.

## What was added to the types of `f4_physics`

| Type | New | For |
|---|---|---|
| `Heights` | `materials` | One for each square |
| `Hit::triangle` | also for ground | Two for each square |
| `World` | `layers()`, `filter()` | The walk asks for what stops a person; a body gets its group here |
| `Layers` | `TREES`, `WATER`, `TERRAIN`, `GROUND` | Groups and ground |

## Not tested, or not possible yet

- **Nobody has looked at `f4 walk` in a window.** The steps behind it ran in tests, without a window or a graphics card.
- **The game's own `bhkWorld` was not started.** Groups were compared by running `bhkWorld::AddObject` with bodies that only have a filter.
- **That bodies follow their nodes** was read in `bhkWorld` and seen in the files, not run in the game.
- **The highest friction that ground holds with** (`fLandFriction`, 2.5). `Material` has one friction, the one of what slides. M6.4 needs both.
- **The material of ground that no record names** is 0 here. The original takes a default object of the game.
- **Ground that changes**: the workshop can make other ground. And shapes that ask in another size than they are.
- **Cells with the flag for finer ground but without any** (one in the main plugin): the original reads beyond its heights. Here they get the usual ground.
- Land of add-ons: their `LAND` records were counted, and none has finer ground.
- In the walk: doors are closed and stay so, and what lies around does not move. Combined meshes are not used, as `f4 walk` does not draw them either.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Rays beside steep ground | Hit up to half a meter beyond a triangle | Hit up to 0.2 mm beyond it | Nobody, or who shoots past a cliff | `rays_meet_the_same_ground` |
| Heights of the ground that carries | Rounded to a 65,535th of the quarter's height | As in the plugin | Nobody | `rays_meet_the_same_ground` |

## For the main session

- **Files beyond the brief**, each with a few lines: `crates/f4/src/view.rs`, `view/scene.rs`, `view/window.rs`, `main.rs` (the text about keys) and `Cargo.toml`, without which the new file cannot be used; `crates/f4-physics/tests/questions.rs` for tests by hand.
- `2-shapes` says "Bodies without a group are found by every question". That is still so, but nothing in a `World` is without one now.
- `shapes.rs` has `Visitors::add` and `Visitors::any` apart, so that `ground.rs` can use them. What its tests ask did not change.
- `claude/2-map-havok` marks other rows of the same ledger files. None of them is one of mine.
- `bhkWorld::AddObject` 0x141d71c50 and its like 0x141d73bc0 stay `todo`: their groups are here, but not what they do for bodies that move. So does `HavokSystem::ApplyEditorData` 0x140633450, which also takes settings for jumps.
- Variants for shapes in another size (`…_1` of `castShape`, `getClosestPoints`, `queryAabb`) and for asking as ground stay `todo`. None was called in the tests.

## Slices that should follow

1. M6.4: bodies that move, on top of `World`, with the friction that holds.
2. `HeightFieldCaster`: ground of cells that are not loaded, for what flies far.
3. Bodies for `f4_world::cells`: add and take away what its `Change`s say.
4. Read `MPCD` in `f4-formats`, and show the finer ground if the game does.

## `mark` commands

With `T=crates/f4-oracle/tests/havok`:

```
cargo xtask mark ported "f4_scene::collision::ground::ground $T/ground.rs::quarters_are_where_the_game_has_them" 0x14005b7e0 0x14005c490 0x1403a6a60
cargo xtask mark ported "f4_scene::collision::ground::seen $T/ground.rs::rays_meet_the_same_ground" 0x140060870
cargo xtask mark ported "f4_scene::collision::ground::finer $T/ground.rs::rays_meet_the_same_ground" 0x14005cb90
cargo xtask mark ported "f4_scene::collision::ground::main_ground $T/ground.rs::rays_meet_the_same_ground" 0x14039d7b0
cargo xtask mark ported "f4_scene::collision::ground::place_of $T/ground.rs::rays_meet_the_same_ground" 0x141d8c200
cargo xtask mark ported "f4_scene::collision::ground::surface $T/filters.rs::plugins_say_what_collides" 0x1403ab690 0x1404b36f0
cargo xtask mark ported "f4_scene::collision::layers::layers $T/filters.rs::plugins_say_what_collides" 0x1404a72d0 0x140634ae0
cargo xtask mark ported "f4_physics::shape::Heights::square $T/ground.rs::rays_meet_the_same_ground" 0x1414ff0a0
cargo xtask mark ported "f4_physics::form::Form::ask_piece $T/ground.rs::rays_meet_the_same_ground" 0x1414e4cf0
cargo xtask mark ported "f4_physics::form::Form::ask_piece $T/ground.rs::moving_shapes_meet_the_same_ground" 0x1414c5b20 0x1414e6ac0 0x1414f7840
cargo xtask mark ported "f4_physics::form::Form::ask_piece $T/ground.rs::the_same_ground_is_near" 0x1414e7050 0x1414eb6c0
cargo xtask mark ported "f4_physics::form::Form::bounds_at $T/ground.rs::the_same_ground_is_near" 0x1414e41d0
cargo xtask mark dropped "the squares of ground are in the same tree of boxes as all else (f4_physics::tree::Tree::of)" 0x1414e3d50 0x1414e40d0 0x1414e8520 0x1414f8b20 0x1417c2e10 0x1417c3040
cargo xtask mark dropped "ground keeps its heights as they are (f4_scene::collision::ground::seen)" 0x1414fe290
```

19 rows are `ported` and 7 `dropped`.

## Review against the skill `rust-port`

REVIEW
