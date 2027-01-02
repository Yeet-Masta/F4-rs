# 2-walkers: a body that walks (M6.6, slice 17)

No new dependency. Begun at `claude/2-train14`.

`f4_physics::engine::walker` has both kinds of bodies for those who walk, and what the game adds to Havok's own. Havok's characters now run in tests, which was open before.

## What there is

| File | What is in it |
|---|---|
| `engine/walker.rs` | What both kinds have in common: `Ground`, `Hold` |
| `engine/walker/surfaces.rs` | `glide`: where somebody gets along planes that nothing may go through (`hkSimplexSolver`) |
| `engine/walker/shape.rs` | `ShapeWalker` with its `Gait`: a shape that looks where it can go and is then put there (`hknpCharacterProxy`) |
| `engine/walker/body.rs` | `BodyWalker`: a real body that the solver moves (`hknpCharacterRigidBody`). `Extra`: contacts that were made up for a step. `Engine::add_walker` |
| `engine/walker/footing.rs` | What the game adds. `Footing` for a shape (`bhkCharProxyController::processConstraintsCallback`), `Steps` for a body (`filterContactPoint`, and the first part of `PostCollide`) |
| `engine/walker/steering.rs` | `Approach`: how fast somebody gets to the velocity that they want, on ground that slopes and moves |

`character.rs` is as it was. Nothing calls walkers yet: `Physics::steer` still does nothing, as it needs slice 18.

Small changes in files that are not of this task: `engine.rs` (the line of the module), `engine/contact.rs` (`Contacts::piece_of`), `engine/solver.rs` (three of its modules can be seen in the engine), `engine/solver/movers.rs` (`Movers::place_in`, taken out of `place_of`), and in the tests `contacts/both.rs` (`samples_of` and `MESHES` are public). In `hud_frame/marks.rs`, which came with the train, a needless `&` is gone, as Clippy stops there.

## What slice 18 has to call

**A `ShapeWalker`, for each step:**

1. Make a `Footing` with the `Temper` of the walker and the velocity of the step before. `found.touches_leg` and `sees_steps` have to be carried over from the last one.
2. `walker.ground(engine, Vec3::NEG_Z, &mut footing)`. Then `footing.found` has what carries them, its normal, and whether they are stopped.
3. The state (ground, jump, air, ...) works out a velocity, mostly with `Approach`, and writes it into `walker.velocity`.
4. `walker.go(engine, seconds, &mut footing, &mut notices)` for all walkers, and only then `walker.settle(engine)` for all. The game does it in this order, so that it does not count who comes first. `walker.step` does both at once, as `ApplyMoveImmediately` wants it.
5. Who does not walk in a frame but is in triggers calls `walker.stay`.

`walker.gait.looks` is 1 for those who may look only once (`HasSingleCast`), and 10 for all others.

**A `BodyWalker`, between `Engine::begin_step` and `Engine::solve`:**

1. `walker.look(engine, &mut extra, |engine, footfall| steps.keep(engine, footfall))` with a `Steps`, then `steps.replace(engine, &mut walker, &mut extra)`.
2. `walker.ground(engine, seconds)`, the state, and then the velocity by `Change::Velocity`.
3. `engine.solve(&mut extra)`, with one `Extra` for all walkers. **Joints also are a `Hold`**, so who has both needs one that calls both.

**Through the trait `Others`** slice 18 has to say: how somebody else is who walks (`temper`), whether a steep surface is a step (`IsStep`), and how hard something is pushed (`HandleBumpedObject`).

**From `Encounter`** it gets: people that were bumped into (`HandleBumpedCharacter`), what does not carry them (`bhkNonSupportContactEvent`, and `ProcessHurtfulBody` if the walker can be hurt), and ground that `OnSupportContact` of the orientation wants.

If a shape bumps into somebody who has a body, the original also tells that body with the contact turned round. That is `Steps::bumped`.

## Order, and what one should know

