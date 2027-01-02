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
| `builder::paths_are_the_same` | 208,213 whole paths, from all 6,931 meshes that `NAVI` has, with up to 6 meshes around each. 130,414 are complete, 15,662 end early, 62,137 lead nowhere. 56,693 go through gaps, 1,817 through doors to other cells, 15,223 end at what is not loaded |
| `builder::long_paths_are_the_same` | 470 paths with up to 60 loaded meshes and 93 stops |
| `builder::settings_change_paths_in_the_same_way` | 5,069 paths with other values for the four settings that only this part has |
| `map::ways_over_whole_meshes_are_the_same` | 5,000 ways from any mesh to any other, also without one: 3,677 get there, through 3,521 doors and over up to 114 meshes |
| `map::people_are_on_the_same_meshes` | 277,240 positions, in all 5,030 cells with several meshes and in those with one |
| `map::roads_lead_to_the_same_meshes` | The roads around all 6,931 meshes |
| `hazards::ways_around_hazards_are_the_same` | 54,898 routes and 40,494 lines, with hazards and things on the meshes |
| `deleted_triangles_are_used_in_the_same_way` | 53,937 routes and 40,165 lines on meshes where the test deleted 1 to 20 percent of the triangles, in the record before the game read it. No file of the owner has such a triangle. The builder and both tests for standing do this too, in a part of their places |

These are the numbers of the full runs, in release. By default the tests take one place of some hundreds, so that all 13 together take a little less than a minute in debug. `F4_PATHS=3/16` takes the third of each 16 places instead, and `1/1` all. So several programs can share the work.

**The full runs found two errors** that samples had not shown, one in 13,000 paths and one in 50,000: a large walker that finds no way over a short stretch, and a way in water over a triangle that stands upright. The second one was in the code of N1a, which took the height of the way for that of the ground there. Both are repaired, and both places are now a fixed part of the test.

N1a's tests pass, and now also compare locks and several doors on one triangle.

### Time

In release, the same requests in both programs, each on one thread while three others worked too:

| | Here | In the game |
|---|---|---|
| 208,213 paths together | 1,317 s (6 ms each) | 3,698 s (18 ms each) |
| The slowest of them | 2.4 s | 12.9 s |
| 470 long paths together | 22 s (47 ms each) | 45 s (96 ms each) |
| 5,000 ways over whole meshes | 1.6 s (0.3 ms each) | 2.8 s |

Of 3,479 paths in a sample, half took less than 0.7 ms, and one in a hundred more than 150 ms.

The slow ones are wide walkers in places with many corners where there is no way through: both programs try each corner with each other one. This code skips the look for room beside a corner if a way to it is known that is as cheap. That changes no result, and made it 1.7 times as fast. **Who calls it should do so beside the frame**, as the game does.

### Planted errors

74 different ones, one at a time, in all new parts of the crate.

- **49 were found** at once by a small sample of the tests, and **7 more** by a larger one.
- **8 showed gaps, and have a test now** that finds them: meshes that are left out, meshes over the border of a cell, a start beside everything, floors above each other (in two places), how close a door has to be, doors of a mesh that is taken away, and what a large walker does over a short stretch.
- **4 showed code that did nothing**, which is gone: a limit for how much of a road is cut off, a count of points, short ways at the start, and how far below the ground somebody can be.
- **6 were missed.** They change which of two equal ways comes first, or a fraction of a unit in rare places: how the height of a far edge counts for somebody who comes onto the meshes, whether a first try that was not too narrow is followed by another one, a place that the game's ray reaches beyond its goal, how soon the search for a point on a curve gives up, the least length of an arc around a hazard, and the order in which ways out of hazards are tried. All six are as in the original's code.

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

177 rows, by `cargo xtask mark -` with these lines (columns separated by tabs):

