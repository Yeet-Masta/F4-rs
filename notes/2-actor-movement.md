# 2-actor-movement: how actors move (M6.7, slice 18)

No new dependency. Begun at `claude/2-train14`.

`Physics::steer` and `Physics::step` of `Engine` now move somebody through a cell, with the two walkers of `2-walkers`. What somebody does (stand, jump, fall, climb, fly, swim, hover), how fast that is, steps, pushes, turns and leaning came with it. So did the smooth edges between triangles that `2-contacts` and `2-walkers` had left open.

## What there is

| File | What is in it |
|---|---|
| `character.rs` | `Character`, `Steering`, `CharacterState`, `Stance`, `Skills`, `Temper`, `Leaning`: what the rest of the program gives and gets |
| `character/figure.rs` | `Form::figure` makes the shape of somebody from the box of their race and their size; `Form::figure_of` from a shape that the skeleton has |
| `engine/walker/course.rs` | `Course`: the stances, when one becomes another, and the velocity of each |
| `engine/walker/stairs.rs` | `Stride::can_climb`: whether something steep is a step (`IsStep`) |
| `engine/walker/lean.rs` | `Lean`: two legs lean with the ground, four legs feel for it at their ends |
| `engine/walker/actor.rs` | `Actor`: one of them, with what they want, what moves them, and what they push |
| `engine/walker/frame.rs` | `Crowd`: all of them, and the order of a step |
| `engine/walker/room.rs` | `Engine::is_stuck` (`CheckPenetration`), `Engine::has_room` (`CheckGoodPos`) |
| `engine/contact/smooth.rs` | Smooth edges for `Quality::Character` and `Quality::Thrown` |

Everybody is a **shape** or a **real body** (`character::Kind`). In the original, only the player, the target of VATS and races with a certain flag are shapes, and all others are bodies. `notes/2-walkers.md` says "most" are shapes; that is wrong.

**The order of a step.** All shapes look and go. Then all push what was in their way, and feel who walked into them. Then contacts are found, real bodies look at theirs, and the solver moves them. Last, everybody leans. So it does not count who comes first.

## What `wire` has to call (`crates/f4/src/view*`)

1. Once for a world: `Engine::set_stairs` with the numbers of the surfaces whose `MATT` has the flag for stairs.
2. For each actor: `Form { kind, is_centered, keeps_steps, has_four_legs }.figure(&Extent { center, half_size, scale })` with the `BSBound` of the skeleton (`Extent::PERSON` if it has none), or `figure_of` with its own shape. Then `Physics::add_character(&Character { figure, kind, .. }, pose)`. The pose is that of the **feet**.
3. In each frame: `Physics::steer(key, &Steering { .. })`, before `Physics::step`. `velocity` is in the world, `heading` in radians from north to the east. `stance`, `push` and `jump` count once, and everything else until the next call.
4. After the step: `Physics::character(key)` has the pose of the feet, velocity, stance, what carries them, how far they have fallen, whether they can jump, and how they lean. New events: `Changed`, `Met`, `Bumped`, `Entered` and `Left`.
5. Who becomes larger, or is put elsewhere: `replace_character`. Who is led by an animation through walls: `Steering::is_free`.

`Temper::priority`, `is_immovable` and `ignores_people`, `Skills` and `Leaning` come from the race and the actor. `2-actor-travel` gives the velocity and the heading; it needs nothing else from here.

## Found on the way

- **Solid bodies fell through meshes.** A pair of a solid and a mesh counted down a copy of its piece's slack, and began anew when that was used up. Who fell farther than the first slack never looked again. Fixed in `engine/contact/pair.rs`. This touched all solids, not only people.
- **The body of a shape collided.** In the original, only questions find it (`hknpBody` flag `0x100`, a layer of its own in the broad phase). In ours it pushed bodies a second time. `Engine::make_ghost` is new.
- **Of two walkers who touch, only the first one noticed.** Whoever looked first took the contact away.
- **Shapes go through the back of triangles**, and do not notice solids behind a triangle that they touch. `2-walkers` was compared with a plain collector; the game's controllers bring one that filters (`bhkCharacterPointCollector`). `Gait::is_one_sided`.
- **The quality of people was tested without what `bhkWorld::Init` does to it.** It copies the ninth quality as a whole, so its priority is 90 and not 160, and it asks for smooth edges. `original_walker::with_quality_of_people` does that in tests. The walkers of `2-walkers` now have 49 steps with other footfalls instead of 512 (person), and 8 instead of 75 (ball).
- Of two bodies that are one solid each, the game smooths by their motion only, and not by what is beside them.
- People have a welding tolerance of 0.1 m, everything else 0.05 m.
- None of 540 sampled meshes marks its edges (`edgeWeldingMap` is empty), so the table for that was left out.
- The step that a real body goes up is ground for it in the same step, but nobody can jump off it.
- An animal feels for the ground from where it stood when the step began.
- Somebody's `SurfaceInfo` stays as it was when nothing carries them. So who jumps from moving ground goes on with it.