- **The order of touches decides** where two surfaces are met at the same time. Ours are by distance; those of Havok are as its trees find them.
- **Two triangles can be one piece.** Without that, somebody on a flat floor also touches the line between two triangles from the side. `Contacts::piece_of` knows it, from the file or from the corners.
- **Gravity does not pull at a body that walks** if it is added with `Engine::add_walker`, as in the original: the game names no properties for their motion, and then takes those without gravity. `Engine::set_properties` changes it.

## Proof

`crates/f4-oracle/tests/walkers`, with the base game's meshes. "Free" steps are those in which nobody was 2 centimeters or more deep in something. Who starts inside of a wall is stuck there, and which way out is the shortest is a matter of rounding.

| Test | What is compared | Result |
|---|---|---|
| `surfaces_lead_to_the_same_place` | 200,000 random sets of up to 6 surfaces | 199,920 the same, up to 0.00005 apart. The others have two surfaces in the same place |
| `people_walk_over_meshes_in_the_same_way` | Every step from the same state, 60 steps on each of 181 meshes and 86 stairs | See below |
| `walks_go_the_same_way_for_hundreds_of_steps` | 300 steps without putting ours back, on slopes of up to 29 degrees, on ground that is still and on ground that moves and turns | Shapes: 9 of 10 within 2.1 mm, all within 4.6 mm. Bodies: 9 of 10 within 0.8 mm, all within 3.4 cm |
| `things_are_pushed_as_hard` | The velocity of what a shape walks into, at once and later | 457 pushes: half within 0.00005 %, 98 of 100 within 0.13 % |
| `triggers_notice_the_same_walkers` | The triggers that somebody is in | 1,546 steps, 4 differ |
| `bodies_walk_over_meshes_in_the_same_way` | Footfalls, ground and velocity after the solver, and the ground of the game's own footfalls | See below |
| `the_game_treats_what_is_touched_in_the_same_way` | 20,000 random cases: surfaces, support, normal, flags, who is told | All the same |
| `the_game_sorts_contacts_in_the_same_way` | 20,000 random contacts of bodies | All the same |
| `velocities_change_in_the_same_way` | 100,000 random wishes | Up to 0.000005 m/s apart |

Shapes, a step from the same state, free steps only:

| | 90 of 100 places | 98 of 100 places | 98 of 100 velocities | As many touches | The same hold |
|---|---|---|---|---|---|
| Ball on meshes | the same | 0.001 mm | 0.000007 m/s | 9,324 of 9,390 | 9,389 |
| Person on meshes | 0.6 mm | 2.5 mm | 0.026 m/s | 8,872 of 9,037 | 9,014 |
| Ball on stairs | the same | 0.4 mm | 0.0005 m/s | 4,654 of 4,679 | 4,645 |
| Person on stairs | the same | 2.3 mm | 0.033 m/s | 4,426 of 4,506 | 4,483 |

The person is a capsule. Havok puts eight points around its line, so that it is some millimeters thicker than its radius says; `notes/2-shapes.md` has that.

Bodies: of the same footfalls, both say the same about the ground in 14,474 of 14,480 steps. On meshes, 6,033 of 6,314 steps of the ball and 5,450 of 6,098 of the person have as many footfalls in both. In these, 90 of 100 velocities are within 0.000004 m/s, and 98 of 100 within 0.38 m/s. **Why the others differ:** the original smooths edges between triangles for bodies of this quality (`hknpNeighborWeldingModifier`, `hknpMotionWeldingModifier`). `notes/2-contacts.md` has that as open.

A step of a shape on stairs takes 3.2 µs, and 3.7 µs in the original (release, one thread).

Everything was run over all that the tests name; no variable makes them take more.

## Planted errors

35 errors were planted one at a time. The tests of that time found 27. For the other 8, marked with a star, tests were added or made stricter, and now each is found.

