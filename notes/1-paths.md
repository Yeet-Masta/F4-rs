# 1-paths: a way on a navigation mesh (N1a)

No new dependency from outside. `f4-navigation` uses six crates that the workspace has already, and `f4-oracle` has `f4-navigation` for tests. That changes `Cargo.toml` of the workspace and of both crates, and `Cargo.lock`, which were not in the brief.

## Result

All of it is in `f4-navigation`, in four steps:

1. **`Meshes`** has the meshes that are loaded, and knows what lies beside each edge, also in another mesh. It refuses broken ones.
2. **`Meshes::triangle_below`** and **`closest_triangle`** say where somebody stands.
3. **`Search::triangles`** finds the triangles from one of some starts to a goal (A*). Roads, water, edges that were too narrow, closed doors and the size of the actor count.
4. **`Search::line`** makes points to walk along: straight from corner to corner, and around these in arcs that fit the actor's radius. It cuts the way at ledges and where water begins.

Nothing calls it yet. Who walks, avoids others or cuts holes comes later, as the brief says.

## Proof

Tests are in `crates/f4-oracle/tests/paths.rs`. They are ignored, as they need the executable and `Fallout4.esm`. The game's own functions work on meshes that the game read itself. **All results are equal to the last bit**: triangles, edges, points, tangents, and whether there is a way.

| Test | What it compares |
|---|---|
| `ways_are_the_same` | 15,599 random pairs that start in 329 places, with the meshes around each. 4,285 have no way, 3,778 lead to another mesh. Then the lines through them: 11,229, of which 6,589 do not get through, 847 are in water and 87 have jumps. 1,781 were searched again without the edges that were too narrow |
| `settings_change_ways_in_the_same_way` | 709 pairs and 514 lines, with other values for all 13 settings |
| `meshes_with_the_same_last_digits_are_mixed_up_in_the_same_way` | 1,613 pairs and 1,231 lines. In each place, two meshes have numbers that differ only above the last four digits |
| `triangles_below_are_the_same` | 11,880 positions: 6,013 on a triangle, 3,582 beside one, 2,285 at none |
| `all_meshes_can_be_used` | No mesh of `Fallout4.esm` is refused |

30 more tests in the crate need nothing.

Lines were mostly compared for ways through at most 30 edges, and for one pair in 80 up to 60, as the game takes up to seconds for longer ones. Their triangles were all compared: that is why there are fewer lines than pairs.

**Speed**, in release, for all pairs of `ways_are_the_same` together: triangles take 3.5 seconds here and 4.5 in the game, lines 3.7 seconds here and 7.9 in the game.

### Planted errors

49 different ones, one at a time, in all files of the crate. 39 were found by the tests that were there. The other 10:

- **7 showed gaps, and have a test now** that finds them: water exactly at the height of the position, "close enough" to a triangle, the border of the grid, a link with the number of a neighbor, meshes with the same last digits, arcs without a turn to the right, and how deep the room beside a jump is.
- **3 showed code that did nothing**, which is gone: a check for the triangle that one comes from, a lower limit for costs, and taking triangles out of the queue.

## Not tested

- Lines through more than 60 edges.
- **Doors.** No triangle of the files has a closed door, as the running game sets that bit. The test sets it on every 25th triangle in both programs. Whether a certain actor can open a certain door (locks, keys) is not done.
- Meshes of add-ons and mods, and edges of the kinds "ledge up" and "switched" beyond those that `Fallout4.esm` has.
- **Sines and arc tangents** are Rust's in both programs here. Those of Microsoft can differ in the last bit, and then a way could too.
- A running game. There, actors, doors and things in the way change the meshes.
- NaN in a mesh, beyond that the search ends.

## Decisions

