# 2-behavior-graph: behavior graphs, without bones (H3a, step A of M6.5)

`claude/2-behavior-start` and `claude/2-animations` were merged in first. They are in `main` now.

One dependency for `f4-animation`: `bitflags`, which `HANDOFF.md` section 4 names and the workspace already has.

## Result

`f4_animation::graph` runs the behavior graphs of the owner: which states a character, creature or thing is in, which transitions go on and how far, which events come out, and which clips play at which time and with which weight.

**It answers the same as the game, bit for bit**, for the same random events, variables and steps of time. Nothing is rounded before it is compared.

| One can | With |
|---|---|
| Load the graph of a project, or one that is added to others | `Project::load(path, files)`, `Behavior::load(path, folders, files)` |
| Run it for a character | `Graph::new(&project, seed)`, `add(&behavior)` |
| Set and read variables | `set_real`, `set_integer`, `real`, `integer`, `variables` |
| Send events, and hear which ones it knows | `send`, `events` |
| Let time pass, and get the events that came out | `step(seconds)` |
| Ask for states, clips, and animations of meshes | `states`, `clips`, `sequences` |

`files` is a function that reads a file below `Meshes`, so the crate does not know archives. A `Project` or `Behavior` is read once and shared by all who use it. A `Graph` can go to another thread.

The module is made of: reading (`read`, `family`, `project`), what the files say (`node`, `names`, `variables`, `expression`, `curve`), and what runs (`running`, `active`, `machine`, `machines`, `transition`, `blend`, `clip`, `modifier`, `sync`, `sequence`, `look`).

## The classes in the owner's 17,510 files

82 classes belong to behavior. Files and objects are counted as in `notes/1-hkx.md`; `every_graph_can_be_read` finds the same numbers of files.

- **yes** (56): it does what it does in the game, as far as there are no bones.
- **holds its place** (20): it moves bones, which is step E or F. It is read, turned on and off and can be asked for, but does nothing, and what it tells variables stays as the file has it.
- **no** (6): data that only poses need. It is skipped.