| Error | Found by the tests without the game | Found by the tests with it |
|---|---|---|
| A surface may be gone through a little | - | `people_walk_over_meshes_in_the_same_way`, `surfaces_lead_to_the_same_place` |
| Equal surfaces do not change places | - | `surfaces_lead_to_the_same_place` |
| The penalty does not grow | - | `surfaces_lead_to_the_same_place` |
| The room of a turned surface stays | - | `the_game_treats_what_is_touched_in_the_same_way` |
| Friction up an edge does not count its slope | - | `surfaces_lead_to_the_same_place` |
| The whole speed is pushed away | `the_order_of_walkers_does_not_count_if_all_go_first`, `what_is_in_the_way_is_pushed` | `things_are_pushed_as_hard` |
| The kick has the other sign | `what_is_in_the_way_is_pushed` | `things_are_pushed_as_hard` |
| Loose things count with their speed of now | - | `things_are_pushed_as_hard` |
| What was touched is never known again * | `what_is_known_is_told_once` | - |
| Alike touches count twice | - | `things_are_pushed_as_hard`, `people_walk_over_meshes_in_the_same_way` |
| Moving ground does not come nearer * | `ground_that_rises_has_moved_on_after_a_part_of_a_step` | - |
| The gap does not count the angle * | `the_gap_is_kept_before_a_slanted_wall` | - |
| Both triangles of a piece are touched | - | `people_walk_over_meshes_in_the_same_way` |
| Steep is the other way round | `steep_slopes_are_walls` | `people_walk_over_meshes_in_the_same_way` |
| Triggers are left at once | `triggers_are_told_of_who_comes_and_goes` | `triggers_notice_the_same_walkers` |
| The highest point counts | - | `bodies_walk_over_meshes_in_the_same_way` |
| The place is on the surface of the walker * | `a_body_knows_how_far_the_ground_is` | - |
| Walls are as far as their slope | - | `walks_go_the_same_way_for_hundreds_of_steps` |
| Loose ground has no gap * | `a_body_knows_how_far_the_ground_is` | - |
| The gap is not taken off * | `a_body_knows_how_far_the_ground_is` | - |
| Made-up contacts pull | - | `walks_go_the_same_way_for_hundreds_of_steps` |
| Made-up contacts do not see their distance * | `made_up_contacts_leave_the_room_that_there_is` | - |
| What points down a little does not carry | - | `the_game_treats_what_is_touched_in_the_same_way` |
| Less friction on even ground | `friction_holds_who_hardly_wants_to_go` | `the_game_treats_what_is_touched_in_the_same_way` |
| One gives way to equals | - | `the_game_treats_what_is_touched_in_the_same_way` |
| Steeper surfaces carry | - | `the_game_treats_what_is_touched_in_the_same_way` |
| Walls before slopes move | - | `the_game_treats_what_is_touched_in_the_same_way` |
| Walls count as ground that stops | - | `the_game_treats_what_is_touched_in_the_same_way` |
| Even ground can be a step | - | `the_game_sorts_contacts_in_the_same_way` |
| The immovable are gone through | `nobody_pushes_who_cannot_be_moved` | - |
| Steps stay as steep as they are * | `bodies_go_up_steps` | - |
| Forward is backward | `a_wish_follows_the_slope`, `velocity_changes_by_so_much_at_most` | `velocities_change_in_the_same_way` |
| The gain does not count for the limit | - | `velocities_change_in_the_same_way` |
| Somebody meets their own body | `a_shape_takes_its_own_body_along` | - |
| Their body stays behind | `a_shape_takes_its_own_body_along` | - |

## What was not tested

- **`Steps::replace` and `Extra` beside the game.** What is put in place of steps, people and loose things is only checked by walks that can be worked out by hand. The function of the game that does it (`PostCollide`) needs a whole controller in a world of the game.
- **Contacts that were made up and are very deep**, by more than a meter. Nothing limits how fast they push out here.
- **A shape with its own body in a world of the game.** That the body goes along and is not in the way is tested without the game.
- **Two capsules against each other**, which is what two people are, and shapes of several parts beside the game.
- **Several threads**, and real cells with many people.

## Decisions

