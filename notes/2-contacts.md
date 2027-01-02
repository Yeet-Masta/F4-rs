# 2-contacts: who touches whom (M6.4, slice 9)

No new dependency.

`f4_physics::Engine` now finds, in each step, which bodies are near each other, and where their pieces touch, with a memory from step to step. Triggers tell what comes and goes. **Nothing is pushed yet**: that is slice 10, which gets what stands below under "What the solver gets".

## What there is

| File | What is in it |
|---|---|
| `engine/broad.rs` | `Surroundings`: a tree of all bodies by their boxes on the grid, with 4 cells to spare, so that it seldom changes. `find_pairs`: what came near since the last step. `wake_touched`: what rests there wakes |
| `engine/contact.rs` | `Contacts`, `Found`, `Grip`; `find_contacts`: which pairs stay, rest or go, and the order |
| `engine/contact/pair.rs` | A pair with its pieces: what is looked at again, what stays, what triggers hear |
| `engine/contact/near.rs` | Which pieces of two bodies are near each other, and for how long that stays so |
| `engine/contact/pieces.rs` | The solid pieces of a body, and `Seams`: which triangles are one piece or lie inside of a surface |
| `engine/contact/solid.rs` | A solid piece with its sides, and which side touches |
| `engine/contact/overlap.rs` | Two sides over each other, and the up to four points that stand for them |
| `engine/contact/touch.rs` | A contact of two pieces, and its memory |
| `engine/contact/plate.rs` | Contacts with triangles that lie inside of a surface |

Small changes in files that are not of this task: `engine.rs` (fields, and `step` in the pieces `begin_step`, `go`, `finish`), `member.rs` and `change.rs` (they tell the tree when a box changes; `resting_in` uses it, and then goes by island and key), `body.rs` (`Place::seen_from`, `Drift::meters`), `motion.rs` (`Motion::go`: a motion goes on as it moves), `reach.rs` (`way_by_turning`, taken out of `of_motion`), `distance.rs` (`between`, which can start from the last result), `form.rs` (`pieces_in`, `bounds`, `shape`), `world.rs` (`form`, `filter_of`).

## What the solver gets

After `Engine::begin_step(seconds, events)`, `engine.contacts().found()` is the list of what touches, **in the order in which the solver has to take it**. Each `Found` has:

| Field | What it is | `hknpManifold` and its cache |
|---|---|---|
| `bodies` | The two bodies. `is_fixed` says that one of them has no motion | `m_bodyA`, `m_bodyB` |
| `pieces` | Which piece of each, for events | shape keys |
| `link` | The cells of both, for `cells::rounds` | the grid entry |
| `contact.normal` | From the second body to the first, in the world | `m_normal` |
| `contact.points()` | 1 to 4 places on the surface of the second, in meters, with their distance. Less than 0 is deep | `m_positions`, `m_distances` |
| `contact.is_new`, `is_new_side` | Nothing touched there in the last step, or other sides did | `m_isNewManifold`, `m_isNewSurface` |
| `contact.nearest` | The nearest point, and how far it is without the radii | `m_gskPosition` |
| `contact.plate` | The normal and number of corners if the second piece is of a mesh | `m_weldNormal`, `m_numVerticesOfQuad` |
| `is_kept` | The contact is that of the last step as it was. The original gives such ones to the solver as they were prepared then, without the places of the bodies in this step | the cached jacobian |
| `grip` | Friction and bounce | `m_friction`, `m_restitution` |

Triggers are not in the list.

**What the solver may change:** only what it remembers of points, and that through `contacts_mut()`. `memory(&found)` gives, in the order of the points, `impulse` (how hard it pushed), `offset` (what is added to its distance) and `last` (the distance that was left). `remember(&found, points, sticks)` takes the new ones. `sticks` is true if nothing slid there; then the contact may stay however far both go together. Everything else belongs to the next `begin_step`.

**Then:** `Engine::go(|motion| …)` lets the solver move each motion that is awake, in the order of the cells, takes the bodies along and measures how far they went. `Engine::finish` ends the step.

## Order

Found out from the original and compared in the tests. The module `engine::contact` has it in its documentation:

1. What is between two moving bodies, then what is with something fixed.
2. By the cells of both bodies.
3. Pairs that were known before, then those that are new in this step.
4. By the second body, then by the first.
5. By the pieces of the first body, then of the second.
6. The points: the nearest one, the one farthest from it, then those to both sides. In the next steps, those that pushed come first.

