# 2-cloth-solver: let cloth fall (M6.7, slice 27)

Begun at `claude/2-train8`, which has `2-cloth` and `2-map-havok`. No new dependency.

**One mistake in `2-cloth` has to be repaired by whoever owns `crates/f4-scene/src/cloth/read.rs`.** In `triangles`, the flips of triangles are read from the lowest bit of each byte on. The game begins with the highest:

```rust
is_flipped: flips >> (7 - number % 8) & 1 != 0
```

It matters only if triangles in the same byte differ, which they do in five meshes: both outfits of the DC guards, the one of Lorenzo for women, and both of `Residents\6Suit`. Until then, their cloth has wrong normals, and wind takes it along wrongly. My tests do not depend on it: they set flips of their own on both sides, which also shows the order of the bits in the game. I did not touch the file, as it is not one of this task.

Files of others that this changes, each by what was needed to get at the slice:

- `crates/f4-physics/src/cloth.rs`: one `pub use`, for `Moment` and `Wind`.
- `crates/f4-oracle/src/havok/cloth.rs`: one line `mod parts;` and a sentence. The new file `cloth/parts.rs` calls the parts of a fall one by one.

## Result

| Module | What it does |
|---|---|
| `f4_physics::cloth::solver` | `Cloth::fall` lets a step go by. Its parts can also be had alone: `carry`, `advance`, `apply_rule`, `collide`, `face_triangles` |
| `solver::rules` | All eight rules that files have |
| `solver::volume` | Finds place and turn of thick pieces |
| `solver::collision` | Capsules and tapered capsules that move |
| `solver::wind` | `Wind` with the gusts of the game |

Nobody calls it yet. In the closure `run` of `Worn::frame`, `Operator::Simulate { parts, order }` becomes:

```rust
cloth.fall(&Moment { bones, seconds, winds }, *parts, order)
```

`bones` and `seconds` are what the closure gets. `Worn` still needs slice 28 for all other operators.

## What others need to know

- **Wind** comes in as plain data, `Moment::winds`. The game has a pool of them, whose `time` differs by parts of `fMaxWindActionTimingDifference` (0.8 seconds), and gives one to each cloth by chance. Whoever makes the world of Havok (slice 15) does this, and in each frame adds the time of the frame to `Wind::time`, also in slow motion. `bhkWorld::UpdateGlobalWindValues` sets `direction` to that of the weather without a height, `speeds` to those of the weather times `fHavokWindMultiplier` (1500), and `frequency`. No wind at all is an empty list.
- **The ground:** nothing was ported for it. Nine pieces want it, but no function of the game tells cloth where it is (see `notes/2-cloth.md`). The rows are dropped with that reason.
- **Planes** are those that hang on bones, `Rule::Planes`. No file has a plane as a collider.

## Found, and kept

- A triangle that faces the other way counts -3 times and not -1 times for the normals of its corners. Only wind uses these normals. This is how the original calculates it (1 - 4 · flip).
- `hclStretchLinkConstraintSet` moves only the second particle of a link, and does not look at its mass.
- Turns of colliders below 0.04 degrees in a step are left out until there is more.
- For a piece that is flat, the turn of a volume is not really a turn: it also leans. That changes nothing, as all of its particles are in the plane. Of `MArmR_Heavy_1.nif`, two numbers of the matrix can therefore differ from the game's by 0.06.

There are no rows for `CHANGES.md`.

## Decisions

- **Exact roots.** The original takes reciprocal roots from `rsqrtps`, which are wrong by up to 0.04 %. Ours are exact, as `DECISIONS.md` has it elsewhere.
- **Turns are exact, too.** The original approximates the rotation of a collider with three terms of a series, and takes angles from their cosine.
- **No list of particles near a collider.** The original makes one with a box around tapered capsules. It only saves time.
- **A tapered capsule whose small ball is inside the large one** is the large ball. The original gets numbers that are none there, and lets everything through.
- **Each rule is a method of `Cloth`**, and no trait: the kinds are a closed list in `fabric.rs`.

