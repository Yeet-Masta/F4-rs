# 2-behavior-start: the game's own behavior graphs in tests (rest of M6.0)

No new dependency. Nothing is ported, and no ledger row is changed.

## Result

**The game runs the owner's behavior graphs in the test process (C1)**, on one thread, without a window and without recording anything. M6.5 does not need C2.

`Game::behaviors` starts what graphs need, and `Behaviors::character` loads a project with its skeleton, graph and animations. Everything after that is the game's own `BShkbAnimationGraph`:

| One can | With |
|---|---|
| Set and read variables | `set_real`, `set_integer`, `real`, `integer` |
| Send events, and hear which ones it knows | `send`, `events` |
| Let time pass, and get what comes out | `step` |
| Add the graph for walking or for a weapon, with its folders of animations | `add_graph` |
| Ask which states are active, for how long, and whether they are still changing | `states` |
| Ask which animations play, at which time, with which weight | `clips`. This is the game's own `QueryAnimations` |
| Ask for the pose, bone by bone | `pose` |
| Ask which parts of the graph are active | `nodes`, `classes` |

All answers are plain data that can be compared, so our own graph can be asked the same.

- **Things**: a door (`GenericBehaviors\OpenClose`) and 269 other projects outside the folders of actors and critters.
- **Creatures**: a brahmin stands, and starts to walk. A crow flies.
- **People with a weapon**: a raider stands, walks, draws an automatic rifle and fires it, with the event `WeaponFire`.

There are 342 projects in the archives of the game and its add-ons. The game refuses 22, as files that they name are in no archive; 17 of these are left over from a `_TestCharacter`. **The other 320 run**, and were sent every event that they know.
All tests together take 10 s in a build for debug.

## Proof

12 tests in `crates/f4-oracle/tests/behavior`, all ignored by default. What is expected comes from the files, read by `f4_formats::hkx`.

| Test | What it shows |
|---|---|
| `graphs_begin_in_their_first_state` | More than 300 graphs begin in the state that the file names |
| `events_lead_where_the_file_says` | Each plain transition from there leads to its state, and the events for entering that state come out |
| `variables_begin_with_the_values_of_the_file` | More than 500 variables |
| `animations_end_when_their_file_does` | 8 animations that play once stop at the length in the file, less what the graph crops |
| `a_walk_begins_again_after_its_length` | One that repeats. It is in two folders with different lengths, and the first folder counts |
| `what_nothing_moves_stands_as_its_skeleton` | The pose without an animation is that of the skeleton file |
| `a_brahmin_starts_to_walk_smoothly` | The weights during a transition are `t * t * (3 - 2 * t)` over the duration in the file, and how long it lasts |
| `variables_change_how_a_raider_moves` | One variable chooses between walk, jog and run. Another blends by the places that the file gives to animations |
| `a_raider_walks_and_fires` | The whole way to a shot |
| `added_graphs_are_those_of_the_lists` | The number that the game gives a graph with its folders is that of a list among the owner's files |
| `two_runs_answer_the_same` | Every state, weight, event and bone is the same, bit for bit, for four characters over up to five seconds |
| `every_project_runs_and_every_class_is_reached` | The table below |

Two processes gave the same 880,000 values as well, apart from the spelling of one name (see below). That was tried once by hand. Each test also passed alone, and all of them in three other orders.

**Planted errors:** 27 in what reads the answers, of which 21 were found: half the time, another track of the pose, place and size swapped, speed and weight swapped, weight of the pose and of the movement swapped, the state before, another time, lost events of a step or of `send`, one event less,
names and payloads swapped, folders in reverse, the number of a graph not turned round, no bones, a fraction set as a whole number, a whole number read as yes or no, transitions not counted, `send` that always says yes, parts of parts left out, nested classes unknown, and files cut in half. Three of these were missed at first, and the tests got stricter for them.

Missed, and why:

- Blocks of 31 instead of 32 animations: nothing in the tests plays more than 32 at once.
- Files of mods used too: there are none on this machine.
- A file that ends one byte too early, and one that is not read from the start again when it is opened twice: the last byte of these files means nothing, and the game opens each once.
- The length of the list of events read from the place of its capacity: both were the same.
- Numbers that are almost 0 not taken for 0 during calls: no value came out different.

