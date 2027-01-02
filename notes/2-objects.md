# 2-objects: things with bodies (M6, slice 14)

- **New dependency: `f4-world` uses `f4-physics`.** `HANDOFF.md` has both, and the arrow points downwards. Nothing from outside.
- Edited outside of the slice's own files, each only as far as the brief or the tests ask for it: `engine/{member,change,body,weight}.rs`, `mass.rs`, `world.rs` and `form.rs` in `f4-physics` (and the new `size.rs` there), and the tests `bodies`, `havok` and `crates/f4-physics/tests`.
- **A correction of `notes/2-bodies.md`:** the flag 0x10000 of bodies in files has nothing to do with hits. The body is only moved by the game at first. 0x80 is the one that reports hits.

## What there is

| Where | What |
|---|---|
| `f4_scene::collision::blueprint` | Reads which objects of a mesh have which bodies |
| `f4_scene::collision::joined` | Makes one body that never moves of several |
| `f4_world::body::Bodies` | One thing in the world: its objects, their places and its bodies. `enter`, `update`, `leave` |
| `body/follow.rs` | Objects that follow bodies, and bodies that follow objects |
| `body/hold.rs` | Joining, taking apart, holding still, letting go, mass |
| `body/change.rs` | Layers, speeds, jumping somewhere |
| `body/part.rs` | Limbs that come off, bodies that get another object |
| `body/saved.rs` | The bodies in a save, both ways |
| `body/engine.rs` | `BodyWorld`: what all this needs from physics beyond `Physics`, and `Engine` has it |
| `f4_physics::System::for_size` | Solids in another size keep the width of their round edges |
| `f4_physics::World::is_back` | Whether a ray or a shape has met the back of a triangle |

The repair that came first is a commit of its own: one way to weigh bodies, what shapes weigh by their files, the centers of bodies that only the game moves, and the two flags.

## How to use it

1. Once for each mesh: `blueprint`. Once for each thing: `Bodies::new` with its size, `set_place(0, ..)`, `enter`.
2. In each frame: change places, `lead`, let physics step, `update`. What `update` returns has moved by itself, and the reference gets that place.
3. `Bodies::new` in a size other than 1 makes its own copies of solids. If many things share mesh and size, clone one that is not in the world yet.
4. Angles of `set_spin` are radians in a second. The original's function for points of the game divides them by 70, which is a unit of length. Whoever ports a caller of it has to do the same, or change the numbers.

## Order that has to stay

- Objects come in the order of the mesh, each directly before all that is below it. Saves have bodies in this order, with those of limbs that came off last.
- The first body of a thing is the one that the others are joined to, that lends its group, and that the whole thing goes along with.
- Of bodies that are joined, only the first one in the order of the *world* speaks for all. It is not always the first of the mesh.
- `take_apart` lets go of bodies in the order of the mesh. This decides in which order the solver has them, which `joined_things_come_apart_in_the_same_order_as_in_the_game` compares.
- `update` goes from top to bottom, as each object needs the place of its parent from the same frame.

## What is still missing, and comes from others

| What | Now | Who |
|---|---|---|
| Joints that hold, and that let go while bodies are joined | `BodyWorld::hold_joints` is called at the right places and does nothing | slice 11 |
| A world for each cell, and when things are added to it | `enter` takes any `BodyWorld` | slice 15 |
| Numbers for new groups | A parameter of `enter` | slice 15 |
| References that save and load `SavedBodies` | `saved`, `restore` and `go_along` are there, and the block is what `f4_save` calls `physics` | the slice of saves |
| Who leans (the two angles) | A parameter of `saved` | characters |

23 rows of the slice stay open:

| Rows | What | Belongs to |
|---|---|---|
| 0x141d850a0 to 0x141d85e30 (8) | Ragdolls: their skeleton, and how it goes along in another size. Their bodies and joints work here like all others | ragdolls |
| 0x141d81890, 0x141d81930, 0x141d819b0, 0x141d820e0, 0x141d82750, 0x141d82980, 0x141d832c0 | Bodies of projectiles and people that are only loosely tied to an object | projectiles, characters |
| 0x141dba830, 0x141dbaa10, 0x141dbac50 | Files of cloth | cloth |
| 0x141d8f640, 0x141d8f650 | Whether a material is a stair | characters |
| 0x141d8c200 | Materials of ground | ground |
| 0x141d80ff0 | Whether a body waits to be added | slice 15 |
| 0x141d817b0 | Notes on a body, as that somebody throws it | slice 15 |

## Proof

`crates/f4-oracle/tests/scene_bodies/`, with `exe`, `base` and, for one test, `saves`. The game loads meshes itself, with `bhkPhysicsSystem::LoadBinary`, into a world of its own.

| Test | What is compared |
|---|---|
| `commands::objects_and_bodies_follow_each_other_as_in_the_game` (C1) | 150 worlds with 25 of 19 kinds of random commands each: places of all objects and bodies, flags, masses, centers, inertia, speeds, filters, what is joined and connected |
| `parts::parts_come_off_with_their_bodies_as_in_the_game` (C1) | 150 parts that come off, and commands for both halves after that |
| `parts::bodies_get_the_objects_that_they_get_in_the_game` (C1) | Bodies for the first object, and for another thing |
| `parts::things_are_joined_to_others_as_in_the_game` (C1) | Bodies of one thing that are joined to another |
| `parts::joined_things_come_apart_in_the_same_order_as_in_the_game` (C1) | The motions in each cell of the solver after that |
| `saves::bodies_are_saved_and_come_back_as_in_the_game` (C1) | `SaveHavokData` and `LoadHavokData`, with the bytes of one read by the other |
| `saves::bodies_in_saves_are_read_and_written_again` | 1,436 blocks with 4,973 bodies in the owner's saves, byte for byte |
| `shapes::shapes_in_another_size_are_met_at_the_same_places` (C1) | Rays through scaled systems |
| `shapes::several_bodies_become_one_of_the_same_shape` (C1) | Rays through joined ones |

The commands and parts take other random numbers with `F4_SEED`. With `F4_ALL`, both tests of shapes take every mesh, in 2 and 2.5 minutes in debug:

| | Rays that hit in both | Differ | Same place, other surface |
|---|---|---|---|
| Another size | 310,167 | 252 (0.08 %) | 170 |
| Joined | 527,510 | 550 (0.10 %) | 366 |

What is left are thin plates, and places where two surfaces lie in one plane.

Without the game: 18 tests in `f4_world::body`, 3 in `f4_physics::size`, 4 for `blueprint` and `joined`.

The tests in `havok` are stricter now: surfaces are those of the game's `GetMaterialForShape`, for solid bodies too, and both functions for backs of triangles are compared with each hit. That found an error of ours: parts without a surface of their own had none at all, and now have that of the whole shape.

**Planted errors: 23, one at a time.** At first 17 were found. Six were not: turning too fast for a body, joined bodies that all jump, something that hangs and takes the whole thing along, the order of taking apart, something fixed that starts to fall, and joints to a part that came off. Each has a test now, and all 23 are found. The comparison with the game finds 16 of them, and the tests without it the others.

One of the first 17 showed another thing: a test of ours depended on the order of tests, as all names share one list in which case does not matter.

## What was not tested

- **The order of bodies that woke together.** Ours wake in another order than the game's, as `notes/2-bodies.md` says, until `broad.rs` has its tree of boxes. `compare_order` in the test shows it; only the order after taking apart is compared now.
- Joints while bodies are joined, as they hold nothing yet.
- `SavedBodies::go_along` against the game, which needs a whole loaded save for it. It is checked by hand.
- `Owner::Somebody` and limbs that came off against the game: only without it. The owner's saves have 20 such limbs, which are read and written.
- Masses of things in another size after joining: a shape in another size has no weight from its file any more, and the game weighs the block around it. Ours weighs the shape.

