# 2-graph-clips: poses and movement out of behavior graphs (H9, slice 20, steps B and C of M6.5)

`2-behavior-graph` said which clips play, at which time and with which weight. This makes a pose and a movement of the whole character out of that.

The branch began at `origin/claude/2-train7`, which is in `main` now. No dependency was added.

## Result

| One can | With |
|---|---|
| Let time pass, and get events, movement and pose | `Graph::play(seconds)`, which gives `Played { events, motion, pose }` |
| Know which bones the pose has | `Project::skeleton()` |
| Let time pass without working out poses, as for somebody far away | `Graph::step(seconds)`, as before |

`pose` has each bone in the space of its parent, as `f4_animation::Pose` does. `motion` is how the character moved in this step, seen from where it was before. The game keeps the place of the character in the world and changes that; here whoever owns the character does it.

| File | Holds |
|---|---|
| `graph/clip/pose.rs` | The pose and movement of a clip at its time: loops, backwards, mirrored, added to others, the last moments of another clip, and echoes |
| `graph/blend/mix.rs` | Poses of which some bones are missing, and how several become one: by weight, in layers, as a fade, or some bones of another |
| `graph/blend/played.rs` | The way from the leaves of a graph to its root |

An **echo** is what a clip played before it began again. It fades out while the clip already plays anew.

The brief also names clips with speed, triggers, steps in time with each other, choosing by a variable, and the graph of a weapon in place of one. `2-behavior-graph` has all of these, and the tests here go through them.

## Proof

`crates/f4-oracle/tests/graph_poses.rs` has 8 tests, all C1: the game runs its own graph in the test's process, and ours gets the same random events, variables and steps, each from a fixed seed. After each step every bone and the movement are compared.

| Test | Who |
|---|---|
| `people_on_foot_move_their_bones_as_in_the_game` | A person who walks, runs, sneaks, jumps and turns |
| `people_with_a_weapon_move_their_bones_as_in_the_game` | The same with a weapon that is aimed, fired and reloaded, whose graph is added |
| `people_in_cover_move_their_bones_as_in_the_game` | Going into cover, shooting out of it and leaving it |
| `the_arms_of_the_player_move_as_in_the_game` | What one sees in first person |
| `creatures_move_their_bones_as_in_the_game` | A brahmin and a dog |
| `machines_move_their_bones_as_in_the_game` | A robot and a vertibird |
| `doors_and_weapons_leave_their_bones_at_rest` | A door and a minigun, whose graphs only play animations of their meshes |
| `every_project_moves_its_bones_as_in_the_game` | 214 projects, for a shorter time each |

All together take 24 s in debug, on 8 threads. `F4_GRAPH_RUNS=12` runs each character with 12 seeds, and was equal as well.

**Tolerance.** The same bits are not possible, as the game divides and takes roots by way of estimates of the processor.

| What | May differ by | Largest seen |
|---|---|---|
| A rotation, a size, or a place as a part of its distance | 4e-5 | 3.7e-5 |
| Movement of the character in a step, beside that | 4e-4 game units | |
| The time in a clip, where a bone jumps in the animation, or turns by half a turn | 2e-6 s | 2 bones in 12 runs of people in cover |

- The largest estimate is in rotations that are unpacked. The game uses our code for that in these tests. `animations.rs` compares it on its own.
- 19 functions of the game that turn bones after the graph, or shift an animation, do nothing in these tests, as ours do nothing yet.

### What this found in the code of `2-behavior-graph`

Both are repaired here.

1. **What plays between two states began again at the wrong times**: always, unless the transition resets. In the game it does whenever it played already. The C++ of `hkbGeneratorTransitionEffect::activate` has the comparison wrong, and the machine code says it (it compares with 1, which `computeSelfTransitionMode` only gives for what does not play yet).
2. **A modifier that is switched off or on by a variable was heard only once.** In the game it stays noted until the list of what is active is made again. The seed of a person was off by 1.5 ms of a clip after 668 steps.

### Planted errors

34 errors were put in one by one, with the unit tests and seven of the tests with the game run for each (not the one for doors, whose bones never move).

| Found | By |
|---:|---|
| 24 | The tests with the game, 9 of them also by unit tests |
| 7 | Unit tests alone |
| 3 | Nothing, in the first round |

The three are found now: which layer moves the character first, and that what plays between two states begins again, have a unit test each. The switch of a modifier is seen with the seed that people on foot now have.

## What the game's files do not use

Counted over all graphs of the owner. These are not built, and a file of a mod could have them:

- Blends: a last child that is subtracted, a weight below which the pose at rest is mixed in (always 0), children that keep step by their speed, movement of a child that is added.
- Characters: a size other than 1, an alignment bone, partitions of a skeleton.

No clip goes there and back either (mode 3). That is built, and has no test for its pose.

One blend asks for all bones (the vertibird), and 50 clips ask to go on with the movement after their end. Both are built.