- **Both kinds are values that somebody else holds**, and the engine does not know them. Slice 18 has the actors, and so it can keep each walker where the rest of an actor is. Nothing has to be subscribed or registered.
- **What the game adds is a trait, `Manners`**, as Havok's character runs with and without it, and the tests need both. `Steps` has no trait, since `look` only asks one question, for which a closure is enough.
- **Events became lists** (`Notice`, `Encounter`). Who calls decides what comes of them, after the step.
- **`go` and `settle` are apart**, as the game lets all walkers go before any of them pushes something.
- **Contacts that are made up are solved before all others.** The original has them between those of two moving bodies and those with the world. The solver of slice 17 has only one place for a `Hold`. How much that changes was not measured.
- **Mistakes of the original were kept**, as they decide how it feels to walk into things. They are in the next table.

## Rows for CHANGES.md

Found and not fixed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| How hard a shape pushes what it walks into | Means to push harder what is deep in it, but takes how far the center of mass is from the origin of the thing. So things with a center far from their origin are kicked | The same | Anybody who walks into clutter: some of it jumps away | `things_are_pushed_as_hard`, `what_is_in_the_way_is_pushed` |
| Loose ground that turns | Takes the turning around its own axes as if it were around those of the world | The same | Hardly anybody: who stands on something that rolls is taken along to a wrong side | `walks_go_the_same_way_for_hundreds_of_steps` |
| People and bumpers as upright walls | Takes `x + y` for how much a surface points to a side, so that nothing stands up that points exactly to the south-east or north-west | The same | Nobody, as far as known | `the_game_treats_what_is_touched_in_the_same_way` |

## Checked against the rules

All of the diff was gone over by the categories own, err, mem, unsafe, api, num, type, pat, name, test, doc, perf, trait, closure, conv, coll, lint and anti.

- Repaired: errors that no test found (`test-`, see above), and no test for a shape with its own body.
- Left aside: `mem-reuse-collections`. A step makes some short lists anew. It takes about as long as in the original, so there is no reason yet to keep them.
- Left aside: `anti-over-abstraction` for the trait `Others`, which so far only tests implement. Slice 18 is the one who knows other people and steps.

## Slices that should follow

1. **How actors move (slice 18).** It has 77 rows left of this slice's files: what creates controllers and puts them into the world, turns and moves them by hand (`SetPositionImpl`, `RotateImpl`, `CheckPenetrationImpl`), the two managers that call them in a frame, and the states. 89 more rows of `bhkCharacterController` are its own. None of them can be done without an actor.
2. **Smooth edges for bodies of `Quality::Character`**, in the contacts. Until then, a body that walks over a mesh is stopped a little at edges between triangles at which the original lets it go.
3. **`Physics::steer` and the frame**, which have to call all walkers in the order from above.

## Ledger

175 rows are closed. Where a test is not named, the reason is beside it.

`cargo xtask mark -` with these lines, in which tabs are between the three parts. `E::` stands for `f4_physics::engine::walker::`, and `W/` for `crates/f4-oracle/tests/walkers/`.

