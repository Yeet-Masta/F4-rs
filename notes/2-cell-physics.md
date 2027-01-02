# 2-cell-physics: the world of a cell (M6.9, slice 15)

No new dependency.

**The game's own `bhkWorld` runs on one thread in tests**, made by `TESObjectCELL::CreateWorld` with everything that belongs to it. Nobody had got it to run before (`notes/2-map-havok.md`, `DECISIONS.md`). Its jobs run as soon as they are handed out. `crates/f4-oracle/tests/cell_physics/stage.rs` does it with eight replaced functions, and other tests can take that file.

## What there is

| File in `crates/f4-world/src/physics` | What is in it |
|---|---|
| `physics.rs` | `CellPhysics`: the world of a room or the one outside, with its `Engine`. `update` does the steps of a frame, `Listener` is who hears of them |
| `pace.rs` | `Pace`: how many steps a frame has and how long they are, for bodies and for cloth |
| `commands.rs` | `Commands`: what is done to bodies later, while many work side by side |
| `center.rs` | When the middle of the world outside follows the player |
| `winds.rs` | `Winds`: the ten winds for cloth |
| `rest.rs` | What has to be done with a thing whose body woke or came to rest |
| `flight.rs` | Who threw a body, and another mass until it rests |
| `things.rs` | Whole things: `enter`, `leave`, `stir`, `is_awake`, `set_solid`, `set_group` |

In `f4-physics`: `engine/carry.rs` has the `Spring` that holds what is carried, and `engine/rules/gentle.rs` lets such a thing not push what is heavier than 95 kilograms.

**How often it steps.** Steps begin at 1/30 second. A frame that is longer than 1/28 second, or more than a step left over, makes them 1.05 times as long, up to 1/30. Any other frame makes them shorter by half a percent, down to 1/60. A frame has at most six; what is left over comes in the next one, and is lost if physics stood still. If time passes more slowly, steps are as much shorter.

**A step, in order:** listeners (`before_step`), springs, contacts, listeners (`between`), the solver, who woke and who rests, listeners (`after_step`). The last one to ask for something does not matter: all listeners hear of one thing before any hears of the next.

**Gravity** is the same in each cell: 9.81 m/s². No record and no setting changes it.

## What `wire` has to call

`Game` has `Engine::physics` as `Option<Box<dyn Physics>>`, which `Stage::Physics` steps with the time of the frame. In place of that:

| When | Call |
|---|---|
| The game begins | `CellPhysics::outside(layers, middle of the loaded cells)`, once for all worlds outside. `Pace::default()`, `Winds::new(&settings)` |
| A room is loaded | `CellPhysics::of_room(layers, middle of everything in it)`, kept with the room. When the player leaves, `is_on = false`; when the cell goes, drop it |
| A thing comes or goes | `enter(&mut bodies, Start::Resting, Leader)` and `leave(&mut bodies)`. Outside, also the joined meshes of a cell. Then `rest::wake` if it came awake, and `rest::rest` if it went while it was awake |
| Time is known (`Stage::Begin`) | `let steps = pace.begin_frame(seconds, speed)`. `seconds` are those of play, which are fewer if `speed` is less than 1 |
| Other cells are loaded outside | `follow(middle)`. What it returns is outside of the world, and belongs to slice 16 (`LoadedAreaBound`) |
| The player carries something | For each of `springs`: `target` is the place before the eyes, and `face(eyes, by_hand)`. To take it: `Spring::new` and `hold`. To let go: `drop_all` |
| `Stage::Physics` | `Commands::run(&mut all, &mut engine)`, then `update(&mut pace, &steps, &mut listeners, &mut events)` for the world of the cell that the player is in, and no other |
| After it | For each of `stirs()`: if `rest::is_told`, `rest::wake` or `rest::rest`, and do the `Task`s in their order. `Task::Calm` is `CellPhysics::calm` |
| Before cloth | `winds.follow(...)` with `Wind::direction` and `Wind::gusts` of the weather outside and `None` in rooms, `pace.cloth(&steps, seconds, speed)` for `f4_scene::cloth::Frame`, `winds.go_on(length)` |
| Drawing | `Bodies::update` wants how long the frame was and how much later than the last step it is: `steps.time` and `pace.left()` |