## What is not there yet

- **Modifiers that turn bones**: looking and aiming at something, twisting, feet and hands on things, mirroring after the fact, jiggling, ragdolls. They hold their place. `graph-bones` and the slices for ragdolls need to change the pose between two nodes, for which `Graph::output` is the place.
- **`BSOffsetAnimationGenerator`** (5 files): its child plays, without the shift.
- **Numbers in an animation that are not bones** (float slots). Nobody reads them yet.
- **Fewer bones for who is far away.**
- **Animations from outside** below `DynamicAnimationTaggingGenerator`: the clip is at rest until there is one.
- **Events in the sequences of meshes**, as before.

## What was not tested

- No DLC files: the brief does not name them. So `creatures_act_as_in_the_game` in `graph_steps.rs` fails here at the angler. It did before this work too.
- 7 of 14 tests in `animations.rs` and 4 of 10 in `pose_tools` fail here, and fail with the same numbers in `main` without this work. 9 of them expect more files than `exe base meshes` has, or count what is in them. Why `feet_stand_on_the_ground_in_the_same_way` and `limbs_reach_the_same_places` fail was not looked into.
- Going on with the last moments of another clip (`find_way`), some ways of adding, and a mask on a child that plays alone have unit tests only. Random events did not show a difference there.
- The pose that the game draws in the end, with its modifiers. Only what comes out of clips and blends is compared.
- Speed was not measured.
- Files of mods.

## Decisions

- **Movement as a difference.** The game mixes places in the world. Mixing the differences gives the same, and needs no place of the character in the graph.
- **The skeleton belongs to the project.** `Project::load` reads it from the file that the character names, and a project without it is an error. Before, the file was not looked at.
- **An animation that cannot be read leaves its bones at rest** and is no error, as one bad file of a mod should not take away a whole character.
- **Level:** locked for movement, as it decides where somebody is, and feel for poses.

## Files of others that changed

`graph.rs`, and `active`, `family`, `look`, `machines`, `node`, `project`, `read`, `tests` and `transition` in `graph/`; `mirror.rs`; `f4-oracle/src/havok/behavior.rs`. All of them are of tasks that are merged.

`graph_steps.rs`: `damaged_files_do_no_harm` tries 600 graphs in place of 400. A project now has one more file that can be damaged, so fewer of them run at all. What it demands is the same.

## Rows for `CHANGES.md`

| What | Original | Here | Level |
|---|---|---|---|
| An animation in a graph that cannot be read | Not looked at | Its bones are at rest, and its time and events still count | Free: no file of the game has one |
| Dividing and roots in poses | Estimates of the processor | Exact | Free: below 4e-5 |

## Ledger

129 rows in `Havok-behavior`, with `cargo xtask mark - < marks.tsv`: 35 `ported`, 41 `dropped`, 53 `generated`.

Open on purpose:

- **Registering classes** (`init_...`), and getting, setting and making internal states (`...InternalState`), which belongs to saving a graph.
- **`isValid`** of each class. The graph asks for it only if `checkNodeValidity` is on, and who turns that on was not looked into.
- **The other tracks** of an output (`blendInTracks`, `blendInPaletteTrack`, `blendInSparseTrack`, `normalizeTracks`, `scaleTracks` and so on). Feet, hands and ragdolls need them.
- `blendInFloatSlots`, and the sequences of meshes (`BGSGamebryoSequenceGenerator`).

People need layers, the switch of bones and the fade through something else, so these are built here too. Their rows belong to slice 22, and are not marked. Ready for it, with tabs between the columns:

```text
ported	f4_animation::graph::blend::mix::Output::layers crates/f4-oracle/tests/graph_poses.rs::people_with_a_weapon_move_their_bones_as_in_the_game	0x141fcda20 0x141eeaf70 0x141fd02b0 0x141fd0580 0x141fd0920 0x141fd0cc0
ported	f4_animation::graph::blend::mix::Output::take_bones crates/f4-oracle/tests/graph_poses.rs::the_arms_of_the_player_move_as_in_the_game	0x1420052e0 0x141f5ed60
ported	f4_animation::graph::blend::played::output_of_transition crates/f4-oracle/tests/graph_poses.rs::people_in_cover_move_their_bones_as_in_the_game	0x1419beb00 0x1418d38d0 0x1419bec40
ported	f4_animation::graph::blend::played::output_of_transition crates/f4-oracle/tests/graph_poses.rs::people_with_a_weapon_move_their_bones_as_in_the_game	0x141f646a0
```

## Slices that should follow

1. **Modifiers that turn bones** (`graph-bones`), first of all looking and aiming. People with a weapon need it to look right.
2. **Ragdolls**, which mix with the pose of the graph.
3. **The rest of layers and offset** (slice 22): `BSOffsetAnimationGenerator`.
4. **Who moves the character**: take `motion` into the world, with collisions.
5. **Saving graphs**.
