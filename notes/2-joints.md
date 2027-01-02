# 2-joints: joints hold bodies together (M6.5, slice 11)

No new dependency.

Ball, hinge, limb, slider, weld and rod, with limits, friction and motors, and joints that break. `Engine::step` does it all. Also here: two capsules, which `notes/2-solver.md` named as missing.

## What there is

| File | What is in it |
|---|---|
| `engine/joint.rs` | `Held` (a joint with its bodies and its memory), the order, breaking, `hold_joints`, `joined`, `broken` |
| `engine/joint/parts.rs` | What a joint is made of in a step: `parts::all` |
| `engine/joint/row.rs` | A push along or around one axis: locks, limits, friction, motors |
| `engine/joint/three.rs` | Three directions at once: `Ball` keeps two points together, `Weld` two rotations |
| `engine/joint/rod.rs` | A distance between two points, as of a rope |
| `engine/joint/angle.rs` | Angles between two frames, and the care for what bends suddenly |
| `engine/joint/motor.rs` | How a motor follows its target |
| `engine/contact/capsules.rs` | Where two capsules touch |

**In short:** in each round, before all contacts, a joint pushes with its parts one after the other: motors, friction, limits of angles, locked axes, and its place as the last, so that it does not come apart. A part sees what the one before it did. Rows are worked out once for a step; `Ball`, `Weld` and `Rod` look in each round where both bodies will be at its end. Impulses begin at 0 in each step. What is remembered: how far friction gave way, how far motors are behind, the angle of a hinge (which counts whole turns), and how far a limb leans.

**Who does not touch since a joint holds them: nobody.** The original has a filter for it (`hknpConstraintCollisionFilter`), but nothing calls its constructor, and the functions of `hknpPhysicsSystem` that would change the filters of joined bodies have no callers either. Limbs pass each other by the part and the group in their `Filter`, which the files have.

**When one breaks:** if the sum of the squares of all its impulses in a step, pushes and turns mixed, is more than the square of its strength. Then it is off from the next step on (`Held::is_on`). `Engine::broken()` has the first bodies, and `Physics::step` tells `Event::Broke` for each. In the original, `bhkWorld::onBreakableConstraintForceExceeded` hears of it, and does nothing but switch it off. Files with such joints: `ButcherMeat01` to `03`, `CarHulk01`, `GibAttachRThigh`.

### What the files have

653 joints in the meshes of the base game: 284 balls, 189 limbs, 156 hinges with limits and 14 without, 8 sliders, 2 rods. No weld; the tests make some. Nothing else, so these kinds are not here: wheels, pulleys, cog wheels, racks, points on paths or planes, and the soft weld.

## For ragdolls (slice 25)

- `Engine::drive(system, Some(&Drive { rotations, strength }))` pulls all joints of a system that have a motor towards a pose. It stays until it is changed. `None` switches all motors off, and so does a `strength` of 0. `rotations` has the rotation of each body in the order of `Physics::bodies`, in any space that all share. `strength` scales the highest torque.
- **A joint that is driven does not rub**, as in the original: `setMotorsEnabled` switches friction off when it switches motors on.
- **Call `drive` once in each frame**, also with the same pose. `hknpRagdollMotorController::driveToPose` does so, and each time it forgets how far motors were behind. Without that they catch up faster.
- The original also has a strength for each bone (`m_boneStrengths`): what has 0 is switched off alone. `Drive` has one for all.
- A joint has one `Motor` for all its axes, as in all files. `hkbPoweredRagdollControlsModifier` changes stiffness, damping and the speeds of motors while the game runs; that needs a way to change `Held::joint.motor`.
- Motors follow: the way to a new target is added whole, but never what the motor was behind, which comes in with `speed_by_distance` and `least_speed`.
- `Engine::hold_joints(bodies, is_on)` switches the joints between some bodies. It does not know those that hold a body to the world.
- Limbs collide unless their filters say otherwise, see above.
- `hknpEaseConstraintsAction` and `hkpConstraintDataUtils::loosenConstraintLimits`, which make limits wider at first so that a stuck limb gets free, are left as `todo`. They change `Held::joint` for some steps.
- `hkpRagdollConstraintData::setInBodySpace` and the like are left too, as only ragdolls call them.

## For rest (`2-rest`)

`Engine::joined()` has the pairs of bodies that move and are held by a joint which is on: they have to rest and wake together. `wake_joined` wakes a body when a joint is made or switched on and the other body is awake.

## What is wrong in shared types