## What M6.5 has to know

1. **Names ignore case, and the game keeps the spelling that it met first**, for everything in the process. Whether an event is called `readyState` or `ReadyState` depends on what was loaded before. Compare without case.
2. **`BSiStateTaggingGenerator` never runs.** When the game loads a graph, it puts a listener with the two tags on the state, and the only child of the generator in its place.
3. **People and most creatures have little in their own graph.** Movement and weapons are graphs that are added (`BSBehaviorGraphSwapGenerator`). Each becomes a state of `SwapTemplateState`, in the order in which they were added, from 1. State 0 is the pose of the skeleton.
   The events that lead into them begin with `g_`, such as `g_archetypeBaseStateStartInstant` and `g_weapForceEquipInstant`.
4. **The number of an added graph** is the checksum of its path (low half) and of its folders, joined with `|` (high half), in lower case. `AnimTextData\AnimationFileData\<number>.txt` lists its files. All 3,393 such lists belong to a graph among the files.
   Which folders go with which weapon is in the records of races (`RACE`). The ones in the tests were found through these numbers.
5. **Random numbers** of a graph begin with the seed 1321 for each character, so the choice of an idle is the same each time. Parts that use the game's own random numbers can be seeded with `Game::random`.
6. An event with the payload `Exit` and one with `Enter` for the same name cancel each other if they come in the same step. This was read and not tested.
7. `BGSGamebryoSequenceGenerator`, in 209 graphs, plays an animation of the mesh. Without a scene only its state can be compared, and not what it moves.

### The classes, and the order for M6.5

"Ran in" counts the graphs in which an object of the class was active, or belonged to an active part: 320 projects, and 5 characters with an added graph. For data of a transition or condition this means that the state with it was active, not that it was looked at. For the five classes of projects and characters, and the two `...DriverInfo`, it means that the game loaded them.

**81 of 82 classes ran.** The last one is explained above.

| Step | Classes | Functions that do work | Graph files that need nothing else, of 450 |
|---|---:|---:|---:|
| A: projects, states, transitions, animations of meshes | 17 | 179 | 134 |
| B: animations of skeletons, blends, selections, added graphs | 13 | 121 | 242 |
| C: modifiers that set variables and send events, and conditions | 21 | 87 | 323 |
| D: layers, other ways to blend, mirrored poses | 8 | 72 | 366 |
| E: modifiers that turn bones: looking, aiming, twisting, hands and feet | 16 | 74 | 401 |
| F: what needs a ragdoll. Better with M6.6 | 7 | 37 | 450 |

This order is a proposal. After A, 132 of the 274 graph files outside `actors` have all that they need; these are doors, switches and effects. The graphs of a brahmin need classes of C, D, E and F too, and those of a raider as well. After B it can be tried to let a creature walk with the rest left out, and after D a person, but whether the result is then the same was not tried: the counts come from the classes in the files. All graphs of things are done after E. Numbers of functions are those of `notes/1-hkx.md`.

