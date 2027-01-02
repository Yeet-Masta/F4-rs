# 2-path-builder: from a goal to a path (N1b)

No new dependency. Everything is in `f4-navigation`, tests in `crates/f4-oracle/tests/paths*`. Nothing calls it yet: who walks along a path comes later.

## Result

`PathBuilder::build` takes a `Request` (starts, goal, what is allowed) and gives a `Path`: stops over whole meshes, and the points with curves between them for the part that is loaded.

1. **`Map`** has all meshes from `NAVI`, also those that are not loaded. `f4-forms` reads that record completely, so nothing was needed there. `Map::stand` says on which mesh somebody is. `MapSearch::route` finds the way over whole meshes: through edges that they share, through doors to other cells and worlds, and along roads that the plugins have worked out.
2. **Tries.** First straight ahead. Then a search on the meshes of the way only, then one on all that are loaded. Edges that were too narrow are avoided at the next try. What is still missing can be crossed from middle to middle, or left open, as the request allows it.
3. **`Surroundings`** is the trait for what the meshes do not say: whether a cell is there, where a door leads, whether the actor can open it (lock, key, owner), what stands on a mesh, and how high the water is.
4. **Doors on triangles.** `Meshes::close_door` and `open_door`. Each door has its toll, and a door that the actor cannot open is a wall.
5. **Hazards** (places to avoid) cost more in the search, and the line goes around their circles. Some are blocked: nobody goes through, but for those who start or end in there. Things that stand on the meshes work the same way.
6. **Curves.** Each point gets a tangent. `Spline` is the curve between two points.

## Proof

All results are **equal to the last bit**: stops, doors, meshes, triangles, which part is loaded, the outcome, points, tangents, water. The game's own functions ran on meshes and on a `NAVI` form that it read itself.

| Test | What it compares |
|---|---|
| `builder::paths_are_the_same` | Whole paths: 38,541 in 1,285 places with up to 6 meshes around each. 24,168 are complete, 2,897 end early, 11,476 lead nowhere. 10,511 go through gaps, 282 through doors to other cells, 2,843 end at what is not loaded |
| `builder::long_paths_are_the_same` | 340 paths with up to 60 loaded meshes and 104 stops |
| `builder::settings_change_paths_in_the_same_way` | 3,479 paths with other values for the four settings that only this part has |
| `map::ways_over_whole_meshes_are_the_same` | 5,000 ways from any mesh to any other, also without one: 3,677 get there, through 3,521 doors and over up to 114 meshes |
| `map::people_are_on_the_same_meshes` | 21,240 positions in 378 cells with several meshes |
| `map::roads_lead_to_the_same_meshes` | The roads around all 6,931 meshes |
| `hazards::ways_around_hazards_are_the_same` | 27,519 routes and 20,174 lines, with hazards and things on the meshes |
| `deleted_triangles_are_used_in_the_same_way` | 26,977 routes and 19,792 lines on meshes where the test deleted 1 to 20 percent of the triangles, in the record before the game read it. No file of the owner has such a triangle. The builder and both tests for standing do this too, in a part of their places |

The numbers of `paths_are_the_same` and of the tests below it in the table are those of longer runs. By default they take one place of some hundreds, so that they end in time. `F4_PATHS=3/16` takes the third of each 16 places instead: several programs at once can so do all of it.

N1a's tests pass unchanged, and now also compare locks and several doors on one triangle.

### Time

In release, one thread, the same requests in both programs:

| | Here | In the game |
|---|---|---|
| 38,541 paths together | 309 s (8 ms each) | 840 s (22 ms each) |
| Half of all paths take less than | 0.6 ms | not measured |
| One in a hundred takes more than | 150 ms | not measured |
| 340 long paths together | 9.8 s (29 ms each) | 21.7 s (64 ms each) |
| The slowest path of all | 3.4 s | 7.4 s |
| 5,000 ways over whole meshes | 1.35 s (0.3 ms each) | 2.3 s |

The slow ones are wide walkers in places with many corners where there is no way through: both programs try each corner with each other one. This code skips the look for room beside a corner if a way to it is known that is as cheap. That changes no result, and made it 1.7 times as fast. **Who calls it should do so beside the frame**, as the game does.

PLANTED

## Not tested, or not done

- **Ray casts beside the meshes.** If the start or the goal is beside them, or a large walker finds no way over a short stretch, the original also looks for a way over the ground with rays. That needs the physics world. Here such a search counts as "no way", and the test lets the game's one answer the same. Its rows in the ledger stay open, also those of the functions around it.
- **Random curves** (`ApplyMeanderSettings`) for those who wander, and **heights for those who float** (`SmoothHeights`, needs the height of floor and ceiling from outside).
- **A flag of starts** that skips the check for a loop, and one of requests that is always set. Nobody was found who sets the first, and nobody who reads the second.
- Add-ons and mods, but for the deleted triangles. Only `Fallout4.esm`.
- **Sines** are Rust's in both programs, as in N1a.
- **The test's stand-ins** answer for the parts of the game that were not there: cells, doors, locks, water, things on meshes, and which meshes are near a position. So whether the real ones give the same is for those who write them.
- `Meshes::close_door` was not compared with the function of the game that closes a door. What a closed door does was.

## Decisions

- **A trait for what is around** (`&dyn Surroundings`), and not a list: the search asks for a few of many thousand doors. It is an object and no generic, so that the crate is compiled once.
- **Meshes of a cell are in the order of their numbers.** In the original, a hash table decides. This only matters to somebody who is on two meshes at once.
- **Kept oddities,** as they decide which way somebody takes: no one climbs a ledge while it looks for room to turn; a start beside the meshes keeps the mesh of one that was found before it; whether the walker starts next to a narrow edge is asked by the number of the triangle only, whatever the mesh; the original asks the first cell, and not the one that it is at, whether it counts as loaded; along roads, it asks the first mesh at which number preferred neighbors begin.
- **Left out:** `CheckClosestEdgeToGoal`. It looks at the closest edge only if there is none.
- **`PathPoint` changed:** `footing` says what is below (a triangle, only a mesh, or nothing known) and `action` what to do there (jump, or go through a door). Before, there were a triangle and `is_jump`.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A path with several starts where the last one is beside the meshes, and an earlier one was close to one | Reads through a description that is not there, and crashes | The path begins with a straight piece, if gaps are allowed | Mods that give actors such starts | `without_start` in `crates/f4-oracle/tests/paths/builder.rs` counts them |

## Slices that should follow

1. **Walking along a path** (`MovementAgentPathFollower*`): where somebody is on the curves, how fast it goes around them, and when it asks for a new path. `Spline` has what it needs to begin.
2. **`Surroundings` for the running game**: cells, teleport doors, locks with keys and owners, water. And who closes doors on triangles when they close.
3. **Ray casts beside the meshes** (`BSPathingSearchRayCast`), once there is a physics world to ask.
4. **Cutting holes** for things in the way, with the portals that this exchanges.
5. Other searches: fleeing, hiding, a place with a free view. They use the same A* and the same hazards.
6. Random curves, and heights for those who float.

## Ledger

LEDGERCOUNT rows, by `cargo xtask mark -` with these lines (columns separated by tabs):

```text
MARKS
```

Of these, 0x14252a7b0 was marked by N1a and names the function that has its work now.
