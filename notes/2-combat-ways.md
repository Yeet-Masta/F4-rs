# 2-combat-ways: how fighters look for a place and a way there (AI41)

**Changes outside of `crates/f4-ai/src/combat/ways*`:** in `f4-navigation`, which now shows more of its parts. What they do has not changed, except for one repair: `paths`, `path_follow` and the unit tests hold as before.

- **Public now:** `Queue` with `new`, `push` and `pop`; `EdgeKind`; `place_around`; `Map::meshes_near`; `Meshes::{doors_on, id}`; `Walker::is_large`; `Stop::at`; `PathBuilder::{find_mesh, triangle_of, footing, add_stops, go, place_beside, reach, reach_in_water}`.
- **Split, so that one half can be used alone:** `closest_edge` into it and `closest_edges`; `place_beside` into it and `triangle_beside`; the search over whole meshes, for `MapSearch::short_route`; the last step of a path, for `PathBuilder::make_round`.
- **New, a few lines each:** `Meshes::{all, triangles, is_soft, exit, crossing}`, `Queue::remove`, and `Crossing::from_edge`.

- **Repaired:** at the last point of a path, `room_ahead` looks how much room there is to both sides. If only the mesh of that point was known, and not its triangle, it looked for the sides in another way than the game. No path had such an end until now; the end of a tunnel is one.

There is no new dependency. `combat.rs` has one new line.

## What is there

All of it is in `f4_ai::combat::ways`.

| Type | What |
|---|---|
| `WayFinder` | `go_to` a known goal, `look_for` a place, or `go_to_any` of several goals. Goes straight if it can, beside the meshes if it has to, and otherwise searches. Straightens what it found, and tries again if that is too narrow |
| `Request`, `Way` | What a fighter asks for, and what they get |
| `Search` (`search.rs`) | The search over triangles, always from where the whole way looks cheapest. Also through tunnels, along an old way, and backward from several goals |
| `costs` | What a step costs: its length, the detour around hazards, half in areas that the fighter likes, and 256 more to leave these |
| `Areas` | Where somebody may be, and where they like to be |
| `Purpose` | What ends a search. `GoTo`, `KeepAway`, `Flee`, `LeaveDanger`, `DrawBack`, `GetBehind`, `Shoot`, `TakeCover` |
| `Manner` | What somebody thinks of a step. `Usual`, and `KeepHeading` for who draws back from a charge |

**To look for something else,** implement `Purpose`. It says how far the rest is about, and for each place one of these: go on, arrived, will do if nothing better comes, look closer later, or go through here and begin anew. It can also add places on the same triangle.

## What others have to bring

| Trait | What | Who has it |
|---|---|---|
| `OffMeshes` | Ways over the ground beside the meshes | `f4-physics`, by rays |
| `Danger` | Whether a place is threatened when one gets there, and how bad it is. `Known` is this for the `Threats` of `2-combat-threats` | Done |
| `Aim` | Whether friends are in the line of fire or at the place (`CombatPositionMap::CheckLOF`, slice 42), whether the weapon reaches the target from there (aims, 38), and whether the eyes see it (`sight`) | 38, 42, `f4-physics` |
| `Covers` | Whether a triangle has cover, where one could stand, how good it is, and whether it will do (`CombatCoverUtilities`) | The slice of cover |
| Plain data | Speed, where the eyes are, both ranges, the old way | Who has the actor |

## What the game does that one would not guess

- **Two starts on one triangle:** if the second one costs less, the original takes the first one out of its queue and never puts it back, so both are lost. This can happen with several goals close to each other. It is the same here, and `chooses_among_goals_by_what_they_cost` shows it. A fix would be to push it again in `Search::add_start_spot`, and the same in `step_on_old`.
- **Areas do not count when a way is straightened.** The search goes around a forbidden area, and the straight line that replaces it can go through.
- **Nobody goes on twice from a triangle**, also if a cheaper way there is found later.
- **The estimate of a triangle stays** as it was when the search first came there, also if a cheaper way comes in at another place.
- **A tunnel costs 1,024 to a close goal and 384 to a far one.** Without a goal it counts as far, but in a second try for one of several goals, that of the first try counts.
- **The goal moves:** whoever looks for a place gets a new goal, where the way ends. If there is not enough room on the way, and the path ends early, it stays what it was. That matters for where they look at the end.
- **An old way** costs 0.67 of the usual price. Up to its last station, such as the end of a tunnel, the fighter keeps to it in any case.

