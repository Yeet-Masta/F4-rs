# 2-ai-shapes: the shapes of combat (slice 1 of the map of the AI)

No new dependency from outside. `f4-ai` uses `f4-core`, `f4-formats`, `f4-save` and `glam`, and `f4-oracle` has `f4-ai` for its tests. That changes `Cargo.toml` of the workspace and of both crates, and `Cargo.lock`, which were not in the brief.

## Result

`f4_ai::combat::shapes` has seven solids: point, ball, capsule, cone, box along the axes of the world, box in any direction, half space. Each can be swept along a line, and that once more.

- **`Shape::overlaps`** and **`Shape::distance`** work for all 21 x 21 pairs. The original has a function for each pair and question, and up to three layers of templates between them. Here it is four rules, then a formula or the search:
  1. Of two shapes that move at the same time, one stands still as seen from it.
  2. Instead of a shape that is swept, a ball moves in the other direction.
  3. A ball that is swept once is a capsule.
  4. A point or ball and any solid, two capsules (one of them swept once at most), and two boxes along the axes have a formula. Everything else is searched.
- **The search** (Gilbert, Johnson, Keerthi) stands once in `search.rs`, generic over the function for the farthest point. The original has 1,067 copies of its loops and support functions, 888 of them closed by the map as `merged`.
- **Lines:** nearest point, distance, and the part inside of a ball, box or half space, for lines with and without an end. Some also as on a map, without heights.
- **`Group`:** shapes that are asked together, each of which can be forbidden.
- **`clusters`:** which of many things are near each other, for any kind of thing. Groups of fighters use it.
- **Saves:** `Group` and `Member` are written and read as the game does.
- **`Body::capsule`:** the space that an actor takes up. `OrientedBox::around`: the smallest box around places.

Nothing calls it yet. Threats, areas, paths and groups of fighters will (slices 33, 36, 37, 38, 41 and 43).

What the original uses: `overlaps` is asked by threats, areas and the search for ways. **The distance between any two shapes is only asked by the game's own unit test**, which nothing runs.

## Proof

`crates/f4-oracle/tests/combat_shapes.rs`, 15 tests, all against functions of the executable (C1). They take 3 seconds together in debug. `PROPTEST_CASES` tries more.

**Everything is equal to the bit**, but for the axes and the middle of `OrientedBox::around`, and one fixed error (see below).

| Test | What it compares | Tried at most |
|---|---|---:|
| `all_pairs_of_shapes` | Distance and overlap of all 441 pairs, through the game's own tables | 14,000 scenes: 6.2 million pairs |
| `swept_capsules_without_a_width` | The one formula that random radii hide | 5,000 |
| `lines_through_solids`, `lines_and_points`, `capsules_and_lines_by_themselves` | 20 functions for lines and capsules | 250,000 each |
| `balls_that_move`, `where_shapes_are`, `groups` | When two balls touch; where a shape is, and moving it; groups with forbidden shapes | 250,000 each |
| `groups_in_saves` | The bytes that the game writes, and both programs reading those of the other | 250,000 |
| `a_box_that_grows`, `the_capsule_around_an_actor` | With all states of weapon and seat, and other settings | 150,000 each |
| `shapes_in_motion`, `shapes_that_join_a_group`, `clusters_of_fighters` | What moves hardly or not at all; what the game adds to a group; up to 13 fighters, with the game's own factors for those who were together before | 5,000, 2,000 and 3,000 |
| `a_box_around_places` | Within 2 millionths of the size | 150,000 |

Half of the scenes have round numbers only, so that shapes touch, lie in each other, are at the same place or have no size. A quarter lies 210,000 units from the middle of the world.

17 more tests in `f4-ai` need nothing, with values worked out by hand.

**Why `around` is not equal to the bit:** the original takes sine and cosine from two places, one of which is an approximation of DirectX. Both are right up to the last digits.

### Planted errors

41 different ones, one at a time. 33 were found at once. The other 8:

- **4 showed gaps and have a case now** that finds them: a line that only just touches a ball, swept capsules without a width, lines of less than a unit, and balls that hardly move.
- **1 showed code that did nothing**, which is gone: a number that is never written into a save.
- **3 change nothing** that one could see: whether a point is in a box can also be told from the distance; a circle without a radius at the start of a cone is the point that its side has too; and somebody within 0.0001 of the edge of a swept line is as near to the area as to the edge.

## Not tested

- Numbers that are not finite, or so large that their squares are not.
- The running game: no fight has used this.
- `Body` with a real actor. Radius, height, heading and the place of the head came from stand-ins. Working these out belongs to slice 11.
- `asin`, `sin` and `cos` are Rust's in both programs here.

## Decisions