I did not change them:

- `Joint::strength` says "how hard one must pull", but it is an impulse of a step (kilograms times units a second). A force would be 60 times as much.
- `Motor::torque.0`, the lowest one, is never used: see "Decisions".
- **Files say whether a motor is on** (`isEnabled`), and `f4_scene::collision` does not read that. Two limbs have it on in the file, and then they pull and do not rub, without anybody asking. Four sliders have it on without a motor. Here, nothing pulls until `drive`.
- `Event::Broke` names only the first body. If a body has two joints, one cannot tell which one broke. `Engine::broken` is the same.
- `Lean::angles` cuts what is below 0 off, as the least angle of a cone is -100 in files. With two equal axes, a least angle of 0 therefore counts as none.

### Changes in files that are not of this task

- `engine.rs`: `joint` is public, `Group::joints` has `Held`, the fields `broken` and `joints_made`, `with_one_cell` (for tests), and `step` tells `Event::Broke`.
- `engine/solver.rs`, `solver/movers.rs`: joints come before `Hold` and contacts; `turn_of`, `Speed`, `before`, `speed_of_step`.
- `engine/member.rs`, `engine/body.rs`: `Held` is made, and what it joins wakes; `Place::ORIGIN`.
- `engine/contact.rs`, `contact/pair.rs`, `contact/touch.rs`, `contact/solid.rs`: two capsules go their own way.
- `crates/f4-world/src/body/engine.rs`: `hold_joints` does something now.
- `crates/f4-physics/tests/engine.rs`: one line for `Held`.
- `crates/f4-oracle/tests`: `bodies/original.rs` has `Collision::address`; `contacts/both.rs` leaves joints out, as its world of the game has none; `solver` allows several capsules, and has a test for them.
- `crates/f4-oracle/tests/hud_frame/marks.rs`: a needless `&`, which Clippy refused on `claude/2-train14`.

## Proof

`crates/f4-oracle/tests/joints`: a world of the game's own Havok and one of ours, with the same bodies and joints from `Fallout4 - Meshes.ba2`. By default a part of the files; **`F4_ALL_JOINTS=1` takes all, and all of them pass** (15 seconds).

One step from the same state, 20 times for each sample. Differences are below this for so many of 100 bodies, in meters a second:

| Joints | Compared | 50 | 90 | 98 |
|---|---|---|---|---|
| Balls | 5,680 | 0.000004 | 0.000019 | 0.000039 |
| Hinges | 760 | 0.000008 | 0.000031 | 0.000061 |
| Hinges with limits | 2,560 | 0.000057 | 0.00019 | 0.00031 |
| Limbs | 1,840 | 0.000052 | 0.00018 | 0.00033 |
| Sliders | 1,200 | 0.000007 | 0.000015 | 0.000039 |
| Rods | 560 | 0.000037 | 0.00022 | 0.00024 |
| Made up: hinges, limbs, sliders with narrow limits and friction | 7,200 | 0.000086 | 0.00027 | 0.00047 |
| Made up: ropes with a shortest and a longest length | 1,400 | 0.000045 | 0.00021 | 0.00024 |
| Made up: held to the world | 7,040 | 0.000008 | 0.00011 | 0.00073 |
| Made up: welds | 1,220 | 0.000005 | 0.00014 | 0.00015 |
| Made up: motors of hinges, limbs and sliders; the game's own function switches them on, once or in each step | 3,000 | 0.000009 | 0.000092 | 0.00066 |

The lines that stand for three tests have the largest of each. Centers differ by less than 12 micrometers for 98 of 100. It is not the same to the last bit: as in `2-solver`, the original divides and takes roots with fast instructions, and an error of a micrometer becomes 144 times as much speed.

- **A hundred steps** without putting ours back: 16 samples end at most 0.14 millimeters apart. Of all 117, 5 end more than 1 millimeter apart. They are two skeletons, a dead brahmin (twice, as it has two kinds of joints) and a robot's arm, which whirls at its top speed. There, a difference grows by a quarter in each step. After the first step, two are more than 10 micrometers apart: the hinges of two robot legs, which begin bent by a quarter turn to the side; how far they are turned is then the angle between two numbers that should be 0, so rounding decides whether they are at their limit, in the game too.
- **Breaking:** 27 joints broke in the same step in both worlds, none in only one.
- **Joints and contacts together:** half of the bodies differ by less than 0.000025 meters a second. The others are for the next heading.
- **Two capsules** (`tests/solver`): 12,880 contacts are the same and 160 are not; 534 of them touch along a line.

