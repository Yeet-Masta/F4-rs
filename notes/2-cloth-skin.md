# 2-cloth-skin: from bones to cloth (M6.7, slice 28)

No new dependency. Begins at `claude/2-train8`. No file of others is changed.

## Result

| What | What it does |
|---|---|
| `f4_physics::cloth::Cloth::run` | Does what an operator says: puts vertices where bones have them, copies them, takes sewn particles along, and puts bones on triangles. `Operator::Simulate` goes to a closure |
| `crates/f4-oracle/tests/cloth_skin.rs` | Compares it with the game's own operators |

Seven operators of the original are in the files, and this has six of them. The seventh, `hclSimulateOperator`, is `2-cloth-solver`. The three that copy (`hclCopyVerticesOperator`, `hclGatherAllVerticesOperator`, `hclGatherSomeVerticesOperator`) are one here, as the reader made them one.

`Cloth::run` has the shape that `Cloth::step` and `Worn::frame` ask for. With `Cloth::fall`, as the branch `claude/2-cloth-solver` has it on 2 January, this is all that is left to write:

```rust
worn.frame(&body, &frame, &limits, |operator, cloth, bones, seconds| {
    cloth.run(operator, bones, |cloth, bones, parts, order| {
        cloth.fall(&Moment { bones, seconds, winds }, parts, order);
    });
});
```

## Proof

Against the game (C1). Five tests, 14 seconds in debug:

- **All cloth of the game and its add-ons**, 185 pieces in 144 different contents of meshes: particles, vertices and bones anywhere, up to 1, 50, 2,000 and 30,000 units from the middle, in both modes. Each operator goes on with what the one before it left. 4,416 runs. After each, everything is compared that an operator could change: all particles, where they were before, all vertices, and all bones.
- **Operators made by the test**, for code of the original that files need or not: memory with three or four numbers for each vector, packed and unpacked places, skins with all bones of a body or some of them, and 1 to 50 bones, as the original treats them in groups of 16.

Vertices, particles and normals are equal to the last bit. Bones are not quite:

- **Axes of bones** may be 0.0004 away from the game's at their end. It divides by their length with an instruction that is only right to 12 bits (`rsqrtps`), and ours with the right length.
- **Places of bones** are equal in the test with its own operators. In files, the last number of half of the matrices is not 1 but between 0.99999976 and 1.0000002, and the game multiplies the middle of the triangle by it. The reader leaves it out. The limit in the test is 0.0000003 for each unit from the middle of the world, so 0.02 units at 30,000.

**With the rest of cloth:** for a while `tests/cloth/pair.rs` had `Cloth::run` in place of the game's operators, but for the one of time. All 13 tests of `2-cloth` passed, in release. That change is not in the branch, as the file belongs to that slice.

**Planted errors:** 17, one after the other, in the order of adding, offsets, weights, normals, which vertex goes where, the speed of held particles, and the middle and the axes of triangles. The tests against the game found all. The unit tests, which are all that CI can run, missed 4: three that only change the last bits or need four bones, and an offset that does not turn. They have one that turns now.

## Not tested

- Nothing was seen in the running game or drawn, as no cloth falls yet.
- Cloth in which something is nowhere (NaN). The original copies vertices by multiplying them with 1 and 0, so that an infinite part makes the others NaN. Ours copies them as they are. Both are torn cloth, which follows the bones from then on.
- How long it takes. The original has the same loop unrolled many times; here it is there once, and nothing measured says that it is too slow.

## Decisions

- **One public function.** What each operator does is private, so whoever lets cloth go by cannot forget one, and a new kind of operator does not compile until somebody decides what it does.
- **The order of adding is the game's.** `glam` adds the translation last, the game second. That is why `put` and `chain` exist: with them, all vertices are equal to the last bit.
- **Particles without any fixed ones.** `hclMoveParticlesOperator` then sets the place before to the new place as well, so they get no speed. No file is like this: every piece of cloth was compared, and all have fixed particles. So it is left out.
- **Buffers have no place of their own.** In the original each has a matrix, for meshes. Those of all files are at the middle of the world, or vertices would not be equal.

## For `CHANGES.md`

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Bones that hang on triangles of hair and clothes | Estimates the length of their axes, so that what hangs on them is up to 0.04 % too large or small, and moves them by what is rounded in files | Has the right length and place | Nobody | `bones_follow_any_triangle_as_in_the_game` and `all_cloth_follows_bones_as_in_the_game` in `crates/f4-oracle/tests/cloth_skin.rs` |

## Ledger

Done with `cargo xtask mark -`: all 74 rows of the slice in `Havok-cloth`.

| Status | Rows | What |
|---|---:|---|
| `ported` | 35 | `f4_physics::cloth::skin::Cloth::{run, skin, copy, hold, move_bones}` with the tests above |
| `dropped` | 14 | Whether the small processors of the PlayStation 3 can run an operator |
| `dropped` | 18 | Writes down which vertices and bones an operator uses. Files have that already, and the reader takes the bones from there |
| `dropped` | 4 | Says that operators need no memory of their own |
| `dropped` | 3 | Destructors |

The `init_hcl...Class` and `finishLoadedObject...` of these operators stay `todo`: they describe classes, which is slice 29.

## Slices that should follow

- `2-cloth-solver` (slice 27), and then the lines above wherever somebody has an actor.
- The documentation of `crates/f4-physics/src/cloth.rs` still says that `skin` is empty. That file is not of this slice. Whoever joins the two changes the sentence.
- `crates/f4-oracle/tests/cloth/pair.rs` can then use `Cloth::run` in place of the game's operators. It is one line in `Worn::frame`'s closure there.
