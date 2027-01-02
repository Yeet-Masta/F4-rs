# 2-bodies: the world of physics and its bodies, without time (M6.4, slice 8)

No new dependency.

`f4_physics::Engine` is a port of the original's engine, Havok, behind `Physics`. It takes bodies, moves, changes and weighs them, and answers questions. **No time passes in it yet**: `step` does what comes before and after one, and nothing moves. Slices 9 to 13 fill that in, each in files of its own, which are there and empty.

## What there is

| File | What is in it |
|---|---|
| `engine.rs` | `Engine` with its lists, `prepare`, `remember_bounds`, `finish`, `recenter`, and `Physics` for it |
| `engine/member.rs` | Adding, hiding, showing and removing; `attach` and `detach`; weighing; what wakes |
| `engine/change.rs` | All of `Change`, and what the game can do besides: `put_quietly`, `turn_to`, `set_velocity_at`, `predicted`, `take_back`, `set_center`, `set_properties`, `set_material`, `set_quality`, `look_ahead`, `allow_rest` |
| `engine/body.rs`, `motion.rs`, `weight.rs` | A body, what moves it, and how heavy it is |
| `engine/quality.rs`, `properties.rs` | How much care contacts get, and what a motion does by itself |
| `engine/cells.rs` | The 16 cells of the solver and the order in which they are worked on |
| `engine/islands.rs` | What rests together |
| `engine/grid.rs`, `reach.rs`, `packed.rs` | The boxes on a grid, how far a body can come, and numbers with fewer bits |
| `engine/touches.rs` | What triggers say at the end of a step |

`World` still answers all questions. It can now hide bodies, change their size, filter and materials, and keep the key of a body that is gone.

## What a step needs, and where it is

| State | Where | Who needs it |
|---|---|---|
| Places, boxes of this step and the last one | `Body::place`, `bounds`, `last_bounds` | 9 |
| What contacts may still think of a place | `Body::drift` | 9, 10 |
| Contacts that must be found anew | `Body::needs_contacts`, `drops_contacts`, `has_new_bounds`, `Todo::contacts`, `new_pairs()` | 9 |
| Which bodies move, in the order of pairs | `awake()` | 9 |
| How much care | `Body::quality`, `Quality::priority` and `care` | 9, 10 |
| Centers, speeds, masses, limits for a push and a turn | `Motion`, by `Body::motion` | 10, 11 |
| What was in the last step | `Motion::last_velocity`, `last_spin`, `gone` | 10 |
| Cells and their motions, and the rounds | `cells()`, `cells::rounds`, `Cells::recount` | 10, 11 |
| Materials and layers | `world()`: `materials`, `filter`, `layers` | 9, 10 |
| Joints, and the pose that they pull towards | `group()` | 11 |
| Islands, who woke, who should rest, how long something has stood still | `islands()`, `woken()`, `tired()`, `Motion::rest` | 12 |
| Triggers, and what they say | `triggers()`, `Touches` | 12 |
| Gravity and the length of the last step | `gravity()`, the field `seconds` | 13 |

Inside of the crate, all fields of `Engine` can be reached from the files in `engine/`.

**The step in order**, as the original has it: `prepare`; find pairs (9); `remember_bounds`; contacts of all pairs, also of `new_pairs` (9); joints and the solver (10, 11); move (10) and clear `needs_contacts`, `drops_contacts` and `has_new_bounds` of what moved; take its bodies along (`Engine::follow_step`); rest (12); tell (`Touches::tell`); `finish`.

Numbers that are the same in every world of the game: 4 steps of the solver for each step, damping 1 and tau 0.6, contacts from 0.05 meters on (`reach::TOLERANCE`), accuracy 0.005, and 327.67 small steps for a meter (`Drift`). Of two materials, the lower friction and the higher bounce count. For rest, all files say: 0.0025 for how far and how much something may move, 26,623 and -26,213 for the limits of the way, 4 looks, and the exponents 115, 117, 6 and 115.

## Order

The solver works off contacts one after the other, so the order changes the result. Kept as in the original:

- **Keys of bodies.** The index of a key is the original's number. A key is used again only after the next `prepare`, the last one that was freed first. Whoever adds a body in another order gets another result.
- **`awake()`**: what comes is added at the end, and where one goes, the last one takes its place.
- **Motions in each cell**, in the same way, and **which cell** a motion is in. It changes when a body is put somewhere, and in `Cells::recount`.
- **`Motion::bodies`**: a new one comes in second. If one goes, the one before it is the first.
- **Islands** wake in the order in which they were marked, and their numbers are used again, the last one first.
- **`todo()`** and **`new_pairs()`**, in which a pair that goes is replaced by the last one.

One order differs: where a single change marks several islands, the original takes them as its tree of boxes finds them, and we take the lowest number first. Slice 9 makes that tree (`broad.rs`) and can change `resting_in` to follow it.

## Proof

`crates/f4-oracle/tests/bodies/`, with `exe` and `base`:

| Test | What is compared |
|---|---|
| `commands::all_bodies_are_the_same_after_each_command` (C1) | Bodies of every 31st mesh in `Fallout4 - Meshes.ba2`, in 100 worlds of the game and of ours. Each gets up to 120 of 32 kinds of random commands, and everything is compared after each one: places, centers, axes, speeds, masses, inertia, boxes, flags, all lists and their order, islands |
| `commands::solid_bodies_are_the_same_after_each_command` (C1) | The same with bodies of one solid piece, of every 29th mesh. Here boxes are compared too, and bodies may begin at rest |
| `tables::motions_come_into_the_same_cells` (C1) | Cells of the solver: nearest, woken, counted again |
| `tables::cells_are_solved_in_the_same_order` (C1) | The rounds |
| `tables::contacts_get_the_same_care`, `motions_have_the_same_properties` (C1) | The game's own tables |
| `tables::triggers_count_what_comes_and_goes` (C1) | What a trigger tells after random news |

One run has about 15,000 commands and takes 6 seconds in debug. `F4_SEED=<number>` gives other commands.

What is not equal to the last bit has its tolerance beside it in the test. The reasons: the game's fast reciprocals, which are not the same on all processors; masses with 8 bits; rotations with 16. Three things end a world of the test, as nothing can be compared after them: a box that touches another by one cell of the grid, several islands that one change wakes, and islands that are connected.

Without the game: 41 tests in the crate and 12 in `crates/f4-physics/tests/engine.rs`.

**Planted errors: 32, one at a time.** At first 26 were found. Six were not, and each showed something that the tests left out: what something fixed leaves, bodies that rest and are put together, pairs that are asked for (two), the border of the grid, and contacts of what comes back. The tests have all of that now, and find all 32.

The comparison with the game finds 27 of them. The five others take the tests without the game: keys that come back in another order, islands that are connected (a world of the comparison ends there), all waking where only some should, the border of the grid, and contacts of what comes back. The comparison finds the last one with other numbers in `F4_SEED`.

**Errors of ours that the comparison found**: what came off a motion forgot how much heavier it had been made; what was hidden and came back did not always ask for new contacts.

## What was not tested

- A body that never moved and gets a motion. The game makes that motion in its own code (`bhk`), not in Havok; the test makes it with Havok's functions, and then leaves out what the two do not have in common (`remade`).
- Another shape for a body: `Change::Scale` is compared with `setBodyShape` only for the same size.
- Bodies of several pieces: their boxes are smaller than the game's, which takes the box of a turned box. So fewer neighbors wake. That is on purpose, and the same as for questions.
- Threads. Nothing here uses any.

## Speed

Nothing was measured. Until slice 9 has a tree for boxes, each body that is added at rest looks at all others that are awake or rest (`lay_down`, `resting_in`). That is enough for tests and for a cell, but not for a whole worldspace.

## Decisions