## Proof

Whole controllers of the game, a `bhkCharProxyController` and a `bhkCharRigidBodyController`, run beside ours in `crates/f4-oracle/tests/actor_movement/`, in the same worlds with the same wishes. "The same" means: the same stance, and both agree on whether something carries them and whether they rise.

| Test | Shapes | Real bodies |
|---|---|---|
| `each_step_is_the_same`: 181 meshes and 86 stairs, 200 steps each, all sizes and animals, each step begun from the same state | 30,303 of 30,415 steps the same; 98 of 100 places within 0.8 mm | 31,092 of 31,139; 98 of 100 within 3 mm |
| `long_walks_are_the_same`: the same walks without being put together again | 19,439 of 19,682; 90 of 100 places within 1.5 mm before the first difference | 17,725 of 18,129; within 0.2 mm |
| The same: who fell off something alone | ours 4, the game's 4 | ours 7, the game's 1 |
| `slopes_are_climbed_in_the_same_way`: 21 floors at 0 to 72 degrees, people | 5,074 of 5,074 | 6,235 of 6,300 |
| The same for animals; 90 of 100 angles | 5,417 of 5,500, within 0.0004 rad | 5,661 of 5,749, within 0.0013 rad |
| `people_push_each_other_in_the_same_way`, all four pairs of kinds | 6,343 to 6,368 of 6,400 | |
| `people_push_things_in_the_same_way` | 1,042 pushes, 90 of 100 speeds within 0.00002 m/s | 825, within 0.0001 m/s |
| `moving_ground_takes_people_along` | 1,440 of 1,440, within 0.04 mm | 1,425 of 1,440 |
| `room_for_people_is_found_in_the_same_way`: `CheckGoodPos`, `CheckPenetration` | 4,342 of 4,344; 4,343 of 4,344 | 4,336 of 4,344; not compared |

Single functions: `stances_change_in_the_same_way` (200,000 made-up states, none differs, at most 0.0000012 apart), `steps_are_found_in_the_same_way` (154,868 of 154,980), `figures_are_the_same`.

The places of real bodies differ a little more after they come down on something: who touches with one corner bounces in another way after a rounding. Shapes differ where two floors are close together, as the original takes whichever its trees find last.

Without the game: 22 tests in `engine/walker/actor/tests.rs` walk over floors, waves, steps and slopes that one can work out by hand.

## Planted errors

20 errors were planted, one at a time, and each is found now. Four were not at first, and a fifth was not in the first version of a test, so tests were added for them.

| Error | Found by |
|---|---|
| The pair keeps a copy of the slack of its piece | `nobody_falls_through_a_mesh_from_any_height` |
| No smooth edges at all | `real_bodies_do_not_catch_on_edges_between_triangles` |
| Other limit for "the same direction" in `follow`; no master; half the room at an edge for people | `walkers`: `bodies_walk_over_meshes_in_the_same_way` |
| The priority of people is 160 | `bodies`: `contacts_get_the_same_care` |
| What is only met on the way is solved in every round | **New:** `what_is_only_met_on_the_way_stops_in_the_last_round` |
| People met in the first look are not told | `people_push_each_other_in_the_same_way`, after it compared who is pushed how hard |
| The body of a shape collides | `nobody_collides_with_the_body_of_a_shape` |
| Shapes do not go through the back of triangles | `shapes_go_through_the_back_of_a_floor`, and three with the game |
| Solids behind a triangle are not hidden | **New:** `a_solid_just_under_a_floor_is_not_touched` |
| A bump without its distance; twice the push; no push at all; the other walker does not see a dropped contact | `people_push_each_other_in_the_same_way` |
| Props and traps are pushed harder | **New:** `some_things_are_pushed_softly_or_not_at_all` |
| No higher steps for who hangs somewhere | **New:** `who_hangs_between_slopes_gets_over_higher_steps` |
| An animal adds the height of a step once | `slopes_are_climbed_in_the_same_way` |
| `has_room` allows twice the depth | `room_for_people_is_found_in_the_same_way` |
| Who falls gets faster by 1.8 and not by 1.85 | `stances_change_in_the_same_way`, and four others with the game |