`f4_gameplay::Engine::physics` would have to become an `Option<CellPhysics>`. Who only asks physics something can go on with `&engine` in it, which has `Physics`.

## What others give

| What | Now | Who |
|---|---|---|
| Who listens | `Listener` | Ragdolls and both kinds of walkers (`bhkIWorldStepListener`). In the original, graphs come first, then characters without a body, then those with one |
| What a thing is | `rest::Thing`, plain data | The running game |
| Parts of the scene | `rest::Branch` and `Task::MoveTo` | `wire` |
| How strongly the player holds something | `Pull`, with the settings `fZKey*` and `fMagicTelekinesis*` | `PlayerCharacter::CreateMouseSpring`, which is still `todo` |

`Telekinesis` in `f4_gameplay::magic::effects` decides how far away something is held. `hold` is what its springs need.

## Found

- **The rule for limp bodies in furniture does nothing.** `RagdollFurnitureModifier` says that such a body touches nothing that is slow. But `CreateWorld` adds the rule about backs of triangles after it, which sets or clears the same bit for everything that can be moved. In a world with both, bodies with the flag move as without it; with the two rules the other way round, they fall through the floor. So ours has no such rule, and its four functions are `dropped`.
- **The rule for what is carried** (`hknpBSMoveLimitModifier`) is for springs only: `CreateMouseSpring` is the one place that sets its flag.
- **Winds in rooms.** A wind begins to blow when it is given to a cloth (`BSClothExtraData::CreateInstance`), and a room only stops all winds once, when the player comes in. So cloth that appears in a room later is blown at by a wind that stands still. Ours do not blow in rooms.
- **A world that stands still keeps its listeners**, and they pile up until it goes on. Here they are handed over in each frame.

## Proof

`crates/f4-oracle/tests/cell_physics`, needs `exe`, `base` and `meshes`. All are C1.

| Test | Result |
|---|---|
| `frames::frames_have_the_same_steps_and_the_same_hear_of_them` | 20,000 random frames, from 0 to 0.5 seconds, with time that is slower, faster or stands still, and worlds that are switched off. Number and length of steps, what is left over, who hears of what in which order, and when: the same to the last bit |
| `frames::cloth_has_the_same_steps_and_winds` | 5,000 frames: steps of cloth, what is left over, and all ten winds, to the last bit |
| `bodies::commands_are_done_later_in_the_same_order` | 400 times up to 20 commands of three threads |
| `bodies::the_same_is_told_of_what_wakes_and_rests` | 12 rooms of 900 frames with three things that fall: 42 wake and 64 come to rest, in the same order for each body. They wake in the same frame |
| `bodies::the_middle_follows_as_in_the_game` | 4,000 ways, 2,715 moves. 34 times rounding chose the next cell of the grid, 6 centimeters away |
| `carried::springs_pull_as_in_the_game` | 2,460 single steps: at most 0.00013 m/s and 0.0057 radians a second apart |
| `carried::carried_things_end_where_they_do_in_the_game` | 40 things carried for 400 frames, 3,693 of which have no step, in whole worlds that are never put back to the same state: at most 0.03 millimeters apart, after up to 33 meters |
| `rules::what_is_carried_leaves_heavy_things_alone_as_in_the_game` | 95 of 100 velocities differ by less than 0.0016 m/s, as without the rule in both (0.0013). With it only in the game: 0.019 |
| `rules::limp_bodies_in_furniture_touch_everything_as_in_the_game` | See "Found" |
| `picks::rays_hit_the_same_body_as_in_the_game` | PICKS |
| `things::the_same_is_done_with_things_that_wake_and_rest` | 20,000 made-up things: the same calls in the same order. Everything that the listener calls is replaced and writes down what it was asked for |