- **Broken meshes are refused once, in `Meshes::insert`,** so that no search has to check places in lists. The original reads beyond their ends.
- **A heap instead of twenty buckets.** The original sorts triangles into buckets by their estimate. Only the last one changes the order: starts, and ways that cost too much, go there and wait for all others. `Queue::push_late` does that.
- **One search for both.** Triangles and corners use the same A* (`open.rs`), as they do in the original.
- **Meshes are `Arc<NavMesh>`** from the store of forms, and are not copied.
- **Kept mistakes of the original,** as they decide which way somebody takes. Each has a comment and a test:
  - Only the last four digits of a mesh's number count in a search. Two such meshes next to each other are mixed up, and a way through the second can be missed.
  - Other starts are tried last, even if their way is shorter.
  - The two places where a line crosses a circle are mixed up for lines in the direction of x. This says which way somebody at a wall looks for room.
  - An arc to the right that does not turn counts as a full circle, so such ways cost more.
  - The order of triangles and of equally close edges around somebody depends on how the original removes doubles and sorts.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Ways with settings that make no sense (a factor below 0, or one that is not a number), or for somebody without a width | Can search for ever, and the game stands still | Ends. Costs below 0 count as 0 | Mods with such settings | `searches_end_with_any_settings` in `crates/f4-navigation/src/search.rs` |
| Navigation meshes that name corners, links or triangles that they do not have | Reads beyond the end of its lists | The mesh is refused, and nobody walks there | Broken mods | `broken_meshes_are_refused` in `crates/f4-navigation/src/meshes.rs` |

## Ledger

124 rows, by `cargo xtask mark -` with these lines (columns separated by tabs):