| Class | `.hkx` files | Ran in | Step |
|---|---:|---:|---|
| `hkbVariableValueSet` | 778 | 325 | A |
| `hkbBehaviorGraph` | 450 | 325 | A |
| `hkbBehaviorGraphData` | 450 | 325 | A |
| `hkbBehaviorGraphStringData` | 450 | 325 | A |
| `hkbStateMachine` | 450 | 325 | A |
| `hkbStateMachineStateInfo` | 449 | 325 | A |
| `hkbStateMachineTransitionInfoArray` | 379 | 312 | A |
| `hkbBlendingTransitionEffect` | 378 | 312 | A |
| `hkbProjectData` | 342 | 320 | A |
| `hkbProjectStringData` | 342 | 320 | A |
| `hkbCharacterData` | 328 | 320 | A |
| `hkbCharacterStringData` | 328 | 320 | A |
| `hkbMirroredSkeletonInfo` | 328 | 320 | A |
| `hkbClipGenerator` | 235 | 133 | B |
| `hkbStateMachineEventPropertyArray` | 225 | 163 | A |
| `hkbVariableBindingSet` | 222 | 112 | B |
| `BGSGamebryoSequenceGenerator` | 209 | 205 | A |
| `hkbModifierGenerator` | 185 | 101 | B |
| `hkbClipTriggerArray` | 166 | 103 | B |
| `hkbBlenderGeneratorChild` | 160 | 108 | B |
| `hkbStringEventPayload` | 160 | 138 | A |
| `hkbBlenderGenerator` | 131 | 79 | B |
| `hkbModifierList` | 126 | 74 | B |
| `hkbBoneWeightArray` | 122 | 59 | B |
| `BSIsActiveModifier` | 109 | 40 | C |
| `hkbBehaviorReferenceGenerator` | 84 | 6 | B |
| `hkbEventDrivenModifier` | 84 | 45 | C |
| `BSAssignVariablesModifier` | 73 | 17 | C |
| `hkbEventRangeDataArray` | 67 | 20 | C |
| `hkbEventsFromRangeModifier` | 67 | 20 | C |
| `hkbManualSelectorGenerator` | 57 | 38 | B |
| `BSModifyOnceModifier` | 56 | 41 | C |
| `hkbBoneIndexArray` | 53 | 44 | F |
| `DynamicAnimationTaggingGenerator` | 48 | 6 | B |
| `BSBehaviorGraphSwapGenerator` | 47 | 52 | B |
| `hkbEvaluateExpressionModifier` | 46 | 13 | C |
| `hkbExpressionDataArray` | 46 | 13 | C |
| `hkbReferencePoseGenerator` | 45 | 83 | A |
| `BSTimerModifier` | 43 | 15 | C |
| `hkbKeyframeBonesModifier` | 42 | 38 | F |
| `hkbPoweredRagdollControlsModifier` | 42 | 42 | F |
| `BSEventOnDeactivateModifier` | 41 | 24 | C |
| `BSEventEveryNEventsModifier` | 40 | 9 | C |
| `hkbTimerModifier` | 38 | 6 | C |
| `hkbGetUpModifier` | 37 | 30 | F |
| `hkbPoseMatchingGenerator` | 37 | 37 | F |
| `hkbRigidBodyRagdollControlsModifier` | 37 | 28 | F |
| `hkbTwistModifier` | 37 | 8 | E |
| `hkbLayer` | 35 | 4 | D |
| `hkbLayerGenerator` | 35 | 4 | D |
| `BSRagdollContactListenerModifier` | 34 | 31 | F |
| `BSInterpValueModifier` | 31 | 14 | C |
| `BSLookAtModifier` | 31 | 27 | E |
| `BSGetTimeStepModifier` | 29 | 9 | C |
| `BSiStateTaggingGenerator` | 26 | 0 | B |
| `hkbDampingModifier` | 24 | 22 | C |
| `BSCyclicBlendTransitionGenerator` | 17 | 1 | D |
| `hkbFootIkControlsModifier` | 16 | 19 | E |
| `BSDirectAtModifier` | 15 | 3 | E |
| `hkbExpressionCondition` | 14 | 3 | C |
| `hkbFootIkDriverInfo` | 14 | 14 | E |
| `BSBoneSwitchGenerator` | 9 | 2 | D |
| `BSBoneSwitchGeneratorBoneData` | 9 | 2 | D |
| `hkbGeneratorTransitionEffect` | 9 | 3 | D |
| `BSRootTwistModifier` | 8 | 6 | E |
| `BSLookAtCapturePoseModifier` | 7 | 2 | E |
| `hkbMirrorModifier` | 6 | 1 | D |
| `BSOffsetAnimationGenerator` | 5 | 2 | D |
| `hkbHandIkDriverInfo` | 4 | 4 | E |
| `hkbJigglerGroup` | 4 | 1 | E |
| `hkbJigglerModifier` | 4 | 1 | E |
| `BSDirectAtCapturePoseModifier` | 3 | 1 | E |
| `BSEventOnFalseToTrueModifier` | 2 | 1 | C |
| `BSLimbCycleModifier` | 2 | 1 | E |
| `BSRandomAlarmModifier` | 2 | 1 | C |
| `BSSpeedSamplerModifier` | 2 | 3 | C |
| `hkbGetHandleOnBoneModifier` | 2 | 1 | E |
| `hkbHandIkControlsModifier` | 2 | 1 | E |
| `hkbStringCondition` | 2 | 1 | C |
| `BSPassByTargetTriggerModifier` | 1 | 1 | E |
| `BSReverseSpineTwistModifier` | 1 | 2 | E |
| `BSTweenerModifier` | 1 | 1 | C |

