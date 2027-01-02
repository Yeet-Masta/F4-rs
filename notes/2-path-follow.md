# 2-path-follow: follow a path (N2, slice 21 of 2-map-rest)

No new dependency, and no shared type is changed. `f4_navigation::follow` stands on `2-path-builder` (`Path`, `PathPoint`, `Spline`) and `2-walk-speeds` (`Plan`, `choice::Path`, `choice::path_start`).

## What is there

Somebody has a `Task` (where to, how fast, what to do with animations) and a `Course` (the path that was found). In each frame they say in a `Wish` which way and how fast they want to go, where they look, and how far the goal and the next action are. `Wish::plan` makes the `Plan` of `2-walk-speeds` out of that. Nothing here moves anybody.

| File | What |
|---|---|
| `follow.rs` | `Task`, `Course`, `Wish`, `Event`, `Now`; what the world (`Around`) and the animations (`PathAnimations`) have to answer |
| `follow/walker.rs`, `walker/ends.rs`, `walker/queries.rs` | `Follower`: who walks, swims or floats. Begins with an animation or by turning, follows, turns on the way if they go wrong, does what points say, cuts corners, ends with an animation or by turning. And all that others ask about it, among it `choice::Path` |
| `follow/flyer.rs`, `follow/arc.rs` | `Flyer`: flies through several points at once, on Bézier curves |
| `follow/traveler.rs` | `Traveler`: who follows a path where nothing is loaded, and is put from place to place |
| `follow/track.rs` | The path as a curve: places and directions on it, the closest one, lengths, how sharp it turns |
| `follow/gait.rs` | Where to go for who is beside the path |
| `follow/facing.rs` | `FaceTarget`: what somebody has to look at, and whether they do |
| `follow/shortcut.rs` | The search for a later point that one can go to directly |
| `follow/listeners.rs` | Who waits for the answer to a request for a path |
| `follow/seen.rs` | Somebody without the correction of an animation, for who chooses the next animation or looks at the path |
| `follow/saved.rs` | What saves keep of each |

**How a frame goes.** `Follower::next` gives `Steps`: the wish, how far to move somebody beside their walk (`drift`), and events. Jumps, doors and being put elsewhere are only events: who gets them has to act. `Follower::animation_ended` has to be called when the animation is over that `PathAnimations::begin` began. `needs_path` says when a new path is needed.

**What others have to give:**

| Trait or type | Asks | Who can answer |
|---|---|---|
| `Around` | On which mesh somebody is; whether others are close, and when they would hit them; from how far a door opens, and its heading; whether a ball can fly from one place to another | `2-avoid` for the others, the world for doors, physics for the ball (radius of the task, the filter of the actor) |
| `PathAnimations` | All of `choice::Animations`; the best animation along a path, without playing it; play one; how fast to go so that the right foot is down; what an animation from a save does | `2-idles`, `2-graph-clips` |
| `traveler::Places` | The cell around a position, and whether two places are close | `f4-world` |
| `saved::PathArchive` | Tasks, paths and animations in a save | `f4-save`, with slice 25, which has the formats of requests and paths |
| `Now`, `Viewer` | Plain values | Who runs the controller |

`PathAnimations::along_path` is the first half of `walk::choice::play_transition_on_path`: up to the point where it plays. That function should be cut in two there, and the first half be public. Then this method can have it as its default. `choice.rs` is not this task's.

## Proof (C1)

`crates/f4-oracle/tests/path_follow/`, run as `--test path_follow`: 11 tests, 24 s in debug for the longest. Profiles `exe` and `plugins`; the executable and `Fallout4.esm` are read.

The game's own agents, states, curves and formulas run. Stand-ins are the body, the world around it, which animations there are, and the streams of saves. In **each frame** these are the same: everything that a save keeps of the agent (stage, place on the path, next action and its speed, turns, glides, shortcut and so on), the wish, the drift, the events, what animations were asked for and told, and more than 25 answers to others.

