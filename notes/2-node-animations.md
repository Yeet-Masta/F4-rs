# 2-node-animations: meshes that move by themselves

No new dependency, and no other task was needed.

## Result

`f4_scene::moving` runs what is in a mesh file: doors, machines, lamps, signs and effects.

| File in `crates/f4-scene/src/moving` | What |
|---|---|
| `clock.rs` | The time of a controller: it starts again, goes back and forth or stays at the end. Particles use this one too now |
| `keys.rs` | Keys and the curves between them: straight, with directions, with tension, in steps; rotations as a whole or as three angles |
| `path.rs` | Ways that something follows, by time or equally fast, turned to where it goes, leaning in curves |
| `sources.rs` | What interpolators give, and what they gave the last time |
| `mixing.rs` | One value from several sequences, by weight, by how far each has come in, and by priority |
| `sequences.rs` | Sequences such as `Open`: starting, fading, stopping, going on where they were, texts |
| `changes.rs` | `Change`: a block and its new value, and `Event`: a text that was passed, or the end of a sequence |
| `build.rs` | Finds out which controller and which sequence changes what |

`Moving::new(&mesh)` is for one thing in the world. `update(now)` gives what has changed, and `events()` what happened. `Change::place` puts places, and whether something is shown, into a `Nif`, so that `f4_scene::mesh` sees them. All else is plain data.

**What is changed:** places, whether something is shown; color, brightness and reach of lamps; what a camera sees; ten numbers and the color of effects; 17 numbers and two colors of surfaces; the alpha threshold; modifiers of particles that go on and off, nine of their numbers, and when emitters work; nine numbers of lightning.

**Scripts:** `Moving::play` is what `ObjectReference.PlayGamebryoAnimation` does: all sequences but `Idle` stop, and this one starts, at its beginning or where it was, at once or little by little. The console's `PlayGroup` and its relatives do the same. `Moving::begin_idle` is what happens when a thing gets into the world.

**Particles** have no clock and no keys of their own any more: `particles/clock.rs` only says when emitters work.

**`f4 view`** shows each mesh as it is when nobody has used the thing yet (`moving::at_rest`), in one line of `library.rs`. Before, it showed what the file has, which is where the artist left it. Nothing moves there yet: see below.

## Proof (C1)

`crates/f4-oracle/tests/moving_meshes.rs`. The game loads each mesh with its own classes, and both run it for 80 steps of random length, up to 0.4 seconds. About every fifth step, both do the same: the script function, start, stop, fade out, go over from one sequence into another, another weight, another phase, or all clocks from the start. Half of the meshes begin with the game's `InitNonNPCAnimation`. After each step the test compares everything in the scene that can change, also what should have stayed.

| Test | What is special |
|---|---|
| `meshes_move_as_in_the_game` | The owner's files as they are |
| `meshes_with_rare_things_move_as_in_the_game` | The same files, changed in memory: rotations with curves and steps, tension, all flags of ways, priorities, other speeds, and mixing that only takes the strongest |

**Over all files** (`F4_ALL_MESHES=1`, debug):

| Test | Meshes | With sequences | Sounds | Ends | Times of emitters | Numbers that are the same to the last bit | Nearly |
|---|---:|---:|---:|---:|---:|---:|---:|
| The files as they are | 2,867 | 1,133 | 14,149 | 4,380 | 52,159 | 73,823,451 | 582,383 |
| With rare things | 2,867 | 1,133 | 13,924 | 4,345 | not counted in this run | 73,858,891 | 546,943 |

Sounds and ends are compared with the game's `PlaySequenceSounds`, for which each text got a name of its own. What time it is for emitters is compared with the controller in the game.

What is not the same to the last bit differs by less than 2 in 100,000. These are rotations, whose sines and products are not in the same order, and sums of mixed values. An alpha threshold can differ by 1, as it is cut off to a whole number.

The daily run takes one mesh of eight, all doors of vaults, which have most of the ways, and the nuclear explosion of the start, whose rotations have tension: 366 meshes in 29 seconds in debug, for both tests together. `F4_ALL_MESHES=1` takes all.

**Planted errors:** 21, in the clock, the keys, mixing, sequences, ways, and who changes what. 14 were found at first. Five were missed and each has a test now that finds it: continuity the wrong way around (the daily run had no such rotation), a text exactly where a sequence starts again, a sequence exactly at its end, progress beyond the end of a way, and a threshold that is rounded. The last two change nothing: one only looks at a key whose value is known already, and the other at the order in which sequences take their turn.

Other tests that use what has moved, in debug: `particles` (2 tests, 181 s beside other builds), and `layers` with those of effects (6 tests). They pass.

## Found, and not changed

For "Found, and not changed yet" in CHANGES.md. All of them are ported as they are.