## Decisions

- **The steps of each try can be kept** (`keeps_steps`), for the tests and for somebody who wants to see why a fighter went there.
- **Nobody waits.** The original stops a search while rays are out, or when the time of a frame is over, and comes back. Here one call does all of it. If that is ever too slow, `Search::run` is the place to stop.
- **Two ranges in `Shooter`:** one leads the search, and the other one says what counts. The game fills them with different numbers.
- **Two or more goals and an old way** do not go together here. In the original, the search forgets the old way, but the points up to its last station are still put in front.
- **Level:** locked. All steps, costs, places and points are the same to the last bit.

## Tests

`crates/f4-oracle/tests/combat_ways`, on meshes of the owner's `Fallout4.esm`, up to five that lead to each other, with made-up people, hazards, areas, closed doors, soft ground, dangers, cover and lines of fire. The game's own builders run. Replaced are: rays beside the meshes, threats, lines of fire, looks, the four questions about cover, and which cells there are. After each way, the same are: all steps of all tries with their triangle, place, cost, estimate, length, label, stage, flags, edge and the step before; the points with tangents and what is special about them; the stops; the radius of the goal.

| Test | What |
|---|---|
| `known::ways_to_known_goals_are_the_same` | To a goal |
| `known::better_ways_are_the_same` | While somebody is on a way, up to three times in a row |
| `known::ways_to_one_of_several_goals_are_the_same` | Up to four goals with costs |
| `places::who_*` | Keep away, flee, leave danger, draw back, get behind somebody, each also with an old way |
| `fighting::who_*` | A place to shoot from, and cover, each also with an old way |
| `areas::*` | Adding and removing areas and what they allow; the limits of a new request |
| `combat::ways::tests` in `f4-ai` | The same ideas on a made-up floor, without the game |

`F4_WAYS=3/40` takes the third of each 40 meshes, `1/1` all.

**All meshes**, `F4_WAYS=1/1` in three parts, in release, 50 minutes on 4 cores: 894,337 ways, 678,527 of them with a path, 927,203 searches, 299 million steps, 5.5 million points, 89,078 ways with a tunnel, and no difference. The usual sample has about 1,900 ways and takes half a minute in debug.

| Test | Ways | Steps |
|---|---:|---:|
| `ways_to_known_goals_are_the_same` | 69,310 | 27,828,263 |
| `better_ways_are_the_same` | 127,281 | 39,574,886 |
| `ways_to_one_of_several_goals_are_the_same` | 55,448 | 19,373,579 |
| `who_keeps_away_goes_the_same_way` | 94,714 | 8,414,703 |
| `who_flees_goes_the_same_way` | 92,838 | 19,105,787 |
| `who_leaves_danger_goes_the_same_way` | 96,816 | 5,659,045 |
| `who_draws_back_goes_the_same_way` | 93,194 | 10,722,117 |
| `who_gets_behind_somebody_goes_the_same_way` | 80,678 | 64,821,892 |
| `who_wants_to_shoot_goes_the_same_way` | 89,066 | 53,252,065 |
| `who_takes_cover_goes_the_same_way` | 94,992 | 50,253,816 |

The first runs over all meshes found two rare differences, which are repaired: the direction of a place at the edge of a step of 5 degrees, where the game's factor for degrees is one bit smaller than that of `to_degrees`, and the end of a path at the end of a tunnel.

**Planted errors:** 13 of 15 were found. Going back to the triangle from which one comes changes nothing, as that is never cheaper. That the goal is chosen before the start moves onto its mesh only shows in wider samples (`F4_WAYS=17/80`).

**Not tested:**

- Things that stand on the meshes, such as furniture from a workshop (`is_blocked`). The list of the game is empty in the tests.
- `RoomSettings::find` is the port here on both sides, as `2-combat-threats` holds it to a tolerance only.
- Stations that a `Purpose` asks for, as none of these does.
- Settings other than the usual ones, and the speed of who flees, which is 1 in the game without a path.
- Cells without any mesh: the test has no object for them.
- Real rays, threats, aims and cover.