## What was not tested

- Long walks in real cells. Worlds here have one mesh, or one floor with things on it.
- Climbing, hovering and swimming only as single states (200,000 cases) and by hand, not in whole controllers of the game.
- `Form::figure_of`, for skeletons with a shape of their own.
- What `is_stuck` says of a real body, against the game: it asks a list of all shapes that only a whole game has.
- Smooth edges for grenades, which nothing throws yet.
- Speed, with many actors.

## Decisions

- **One `Actor` for both kinds**, as the original has one `bhkCharacterController` above them. What differs is an enum inside of it.
- **Plain data goes in.** Races, records and water are not known to `f4-physics`. Whoever calls works them out.
- **The nearer of two floors wins** if a shape takes them for one. In the original it is the last one that its tree finds, which is another one in each mesh, and it can let somebody fall through the upper one.
- **Solids behind a triangle** are hidden as in the original, with its rule that the one just before does not count.
- Floats of `Course` are those of the original to the last digits, as both tests of whole walks build on that.

## Rows for CHANGES.md

| What | Original | Ours | Why |
|---|---|---|---|
| Two floors close together | The one that is found last carries a shape | The nearer one | People fell through the upper one |
| A mesh in which something has no number for where it is met | The sort of the hits runs off its list (`hkAlgorithm::quickSortRecursive`, 0x14151eea0) and crashes | They are sorted last | No crash |

Kept as they are, and worth a decision of the owner: the depth of a step uses the sine of a cosine; who is exactly to the south-east or the north-west counts as above (`x + y`); the height of a step counts twice when an animal feels for the ground; who leaves an edge falls with the gravity of two steps in the first one; turns to the left get faster where they should wear off.

## Files that are not of this task

- `engine/contact/pair.rs`, `touch.rs`, `distance.rs`, `engine/quality.rs`, `engine/solver/contact.rs`: the error above and smooth edges.
- `engine/body.rs`, `member.rs`, `change.rs`: `make_ghost`.
- `engine/walker/shape.rs`, `footing.rs`, `body.rs` of `2-walkers`: as above.
- Tests: `contacts/theirs.rs` (`Collided` can be read), `walkers/original_walker.rs` (the quality of people), `bodies/tables.rs` (the priority comes from the ninth quality), `walkers/bodies.rs` (the quality, and stricter limits).

`notes/2-walkers.md` says that `steps.replace` comes before `walker.ground`. That is right, and needed: the original's `GetState` looks at steps too.

## Checked against the rules

The whole diff was read against the categories own, err, num, type, api, name, test, doc, trait, unsafe, perf, pat, coll, lint and anti.

- Repaired: a needless check in `Actor::take` (anti), a tuple as a parameter in the smoothing (api), layers without names in `Stand::can_stand_on` (doc), a path through two parents (name).
- `coll-map-choice`: what is pushed, who walks and how they are lies in a `BTreeMap`, a `BTreeSet` or a `SlotMap`, so no order is random.
- Left aside: `api-builder-pattern` for `Character` and `Steering`. They are plain data with defaults, as the rest of `f4-physics` has it.
- Left aside: `perf-profile-first` for `Crowd::with_body`, which looks through everybody for each one that was met. There are few, and nothing was measured.
- No `unsafe` outside `f4-oracle`, no `unwrap`, `expect` or `panic!` in what ships.

## Slices that should follow

1. **Backs of triangles for bodies** (`hknpBackfaceCollisionModifier`, 4 rows): in the game, no body collides with the back of a triangle. Ours do. Small, and in the contacts.
2. **What hurts, and who is hit**: `ProcessHurtfulBody`, `IsHurtfulBody`, the list of hits; with `2-combat`.
3. **Bumpers, and what sticks**: `AddBumperShape`, `SetBumperEnabled`, `CheckStickyCollisions`, `handleCollisions`. Needs to know what doors and elevators want of it.
4. **Leaning of animals that are far away** (`AddToClosestSupportImpl`, the averages) and looking once in a step (`HasSingleCast`): both save time only, once there is a measure of how near somebody is.
5. `hknpBSMoveLimitModifier`: what somebody pushed can be held back for 3 seconds. Ours remembers these things already (`Pushed`), but nothing limits them.
6. `SetSize`, `SetImmobile` and the rounder shape (`Figure::round_shape`) for who sneaks.