| Test | Compared | Usual run | Full run |
|---|---|---|---|
| `walks_along_paths_are_the_same` | Made-up paths, bodies, tasks, doors and jumps, up to 250 frames each; a quarter with other settings. Now and then both are saved and read again, stopped, told to go on or to forget the path | 1,500 walks | 40,000 |
| `walks_in_cells_are_the_same` | The same on paths that `PathBuilder` finds on the meshes of the game's own cells | 20 places | 5,006 paths with 48,867 points |
| `walks_have_all_stages` | That all 16 stages that one can see were seen | 1,500 walks | the same |
| `flights_are_the_same`, `flights_in_cells_are_the_same` | Like the walks | 400 flights | 20,000, and 200 places |
| `travels_are_the_same` | Two worlds and a cell inside, with doors | 3,000 | 100,000 |
| `places_on_paths_are_the_same` | All of `Track` | 6,000 | 100,000 |
| `arcs_are_the_same`, `things_are_looked_at_…`, `corrections_are_left_out_…`, `answers_about_paths_…` | Formulas, and the list of listeners | 256 to 20,000 | up to 1,000,000 |

`F4_ALL_FOLLOWERS=1` makes the full run. It was done in release, and all of it was the same.

Results are the same **bit for bit**, but for directions that come from a rotation as a matrix: the original has another formula for sines there, as `2-walk-speeds` found. The tolerance stands beside its reason in each test.

One more thing follows from that. Where a path goes back over itself, one place has two marks, and the last bit decides which animation begins. A walk ends there if, and only if, a shift of 0.0001 units changes the closest mark. That was so in none of the 1,500 walks of `walks_have_all_stages`, which fails if it is so in more than one of 200.

16 tests in `f4-navigation` need no game.

**49 planted errors**, one at a time: 43 were found at once. Six were missed, and all are found since the tests were sharpened: a way that ends exactly at a point, flying on from right beside a stop, looking at something right before the eyes, going on while an animation plays at the end, a target that has turned by 30 degrees, and a goal that is 15 degrees off the path. The first of these showed a mistake of mine, too: squares were added up in another order.

## Where the C++ is not what the machine code does, or misleads

- How far somebody is from a post is measured to the post, and not to the place on the path.
- `MovementStateTweener` asks for two different rotations: the whole one for how somebody stands, and only the one to the side for the rest. The C++ names both `GetTransform`.
- The goal's distance is counted from the place on the path, and not from the walker.
- `StartMovingTowardsGoal` takes the next place with something to do, and not the edge of the goal.
- Stage 5 (an empty one) is in saves, but nobody ever gets to it.

## Decisions

- **Three structs, not agents.** What walks, what flies and who is not seen share only the path, the task and the events.
- **A place on a path is a `Mark`**: the number of a point and the part of the curve behind it, as in the original and in saves. Distances along the path are asked for.
- **Jumps and doors are events** with the number of the point. `Event::Approaches` tells a door that somebody comes, so that it can open.
- **The same function writes and reads a save**, as in `walk::saved`. In a correction that only says how much further to go, the original writes six vectors that it never sets and never reads. Ours writes how the animation moves there.
- `visit_number` is there twice, as that of `walk::saved` is not public. `spline::point_at_distance` is now a case of `Track::at_distance` and could use it. Both files are not this task's.
- Settings of 0 for `iFindMaxSpeedMinIterationCount` and `fFindMaxSpeedMinParamIncrementPercent` let the original search forever. Here the path counts as straight then.

## Rows for CHANGES.md

- Who cuts the last corner of a path, and is behind the last point that they could go to, looks for the point with the number -1, and the game crashes. Here the shortcut ends, and they stop or turn as at any end. *Locked* in the sense of HANDOFF.md: nobody wants the crash.
- An arc that is measured at one place only, and one on which something is before the beginning, read beyond the list in the original. Neither happens with the game's own settings. Here both give the first point.

