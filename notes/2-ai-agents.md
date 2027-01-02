# 2-ai-agents: helpers of movement (AI8, slice 8 of 2-ai-map)

No new outside dependency: `f4-ai` now uses `f4-navigation`, for its types of steps, paths and meshes. **The branch contains `2-walk-speeds`**, which was not in `main` when this began.

## What is there

`f4_navigation` finds paths and walks along them. This is what comes beside that. Everything is in `crates/f4-ai/src/movement/`.

| File | What |
|---|---|
| `avoid/places.rs` | `AvoidedPlaces`: where nobody got through, by mesh. Places that are close to each other become one, and a cell that goes away takes its places with it |
| `avoid/neighbors.rs` | `Neighbor`, `Crowd`: the others who walk around, who of two goes around the other, and the wider room around two who talk. `avoids_player` keeps people from walking around a player whom they have not noticed |
| `avoid/bumps.rs` | Who is told that somebody ran into them |
| `agents/forced.rs` | `Forced`: steps that somebody else decides, seen from the body, also step by step over some seconds ("turning by hand") |
| `agents/ordered.rs` | `Ordered`: where to go and look in the world without a path. Who cannot go sideways looks elsewhere only if it is nearly behind them |
| `agents/sprint.rs` | `Sprint`: when people begin to sprint and stop |
| `agents/stairs.rs` | `keep_going`: nobody creeps on stairs |
| `agents/attached.rs` | People who go where a part of something else goes |
| `agents/warp.rs`, `warp/along.rs`, `warp/ground.rs` | `Warp`: who fails three times in one place looks for two more paths, and is put on one of them when nobody looks, or after 4 seconds |
| `agents/saved.rs` | `Output`, `Input`: the part of a save with all of this, in real bytes. `Spot`: a place with its cell and mesh. `Shared`: paths and requests, which a save has once however many parts hold them |

`Output` and `Input` are archives of `f4_navigation::walk::saved`, so everything that `2-walk-speeds` saves can be written and read with them too.

**How warping goes.** `Warp::fail` counts paths that failed. It gives two `Searches`: one from the goal back to the person, and one ahead for somebody very thin who avoids nobody. The caller finds both with `PathBuilder`, beside the frame, and hands them to `Warp::next`. That gives an `Arrival` when they are to be moved.

**What others have to give:**

| Trait or value | Asks | Who can answer |
|---|---|---|
| `warp::Floor` | What is under a place | `warp::Ground` does, with the map and the meshes that are loaded |
| `project` of `Warp::next` | The box around a ball on the screen | The camera of `f4-scene` |
| `sprint::SprintPath` | How fast the path lets somebody sprint, and the closest place on it | Who follows a path (slice N1 after `2-path-builder`) |
| `Runner`, `Traveler`, `Person`, `Frame`, `Failure` | Plain values: sizes, how somebody moves, whom they talk to, whether they are seen | Who runs the controller (slice 9), `2-ai-values`, slice 11 |
| `Change` of sprinting, `Bump`, `Arrival` | Are given back. The caller plays the action, tells the person, or moves them | Slices 9 and 16 |

For who puts plans together: in the original, a plan of `Ordered` weighs 1 for the motion and 0.5 for the facing.

## Proof (C1)

`crates/f4-oracle/tests/movement_agents/`, run as `--test movement_agents`: 15 tests, 5 s in debug on 4 threads. Profile `exe` only. No save of the owner was read: the bytes are those that the game's own functions write in the test. It is a folder beside the file of the brief, as it has four parts.

The game's own agents, managers and streams run, made by their own constructors. Stand-ins are the body, the meshes, the camera, which paths are found, and what an actor is asked.