```
ported	E::surfaces::glide W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8c440
ported	E::surfaces::Glider::settle W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8d430
ported	E::surfaces::Glider::sort W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8c880
ported	E::surfaces::Glider::allows W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8c970
ported	E::surfaces::Glider::along W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8c9d0
ported	E::surfaces::Glider::between W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8cd10
ported	E::surfaces::Glider::corner W/surfaces.rs::surfaces_lead_to_the_same_place	0x141a8d150
ported	E::shape::ShapeWalker::new W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a6c310 0x141dc6ce0
ported	E::shape::ShapeWalker::ground W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a6c890 0x141dc7910 0x141dc5ec0
ported	E::shape::ShapeWalker::follow W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a6d0f0
ported	E::shape::ShapeWalker::settle W/scenes.rs::things_are_pushed_as_hard	0x141a6dfc0
ported	E::shape::ShapeWalker::set_shape untested: it forgets what was touched and tells that, which needs no numbers	0x141a6e0d0
ported	E::shape::ShapeWalker::look_ahead W/scenes.rs::triggers_notice_the_same_walkers	0x141a6e2e0
ported	E::shape::ShapeWalker::meet_others W/scenes.rs::things_are_pushed_as_hard	0x141a6e420
ported	E::shape::ShapeWalker::take_body_along untested: a_shape_takes_its_own_body_along checks it without the game	0x141a6eba0 0x141a6ebe0
ported	E::shape::ShapeWalker::tell_triggers W/scenes.rs::triggers_notice_the_same_walkers	0x141a6ec10
ported	E::shape::see W/scenes.rs::triggers_notice_the_same_walkers	0x141a6ee50
ported	E::shape::ShapeWalker::look_around W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a8a490
ported	E::shape::ShapeWalker::update_touches W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a8a750
ported	E::shape::ShapeWalker::drop_gone untested: what_is_gone_is_not_touched checks it without the game	0x141a8ae50
ported	E::shape::ShapeWalker::surfaces W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a8b000 0x141a8b3d0
ported	E::shape::ShapeWalker::surface W/scenes.rs::walks_go_the_same_way_for_hundreds_of_steps	0x141a8b100
ported	E::shape::ShapeWalker::difference W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a8b550
ported	E::shape::ShapeWalker::find W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141a8b890
ported	E::shape::ShapeWalker::leave_triggers untested: triggers_are_told_of_who_comes_and_goes checks it without the game	0x141dc8c90 0x141dc4d50
ported	E::shape::ShapeWalker::predicted untested: moving_ground_takes_them_along checks it without the game	0x141dc5720
ported	E::shape::ShapeWalker::forget untested: it only empties a list	0x141dc6220
ported	E::shape::ShapeWalker::go W/scenes.rs::things_are_pushed_as_hard	0x141dc5ca0 0x141dc7b90
ported	E::shape::ShapeWalker::stay untested: triggers_are_told_of_who_comes_and_goes checks it without the game	0x141dc46c0
ported	E::footing::Footing::arrange W/footing.rs::the_game_treats_what_is_touched_in_the_same_way	0x141dc2eb0
ported	E::footing::Footing::shove untested: it hands over to whoever knows the walker, as the original does	0x141dc4040
ported	E::body::BodyWalker::new W/bodies.rs::bodies_walk_over_meshes_in_the_same_way	0x141a712f0
ported	E::body::Engine::add_walker W/bodies.rs::bodies_walk_over_meshes_in_the_same_way	0x141a71380
ported	E::body::BodyWalker::look W/bodies.rs::bodies_walk_over_meshes_in_the_same_way	0x141a71bb0 0x141a728b0
ported	E::body::BodyWalker::ground W/bodies.rs::bodies_walk_over_meshes_in_the_same_way	0x141a72020 0x141a72c10 0x141a721c0 0x141e1d4a0 0x141dcb650
ported	E::body::BodyWalker::mean_of W/bodies.rs::bodies_walk_over_meshes_in_the_same_way	0x141a728c0 0x141a721d0 0x141e1db20
ported	E::body::Extra::add W/bodies.rs::bodies_walk_over_meshes_in_the_same_way	0x141a725d0 0x141a742d0
ported	E::body::Extra::add untested: bodies_go_up_steps and nobody_pushes_who_cannot_be_moved check it without the game	0x141e1e2b0 0x141e1eae0
ported	E::footing::Steps::keep W/footing.rs::the_game_sorts_contacts_in_the_same_way	0x141dc9c30
ported	E::footing::Steps::bumped untested: it only adds to a list	0x141dca470
ported	E::steering::Approach::velocity W/steering.rs::velocities_change_in_the_same_way	0x141a8a090
ported	f4_physics::engine::change::Engine::make crates/f4-oracle/tests/bodies/commands.rs::solid_bodies_are_the_same_after_each_command	0x141a721f0 0x141a72390 0x141dcb580 0x141dcb5e0 0x141e1e9b0
dropped	it only gives the address of what it gets	0x141a6e260
dropped	hits are plain lists (engine/walker/shape.rs)	0x141a6e270 0x141a6e390 0x141a6e3b0 0x141a6e3d0 0x141a6e3f0 0x141a6f590
dropped	who walks is known by their body through the trait Manners, not by a property of it	0x141a6e200
dropped	what listeners hear is a list of Notice (engine/walker/shape.rs)	0x141a8bde0 0x141a8be80 0x141a8bf70 0x141a8bfe0 0x141a8c050 0x141a8c0c0 0x141a8c130 0x141a8c1a0 0x141a8c1f0
dropped	it does nothing without a listener, and the game's does nothing after the solver	0x141a8bf20 0x141a72890
dropped	the frame asks walkers itself, so they subscribe to nothing	0x141a71f90 0x141a725c0 0x141a724e0 0x141e1e1a0 0x141e1e240 0x141dc6280 0x141dc62a0 0x141dc62e0 0x141dcbff0 0x141dcc010 0x141dcc040
dropped	it does nothing	0x141a721e0
dropped	the world of a walker is an argument (engine/walker.rs)	0x141dc9100 0x141e1d3f0 0x141e1d040
dropped	only colors of debug drawing	0x141dc5600 0x141dcafe0
dropped	lists and sets of the standard library	0x141a737e0 0x141dc7610 0x141dc7690 0x141dc8640 0x141dc8860 0x141dd2bd0 0x141dd2d40 0x141dd3450 0x141dd37b0 0x141dd3a20 0x141dd3cb0 0x141dd5270 0x141dd5ac0 0x142c00700 0x141dd2330
dropped	Rust has no class descriptions	0x141dc7ae0 0x141dcd720
dropped	signals became lists that are returned (engine/walker/shape.rs)	0x141dccf20 0x141dcd9a0 0x141e1f210 0x141e1f410
generated	E::shape::ShapeWalker	0x1416a64a0 0x141721010 0x141a6c670 0x141a71a40 0x141e1cda0 0x141e1ce60 0x141e1d1f0 0x141e1d260 0x141e1e7e0 0x141e1f788 0x141dc98f0
dropped	the body of a walker is added like any other one, and named by ShapeWalker::body (engine/walker/shape.rs)	0x141a6e960
ported	E::shape::Gait::default untested: all but the highest speed are those of the constructor of hknpCharacterProxyCinfo	0x141dc27e0
ported	E::shape::ShapeWalker::meet_others untested: two_people_cannot_walk_through_each_other checks it without the game	0x141dc4060
ported	E::shape::ShapeWalker::set_shape untested: it only hands over	0x141dc54c0
ported	E::shape::ShapeWalker::touches W/shapes.rs::people_walk_over_meshes_in_the_same_way	0x141dc5ef0
dropped	it only reads or writes a field, which is public in Rust (engine/walker/shape.rs, engine/walker/body.rs)	0x141dc2890 0x141dc28a0 0x141dc28b0 0x141dc28c0 0x141dc28e0 0x141dc5610 0x141dc5b30 0x141dc5c50 0x141dc5c80 0x141dc5460 0x141dc54b0 0x141dc5590 0x141dc99b0 0x141dc99d0 0x141dcadd0 0x141dcadf0 0x141dcaf70 0x141dcb440 0x141dcb520 0x141dcd7b0
dropped	a body that walks leaves no gap before what it touches: it always gives 0	0x141dc9980 0x141dc9990 0x141dcaff0
dropped	it always gives 1	0x141dc2900 0x141dc99f0
dropped	what touches somebody without carrying them is in a list of Encounter (engine/walker/footing.rs)	0x141dc6200 0x141dc8070 0x141dcbe20
dropped	what triggers notice is in a list of Notice (engine/walker/shape.rs)	0x141dc4160
dropped	the filter of a walker is a field of its own (engine/walker/shape.rs)	0x141dc2d00 0x141dc91b0
dropped	nothing has to hold bodies for a step: keys of what is gone are no error	0x141dc6320 0x141dcc080 0x141e1d0c0 0x141e1d100 0x141e1d110
dropped	it empties a list that is made anew in each step (engine/walker/footing.rs)	0x141dc9c10
dropped	it only names a task for a tool that measures	0x141dd3ec0 0x141dd3ed0 0x141dd5be0
```