## What should follow

1. **Who digs:** `CombatTunnelPathController`, 15 functions. It sends an actor into the ground at `Way::digs_in`, waits, and lets them out. It needs who follows paths and who plays animations. It also sets `Digging::Again` for a while after that.
2. **Curved ways** for those who charge, flank or distract: `CombatPathingSearchPolicy{Charge,Flank,Distract}`. They look at one triangle from several directions, so `Search::number` and `Search::neighbors` have to come from the `Manner`, and the way is straightened by another rule.
3. **Ways under cover** (`CombatPathingSearchPolicyCovered`), a `Manner`.
4. **More purposes:** follow, search, wander, investigate, back to an area, a valid place, cover at a flank, a place near the target. Each is a `Purpose` of some lines.
5. **Saves** of requests. 48 functions are left for that. They need the base first: `BSPathingRequest::Write` and `Read`, and paths, which are in `bspathfinding`.
6. **Updates of a request** while somebody is on the way (`CombatPathingRequest::UpdateRequest`), with who follows paths.

## Rows for `CHANGES.md`

None. Everything is as in the original.

## Ledger

Of the 421 open rows of this slice, 331 are done and 90 are open, for the reasons above. 20 of those that are done are the same code once more, for purposes that are not ported yet; their rows say so. 19 rows of other files are done too, as their code is here: the purposes, and the search that all combat searches share.

`cargo xtask mark -` got these lines. `T` is `crates/f4-oracle/tests/combat_ways`.