| Class | `.hkx` files | Objects | Here |
|---|---:|---:|---|
| `hkbVariableValueSet` | 778 | 778 | yes |
| `hkbBehaviorGraph` | 450 | 450 | yes |
| `hkbBehaviorGraphData` | 450 | 450 | yes |
| `hkbBehaviorGraphStringData` | 450 | 450 | yes |
| `hkbStateMachine` | 450 | 2,075 | yes |
| `hkbStateMachineStateInfo` | 449 | 7,230 | yes |
| `hkbStateMachineTransitionInfoArray` | 379 | 4,727 | yes |
| `hkbBlendingTransitionEffect` | 378 | 1,692 | yes |
| `hkbProjectData` | 342 | 342 | yes |
| `hkbProjectStringData` | 342 | 342 | yes |
| `hkbCharacterData` | 328 | 328 | yes |
| `hkbCharacterStringData` | 328 | 328 | yes |
| `hkbMirroredSkeletonInfo` | 328 | 328 | no: poses |
| `hkbClipGenerator` | 235 | 4,505 | yes |
| `hkbStateMachineEventPropertyArray` | 225 | 2,969 | yes |
| `hkbVariableBindingSet` | 222 | 4,137 | yes |
| `BGSGamebryoSequenceGenerator` | 209 | 1,427 | yes, without the events of the mesh |
| `hkbModifierGenerator` | 185 | 2,260 | yes |
| `hkbClipTriggerArray` | 166 | 2,391 | yes |
| `hkbBlenderGeneratorChild` | 160 | 2,727 | yes |
| `hkbStringEventPayload` | 160 | 774 | yes |
| `hkbBlenderGenerator` | 131 | 917 | yes |
| `hkbModifierList` | 126 | 730 | yes |
| `hkbBoneWeightArray` | 122 | 1,081 | no: poses |
| `BSIsActiveModifier` | 109 | 599 | yes |
| `hkbBehaviorReferenceGenerator` | 84 | 131 | yes |
| `hkbEventDrivenModifier` | 84 | 292 | yes |
| `BSAssignVariablesModifier` | 73 | 283 | yes |
| `hkbEventRangeDataArray` | 67 | 102 | yes |
| `hkbEventsFromRangeModifier` | 67 | 102 | yes |
| `hkbManualSelectorGenerator` | 57 | 134 | yes |
| `BSModifyOnceModifier` | 56 | 124 | yes |
| `hkbBoneIndexArray` | 53 | 246 | no: poses |
| `DynamicAnimationTaggingGenerator` | 48 | 256 | yes, without an animation from outside |
| `BSBehaviorGraphSwapGenerator` | 47 | 47 | yes |
| `hkbEvaluateExpressionModifier` | 46 | 111 | yes |
| `hkbExpressionDataArray` | 46 | 111 | yes |
| `hkbReferencePoseGenerator` | 45 | 106 | yes |
| `BSTimerModifier` | 43 | 68 | yes |
| `hkbKeyframeBonesModifier` | 42 | 60 | holds its place |
| `hkbPoweredRagdollControlsModifier` | 42 | 85 | holds its place |
| `BSEventOnDeactivateModifier` | 41 | 220 | yes |
| `BSEventEveryNEventsModifier` | 40 | 100 | yes |
| `hkbTimerModifier` | 38 | 56 | yes |
| `hkbGetUpModifier` | 37 | 39 | holds its place |
| `hkbPoseMatchingGenerator` | 37 | 111 | yes, as without a ragdoll |
| `hkbRigidBodyRagdollControlsModifier` | 37 | 37 | holds its place |
| `hkbTwistModifier` | 37 | 218 | holds its place |
| `hkbLayer` | 35 | 158 | yes |
| `hkbLayerGenerator` | 35 | 41 | yes |
| `BSRagdollContactListenerModifier` | 34 | 37 | holds its place |
| `BSInterpValueModifier` | 31 | 42 | yes |
| `BSLookAtModifier` | 31 | 47 | holds its place |
| `BSGetTimeStepModifier` | 29 | 30 | yes |
| `BSiStateTaggingGenerator` | 26 | 91 | yes, not tested |
| `hkbDampingModifier` | 24 | 52 | yes |
| `BSCyclicBlendTransitionGenerator` | 17 | 81 | yes |
| `hkbFootIkControlsModifier` | 16 | 16 | holds its place |
| `BSDirectAtModifier` | 15 | 39 | holds its place |
| `hkbExpressionCondition` | 14 | 55 | yes |
| `hkbFootIkDriverInfo` | 14 | 14 | no: poses |
| `BSBoneSwitchGenerator` | 9 | 27 | yes |
| `BSBoneSwitchGeneratorBoneData` | 9 | 27 | yes |
| `hkbGeneratorTransitionEffect` | 9 | 68 | yes |
| `BSRootTwistModifier` | 8 | 11 | holds its place |
| `BSLookAtCapturePoseModifier` | 7 | 28 | holds its place |
| `hkbMirrorModifier` | 6 | 23 | holds its place |
| `BSOffsetAnimationGenerator` | 5 | 5 | yes, without the offset |
| `hkbHandIkDriverInfo` | 4 | 4 | no: poses |
| `hkbJigglerGroup` | 4 | 13 | no: poses |
| `hkbJigglerModifier` | 4 | 13 | holds its place |
| `BSDirectAtCapturePoseModifier` | 3 | 6 | holds its place |
| `BSEventOnFalseToTrueModifier` | 2 | 2 | yes |
| `BSLimbCycleModifier` | 2 | 4 | holds its place |
| `BSRandomAlarmModifier` | 2 | 6 | yes |
| `BSSpeedSamplerModifier` | 2 | 2 | yes, as without its database |
| `hkbGetHandleOnBoneModifier` | 2 | 3 | holds its place |
| `hkbHandIkControlsModifier` | 2 | 2 | holds its place |
| `hkbStringCondition` | 2 | 3 | yes |
| `BSPassByTargetTriggerModifier` | 1 | 1 | holds its place |
| `BSReverseSpineTwistModifier` | 1 | 1 | holds its place |
| `BSTweenerModifier` | 1 | 2 | holds its place |

