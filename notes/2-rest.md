# 2-rest: what rests, what wakes it, and surfaces with rules of their own (M6.4, slice 12)

No new dependency.

Things come to rest in groups and wake in groups. Surfaces can be belts, soft, debris or heavy, and can have a highest push. What is behind a triangle goes through it.

## What there is

| File | What is in it |
|---|---|
| `engine/sleep.rs` | `Engine::lay_to_rest`: who rests with whom. `rested()` and `roused()`: who came to rest or woke in the last step. `tie`: two that something holds together from now on |
| `engine/sleep/stillness.rs` | `Motion::watch`: whether one motion has stood still for long enough |
| `engine/sleep/groups.rs` | `Groups`: which motions belong together |
| `engine/rules.rs` | `Rules` of a material (`Belt`, `Soft`, `Heft`, `Strongest`), `Engine::set_rules`, `Engine::exceeded` |

**When something rests.** It is looked at every 4 steps. If it is less than 5 centimeters and about 6 degrees from where it was, that is one sight more. After four sights it rests if it was slower than 1.6 centimeters a second or only trembled. Otherwise it is looked at half as often, and so on; after 17 sights it rests in any case, unless it goes on in one direction. What has just been put down rests after 20 steps, a third of a second.

**Who rests together.** All motions that are in a pair of bodies near each other, or that a joint holds, also what only the game moves. So a lift and everything on it rest and wake as one. What never moves connects nothing.

**What wakes a group:** any change of one of its bodies, something awake that comes near one, and what never moves if it comes, goes or changes. All of that was there already (`2-bodies`, `2-contacts`), and is now compared with the game.

**Files have no choice here:** all 9,818 settings of motions in `Fallout4 - Meshes.ba2` and `MeshesExtra.ba2` have the same numbers for rest, and all 7,118 motions may rest. So they are constants. Of 218,882 materials, none has a belt, softness, a category of weight or a highest push.

### What others call

| Who | What |
|---|---|
| Joints (`2-joints`) | `Hold::joined` gives the pairs of bodies that rest together; without it there are none. `Engine::tie` when a joint comes between two bodies that may rest |
| The game's side of physics | `Engine::rested()` and `roused()` after each step, in the order of the original. `FOIslandActivationListener` needs them: it lets go of what telekinesis held, and moves the model into another part of the scene |
| Scripts (`ApplyConveyorBelt`, `ConveyorBeltOn`, ...) | `Engine::set_rules(body, 0, Rules { belt: Some(Belt::Straight { velocity }), .. })`, in meters a second as seen from the body. Off is `Rules::default()` |
| Mods | The other rules. Nothing in the game's files or program uses them |

### Changes in files that are not of this task

- `engine.rs`: fields `roused`, `rested`, `rulebook`, `exceeded`; two modules are public.
- `engine/motion.rs`: `Rest::seen`. `engine/member.rs`: `stop_motion`, and forgetting what is gone.
- `engine/solver.rs`: calls `watch` and `lay_to_rest`; `Hold::joined` with a default; what came to rest still counts for the cells of this step.
- `engine/solver/contact.rs`, `friction.rs`: what rules change about a contact.
- `engine/contact.rs`, `contact/pair.rs`, `contact/touch.rs`: `Found::materials`, and the backs of triangles.
- `tests/solver`: helpers for floors went into `floors.rs`, so that the new tests have them too. Both worlds of `tests/solver` let things rest now, where they were kept awake before. All worlds of the game in `tests/contacts` and `tests/solver` have the rule for backs, as `TESObjectCELL::CreateWorld` gives it to each cell. So about half of their contacts are gone in both worlds.
- `tests/bodies/original.rs`: listeners, materials, `open_backs`, `let_rest`.
- `crates/f4-physics/tests/pushing.rs`: three tests keep their bodies awake, or look before they rest.

## Proof

`crates/f4-oracle/tests/rest`, with bodies from every 29th mesh of `Fallout4 - Meshes.ba2`, and `crates/f4-physics/tests/resting.rs` without the game.

| Test | Result |
|---|---|
| One motion, the game's `checkMotionForDeactivation` beside ours: 3,000 courses of 600 steps | The same count after each step. 1 course parts: the game adds up directions that are right to 12 bits only |
| Piles: 30 worlds of 500 steps, in which one of 9 things is done to a body now and then. After each step ours is put to where the game's is | In 13,090 steps the same bodies rest in the same groups, and the same are told. 7 worlds part, each because a count differs by the rounding above, or because two bodies are at the border of a cell of the grid. The test checks that this is the reason |
| Towers of 1 to 6 blocks, 500 steps, never put to the same place | Both fall asleep after 30, 61, 64, 64 and 130 steps; the one of six after 130 and 138 |
| Belts, soft, heft, highest push, and all together: 24 worlds of 60 steps each, with made-up materials in both | As close as without any rules: half of all velocities differ by less than 0.000003 meters a second, and 90 of 100 by less than 0.00013. With the rules only in the world of the game, 90 of 100 differ by less than 0.13 to 0.45 |
| Pushes that were too hard | 571 told by both, 2 by one only |
| Backs of triangles, in the tests of contacts | 3,640 contacts of solid bodies with meshes in both, 2 in one only; 6,743 without the rule |

