# 2-actor-travel: an actor goes there (AI12)

Slice 12 of `notes/2-ai-map.md`. It contains `claude/2-train14`, `claude/2-walker-parts` and `claude/2-body-speeds`, which have to be merged first. No new dependency, and no shared type is changed.

Nobody calls it yet: the running game has no actors that walk.

## What is there

In `crates/f4-ai/src/movement/travel/`:

| File | What |
|---|---|
| `goer.rs` | `Goer::errand`: the request for a path, out of race, size, speed, keys, company and `Goal`. `errand_at` (at a script's pace), `halt`, `renew` and `anew` (the same way again), `Stopping`, `has_to_brake`, `leaves_by_exit` |
| `flight.rs` | `Journey`: a request with what follows in the air. `Flying`: taking off, hovering, landing, acting, and what each change of flight brings with it, as a list of `Deed` in order |
| `crash.rs` | `fall`: the request and the straight way down |
| `news.rs` | What follows from a new path, a collision, legs that change their direction, and a way to furniture that is too long for the player |
| `doors.rs` | `AtDoor::go_through`, `fades_before` |
| `leap.rs` | `Leap::apply`: one person is put elsewhere. `warp`: who comes along if a path goes on where nobody can walk |
| `safe_place.rs` | `Lost::rescue`: a place to stand, out of the path, the package's area and the room between others |
| `spot.rs` | `KnownSpot`: on which triangle somebody stands. `is_over_water`, `is_too_narrow` |
| `on_mesh.rs` | Steps on a mesh without physics, far away, and the tilt of slopes |
| `facing.rs`, `jail.rs` | Who looks at whom well enough for a scene. Followers of a player who goes to jail |

The way itself (waits, follows, fails, is done) is `f4_navigation::controller::trip::Trip` and `f4_ai::movement::controller::Controller`. Lifts are doors on a path for an actor; nothing in this slice knows them.

## What others have to give

| What | For | Who |
|---|---|---|
| Answers about meshes: closest place, any place nearby, room between others, the triangle of somebody | Traits `Finder` and `Ground` | `f4_navigation` has the searches. Who joins both is not written yet |
| `Nature`, `Quickness`, width, height, pace | `Goer`, `Lost` | `2-body-speeds` |
| `Goer::exits` | More than one start, out of furniture | `0x140f21f20`, still `todo` |
| `Advice` and `Lost::is_posted` | Where a package begins | `f4_ai::packages` |
| Opening a door, and its animation | Trait `Opener` | `f4_ai::packages::tree::use_object` has the steps for packages |
| Cells, locations, model, fight, package of somebody who is put elsewhere | Trait `Leaper` | The world, with `f4_ai::packages` and `f4_ai::combat` |
| `Arrival::Followers` | Where followers stand around somebody | `0x140d852d0`, `todo` in another slice |
| Bodies, sky, animations | Who does what a list of `Deed` says | Slice 18 of `2-map-havok`, and animations |

**Who rides** does not go: orders are for the mount, and `Goer` is the mount. Whoever gives the order has to look (`0x140dadfb0`).

## Proof (C1)

`crates/f4-oracle/tests/actor_travel/`, 26 tests, 9 s in debug and 3 s in release. Profiles `exe` and `plugins`. The game's own functions of an actor run on made-up actors; what they ask about the world is answered by stand-ins, and by the same values for us.

| Test | Compared |
|---|---|
| `requests::people_of_all_races_ask_for_the_same_ways` | Every race of the owner's plugins, 40 times: all fields of the request, its avoided places, who makes way, keys |
| `requests::*` | 10,000 to 20,000 each: all kinds of goals, halts, taking off, a script's pace, asking again |
| `journeys::journeys_are_the_same_for_hundreds_of_frames` | 300 people of the owner's races in 300 frames each, with ways that arrive, fail, are replaced and asked for again: state, request, flight and all orders. `F4_ALL_JOURNEYS=1` does more, 8 s in release |
| `flights::*` | 20,000 to 40,000 each: everything that is done, in order |
| `news::*` | 10,000 to 40,000 each: new paths, doors, collisions, legs, looks |
| `leaps::*` | 20,000 to 40,000 each: one person elsewhere, riders and followers, jail |
| `places::*` | 60,000 rescues with each question about the meshes, triangles in 3,000 walks of 30 steps, 20,000 falls |
| `meshes::*` | 40,000 steps and tilts |

All is the same **bit for bit**, but for these, with the reason in the test: heading over a target in the air (5e-7, another arc tangent), a place along a path (0.01 units, the squares are added in another order), a step on a mesh (0.002, sines) and its tilt (2e-7).

11 tests in `f4-ai` have numbers worked out by hand, and run in CI.

**65 planted errors**, one at a time, in all files: all were found by the tests with the game, and 28 of the first 61 also by those without.

While porting, the game showed seven mistakes, which are out: three tries and not five; rider and player are both ignored; the least tolerance is 1 degree; a script's pace also holds for turning; the heading at a goal goes around once; who acts in the air only looks at a target that the act names; nobody looks straight up.

## Where the C++ misleads

- The jail goes over its lists of people again and again. Only the first time has an effect.
- `NavMeshMovement::Move` has a branch for who swims, but it only runs for who is on the ground.
- The crash has a branch that ends the flight of people far away. Its own check at the beginning keeps them out.
- The package that keeps somebody from a warp has type 0x31, which is the one for telling others to leave.
- Actions for legs are played with priority 2, before others. `LegSignal` does not say that: whoever plays actions has to.

## Decisions

- **Lists of deeds instead of calls**, where nothing that is done changes what follows. Where it does (a door, a leap, a rescue), a small trait asks step by step.
- **A `Journey` is a request with a `Maneuver`**, and not five types of requests.
- **`Landing` keeps numbers that the slice does not explain** as `Other`.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Found, not fixed: who acts on a target right below them in the air | Turns to their own height, read as an angle | The same | Hardly anybody: closer than 0.1 units | `people_act_in_the_air_in_the_same_way` |
| `iDefaultRetryCount:Pathfinding` of 0 | No path is found | Counts as one try | Nobody | None |

## Not tested

- Anything in the running game, and how it looks. No saves were used: nothing of this slice is in them but what `2-walker-parts` reads.
- The searches themselves: what `Finder` and `Ground` answer is made up in the tests. They were compared in `f4-navigation`.
- The controller in `journeys` is a stand-in with the state of our `Trip`, as `tests/walker_parts` compares that one with the game's.
- `Errand` as a whole in `Controller::drive`: nobody has both yet.

## The ledger

107 rows: 48 `ported`, 59 `dropped`. Seven of them are of the mover of an actor, which `2-walker-parts` left to this slice. **25 rows of the slice stay `todo`** (`0x140`...):

| Rows | What they wait for |
|---|---|
| `dadc00` `dc5620` `ebb7a0` `dc84f0` `dad2a0` `f0d120` | The body of an actor in physics, and who makes the controller: slice 18 of `2-map-havok`, and the frame of an actor |
| `e48940` `e48a50` `e48c30` | Values for animations about the wanted way: nothing reads them yet |
| `f04810` `f04900` | Messages of people far away, which are read later in the frame: the frame of everybody |
| `dae740` `daef10` `db1d90` `daf290` `dc3070` | Joining a new path to the old one, asking anew at once, and looking ahead: whoever joins `Controller` and `Finder` |
| `d7f140` `d7f1f0` `d71d10` | Landing markers of a world |
| `d72760` `db14b0` `e2d190` `d77bb0` `dadfb0` | Small rules of whoever calls this: a keyword against warps, the package for being stuck, who sits does not go, cells that come in while the player rests, orders for a mount |
| `dc3770` | The gain of turns in flight, out of the movement type: with `2-body-speeds` |

Of the rows that `2-walker-parts` left, `0x140f20350` `0x140f20650` `0x140f20a70` `0x140f20ba0` `0x140f20df0` `0x140f21130` `0x140f21240` `0x140f213a0` `0x140f214a0` and `0x140f21f20` also stay.

## Slices that should follow

1. **The frame of an actor**: joins `Controller`, `Goer`, `Flying` and the body, and does what the lists of deeds say.
2. **`Finder` and `Ground` on loaded meshes**, out of the searches of `f4-navigation`.
3. **Followers and furniture**: `WarpFollowers` (`0x140d852d0`), exits (`0x140f21f20`), landing markers.

## Marks

`M` is `f4_ai::movement::travel::`, and `T` is `crates/f4-oracle/tests/actor_travel/`.

```text
ported	Mgoer::Goer::errand Trequests.rs::people_ask_for_the_same_ways	0x140f1ee00 0x140f1f0d0 0x140dae3f0
ported	Mgoer::Goer::errand Trequests.rs::people_go_as_slowly_for_scripts	0x140f219a0 0x140daef70 0x140daf050
ported	Mgoer::Goer::errand_at Trequests.rs::people_go_as_slowly_for_scripts	0x140db2480
ported	Mgoer::Goer::halt Trequests.rs::people_stop_in_the_same_way	0x140f1f460
ported	Mgoer::Stopping::of Trequests.rs::people_stop_at_the_same_time	0x140daeda0
ported	Mgoer::anew Trequests.rs::people_ask_again_in_the_same_way	0x140dc5130
ported	Mgoer::renew Trequests.rs::people_ask_again_in_the_same_way	0x140dc3990
ported	Mgoer::path_radius Trequests.rs::people_of_all_races_ask_for_the_same_ways	0x140d86500 0x140dc3530
ported	Mflight::Journey::take_off Trequests.rs::people_ask_to_take_off_in_the_same_way	0x140dac560
ported	Mflight::Journey::is_take_off Trequests.rs::people_ask_to_take_off_in_the_same_way	0x140dac6c0
ported	Mflight::Journey::landing Tflights.rs::people_can_fly_and_are_about_to_land_in_the_same_way	0x140dad340
ported	Mflight::Flying::can_fly Tflights.rs::people_can_fly_and_are_about_to_land_in_the_same_way	0x140d71c70
ported	Mflight::Flying::is_in_the_way Tflights.rs::people_can_fly_and_are_about_to_land_in_the_same_way	0x140db92f0
ported	Mflight::Flying::change Tflights.rs::people_fly_and_land_in_the_same_way	0x140db8230
ported	Mflight::Flying::start Tflights.rs::people_fly_and_land_in_the_same_way	0x140dac770
ported	Mflight::Flying::stop Tflights.rs::people_fly_and_land_in_the_same_way	0x140dac8e0
ported	Mflight::Flying::start_hover Tflights.rs::people_fly_and_land_in_the_same_way	0x140dacfa0
ported	Mflight::Flying::stop_hover Tflights.rs::people_fly_and_land_in_the_same_way	0x140dad140
ported	Mflight::Flying::arrive Tflights.rs::people_arrive_in_the_same_way	0x140db1db0 0x140dc5320 0x140dccb90 0x140dccc50
ported	Mflight::Act::perform Tflights.rs::people_act_in_the_air_in_the_same_way	0x140dacb70
ported	Mflight::Act::hold Tflights.rs::people_act_in_the_air_in_the_same_way	0x140dacd80
ported	Mcrash::fall Tplaces.rs::people_fall_out_of_the_sky_in_the_same_way	0x140dad3c0
ported	Mnews::NewPath::deeds Tnews.rs::new_paths_have_the_same_consequences	0x140db1a00
ported	Mnews::Collision::stumble Tnews.rs::people_run_into_each_other_in_the_same_way	0x140db1730
ported	Mnews::LegSignal::of Tnews.rs::legs_change_their_direction_in_the_same_way	0x140db1f70
ported	Mnews::is_too_far_to_sit Tnews.rs::the_player_gives_up_the_same_ways_to_furniture	0x140ec1e70
ported	Mdoors::AtDoor::go_through Tnews.rs::people_go_through_doors_in_the_same_way	0x140db1240
ported	Mdoors::fades_before Tnews.rs::people_go_through_doors_in_the_same_way	0x140db22d0
ported	Mfacing::Head::looks_at Tnews.rs::people_look_at_each_other_in_the_same_way	0x140d73430
ported	Mleap::Leap::apply Tleaps.rs::people_are_put_to_other_places_in_the_same_way	0x140d77c50
ported	Mleap::warp Tleaps.rs::people_warp_with_the_same_others	0x140db0fc0 0x140dcce40
ported	Mjail::Companion::order Tleaps.rs::companions_go_to_jail_in_the_same_way	0x140f09ad0
ported	Msafe_place::Lost::rescue Tplaces.rs::people_get_to_the_same_safe_places	0x140d99110
ported	Mspot::KnownSpot::get Tplaces.rs::people_stand_on_the_same_triangles	0x140e48eb0
ported	Mspot::KnownSpot::forget Tplaces.rs::people_stand_on_the_same_triangles	0x140e49230
ported	Mspot::is_over_water Tplaces.rs::people_are_on_the_same_kinds_of_triangles	0x140daf8c0
ported	Mspot::is_too_narrow Tplaces.rs::people_are_on_the_same_kinds_of_triangles	0x140daf9c0
ported	Mon_mesh::step Tmeshes.rs::people_far_away_walk_on_meshes_in_the_same_way	0x140dc85a0
ported	Mon_mesh::Follows::tilt Tmeshes.rs::people_far_away_walk_on_meshes_in_the_same_way	0x140d77fd0
dropped	only says where a thing of the game is; a goal is a position and a `Place` here	0x140f1f050 0x140f1f270 0x140dae240 0x140dae490 0x140dae5e0 0x140daf160 0x140daf390
dropped	hands the question or the order on to the controller; who has that asks `Controller` and its `trip` or `gaze` themselves	0x140dae310 0x140dae680 0x140dae8e0 0x140dae910 0x140daeec0 0x140daf7a0 0x140daf7c0 0x140daf7e0 0x140daf800 0x140daf820 0x140daf860 0x140daf880 0x140db02b0 0x140db03e0 0x140db0410 0x140db1f10 0x140db2280 0x140db8790 0x140f1ed70
dropped	only passes the call on	0x140dad120 0x140dad130 0x140dadd70 0x140dadd80 0x140daf770 0x140db22b0
dropped	each `Message` is handled by itself, in their order	0x140db2370
dropped	a table of what an actor does with each kind of message; whoever gets a `Message` matches the enum here	0x140db0f40 0x140db2460 0x140de1f80
dropped	does nothing in the original	0x140d73bf0 0x140dc49b0
dropped	gives or sets a field	0x140dc3cb0 0x140d71a40 0x140d71b50 0x140dadbf0 0x140e48660 0x140e48d90 0x140e48dd0 0x140e48df0 0x140e48e10 0x140e48e90 0x140e492d0 0x140e492f0
dropped	makes or frees what only hands orders on to the controller, or frees the controller; values are freed by themselves here	0x140dadd30 0x140dc24e0 0x140dc2570
dropped	finds the controller of an actor by their form and calls a helper with it; whoever has the key does it	0x140f10b50 0x140f193e0 0x140f1abe0
dropped	a queue for several threads without locks; whoever collects messages has a `Vec`	0x140f18090 0x142aad360
dropped	a product of two fields; `Goer::flight_radius` gets it	0x140d86550
```
