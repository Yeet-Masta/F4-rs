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

Small changes in files that are not of this task: `engine.rs` (the line of the module), `engine/contact.rs` (`Contacts::piece_of`), `engine/solver.rs` (three of its modules can be seen in the engine), `engine/solver/movers.rs` (`Movers::place_in`, taken out of `place_of`), and in the tests `contacts/both.rs` (`samples_of` is public).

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