Found and kept, as walking is *feel* and nobody has compared it on a screen yet:

- "Halfway" to the next thing to do is a fifth of the sum of both places.
- The animation that starts a path gets a pace for a speed, so nearly every animation counts as too fast for a short path.
- An animation for the end that is longer than the path makes somebody stop right away.
- How long the way to stop is for that animation follows from how fast somebody gets *faster*.
- Who travels unseen and has more than one stop ahead counts the way behind them, and not the one ahead. They can arrive too early, or go on beyond the goal. Who begins exactly at a door never goes through it.
- Who will be exactly at a point in some seconds is said to be at the end of the path.
- While an animation is corrected, the direction of somebody's walk is turned further by the correction, and not back.
- Something that flies to a goal where it stops goes at a tenth of its slowest usual speed for the last 400 units.

## Not tested

- Anything in the running game, and how it looks.
- With real animations, doors and others: the tests make them up. The points of real paths are from the cells, but doors and jumps are put on them at random, as no door leads out of the cells there.
- `Wish::plan` against the game, as the planner's arbiter that does this is slice 22. A test without the game walks around a corner with it and `Steering`.
- Versions of saves before 33: the branches for 22 and 28 were read, and not run.
- `Around::look_along` and `sight`: the ray itself is the physics'.

## Slices that should follow

1. **The parts of a walker** (slice 22): runs `Follower`, `Flyer` or `Traveler` and then `Steering`, gives `Now`, and carries out events.
2. **Who asks for paths** (slice 25): makes `Course`, asks `needs_path` and `may_start_anywhere`, tells `Listeners`, and writes requests and paths into saves.
3. `PathAnimations` on top of `2-idles` and `2-graph-clips`.

## Ledger

All 291 open rows of the slice and the two that `2-walk-speeds` left: 169 ported, 97 dropped, 27 generated. None says `untested:`.

- The kinds have numbers in saves: 12 is a `Flyer`, 13 a `Follower`, 14 a `Traveler`. The table of these is slice 22.
- **Dropped** are functions that name a kind of walker or sign it up, the answers of an interface that nobody has, and what does nothing. Each was read.
- **Generated** are destructors, constructors that only set zeros, and the start of constants.
- 31 more functions are ported and tested: the curves of `BSPathingSolution`, `BSPathingSpline` and `BSBezierCurve`. They are in files of other slices, so their rows are **still `todo`**. The commands for them are at the end.

The marks, where `f::` is `f4_navigation::follow::`, `w::` is `f4_navigation::walk::` and `T/` is `crates/f4-oracle/tests/path_follow/`:

```text
ported | f::listeners::Listeners::default T/listeners.rs::answers_about_paths_are_the_same | 0x1425329c0
ported | f::listeners::Listeners::add T/listeners.rs::answers_about_paths_are_the_same | 0x142532b80
ported | f::listeners::Listeners::answer T/listeners.rs::answers_about_paths_are_the_same | 0x142532d60
generated |  | 0x142532a80
ported | w::saved::Saved::visit T/walker.rs::walks_along_paths_are_the_same | 0x1425345b0 0x142534630
dropped | nothing to look at is a None | 0x1425346c0
ported | f::facing::FaceTarget::angles T/facing.rs::things_are_looked_at_in_the_same_way | 0x1425346d0
ported | f::facing::FaceTarget::angles_from T/facing.rs::things_are_looked_at_in_the_same_way | 0x142534790
ported | f::facing::FaceTarget::is_met T/facing.rs::things_are_looked_at_in_the_same_way | 0x142534a00
generated |  | 0x142567810 0x1425678e0
dropped | its fields are arguments here | 0x142567850
dropped | does nothing | 0x142567920 0x142567930 0x142503ac0 0x1425051c0 0x142507b20 0x1425407e0 0x1425428a0 0x1425428b0 0x142542a80 0x142542c60 0x14250c260
ported | f::gait::length_to T/walker.rs::walks_along_paths_are_the_same | 0x142567960 0x14250ae30
dropped | the answer of who follows no path; each kind of follower is a type here, which has only the questions that it can answer | 0x142503af0 0x142503b00 0x142503b10 0x142503b20 0x142503b30 0x142503b40 0x142503b50 0x142503b60 0x142503b70 0x142503b80 0x142503b90 0x142503ba0 0x142503bb0 0x142503bc0 0x142503bd0 0x142503c00 0x142503c10 0x142503c20 0x142540840 0x142540850 0x1425409f0 0x142542df0 0x142542f50 0x142542f60
ported | f::walker::Follower::is_at T/walker.rs::walks_along_paths_are_the_same | 0x142503c90
ported | f::walker::Follower::is_at_goal T/walker.rs::walks_along_paths_are_the_same | 0x142503e40
ported | f::walker::Follower::glide T/walker.rs::walks_along_paths_are_the_same | 0x142504080
ported | f::saved::Follower::visit T/walker.rs::walks_along_paths_are_the_same | 0x142503da0 0x142503dc0 0x142503ff0 0x142504010 0x142507150 0x142507460 0x142567eb0 0x142567f20
ported | f::walker::Follower::default T/walker.rs::walks_along_paths_are_the_same | 0x1425040b0
generated |  | 0x142504300 0x14250b590 0x14250b770 0x14250c270
dropped | only names the kind of walker; each is a type of its own here | 0x142504590 0x142504940 0x1425049a0 0x142504a00 0x142504a20 0x142504a40 0x1425059c0 0x142507a20 0x14253fe10 0x14253ff90 0x14253fff0 0x142540050 0x142540070 0x142540090 0x142540530 0x142542860 0x142542960 0x1425429c0 0x142542a20 0x142542a40 0x142542a60 0x14254e7a0 0x14254e800 0x14254e860 0x14254e880 0x14254d770 0x14254d7d0 0x14254d830 0x14254d850
dropped | a walker gets its surroundings as arguments; there is no list in which parts are found by name | 0x1425048a0 0x1425048f0 0x14253fe60 0x14253fee0 0x1425428c0 0x142542910 0x14254e890 0x14254e900 0x14254d860 0x14254d8d0
ported | f::walker::Follower::resume T/walker.rs::walks_along_paths_are_the_same | 0x1425045f0
ported | f::walker::Follower::enter T/walker.rs::walks_along_paths_are_the_same | 0x142504810
ported | f::walker::Follower::next T/walker.rs::walks_along_paths_are_the_same | 0x142504a60 0x1425059e0
ported | f::walker::Follower::set_path T/walker.rs::walks_along_paths_are_the_same | 0x1425051d0
ported | f::walker::queries::Follower::needs_path T/walker.rs::walks_along_paths_are_the_same | 0x1425056d0
ported | f::walker::queries::may_start_anywhere T/walker.rs::walks_along_paths_are_the_same | 0x142505820 0x14250a1c0
ported | f::walker::Follower::clear_path T/walker.rs::walks_along_paths_are_the_same | 0x142505860
ported | f::walker::queries::Follower::has_arrived T/walker.rs::walks_along_paths_are_the_same | 0x142505a30
ported | f::walker::queries::Follower::was_interrupted T/walker.rs::walks_along_paths_are_the_same | 0x142505ab0
ported | f::walker::queries::Follower::spot T/walker.rs::walks_along_paths_are_the_same | 0x142505b00
ported | f::walker::queries::Follower::is_busy T/walker.rs::walks_along_paths_are_the_same | 0x142505b10
ported | f::walker::queries::Follower::is_walking T/walker.rs::walks_along_paths_are_the_same | 0x142505b70
dropped | gives a counted pointer to what the follower has; who asks gets a reference | 0x142505bd0 0x142505c60 0x142540900 0x142540990 0x142542e60 0x142542ef0
ported | f::walker::ends::Follower::goal T/walker.rs::walks_along_paths_are_the_same | 0x142505cd0
ported | f::walker::ends::Follower::looks_at_goal T/walker.rs::walks_along_paths_are_the_same | 0x142505e40
ported | f::walker::queries::Follower::after_seconds T/walker.rs::walks_along_paths_are_the_same | 0x142505f20 0x142505ff0
ported | f::walker::queries::Follower::fastest_through_curves T/walker.rs::walks_along_paths_are_the_same | 0x1425060d0
ported | f::walker::queries::Walked::after T/walker.rs::walks_along_paths_are_the_same | 0x142506460 0x142506540
ported | f::walker::queries::Walked::closest T/walker.rs::walks_along_paths_are_the_same | 0x142506640
ported | f::walker::queries::Follower::goal_distance T/walker.rs::walks_along_paths_are_the_same | 0x142506780 0x14250a360
ported | f::walker::ends::Follower::stop_distance T/walker.rs::walks_along_paths_are_the_same | 0x142506830
ported | f::walker::queries::Follower::stop_place T/walker.rs::walks_along_paths_are_the_same | 0x1425068d0
ported | f::walker::queries::Follower::distance_to T/walker.rs::walks_along_paths_are_the_same | 0x1425069b0
ported | f::walker::queries::Follower::next_action T/walker.rs::walks_along_paths_are_the_same | 0x142506a20
ported | f::walker::queries::Follower::ahead T/walker.rs::walks_along_paths_are_the_same | 0x142506b10
ported | f::walker::queries::Walked::direction T/walker.rs::walks_along_paths_are_the_same | 0x142506c60
ported | f::walker::queries::Follower::points_left T/walker.rs::walks_along_paths_are_the_same | 0x142506d10
ported | f::walker::queries::Follower::points_around T/walker.rs::walks_along_paths_are_the_same | 0x142506d40 0x142506de0
ported | f::walker::queries::Walked::turn_in_place T/walker.rs::walks_along_paths_are_the_same | 0x142506e80
ported | f::walker::queries::Follower::stop_walking T/walker.rs::walks_along_paths_are_the_same | 0x142506f30
ported | f::saved::Follower::restore T/walker.rs::walks_along_paths_are_the_same | 0x142507940 0x142568a00
ported | f::walker::queries::Follower::slow_for_curves T/walker.rs::walks_along_paths_are_the_same | 0x142507a40
ported | f::walker::queries::Follower::go_on_from T/walker.rs::walks_along_paths_are_the_same | 0x142507b30
ported | f::walker::ends::Follower::turn_at_goal T/walker.rs::walks_along_paths_are_the_same | 0x142507bc0
ported | f::walker::ends::Follower::walk_on T/walker.rs::walks_along_paths_are_the_same | 0x142507c50 0x142568190
ported | f::walker::ends::Follower::walk_to_next T/walker.rs::walks_along_paths_are_the_same | 0x142507da0
ported | f::walker::ends::Follower::walk_to_goal T/walker.rs::walks_along_paths_are_the_same | 0x142507e30
ported | f::walker::ends::Follower::walk_to_mark T/walker.rs::walks_along_paths_are_the_same | 0x142568230 0x1425682d0
ported | f::walker::Follower::arrive T/walker.rs::walks_along_paths_are_the_same | 0x142508040
ported | f::walker::Follower::halt T/walker.rs::walks_along_paths_are_the_same | 0x1425080a0 0x142508a90 0x142508ae0 0x142569060 0x142569080
ported | f::walker::Follower::play_start T/walker.rs::walks_along_paths_are_the_same | 0x1425080f0
ported | f::walker::ends::Follower::can_end_with_animation T/walker.rs::walks_along_paths_are_the_same | 0x142508190
ported | f::walker::ends::Follower::play_end T/walker.rs::walks_along_paths_are_the_same | 0x142508470
ported | f::walker::Follower::turn_to_path T/walker.rs::walks_along_paths_are_the_same | 0x142508810 0x142569fd0
ported | f::walker::Follower::turn_back T/walker.rs::walks_along_paths_are_the_same | 0x142508960
ported | f::walker::Follower::walk_after_turn T/walker.rs::walks_along_paths_are_the_same | 0x142508b70
ported | f::walker::ends::Follower::choose_end T/walker.rs::walks_along_paths_are_the_same | 0x142508bc0
ported | f::walker::ends::Follower::choose_start T/walker.rs::walks_along_paths_are_the_same | 0x1425098c0
ported | f::walker::Follower::has_to_turn T/walker.rs::walks_along_paths_are_the_same | 0x142509c80
ported | f::walker::ends::Follower::turns_at_goal T/walker.rs::walks_along_paths_are_the_same | 0x14250a100
ported | f::walker::ends::Follower::edge_of_goal T/walker.rs::walks_along_paths_are_the_same | 0x14250a4e0
ported | f::walker::ends::Follower::end_pace T/walker.rs::walks_along_paths_are_the_same | 0x14250a6e0
ported | f::walker::ends::Follower::prepare_action T/walker.rs::walks_along_paths_are_the_same | 0x14250a7b0
ported | f::walker::Follower::act T/walker.rs::walks_along_paths_are_the_same | 0x14250a940
ported | f::walker::Follower::animation_ended T/walker.rs::walks_along_paths_are_the_same | 0x14250aad0 0x142567df0
dropped | counts the references to what is a value here | 0x14250aae0 0x14250aaf0
ported | f::walker::ends::Follower::goal_target T/walker.rs::walks_along_paths_are_the_same | 0x14250ab50
ported | f::walker::Follower::find_next_action T/walker.rs::walks_along_paths_are_the_same | 0x14250acf0
ported | f::walker::Follower::forget_animation T/walker.rs::walks_along_paths_are_the_same | 0x14250add0
ported | f::walker::Follower::remember_direction T/walker.rs::walks_along_paths_are_the_same | 0x14250aeb0
dropped | an enum takes its place | 0x14250b3d0
ported | f::saved::Until::visit T/walker.rs::walks_along_paths_are_the_same | 0x14250c0e0 0x14250c100
ported | f::flyer::Flyer T/flyer.rs::flights_are_the_same | 0x14253fb90
generated |  | 0x14253fca0
dropped | keeps the number of who is moved, which nothing reads | 0x14253ff60
ported | f::flyer::Flyer::look_at T/flyer.rs::flights_are_the_same | 0x1425400b0 0x1425400d0
dropped | gives what look_at got; nothing here asks for it by an interface | 0x142540160
dropped | always false | 0x1425401b0
dropped | never needs another path | 0x142540440
ported | f::flyer::Flyer::next T/flyer.rs::flights_are_the_same | 0x1425401c0 0x142541490
ported | f::flyer::Flyer::jump_ahead T/flyer.rs::flights_are_the_same | 0x142540230 0x1425419e0
ported | f::flyer::Flyer::set_path T/flyer.rs::flights_are_the_same | 0x142540250
ported | f::flyer::Flyer::clear_path T/flyer.rs::flights_are_the_same | 0x142540450
ported | f::flyer::Flyer::speed T/flyer.rs::flights_are_the_same | 0x142540550
ported | f::flyer::Flyer::has_arrived T/flyer.rs::flights_are_the_same | 0x1425407f0
ported | f::flyer::Flyer::is_busy T/flyer.rs::flights_are_the_same | 0x142540860
ported | f::flyer::Flyer::is_flying T/flyer.rs::flights_are_the_same | 0x1425408b0
ported | f::flyer::Flyer::after_seconds T/flyer.rs::flights_are_the_same | 0x142540a00 0x142540b00
ported | f::flyer::Flyer::goal_distance T/flyer.rs::flights_are_the_same | 0x142540c30
ported | f::flyer::Flyer::last_point T/flyer.rs::flights_are_the_same | 0x142540c70
ported | f::saved::Flyer::visit T/flyer.rs::flights_are_the_same | 0x142540e80 0x142540f30
ported | f::flyer::Flyer::looks_early T/flyer.rs::flights_are_the_same | 0x142541070
ported | f::flyer::Flyer::next_arc T/flyer.rs::flights_are_the_same | 0x142541180
ported | f::flyer::is_same_heading T/flyer.rs::flights_are_the_same | 0x142541e70
ported | w::saved::Saved::visit T/flyer.rs::flights_are_the_same | 0x142541f40 0x142541ff0
ported | f::traveler::Traveler T/traveler.rs::travels_are_the_same | 0x1425426b0
generated |  | 0x142542720
ported | f::traveler::Traveler::next T/traveler.rs::travels_are_the_same | 0x142542a90 0x142543110
ported | f::traveler::Traveler::set_path T/traveler.rs::travels_are_the_same | 0x142542ae0
ported | f::traveler::Traveler::needs_path T/traveler.rs::travels_are_the_same | 0x142542c00
ported | f::traveler::Traveler::clear_path T/traveler.rs::travels_are_the_same | 0x142542c70
ported | f::traveler::Traveler::has_arrived T/traveler.rs::travels_are_the_same | 0x142542d50
ported | f::traveler::Traveler::was_interrupted T/traveler.rs::travels_are_the_same | 0x142542da0
ported | f::traveler::Traveler::is_busy T/traveler.rs::travels_are_the_same | 0x142542e00 0x142542e50
ported | f::traveler::Traveler::stop T/traveler.rs::travels_are_the_same | 0x142542f70
ported | f::saved::Traveler::visit T/traveler.rs::travels_are_the_same | 0x142543040 0x142543090
generated |  | 0x142b3ae00 0x142b3ae20 0x142b3ae40 0x142b3d130 0x142b3d1b0 0x142b3d680 0x142b3f0c0 0x142b3ef00 0x142b40790
generated |  | 0x14254e700 0x14254d6d0
dropped | gives back the body; who asks has it | 0x14254e970 0x14254d940 0x14254ee10 0x14254ee30 0x14254df90 0x14254dfb0
ported | f::seen::on_path T/seen.rs::corrections_are_left_out_in_the_same_way | 0x14254e980 0x14254ea40 0x14254ec30 0x14254ee50 0x14254ef50
ported | f::seen::uncorrected T/seen.rs::corrections_are_left_out_in_the_same_way | 0x14254d950 0x14254dc00 0x14254ddb0 0x14254dfd0 0x14254e0c0
ported | f::saved::Follower::visit_choice T/walker.rs::walks_along_paths_are_the_same | 0x142567a40 0x142567ab0 0x1424f4530 0x1424f4570
generated |  | 0x142567b20 0x142567b50 0x1425680a0 0x142568110 0x142568fe0 0x1425693f0 0x142569f40
ported | f::walker::Follower::begin_animation T/walker.rs::walks_along_paths_are_the_same | 0x142567bd0 0x142567c00
ported | f::walker::Follower::play T/walker.rs::walks_along_paths_are_the_same | 0x142567e30
ported | f::walker::Follower::walk T/walker.rs::walks_along_paths_are_the_same | 0x1425682e0
ported | w::saved::Saved::visit T/walker.rs::walks_along_paths_are_the_same | 0x142568850 0x142568910 0x142569210 0x142569290 0x142569840 0x142569890 0x14256a1e0 0x14256a1f0
ported | f::gait::direction T/walker.rs::walks_along_paths_are_the_same | 0x142568aa0
ported | f::walker::queries::Walked::direction_after T/walker.rs::walks_along_paths_are_the_same | 0x142568cd0
ported | f::gait::heading T/walker.rs::walks_along_paths_are_the_same | 0x142568d30
ported | f::walker::Follower::glide T/walker.rs::walks_along_paths_are_the_same | 0x142569090
ported | f::shortcut::Shortcut::default T/walker.rs::walks_along_paths_are_the_same | 0x1425693a0
ported | f::shortcut::Shortcut::new T/walker.rs::walks_along_paths_are_the_same | 0x1425694f0
ported | f::walker::Follower::cut_corner T/walker.rs::walks_along_paths_are_the_same | 0x142569550
ported | f::shortcut::Shortcut::look T/walker.rs::walks_along_paths_are_the_same | 0x1425698e0
dropped | asks the physics whether a ball can fly somewhere; `follow::Around` asks for that, and who has the world answers | 0x142569b40 0x142569df0
ported | f::walker::Follower::turn T/walker.rs::walks_along_paths_are_the_same | 0x14256a000
```