## Ledger

151 rows: 95 ported, 56 dropped. 80 rows of the files of this slice stay `todo`: what the list above names, and small ones that go with it.

`cargo xtask mark -` with these lines, in which tabs are between the three parts:

```
ported	f4_physics::engine::walker::course::Course::climb crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141e14a80
ported	f4_physics::engine::walker::course::Course::hover crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141e14af0
ported	f4_physics::engine::walker::course::Course::fall crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141e14e40
ported	f4_physics::engine::walker::course::Course::jump crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141e155b0
ported	f4_physics::engine::walker::course::Course::walk crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141e15890
ported	f4_physics::engine::walker::course::Course::swim crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141e161a0
ported	f4_physics::engine::walker::course::Course::nudge crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141d9a6c0
ported	f4_physics::engine::walker::course::Course::add_push crates/f4-oracle/tests/actor_movement/course.rs::stances_change_in_the_same_way	0x141d9a750
ported	f4_physics::engine::walker::course::Course::wear_off crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141d9dd50
ported	f4_physics::engine::walker::course::Course::fallen crates/f4-physics/src/engine/walker/actor/tests.rs::who_goes_over_an_edge_falls_and_knows_how_far	0x141d99310
ported	f4_physics::engine::walker::stairs::Stride::can_climb crates/f4-oracle/tests/actor_movement/steps.rs::steps_are_found_in_the_same_way	0x141d9ce30
ported	f4_physics::engine::walker::actor::Actor::begin crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141d99830 0x141dca010
ported	f4_physics::engine::walker::actor::Actor::take_orders crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141d98de0
ported	f4_physics::engine::walker::actor::Actor::take crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141d9a7a0
ported	f4_physics::engine::walker::actor::Actor::turned crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141d9a7e0
ported	f4_physics::engine::walker::actor::Actor::turn_shape crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141d9a9d0 0x141dcbb40 0x141dc61f0
ported	f4_physics::engine::walker::actor::Actor::decide crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141d9a5e0 0x141d9a640
ported	f4_physics::engine::walker::room::Engine::has_room crates/f4-oracle/tests/actor_movement/scenes.rs::room_for_people_is_found_in_the_same_way	0x141d98730
ported	f4_physics::engine::walker::room::Hindrances::layers crates/f4-oracle/tests/actor_movement/scenes.rs::room_for_people_is_found_in_the_same_way	0x141d9b830
ported	f4_physics::engine::walker::room::is_solid crates/f4-oracle/tests/actor_movement/scenes.rs::room_for_people_is_found_in_the_same_way	0x141d9dd30
ported	f4_physics::engine::walker::room::Engine::is_stuck crates/f4-oracle/tests/actor_movement/scenes.rs::room_for_people_is_found_in_the_same_way	0x141dc6040
ported	f4_physics::engine::walker::room::Engine::is_stuck crates/f4-physics/src/engine/walker/actor/tests.rs::only_what_is_in_the_way_hinders	0x141dcba60 0x141dcb6a0
ported	f4_physics::engine::walker::actor::Actor::pushes crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141d9c080
ported	f4_physics::engine::walker::actor::Hands::shove crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_things_in_the_same_way	0x141d9c330 0x141dd5e60
ported	f4_physics::engine::walker::actor::Actor::turns_other crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141e16b70
ported	f4_physics::engine::walker::actor::Actor::put crates/f4-physics/src/engine/walker/actor/tests.rs::somebody_can_be_put_elsewhere_and_become_larger	0x141d985d0 0x141d985e0 0x141d98640 0x141d98680 0x141dc5630 0x141dc5b70 0x141dcb000 0x141dcb480 0x141dcd8e0 0x141dc8770
ported	f4_physics::engine::walker::actor::Actor::state crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141dc56a0 0x141dcb240
ported	f4_physics::character::figure::Form::figure crates/f4-oracle/tests/actor_movement/walks.rs::figures_are_the_same	0x141d96830
ported	f4_physics::character::figure::pencil crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141da3110
ported	f4_physics::character::figure::capsule crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141da4000
ported	f4_physics::engine::walker::actor::Actor::new crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141d9c720 0x141d9c8d0 0x141dc4eb0 0x141dc5130 0x141dca7d0 0x141dca960 0x141e1cf30 0x141e1e8c0
ported	f4_physics::engine::walker::frame::Engine::add_actor crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141d98ca0 0x141dc5500 0x141dcaeb0 0x141dc2d30 0x141dca640
ported	f4_physics::engine::walker::frame::Engine::remove_actor crates/f4-physics/src/engine/walker/actor/tests.rs::somebody_can_be_put_elsewhere_and_become_larger	0x141dc2df0 0x141dca720
ported	f4_physics::engine::walker::actor::Actor::go crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141dc4350
ported	f4_physics::engine::walker::frame::Crowd::tell crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141dc4890 0x141e1e560
ported	f4_physics::engine::walker::actor::Actor::end crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141dc4ae0 0x141dca1a0 0x141d9a940
ported	f4_physics::engine::walker::actor::Actor::walk crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141dca050 0x141dcc1f0
ported	f4_physics::engine::walker::frame::Crowd::go crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141dd2380 0x141dd2750
ported	f4_physics::engine::walker::frame::Engine::step_with_actors crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141dd28e0 0x141dd48f0
ported	f4_physics::engine::walker::frame::Crowd::walk crates/f4-oracle/tests/actor_movement/scenes.rs::people_push_each_other_in_the_same_way	0x141dd4600 0x141dd4810
ported	f4_physics::engine::walker::lean::Lean::with_ground crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141dd5f50
ported	f4_physics::engine::walker::lean::Feeler::of crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141e168d0
ported	f4_physics::engine::walker::lean::Lean::with_ends crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141e16eb0 0x141e17120
ported	f4_physics::engine::walker::lean::Stand::height_under crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141e173f0
ported	f4_physics::engine::walker::lean::Stand::can_stand_on crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141e17d30 0x141e17f30
ported	f4_physics::engine::walker::shape::ShapeWalker::take crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141e1b0e0 0x141e1b0d0
ported	f4_physics::engine::walker::shape::Found::hide crates/f4-physics/src/engine/walker/actor/tests.rs::a_solid_just_under_a_floor_is_not_touched	0x141e1bb90
ported	f4_physics::engine::contact::smooth::smooth crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141780250 0x141781ab0 0x141900c50
ported	f4_physics::engine::contact::smooth::smooth_alone crates/f4-oracle/tests/actor_movement/scenes.rs::slopes_are_climbed_in_the_same_way	0x141780710
ported	f4_physics::engine::contact::smooth::Motion::new crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141780bc0
ported	f4_physics::engine::contact::smooth::Motion::ahead crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141901310 0x1418ff660 0x1418ffd80
ported	f4_physics::engine::contact::touch::Contact::turn_to crates/f4-oracle/tests/actor_movement/walks.rs::each_step_is_the_same	0x141782130 0x1418ffc70
dropped	the enum `Stance` says it	0x141e14a70 0x141e14ae0 0x141e14db0 0x141e14e30 0x141e155a0 0x141e15880 0x141e16190
dropped	memory of an object that is a value here	0x141d966a0 0x141d98360 0x141d97c40 0x141d97bb0 0x141d97b20 0x141d984f0 0x141d985a0 0x141dc2a90 0x141dc9ab0 0x141dc2c50 0x141dca570 0x141dd5d30 0x141dd61c0 0x141e14ac0 0x141e14e00 0x141e15420 0x141e15580 0x141e157b0 0x141e15860 0x141e160c0 0x141e16170 0x141e16510 0x141e1af90 0x141e1bb10 0x141da2060 0x141da1710 0x141da21c0
dropped	only counts references to bodies, which keys make needless	0x141d98f20 0x141d9c6b0 0x141e1bae0
dropped	who walks is in one list, so nobody registers for a step	0x141dd1f70 0x141dd2070 0x141dd2220 0x141dd22b0 0x141dd4190 0x141dd4290 0x141dd4440 0x141dd44d0 0x141dc4d70
dropped	one job of a list for threads; `Crowd` calls all in one loop	0x141dd3ee0 0x141dd5bf0 0x141dd4550
dropped	two states that are fields of an enum: `character::Kind`	0x141d993a0
dropped	a shape that several share is an `Arc`; nobody looks for an equal one	0x141da44e0
dropped	sorts contacts, which the standard library does	0x141901850 0x141901870
dropped	a constant	0x142af7b20 0x142af7b30 0x142b14b70
```
