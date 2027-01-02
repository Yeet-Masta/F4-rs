# 2-solver: what touches is pushed apart (M6.4, slice 10)

No new dependency.

Things fall, hit each other, slide, bounce and lie. `Engine::step` does it, and `Engine::pushes` tells which contacts pushed how hard. Joints hold nothing yet, and nothing comes to rest.

## Which of the two solvers the game runs

**Only the one for streams**, `hknpStreamContactSolver`. `hknpMxContactSolver`, which solves four contacts at once, is never reached, so it is not ported:

- The constructor of `hknpWorld` makes an `hknpMxContactSolver` only if `hknpWorldCinfo::m_contactSolverType` says so. The constructor of `hknpWorldCinfo` writes 0, which is the other one.
- Three functions make worlds. `bhkWorld::Init` (0x141d712c0) never writes that field. The constructor of `hkbnpPhysicsInterface` (0x1418d42c0) and `hknpWorldSnapshot::createWorld` (0x141dd8350) have no callers.
- The functions of the Mx solver are only in its own table, or are called by each other and by `hknpContactJacobianUtil`, which asks for the kind of solver first.

## What there is

| File | What is in it |
|---|---|
| `engine/solver.rs` | `Engine::solve`, the order, `Pace` (how a step is divided), `Hold` (where joints come in), `Push` (what listeners hear) |
| `engine/solver/movers.rs` | What the rounds change of each motion; gravity, calming, highest speeds, damping, and how far a motion goes |
| `engine/solver/rows.rs` | What a push between two bodies does, and how hard it has to be |
| `engine/solver/contact.rs` | A contact as it is prepared and solved, and what it remembers |
| `engine/solver/friction.rs` | Friction in two directions and around the normal |
| `engine/solver/bounce.rs` | How fast something came, until it has been stopped and goes back |

How it works, in short: a step of 1/60 second has 4 rounds, and a longer one has more (`Pace::new`). In each round, every contact pushes at each of its points and then holds with its friction, one after the other. Impulses begin at 0 in each step. After each round but the last, everything goes on a little and gets a quarter of its gravity. Six tenths of what is wrong are made up for in a round, and for friction half of that. What is deep comes out with 5 % in a step, and at most 1 meter a second. What fell for more than ten steps can bounce, once it has been stopped to a quarter of its speed.

### Changes in files that are not of this task

- `engine.rs`: the module is public, the field `pushes`, and `step` calls `solve` in place of `settle`.
- `engine/contact.rs`: `found` can be seen by the solver, `surface_mut`, and `Mark` is public.
- `engine/contact/touch.rs`: a contact has the `Memory` of the solver beside that of its points, so that both are forgotten together. `Mark` says which corner a point is, for bouncing.
- `engine/member.rs`: `move_to_cell`, taken out of `update_cell`, since the solver looks for all cells before it changes the first.
- `engine/motion.rs`: `NO_LIMIT` can be seen by the solver.
- `tests/engine.rs`: two tests have no gravity now, as things fall.
- `crates/f4-oracle/tests/contacts/both.rs`: bodies of the game get their group, as `main` asks for. The same lines are in group 12.

## Order: what has to be kept

Each contact changes what the next one sees. So this order is part of the result, and is that of the original with several threads, as the game runs it (`hknpSolverScheduler::addSolverTasks`):

1. In each round: joints, by the rounds of the links between cells (`cells::rounds`).
2. Contacts between two motions, by the same rounds. In a link, they go as `notes/2-contacts.md` says.
3. Contacts with what never moves, by the cell of the other body.
4. Then the next round begins for everything.

Cells of one round of links have no motion in common. So several threads can work on them with the same result, which is what these cells are for.

## What is not there, and where it comes in

