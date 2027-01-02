# 2-bones-dlc: bones that swing and feet on the ground, with the files of all DLCs

No new dependency. Begun at `claude/2-train14`. Follows `2-graph-bones`, and closes what its section "What was not tested" says about the files of the DLCs.

## Result

With all files of the DLCs, neither loose bones nor feet differ from the game in any run, and no exception is left for them: `SWARM` and `rarity` are gone.

| What differed | Cause | Whose | Repair |
|---|---|---|---|
| The swarm of Nuka-World, 2 to 30 units | It sets mass, stiffness, damping, and how far a bone may stretch or shrink by variables. Only the list of bones was bound | Ours | `aim/jiggle.rs`: all nine members of a group can be bound |
| Cave cricket and mirelurk: how the body turns with the ground | If the slope differs by more than 0.001 from upright, but by less than a turn that counts (0.0045 radians), the original leaves the last turn in `Stand::turn`. Ours set it to none | Ours | `feet/ground.rs` |
| Long arms of robots, up to 0.12 radians | The game estimates a root when it unpacks a rotation | The game's rounding | The test takes the estimate out of the game, see below |
| Feet of the super mutant, behemoth, fog crawler and feral ghoul, with our seeds | The same | The game's rounding | The same |

The seeds are new, so the steps of the angler and the power armor that differed on the owner's machine did not come back as such. Both are among the modifiers that ran 40 times and agree.

The ground does not have to be shifted in the tests, as no foot is left for which rounding decides.

### The estimate, and how it grows

`hkaSignedQuaternion::unpackSignedQuaternion24`, `32`, `40` and `48` find the fourth part of a rotation by `rsqrtps` without a step to improve it. So each key of an animation is up to 3.7e-4 too long or too short, and ours is exact. `animations.rs` already says so, but not what follows from it:

- A modifier that goes from the model to a bone and back scales the way between the two by that length again and again. Along an arm of seven bones, this moved a joint by 0.03 units in the first step, where ours moved it by 0.01.
- Springs let it grow. Two copies of the game's own arm whose character was shaken by up to 0.005 units and 0.0003 radians were 17 times further apart after one step of 0.1 s in one case. Before the repair, the largest errors in the tests came from such steps too.
- Once the game unpacks exactly (`graph_bones/exact.rs` puts our `Packing::unpack` in its place, which `packed_rotations_are_the_same` in `animations.rs` compares with the game's), the same seeds stay below a third of the old tolerance.

`rsqrtps` gives other digits on other processors, so the game itself does not act quite the same on all of them.

## Proof

C1, release, `exe base plugins dlc`:

| Test | `F4_BONE_RUNS` | Modifiers | Steps | Differ | Worst, as a part of what was allowed then |
|---|---:|---:|---:|---:|---:|
| `loose_bones_swing_…`, settings of the files | 40 | 800 | 80,000 | 0 | 0.30 |
| `loose_bones_swing_…`, other settings | 40 | 1,600 | 160,000 | 0 | 0.30 |
| `feet_stand_on_the_ground_…` | 40 | 2,080 | 264,000 | 0 | 0.55 |

No step needed a nudge. All 12 tests of `graph_bones` pass, in about 40 s on one thread.

- **Seeds** come from the path of a graph, the number of its modifier and the round. Other files change nothing.
- **Tolerances are smaller**: for loose bones half, for hands a fifth, for what turns by a given angle a quarter. `SPINE` is gone. Its reason, and that of some others, was this estimate and not what was said there.
- **`F4_BONE_FILES`** lets only graphs run whose path contains it.

One thing in the test with other settings is left out, now by what the file says and no longer by the kind of modifier: a bone turns its parent only if it does so in the file. Bones of the swarm and of people can be 0.0001 units from their parent, so that only the rounding of their place in the world gives a direction.

### Planted errors

Nine, each found: a variable for the mass that is not bound (game and unit test), the damping bound to the mass (both), the limit for shrinking bound to that for stretching (unit test only), weights that move 1 % too far (both), a wrong length to the children (game only), a turn of the body of 0 that counts (unit test; the game's needs about 10 runs to meet it), another limit for even ground (game), a body that slows down otherwise (game), and the game with its estimates again (game, 2 of 40 and 1 of 52).

## What was not tested

- **Looking with settings that no file has** (`other_settings_…`) still differs in 5 of 170 modifiers if each runs 5 times: seeds 719397091 (raider), 568181154 (deathclaw), 2559406820 (Dogmeat), 4278713290 (FEV hound) and 1037487542 (mole rat). Once each, as by default, all agree. With the estimates gone, aiming agrees to 0.003 of what is allowed but looking only to 0.63, so something else may be behind it than rounding. `aim/look.rs` was not part of this task.
- Another processor than that of the cloud.
- Files of mods.

## Decisions

- **Level:** feel. Ours unpacks rotations exactly, as before: the game's estimate is an error that differs between processors.
- **The stale `Stand::turn` is kept** as in the original, as whoever moves the character for its feet will read it.

## Rows for `CHANGES.md`

None. The exact root is in the row about estimates of the processor in `notes/2-graph-bones.md`.

## Ledger

No row changed. The functions were `ported` already, and their rows name functions that are still there.

## Found beside it

`cargo test --workspace --lib` fails in `f4-formats` at `json::write::tests::in_one_line` and `with_a_line_for_each_member`: another crate turns on a feature of `serde_json` that keeps the order of members. With `-p f4-formats` they pass.

## Slices that should follow

1. **Looking, without estimates**: take the seeds above, and the exceptions `ROUNDED` and `STRAIGHT_DOWN`, and find out why it is so much less exact than aiming.
2. `graph_poses.rs` can use `exact.rs` too, and get smaller tolerances.