```text
ported | f4_ai::combat::ways::finder::ends::Job::go_beside_meshes T/known.rs::ways_to_known_goals_are_the_same | 0x1411e3310 0x1411e3440 0x1411e59d0
ported | f4_ai::combat::ways::finder::ends::Job::way_beside_meshes T/known.rs::ways_to_known_goals_are_the_same | 0x1411e3160
ported | f4_ai::combat::ways::finder::Job::new T/known.rs::ways_to_known_goals_are_the_same | 0x1411e35d0 0x1411e50e0 0x140872850
ported | f4_ai::combat::ways::finder::WayFinder::go_to T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5170 0x1411e37e0
ported | f4_ai::combat::ways::finder::WayFinder::look_for T/places.rs::who_draws_back_goes_the_same_way | 0x1411e6330
ported | f4_ai::combat::ways::finder::Job::go T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5440 0x1411e5c80
ported | f4_ai::combat::ways::finder::Job::look T/places.rs::who_draws_back_goes_the_same_way | 0x1411e6410 0x1411e6530 0x1411e66e0
ported | f4_ai::combat::ways::finder::Job::finish T/known.rs::ways_to_known_goals_are_the_same | 0x1411e4540 0x1411e4310
ported | f4_ai::combat::ways::finder::Job::radius_on_level T/known.rs::ways_to_known_goals_are_the_same | 0x1411e54a0
ported | f4_ai::combat::ways::finder::ends::Job::find_stops T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5560
ported | f4_ai::combat::ways::finder::ends::Job::leave_meshes T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5ad0
ported | f4_ai::combat::ways::finder::ends::Job::get_onto_meshes T/places.rs::who_draws_back_goes_the_same_way | 0x1411e6440
ported | f4_ai::combat::ways::finder::Job::try_to_go T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5dd0 0x1411e6010
ported | f4_ai::combat::ways::finder::Job::is_close_enough T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5400 0x1411e62b0 0x14086c110
ported | f4_ai::combat::ways::finder::Job::stay_there T/known.rs::ways_to_known_goals_are_the_same | 0x1411e44a0
ported | f4_ai::combat::ways::finder::ends::Job::edges_near T/known.rs::ways_to_known_goals_are_the_same | 0x1411e3880
ported | f4_ai::combat::ways::finder::ends::Job::closest_of T/known.rs::ways_to_known_goals_are_the_same | 0x1411e3c20 0x1411e3cf0
ported | f4_ai::combat::ways::finder::Job::is_within T/known.rs::ways_to_known_goals_are_the_same | 0x1411e3e90
ported | f4_ai::combat::ways::finder::Job::straighten_part T/known.rs::ways_to_known_goals_are_the_same | 0x1411e74e0
ported | f4_ai::combat::ways::finder::Job::straighten T/known.rs::ways_to_known_goals_are_the_same | 0x1411e46b0
ported | f4_ai::combat::ways::finder::Job::starts T/known.rs::ways_to_known_goals_are_the_same | 0x1411e4d50
ported | f4_ai::combat::ways::finder::Job::search T/known.rs::ways_to_known_goals_are_the_same | 0x1411e4f60 0x14086a480
ported | f4_ai::combat::ways::finder::Job::can_try_again T/known.rs::ways_to_known_goals_are_the_same | 0x1411e5050
ported | f4_ai::combat::ways::finder::Job::can_go_straight T/known.rs::ways_to_known_goals_are_the_same | 0x1411e3f00
ported | f4_ai::combat::ways::finder::Job::sees T/known.rs::ways_to_known_goals_are_the_same | 0x1411e40f0 0x1411eb470
ported | f4_ai::combat::ways::finder::old::Job::take_up_old_way T/known.rs::better_ways_are_the_same | 0x1411e6c20
ported | f4_ai::combat::ways::finder::Job::search_backward T/known.rs::ways_to_one_of_several_goals_are_the_same | 0x1411ee840 0x1411ee870
ported | f4_ai::combat::ways::search::Search::new T/known.rs::ways_to_known_goals_are_the_same | 0x1411e6950 0x1411ecd60 0x1411ecdc0
ported | f4_ai::combat::ways::search::can_be_on T/known.rs::ways_to_known_goals_are_the_same | 0x1411ece20
ported | f4_ai::combat::ways::search::Search::spot T/known.rs::ways_to_known_goals_are_the_same | 0x14086e710 0x14086e7c0
ported | f4_ai::combat::ways::search::Search::add_start_spot T/known.rs::ways_to_known_goals_are_the_same | 0x1408b6590
ported | f4_ai::combat::ways::search::Search::add_start_spot T/places.rs::who_draws_back_goes_the_same_way | 0x14086a280
ported | f4_ai::combat::ways::search::Search::add_start_spot T/fighting.rs::who_takes_cover_goes_the_same_way | 0x14101bf70
ported | f4_ai::combat::ways::search::Search::add_start_spot T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x1411108b0
ported | f4_ai::combat::ways::search::Search::step_on_old T/known.rs::better_ways_are_the_same | 0x1411e6a60 0x1408b5fd0 0x1408b6130 0x1411e7380 0x1411eba60
ported | f4_ai::combat::ways::search::Search::step_on_old T/places.rs::who_draws_back_goes_the_same_way | 0x140869e70 0x140869d30
ported | f4_ai::combat::ways::search::Search::step_on_old T/fighting.rs::who_takes_cover_goes_the_same_way | 0x14101bc50 0x14101bdf0
ported | f4_ai::combat::ways::search::Search::step_on_old T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x141110580 0x141110720
ported | f4_ai::combat::ways::search::Search::follow_old T/known.rs::better_ways_are_the_same | 0x1411e7d30 0x1411e85b0
ported | f4_ai::combat::ways::search::Search::add_station untested: no search that is ported goes through stations | 0x1411e6ac0
ported | f4_ai::combat::ways::search::Search::add_end T/fighting.rs::who_takes_cover_goes_the_same_way | 0x14101b510 0x14101b890
ported | f4_ai::combat::ways::search::Search::add_end untested: who looks for a place to shoot from adds no ends, and the code is that of who looks for cover | 0x141110020 0x1411102d0
ported | f4_ai::combat::ways::search::Search::find T/known.rs::ways_to_known_goals_are_the_same | 0x1408bddf0
ported | f4_ai::combat::ways::search::Search::find T/places.rs::who_draws_back_goes_the_same_way | 0x14087c9b0
ported | f4_ai::combat::ways::search::Search::find T/fighting.rs::who_takes_cover_goes_the_same_way | 0x141021440
ported | f4_ai::combat::ways::search::Search::is_goal T/known.rs::ways_to_known_goals_are_the_same | 0x1408bc400
ported | f4_ai::combat::ways::search::Search::is_goal T/places.rs::who_draws_back_goes_the_same_way | 0x140876d90
ported | f4_ai::combat::ways::search::Search::is_goal T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x141114680
ported | f4_ai::combat::ways::search::Search::step_to T/known.rs::ways_to_known_goals_are_the_same | 0x1408b82c0 0x1408b8680
ported | f4_ai::combat::ways::search::Search::step_to T/places.rs::who_draws_back_goes_the_same_way | 0x14086de60 0x14086e1e0
ported | f4_ai::combat::ways::search::Search::neighbors T/known.rs::ways_to_known_goals_are_the_same | 0x1408bb3b0
ported | f4_ai::combat::ways::search::Search::neighbors T/places.rs::who_draws_back_goes_the_same_way | 0x140873c80 0x140874740
ported | f4_ai::combat::ways::search::Search::can_cross T/known.rs::ways_to_known_goals_are_the_same | 0x1411ec800
ported | f4_ai::combat::ways::costs::price T/known.rs::ways_to_known_goals_are_the_same | 0x1411ec8d0
ported | f4_ai::combat::ways::search::Found::dig_in_the_middle T/known.rs::ways_to_known_goals_are_the_same | 0x1408be5a0
ported | f4_ai::combat::ways::search::Found::dig_in_the_middle T/places.rs::who_draws_back_goes_the_same_way | 0x14087cee0
ported | f4_ai::combat::ways::search::Found::dig_in_the_middle T/places.rs::who_keeps_away_goes_the_same_way | 0x1411056e0
ported | f4_ai::combat::ways::search::Found::dig_in_the_middle T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x141116640
ported | f4_ai::combat::ways::search::Found::dig_in_the_middle untested: the same code as for the searches that are tested, for others that are not ported | 0x14087cc90 0x141138f10 0x1411836a0 0x1411b8760 0x141238b70
ported | f4_ai::combat::ways::SearchSettings::tunnel_cost T/known.rs::ways_to_known_goals_are_the_same | 0x1409b9eb0
ported | f4_ai::combat::ways::goals::GoTo::judge T/known.rs::ways_to_known_goals_are_the_same | 0x1411ec750 0x1411ec7e0
ported | f4_ai::combat::ways::search::is_blocked untested: nothing stands on the meshes of the tests | 0x1411edd60
ported | f4_ai::combat::ways::finder::Job::search T/places.rs::who_draws_back_goes_the_same_way | 0x14087e0c0
ported | f4_ai::combat::ways::finder::Job::search T/fighting.rs::who_takes_cover_goes_the_same_way | 0x141021eb0 0x1410220a0
ported | f4_ai::combat::ways::finder::Job::search T/places.rs::who_leaves_danger_goes_the_same_way | 0x1410f10a0
ported | f4_ai::combat::ways::finder::Job::search T/places.rs::who_keeps_away_goes_the_same_way | 0x1411059f0
ported | f4_ai::combat::ways::finder::Job::search T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x141116c60
ported | f4_ai::combat::ways::finder::Job::search T/places.rs::who_gets_behind_somebody_goes_the_same_way | 0x141139ab0
ported | f4_ai::combat::ways::areas::Areas::allow T/areas.rs::areas_are_the_same | 0x14086c1f0
ported | f4_ai::combat::ways::areas::Areas::prefer T/areas.rs::areas_are_the_same | 0x14086c350
ported | f4_ai::combat::ways::areas::Areas::add T/areas.rs::areas_are_the_same | 0x1411edee0 0x1411ee140
ported | f4_ai::combat::ways::areas::Areas::add_from T/areas.rs::areas_are_the_same | 0x1411edfd0
ported | f4_ai::combat::ways::areas::Areas::remove T/areas.rs::areas_are_the_same | 0x1411ee260
ported | f4_ai::combat::ways::Request::new T/areas.rs::new_requests_have_the_same_limits | 0x1411ed6e0
ported | f4_ai::combat::ways::kinds::KeepAway::judge T/places.rs::who_keeps_away_goes_the_same_way | 0x1411fab70
ported | f4_ai::combat::ways::kinds::KeepAway::rest T/places.rs::who_keeps_away_goes_the_same_way | 0x1411fabc0
ported | f4_ai::combat::ways::kinds::DrawBack::judge T/places.rs::who_draws_back_goes_the_same_way | 0x140876b80
ported | f4_ai::combat::ways::kinds::KeepHeading::price T/places.rs::who_draws_back_goes_the_same_way | 0x1408535e0
ported | f4_ai::combat::ways::kinds::GetBehind::judge T/places.rs::who_gets_behind_somebody_goes_the_same_way | 0x141134590
ported | f4_ai::combat::ways::shooting::Shoot::judge T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x141114140
ported | f4_ai::combat::ways::shooting::Shooter::direction_of T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x1411085c0
ported | f4_ai::combat::ways::shooting::Shoot::rest T/fighting.rs::who_wants_to_shoot_goes_the_same_way | 0x1411081f0
ported | f4_ai::combat::ways::shooting::TakeCover::judge T/fighting.rs::who_takes_cover_goes_the_same_way | 0x141011fe0
ported | f4_ai::combat::ways::shooting::TakeCover::rest_at_end T/fighting.rs::who_takes_cover_goes_the_same_way | 0x141012140
ported | f4_ai::combat::ways::shooting::TakeCover::rest T/fighting.rs::who_takes_cover_goes_the_same_way | 0x141012220
dropped | makes the builder for a class of requests; here each kind is a function of its own | 0x1408570e0 0x1408571e0 0x141016050 0x1411f1250 0x1411eec70 0x1411eec80 0x1411f5560 0x1411f4b00 0x1411edd20 0x1411edd30 0x1411ef000 0x14101d310 0x14101df10 0x14086d4a0 0x140870860 0x140870940
dropped | asks Havok for rays and waits for them; here the answer comes from an OffMeshes | 0x1411e2b00 0x1411e2d20 0x1411e2f40 0x1411e34f0 0x1411eb700
dropped | a step of a builder that waits for rays; here nobody waits | 0x1411e4690
dropped | a destructor; Rust makes it | 0x1411e36f0
dropped | does nothing | 0x1411eda40 0x1411eda50 0x1411eda30 0x1411edad0
dropped | a number for a class; here it is a type | 0x1408722d0 0x1411ee5d0 0x1411ee720 0x1411eed80 0x1411ed550 0x1411efd50 0x1411af640 0x1411af750 0x1411af860 0x14101e2d0 0x14109ea90 0x14114a5a0 0x141112a60 0x14112fae0 0x14112fbf0 0x14112fd00 0x1411d1f00 0x1410ed720 0x141102890 0x141224e10 0x140871e00 0x140871f10 0x1408764c0 0x14117d020 0x14117d130
dropped | registers a class by its number; here it is a type | 0x142ac0930 0x142ac07e0 0x142ac0850 0x142ac09a0 0x142ac08c0
dropped | a constructor or a copy of a list; here derived | 0x1408b3020 0x1408b7150
dropped | sets a field or adds to a list; fields of a request are public | 0x1411edb70 0x1408be970 0x1411ede10 0x1411ede50
dropped | asks a path for the speed; here it is an argument | 0x1411edc50
dropped | makes a request with a list of goals; here the goals are an argument | 0x1411f2280
dropped | copies a request; here derived | 0x1411edc80 0x1411eecc0 0x1411ab7b0 0x1411ab810 0x14101cc50 0x14109d600 0x1411111a0 0x14112bd60 0x14112be70 0x14086cf70 0x14086cfc0 0x14117a510 0x14117a5a0 0x1411cf330 0x1410eb9f0 0x141101310 0x14121da60
dropped | finds the part of a search by the number of its class; here it is an argument | 0x14119f5c0 0x14119f630 0x14119f6a0 0x14111f9c0 0x14111fa30 0x14111faa0 0x14111fcd0 0x14111fd40 0x1411f13b0 0x1411afbb0 0x1411afcb0 0x1411afdb0 0x1410161a0 0x141016240 0x14101e700 0x141098250 0x14109ecb0 0x141142180 0x14114a7d0 0x141200bb0 0x14110bc80 0x141112be0 0x1411300b0 0x1411301b0 0x1411302b0 0x141133f00 0x141134000 0x1408597b0 0x140859820 0x14085a180 0x14085a1f0 0x1411d2190 0x1411722f0 0x141172360 0x1411c8510 0x1410e6fb0 0x1410ed930 0x1410fe480 0x141102ad0 0x141225320 0x140872650 0x140872750 0x1408757d0 0x1408758d0 0x1408b1b20 0x1408b9530 0x1408bbf10 0x14117d360 0x14117d460
dropped | makes the object of a search for its classes; here a Purpose and a Manner are arguments | 0x1411a1cf0 0x1411a1f90 0x1411a2110 0x141121e30 0x141121f00 0x141122000 0x1411220e0 0x1411221a0 0x141122290 0x14110d2c0 0x1411f1f20 0x1411f2020 0x1411abfc0 0x141099b20 0x141099a60 0x1410feaa0 0x1410e8190 0x1411a1de0 0x1411a1eb0 0x1411a2050 0x1412090d0 0x141018430 0x1410184f0 0x141111400 0x141174450 0x14112c4b0 0x14085ea20 0x14085ec00 0x141208ff0 0x14085eb20 0x14085ecf0 0x14086d4c0 0x14086d5d0 0x1411741e0 0x1411742b0 0x141174370 0x14117abb0 0x1410e80f0 0x1410fe9d0 0x1411013c0 0x14121fa30 0x1408b27b0 0x1408b2910 0x1408b7720 0x1408b29c0
dropped | a constructor for a request with its purpose; here that is an argument | 0x1411a3300 0x1411a3430 0x1411a34a0 0x1411a3530 0x1411a35f0 0x14120db90 0x14120dc00 0x141123d60 0x141123e10 0x141123ff0 0x1410187c0 0x141099fb0 0x14110db10 0x14110db80 0x14085ff60 0x140860030 0x1408600c0 0x1411751c0 0x141175250 0x1411752d0 0x1411caaf0 0x1410e8690 0x1410ff320 0x1410ff3b0
dropped | gives a field of a search; here it is an argument | 0x1408bcdc0
ported | f4_ai::combat::ways::search::Search::way_to T/known.rs::ways_to_known_goals_are_the_same | 0x140859f80
ported | f4_ai::combat::ways::search::Search::run T/known.rs::ways_to_known_goals_are_the_same | 0x14085aeb0 0x14086bb70
ported | f4_ai::combat::ways::search::Search::begin T/known.rs::ways_to_known_goals_are_the_same | 0x14086baf0
ported | f4_ai::combat::ways::search::Search::add T/known.rs::ways_to_known_goals_are_the_same | 0x140869890
ported | f4_navigation::queue::Queue::push T/known.rs::ways_to_known_goals_are_the_same | 0x140869810
ported | f4_ai::combat::ways::search::Search::add_start_spot untested: the same code as for the searches that are tested, for one whose purpose is not ported yet | 0x1411aa040 0x1411aa380
ported | f4_ai::combat::ways::search::Search::step_on_old untested: the same code as for the searches that are tested, for one whose purpose is not ported yet | 0x1411a9a70 0x1411a9c10
ported | f4_ai::combat::ways::search::Search::add_end untested: the same code as for the searches that are tested, for one whose purpose is not ported yet | 0x1411a88a0 0x1411a8b50
ported | f4_ai::combat::ways::search::Search::find untested: the same code as for the searches that are tested, for one whose purpose is not ported yet | 0x1410a1780 0x1411b7730 0x1412385f0
ported | f4_ai::combat::ways::search::Search::is_goal untested: the same code as for the searches that are tested, for one whose purpose is not ported yet | 0x1410a0270 0x1411b3ee0 0x1411b4080 0x1411d3cc0
ported | f4_ai::combat::ways::finder::Job::search untested: the same code as for the searches that are tested, for one whose purpose is not ported yet | 0x1410a2550 0x141183d60 0x141183e10 0x1411b9040 0x1411d6650 0x1412397a0
```