## Proof

`crates/f4-oracle/tests/graph_steps.rs` has 9 tests, all ignored as they need the game. They take 36 s together in a build for debug. 47 tests in `f4-animation` need nothing and run in CI.

Both graphs get the same random events, variables and steps (from 0 to 0.7 s), each run from a fixed seed. After each step, all of this has to be equal: events with what comes with them, in order; each state with its name, number, time and transitions; each clip with its animation, speed, weight, weight of movement and time; how many animations of meshes play; whether an event was used; and every variable.

| Test | Oracle | What it shows |
|---|---|---|
| `a_person_with_a_weapon_acts_as_in_the_game` | C1 | A raider with the graphs for walking and for an automatic rifle, 900 steps |
| `people_move_as_in_the_game` | C1 | Walking, running, sneaking, jumping and turning without a weapon, then with one that is aimed, fired and reloaded, 1,500 steps each |
| `people_take_cover_as_in_the_game` | C1 | Going into cover, looking and shooting out of it, and leaving it, 3,000 steps |
| `creatures_act_as_in_the_game` | C1 | A brahmin, a dog and an angler, 600 steps each |
| `machines_act_as_in_the_game` | C1 | A robot and a vertibird, 600 steps each |
| `a_door_opens_as_in_the_game` | C1 | 900 steps, and that the animation of the mesh is the one that the file names, at the right time |
| `every_project_acts_as_in_the_game` | C1 | 319 projects, 120 steps each |
| `every_graph_can_be_read` | files | All 450 files with graphs |
| `damaged_files_do_no_harm` | none | 400 graphs with wrong or missing bytes are refused, or run without harm |

`F4_GRAPH_RUNS=<n>` lets each character run with `n` seeds. 14 runs of the person, 8 of walking, 3 in cover, 10 of the creatures and 12 of the machines were equal as well.

**What the comparison found** that reading had got wrong, all repaired: the two events for the next state were the wrong way round; a step goes round a clip at most twice; conditions with text are true; animations are found by the name of their file, in a list of the character; variables can crop an animation while it plays; clips for tasks have no animation of their own; the seed of the dice; and in which order events that cancel each other count.

### Planted errors

55 errors were put in one by one, and the tests run for each: the unit tests, six of the nine tests with the game, and then again the unit tests that were added for what had been missed.

| Found | By |
|---:|---|
| 33 | The tests with the game, 4 of them also by unit tests |
| 16 | Unit tests alone. Real graphs did not reach these in the tests, or would not show them |
| 6 | Nothing, see below |

The first round missed 21 of 52. This led to `people_take_cover_as_in_the_game`, as nothing had played between two states before, and to 11 unit tests whose values are worked out by hand.

**Missed:**

- `allows_transition` looks at the first transition instead of the newest one. `request` asks the same again, so nothing changes.
- A machine that was only made ready is not freed. This costs memory, and changes no answer.
- `tag_states` leaves the node for the tag in the graph. It only hands on what is below it.
- `Through` does not stretch its fades when what plays between changes its speed meanwhile.
- A jump to another time does not forget where between two points something was.
- States without a number that are not the first get 0 instead of their place in the list.

The last three were ported by reading, and **no test shows that they are right**.


## What was not tested

