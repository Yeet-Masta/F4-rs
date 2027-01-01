# 2-ai-faces: eyes, faces, and whom the head turns to (AI7)

`f4-ai` got its first dependencies, all from the workspace: `f4-core`, `f4-formats`, `f4-world`, `glam`, `slotmap` and `thiserror`. `f4-oracle` tests it, and has `f4-ai`, `f4-world` and `slotmap` for that. Nothing is new to the workspace.

## Result

| Module | What it does |
|---|---|
| `faces` | `Face` puts together what somebody feels, says and does with the lids, and gives how strong each of the 54 expressions is |
| `faces::emotions` | `Emotions` is the table in `FaceEmotions.bin`. `Feeling` goes from one emotion to the next by itself, in the table's eight ways |
| `faces::blinking` | When eyes blink, and how the lids follow them |
| `faces::variables` | Faces without expressions, which variables of a behavior graph move |
| `looking::eyes` | `Eyes` go to the target, dart around it, let go of it at the sides, and get tired |
| `looking::attention` | `Attention` has a target for each of six reasons and says which one counts. `HeadDelay` lets the head follow 0.4 seconds later |
| `looking::candidates` | Whether a head can turn to somebody, and who is most worth looking at |
| `looking::place` | At which point of somebody others look |

Nobody calls it yet. Keys and plain values come in, and no type knows a whole actor. A stage of the frame would do this, in this order:

1. `Attention::forget_missing`, and whatever sets targets. If one of these functions says that another target counts, `Eyes::look_at_new_target` and `HeadDelay::start`.
2. `HeadDelay::turn_to` with the place of the target, and `HeadDelay::update`.
3. `Eyes::update`. Its result goes to `Face::follow_eyes`, and if it says so to `Face::hurry_blink`.
4. `Face::update`, whose `shown` is for drawing.

Somebody whose head tracking is off has eyes without a target. The caller has to see to that, and to it that only actors are looked at for `Reason::Action`.

## Proof

14 tests in `crates/f4-oracle/tests/faces_move/` compare with the game (C1), and take 6 seconds in debug. 18 tests in `f4-ai` need nothing.

- **Emotions**: the owner's table and made-up ones with all eight ways, step by step, with random times.
- **Faces**: the whole of `BSFaceGenAnimationData::Update`, made by the game's own constructor, with random emotions, lines, blinks, closed eyes and settings. What the game reads from a line was replaced by made-up numbers.
- **Eyes**: the whole of `UpdateEyeTracking`, for one to three people at once, with random heads, places, settings and wishes.
- **Targets**: random sequences of everything that sets or ends a target, in third and first person.
- **Who is looked at**: `CanHeadTrack`, `ComputeTargetDesirability` and the choice of the best, with made-up people and lists.

All results are equal bit for bit, with one exception: a curve through emotions that begins in its middle has no tension here, while the game takes the number of an emotion for one. That is at most about 1e-42.

**Planted errors:** 33. Tests found 31. The two others change no result: `<` for `<=` where the value is then added or subtracted as 0, and a place that is set while the head does not turn.

**Not tested**

- Nothing was seen in the running game, or drawn.
- What `SetLipSynchAnimResource` does (`begin_line`, `finish_line`) is done by hand in the test, with the game's own functions for the emotions.
- The setting `bBlendPCapEmotions`, which weakens emotions while somebody speaks. It is off in the game, and belongs to the reader of lines.
- The sine comes from Rust on both sides.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Eyes of the 16th to 30th person nearby | Keeps the states of only 15, as it copies half of the list. The others never dart away from their target | All eyes dart | Eyes in crowds are a little more alive | `eyes_of_the_sixteenth_person_dart_too` in `crates/f4-oracle/tests/faces_move/eyes.rs` |
| Eyes of more than 30 people, and heads of more than 32 that get a new target at once | The eyes of the others do not move. The heads of the others turn without the delay | There is no limit | Large crowds | None |
| A table of emotions with a curve that takes no time, or that names emotions which it does not have | Never ends, or reads beyond the table | Is refused | Mods with a broken `FaceEmotions.bin` | `a_table_that_does_not_fit_is_refused` in `crates/f4-ai/src/faces/emotions.rs` |
| A curve through emotions, after which nothing follows | Goes back a little in each frame, or never ends | Stands still at its end | Mods with such a table. The owner's has none | None |