| What | The original | Who could notice | Where |
|---|---|---|---|
| The end of a curve of positions or colors | After the last key, it goes on by the direction of that key, and the next time it looks there, it takes 0 for the time of the next key. So things jump, and then move on slowly to the other side, if a sequence is longer than its keys | The beam of the laser musket, whose color goes to two thirds after a shot. Most keys have no direction at the end | `Value::after` in `moving/keys.rs` |
| Ways without a rotation | What goes along a way takes its rotation and size from the object before it in the list | The large doors of vaults. They were made with that, so a repair could make them look wrong | `Values::pose_after` in `moving.rs` |
| Two sequences, one of them with a higher priority | That one counts alone as soon as it is fully there, even with a weight of 0. With three, it does not | Nobody: all priorities in the files are 0 | `Mixer::shares` in `moving/mixing.rs` |
| Going over from one sequence into another | The first one jumps to its start and stands still there | Nobody: nothing in the program uses it | `Moving::blend` |
| A text exactly at the end of a sequence | Is never passed | A sound there is never played | `Sequence::passed_texts` |
| Texts while a sequence comes in little by little | All of them are passed at once when it is there | Scripts that give a time for that | the same |

## Differences on purpose

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Mixing that only takes the strongest of three or more | Still counts one that has stopped, and then nothing changes any more | Only counts those that run | Nobody: no file has it | None, as the game cannot say what is right. The test only has it with up to two sequences |
| A closed way whose upper side may flip | Smoothing can give axes that are not at right angles, and it makes a rotation of these | The same axes, but another rotation of them | Nobody: no file has it | None. The test leaves it out |

## Not done, and not tested

- **B-splines.** None of the owner's files has one, and `f4_formats::nif` refuses blocks of these classes, as it did before. The 2-map-engine note has them in slice 43, with other blocks that no mesh has. Their rows are still `todo`.
- **Treads, accumulated places, sequences that are kept in step by `morph` texts, poses in between, sequences from files of their own (`.kf`)**: no file of the owner has the first two, no text begins with `morph`, and nothing outside of the original's own library calls the others. Still `todo`.
- **Lag bones** (`BSLagBoneController`, 60 controllers): they need places in the world. They belong to slice 1 of the map, the tree of nodes.
- **Lightning:** its numbers are given, but not compared, as the game needs other threads for it.
- **What is in a `BSMasterParticleSystem`** stands still: time only goes on there while something makes particles with it, which is slice 11 of the map.
- The game also hides the lamps in a `BSValueNode` when it hides the node. All else in it is hidden here as well. No difference showed in any file.
- Eight meshes were left out, as the game does without lag bones and lightning in the test, and then loses the controllers behind them.
- `Moving` runs in time that goes on. If time stands still and somebody changes a sequence meanwhile, lamps get their new reach here at once, and in the game at the next step.
- No picture was looked at: the profiles of this task have no textures. `at_rest` is tested with a made-up door only, and that doors are closed comes from reading `PlayOpenCloseAnimHelper`.
- Nothing was compared with the running game (oracle D).

## What others need to know

- **A thing in the world** keeps one `Moving`, calls `update` and then `events` once in each frame, and can drop it from its list once `events` has said that all is over and `is_empty` or nothing without a sequence is left.
- **Sounds:** `Sound::new(&text)` has the descriptor and the node. The game asks for the node `AttachSound` if there is none.
- **Behavior graphs** start sequences by `BGSGamebryoSequenceGenerator`. They need `Sequence::texts` with their times, `duration` and `repeats`, and set the weight by `Moving::set_weight`.
- **Saves** keep the offset, the state, two times and the held time of each sequence that runs (`SequenceSaveGame`). `Sequence` has all five, and nothing gives them out yet.
- **The script function** has three complaints: `has no 3d and cannot have an animation played on it`, `has no animation controller manager and cannot have an animation played on it`, and `does not have an animation named "%s"`. `Moving::play` gives false for the last.

## Slices that should follow

1. **Let things move in `f4 view`**: `Things` stay as they are from picture to picture now. Places of parts, looks and lamps have to come from `Moving` each time. `LookChanges` can go then, as `Moving` has the same changes.
2. **Particles in sequences**: `particles::System` has to take `Births`, `Active` and the numbers from `Moving`. 242 of the 374 systems that are placed wait for that.
3. `PlayGamebryoAnimation` for scripts, in the class `ObjectReference`.
4. Doors, containers and things that break: `BGSOpenCloseForm` and `BGSDestructibleObjectForm` start and stop sequences.

## Rows of the ledger

397 rows, all by `cargo xtask mark -`. 96 are `ported`, and 301 `generated`: constructors, destructors, copies, lists of keys, questions for the class, and functions that only say that a value is of another kind. 21 of the `ported` ones were that before, and only their path is new, as the clock and the keys have moved.