| Test | Compared |
|---|---|
| `people_warp_in_the_same_way` | 400 people over 200 frames each: failures, new paths, talks, loading. In each frame what the game would save, byte by byte, the requests for paths with all that they say, and where somebody is put. `F4_ALL_WARPS=1` takes 20,000, which is 4 million frames, in 12 s in release. All of it was the same |
| `forced_steps_are_the_same` | 300 people over 200 frames each, with changes at random |
| `places_to_avoid_are_the_same` | 60 histories of 300 changes, on five meshes |
| `neighbors_are_the_same`, `people_sprint_…`, `ordered_plans_…` | 20,000 cases each, a quarter with other settings |
| `the_closest_neighbors_…`, `people_climb_stairs_…`, `people_follow_parts_…`, `people_are_told_of_bumps_…`, `the_same_people_go_around_the_player` | 1,000 to 5,000 cases each |
| `places_are_saved_…`, `numbers_of_all_sizes_…`, `sprinting_is_saved_…`, `what_is_shared_…` | The same bytes, and the same read back out of them, also of old versions and with meshes, cells and worlds that are gone |

Everything is the same **bit for bit**, but for the direction in which a neighbor moves: it comes from `direction_from_body` of `2-walk-speeds`, where the last bit of sines differs.

19 tests in `f4-ai` need no game.

**86 planted errors**, one at a time. 79 were found at once, three of them only by the tests without the game. Seven were missed:

- Four are found now, as the tests were sharpened: changes that end exactly with a frame, looking back at exactly the angle from which somebody goes backward, who can only run backward, and the height of one corner of a triangle. The first showed that the made-up numbers had too few bits, so that no sum was ever rounded.
- Three are still missed, all in `warp/along.rs`: how soon the search for a place on a curve gives up near its ends. They are written as in the C++, and the difference is less than a hundredth of a unit in rare places. `2-path-builder` has the same gap.

The long run found none in the code, and one in the test: who of two neighbors comes first who are exactly as far away.

## Where the C++ is not what the machine code does, or misleads

- While somebody waits to warp, the ball that must not be on the screen has the **radius** of the person, both as its size and as its height above the ground. The C++ calls that function `GetHeight`.
- The search back begins at the end of the failed path if that has more than one *stop*. The C++ reads as if it were points.
- A new request for a path is tried 3 times, where `Request::new` of `f4_navigation` says 5.
- The last parts of `MovementHandlerAgentSprintActionTrigger_Init` look like reading a save. It reads what describes the controller: whether this helper does anything at all.
- A new `BSPathingLocation` is at the largest number on all axes, and not at 0. Saves of people who never failed have that.

## Decisions

- **Helpers are values with functions**, as in `2-walk-speeds`. There is no list in which they find each other by name.
- **Searches have a number.** The original throws the queue for results away when somebody starts anew. Here results with an old number do not count.
- **Places are by form of the mesh**, not by key, so that they outlive a mesh that is loaded again. They are not saved, as in the original.
- **Numbers of shared things count from 1** in a save. The original writes the lowest 32 bits of an address. Both only have to be the same for the same thing, and the game reads ours.
- `warp/along.rs` looks for a place on a path from any place and in both directions. `f4_navigation::spline::point_at_distance` is the same search from the start only, and private. `height_at` and `place_around` are also there and private. They should become one each when somebody works on `f4-navigation`; that crate is not this task's.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A place in a save whose world is gone with its plugin | Takes the square of the world for the number of a cell inside, which may be a real one | The place is nowhere | Saves from which a mod with a world was taken out | `places_are_saved_in_the_same_way` shows both |
| A kind of path or request in a save that nobody knows | Calls a function of nothing, and crashes | An error | Broken saves | None with the game |

Found and kept, as movement is *feel*:

- People warp in plain sight if the place is in the **lower half of the screen**: the original compares the height where it means the depth (`is_on_screen`).
- People who cannot run, as they carry too much, can still *begin* to sprint. They stop in the next frame. `is_crippled` also stops only those who sprint already.
- `Forced::take_over` takes the speed of a turn for a part of the fastest turn.

## Not tested