Found and kept, as it changes how people look and the owner has not been asked:

- **Eyes never get tired.** They do so only if the offset is exactly `fEyeLeftRightMaximumTexCoordOffset` and its like, but with the game's settings they end before those places, or behind them.
- **Eyes dart up and down by the distance that was meant for the sides**, and the other way around, as the head's x axis points up.
- **The eyes of a tilted head** are a little off: the game takes directions of the head for some of the world.
- Somebody who fights never gets a target for `Reason::Combat`: nothing calls the function that sets it. Fighters look where their combat controller says.

## Ledger

161 rows are closed: 144 of the 193 that the map has for slice 7, and 17 from elsewhere.

| From | Rows | Which |
|---|---:|---|
| Slice 30 (`conversation`) | 2 | Set and end the target of a dialogue, `0x140e45380` and `0x140e455d0` |
| Slice 19 (`equipment`) | 1 | `ComputeTargetDesirability`, `0x140dc1460` |
| `shared-facegen` | 14 | Blinking, and what puts a face together. The map counts blinking to slice 7, but its rows are in this ledger |

**49 rows of slice 7 belong elsewhere and are still open.** So slice 7 has nothing left, slice 19 has 2 rows fewer, with the next table, and slice 30 has 2 fewer.

| Goes to | Rows | Which |
|---|---:|---|
| New: **head-tracking**, see below | 10 | `0x140dadf50 0x140db05a0 0x140e3c660 0x140e3c6b0 0x140e3c710 0x140e43eb0 0x140e43ed0 0x140e462f0 0x140e46320 0x140e46340` |
| F2 (`facegen`): loading heads, finding eyes in models, tints, lines | 19 | `0x1409c2a40 0x140d9c3f0 0x140da21d0 0x140dae080 0x140db9360 0x140e461d0 0x140e461f0 0x140e46270 0x140e47bf0 0x140e494a0 0x140e627d0 0x140e62880 0x140e631c0 0x140e6c590 0x140e6ce20 0x140eb8a80 0x140eb8aa0 0x140eb8ac0 0x140f11ff0` |
| 9 (`movement-control`): the direction that the whole body faces | 11 | `0x140dafad0 0x140dafb20 0x140dafb70 0x140dafbc0 0x140dafbe0 0x140dafc50 0x140dafcc0 0x140dafdc0 0x140dafed0 0x140dc3a30 0x140dc3af0` |
| 16 (`actor-graph`) | 6 | `0x1409c5010 0x140dc49c0 0x140e660b0 0x140e6aaf0 0x140e785d0 0x140e785f0` |
| 61 (`vats`): faces when V.A.T.S. ends | 1 | `0x1409dd800` |
| Scripts: `ChangeAnimFaceArchetype` | 1 | `0x140db93b0` |
| 2 (`actor-values`) or records: whether somebody is a child | 1 | `0x140da7660` |

Marked with `cargo xtask mark -`, from two lists with a line for each function. The ledger has their contents.

## Slices that should follow

1. **head-tracking**: `ProcessTracking` (`0x140dc15f0`, 2,950 bytes), which the map has in slice 19 because of a word in its name, and the 10 rows above. It runs for each actor in each frame: it chooses between the target of a scene and the default one, picks a new default target, lets the whole body turn if the head cannot, and looks along the path if there is no target. All that it decides with is in `looking`. It needs detection, paths, scenes and the behavior graph.
2. **Lines** (F2): `UpdateChannelsFromLip` and `LipSynchAnim::GetPhonemesForTime`, which give the numbers for `Speech` and `VariableFace::update`. `f4_formats::voice::Lips` has the files.
