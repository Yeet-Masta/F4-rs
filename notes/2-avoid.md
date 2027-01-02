# 2-avoid: keep out of each other's way (N3, slice 20 of 2-map-rest)

No new dependency, and no shared type is changed. **The branch contains `2-path-follow`**, which was not in `main` when this began: the helpers here ask who follows a path, and use its `Track`.

One line outside of my files: `lib.rs` of `f4-navigation` says `pub mod avoid` instead of `mod avoid`, as nobody could use it otherwise.

## What is there

Everything is in `crates/f4-navigation/src/avoid/`. What was in `avoid.rs` (`Hazard`) is as before.

| File | What |
|---|---|
| `avoid.rs` | `Mover` (who walks, with their `Size`), `Verdict` on a path: go on, stop, wait, another path, or give up because of a `Trouble` |
| `outline.rs` | `Outline`: edges that nobody should cross, and when somebody gets there at a velocity (`Impact`). `MovingBall`: the same for others who move |
| `edges.rs` | `around_place`: the edges of the meshes around somebody as outlines, moved inward by half of their width |
| `choice.rs` | `choose`: the best motion that leads into nobody and over no edge. `Evasion` does it each frame, and counts for how long somebody is blocked |
| `bounds.rs` | `Bounds`: who is about to leave the meshes where their path does not needs another path |
| `others.rs` | `Others`: who is close, who of them gets dodged (`balls`), around whom the next path goes (`hazards`), and when it has to be another one. `Courtesy`: for whom a request makes way |
| `progress.rs` | `Progress`: notices when somebody stays behind where they want to be, and what the next path has to go around |
| `clearance.rs` | `Clearance`: looks with a cube (`Probe`) whether there is room where somebody could stop, and opens doors on the way |
| `doors.rs` | What `Clearance` asks about doors (`Doors`), and which one is on the way |
| `ahead.rs` | `look`: another path once more of the way is loaded |
| `queue.rs` | `Queue`: questions that take long, of which a few are answered in each frame, for `Bounds` and `Clearance` |
| `saved.rs` | What saves keep of all that |

**How a frame goes.** Each helper looks after the path and gives a `Verdict`. Then `Evasion::next` takes what somebody wants, with `Others::balls` and `Bounds::outlines`, and says how they go. `Steering` of `2-walk-speeds` makes a step out of it. When a path is asked for, `Others::hazards` and `Progress::take_hazards` go into the request.

**Order of what somebody tries** who would hit another one within a second: along the path, 45 and 90 degrees to the right, 45 and 90 to the left, and then half as fast straight on. If all of that fails they stand still.

**What others have to give:**

| Trait or value | Asks | Who can answer |
|---|---|---|
| `others::Crowd` | Who is close, the standing of somebody, whom they have noticed | `f4_ai::movement::avoid::neighbors`: `Crowd::closest`, `Priority::of`, `avoids_player` |
| `walk::choice::Path`, and where somebody will stop | The closest place on the path, the place after a distance | `Follower::path` and `Follower::stop_place` |
| `Route::ahead` | The points that are still ahead, with their distance | `Follower::ahead` |
| `doors::Doors` | Doors and the ground | `closest_closed` for the meshes that are loaded; the rest the world |
| The answer to a `Survey` | Edges | `around_place`, with the meshes in the cells around |
| The answer to a `Probe` | What touches its cube, whether that is stairs, and to which door it belongs | The physics, as `Touch`es |
| `between` of `ahead::look` | The numbers of the stops around somebody | `closest` and `passed` in `follow/traveler.rs` work it out. They are private, and that file is not this task's |
| `saved::AvoidArchive` | Requests, paths, people, places, doors and locks in saves | `f4-save`, with `Shared` and `Spot` of `2-ai-agents` |

`others::Neighbor` and `Standing` are what `Neighbor` and `Priority` are in `f4_ai`. That crate is above this one, and not this task's. They could become one here, and `f4_ai` use them.

**For the controller (`2-walker-parts`).** The numbers and names of the helpers in saves: 11 `Actor Avoider` (`Others`), 15 `NavMesh Bounds` (`Bounds`), 16 `Avoid Box` (`Clearance`), 17 `Loaded Area Monitor` (`ahead`), 18 `Static Avoider` (`Progress`). Further:

- The description of a controller can say that `Others` only gives hazards (`Others::for_hazards_only`).
- `Progress` is not asked in updates whose kind is not 0.
- After reading a save, `Bounds::ask_again` and `Clearance::ask_again` have to follow.
- `ProgressSettings::tells_others` lets who gives up send the message that they are blocked. It is off.
- `ahead::look` has no answer for those who fly, as the original does not ask them. Before the request for the new path, the radius and height of who walks are set anew.

## Proof (C1)

`crates/f4-oracle/tests/avoid.rs` with the folder beside it, run as `--test avoid`: 13 tests, 8 s in debug. Profiles `exe` and `plugins`.

The game's own functions, helpers, queues and stand-alone formulas run, made by their own constructors. Stand-ins are the body, the path, who is around, the world with its doors, and the physics that looks into the cube.

| Test | Compared |
|---|---|
| `somebody_gets_to_edges_at_the_same_time`, `somebody_hits_others_…` | 20,000 outlines and 40,000 balls: when, where, and on which side |
| `the_same_edges_are_around_somebody` | All outlines around 40 places on each of the chosen meshes of `Fallout4.esm`. `F4_ALL_EDGES=1` takes all meshes |
| `the_same_door_is_the_closest` | Closed doors on real meshes |
| `people_choose_the_same_speed` | 36,000 choices, a quarter of them with other settings |
| `people_look_out_for_others_…`, `people_stay_on_their_meshes_…`, `people_give_up_…`, `people_open_doors_…` | 250 to 400 people over 80 to 250 frames each, with new paths, changes at random and saves in between. In each frame the verdict, what is asked and told, and (for `Progress` now and then) what a save keeps, value by value. `F4_ALL_WALKS=1` takes up to 20,000 |
| `people_cross_a_square_…` | 60 squares that 2 to 6 people cross at once, each with `Others` and `Evasion` in both programs, step by step |
| `the_same_things_are_in_the_way`, `people_ask_again_…`, `courtesy_is_saved_…` | The cube and what counts in it, loaded parts of paths, and requests in saves |

All is the same **bit for bit**, except for the rotation of the cube: the original has sines of its own, so that is within 2e-6.

The crossings also show that it is of use: who dodges overlaps with others in 125 frames, and who just goes on in 1,656.

**Full run** (`F4_ALL_WALKS=1 F4_ALL_EDGES=1`, release): all 13 tests pass, 68 s one after the other.

| What | Compared |
|---|---|
| Edges around places on all meshes of `Fallout4.esm` | 219,390 outlines |
| `Bounds` and `Clearance` | 20,000 people each, with 376,286 looks at a cube and 19,653 opened doors |
| `Others` | 20,000 people, 309,305 places to go around |
| `Progress` | 10,000 people, who give up 225,856 times |
| Crossings of a square | 2,000, where who dodges overlaps with others in 1,896 frames and who just goes on in 55,511 |

Each test needs a process of its own for this, with its name and `--exact`. All of them in one process ran out of memory on a machine with 16 GB: the test does not free what the game allocates, which is 4.6 GB for the crossings alone.

29 tests in `f4-navigation` need no game.

**93 planted errors.** 85 were found at once, one of them only by a test without the game. One did not compile at first, and was found when planted right. Four were missed, and are found since the tests were sharpened: the edge that closes an outline, others who move more slowly than what counts as moving, a goal that is as large as who stands on it, a door exactly at a point of the path. The other three cannot be noticed:

- `first.part > soonest` in `Bounds` only saves work: the distance to the edge, which is asked next, is never the smaller one.
- Who is exactly on an edge looks where they came from. But an edge at no distance has no direction, so that is only reached by rounding.
- Nobody opens the same door twice in a row. The door is always forgotten before, so the check had no effect, and is not here any more.

Three mistakes of mine came up on the way: to *write* a save changed what somebody remembers of their way if their list had just become full; nobody had a standing before they looked around for the first time; and the state that only gives hazards was missing.

## Where the C++ is not what the machine code does, or misleads

- `MovementErrorTracker::IsActorStuck` compares with half of the way that somebody has walked. The C++ calls that the radius of the actor.
- `MovementAgentActorAvoider::OnPathComplete` forgets all others. The C++ reads as if it set a number to 0.
- In the loaded-area monitor, `QLoaded` is `QAttached`.
- `ModifyTranslationForObstacles` has a branch for a goal that is blocked in the middle of the choice. It is never reached: whose goal is blocked stands still before that.