| What | Where |
|---|---|
| **Joints** (slice 11) | `Engine::solve(&mut impl Hold)`. `Hold::hold(round, pace, movers)` is called **at the beginning of each round, before all contacts**. It gets the speeds of both motions with `Movers::pair(places)`, and puts them back with `set_pair`. `Movers::place_of(motion)` gives the place, which stays the same during a step. Joints have to go by `cells::rounds` there. `Pace` has all numbers of a round. Like contacts, joints have to compare with the sum of all rounds, which `Mover::velocity` already has. `a_joint_can_hold_something_in_each_round` in `tests/pushing.rs` shows it |
| **Belts** (`hknpSurfaceVelocityModifier`) | They change what `Prepared` wants along the surface (`Friction::wanted`). `Material` has no speed of its surface yet. No sampled file has one |
| **Soft contacts, other masses** (`hknpSoftContactModifier`, `hknpMassChangerModifier`) | They change `Row::mass` and `Row::wanted` after `Prepared::new`. No sampled file has them |
| **A highest impulse** (`maxContactImpulse`, and the event of it) | After each contact in `Engine::solve`. Each of 4,152 sampled materials has no limit |
| **Rest** (slice 12) | After `Engine::solve`, from `last_velocity` and `last_spin`. Contacts of what rests keep their `Memory`, as it is in their pair |
| **Who may hear of a push** | Flag 0x80 of a body in the files: 630 bodies in every 7th mesh have it, and 95 also 0x10000. `f4_physics::Body` does not know it, so `pushes` has all. Whoever plays sounds has to look only at those whose `begins` is true. The original tells no more, unless a listener asks it to go on |
| **More rounds for some bodies** | `BodyQuality` can ask for it (0x40). None of the game's does |

## Proof

`crates/f4-oracle/tests/solver`: a world of the game's own Havok and one of ours, each with its own solver, with bodies from every 29th mesh of `Fallout4 - Meshes.ba2`.

### One step from the same state

60 worlds with 20 steps each (`steps.rs`). After each step, ours is put to where the game's is. Contacts are "the same" if they have as many points, with the same distance and offset. Bodies are compared if all contacts of their world are the same.

| Scene | Same contacts | Others | Pushes | Taken over from the step before |
|---|---|---|---|---|
| 8 solid bodies | 1,167 | 327 | 424 | 70 |
| 5 solid bodies on a mesh | 6,331 | 1,484 | 2,056 | 418 |
| 6 compounds | 2,644 | 351 | 836 | 0 |
| 4 compounds on a mesh | 13,367 | 7,039 | 7,159 | 3,356 |

| Differs by less than | half of them | 90 of 100 | 98 of 100 |
|---|---|---|---|
| Velocity, in meters a second | 0.00000025 | 0.000063 | 0.00028 |
| Spin, in radians a second | | | 0.0019 |
| Center, in meters | | | 0.0000055 |

Impulses and friction are compared through the events of the game (below) and through its memory of each contact.

**Why they differ:**

- The original divides and takes roots with fast instructions, which are right to 12 or 23 bits. Processors of other makers give other digits there, so the original does not have the same bits everywhere either.
- A distance becomes 144 times as much speed. The contacts of both worlds already differ by a few micrometers, see `notes/2-contacts.md`.
- Where several points are equally near, one world takes another one, and then another one carries.

**The same to the last bit** is what flies (`what_flies_has_the_same_speed_to_the_last_bit`): velocity and spin after each step, with gravity, damping and highest speeds. Only what is slower than 0.17 meters a second is calmed, with a root of 12 bits, and then differs by up to 0.00007 meters a second.

### 300 steps without putting ours back

| | They part by 1 centimeter after | Apart in the end |
|---|---|---|
| A tilted block falls on a floor | never | 7 micrometers |
| Ten blocks on each other | 23 steps | 5.5 centimeters |
| A ball rolls down a slope | never | 1.2 millimeters |
| A block slides until it stops | never | 0.16 millimeters |

The ten blocks fall level, so all corners are equally deep and rounding decides which of them push. They stay on each other in both worlds. The block slides 1.02 meters, which is what friction of 0.5 gives by hand.