## Rows for CHANGES.md

All tests are in `crates/f4-oracle/tests/scene_bodies/`, if nothing else is said.

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Balls in another size that are not in the middle of their object | Get larger, but stay where they were | Move along | Enlarged corn stalks that are burnt, for example, are hit where one sees them | `shapes::shapes_in_another_size_are_met_at_the_same_places` |
| Parts of a shape that have another size already, if the whole gets another one | Are too far away by their own size | Are where they belong | A few groups of things put together for a place | the same |
| Solids that are scaled twice | Lose some of their width each time | Have the right width | Nobody: some centimeters | None: the test leaves such files out |
| Joining bodies, one of which is a mesh with solids in it | Goes on using something that is gone, and crashes | Works | Nobody, as far as known | None: the test leaves such files out |
| Changing the mass of a thing if an object below it has no body | Crashes | Changes all others | Nobody, as far as known | None against the game |
| Taking bodies apart, one of which never moves | Crashes | Works | Nobody, as far as known | None against the game |
| Taking bodies apart that only the game moved, and forgetting their mass | Divides by 0 | They have no mass, as before | Nobody, as far as known | None against the game |
| Something that never moved starts to fall | Takes the center of its mass for a place in the world, so it turns around a far point | Turns around its center | Things that scripts let go of | None against the game |
| The first body of a thing comes off | The whole thing follows the part that came off | It stays | Nobody, as far as known | `parts::parts_come_off_with_their_bodies_as_in_the_game` leaves it out |
| What is connected to a thing of which a part came off | The part still counts, and is put somewhere else with it | It does not | Cut limbs could jump along with a body | the same |
| The back of a triangle in a part that is turned | Forgets how the part is turned | Knows it | Holes of bullets on the wrong side of a few walls | `shapes::rays_meet_the_same` in `crates/f4-oracle/tests/havok/shapes.rs` |
| Bodies in a save that was made by a thing which is then put somewhere else before it is loaded | Reads velocities wrongly if bodies have states, and mixes up all that follow | Reads them | Ragdolls that are moved by scripts while they are far away | `f4_world::body::tests` |

**One error is kept, and the owner should decide:** if such a thing is also turned, the original turns its bodies around the middle of the *world*. They end up far away, and the original then drops them where the thing is. `SavedBodies::go_along` does the same.

## Decisions

- **`Bodies` knows nothing of references, and references nothing of it.** It is plain data beside them. Who owns one is for slice 15.
- **A trait, `BodyWorld`, and not `Engine`.** `Physics` is what everybody needs, and joining is not.
- **Flags of ties stay bits**, as meshes have them and bits are kept that nobody reads. All 29,138 ties in the base game have the same one, `FOLLOWS`.
- **Only bodies that are one solid keep their round edges in another size.** For parts of something the game does two things: contacts keep the edges, and rays do not. Ours follow the rays. The difference is at most some millimeters on slanted sides.
- **Joined solids lose their flat sides**, as in the game, where a mesh has only the corners of solids.

## Ledger

193 of the 216 rows of the slice are closed: 140 `ported`, 33 `dropped`, 20 `generated`. 11 more are closed elsewhere: packed masses of shapes, solids in another size, `AddObjectsAndMoveController`, and the functions for saves. One of the ported ones in the slice says `untested` and why, and so does one of the 11. None of the dropped ones is in the owner's list. 0x141723460 names the new place of `principal_axes`.

## What should follow

1. Slice 11: `BodyWorld::hold_joints` for `Engine`, and then joints in the test of commands.
2. Slice 15: who owns `Bodies`, groups, and things that come and go with their cells.
3. Saves: `SavedBodies` for the block `physics` of references.
4. Limbs that come off need `split_off` and `hand_over`, and weapons with parts need `attach`.