- **`BSEventOnFalseToTrueModifier`** (2 objects) was never reached by random events. It has a unit test, which found a mistake.
- **Variables that say something about bones** (157 names, such as the number of a bone) are not set, as the game then writes outside of its memory. Those that follow such modifiers (such as `bAimActive`) are not compared.
- **`actors\shared\_sharedproject.hkx`** is left out of `every_project_...`. It is equal when it runs alone. The game changes its graphs in memory once a creature was there that uses them as added graphs, and then does not find some of its animations. Nothing in the game uses this project.
- **Random starts** are compared with the seed that the game really takes. How the two are to share random numbers with other parts of our engine is not decided.
- **Two states of the whole character with the same priority**: which one counts is ported by reading.
- Files of mods were not tried. A class that the game's own files do not have gives an error that names it.

## For whoever goes on

1. **The dice.** The game gives each character a seed from its own random numbers (`bRandomizeGraphSeed`), so idles differ from one to the next. Note 5 in `notes/2-behavior-start.md`, which says that the seed is always 1321, is wrong: that is only the seed before.
2. **Animations are found by the name of the file alone.** A character lists its animations, and the last one with the same name counts. A turret for workshops has clips that name `Standing\Idle`, and plays `Workshop\Idle`.
3. **Clips below `DynamicAnimationTaggingGenerator`** (256) get their animation from outside, for a gesture or an idle. Until then they have no length, as here.
4. **A project without a ragdoll finds no pose**, so what should play after getting up has no weight (`hkbPoseMatchingGenerator`). M6.6 has to give it the child that is most like the ragdoll.
5. `BSSpeedSamplerModifier` asks a database for the speed that animations really have (`AnimTextData\AnimationSpeedInfo`). Without it, as in the tests, it gives back the speed that is wanted.
6. `BGSGamebryoSequenceGenerator` also sends the events that are in the sequence of the mesh. Who shows the mesh has to do that, with `sequences` and `send`.
7. Echoes, which blend a clip with itself when it begins again, only matter for poses. The place for them is `restart_clip`.
8. `hkbLayerGenerator` and the others give weights for the whole skeleton here. Those for each bone are in `hkbBoneWeightArray`.

## Decisions

- **Each file keeps its own numbers for events and variables**, and a family of files that belong together has one list. An added graph is joined to a character by names, as in the game. So a graph is read once for all.
- **Nodes are numbers, and not references to each other.** What is active has its state in a slot, and forgets it when it ends, as in the game.
- **Order matters.** Steps go from the leaves to the root, and a change during a step counts for what comes after it in the same step. This is why the walk is a plain loop on one thread for each character.
- **Level:** locked, as scripts and the rest of the game wait for these events and states.
- **A time without an end ends a loop.** Where the original takes one round after the other from a time, one that is too large for a round to change would keep it busy for ever. Here it stays as it is. No graph of the game gets there.
- Graphs within themselves, or deeper than 250 nodes, are refused when they are read. The game's own have 38 at most.

## Rows for `CHANGES.md`

None. Nothing acts differently from the game on purpose.

## Ledger

287 rows: 257 in `Havok-behavior` and 30 in `bsanimation`, all `ported`, with `cargo xtask mark - < marks.tsv`. 285 name a test above that reaches them. Two (`BSiStateTaggingStateListener::add_tag` and `remove_tag`) name a unit test, as no character had two such states at a time. Five more that I had marked are `dropped` in `main` meanwhile, as `2-map-havok` found that nothing reaches them: the game has the same code inlined in other functions. These rows stay as they are there.

Rows for poses, saving and loading, and for reference counts are still open.

## Slices that should follow

1. **Step B: poses.** `clips` has what is needed to mix them; blends have to be worked out in the order of the graph, with weights of bones, additive clips, mirrored poses and echoes.
2. The movement of the whole character from clips (`motion_weight`, `Motion::between`).
3. Gestures and idles from outside (`AnimationFileManagerSingleton`).
4. Sequences of meshes: playing them, and sending their events.
5. Modifiers that turn bones (20 classes, step E), and then those that need a ragdoll (M6.6).
6. Which graphs and folders go with which race and weapon (`RACE`).
7. Saving and loading a graph that runs (`...InternalState`, `BShkbSaveLoadUtils`).
8. The speeds of animations (`AnimationSpeedInfo`).
