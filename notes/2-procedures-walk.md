# 2-procedures-walk: follow, escort, patrol, wander, pursue

Slice 25 of `notes/2-ai-map.md`, and the points of patrols from slice 31, which nothing else needs. No new dependency.
It contains `claude/2-path-follow`, whose `Task`, tracks and speeds it uses.

## What is done

All of it is in `f4_ai::packages::tree::walk`. Each procedure is a struct that holds what somebody remembers, with `go_on` for a frame, `stop` for the end, and `save`, `load` and `after_loading` in `walk/saves.rs`. All but `Follow`, which takes inputs when it begins, get a `Scene` with what the package says and the settings.

| Module | What |
|---|---|
| `follow` | `Follow`, `FollowTo` and `Pursue`. They are one procedure with other inputs, as in the original |
| `escort` | Bring others to a place, and wait for those who fall behind |
| `patrol`, `route` | Go from marker to marker, on foot, on a horse or in the air, and stay at each or pass it by. Who has taken which point |
| `wander` | Look for a place in an area, go there, pause |
| `warp` | Put companions beside the player, when and where |
| `start` | Where somebody appears whom the game has just loaded |
| `order` | What they ask for when they go somewhere (`Order`), and who carries it out (`Walker`) |

### How the update of Follow was cut

`BGSProcedureFollowExecState::ProcessHigh` has 9,793 bytes. It is now about 30 functions in five files, each with one question:

1. `follow/near.rs`, `go_on_near`: does anything else come first? Furniture, a fight for the leader, a leader who is gone, dead or carried, water, sight, and the places that end it.
2. `keep_up`: how far is the leader, and how far do they want to be (`follow/distance.rs`)? Does the last way still fit (`judge_way`)?
3. If they need a way: `approach` goes to the leader. `follow/beside.rs`, `accompany`, goes along with them, and decides where that is, whether to stand still, and how long to wait until they set out.
4. If the leader follows no way, `follow/ahead.rs` makes the next one ready before this one ends, and joins both.
5. `hurry` and `follow/pace.rs`: how fast, whether they run, sneak or sprint.

What several steps need is in `Frame`, which lasts for one call.

### What others have to give

Actors, movement and ways come in through traits. Each says exactly what its procedure needs.

| What | For | From |
|---|---|---|
| `order::Walker` | The way that somebody is on, how far they are, a new one, stop, get up, mount, how they move | `f4-navigation::follow`, slices 12 and 18 |
| `Order::task` | Makes a `Task` of `f4_navigation::follow` from an order. How wide somebody is, and what they can pass, comes from the usual task | |
| `follow::Companion`, `escort::Escorter`, `patrol::Patroller`, `wander::Wanderer` | The rest for each procedure | Slices 9, 11, 18, 19, 24, 33 |
| `Companion::protect` | To fight whoever fights the leader (`EnterIntoCombatToProtectLeaderFunctor`, 0x1406e01a0, stays `todo`) | Combat groups |
| `Companion::change_to` with `joins_at`, `Walker::go` | Joining two ways (`BSPathingSolution::SpliceStart`) | Pathfinding |
| `Escorter::go_soon`, `take_way` | `BGSDeferredPathHelper`: a way from where they will be in a second | Slice 23's rest |
| `warp::Ground` | Places on navigation meshes, water, what the camera sees | `f4-navigation`, the camera |
| `patrol`: `use_marker`, `sit_down` and the like; `saves::SavedStays` | Idle markers and furniture, which remember things of their own | Slice 26 |
| `route::Posts` | Links of references, and who uses a point (`ExtraPatrolRefInUse`) | `f4-world` |
| `saves::SavedWays` | Ways and what was asked for them, which a save has only once | `movement::agents::saved` |
| `start::Newcomer` | Sit on a horse or on furniture at once | Slices 18, 26 |
| `places::Surroundings` | Areas, as before | |

`Follower::behind_others` is for the caller to fill, with `distance::behind_others` and the list of followers. Who rides counts as one with the horse: its body, speed and width come in.

### Changed outside of `walk`

- `crates/f4-ai/src/packages/tree.rs`: one line, `pub mod walk;`.
- `crates/f4-navigation/src/follow/track.rs`: `Track::fastest_to` is public now. Follow asks how fast the next way can begin.

## Proof

`crates/f4-oracle/tests/procedures_walk`, 13 tests that run side by side, with `exe`. About 15 s in debug. With `F4_ALL_WALKS` there are ten times as many worlds: all pass, in 40 s in release.

- **Frames (C1).** The game's own procedure and ours live in the same made-up world for up to 40 frames: people who move, stop, sit, swim, die, are disabled or gone; ways that are refused, fail or are replaced by somebody else. Compared after each frame: everything that they ask and do, in its order and with its numbers; what they remember, also the next way; the result; the random numbers. Follow, FollowTo and Pursue 4,000 worlds, Escort 3,000, Patrol 4,000, Wander 1,200, warping 20,000.
- **Points of patrols (C1).** 6,000 chains of links with 14 steps each: all points, the next nine for both settings, who has which one.
- **Saves (C1).** The game reads our bytes, has the same in memory and writes the same bytes, then both go on. Escort also with three older versions.
- **Appearing (C1).** Where somebody is, and whether they ride, fly or sit at once.

Numbers are compared with a tolerance of a thousandth, and of 0.05 units above 2π. Both sides add up in another order, and for places on very large circles the last bit alone is 0.008 units. Random numbers and flags are the same.

**Planted errors.** 64, one at a time. 61 were found, each by the test of its module:

| Where | Found | By |
|---|---:|---|
| `follow` and its parts | 17 of 18 | `people_follow_in_the_same_way` |
| `warp` | 4 of 4 | `companions_are_put_to_the_same_places` |
| `wander` | 4 of 4 | `people_wander_in_the_same_way` |
| `route` | 4 of 4 | `patrols_have_the_same_points` |
| `escort` and its parts | 12 of 12 | `people_escort_in_the_same_way` |
| `patrol` and its parts | 15 of 17 | `people_patrol_in_the_same_way` |
| `start` | 1 of 1 | `people_on_patrol_appear_in_the_same_way` |
| `saves` | 4 of 4 | `saves_have_the_same_` followers, escorts or patrols |

Seven of them were only found after the made-up worlds had more in them: people who have looked for the leader or a place for a long time, points that vanish, steep ground, distances in the wrong order. This also showed a crash of the original, see below. The three others change nothing that one can see: the 10 units that a way has left at least (100 units times 1.2 are always more, with the settings of the game), a time below zero at a patrol point, and a line that was not needed and is gone now.

## Not done, and why

- 0x1406e01a0, see above.
- The names and types of inputs (`QExpectedParamName`, `QExpectedParamType`, `QExpectedParamTypeName` and the lists for them, 27 rows). Nobody was found who asks for them, as slice 23 says of its own.
- `BGSProcedureFollow::GetCanSucceed` (0x1406e0890): nothing was found that asks.
- `PatrolActorPackageData::GetInitialReferenceForSetup` and `GetPackageType`: they are for packages that the game makes (slice 31).

## Not tested

- Nothing was compared with the running game.
- People who ride. In the tests nobody has a horse, so how both become one body is only said in the traits.
- Somebody one step away from the player's surroundings (level 1 of the process). Patrol and Follow treat them as near, Escort and Wander as far, and `is_near_player` has to say so. For followers of the player, the original then also notes that they were last looked after an hour ago (0x1406db4f0). There is no function for that.
- Requests that are not for an exact position. The original does not count somebody as being at a patrol point with one. Nothing in these procedures makes them.
- The formats of ways and requests inside of these saves are stand-ins in the test.
- `CheckForPlayerFollowerWarping` (0x1406defc0) as a whole: its three parts are called one after the other, as it does it, and Follow has an answer of the test in its place. So its row stays `todo` until `Companion::catch_up` has an owner.

## Decisions

- **Follow, FollowTo and Pursue are one struct.** They have one state in the original too. `Inputs::pursuit` says what makes the difference.
- **A procedure never holds a request or a path of somebody else.** It keeps a `WayKey`, and asks whether that is still the way that they are on. This is the comparison of pointers in the original.
- **Places are compared by room or world**, where the original has cells and worlds.
- **`Posts` has the use of points.** The original gives a point back when the state is freed. Here whoever ends a patrol calls `Route::give_back`, as the world is not at hand in `Drop`.
- **Constants stay where they are used.** They have no setting in the original.

## Rows for `CHANGES.md`

| What | Original | Here |
|---|---|---|
| A save says that somebody goes backward on a ring of points | Reads before the first point | The patrol ends there |
| A patrol far from the player, whose points say no time, while every way is refused | Endless loop | It stops after 10,000 steps, and goes on the next time |
| The point that somebody on patrol is about to set out for is not in the world any more | Crash | The patrol fails |
| Somebody who is escorted is not in the world any more when a save is loaded | They stay in the list for a frame, and no other follower is looked after in it | They are left out |

Found, and kept as they are:

- People who patrol a line of points, and not a ring, stop at each point. The point after the next is only found if they turn around before it, so the way behind a point is never ready in time.
- "Start at the nearest point" starts at the first point in the same room or world: the original always measures the distance to the very first point.
- After a stay at a patrol point, the next way is made ready as if the patrol went on forever, if they ride, and as if it ended, if they do not. The original passes on the wrong flag.
- If the first target of Follow, FollowTo or Pursue is gone, the others are found but not noted, so nobody is followed.
- Pursue does not sort its two distances.
- Whether the leader goes the way that one follows is judged by comparing a direction with angles as if both were directions.
- The last look whether a companion can be seen where they are put tests their height twice, and never their width.

## Ledger

140 rows: 109 `ported`, 31 `dropped`. They were marked with one `cargo xtask mark -`, from a list of 102 lines. Among them are 14 rows of `PatrolPackage.cpp`, `AiFormulas::GetFollowRadiusFudgeForMultipleFollowers` (0x14065d050), and the speed and gait of who follows (0x140d97c90, 0x140d97f00). The reasons for `dropped`:

- "there are no factories and pools of objects; enums and Drop take their place", and "registers the class or its names for a factory; enums take their place"
- "the kind of what is remembered is a variant of an enum, so there is nothing to check"
- "says that somebody appears where the first input of the package is; whoever loads them asks that input"
- "only gives a field of what is remembered, which is there for everybody", and "whoever lets somebody wander writes the fields"
- "links are numbers of forms, so nothing has to be looked up after loading"
- "an iterator over the points takes its place", and a constant

## Slices that should follow

1. **Who carries out an `Order`**: one `Walker` for all people, over `f4_navigation::follow` and the search for ways. All procedures of slices 25 to 28 wait for it.
2. **What is remembered of any procedure**: one enum over those of slices 23 and 25 to 28, with `Performer` and `Keeper`.
3. **What made packages do (32)**, which uses `Route`, `Follow` and `Escort`.