- **No step is faked.** `step` prepares and finishes, and nothing falls. A world that seems to work would hide what is missing.
- **Lists instead of listeners.** The original calls whoever asked when a body is added, changed or wakes. Nothing of that is ported; the step and the game read `woken()`, `todo()` and the events.
- **Materials stay with their bodies.** The original has a library with a number for each. Nobody compares two numbers there, only what they stand for.
- **Numbers keep as few bits as in the original** (`packed.rs`). Each step begins with what the last one left, so otherwise no step could be compared.
- **`set_velocity_at` works with 64 bits**, as 32 are too few for thin sticks. The game's own result misses the wanted velocity by some percent there.
- **Jacobi's method for the axes of inertia**, as in the original, so that they come out in the same order.
- **Weights come from the files.** For bodies that are put together, the original works out each weight from its shape with the density of the first. All files say what each body weighs, and so we add those up.
- `Mass::inertia` is `None` only for bodies that no file describes. They get the inertia of a block of their size (`member::inertia_of`), until `2-solids` has the real one.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Several bodies held together, of which only the game moves the whole, get their mass back | Forgets to turn the axes along, so that they jump when they are moved next | They stay where they are | Nobody, as far as known | `all_bodies_are_the_same_after_each_command` in `crates/f4-oracle/tests/bodies/commands.rs`, which calls for the original what it forgets |
| Bodies of different density that are put together | All are as dense as the first | Each keeps its own weight | Things that are made of parts could weigh a little more or less | None: the test takes bodies of the same density |
| One change wakes several groups of resting bodies | In the order of a tree of boxes | In the order of their numbers | Nobody, until slice 9 | None |
| A point of a thin stick is to have a velocity | Misses it by some percent | Has it | Nobody | `solid_bodies_are_the_same_after_each_command` |

## For the main session

1. **`f4_scene::collision::mass` leaves out the center of bodies that only the game moves.** It returns `Mass::default()` if there is no mass, but the original turns such a body around the center in the file. The center and the axes should be read before that return. `add_held_centers` in the test shows how, and can go then.
2. **Two flags of bodies in files are not in `f4_physics::Body`**: 0x80 (1,976 of 47,437 bodies in every 4th mesh) and 0x10000 (186). They say who reports how hard it was hit. Slice 10 needs them as fields, for the sounds and the damage of things that fall.
3. **`2-ground` (pull request 92) also edits `world.rs`**, and has functions `layers` and `filter` with the same names and meaning. `Engine` asks `World` for filters, so its groups work here at once. One of the two copies goes.
4. All bodies of 47,781 have the quality that Havok gives them by itself, a motion of their own, and no margin. So `System` has all that a file says but those two flags.

## Ledger

203 of the 279 rows are closed: 114 `ported`, 89 `dropped`. Five of the ported ones say `untested` and why, all others name one of the tests above.

`cargo xtask mark -` with these lines, in which tabs are between the three parts. `C` stands for `crates/f4-oracle/tests/bodies/commands.rs::all_bodies_are_the_same_after_each_command`, `T` for `crates/f4-oracle/tests/bodies/tables.rs`, and `E` for `f4_physics::engine`:

```
ported	E::Engine::new C	0x1414ba770 0x1416e3880 0x14175eb70 0x14175ece0 0x1416a3c70
ported	E::member::Engine::add_as C	0x1414de1f0
ported	E::member::Engine::show C	0x1414deb80
ported	E::member::Engine::hide C	0x1414dee10
ported	E::member::Engine::create C	0x1414bd9d0 0x1416e4330 0x1416e43c0
ported	E::member::Engine::enter C	0x1414bdbd0
ported	E::member::Engine::leave C	0x1414be4e0
ported	E::member::Engine::remove_system C	0x1414be860
ported	f4_physics::world::World::add C	0x1416e41c0
ported	E::Engine::prepare C	0x1416e4450 0x14175f480
ported	E::Engine::finish C	0x1416e5250
ported	E::member::Engine::add_motion C	0x1414bfd30 0x14175f1b0 0x14175f280
ported	E::member::Engine::hold_together C	0x1414c2080
ported	E::member::Engine::let_go C	0x1414c2320 0x1414bfea0 0x14175f400
ported	E::member::Engine::list_awake C	0x1416e4f10
ported	E::member::Engine::wake_ring C	0x1416e4de0
ported	E::member::Engine::stop_one C	0x1414c24f0 0x1416e5010
ported	E::member::Engine::start C	0x14175fd10
ported	E::member::Engine::still C	0x14175fd80
ported	E::member::Engine::still_if_alone C	0x1414c4430
ported	E::member::Engine::renew_resting_beside C	0x1414c0dd0
ported	E::member::Engine::resting_in C	0x1414c0a30
ported	E::member::Engine::mark C	0x1414c08d0
ported	E::member::Engine::attach C	0x1414beea0
ported	E::member::Engine::detach C	0x1414bf2d0
ported	E::member::Engine::weigh_motion C	0x1414bff50
ported	E::member::Engine::ask_for_contacts C	0x1414b6500
ported	E::Engine::recenter C	0x1414c1d00 0x1417896a0
ported	E::change::Engine::predicted C	0x1414beb80
ported	E::member::Engine::update_reach C	0x1414b7050
ported	E::change::Engine::widen C	0x1414b7110
ported	E::change::Engine::allow_rest C	0x1414b6050
ported	E::change::Engine::set_mass C	0x1414b5250
ported	E::change::Engine::set_mover C	0x1414b56f0
ported	E::change::Engine::follow_motion C	0x1414b6720
ported	E::change::Engine::turn_to C	0x1414b2f90
ported	E::change::Engine::put C	0x1414b31f0 0x1414b2dd0
ported	E::change::Engine::take_back C	0x1414b5f60
ported	E::change::Engine::state C	0x1414b3710
ported	E::change::Engine::set_speed C	0x1414b3b40 0x1414b3820 0x1414b3940
ported	E::change::Engine::speed_to C	0x1414b42b0
ported	E::change::Engine::hit C	0x1414b3e60 0x1414b3f60 0x1414b40e0
ported	E::change::Engine::set_velocity_at C	0x1414b3d70
ported	E::change::Engine::set_center C	0x1414b4fb0
ported	E::change::Engine::set_scale C	0x1414b4880
ported	E::change::Engine::set_properties C	0x1414b4f00
ported	E::change::Engine::renew_contacts C	0x1414b61b0
ported	E::change::Engine::set_material C	0x1414b4bd0
ported	E::change::Engine::set_quality C	0x1414b4c80
ported	E::change::Engine::look_ahead C	0x1414b4d30
ported	E::change::Engine::set_filter C	0x1414b4b10
ported	E::change::Engine::place_changed C	0x1414b6850
ported	E::Engine::set_gravity crates/f4-physics/tests/engine.rs::a_space_moves_with_the_player	0x1414bc8c0
ported	E::body::Body::new C	0x1414db1e0 0x1414dab00
ported	E::body::Body::follow_center C	0x1414dad20
ported	E::body::Body::measure C	0x1414dafa0
ported	E::body::Body::follow_nothing C	0x1414db0b0
ported	E::body::Body::follow C	0x1414dae40
ported	E::motion::Motion::new C	0x1417225a0
ported	E::motion::Motion::set_speed C	0x14174f210 0x14174f180
ported	E::motion::Motion::speed C	0x14174ec70
ported	E::motion::Motion::set_weight C	0x14174f2c0 0x14174e900
ported	E::motion::Motion::take_back C	0x14174f370
ported	E::motion::Motion::velocity_at C	0x14174ed00
ported	E::motion::Motion::set_velocity_at C	0x14174ef80 0x14174f400
ported	E::weight::principal_axes C	0x141723460
ported	E::change::Engine::let_move C	0x141722940
ported	E::weight::Weight::held C	0x141723070
ported	E::quality::Quality::care T::contacts_get_the_same_care	0x14176f520
ported	E::properties::Properties::MOVING T::motions_have_the_same_properties	0x1417bf070 0x1416e6fe0
ported	E::cells::rounds T::cells_are_solved_in_the_same_order	0x1417773c0 0x141777260 0x141777240
ported	E::cells::Cells::new T::motions_come_into_the_same_cells	0x141777900 0x141777140
ported	E::cells::Cells::nearest T::motions_come_into_the_same_cells	0x1417779c0
ported	E::cells::Cells::woke T::motions_come_into_the_same_cells	0x141777b90
ported	E::cells::Cells::balance T::motions_come_into_the_same_cells	0x141778230
ported	E::touches::Touches::count T::triggers_count_what_comes_and_goes	0x1417745f0
ported	E::touches::Touches::tell T::triggers_count_what_comes_and_goes	0x141774880
ported	E::cells::Cells::one untested: no world of the game has only one cell; a test in the module checks the answer by hand	0x141777690
ported	E::cells::Cells::recount untested: it adds up what each thread has counted, which the test for the middles does itself	0x141777ca0
ported	E::change::Engine::state untested: getBodyVelocity, which the test calls, gives both at once	0x1414b3570 0x1414b3600
ported	E::grid::Grid::new untested: the test has a world of the size that Havok gives it	0x1416a44e0
dropped	only for the original's own reader of files, in whose place f4_formats::hkx::Packfile is	0x142ae5840 0x1419b5f30 0x1414db6a0
dropped	only frees memory, as Rust does by itself	0x1416e3a50 0x1416e3840 0x14176f790 0x14175ebb0 0x1416e7f70 0x1414cd2b0 0x1414bbf50 0x1414cce00 0x1416a3fc0 0x1414db6d0 0x1416e5cb0
dropped	bodies and motions are in slot maps, which grow by themselves and know which keys are free	0x1416e4550 0x1416e3e80 0x14175f500 0x14175ef40
dropped	a table of anything by a number and a body: who needs more of a body has a SecondaryMap by BodyKey	0x1416e5b50 0x1416e5ec0 0x1416e61a0 0x1416e6550 0x1416e36f0 0x1416e48e0 0x1416e49a0 0x1416e4a60 0x14063fcb0 0x14063fd90 0x14063fe70 0x1418d8c00 0x1418d8dc0
dropped	names of bodies are only for Havok's own tools	0x1416e46e0
dropped	only loads what comes next into the processor's cache	0x1416e4b50
dropped	bodies come into the world at once, see E::Engine::enter	0x1416e5090 0x1416e5200 0x1414be430
dropped	a plain value, see E::Todo	0x1416e4dc0
dropped	qualities are an enum, see E::quality::Quality	0x1418eed00 0x1418eed10 0x14176f440 0x14176f460
dropped	each body has its own materials, and each motion its own properties, so there are no libraries of them	0x1414b1320 0x1414b1450 0x1414b1680 0x1414b17d0 0x1414b2160 0x1416e6f70 0x1416e7140 0x1416e72c0 0x1416e83c0 0x1414c53f0 0x1414c5390 0x1414c5450
dropped	nobody is called when something happens: the engine has lists that the step and the game read	0x1414b2020 0x1414c7680 0x1414c7830 0x1414d2990 0x1414d29a0 0x1414d3550 0x1414d3620 0x1414d3bf0 0x1414d3db0 0x1414d3e80 0x1414d4520 0x1414c1bb0 0x1414c1b50 0x1414b8940 0x1414b8a20 0x1414b8b00 0x141773c20 0x1417733c0 0x1417738f0 0x141773570 0x141773500 0x1417736b0 0x1417741d0
dropped	messages, timers and checks for developers	0x141773770 0x1418eed50 0x1418eedc0 0x1418eedf0 0x1418eee90 0x1418eee20 0x1414c2060 0x1414d42b0 0x1414d43b0 0x1414d42f0 0x1414d4300
dropped	changes are made at once; none is put into a stream of commands first	0x14176f830
dropped	E::touches::Touches begins empty	0x1417745b0
ported	E::Engine::awake C	0x1416e4b20
ported	E::Engine::remember_bounds C	0x1416e4c60
ported	E::Engine::finish C	0x1416e4d20
ported	E::member::Engine::wake_one C	0x1414c2440
ported	E::member::Engine::lay_down C	0x1416e4f80
ported	E::member::Engine::stop_one C	0x1416e4e80
```

Left as `todo`, 76 rows, as they belong to what comes next:

- Slice 10: modifiers and their set, commands that the solver gives, damping of the solver, flags of materials, `enableBodyFlags` and `disableBodyFlags`, the numbers of motions for the solver.
- Slice 11: making, enabling and destroying constraints.
- Slice 12: settings for rest.
- Slice 13: the stages of a step, actions, and what leaves the world.
- Questions: `queryAabb`, the codec for tags, and four functions that unpack masked and scaled shapes. `activateBodiesInAabb` with a box in meters is for the workshop: `bodies_in` and `Change::Wake` do it, but nobody calls them so yet.
- `hknpMotionCinfo::initializeWithDensity`: for bodies that the game makes itself, with `2-solids`.

## Slices that should follow

9, then 10, then 11 and 12 side by side, then 13, as in `2-map-havok`. 14 (bodies and the scene) can begin now: it needs only `Engine`.