### What listeners hear

`told.rs` takes the place of the function that hands out the game's events, and compares each `hknpContactImpulseEvent` with `Engine::pushes`. 282 are told by both, and 8 by one only. Half of the places differ by less than 1.2 micrometers and 90 of 100 by less than 0.2 millimeters; of the impulses, half by less than 0.005 % and 90 of 100 by less than 1 %. All of them are pushes that begin, as `begins` says.

### Errors that were planted

Each was put in alone, and then the tests of the crate and 10 of those beside the game ran.

| Error | Tests of the crate that failed | Tests beside the game that failed |
|---|---|---|
| Friction pulls back twice as hard | 1 | 7 |
| Friction before the points of a contact | 1 | 7 |
| Pushes are never taken back in a later round | 1 | 6 |
| 6 % of what is deep comes out in a step, and not 5 % | 1 | 4 |
| What is suddenly deep comes out like the rest | 1 | 5 |
| Another side counts like the same one | 0 | 5 |
| Bounces at half of its speed, and not a quarter | 0 | 5 |
| Bounces as if it was hit at its center | 0 | 6 |
| Friction holds on after bouncing | 0 | 3 |
| A contact sticks after bouncing | 1 | 6 |
| What slid counts in full | 2 | 8 |
| The limit of friction stays when a contact is taken over | 0 | 3 |
| A contact that is taken over does not see how far both went | 4 | 6 |
| Friction of the first body at the surface of the second | 0 | 6 |
| Both directions of friction know nothing of each other | 0 | 5 |
| Twisting takes as much of the limit as sliding | 0 | 5 |
| No damping | 1 | 8 |
| Only the last round moves | 3 | 10 |
| Impulses forgotten | 2 | 8 |
| Height of the points forgotten | 1 | 2 |
| Bouncing remembers all old points | 1, added for it | 0 |
| What never moves is solved first | 1 | 2 |
| The second body is pushed the same way | 6 | 6 |
| The second body is turned the wrong way | 1 | 6 |
| Gravity only in the first round | 4 | 10 |
| Calmed four times as much | 1 | 5 |
| What friction held is not rounded | 1, added for it | 0 |
| Sliding along the normal stays | 0 | 2 |
| The way slid is not remembered when a contact is taken over | 0 | 3 |
| Points that need no push are not skipped | 0 | 0 |
| Each push begins | 1 | 1 |
| Five rounds | 1 | 7 |

31 of 32 are found. The last one is no error: it only takes away a shortcut, and the result is the same.

### Time

`steps_take_about_as_long`, release, one thread, bodies that fell together on the largest sampled mesh, per step:

| | Finding, ours | Finding, the game | Solving, ours | Solving, the game |
|---|---|---|---|---|
| 50 bodies, 114 contacts | 0.17 ms | 0.11 ms | 0.15 ms | 0.04 ms |
| 500 bodies, 1,260 contacts, 694 of them push | 5.0 ms | 1.6 ms | 2.0 ms | 0.45 ms |

The game prepares contacts while it finds them, and ours prepares them while it solves (about 0.6 ms of the 2.0). The original works on four numbers at once. Ours has plain numbers, and nothing was done for speed but that memory is used again.

## Not tested

- **Several cells and several threads beside the game.** The worlds of the tests have one thread, and then the original has one cell. Which links come in which round has its own test (`cells_are_solved_in_the_same_order`), and so has our order (`contacts_are_solved_link_by_link`). That the original then goes cell by cell was only read.
- **Two capsules.** See below.
- **`longest_push` and `largest_turn`**: no body of the samples has the first one. Both have tests by hand.
- **Steps of another length than 1/60 second** beside the game. `longer_steps_have_more_rounds` has numbers worked out by hand.
- **Friction that holds better than what slides** (`staticFriction`). In all 4,152 sampled materials both are the same. Only the ground of the game has another one (2.5), see `notes/2-ground.md`.