### Errors that were planted

33 errors, one after the other, each with the tests of `f4-physics` and with those of `tests/rest` that fit it:

| Found by | How many | Which |
|---|---|---|
| Both | 18 | one sight fewer; turns do not count; a hit does not count; trembling does not count; sights never get rarer; the highest place leads; neighbors rest alone; wanted ones rest whether they may or not; belt the other way; belt the same in each round; belt forgets what slid; soft: the other one counts; heft not in bouncing or the other way round; heft stays after the contact; a push that is cut keeps all; fewer steps of what is left; sum after cutting; backs stop too |
| Only without the game | 4 | what goes on can rest; joints connect nothing; speed stays at rest; soft only when new |
| Only beside the game | 6 | meters end is far from the next; the course is never forgotten; the count stays at rest; belt does not wait for friction; soft pushes at full strength; heft with all digits |
| Nothing at first | 5 | cells of the next step stay; bodies told in reverse; groups in reverse; contacts on belts stay; front and back of the first one |

Each of the last ones has a test in `resting.rs` now, which was seen to fail with it: `what_rests_takes_no_room_where_it_would_have_gone`, `bodies_are_told_in_the_order_in_which_they_were_added`, `a_belt_lets_go_of_what_comes_to_its_end`, `a_falling_triangle_is_stopped_only_at_its_front`. Beside the game they are still not found.

### Found by the comparison

- The flag for "can be moved" is also on what only the game moves. So a lift connects what lies on it, which the code alone did not show.
- The original keeps the numbers of heft and of the highest push with 8 bits, and the part that is left in 255 steps. Without that, 1 of 10 velocities was 15 times as far off.

## Not tested

- **Several cells beside the game.** The worlds of the tests have one cell. Then what rests in one step is told in another order, which the test only counts (4 of 13,090 steps). That the original goes cell by cell was read in `createDeactivatedIslands`.
- **Joints**: `joined` and `tie` have tests without the game only.
- **`Belt::Round`** has a test by hand. The game has the class, but nothing that makes one.
- **Resting on a belt that turns on** beside the game: only in `resting.rs`.

## Decisions, with reasons

- **Rules come in through `Engine::set_rules`** and not in `Material`, as that is a shared type, and no file has any.
- **Who rested and woke are lists**, and no new kinds of `Event`: most steps have none, and what listens is not there yet.
- **No list of rules that can be added to.** The original has one for its modifiers. Ours are called by name, in the order in which the original adds them.
- **Backs of triangles are open in each world**, as in each cell of the game.
- **Numbers of places and turns are whole numbers** in `stillness.rs`. The original packs them into 32 bits each, with the same steps, so that nothing is lost by it.

## Rows for CHANGES.md

| What | The original | Ours |
|---|---|---|
| Something that is far from the middle of a meter (found, not changed) | Only the place within a meter is remembered. Something that goes exactly whole meters between two sights seems to stand still | The same |

## Left as `todo`

- **Smooth edges** (`hknpNeighborWeldingModifier`, `hknpMotionWeldingModifier`, and `hknpTriangleWeldingModifier`, which no quality uses). For ordinary bodies, `2-contacts` has the edges inside of a surface. These are for `Quality::Thrown` and `Quality::Character`, which nothing sets yet. They need `hknpWeldingUtil` and `hkcdWeldingUtil`, which are in no slice, `edgeWeldingMap` from the files, and which corners were nearest.
- **Events of contacts that begin, are worked out or end** (`hknpManifoldEventCreator`), and the one that a push has ended. Characters and arrows ask for them. `contacts().found()` has the first two.
- **Breaking joints** (`hknpConstraintForceExceededEventCreator`): for `2-joints`.
- **`FOIslandActivationListener`**: it is the game's side and needs references, models and cells.
- `hknpBSMoveLimitModifier` and `RagdollFurnitureModifier`: two more rules that each cell has, in no slice. The first lets what is heavier than 95 kg not be pushed by some bodies, and `Pact::lightness` can do that. The second lets a body in furniture touch nothing that moves slowly.

## Slices that should follow

1. 13, the step as a whole, once joints are in.
2. Smooth edges, as above, before something throws a grenade or a character is a body.
3. The two rules that are left, with whoever sets the flags of these bodies.

## Ledger

96 rows, with `cargo xtask mark -`. `E::` stands for `f4_physics::engine::`, `Z::` for `f4_physics::engine::sleep::`, and `tests/` for `crates/f4-oracle/tests/`:

```
ported	Z::Engine::rest_together tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x141755420
ported	Z::Engine::lay_to_rest tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x141758020 0x1417578e0 0x1417579e0 0x141757d90 0x141757e00
ported	Z::Engine::lay_to_rest untested: the original runs it only with several threads	0x141a7c2b0
ported	Z::groups::Groups::join tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x1418e38f0
ported	Z::groups::Groups::first tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x1418e3fd0
ported	Z::groups::Groups::all tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x1418e4110 0x1418e39e0 0x1418e3ae0
ported	Z::stillness::Motion::watch tests/rest/stillness.rs::a_motion_may_rest_after_as_many_steps_as_in_the_game	0x141771c80 0x1417bf270 0x1417bf360
ported	E::motion::Motion::new tests/rest/stillness.rs::a_motion_may_rest_after_as_many_steps_as_in_the_game	0x141771ba0
ported	E::member::Engine::mark tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x141755af0
ported	E::change::Engine::make tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x141755c00
ported	E::member::Engine::remove_system crates/f4-physics/tests/resting.rs::nobody_hears_that_something_woke_which_is_gone	0x141755d80
ported	E::broad::Engine::wake_touched tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x141755e60
ported	E::member::Engine::wake_marked tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x1417560a0
ported	E::member::Engine::lay_down tests/bodies/commands.rs::solid_bodies_are_the_same_after_each_command	0x141756de0
ported	E::islands::Islands::connect crates/f4-physics/tests/resting.rs::two_that_are_tied_while_they_rest_wake_together	0x1417574e0
ported	E::islands::Islands::add tests/rest/piles.rs::piles_rest_and_wake_as_in_the_game	0x141754e40
ported	Z::Engine::tie crates/f4-physics/tests/resting.rs::two_that_are_tied_while_they_rest_wake_together	0x1414c41f0
ported	E::rules::Pact::new tests/rest/surfaces.rs::no_push_is_harder_than_in_the_game	0x14177e490
ported	E::solver::Engine::remember_contacts tests/rest/surfaces.rs::no_push_is_harder_than_in_the_game	0x14177e510
ported	E::rules::lightness tests/rest/surfaces.rs::debris_gives_way_as_in_the_game	0x14177e840
ported	E::rules::Pact::new tests/rest/surfaces.rs::soft_surfaces_give_way_as_in_the_game	0x14177f4b0
ported	E::solver::contact::Memory::prepare tests/rest/surfaces.rs::soft_surfaces_give_way_as_in_the_game	0x14177f5d0
ported	E::solver::contact::Prepared::new tests/rest/surfaces.rs::soft_surfaces_give_way_as_in_the_game	0x14177f810 0x1416b2c40 0x1416b2ce0 0x141894770 0x1418947c0
ported	E::solver::contact::Prepared::go_on tests/rest/surfaces.rs::soft_surfaces_give_way_as_in_the_game	0x14177f6b0 0x1416b34a0 0x1416b3510
ported	E::solver::contact::Prepared::pull tests/rest/surfaces.rs::belts_move_things_as_in_the_game	0x14177f8f0 0x14177f970
ported	E::solver::friction::Friction::pull tests/rest/surfaces.rs::belts_move_things_as_in_the_game	0x1416b2e70 0x141894920
ported	E::rules::Pact::drag tests/rest/surfaces.rs::belts_move_things_as_in_the_game	0x14177fa30
ported	E::rules::Belt::drag tests/rest/surfaces.rs::belts_move_things_as_in_the_game	0x1414b9c70
ported	E::rules::Belt::drag crates/f4-physics/src/engine/rules.rs::belts_move_along_slopes_as_fast_as_on_level_ground	0x141f90cc0
ported	E::contact::pair::Both::tell tests/contacts/triggers.rs::triggers_notice_the_same_bodies	0x14177e900
ported	E::contact::pair::Both::trust_trigger tests/contacts/triggers.rs::triggers_notice_the_same_bodies	0x14177ea10
ported	E::contact::pair::is_behind tests/contacts/steps.rs::solid_bodies_touch_meshes_at_the_same_points	0x141dd71f0
ported	E::contact::pair::Engine::update_group tests/contacts/steps.rs::solid_bodies_touch_meshes_at_the_same_points	0x141dd7600
dropped	no file of the game has a trigger of this kind	0x14177eca0 0x14177ed10
dropped	rules are called by name, in the order in which the original adds them (engine/rules.rs)	0x1416a4bc0 0x1416a4d30 0x1416a4ea0 0x1416a4ec0 0x1416a4ee0 0x1416a4b90 0x1414d4130 0x1414d4150 0x1414d4160 0x1414d4170 0x1414d4180 0x1414d4190 0x14177fbe0 0x141dd75f0 0x14177f8d0
dropped	a belt is plain data (engine/rules.rs)	0x1414b9c20
dropped	nobody ever links two bodies in this way	0x141757ac0 0x141757c20
dropped	pairs that rest stay in a list with all that is remembered of them	0x141754f00 0x141755730 0x141759070 0x141a7c3c0
dropped	one thread finds contacts, in the order that the threads of the original would leave	0x141756030 0x1417578c0 0x141757ea0
dropped	it only sorts islands so that joints find theirs, and these know it from their bodies	0x141757690 0x141759150
dropped	crate std	0x141754ff0 0x1417576c0 0x1417577c0 0x141757d70 0x141757e90 0x141759890 0x141759cd0 0x1416a4cc0 0x1418e3870 0x1418e38a0
dropped	it writes text for developers	0x141739a00 0x141739a20 0x141739a40 0x141739a60 0x141739a80 0x141739aa0 0x141739d60 0x141739e80
```
