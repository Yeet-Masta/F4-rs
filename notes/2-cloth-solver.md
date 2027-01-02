# 2-cloth-solver: let cloth fall (M6.7, slice 27)

Begun at `claude/2-train8`, which has `2-cloth` and `2-map-havok`. No new dependency.

**One mistake in `2-cloth` has to be repaired by whoever owns `crates/f4-scene/src/cloth/read.rs`.** In `triangles`, the flips of triangles are read from the lowest bit of each byte on. The game begins with the highest:

```rust
is_flipped: flips >> (7 - number % 8) & 1 != 0
```

It matters only if triangles in the same byte differ, which they do in five meshes: both outfits of the DC guards, the one of Lorenzo for women, and both of `Residents\6Suit`. Until then, their cloth has wrong normals, and wind takes it along wrongly. `falling_wind_and_normals_alone_are_the_same` leaves these five out, by the list `WRONG_FLIPS`. With the repair that list can go. I did not touch the file, as it is not one of this task.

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