### Found beside it: the order of four points

Where wide sides overlap, contacts of ours have their four points in another order than those of the game, or others of them. Without a joint this hardly shows, as both bodies come apart at once. With one that presses them together, speeds differ by up to 0.3 meters a second. For `LunchBoxKids01` in 8 directions, I tried all orders of the points in ours: in 6 of them one order gives the speeds of the game to 0.00002, and in the other two the points are others too. So joints and their turn are right, and **this belongs to contacts** (`engine/contact/overlap.rs`).

Skeletons whose bones are deep in each other cannot be compared so: a turn by a millionth of a radian changes their speeds by up to 1.1 meters a second in the game itself.

### Errors that were planted

Each alone, against the tests of the crate and those beside the game in `joints` and `solver`.

| Error | Tests of the crate that failed | Beside the game |
|---|---|---|
| Friction gives way by the same everywhere | 1 | 11 |
| What friction gave way is forgotten | 0 | 8 |
| Limits may pull too | 3 | 15 |
| Motors begin at 0 in each round | 0 | 3 |
| Limits as hard as locks | 0 | 12 |
| A twist is as hard when it is bent | 0 | 7 |
| Sudden bends are thrown back at once | 1 | 7 |
| Nothing of a sudden bend comes in by itself | 1 | 7 |
| The second body is turned the same way as the first | 1 | 15 |
| What the rounds before did is missing in where bodies will be | 0 | 15 |
| Rods with the inertia around the right axes | 0 | 3 |
| Motors use their lowest force | 1 | 3 |
| Motors go only 90 % of the way to a new target | 1 | 2 |
| Driven joints rub | 1 | 2 |
| What motors were behind stays when they are switched on again | 0 | 2 |
| Joints by their age, backwards | 0 | 11 |
| The place of a joint first, and its limits last | 0 | 15 |
| A hinge holds around one axis only | 0 | 12 |
| Joints break at the square of their strength | 1 | 1 |
| Friction has the force of a whole step in each round | 1 | 11 |
| Whole turns of a hinge are not counted | 1 | 2 |
| Limits of sliders push both bodies at one place | 0 | 3 |
| Joints after contacts | 0 | 1 |
| Capsules touch at one point only | 1 | 1 |
| Capsules with their whole radius | 0 | 1 |
| The thicker capsule comes first | 0 | 1 |
| Capsules forget what their points knew | 0 | 1 |
| Points of all directions are one contact | 1 | 0 |

All are found. "Joints after contacts" and "Driven joints rub" were missed at first; `joints_hold_what_touches_as_in_the_game` was written for the first, and the tests of motors call the game's own switch since then.

## Not tested

- Several cells beside the game: the world of the test has one thread and so one cell. The order of cells is that of contacts, and a test of the crate looks at it.
- Steps of another length than 1/60 second.
- The order of joints after the original has used the number of a joint again, which it does after 4,096.
- Capsules inside of compounds go the ordinary way, as in the original, and were not looked at.
- Joints of things that are placed larger or smaller.

## Decisions

- **A part for each thing, and not a list of bytes.** The original writes "schemas" of different sizes into a stream, and a loop reads them. Here it is `enum Part`.
- **Kinds are not written down.** `Joint` says what is locked, limited or free, and the parts follow from it. All joints of the files get the parts of the original in its order.
- **Age, and not a number**, orders joints, since numbers used again would make the result depend on what was there before.
- The C++ of `hkCalcMotorData` has the way to the target and the error of the motor swapped. The machine code says what is here.

Rows for `CHANGES.md`:

| What | Original | Here |
|---|---|---|
| Inertia of rods (found, not changed) | `solveStableStiffSpring` takes turns around the axes of the world times the inertia around those of the body, so a rod at a long body pushes a little too hard or too softly | The same, since it is how ropes feel (`Rod::solve`) |
| Lowest force of motors (found, not changed) | A position motor takes the highest force in both directions, and the lowest one of the file is never read | The same (`parts::motors`) |
| What breaks a joint (found, not changed) | Impulses along axes and turns around them are added as if they had one unit | The same (`Part::impulse_squared`) |
| Order of joints (changed) | By number, and numbers are used again after 4,096 joints | By age, so the result does not depend on joints that are gone |

## Ledger

181 rows, with `cargo xtask mark -`. `J::` stands for `f4_physics::engine::joint::`, `E::` for `f4_physics::engine::`, and `tests/` for `crates/f4-oracle/tests/`:

```
ported	J::Engine::prepare_joints tests/joints/steps.rs::limbs_hold_as_in_the_game	0x1418f7730 0x1418f6f30 0x1418f74b0
ported	J::parts::all tests/joints/steps.rs::limbs_hold_as_in_the_game	0x1419d2be0
ported	J::Jobs::hold tests/joints/steps.rs::limbs_hold_as_in_the_game	0x1417a0f40
ported	J::three::Ball::new tests/joints/steps.rs::balls_hold_as_in_the_game	0x1419d83b0
ported	J::three::Ball::solve tests/joints/steps.rs::balls_hold_as_in_the_game	0x1417a74c0 0x1417a64e0
ported	J::three::Ends::after tests/joints/steps.rs::balls_hold_as_in_the_game	0x1417a3d50
ported	J::three::give tests/joints/steps.rs::balls_hold_as_in_the_game	0x1417a2aa0 0x1417a3370
ported	J::three::Weld::solve tests/joints/made.rs::welds_hold_as_in_the_game	0x1417a73b0 0x1417a6a60
ported	J::rod::Rod::solve tests/joints/steps.rs::rods_hold_as_in_the_game	0x1417a7770
ported	J::row::Row::solve tests/joints/made.rs::narrow_limbs_stop_as_in_the_game	0x1417a4960 0x1417a4ae0
ported	J::row::Row::solve tests/joints/made.rs::narrow_sliders_stop_and_rub_as_in_the_game	0x1417a4d30
ported	J::row::Row::solve tests/joints/made.rs::sliders_move_by_themselves_as_in_the_game	0x1417a4ee0
ported	J::row::Row::along tests/joints/steps.rs::sliders_hold_as_in_the_game	0x1419e7d90 0x1419e8260
ported	J::row::Row::along tests/joints/made.rs::narrow_sliders_stop_and_rub_as_in_the_game	0x1419e85a0 0x1419e8790
ported	J::row::Row::around tests/joints/steps.rs::hinges_hold_as_in_the_game	0x1419e8440
ported	J::angle::around tests/joints/made.rs::narrow_hinges_stop_as_in_the_game	0x141931e90
ported	J::motor::Memory::follow tests/joints/made.rs::hinges_turn_by_themselves_as_in_the_game	0x141a7ac90
ported	J::parts::motors tests/joints/made.rs::sliders_move_by_themselves_as_in_the_game	0x141a7aeb0 0x141a7b000
ported	J::Engine::remember_joints tests/joints/long.rs::joints_break_as_in_the_game	0x1417a2080 0x1417890e0 0x141d73220
ported	E::solver::movers::Movers::speed_of_step tests/joints/made.rs::limbs_move_by_themselves_as_in_the_game	0x1417a8f50
ported	E::solver::Pace::new tests/joints/steps.rs::limbs_hold_as_in_the_game	0x1418f76b0
ported	J::Held::switch_motors tests/joints/made.rs::hinges_turn_by_themselves_as_in_the_game	0x14192ad30
ported	J::Held::switch_motors tests/joints/made.rs::limbs_move_by_themselves_as_in_the_game	0x141930310
ported	J::Held::new tests/joints/steps.rs::limbs_hold_as_in_the_game	0x141760e00
ported	E::member::Engine::add_as tests/joints/steps.rs::limbs_hold_as_in_the_game	0x1414df0e0 0x1414c0390
ported	J::Engine::hold_joints crates/f4-physics/tests/joints.rs::a_joint_that_is_off_holds_nothing	0x1414c0640 0x1414c06f0
ported	J::Engine::wake_joined crates/f4-physics/tests/joints.rs::a_joint_wakes_what_rests_if_the_other_body_is_awake	0x1414c41f0
ported	J::Engine::joined crates/f4-physics/tests/joints.rs::bodies_know_with_whom_they_are_joined	0x141d6dfb0
ported	E::contact::capsules::near tests/solver/steps.rs::capsules_push_each_other_as_in_the_game	0x141890ac0 0x1416588c0
ported	E::contact::capsules::together tests/solver/steps.rs::capsules_push_each_other_as_in_the_game	0x141787750
ported	E::contact::pair::Engine::update_capsules tests/solver/steps.rs::capsules_push_each_other_as_in_the_game	0x141787460
dropped	joints that go with their bodies are removed with the group of their system, and no list of who holds whom is kept (engine/joint.rs)	0x1414c0520 0x141d6e000
dropped	one thread works out joints	0x1418f7c40 0x1418f83f0
dropped	all joints of what is awake are sorted in each step, so those of what wakes are among them	0x1418f72c0
dropped	crate std	0x1418f6eb0 0x1418f6ed0 0x1418f89a0 0x1418f8b60
dropped	joints are in the list of the system that they came with	0x141761710 0x141761790 0x1417617e0 0x1417618b0 0x141761b30 0x141761c10 0x141761c80
dropped	parts of a joint know how hard they pushed, and there is one solver for them, so nothing finds room or hands on arguments	0x141764c50 0x1417a0db0 0x1417a0e00 0x1417a2e30
dropped	each system has joints of its own, so motors need no copies	0x1417c0f50 0x141eca7b0
dropped	two capsules keep nothing from step to step, as in the original, so there is no memory to prepare	0x1418eb9f0
dropped	it tells which functions the game has to call	0x1414d4120 0x1418dea20
dropped	a joint is plain data (f4_physics::Joint), which the reader of files makes; nobody asks whether it is valid	0x1418de6d0 0x1418de730 0x1418de740 0x1418de750 0x1418de760 0x14192d490 0x14192d4a0 0x14192d4c0 0x14192d4e0 0x14192d4f0 0x14192d520 0x14192d530 0x14192d550 0x14192d560 0x14192d580 0x14192d5a0 0x14192d620 0x14192d6f0 0x14192d500 0x14192d5f0 0x14192d360 0x14192b6f0 0x14192b700 0x14192b730 0x14192b770 0x14192b780 0x14192b790 0x14192b7a0 0x14192b7c0 0x14192b7d0 0x14192b800 0x14192b820 0x14192b8a0 0x14192b9b0 0x14192b750 0x14192b870 0x14192b430 0x14192ec90 0x14192eca0 0x14192ed30 0x14192ed50 0x14192ed60 0x14192ed70 0x14192ed90 0x14192eda0 0x14192edd0 0x14192edf0 0x14192ee40 0x14192ee60 0x14192ef60 0x14192e760 0x14192a6c0 0x14192ad70 0x14192ad80 0x14192ae20 0x14192ae40 0x14192ae50 0x14192ae60 0x14192ae80 0x14192ae90 0x14192aec0 0x14192aee0 0x14192af30 0x14192af80 0x14192b350 0x14192a700 0x14192a800 0x14192eff0 0x14192f020 0x14192f170 0x14192f740 0x14192f750 0x14192f7d0 0x14192f7f0 0x14192f950 0x14192f9f0 0x1419303d0 0x1419304c0 0x1419304e0 0x1419304f0 0x141930500 0x141930520 0x141930530 0x141930560 0x141930580 0x1419305d0 0x1419305e0 0x141930770 0x1419303e0 0x14192fa20 0x14192d150 0x14192d1f0 0x14192d200 0x14192d220 0x14192d1c0 0x1419c8a50 0x1419c8ae0 0x1419c8af0 0x1419c8b00 0x1419c8b20 0x1419c8b50 0x1419c8b70 0x1419c82e0 0x1419c82f0 0x1419c8300 0x1419c8320 0x1419c8340 0x1419c8350 0x1419c8360 0x1419c8370
dropped	it counts how much room the solver needs for a joint, and here each joint has a list of its parts	0x1419c83b0
```

`hknpSolverBuildJacobianFromAtomsNotContact` and `solveJacobiansImpl` are one large `switch` each. They are `ported`, as all kinds of the files are here; their cases for kinds that no file has are not.

Left as `todo`:

- Kinds that no file has: deformable, pulley, wheel, hinge and ragdoll limits alone, point to plane and to path, with their solvers (`solvePulley`, `solveDeformable…`) and the copies in `hkpConstraintDataUtils`. They look like rows for "what no file uses"; I did not check whether some code makes one.
- Immediate joints (`initImmediate…`), for characters, and the tasks for threads (`hknpConstraintSetupTask`), for slice 13.
- `hknpConstraintForceEventCreator`: tells the impulse of each joint. I found nobody who listens.
- `hknpEaseConstraintsAction`, `hknpSafeEaseConstraintsAction`, and the setters named under ragdolls, for slice 25.

## Slices that should follow

1. A small one in contacts: the order and choice of four points in `overlap.rs`. Ragdolls feel it, as their limbs are pressed together.
2. A small one in `f4_scene::collision`: read `isEnabled` of motors.
3. Ragdolls (25), with the limits that are loosened at first.
