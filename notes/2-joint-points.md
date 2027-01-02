# 2-joint-points: the order of four points, and motors that files switch on

No new dependency. Begun at `claude/2-train15`.

**Files outside of the brief's, as the order could not be made the same without them** (each a few lines, but for the first):
`f4-physics/src/engine/rotation.rs` (new), `engine/packed.rs`, `body.rs`, `motion.rs`, `weight.rs`, `member.rs`, `change.rs`, `engine.rs`, `f4_physics::event`, `f4-scene/src/collision.rs` and `collision/fields.rs`. One line each in tests of `f4-game` and `f4-world`, one limit in `tests/solver/steps.rs`.

## Why the order was another one

Where sides lie flat on each other, all their points are equally near. So the last digits of a float decide which one comes first, and this one decides the other three. None of it was the choice of four points itself, which `2-contacts` had right but for ties.

| Cause | Where it is now |
|---|---|
| Of several points that are equally near or far, the original takes the first, third, second, fourth of each four it looks at together; of those to the sides, the last | `overlap::Tie` |
| Distances: the second side is measured in its own body, from the first corner of the first side | `Overlap::new` |
| Places of bodies: the original adds in another order than `glam` | `rotation.rs`, `Body::place_at` |
| Bodies that are put somewhere: a fast root makes rotations 1e-7 too short, and always does | `rotation::about_unit` |
| How the axes of a mass are turned in a body is packed by cutting off. 1e-9 less than 0 becomes a whole step, and tilts the body by 7e-5 radians | `Mass::axes_in`, `Engine::create`; the reader keeps the last digits (`collision::unit`) |
| The normal of a contact that stays is packed into 3 x 16 bits | `packed::PackedDirection` |
| The original ends its search for the nearest points at 1e-5 meters, so its normals are off by up to 1e-5 | `contact/nearest.rs` |
| Lengths came back from units of the game times `1 / METER`, which is right for 81 of 100 numbers. Divided, it is right for 95 | `Solid::new` |

`contact/nearest.rs` is the original's search (`hkcdGsk`). If pieces are in each other, `distance::between` goes on, as before: the original's way out of something (`handlePenetration`) is not ported.

## What is the same now

`tests/contacts/flat.rs`: 400 random pairs of solids, put onto each other with a side, 12 steps each.

| Pairs that | Contacts | Same points in the same order | Before | Same points in another order |
|---|---|---|---|---|
| Rest | 1,299 | 93 % | 54 % | 6 % |
| Slide | 2,589 | 92 % | 54 % | 5 % |
| Turn | 1,858 | 95 % | 51 % | 4 % |

"Before" is from the same test with every 7th mesh in place of every 17th.

**`LunchBoxKids01`** (the mesh with the joint is `LunchBoxKids01Dest.nif`), first step: in 51 of 60 directions the speeds are those of the game to 1e-4 meters a second. In the other 9 the game itself comes to other speeds, by up to 0.4, if all is turned by a millionth of a radian. In 8 of them ours are those of one of 39 such worlds to 1e-4, in the last one to 1.6e-4. The test takes 16 directions. In later steps, points are chosen again, and a different choice then stays for some steps.

| Other tests | Before | Now |
|---|---|---|
| Bodies in `joints_hold_what_touches_as_in_the_game` that are the same | 50 % | 70 %, and 80 % to 0.0004 m/s |
| `solver`: contacts that are not the same, of solids / on meshes | 234 / 348 | 80 / 158 |
| of compounds / on meshes | 829 / 3,520 | 223 / 2,803 |
| `contacts`: other points, of solids / on meshes | 19 / 61 | 11 / 39 |
| other order, of solids / on meshes | 59 / 155 | 46 / 107 |

Limits in all of them are closer now.

**What is left, and why:**

- **One in twenty lengths loses its last digit** on the way from meters to units of the game and back. Only meters in the files' shapes up to the contacts would end that.
- **The original divides with fast instructions** whose last digits depend on the processor. So there is no single order of the game in such cases. Ours has plain divisions, as `2-solver` decided. With the instructions in ours, 2 to 4 of 100 pairs more were the same on this machine.
- Triangles inside of a surface (`plate.rs`) have their own choice of points, which was not looked at.

## Joints

- **`Joint::pull`** (new): where the motor of a joint pulls from the beginning, if its file says that it is on. It holds until `Physics::drive` is called for the system, also with `None`. Hinges and limbs are read. Four sliders have it on, but without a motor, so nothing pulls them.
- Such a joint **rubs too**, as the file has both switched on. Only who drives it switches friction off.
- **`Joint::strength`** says that it is an impulse of a step.
- **`Event::Broke(Broken { bodies, joint })`**: both bodies, and the place of the joint in `System::joints`. `Engine::broken` has the same.

**For `2-ragdolls`**, which changes `engine/joint.rs` too: its `Held::new` should begin with the pull of `joint.pull` (`Pull { apart, strength: 1.0, rubs: true }`), and `set_pull` from `drive` replaces it. `Pull` has `rubs` now.

## Not tested

- Another processor than this one (Intel). The first guess of its roots near 1 is a constant in `about_unit`.
- Hinges and limbs with motors were switched on in the files by the test. The two limbs that have it on by themselves want to go half a turn away, where the last digit decides the way: for these, the game and ours differ.
- The motor of a slider, as no file has one.

## Rows for CHANGES.md

None: all of it comes nearer to the original.

**Time:** finding contacts takes 2.0 to 2.2 times as long as in the game, and did 1.9 to 2.0 times before. The machine was not quiet enough for more.

## Errors that were planted

Each alone, against the tests of `f4-physics` and `contacts`, `joints` and `solver` beside the game.

| Error | Tests of the crate that failed | Beside the game |
|---|---|---|
| Nearest and farthest point: the last of equal ones | 2 | 3 |
| Points to the sides: the first of equal ones | **missed at first**, 1 added | 0 |
| The sides the other way round | 1 | 13 |
| What lies on a border does not begin there | 11 | 2 |
| Distances of the second side in the first body | 0 | 3 |
| Normals that stay are not packed | 0 | **missed at first**, 3 since the test compares them |
| Places of bodies by `glam` | 0 | 3 |
| An exact root when bodies are put somewhere | 1 | 1 |
| Packed axes worked out from the motion again | **missed at first**, 1 added | 0 |
| A search to 1e-7 meters | **missed at first**, 1 added | 0 |
| Farthest corner: the first of equal ones | 1 | 0 |
| Each search begins anew | 0 | 1 |
| Lengths times `1 / METER` | **missed at first**, 1 added | 0 |
| Motors that files switch on do nothing | 1 | 1 |
| Such joints do not rub | 0 | 1 |
| A broken joint is counted among those that are there | 1 | 0 |

CHECKS

## Ledger

```
ported	f4_physics::engine::contact::nearest::search crates/f4-oracle/tests/contacts/flat.rs::sides_that_slide_have_the_points_of_the_game	0x141901bb0 0x1419083b0
ported	f4_physics::engine::contact::nearest::farthest crates/f4-oracle/tests/contacts/flat.rs::sides_that_slide_have_the_points_of_the_game	0x1401a2d90
```

The helpers of the search are `dropped` already, as they are inlined in the executable.

## Slices that should follow

1. `handlePenetration`: how the original finds the way out of something deep inside. Only then deep contacts can have the same normals.
2. Shapes in meters from the files to the contacts, if somebody wants the last 5 % of the pairs.