## Decisions

- **Helpers are values with functions**, as in `2-walk-speeds` and `2-ai-agents`: what one needs is an argument.
- **`choice.rs` is the part of `MovementPlannerArbiter` that looks out for obstacles.** The brief asks for the best speed, but the rows 0x14253b780, 0x14253c3a0 and 0x14253d020 are in slice 22. They are ported and compared here, and stay `todo`. So do those of `MovementErrorTracker`, which is `History` in `progress.rs`: 0x14256a6c0, 0x14256a760, 0x14256a860, 0x14256aa60, 0x14256ab30, 0x14256abb0, 0x14256acb0, 0x14256ae50, 0x14256af60, 0x14256b040. `2-walker-parts` can close them with `people_choose_the_same_speed` and `people_give_up_in_the_same_way`. It adds the time of the arbiter to `Evasion`, and need not build it again.
- The bounds of an outline are worked out when a save needs them. Nothing else reads them.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Places that somebody could not get through, in saves | Saves whatever was in the memory as their second point, which they do not have | Saves 0 | Nobody | `people_give_up_in_the_same_way` leaves these numbers out |
| Somebody without any width close to an edge | Looks at the same place of their path over and over | Stops looking | Nobody, as all have a width | None with the game |

Found and kept, as movement is *feel* and nobody has compared it on a screen yet:

- Who already overlaps with another one tests whether both get closer with the *sum* of their velocities instead of the difference. So two who walk toward each other at the same speed do not see that.
- Edges that go all around somebody, as in a small room, are lost once the last one closes the circle. They then walk as if there were none.
- Who goes more slowly because of others does not look for edges.
- If others and an edge are in the way, only the time to the edge counts, also if somebody gets hit before.
- Somebody whom one watches keeps the radius that they had when they came close, also if they begin to talk and count as wider.
- A save of somebody whose memory of their way is exactly full, but has not begun anew, is read with the newest mark as the oldest one.
- Who is carried along a path opens doors only while the path leads back from where they move.
- Who waits for a door that is gone after a save was read waits until they get another path. They still walk.

## Not tested

- Anything in the running game, and how it looks.
- The physics that answers a `Probe`: the test makes up what touches the cube. Its corners, place and rotation are those with which the game asks.
- Which meshes are near: the original asks the cells. The test gives the same list to both.
- The game's functions that make locks and requests from a save.
- Closed outlines (`Side::Inside`) in the running game: nothing in the original makes one. Only a save could have it.
- Two closed doors that are exactly as far away: the original takes the one that was closed first, and this the one on the first triangle.

## Slices that should follow

1. **The controller** (`2-walker-parts`): who has which helper, `Verdict`s of several helpers, and the rows named above.
2. `Crowd`, `Doors` and `Touch` for the running game.
3. `closest` and `passed` of `follow/traveler.rs` should be public for `ahead::look`.
4. `visit_number` is in `walk/saved.rs`, `follow/saved.rs` and `avoid/saved.rs`. One that the whole crate can see is enough. It was not done here, as the first two files are not this task's.

## Ledger

All 183 open rows of these files: 96 ported (4 of them say `untested:` with the reason), 56 dropped, 20 `std`, 11 generated. The map counted 176. The others are containers and start-up code of the same files.

The marks, where `a::` is `f4_navigation::avoid::` and `T/` is `crates/f4-oracle/tests/avoid/`:

```text
ported	a::others::Others::new T/others.rs::people_look_out_for_others_in_the_same_way	0x142543b70 0x142543db0
ported	a::others::Others::for_hazards_only T/others.rs::people_look_out_for_others_in_the_same_way	0x142543de0
ported	a::others::Others::set_path T/others.rs::people_look_out_for_others_in_the_same_way	0x142544010
ported	a::others::Others::next T/others.rs::people_look_out_for_others_in_the_same_way	0x142544060
ported	a::others::Others::hazards T/others.rs::people_look_out_for_others_in_the_same_way	0x142544200
ported	a::others::Others::finish_path T/others.rs::people_look_out_for_others_in_the_same_way	0x142544610
ported	a::others::Others::clear_path T/others.rs::people_look_out_for_others_in_the_same_way	0x142544630
ported	a::others::Others::is_anybody_close T/others.rs::people_look_out_for_others_in_the_same_way	0x142544680
ported	a::others::Others::balls T/others.rs::people_look_out_for_others_in_the_same_way	0x142544920
ported	a::saved::Others::visit T/others.rs::people_look_out_for_others_in_the_same_way	0x142544b90 0x142544c20
ported	a::others::Others::look_around T/others.rs::people_look_out_for_others_in_the_same_way	0x142544cd0 0x1425453b0
ported	a::others::is_on_path T/others.rs::people_look_out_for_others_in_the_same_way	0x1425451f0
ported	a::saved::Watched::visit T/others.rs::people_look_out_for_others_in_the_same_way	0x142546aa0 0x142546e40
ported	a::saved::Standing::visit T/others.rs::people_look_out_for_others_in_the_same_way	0x14253a220 0x14253a260
ported	a::others::Courtesy::is_for T/others.rs::people_look_out_for_others_in_the_same_way	0x1425626d0
ported	a::others::Courtesy T/others.rs::courtesy_is_saved_in_the_same_way	0x142562510 0x1425627e0 0x142562830
ported	a::saved::Courtesy::visit T/others.rs::courtesy_is_saved_in_the_same_way	0x142562980 0x1425629c0 0x142562ca0 0x142562d20
ported	a::bounds::Bounds::default T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142548fc0
ported	a::bounds::Bounds::set_path T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142549400
ported	a::bounds::Bounds::next T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142549480 0x142549890
ported	a::saved::Bounds::visit T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142549780 0x142549800
ported	a::bounds::Course::leaves T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x1425499b0
ported	a::bounds::Course::path_crosses T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142549d00 0x14254a4b0 0x14254a8b0
ported	a::outline::Outline::edges T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142549f90
ported	a::saved::visit_list T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x14254ae40 0x14254b0e0
ported	a::saved::Outline::visit T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x1425638f0 0x1425639f0 0x142564140 0x142564180
ported	a::outline::Outline::is_left T/shapes.rs::somebody_gets_to_edges_at_the_same_time	0x142563520
ported	a::outline::Outline::crossings T/shapes.rs::somebody_gets_to_edges_at_the_same_time	0x142563670
ported	a::outline::Outline::impact T/shapes.rs::somebody_gets_to_edges_at_the_same_time	0x142563ed0
ported	a::outline::Outline::contains T/shapes.rs::somebody_gets_to_edges_at_the_same_time	0x1425640c0
ported	a::outline::MovingBall::impact T/shapes.rs::somebody_hits_others_at_the_same_time	0x142563bc0
ported	a::outline::MovingBall T/shapes.rs::somebody_hits_others_at_the_same_time	0x142564310
ported	a::edges::around_place T/edges.rs::the_same_edges_are_around_somebody	0x1425643a0 0x142565180
ported	a::edges::around_corner T/edges.rs::the_same_edges_are_around_somebody	0x1425643b0
ported	a::edges::moved_inward T/edges.rs::the_same_edges_are_around_somebody	0x1425648e0
ported	a::edges::join T/edges.rs::the_same_edges_are_around_somebody	0x1425666f0 0x142564d50
ported	a::queue::Queue::ask T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142531df0
ported	a::queue::Queue::take T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142531fc0
ported	a::queue::Queue::take_all T/bounds.rs::people_stay_on_their_meshes_in_the_same_way	0x142531eb0
ported	a::queue::Queue::ask T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x142530a70
ported	a::queue::Queue::forget T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x142530b90
ported	a::queue::Queue::take T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x142530d80
ported	a::clearance::Probe::cube T/cubes.rs::the_same_things_are_in_the_way	0x142530f70
ported	a::clearance::Clearance::default T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254b210
ported	a::clearance::Clearance::set_path T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254b540
ported	a::clearance::Clearance::next T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254b630 0x14254b9a0
ported	a::clearance::Clearance::clear_path T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254b6d0
ported	a::saved::Clearance::visit T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254b820 0x14254b900 0x14256bbc0 0x14256bc10
ported	a::clearance::door_beside T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254c130
ported	a::clearance::Clearance::open T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254c400
ported	a::doors::first_closed T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254caa0
ported	a::doors::goes_through T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254cc90
ported	a::doors::landing T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254cce0
ported	a::doors::leads_through T/clearance.rs::people_open_doors_and_stop_in_the_same_way	0x14254d4d0
ported	a::progress::Progress T/progress.rs::people_give_up_in_the_same_way	0x14252e1a0
ported	a::progress::Progress::set_path T/progress.rs::people_give_up_in_the_same_way	0x14252e520
ported	a::progress::Progress::next T/progress.rs::people_give_up_in_the_same_way	0x14252e6e0
ported	a::progress::Progress::take_hazards T/progress.rs::people_give_up_in_the_same_way	0x14252ea00
ported	a::progress::Progress::clear_path T/progress.rs::people_give_up_in_the_same_way	0x14252ebb0
ported	a::progress::Progress::is_blocked T/progress.rs::people_give_up_in_the_same_way	0x14252ec00
ported	a::progress::Progress::had_time T/progress.rs::people_give_up_in_the_same_way	0x14252ec30
ported	a::progress::Progress::restart T/progress.rs::people_give_up_in_the_same_way	0x14252ec40
ported	a::progress::Progress::set_ignored T/progress.rs::people_give_up_in_the_same_way	0x14252ec90
ported	a::saved::Progress::visit T/progress.rs::people_give_up_in_the_same_way	0x14252ece0 0x14252ed60
ported	a::saved::visit_list T/progress.rs::people_give_up_in_the_same_way	0x14252f560 0x14252f6d0
ported	a::ahead::look T/ahead.rs::people_ask_again_at_the_same_places	0x14253f360
ported	f4_navigation::walk::smoothing::steer_and_turn untested: turns two points into a way and calls a formula; only that one uses it, and its own test covers it	0x1425641d0
ported	a::progress::Progress::restart untested: only calls the function that the test calls itself	0x14252e460
ported	a::clearance::Clearance::clear_path untested: only calls the function that the test calls itself	0x14254b440
ported	a::queue::Queue::take_all untested: empties the list as the one for edges does, which was compared, and tells all who wait that the way is free or not	0x142530c50
crate	std	0x1425459a0 0x1425467c0 0x142546860 0x142546b90 0x142546c60 0x142546d00 0x142549e10 0x142549ee0 0x14254af30 0x14254afc0 0x142566140 0x142567020 0x1425674b0 0x142567680 0x14252f620 0x142531c30 0x142532740 0x142532870 0x1425328d0 0x142562a70
generated		0x1425633e0 0x142563ba0 0x142563e20 0x142562a00 0x14254a660 0x142531d60 0x142531db0 0x1425309f0 0x1425490c0 0x14253f140 0x142b3eea0
dropped	gives up what it holds and leaves the list of parts; whoever owns the helper does both	0x142543c00 0x14252e230 0x14254b2c0 0x142530a40
dropped	a helper gets what it needs as arguments; there is no list in which parts are found by name	0x142543d00 0x142543d40 0x142543d70 0x1425491f0 0x142549230 0x142549240 0x14254b3c0 0x14254b3d0 0x14252e480 0x14252e4d0
dropped	only names the kind of helper; each is a type of its own here	0x142543e10 0x142543e70 0x142543ed0 0x142543ef0 0x142543f50 0x142549290 0x1425492f0 0x142549350 0x142549370 0x142549390 0x14254b460 0x14254b4c0 0x14254b520 0x14252e350 0x14252e3b0 0x14252e410 0x14253f220 0x14253f280 0x14253f2e0
dropped	does nothing	0x142544000 0x1425493f0 0x142549700 0x14254b6c0 0x1425641c0
dropped	copies Others::balls into the frame of who dodges, which whoever runs the helpers passes on	0x142543fb0
dropped	copies Bounds::outlines into the frame of who dodges, which whoever runs the helpers passes on	0x1425493b0
dropped	keeps the number of who walks, which is an argument where it matters	0x142549260 0x14252e430 0x14253f1f0
dropped	keeps the number of who walks, and forgets the last door, as a new Clearance has none	0x14254b3f0
dropped	keeps or forgets the path, which is an argument here	0x142549710 0x14253f300 0x14253f6b0
dropped	gives back the history, which is a part of Progress here	0x14252ebf0
dropped	saves only the request and the path, which belong to whoever has them	0x14253f750 0x14253f790
dropped	makes what opens doors by its kind in a save; AvoidArchive::locks asks for it	0x14254d320
dropped	signs the kind of helper up with its number in saves, which notes/2-avoid.md has for the controller	0x142b3d890 0x142b3e880 0x142b3eb80 0x142b3bcb0 0x142b3cf80
```
