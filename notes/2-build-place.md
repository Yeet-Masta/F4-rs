# 2-build-place: what the player does with a thing while building

No new dependency. This begins at `2-train12`, and needs nothing of `2-build-rules`, which runs at the same time.

Everything is in `f4_gameplay::settlement::placing`. Its parts:

| File | What |
|---|---|
| `item` | What is asked once about a thing that is held: how deep it can sink, the point that goes against walls, the points to snap with |
| `proxy` | The rows of balls that stand for its lower side |
| `hold` | Where it is in the view: panned, lifted, turned, pushed away, put back in the middle |
| `ground` | The ground below it, the ceiling above it, and whether enough of it stands on something |
| `wall` | Things that are put against walls or hang from ceilings, and whether something is in something else |
| `snap`, `magnet` | Parts that snap to each other, what is at a point, and the neighbor of things on a grid |
| `frame` | One picture of all this: the new place, and whether it may be put down there, with the reason |
| `group` | What goes along, and choosing everything that touches |
| `support` | What becomes of things whose support is gone |
| `deal`, `steps` | What something costs, and what has to be done in which order when it is taken up, put back, put down or built |

## Result

The game's own functions run in the test process (C1). 24 meshes of the owner (walls, floors, roofs, stairs, fences, doors, furniture) stand on and beside each other at random places in a world of the game's own Havok, and the same meshes stand in `f4_physics::Engine`. Traits, water, borders and movements are made up.

| What | How much | Result |
|---|---|---|
| A thing that is taken into the hand | 72 | The same points, depth, and side for walls. Of 12,500 balls, about 150 are there on one side only, where a ball touches an edge |
| Ground, ceiling, support | 1,270 places, a third with ground | 4 differ, where a ball meets an edge. 550 more begin inside of something, see below |
| The whole update of a picture, 25 in a row, with keys | 3,180 pictures, 770 snapped | 7 differ, and 42 more that begin inside of something or have no ground at all. Each is a place, a heading, a reason, what it is snapped to and what it would belong to |
| Choosing everything that touches | 150 settlements | The same in 143. In the others the game chooses more |
| Taken up alone or in a group, moved for 8 pictures, put down or back | 1,880 pictures | 12 pictures differ, and 69 that begin inside of something. What happens at the end is always the same |
| Things that fall | 200 | All the same: order, place, what they stand on then, and what is stored. All 16 cases of what becomes of them |
| What is at a point | 2,400 | The same, but for which one of several things it is |
| What something costs | 64 cases | The same |
| The order of steps | 600 things taken up and put down or back, 600 built, among them wires, doors and turrets | The same calls in the same order |

## What others have to give

- `Surroundings`, a trait: the world of physics, what a body belongs to, what a thing is like (`Neighbor`), whether a place is in the view, inside the settlement or under water, what a surface is, and what the player looks at.
- `Description`: traits from actor values, points of the mesh, and the shapes of its bodies.
- For `frame`: whether the wires can go along. `2-build-rules` has that in `settlement::wires`.
- `Handled` for the steps. Each step that is more than one line has its function in `2-build-rules`, `settlement::building` or `settlement::power`. `steps` has the same form as `removal` and `session` there.

## Decisions, with reasons

- **No state besides `Placing` and `Group`.** The original has about 40 globals for what is held.
- **The nearest thing counts.** The original keeps what it met last in its tree of boxes, and sometimes a thing and a joined mesh at once. Which one that is depends on the order in which cells were loaded.
- **Touching means that the meshes touch.** The original compares boxes around single triangles, turned into the space of the body, so it also chooses what is a little further away.
- **The steps are lists**, as in `2-build-rules`. Navigation meshes, scripts and drawing are not there yet.
- **The tests know how many pictures differ at edges, and allow two or three more.** Each reason and each way to stand also has to be the same in most scenes. A share of all pictures alone hid planted errors in things that are rare.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A thing that is held where several things overlap | Stands on whichever is last in its tree of boxes | Stands on the nearest | Rarely somebody who builds into something else | `the_same_ground_is_found` in `crates/f4-oracle/tests/settlement_placing/grounds.rs` skips and counts them |
| Choosing everything that touches | Also takes things that are a little away | Takes what is within 10 cm | Somebody who moves a group beside others | `the_same_things_are_chosen` in `groups.rs` there |
| A group that is taken up | Jumps by the middle of whatever was held before | Stays where it is | Everybody who moves a group | `what_is_taken_up_goes_to_the_same_places` sets the middle |
| Moving a group whose first thing cannot be moved with others, such as one that stands on a table | Leaves what stands on it in the air | It goes along, as without a group. The caller uses `Load::of` if `expand` gives nothing | Rare | None, the test skips them |
| What is hidden on other things of a group | Is never shown again if the group is put back | Is shown again | Rare | The same test looks at the first thing only |
| Something that waits to fall and is noted twice | Falls twice | Falls once | Nobody | Unit test in `support.rs`; `things_fall_to_the_same_places` notes each once |
| A plant over a hole without any ground | Keeps the reason of the picture before | Needs dirt | The color and the text | `held_things_go_to_the_same_places`, counted as known |

Found and not changed:

- A search for a place below a ceiling begins thousands of times too deep, as meters are converted twice. Such a thing finds no ground.
- Whether something would snap is worked out with points in the spaces of two different models.
- Something that hangs compares how far it rose with how high the ground is.
- After a turn by hand, the thing stays one step ahead of its heading until the next one.
- Whether a thing is in something else is asked about the picture before.
- The grid works out a place and does not use it. Only the heading changes.
- Turrets go through everything when they snap.
- A thing in a group asks the lowest one whether its points keep it from belonging to what it stands on.

## Not tested, or not there

- Parts that are actors, doors and wires as obstacles on walls. The rules are there; no such thing is in the test world.
- A body of a joined mesh that the original marks as not to be asked. `f4_physics::Physics` does not show that mark.
- A wire while it is laid, and its sparks. `NewWire`, `WireLimits` and `settlement::wires` have the rules; the picture is still missing.
- `UpdateForegroundReference`, which finds what the player looks at while something is held. It is `Surroundings::looked_at` here.
- Undoing connections without wires when something is taken up is one step here, `StopSharingPower`. `Network::disconnect` does it.
- Whole `Workshop::Update` is not marked as ported: `session` in `2-build-rules` has the other half.
- General queries of Havok that the compiler put into the same file are left open, for whoever closes those of `f4_physics`.

## Planted errors

One at a time, each taken out again. 30 were found: 24 in `hold`, `proxy`, `ground`, `snap`, `wall`, `magnet`, `frame`, `group`, `support` and `deal`, and 6 in `steps`. Several were missed at first, and the tests were made stricter until they found them. These are still missed:

- That something that hangs compares its rise with the height of the ground: it only matters for a ceiling that the first search does not find.
- That the joined mesh of a ceiling may be touched: too rare in these scenes.
- The order of things that wait at the same height: only the unit test has such.
- The sign of a depth: no mesh here has its deepest point above its lowest.

## Ledger

145 rows of `shared-misc` closed with `cargo xtask mark`: 65 ported, 2 of them without a test, 20 dropped, 41 generated, 19 merged.

## Slices that should follow

1. Something that joins `Surroundings`, `Placing`, `Group` and the steps with the world, as soon as the workshop menu exists.
2. Laying a wire from picture to picture.
3. `UpdateForegroundReference`.