Without the game: 17 tests in `f4_world::physics`.

### Planted errors

MUTANTS

## Not tested

- **Threads.** The original does contacts and the solver with several.
- **A group of things at rest that lies in several cells of the solver**: the order in which they are told, as `notes/2-rest.md` says.
- `rest::is_told`, and what is asked when a body comes or goes: read, not run. They find a thing by way of a whole scene.
- Another size for a body by way of `Commands`.
- `things.rs` beside the game: only without it. `Bodies`, which does the work, is compared in `scene_bodies`.
- The running game.

## Decisions, with reasons

- **Bodies are in the world as soon as they are added.** The original adds them with the next step, and remembers until then who wanted them to wake. Nobody sees it but a question in the same frame, which finds them here.
- **`Commands` is only for who works beside others.** Who has `&mut Engine` changes bodies at once. The original has the same function for both, and a mark on the thread.
- **Listeners are an argument**, and no list of the world: the original empties its list after each frame.
- **`rest` returns what has to be done**, and does nothing itself. Everything in it belongs to somebody else: saves, the scene, processes.
- **Springs belong to `CellPhysics`**, and not to `Engine`: they are the game's, and Havok only calls them.

## Changes in files that are not of this task

- `f4-physics`: `engine.rs` has `end_step`, `center` and `group_for`; `engine/change.rs` has `velocity_to`, and three functions can be used inside of the crate; `engine/motion.rs` has a part of `set_velocity_at` as a function, `impulse_for`; `engine/rules.rs` asks for `gentleness`; `world.rs` has `group_for`.
- `crates/f4-oracle/tests/contacts/both.rs`: a field is public.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A question right after something was added | Does not find it until the next step | Finds it | Nobody, as far as known | None |
| Many rays in one frame | Once they took long enough together (`fMaxPickTime`), those that may fail are refused | All are cast | Nobody: on a slow computer, somebody saw less | None |
| Cloth that appears in a room | Is blown at by a wind that stands still, if it was the first to get that wind since the player came in | Hangs still | Clothes of people who come in later | `cloth_has_the_same_steps_and_winds` begins with all winds given out |
| Limp bodies in furniture (found, not changed) | Should go through what is slow, by the code, and do not | The same | Nobody | `limp_bodies_in_furniture_touch_everything_as_in_the_game` |

For `DECISIONS.md`: its line "The game's own `bhkWorld`" among what does not work can go. It works, see above.

## Left as `todo`

| Rows | What | Belongs to |
|---|---|---|
| 0x141d6e910, 0x141d7dbf0, 0x141d7dc00 | Who listens for traps | Slice 16 |
| 0x141d72770, 0x141dcdef0, 0x141dcdf90, 0x141dce230, 0x141dce2b0 | Ragdolls, and limits that get tighter little by little | Ragdolls |
| 0x141d70fb0 | Hiding and showing a whole thing. `BodyWorld` can hide, and only `Engine` can show | Whoever switches references on and off |
| 0x141d71050, 0x141d71e20 | A mark on objects of a limb that is off | `2-dismember` |
| 0x141d71ff0 | `SaveSnapshot`, which the owner wants for the console | Its own brief |
| 0x1414d4e00 to 0x1414d5960 | Havok's list of actions, of which `CellPhysics::update` does what springs need | Slice 13 |
| 0x140eaea50, 0x140eaf6b0, 0x140eaff80, 0x140eadcd0 | How the player takes, carries, lets go of and throws something | The player |

## Slices that should follow

1. **The player's hands**: the four functions above, with `Spring` and `Flight`. They need the eyes of the camera and `World::ray`.
2. **16, traps, belts and areas**: what `follow` returns, and who listens.
3. `wire`: the table above.

## Ledger

LEDGER