## How it works

- **Files**: the game has a list of all files with the place that each comes from (`BSResource::SDirectory2`). The test fills it with the 34,220 `.hkx` and `.txt` files of the game's own archives, which all come from one place that is ours. Whatever the game does with a file is its own code.
- **One function is replaced**: `IOManager::AddTask`. The game gives files for added graphs to a thread. Here each task is done at once, by the task's own function. This stays so for the rest of the process.
- **No scene**: the game moves as many bones as the scene has. It gets a list of as many bones as the skeleton has, each of which leads nowhere, and the game skips those.
- **Nobody owns the graph**, so looking and aiming have no target. `BSPassByTargetTriggerModifierInterface` is not started, as it cannot do without an owner. The game treats this as not enabled.
- Objects of graphs are read through the table of Havok's classes in `f4_formats::hkx`, which has the members that only the running game uses too.

## Not tested, or not possible yet

- Ragdolls, feet on the ground and everything else that needs a physics world. The parts for them were active, but had nothing to do.
- Targets for looking and aiming, and what depends on who owns the graph.
- What `BGSGamebryoSequenceGenerator` moves in a mesh.
- How far a character moves. The movement of the animation is the second track beside the pose, and nothing reads it yet. M6.5 will want it.
- Poses while an animation plays were only compared between two runs, and seen to change. `2-animations` compares sampling.
- Bones that are left out far away, and poses between two steps: each step is forced, as for somebody who is close.
- Saving and loading the state of a graph.
- Whether the numbers are those of the running game. Nothing was compared with it.
- Files of mods.

## Rows for CHANGES.md

None.

## For the main session

- HANDOFF.md, section 5: "Not tried" still names `.hkx` files and behaviour graphs. Both work now. Section 7: M6.0 is finished once `2-animations` has sampled an animation, and M6.5 can use C1.
- `crates/f4-oracle/src/imports.rs` is not mine, so `havok/behavior.rs` puts four functions of the C runtime in place itself: `_strtod_l`, `_strtoui64`, `_vsnprintf_l` and `vprintf`. They belong into `imports.rs`.
- `crates/f4-oracle/src/havok.rs` has a new function `ask` beside `call`, for functions that answer. `2-animations` may have added one too.

## Review against the skill `rust-port`

Over the whole diff: `test-`, `unsafe-`, `num-`, `own-`, `err-`, `type-`, `api-`, `conv-`, `const-`, `coll-`, `mem-`, `closure-`, `pat-`, `name-`, `doc-`, `lint-`, `anti-`, and `references/house-style.md`.

Repaired:

- `anti-over-abstraction`: streams had functions to copy and to seek that the game never calls, and objects a method that nothing used. They are gone, and the game stops with a message if it ever asks for them.
- `num-float-compare`: three tolerances had no reason beside them.
- `num-cast-try-from`: lengths and places in the pose were cast with `as`.
- `test-no-tautological`: the first version only checked that variables can be read back. Now they are compared with the file, and with what they change.

Left aside, with the reason:

- `api-avoid-statics`: the files, the functions that the game calls, and what was started are statics, as the game itself exists once per process.
- `type-no-stringly`: names of events, variables and states are text, as in the files. Members of Havok's classes are too, as in `notes/1-hkx.md`.
- `unsafe-miri-ci`: Miri cannot run the game.
- `unsafe-sound-abstractions`: nobody can prove what the game does with any number that it is given, so methods such as `step` and `set_integer` are safe as far as the game checks its input. The rest of the crate does the same.

## `mark` commands

None: nothing is ported.

## Slices that should follow

1. M6.5, step A: states, events and transitions, with this as its oracle. It does not need M6.2.
2. Step B, after `2-animations` is ported as M6.2.
3. Folders of animations from `RACE` records, so that a person gets the graphs for their race and weapon.
4. A scene for `BGSGamebryoSequenceGenerator`, so that what moves in a mesh can be compared. `Game::load_scene` is a start.