- Anything in the running game, and how it looks.
- **Real paths and meshes for warping**: the test makes up both. `Ground` only has a test with one triangle; what it calls was compared by `1-paths` and `2-path-builder`.
- The game's functions that read shared requests and paths, as they make objects of kinds that the test does not have. What the game writes is read back here to the same things.
- The content of requests and paths in saves (`BSPathingRequest::Write` and the like, in `bspathfinding`): not part of this slice. `Shared` takes functions for it.
- Who comes first of two neighbors who are exactly as far away. The original's sort can swap them.
- The function that collects all neighbors in a frame (`MovementAvoidanceManager::Update`) was read, and not run.

## Not done, and slices that should follow

1. **The controller** (slice 9, `movement-control`): which helpers somebody has, in which order they run, and the numbers that their kinds have in saves.
2. **Walking along a path**: answers `SprintPath`, adds to `AvoidedPlaces` who gives up, and uses `Crowd::closest` and `Priority`.
3. **Requests and paths in saves**, on top of `Shared` and `Spot`.
4. `BSPathingLocation::Read` and `Write` are ported as `Spot` and compared here, but their rows (0x14248b130, 0x14248b260, 0x140776230, 0x140776280) belong to `bspathfinding` and `shared-pathfinding`, and stay `todo`.

## Ledger

All 191 open rows of the slice: 96 ported (12 of them say `untested:` with the reason), 63 dropped, 25 generated, 7 `std`. The map counted 198; these were still open when this began.

The marks, where `m::` is `f4_ai::movement::` and `T/` is `crates/f4-oracle/tests/movement_agents/`:

```text
ported | m::avoid::places::AvoidedPlaces::add T/avoid.rs::places_to_avoid_are_the_same | 0x140f4d4a0
ported | m::avoid::places::AvoidedPlaces::remove T/avoid.rs::places_to_avoid_are_the_same | 0x140f4d800
ported | m::avoid::places::AvoidedPlaces::forget T/avoid.rs::places_to_avoid_are_the_same | 0x140f4d3e0
ported | m::avoid::places::AvoidedPlaces::on_mesh T/avoid.rs::places_to_avoid_are_the_same | 0x140f4d990
ported | m::avoid::places::AvoidedPlaces::contain T/avoid.rs::places_to_avoid_are_the_same | 0x140f4da60
ported | m::avoid::places::find T/avoid.rs::places_to_avoid_are_the_same | 0x140f4e4b0
ported | m::avoid::neighbors::Crowd::closest T/avoid.rs::the_closest_neighbors_are_the_same | 0x140f24f60
ported | m::avoid::neighbors::Priority::of T/avoid.rs::neighbors_are_the_same | 0x140f253a0 0x140f25460 0x140f255b0
ported | m::avoid::neighbors::avoids_player T/avoid.rs::the_same_people_go_around_the_player | 0x140f254f0
ported | m::avoid::neighbors::Neighbor::new T/avoid.rs::neighbors_are_the_same | 0x140f26960
ported | m::avoid::neighbors::Crowd untested: calls Neighbor::new for everybody who is near and then for the player, and keeps the list | 0x140f24e20
ported | m::avoid::bumps::bump T/avoid.rs::people_are_told_of_bumps_in_the_same_way | 0x140f24590
ported | m::avoid::bumps::Bump T/avoid.rs::people_are_told_of_bumps_in_the_same_way | 0x140f3b160
ported | m::agents::forced::Forced::take_over T/steps.rs::forced_steps_are_the_same | 0x140f37d30
ported | m::agents::forced::Forced::next T/steps.rs::forced_steps_are_the_same | 0x140f37e60
ported | m::agents::forced::Forced::set_direction T/steps.rs::forced_steps_are_the_same | 0x140f38170 0x140f382b0
ported | m::agents::forced::Forced::set_pace T/steps.rs::forced_steps_are_the_same | 0x140f381e0 0x140f384c0
ported | m::agents::forced::Forced::set_turn T/steps.rs::forced_steps_are_the_same | 0x140f38240 0x140f38550
ported | m::agents::forced::Forced::clear T/steps.rs::forced_steps_are_the_same | 0x140f385d0
ported | m::agents::forced::Ramp::next T/steps.rs::forced_steps_are_the_same | 0x140f386d0
ported | m::agents::ordered::Ordered T/steps.rs::ordered_plans_are_the_same | 0x140f3bd50 0x140f3bfe0 0x140f3c180 0x140f3c1e0 0x140f3c230 0x140f3c2c0
ported | m::agents::ordered::Ordered::facing T/steps.rs::ordered_plans_are_the_same | 0x140f3c3a0
ported | m::agents::stairs::keep_going T/steps.rs::people_climb_stairs_in_the_same_way | 0x140f3aa40
ported | m::agents::sprint::Sprint::next T/steps.rs::people_sprint_in_the_same_way | 0x140f398f0 0x140f39ec0
ported | m::agents::sprint::Sprint T/steps.rs::people_sprint_in_the_same_way | 0x140f39db0 0x140f39dc0 0x140f39df0
ported | m::agents::sprint::Sprint::is_possible T/steps.rs::people_sprint_in_the_same_way | 0x140f3a740
ported | m::agents::sprint::Sprint::visit T/saves.rs::sprinting_is_saved_in_the_same_way | 0x140f39e00 0x140f39e50
ported | m::agents::attached::follow T/steps.rs::people_follow_parts_in_the_same_way | 0x140f3f1a0
ported | m::agents::warp::Warp T/warp.rs::people_warp_in_the_same_way | 0x140f3cb00
ported | m::agents::warp::Warp::next T/warp.rs::people_warp_in_the_same_way | 0x140f3cf00
ported | m::agents::warp::Warp::fail T/warp.rs::people_warp_in_the_same_way | 0x140f3d7e0
ported | m::agents::warp::Warp::begin_path T/warp.rs::people_warp_in_the_same_way | 0x140f3da50
ported | m::agents::warp::Warp::end_path T/warp.rs::people_warp_in_the_same_way | 0x140f3dae0
ported | m::agents::warp::Warp::forget_failures T/warp.rs::people_warp_in_the_same_way | 0x140f3db70
ported | m::agents::warp::Warp::visit T/warp.rs::people_warp_in_the_same_way | 0x140f3db90
ported | m::agents::warp::Warp::load T/warp.rs::people_warp_in_the_same_way | 0x140f3dc20
ported | m::agents::warp::Warp::reset T/warp.rs::people_warp_in_the_same_way | 0x140f3dd00
ported | m::agents::warp::search_back T/warp.rs::people_warp_in_the_same_way | 0x140f3de60
ported | m::agents::warp::search_ahead T/warp.rs::people_warp_in_the_same_way | 0x140f3e300
ported | m::agents::warp::Warp::set_urgent T/warp.rs::people_warp_in_the_same_way | 0x140f3ecc0
ported | m::agents::warp::place_on_path T/warp.rs::people_warp_in_the_same_way | 0x140f3ed40
ported | m::agents::saved::Output::flag T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fed0
ported | m::agents::saved::Output::byte T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3ff20 0x140f3ff70
ported | m::agents::saved::Output::short T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3ffc0 0x140f40020
ported | m::agents::saved::Output::whole T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f40080 0x140f400d0
ported | m::agents::saved::Output::wide T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f40120 0x140f40180
ported | m::agents::saved::Output::number T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f401e0
ported | m::agents::saved::Output::form T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f40240
ported | m::agents::saved::Output::text T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f40260
ported | m::agents::saved::Input::flag T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fb10
ported | m::agents::saved::Input::byte T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fb40 0x140f3fb70
ported | m::agents::saved::Input::short T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fba0 0x140f3fbd0
ported | m::agents::saved::Input::whole T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fc00 0x140f3fc30
ported | m::agents::saved::Input::wide T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fc60 0x140f3fc90
ported | m::agents::saved::Input::number T/saves.rs::numbers_of_all_sizes_are_saved_in_the_same_way | 0x140f3fcc0
ported | m::agents::saved::Input::form T/saves.rs::places_are_saved_in_the_same_way | 0x140f3fcf0 0x140f3fd10
ported | m::agents::saved::Input::text untested: only asks BGSLoadGameBuffer for a text; f4_save::Reader::text does that | 0x140f3fd40
ported | m::agents::saved::Input::version T/saves.rs::sprinting_is_saved_in_the_same_way | 0x140f3faf0
ported | m::agents::saved::Shared::write T/saves.rs::what_is_shared_is_saved_in_the_same_way | 0x140f40290 0x140f41d60 0x140f41e20
ported | m::agents::saved::Shared::write_number T/saves.rs::what_is_shared_is_saved_in_the_same_way | 0x140f40300 0x140f42080
ported | m::agents::saved::Shared::write untested: the same template as for requests, whose function was compared | 0x140f402c0 0x140f41dc0 0x140f41f00
ported | m::agents::saved::Shared::read untested: read in the C++; what the game writes is read back to the same things in what_is_shared_is_saved_in_the_same_way | 0x140f3fd60 0x140f3fd90 0x140f41610 0x140f41740 0x140f41850
ported | m::agents::saved::Shared::read_number untested: read in the C++; what the game writes is read back to the same things in what_is_shared_is_saved_in_the_same_way | 0x140f3fdd0 0x140f41a10
crate | std | 0x140f4dfb0 0x140f4fd20 0x140f25a20 0x140f27240 0x140f40550 0x140f41b40 0x140f41c80
generated |  | 0x140f4d2e0 0x140f4f130 0x140f24d10 0x140f24da0 0x140f26dc0 0x140f244f0 0x140f24b00 0x140f24b60 0x140f37bd0 0x140f3be10 0x140f3cc70 0x140f3ef40 0x140f3f960 0x140f3fa20 0x140f3fe10 0x140f413a0
generated |  | 0x142aaeae0 0x142aaefe0 0x142aaf700 0x142aaed20 0x142aaf3f0 0x142aafee0 0x142aaf970 0x142aaf660 0x140f3b520
dropped | only names the kind of helper or message; each is a type of its own here | 0x140f37d80 0x140f37de0 0x140f37e40 0x140f396b0 0x140f39710 0x140f39770 0x140f3bf00 0x140f3bf60 0x140f3bfc0 0x140f3ce20 0x140f3ce80 0x140f3cee0 0x140f3f0c0 0x140f3f120 0x140f3f180 0x140f38d60 0x140f38dc0 0x140f38e20 0x140f3a8f0 0x140f3a950 0x140f3a9b0 0x140f3b1a0 0x140f3b1f0 0x140f3b9b0 0x140f3fa60 0x140f3faa0 0x140f3fe50 0x140f3fe90
dropped | a helper gets what it needs as arguments; there is no list in which parts are found by name | 0x140f37d00 0x140f37d10 0x140f39790 0x140f39800 0x140f3be90 0x140f3bec0 0x140f3cd40 0x140f3cd70 0x140f3f050 0x140f3f080 0x140f3a9d0 0x140f3a9e0
dropped | does nothing | 0x140f38090 0x140f39da0 0x140f3c0e0 0x140f3d7d0 0x140f38ee0 0x140f38ef0 0x140f3ab30 0x140f3f360 0x140f3f370 0x140f3b240 0x140f3b250 0x140f3b260 0x140f3fae0
dropped | looks up who is moved, which is an argument here | 0x140f398a0 0x140f3a9f0 0x140f3efd0 0x140f3cdb0 0x140f3ce00
dropped | keeps the part that is followed, which is an argument here | 0x140f3f2f0
dropped | gives back a field that is public here | 0x140f3c360
dropped | says to the player's controls that they move this person; who runs the controls knows whom they move | 0x140f38e40 0x140f38ea0
dropped | reads the field is_off out of what describes a controller; who makes a Sprint sets it | 0x140f39870
```