Not run yet, for the 31 functions of other slices:

```text
ported | f::track::Track::length_between T/track.rs::places_on_paths_are_the_same | 0x14249d410
ported | f::track::Track::closest T/track.rs::places_on_paths_are_the_same | 0x14249e350 0x14249e380 0x1424a0c20
ported | f::track::closest_on_curve T/track.rs::places_on_paths_are_the_same | 0x1424a0f20
ported | f::track::Track::after_walking T/track.rs::places_on_paths_are_the_same | 0x14249e9d0
ported | f::track::Track::sharpest_turn T/track.rs::places_on_paths_are_the_same | 0x14249f6e0 0x1424a2490
ported | f::track::Track::turn_radius T/track.rs::places_on_paths_are_the_same | 0x14249e220 0x1424d6370
ported | f::track::about_length T/track.rs::places_on_paths_are_the_same | 0x1424d6570
ported | f::track::find_on_curve T/track.rs::places_on_paths_are_the_same | 0x1424d6210
ported | f::track::Track::fastest_to T/walker.rs::walks_along_paths_are_the_same | 0x14249f470
ported | f::track::Track::edge_of T/walker.rs::walks_along_paths_are_the_same | 0x14249e010 0x1424a16b0 0x1424a1f60
ported | f::Course::is_valid T/traveler.rs::travels_are_the_same | 0x14249ca00
ported | f::track::distance_from_post_squared T/walker.rs::walks_along_paths_are_the_same | 0x1424c9680
ported | f::traveler::closest T/traveler.rs::travels_are_the_same | 0x14249e3b0
ported | f::traveler::passed T/traveler.rs::travels_are_the_same | 0x14249e930
ported | f::traveler::length_of T/traveler.rs::travels_are_the_same | 0x14249cbd0
ported | f::traveler::length_from T/traveler.rs::travels_are_the_same | 0x14249ccb0
ported | f::traveler::Trip::place_at T/traveler.rs::travels_are_the_same | 0x14249ecd0
ported | f::arc::FlightArc::new T/flyer.rs::arcs_are_the_same | 0x141cf7ae0 0x141cf8440
ported | f::arc::FlightArc T/flyer.rs::arcs_are_the_same | 0x141cf7a60
ported | f::arc::FlightArc::at T/flyer.rs::arcs_are_the_same | 0x141cf7b50
ported | f::arc::weight T/flyer.rs::arcs_are_the_same | 0x141cf8220
ported | f::arc::FlightArc::position T/flyer.rs::arcs_are_the_same | 0x141cf7c40
ported | f::arc::FlightArc::way T/flyer.rs::arcs_are_the_same | 0x141cf7e00
ported | f::arc::FlightArc::length T/flyer.rs::arcs_are_the_same | 0x141cf7ea0
```