## Decisions, with reasons

- **Plain numbers, in the order of the original**, and no instructions for four at once: the result is the same on each processor.
- **What was prepared stays with the memory of its pair**, in place of streams that are copied from step to step.
- **Exact roots and divisions** where the original has fast ones. Theirs depend on the maker of the processor.
- **One thread.** Links of cells are kept in their rounds, so that more can come without another result.
- **`pushes` has all contacts that pushed**, with `begins`, and not only those that the original tells. It costs little, and sounds of sliding need the others.
- **A step without time changes nothing.** The original would divide by 0.

## Rows for CHANGES.md

| What | The original | Ours |
|---|---|---|
| Bouncing with fewer points (found, not changed) | If a contact has fewer points than in the last step, it looks only at so many of the old ones, and forgets how fast the others came | The same, as it decides what bounces (`Bounce::update`) |
| Kind of friction of a contact that is taken over (found, changed) | It looks for the flag 0x2000 among those of the body, where it means something else, and not among those of its quality | Each contact has one kind of friction. No quality of the game has the flag, so nothing differs |

## For other slices

- **Two capsules** are handled by another part of the original, which looks along both of them and can find several points (`buildSdfJacobians`, 0x141787750). `engine/contact` finds one point for them, as for other round things. So two capsules beside each other roll more easily here. The tests have at most one capsule in a world. **Ragdolls are made of capsules**, so this should come before them. It belongs to contacts.
- Bodies need the flag that says who tells how hard it was hit, for sounds and damage. See "What is not there".

## Ledger

119 rows, with `cargo xtask mark -`. `S::` stands for `f4_physics::engine::solver::`, `E::` for `f4_physics::engine::`, and `tests/` for `crates/f4-oracle/tests/`:

```
ported	S::Engine::solve tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x141894c10
ported	S::contact::Prepared::solve tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x1416b93c0
ported	S::contact::Prepared::new tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x1416bc0b0
ported	S::contact::Memory::prepare tests/solver/steps.rs::compounds_hit_meshes_as_in_the_game	0x1416b88f0 0x1416b6800
ported	S::contact::Prepared::go_on tests/solver/steps.rs::compounds_hit_meshes_as_in_the_game	0x1416b6cf0
ported	S::contact::Prepared::points_now tests/solver/told.rs::the_game_hears_of_each_push_that_begins	0x1416b3160 0x141894970
ported	S::contact::Prepared::bounce tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x1416b2ae0 0x1418949b0 0x1416b3140 0x1418948f0
ported	S::bounce::Bounce::update tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x14177ef00 0x14177f3b0 0x14177eec0
ported	S::friction::Friction::let_go tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x1416b2ba0 0x1418946e0
ported	S::movers::Movers::new tests/solver/steps.rs::what_flies_has_the_same_speed_to_the_last_bit	0x141751350 0x141751480 0x141752d60
ported	S::movers::Movers::go_on tests/solver/steps.rs::what_flies_has_the_same_speed_to_the_last_bit	0x1419996f0 0x1419996e0
ported	S::movers::Movers::finish tests/solver/steps.rs::what_flies_has_the_same_speed_to_the_last_bit	0x14199bb80 0x141999ae0
ported	E::motion::Motion::after tests/solver/steps.rs::what_flies_has_the_same_speed_to_the_last_bit	0x141751730
ported	S::Pace::new tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x1417647c0 0x141764850 0x141764970 0x141764bd0
ported	S::Pace::new untested: it needs a world of the game's own, and the numbers were checked by hand	0x141d72a30
ported	E::body::Drift::steps tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x141764b90
ported	E::change::Engine::follow_step tests/solver/steps.rs::solid_bodies_push_each_other_as_in_the_game	0x141751e70 0x141751830
ported	E::reach::of_motion tests/solver/steps.rs::solid_bodies_hit_meshes_as_in_the_game	0x141750d10 0x141750ea0 0x141751150
ported	E::member::Engine::update_cell tests/bodies/commands.rs::solid_bodies_are_the_same_after_each_command	0x141752740
ported	S::order untested: the worlds of the tests have one cell; cells_are_solved_in_the_same_order compares the order of links	0x1419e0980
ported	S::Engine::solve untested: the original runs it only with several threads	0x1419e1820 0x141a7b0d0 0x141a7b480
ported	S::Engine::remember_contacts tests/solver/told.rs::the_game_hears_of_each_push_that_begins	0x14177e690 0x1416dbd90
ported	E::contact::Engine::find_contacts tests/solver/steps.rs::compounds_hit_meshes_as_in_the_game	0x1418edc40
dropped	no world of the game has this solver: bhkWorld::Init takes the default, which is the other one	0x1417aad20 0x1417aad90 0x1417aade0 0x1417aae20 0x1417aaed0 0x1417ab030 0x1417ab040 0x1417ac6d0 0x1417ac6f0 0x1417ac710 0x1417ac730 0x1417ac900 0x1417acc20 0x1417accd0 0x1417ae730 0x1417b0100 0x14191cdd0 0x14191ce40 0x14191cf80 0x141997cb0 0x141997d10 0x141997d80 0x141998050 0x1419982e0
dropped	it only finds a field in a packed stream, or asks which solver runs	0x1416b2a20 0x1416b2a50 0x1416b2aa0 0x1416b2b50 0x1416b2b80 0x1416b35e0 0x1416b3610 0x141894570 0x141894580 0x141894590 0x1418945c0 0x1418945f0 0x141894610 0x141894630 0x141894650 0x141894870 0x1418948a0 0x1418948d0
dropped	prepared contacts stay with the memory of their pair, so nothing copies or gathers them (engine/solver/contact.rs)	0x1416b6870 0x1416b68e0 0x1416b6920 0x1416b86b0 0x1416b8720 0x1416b8770 0x1416b87b0 0x1416b8da0 0x1416b8fc0 0x1416b9290 0x1416d18a0 0x1416d1710 0x141894b90 0x1418951a0 0x1418f3df0 0x1418f42f0 0x1418f5130 0x1418f5ad0 0x1418f5d90 0x1419e19b0
dropped	nobody calls it	0x1416b8d60
dropped	pushes are plain data in a list (engine/solver.rs)	0x1416d15c0
dropped	it writes text for developers	0x1416dc100 0x1416dc2b0 0x1416dc3c0 0x1416dc3e0 0x1416dc400 0x1419e08a0
dropped	crate std	0x141895aa0 0x1418ee3e0 0x1418ee560 0x1419e1cf0 0x1419e1dd0
```

Left as `todo`, 40 rows that I had looked through for this slice:

- Belts, soft contacts and other masses, with what only they use: `setSurfaceVelocity`, `scaleEffectiveMass`, `scalePenetrations`, `disableContact`, `calcDistances`, `setDistances`.
- The events of a highest impulse (`hknpContactImpulseClippedEventCreator`), and the one that says that a push has ended.
- `addImmediateContactConstraint…` and `buildJacobianCacheless`, for characters.
- `hknpMotionWeldTOICommand`, `calculateToi`, `predictCurrentContactPointDistances` and `calculateProjectedPointVelocities…`, for smooth edges.
- Joints (slice 11): `hknpConstraintSolver::allocateTemps`, and the signal of constraints.
- Rest (slice 12): `hknpAddActiveBodyPairsProcess`, `hknpGarbageCollectInactiveCachesProcess`.
- The step as a whole (slice 13): `hknpSingleThreadedSimulation`, `hknpSimulationContext`, `hknpSimulationThreadContext`, tasks for threads.

## Slices that should follow

11 (joints), through `Hold`, and 12 (rest) can begin, beside each other. Before ragdolls, two capsules as above, which is small. Then 13.