- **Ball and plane are those of `f4_core::maths`.** The others are new: nothing there or in `2-shapes` (Havok's) has the same results.
- **`Solid` and `Sweep` are two types**, and not 21 variants. So no function has to know how often something is swept, but for the farthest point.
- **One flag, `is_moving`,** tells a path in time from an area. The original has it as a bit that only the capsule of a moving actor is given in this file.
- **Lines through points, capsules, cones and swept shapes do not exist.** The original has a function for them that calls itself without an end. Nothing in the executable calls these, so there is nothing to decide.
- **A half space ends after 10,240 units** in the search, as in the original. Swept half spaces and large distances depend on it.
- **`Member` is also what single shapes are saved as**, with the number 0. Areas and clusters of fighters save theirs so.
- A kind of shape that is not known is an error when loading. The original takes it for a point and then reads the wrong bytes.
- **Of the flags of a shape, two are known**, and they are the only ones that the functions of this file read or write. Others would be lost when a save is loaded and written again.
- `f4_save::Reader` cannot make an error of its own (`invalid`), as `f4_formats::reader::Reader` can. So the position in that error counts from the beginning of the shape. Worth adding there.
- `crates/f4-ai/src/lib.rs` has no `#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]`, which the skill asks of each crate that ships. It is shared with other tasks, so it was left alone. This slice has none of the three.

## Rows for CHANGES.md

Fixed or different:

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A line that only just touches a ball | Rounding can make the end of the part inside undefined (NaN), and its beginning 0 | The part is one point | Nobody, as far as known: it is very rare | `lines_through_solids` in `crates/f4-oracle/tests/combat_shapes.rs` |
| The box around no places | Divides by 0, and the box is nowhere | It is around the middle of the world | Nobody, as far as known | `a_box_around_places`, same file |
| A save with a kind of shape that is not known, or a count of a length that is not used | Takes the first for a point and the second for 0, and reads on at the wrong place | Is an error | Broken saves only | `broken_data_is_an_error` in `crates/f4-ai/src/combat/shapes/saved.rs` |

Found and **kept**, as they belong to how fighters decide:

| What | What is wrong | Who may notice |
|---|---|---|
| `OrientedBox::grow` | The new size is right, but the middle goes **away** from the point that is to be inside, and along the axes of the world instead of those of the box | `CombatController::SetupPathingRequest` grows the area in which a group of fighters prefers to walk, so that it has the attacker in it. It may not have |
| `Segment::distance_squared_between` | Undefined if the second line has no length. Then two capsules never overlap | A capsule without a length, such as the way of a ball that stands still as seen from the other |
| `nearest_on_triangle` in `search.rs` | Beyond two of its corners it gives a point that is not the nearest | Nobody: only distances between two shapes need it, and only the unit test asks for those |

**Question for the owner:** should `grow` be right? It is one line (add instead of subtract, and turn by the axes), and fighters would then look for ways around the attacker as the code seems to mean it.

## Ledger

All 334 rows of slice 1 are closed: 319 `ported`, 13 `dropped`, 2 `generated`.

- 323 are in `CombatMathUtilities.*`.
- 10 come from the same header, but the decompilation has them in the files of `CombatThreatMap`, `CombatPathingRequest`, `CombatCoveredPath` and `CombatGroup`.
- One, `0x140eedb50`, was given to this slice and is the size of a hash table of V.A.T.S.: `generated`.

**Two open rows in `CombatMathUtilities.o2_4.cpp` are not shapes** and do not count here: `ActorState::IsAttackingFromCover` (`0x1409b2a20`) and `IsInEdgeCover` (`0x1409b2a50`). They belong to `Posture`, slices 10 and 11.

`dropped`, as nothing in the executable calls them (searched for calls and for pointers):

- the average distance from a line (`0x1408c72a0`), and the box around places without a heading (`0x1408c9000`) with the constructor that only it calls (`0x1408c46b0`);
- three searches that only the unit test has; two functions that call themselves without an end; five that fill and free tables of functions.

Commands: `cargo xtask mark -` twice, with a line for each Rust function. The rules by which a row went to a function:

| Original | Here |
|---|---|
| `CalculateDistance<A, B>`, `CheckIntersection<A, B>` | `search::distance`, `search::is_overlapping` |
| `CalculateSupport<A, B>`; for one shape | `pairs::farthest_apart`; `farthest` of that solid |
| `CalculateDistanceDispatcher`, `CheckIntersectionDispatcher` | `pairs::Shape::distance`, `pairs::Shape::overlaps` |
| The same with 2 and 3 at the end | `pairs::simplest` |
| `UpdateSimplex`, `UpdateClosestPoint` | `search::Corners::towards_origin`, `search::Corners::nearest_to_origin` |
| `CreateGenericMovingShape`, `AddShape`, `FindClusters` | `pairs::Shape::in_motion`, `groups::Group::add`, `clusters::clusters` |
| `SaveShape`, `LoadShape` | `saved::Memory::shape`, `saved::Fields::shape` |

## Slices that should follow

- **36, threats**, which ask most of the questions here. **33, frame of combat**, and **37, areas**, save `Member` and `Group`.
- **11** has to fill `Body`: radius, height, floating, heading.
- **35, groups of fighters**, calls `clusters`. The distance that it needs, with the four settings `fCombatClusterDistanceMult...`, is written down in the test `clusters_of_fighters`.
- Slice 1 was called medium in the map. The formulas were right almost at the first try, as the decompiled text is good here. Most of the work was finding out what the templates have in common, and that came from a list of who calls whom, made from the machine code with the real names. The other template families of combat (paths, magic items) should begin the same way.