Which body is the first: the solid one; of two solid ones, the one with the lower number. Of two with several pieces, the one that moves, and then the one whose pieces need more digits. Point 3 is what the original does with several threads, as the game runs it. The world of the test has one thread, where new pairs are among the others, so the test compares each kind for itself.

## Proof

`crates/f4-oracle/tests/contacts`. A world of the game's own Havok and one of ours get the same bodies from the base game's meshes at the same random places. The test moves them in both, hides and shows some, and says in both what the solver would: how hard each point pushed. The solver of the game is replaced by plain movement. Samples are every 29th mesh of `Fallout4 - Meshes.ba2`; each scene has 60 worlds of 20 steps.

| Scene | Pairs in both | Pairs in one | Contacts in both | In one only | Kept by one only | Other points | Out of order |
|---|---|---|---|---|---|---|---|
| 8 solid bodies | 3,955 | 3 | 989 | 0 | 8 | 21 | 0 |
| 5 solid bodies on a mesh | 5,922 | 1 | 6,743 | 8 | 202 | 158 | 0 |
| 6 compounds | 3,471 | 3 | 3,247 | 22 | 14 | 66 | 0 |
| 4 compounds on a mesh | 5,085 | 1 | 12,406 | 302 | 269 | 284 | 0 |
| 5 bodies and a trigger, 40 worlds | | | 171 came in, 144 went out | 0 in all 1,200 steps | | | |

Of the contacts that are in both, half differ by less than 0.000003 in the normal and 2 micrometers in their points, and 98 of 100 by less than 0.0002 and 0.1 millimeters. Friction and bounce are the same, and so is what was remembered of the points.

**Why they differ at all:**

- Pairs in one only: their boxes are beside each other on the grid, and rounding puts a side into another cell. The test checks that.
- The original looks for the nearest points with 32 bits and stops at some accuracy; ours has 64 bits. Where two sides, edges or points are as near, one world takes the other one, and goes on from there. This is most of "other points".
- Two bodies deep in each other: the original does not always find the shortest way out. Ours does.
- Kept by one only: the original keeps contacts of meshes as long as its search of the file's own tree stays valid. Our tree has other boxes, so it is searched again in another step.

Other tests there: the sides that we find for solid shapes against those of the files (4 of 100 have other corners, see below), flat pairs of triangles (257 of 116,086 are found wrong), and how many digits compounds need for their pieces (all the same). `crates/f4-physics/tests/touching.rs` and tests in the modules check the same by hand, without the game.

### Errors that were planted

Each was put in alone, and then the tests of the crate and those with the game ran. "All four" are the scenes of `steps.rs`.

| Error | Found by tests without the game | Found beside the game |
|---|---|---|
| Pairs sorted by their first body | no | all four |
| The two points to the sides the other way round | no | all four |
| Corners count that are 1 centimeter beside the other side | no | all four |
| The radius of the second body forgotten | no | all four |
| Impulses lost when another side touches | no | all four |
| Points do not keep what was remembered | no | all four |
| Points that pushed do not come first | no | all four |
| Triggers look again | no | triggers |
| Flat pairs of triangles taken apart | yes | both with meshes |
| Triangles inside of a surface taken like any other | yes | both with meshes |
| Digits of pieces without those of the parts | no | both with compounds |
| The way of the second body not taken off | no | compounds |
| A search stays valid for ever | no | three of four, and triggers |
| Ordinary bodies look less far ahead of fixed ones too | no | both with meshes, and triggers |
| Capsules with a block of a tenth of their radius inside | no | solid bodies |
| What is mostly behind a triangle touches it | yes | both with meshes |
| Contacts of several pieces kept for five times the turn | no | **no**: each contact has a limit of 51 or less itself, so the 50 never decides |
| The higher friction in place of the lower | no | **no**: all sampled meshes have the same. `the_smoother_and_the_bouncier_surface_count` was added and finds it |

### Time

`contacts_are_found_about_as_fast`, release, one thread, 300 bodies on top of each other in a space of 5 meters on the largest sampled mesh, per step:

| | Ours | The game |
|---|---|---|
| Solid bodies, 874 contacts | 3.6 ms | 2.1 ms |
| Compounds, 12,033 contacts | 54 ms | 29 ms |