```text
ported	f4_navigation::meshes::Meshes::other_side crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424af190 0x1424af0a0 0x1424af450
ported	f4_navigation::meshes::Meshes::edge_kind crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424af6b0
ported	f4_navigation::meshes::Meshes::ends crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424aedf0
ported	f4_navigation::locate::Meshes::triangle_below crates/f4-oracle/tests/paths.rs::triangles_below_are_the_same	0x1424b2700
ported	f4_navigation::locate::Meshes::closest_triangle crates/f4-oracle/tests/paths.rs::triangles_below_are_the_same	0x1424b28d0
ported	f4_navigation::locate::distance_from_room crates/f4-oracle/tests/paths.rs::triangles_below_are_the_same	0x1424b31b0
ported	f4_navigation::locate::Reach::includes crates/f4-oracle/tests/paths.rs::triangles_below_are_the_same	0x14248c560 0x14248c5f0 0x14248c6e0 0x14248c730
ported	f4_navigation::locate::in_square crates/f4-oracle/tests/paths.rs::triangles_below_are_the_same	0x14250c420
ported	f4_navigation::locate::around crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14250d130 0x1424b7280
ported	f4_navigation::plane::height_over crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c6560 0x1424c66e0
ported	f4_navigation::plane::height_at crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424b3360
ported	f4_navigation::plane::distance_from_segment crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c4ca0
ported	f4_navigation::plane::crossing crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c7680
ported	f4_navigation::plane::part_at_line crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c75f0
ported	f4_navigation::plane::closest_on_segment crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c5470
ported	f4_navigation::plane::plane_height crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c9620
ported	f4_navigation::circle::overlap crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c8a80 0x1424c8830
ported	f4_navigation::circle::tangents crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c8ce0
ported	f4_navigation::angle::Arc::contains crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14249c1c0
ported	f4_navigation::angle::Arc::length crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424d5350
ported	f4_navigation::angle::Arc::middle crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424d5590
ported	f4_navigation::angle::half crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424d52a0
ported	f4_navigation::angle::compare crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424d0a60
ported	f4_navigation::walker::Moves::can_be_on crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x140789170
ported	f4_navigation::walker::Walker::is_large crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c2ad0
ported	f4_navigation::queue::Queue::push crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x140783e20 0x1424d4750
ported	f4_navigation::queue::Queue::pop crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424d5990
ported	f4_navigation::search::Search::triangles crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14251a600 0x14251adb0
ported	f4_navigation::search::Search::add_steps crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14251a950
ported	f4_navigation::search::Search::cost crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14251a2b0 0x14251a470 0x140783120 0x140783ce0 0x140783d80
ported	f4_navigation::open::Open::start crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x140783ea0
ported	f4_navigation::open::Open::improve crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x140782000
ported	f4_navigation::ray::exit crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424b46f0
ported	f4_navigation::ray::cast crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14252b0d0 0x14252bb70 0x142558eb0 0x142559400
ported	f4_navigation::ray::Ground::walk_with_cost crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14252a100 0x14252a190 0x14252c900
ported	f4_navigation::ray::walk_arc crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14252bff0 0x14252c410 0x14252a4c0 0x14252b030 0x14252b060
ported	f4_navigation::line::Search::line crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424928e0 0x1424929c0 0x142492af0 0x142494940
ported	f4_navigation::line::split::Search::cut crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424944e0
ported	f4_navigation::line::split::place_at_edge crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142493400
ported	f4_navigation::line::split::room_at_edge crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142495430
ported	f4_navigation::line::room::open_edges crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14248cf80 0x1424986e0 0x14249a280 0x142499470
ported	f4_navigation::line::room::is_open crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14249b410
ported	f4_navigation::line::room::place_of crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142498400
ported	f4_navigation::line::room::way_out crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424d0b20
ported	f4_navigation::line::corners::Corners::new crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cc740 0x1424cd0e0 0x1424ce500
ported	f4_navigation::line::corners::Corners::add_helpers crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424ce600
ported	f4_navigation::line::corners::sides crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cd1e0 0x1424cd7d0
ported	f4_navigation::line::corners::Corners::find crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cca70 0x1424ccf70
ported	f4_navigation::line::corners::Corners::next crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cce60
ported	f4_navigation::line::corners::Corners::legs crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cff50 0x1424d1540
ported	f4_navigation::line::corners::Corners::check crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cf7a0
ported	f4_navigation::line::corners::Corners::is_height_possible crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142557b50 0x142557b70 0x142557c30
ported	f4_navigation::line::corners::Corners::is_close crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142557be0 0x142557c40
ported	f4_navigation::line::corners::Corners::walk_wide crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14252a7b0
ported	f4_navigation::line::corners::Corners::has_room_for_arc crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14252a4f0
ported	f4_navigation::line::points::Search::points crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424cf300 0x142558090 0x142558190 0x142558460 0x142558520 0x14255a4a0 0x14255a570
ported	f4_navigation::line::points::Plane::lift crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x14255a6a0
ported	f4_navigation::line::points::Search::points_of_leg crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142557c50 0x142557d20 0x142557e00 0x1425581f0 0x142558590
ported	f4_navigation::line::points::needed crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142558890 0x142558ae0
ported	f4_navigation::line::points::distance_from_line crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1424c49e0
ported	f4_navigation::line::points::points_of_arc crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x142558110 0x142558790 0x142559ae0 0x142559c40 0x142559e30 0x14255a170
ported	f4_navigation::search::Search::can_go crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1407847b0 0x142519dd0 0x142519fe0
ported	f4_navigation::open::Open::find crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x140784410 0x140784390 0x1424d4c30 0x1424d4b80
ported	f4_navigation::open::Open::way_to crates/f4-oracle/tests/paths.rs::ways_are_the_same	0x1407820f0 0x1424d2680 0x1424d2560
```

Still `todo`, as only a part is done or nothing:

- The filter for doors and `CanActorOpenClosedDoors`: locks are missing.
- Everything about places to avoid, and actors in the way (`AddIntersectingPOVsAsBadNodes` and others).
- `ResolvePortal`: it also follows portals that were exchanged, which comes with cutting holes.
- Forms of the same functions that only other searches use, and containers.

## Slices that should follow

1. **The path builder**: straight ahead first, then triangles, then again with the narrow edges. And the way over whole meshes by `NAVI`, which gives `Search::allowed`.
2. **Which mesh somebody is on**, among several, and the nearest place from which a way can begin.
3. **Doors**: a list of closed ones, and who may open them.
4. **Places to avoid**, and other actors.
5. **Cutting holes** for things in the way, with the portals that this exchanges.
6. Smooth curves through the points. `PathPoint::tangent` is there already.
7. Other searches: fleeing, hiding, a place with a free view.