```text
ported	f4_navigation::map::Map::stand crates/f4-oracle/tests/paths/map.rs::people_are_on_the_same_meshes	0x142489ab0 0x142489a90 0x142489f70
ported	f4_navigation::map::Map::mesh_around crates/f4-oracle/tests/paths/map.rs::people_are_on_the_same_meshes	0x14248a5b0
ported	f4_navigation::map::Map::along_roads crates/f4-oracle/tests/paths/map.rs::roads_lead_to_the_same_meshes	0x1425140b0 0x1425147a0 0x142514f80 0x142514f90
ported	f4_navigation::map::Roads::way crates/f4-oracle/tests/paths/map.rs::ways_over_whole_meshes_are_the_same	0x142515600
ported	f4_navigation::map::route::MapSearch::route crates/f4-oracle/tests/paths/map.rs::ways_over_whole_meshes_are_the_same	0x142493f30 0x142522140
ported	f4_navigation::map::route::MapSearch::search crates/f4-oracle/tests/paths/map.rs::ways_over_whole_meshes_are_the_same	0x1424fbb00 0x1424fc460 0x1424fc480 0x1424fc6b0
ported	f4_navigation::map::route::MapSearch::reversed crates/f4-oracle/tests/paths/map.rs::ways_over_whole_meshes_are_the_same	0x1425158c0
ported	f4_navigation::map::route::MapRoute::joined_with crates/f4-oracle/tests/paths/map.rs::ways_over_whole_meshes_are_the_same	0x142515b20 0x142515e90
ported	f4_navigation::doors::Doorkeeper::toll crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14248c440 0x1424b6be0
ported	f4_navigation::avoid::Hazard::cost_at crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x1425193f0
ported	f4_navigation::avoid::cost_at crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x142519750
ported	f4_navigation::search::Search::cost crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x14251a270
ported	f4_navigation::line::obstacles::Corners::add_obstacles crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x1424cd990 0x1424c8650
ported	f4_navigation::line::obstacles::Corners::add_things_on_meshes crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x1424ce180
ported	f4_navigation::line::obstacles::Corners::detour crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x1424cffd0
ported	f4_navigation::line::obstacles::is_on_way crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x1424c86b0
ported	f4_navigation::line::corners::Corners::narrow_edges crates/f4-oracle/tests/paths/hazards.rs::ways_around_hazards_are_the_same	0x1424cf490
ported	f4_navigation::path::Job::run crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142520750
ported	f4_navigation::path::stops::PathBuilder::add_stops crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142521d00
ported	f4_navigation::path::stops::PathBuilder::last_loaded crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142522350 0x14249cb80
ported	f4_navigation::path::stops::PathBuilder::stretches crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142522880
ported	f4_navigation::path::stops::PathBuilder::move_to_mesh crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142489fb0 0x142489f90
ported	f4_navigation::path::stops::PathBuilder::triangle_of crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142489890 0x1424898f0 0x142489a60
ported	f4_navigation::path::Job::find_points crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1425226c0
ported	f4_navigation::path::Job::go_straight crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1425244a0
ported	f4_navigation::path::ends::PathBuilder::passage crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142525910 0x142526190
ported	f4_navigation::path::ends::PathBuilder::exit_to crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1424afdf0
ported	f4_navigation::path::ends::PathBuilder::open_edge crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1424b2d30
ported	f4_navigation::path::ends::PathBuilder::closest_edge crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x14248cb90 0x142494d50
ported	f4_navigation::path::ends::PathBuilder::can_be_at crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x14248b070
ported	f4_navigation::path::tries::Job::try_to_cross crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142523780
ported	f4_navigation::path::tries::Job::search crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1425270f0 0x142529720
ported	f4_navigation::path::tries::Job::closeness crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142527cb0
ported	f4_navigation::path::tries::Job::meshes_on_way crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142527840 0x1425279d0 0x142527b60 0x142527db0
ported	f4_navigation::path::tries::Job::go_over_middles crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142527e80
ported	f4_navigation::line::straight::Search::straight crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142526f00 0x142527000 0x142492330
ported	f4_navigation::line::straight::Search::can_cross_dry crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1425203f0
ported	f4_navigation::path::headings::Job::turn_from_start crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142491570
ported	f4_navigation::path::headings::Job::turn_to_goal crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142491840
ported	f4_navigation::path::headings::PathBuilder::first_tangent crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1424902a0
ported	f4_navigation::path::headings::PathBuilder::last_tangent crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142490b90
ported	f4_navigation::path::headings::PathBuilder::go crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x14248de30 0x14248ddd0
ported	f4_navigation::path::headings::Job::drop_loop_at_start crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142527660
ported	f4_navigation::ray::reach crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142495f60
ported	f4_navigation::curves::smooth crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142491a00
ported	f4_navigation::curves::on_mesh crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142494e10
ported	f4_navigation::curves::is_joined crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142494df0
ported	f4_navigation::spline::Spline::point crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x14249dde0
ported	f4_navigation::spline::Spline::tangent crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x14249e0b0
ported	f4_navigation::spline::point_at_distance crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x14249df60 0x1424a1270 0x1424a1af0
dropped	can never do anything: it looks at the closest edge only if there is none	0x142525640
dropped	messages for people who look for errors: the game has only the tracker that does nothing with them	0x142520460 0x142520480 0x1425204b0 0x1425204f0 0x142520530 0x142520570 0x142520590 0x1425205a0 0x1425205b0 0x1424c2a60 0x1424c3d40
dropped	a PathBuilder is a few references, which Rust makes and frees itself	0x1425205c0 0x1425206a0 0x142520440 0x142528ed0
crate	std	0x1424d1800 0x1424d1960 0x1424d1a50 0x1424d1ae0 0x1424d1bb0 0x1424d1c80 0x1424d1ce0 0x1424d1e70 0x1424d21e0 0x1424d2470 0x1424d24d0 0x1424d2880 0x1424d2d50 0x1424d2df0 0x1424d2e50 0x1424d3150 0x1424d31c0 0x1424d3230 0x1424d3f30 0x1424d3ff0 0x1424d4590 0x1424d4910 0x1424d49d0 0x1424d4ad0 0x1424d4fc0 0x1424d53f0 0x1424d5890 0x1424d5930 0x1424d5cd0 0x1424d5dc0 0x1424d5e50 0x1424d6010 0x1424d6090 0x1424fca10 0x1424fcca0 0x1424fcfd0 0x1424fd0c0 0x1424fd210 0x1424fd390 0x1424fd890 0x1424fd950 0x1424fda70 0x1424fdf50 0x1424fe390 0x1424fe5f0 0x1424fe7d0 0x1424fe870 0x1424fea80 0x1424feb40 0x1424fed40 0x142514830 0x142514c50 0x142514ca0 0x1425163e0 0x142516560 0x1425167e0 0x142516930 0x142516ec0 0x142517470 0x142517540 0x1425176c0 0x142517780 0x142517870 0x142517da0 0x142517f40 0x142518090 0x142518120 0x1425181b0 0x142527f60 0x1425281a0 0x142528300 0x142528660 0x142528a50 0x142528ab0 0x142528b40 0x142528ba0 0x142528c20 0x142529560 0x142529630 0x142529840 0x142529d30 0x142529d60 0x142529fe0
ported	f4_navigation::ray::Ground::has_room_beside crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14252a7b0
```

Of these, 0x14252a7b0 was marked by N1a and names the function that has its work now.
