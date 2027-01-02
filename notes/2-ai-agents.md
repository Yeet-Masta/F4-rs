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

`crates/f4-oracle/tests/movement_agents/`, run as `--test movement_agents`: 15 tests, 4 s in debug on 4 threads. Profile `exe` only. No save of the owner was read: the bytes are those that the game's own functions write in the test. It is a folder beside the file of the brief, as it has four parts.

The game's own agents, managers and streams run, made by their own constructors. Stand-ins are the body, the meshes, the camera, which paths are found, and what an actor is asked.

| Test | Compared |
|---|---|
| `people_warp_in_the_same_way` | 400 people over 200 frames each: failures, new paths, talks, loading. In each frame what the game would save, byte by byte, the requests for paths with all that they say, and where somebody is put. `F4_ALL_WARPS=1` takes 20,000 |
| `forced_steps_are_the_same` | 300 people over 200 frames each, with changes at random |
| `places_to_avoid_are_the_same` | 60 histories of 300 changes, on five meshes |
| `neighbors_are_the_same`, `people_sprint_…`, `ordered_plans_…` | 20,000 cases each, a quarter with other settings |
| `the_closest_neighbors_…`, `people_climb_stairs_…`, `people_follow_parts_…`, `people_are_told_of_bumps_…`, `the_same_people_go_around_the_player` | 1,000 to 5,000 cases each |
| `places_are_saved_…`, `numbers_of_all_sizes_…`, `sprinting_is_saved_…`, `what_is_shared_…` | The same bytes, and the same read back out of them, also of old versions and with meshes, cells and worlds that are gone |

Everything is the same **bit for bit**, but for the direction in which a neighbor moves: it comes from `direction_from_body` of `2-walk-speeds`, where the last bit of sines differs.

19 tests in `f4-ai` need no game.

PLANTS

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

All 191 open rows of the slice. The map counted 198; these were still open when this began.

MARKS