## Proof

Against the game (C1), with all 183 different pieces of cloth in the files of the game and its add-ons:

| Test | What is compared | Furthest apart |
|---|---|---|
| `each_rule_alone_does_the_same` | Every rule of every cloth, from particles scattered by 0.1 to 20 units, with any stiffness. Flat bends are in no file, so the flag is changed on both sides | 0.6 % of the way that a particle goes. Planes and flat bends: the same bits |
| `colliders_alone_do_the_same` | 51,616 particles in moving and turning colliders | 0.05 units |
| `falling_wind_and_normals_alone_are_the_same` | Gravity, damping, gusts, wind, normals with any flips | 0.0001 units, normals 0.0004 |
| `a_bone_takes_cloth_along_as_in_the_game` | The carrier, from 0.001 to 20 units in a step | 0.03 units of 92 |
| `colliders_leave_small_turns_out` | The limit for turns | |
| `whole_steps_are_the_same` | 24 steps of each, each from the same state, with moving bodies, slow motion and wind | 0.06 units, but for 26 of 557,568 particles |
| `cloth_falls_like_in_the_game_for_many_steps` | 300 steps in which ours gets nothing of the game but what bones do | see below |

**The 26 particles** just touch a collider: with the last bits of a place it is touched in one cloth and not in the other. The place is the same then, but friction changes the speed in one of them.

**When whole cloths part, and why.** 90 of 183 never get further apart than 0.1 units in 300 steps. The first of the others do after step 4, and the next ones after 6, 8 and 9. At the end, half of all are at most 0.004 units apart, nine of ten 0.021, and three more than a unit (3, 6 and 8). The reason is the one above, and no mistake adds up: the game's own cloth, if its particles begin up to 0.0005 units elsewhere, does the same. Of these, 103 never part, the first ones do in step 0 and after 6, and at the end half are at most 0.004 and nine of ten 0.014 apart, and two more than a unit (2 and 7).

21 tests in `f4-physics` need no files, and have numbers worked out by hand. In debug, the game's tests take 32 seconds here on 4 cores, with every third cloth in the long test. `F4_ALL_CLOTH=1` takes all: 19 seconds in release.

**Planted errors:** 29, one after the other. The tests against the game find 27. The other two are found by tests in `f4-physics`: the two strengths of a bend link exchanged (which changes nothing in the two pieces that have any), and colliders from the 32nd on, which no cloth has. At first two more were missed, -1 instead of -3 for flipped triangles and the limit for small turns; the tests have what finds them since.

**Not tested**

- Nothing was seen in the running game or drawn, as slice 28 is missing and nobody calls it.
- How winds are shared out and get their values from the weather was read, and not run.
- Cloth in wind for many steps. Single steps in wind are compared.
- The flips that files have, because of the mistake above.

## Review

Checked: `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `num-`, `mem-`, `perf-`, `doc-`, `test-`, `unsafe-`, `proj-`, `lint-`, `anti-`. Repaired: an argument that the cloth has itself, a purpose for stretch links that the code does not show, and unclear names in `Placed::nearest`. Left aside: `mem-reuse-collections`, as `fall` makes two small lists for each step and nobody measured that to be slow; `test-criterion-bench`, for the same reason.

## Ledger

174 rows with `cargo xtask mark -`: 77 ported, 93 dropped and 4 generated. The dropped ones are for the ground, for pinching, for colliders and forms of ranges that no file has, and for the PlayStation 3. Still open of the cloth library: slice 28, descriptions of classes, and the jobs for threads (`hclFullClothJob`, `hclOperatorSequenceJob`), which belong to slice 15.

## Slices that should follow

- The repair in `cloth/read.rs`, one line.
- 28 (`2-cloth-skin`). Then whoever has an actor calls `Worn::frame` with both.
- 15: winds, as described above.