The time of the game includes that the test writes down each contact. Most of ours goes into the search for the nearest points, above all where bodies are deep in each other, which a solver would not let happen. The original works on four numbers at once and uses several threads. Nothing here stops pairs from being looked at by several threads later: each pair only changes itself, and what it finds is sorted after that.

## Plain data that is missing so far

Shapes do not have everything that files know. These come in through `contacts_mut()`, before the shape touches something, and the reader in `f4-scene` should give them:

- `know_corners`: the corners of each side of a `Shape::Convex`, and how far it may turn (`faces`, `indices`, `minHalfAngle`). Without them they are found from the points. 4 of 100 sides then have other corners, and in some files the angle is 0 where ours is not.
- `know_seams`: for each triangle of a `Mesh`, whether it is one piece with the next one (`quadIsFlat`) and whether it lies inside of a surface (`triangleIsInterior`). Without them, the first is found from the corners, and **no triangle lies inside**: something that slides over a floor then feels the edges. `crates/f4-oracle/tests/contacts/triangles.rs` shows how to read both.

Also missing, and not needed for what is here: the order of triangles and solid pieces among each other in a mesh (we take the triangles first), friction while nothing slides (`staticFriction`), and how materials want to be combined (`frictionCombinePolicy`). The lower friction and the higher bounce fit in all samples.

## Found in other files

- **Capsules are 1 % too thin** (`f4-scene/src/collision/shape.rs`, which `2-objects` has now). Havok takes 1 % off the radius of a `hknpCapsuleShape` when it makes one, for the thin block inside, and files have what is left. The reader has to divide `convexRadius` by 0.99. Only for a `hknpCapsuleShape` of its own or in a compound: those in a mesh have the whole radius. Until then, contacts of capsules are 2.5 millimeters off for a radius of 25 centimeters. The test corrects it for itself, in `with_whole_capsules`; this has to go when the reader is right.

## Decisions, with reasons

- **A tree of our own for the boxes**, not the original's with its layers and tasks. Pairs are sorted, so nothing of a tree shows. It uses `f4_physics::tree`.
- **One thread**, in the order that the threads of the original would leave. See "Time".
- **The memory of a pair is in the pair**, in place of streams of caches that are sorted and copied in each step.
- **A trigger holds what is in it until their boxes are apart.** It is odd, but so it is in the game: its files have the largest tolerance, so that it never looks again.
- **The order of points that pushed** is taken over with an error of the original, see below.
- **Impulses of a side that is gone** are spread over the new points, as in the original.

## Rows for CHANGES.md

| What | The original | Ours |
|---|---|---|
| Order of points that pushed (found, not changed) | It means to put them first. If more than two have to move, it uses the new order the wrong way round, and another point comes first | The same, since the order changes what the solver does (`Surface::put_loaded_first`) |
| Way out of something deep inside | Not always the shortest, as the search stops early | The shortest |

## What is left

- **Smooth edges for thrown things and characters.** In the original, `Quality::Thrown` and `Quality::Character` change the normals of contacts at the edges between triangles by what is beside them (`hknpNeighborWeldingModifier`) and by where the body goes (`hknpMotionWeldingModifier`). That needs three more things: which corners were the nearest (`distance::Start` has them), the `edgeWeldingMap` of the files, and two small tables from the executable. Ordinary bodies do not have it. For them, triangles inside of a surface do that work, and those are here. Nothing in the program sets one of the two qualities yet. Their contacts are found, but without that. The seven rows of it stay `todo`, also those of `hknpTriangleWeldingModifier`, which no quality of the game uses.
- **Contacts with a field of heights** (`Shape::Heights`): `is_solid` and `Pieces` know no pieces of it, so nothing touches one. Landscape in the game's files is a mesh.
- **What rests**: pairs of which both rest are kept aside and come back. The parts are there, but no test compares them with the game, since bodies only come to rest with a solver. Slice 12 can.
- `sticks` is always false in the tests, for the same reason.

## Ledger

140 rows, with `cargo xtask mark -`. `E::` stands for `f4_physics::engine::`, `C` for `E::contact::`, and the tests are `solid`, `meshes` and `compounds` in `steps.rs`, and `triggers` in `triggers.rs`:

```
ported	Ctouch::Touch::update solid	0x141908560
ported	Cplate::Touch::update_inside meshes	0x14190f250
ported	f4_physics::distance::between solid	0x1417fb910 0x141901bb0
ported	CEngine::find_contacts solid	0x1418f23c0 0x141776590 0x1418ed0e0 0x14176eeb0
ported	CEngine::find_contacts untested: bodies rest only when a solver lets them, which comes later	0x141755810 0x1417565f0 0x1417587d0 0x1418ed7b0 0x1418edab0 0x1418eded0
ported	CEngine::new_contact_pair compounds	0x14176a150 0x1418eab50
ported	Cpair::Engine::update_group meshes	0x141784c00 0x141783090
ported	Cpair::Engine::update_group compounds	0x14176c2c0
ported	Cpair::longest_kept_way meshes	0x141782da0
ported	Ctouch::Touch::stay meshes	0x141784880
ported	Cnear::Seeker::search meshes	0x141782e50
ported	Cpair::Engine::grip solid	0x1418eb400
ported	Cpair::Group::leave triggers	0x1418eb550
ported	Cpair::Both::tell triggers	0x14177ec00
ported	E::broad::Engine::find_pairs solid	0x14178b7c0 0x14178b6a0
ported	E::broad::Engine::surround solid	0x14178a9f0 0x14178b0a0
ported	E::broad::Surroundings::take solid	0x14178ad70
dropped	another tree holds the boxes of bodies, and it is not made anew in tasks (engine/broad.rs)	0x141916990 0x141916ea0 0x141918500 0x141918600 0x141918790 0x141918f10 0x1419190e0 0x1419192d0 0x14191a7f0 0x14191a840 0x14191a900 0x141916e00 0x141918ac0 0x141917550 0x141917810 0x141919fa0 0x14191a320 0x1417939a0 0x141794990 0x14179c570 0x14178a1d0 0x14178a510 0x14178b200 0x14178e380 0x1417904c0 0x141790980 0x141790ea0 0x141791240 0x141793100 0x141798cf0 0x141799ca0 0x14179aa80 0x141794460 0x1417907a0 0x141790940 0x141797940 0x141797c60 0x141797db0 0x14178b520 0x14178e6c0 0x14178e780 0x14178afd0 0x14191aa90 0x14191b540 0x14191b6a0 0x14191b820 0x14191ba70 0x14191bd60 0x14191bea0 0x14191ca90 0x14191caa0 0x14191cad0 0x14191cae0 0x14191acb0
dropped	one thread finds contacts, in the order that the threads of the original would leave	0x14177cb70 0x14177d120 0x1418f9c70 0x1418f9d40 0x1418fb1d0 0x1418fb370 0x1418fb4f0 0x1418fbc80 0x1418f9e00 0x1418fa350 0x1418fc910 0x1418fc960 0x1418fd100 0x1418fc970 0x1418f9630 0x1418f9a60 0x1418f9660
dropped	pairs are a list of ours with all that is remembered of them in it, which frees itself	0x1418ea9b0 0x1418eb170 0x1418eb820 0x1417871e0 0x1417872c0 0x1418ecda0 0x1418ecf80 0x14176bab0 0x14176bc40 0x14176bd80 0x14176beb0 0x141756870 0x1418ee160 0x14177bab0 0x14176e300 0x14176e450 0x14176e4f0 0x14176ed70 0x14176ee40 0x14176e8f0 0x14176a090 0x14176a480 0x14176a4f0
dropped	it measures time for a tool of Havok	0x1419d2420
dropped	no file of the game has a trigger of this kind	0x1418eba90 0x141788f30 0x141788fb0 0x141789020
dropped	one tree has all bodies, and filters decide about each pair	0x141769de0 0x141769e60 0x141769e70 0x141769e90 0x141dcdaf0 0x141dcdbe0 0x141dcdbf0 0x141dcdc10 0x141dcdc90 0x141dcdce0 0x141dcdd20
```

Left as `todo`, 130 rows that I had looked through for this slice, as they belong to others:

- Slice 10: `injectJacobian`, `reuseJacobian` and what else copies prepared contacts, modifiers for bounce, soft contacts and events of contacts, and `processNarrowPhaseResults`, which also gives them to the solver.
- Questions: nearest points of meshes, compounds and fields of heights (`getClosestPoints…`), which `World` answers in its own way, and rays, points and boxes that the original's tree answers.
- Smooth edges, as above.
- Fields of distances (`hknpSignedDistanceField…`). Whether any file has one was not looked up.

## Slices that should follow

10 (the solver) can begin. Beside it, a small one: the reader gives corners and seams, and the whole radius of capsules, which `2-objects` can take along. Then smooth edges, once something throws a grenade or a character is a body.
