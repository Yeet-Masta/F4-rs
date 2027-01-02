# 2-ai-tree: the machine of the combat tree, and all trees as data (AI34)

No new dependency from outside. `f4-ai` now also uses `slotmap` and `thiserror`, and `f4-oracle` uses `f4-ai` and `f4-world` in its tests. All four were in the workspace already.

## Result

| Where | What |
|---|---|
| `f4_ai::combat::tree::Machine` | Where one fighter is in the trees: `start`, `update` for each frame, `stop`, `abort_at`, `tell` for events, `save`, `load` |
| `tree::Mind` | The trait that slices 46 to 51 implement: what tasks do, what questions answer, what contexts remember |
| `tree::Here` | What a task can ask the machine: its context, its place among several, its first update, who has a resource, `abort`, `resume`, `seize`, `give_back` |
| `tree::Node`, `Kind`, `By`, `Then`, `Test`, `Value` | What trees are made of: 23 kinds of nodes, 7 ways to choose a child |
| `tree::Forest` | All trees of everybody, checked once. Never changes |
| `tree::outline::all` | The game's trees: 31 with 509 nodes, by the original's names. The brief says 30; the game registers 31 |

A thread of a tree is not a thread of the processor. All run one after the other, in an order that saves keep.

## How slices 46 to 51 use it

1. Make an enum of tasks and one of questions. `Node::try_map` translates the outlines into them, and says which name it does not know.
2. Implement `Mind`. `enter` and `update` say what comes `Next`. Memory is one type, most likely an enum with a variant for each task.
3. One `Forest` is for everybody, and each fighter has a `Machine`.

The names in the outlines are those of the original's classes and functions without `CombatBehavior`. Whether a question is about the fighter or the target is not in them: the function says it.

## What is missing, and how it comes in

- **Everything about the fighter** comes through `Mind`. Nothing here knows an actor.
- **The clock** is `f4_world::time::Clock`, from `claude/2-ai-values`, which was merged in.
- **Names in saves** are written with `f4_save`, from `claude/2-save-forms`, which is in `main` by now.
- **A tree of one's own** for some fighters (`Mind::own_tree`): the original asks `CombatController::GetBehaviorTree` (33).

## Proof

`crates/f4-oracle/tests/combat_tree/`, all against the game's own code (C1). They need `exe`, and the names of the original came from `pdb`. All three together take 2.3 s in debug.

- **`built::trees_are_those_that_the_game_builds`:** the game builds its trees, and all 509 nodes are compared: class, name, children, every constant, every function and setting that is asked. The game's own check of its trees says yes to them.
- **`walk::both_walk_through_the_same_nodes_in_the_same_frames`:** made-up trees of up to about 60 nodes are given to the game's machine and to ours. Tasks, questions and contexts answer from one table. The same are: everything that is called, in order, with what it was told, in which frame, and the bytes of the save. Both are saved and loaded on the way, and sometimes everything is broken off. 2,000 cases each time; 300,000 others were run with `F4_TREE_FIRST` and `F4_TREE_CASES`.
- **`walk::saves_from_other_trees_are_read_as_far_as_possible`:** a name in the save is changed to one that is not there, and both load it. 400 cases.
- **21 tests without the game** are in `tree/tests.rs` and run in CI. Their expectations were worked out by hand. One has the bytes of a save.

### Planted errors

46 were planted, one at a time. One did not compile. Of the other 45 the tests with the game found 40, and the tests without it 11 of the same. Of the five that were missed:

- Three now have a test without the game, and were planted again: *either of two* became *both*; a context that ended hid that the whole thread is broken off; a thread in a save that was on its way up stayed where it was.
- One showed a line that did nothing (`load` cleared a list that each frame clears). It is gone.
- One changes nothing: a child with the weight 0 is never drawn, whether it is in the list or not.

## What was not tested

- **Tests that are put together** (`Both`, `Either`, `Is`, `MoreThan`, `Above`, `Below`) only ran in ours. That the game has the same ones in the same places is compared, and what they mean was read.
- **That a context ended while everything is broken off** did not occur in 60,000 made-up cases, so the game was only read there.
- **Saves of the owner.** The layout is compared with what the game writes, but the tasks of a real save need slices 46 to 51.
- **Trees of the game with their real tasks:** the same.
- **Where the original crashes or never ends,** there is nothing to compare. The test keeps the game away from that, and says so at each place in `original.rs`. The rows below list them.

## Decisions

- **The machine does not know the mind.** The original finds the fighter through the thread that runs. Here the mind is passed in, so there is no state for the whole program.
- **Trees are data and not code.** Nodes of the original are objects with functions of their own. An enum can be compared, checked and translated. Nobody has to fill a table of functions.
- **What nodes remember is a list of frames** and not a block of memory with a fixed size. So there is no limit of memory to check.
- **At most 100,000 steps for a fighter in a frame.** Trees can go round without staying anywhere. The original hangs then. Here it goes on in the next frame.
- **The order of the original is kept** wherever one can see it: who runs first, who of two equally important ones gets a resource (it depends on where a search by halving meets them), and how often the dice are thrown.
- **Kept though odd:** the number of the next thread grows with every load by as many as there are threads.
- **Resources are saved in the order in which they were first needed.** The original takes the order of its map, which depends on the program's memory. Loading does not depend on it.
- **Names of nodes are compared without upper and lower case,** as in the original. Which spelling it writes depends on who used the word first in the running program, as for `Stalk` and `sTalk`. Ours writes the spelling of the tree.

## Rows for CHANGES.md

All tests are in `crates/f4-ai/src/combat/tree/tests.rs`, if nothing else is said.

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A fight ends while a task wants to finish something first | Frees the task without telling it, or goes on with freed memory | Every task cleans up | Nobody, unless the game crashes | `everything_cleans_up_when_a_fight_ends` |
| An event wakes a thread between two frames | The thread runs twice in the next frame, and crashes if the first time ends it | It runs once | Nobody, unless the game crashes | `an_event_wakes_who_waits_for_it` |
| A context ends in the moment in which the task below it starts again | Leaves a task that was not entered, and takes the memory of one node for that of another | Goes on after the context | Nobody, unless the game crashes | `a_context_can_end_while_a_task_below_it_starts_again` |
| A thread ends while others still count on it for a resource | Keeps the thread that is gone as the owner | Forgets it | Who fights could stand still for ever | None: what the original does depends on its memory |
| Nodes that all end at once, in a loop | Never comes back | Goes on in the next frame | Nobody: the game's trees have no such loop, mods could | `a_loop_without_a_rest_ends_with_the_frame` |
| A save with nodes that are not there any more | Can enter a node twice, or wait for a thread that has ended | The thread fails, and the node above goes on | Who loads a save after a mod changed trees | `a_node_that_is_gone_counts_as_a_failure`, and `saves_from_other_trees_are_read_as_far_as_possible` in `crates/f4-oracle/tests/combat_tree/walk.rs` |
| A choice by place for which there is no child | Reads what comes after the list | Fails | Nobody, as far as known | None |

## For others

- **`f4_save::Writer` could write a length in front of what follows.** Here each thread is written twice, once only to count, and the threads inside it again. `Writer::sized` would end that.
- **The `Initialize` functions of the trees** are rows of slices 46 to 51. What they build is here and proven, so those slices can mark them with `built::trees_are_those_that_the_game_builds`.

## The ledger

435 of the 690 open rows of slice 34 are closed: 378 `ported`, 41 `dropped`, 16 `generated`. 255 stay `todo`. Nearly all of them (248) are copies of the machine's code with the start, the end, saving or loading of somebody else's behavior inside, or make the memory for one. The machine's part is ported; the rest belongs to the slice of that behavior.

Seven others:

| Row | What it is, and where it belongs |
|---|---|
| `0x1410bf000` | `CombatBehavior::CheckTargetChanged`: needs handles of targets (33) |
| `0x1410d2d60`, `0x1411617c0` | Ask a context for the thing to take up, and for the item to equip (51, 46) |
| `0x14117c1d0` | `CheckUnreachableTarget` hears that the area of combat changed (51) |
| `0x141188180`, `0x141195c10`, `0x141195c90` | Two behaviors at once: crouch or stand idle, and check or follow the target (49, 50) |

The 248 by behavior:

| Behavior | Rows |
|---|---|
| `AOEAttack` | `0x14086f440` `0x1408771f0` `0x14087b340` |
| `AcquireFurniture` | `0x1410d3520` `0x1410d44b0` `0x1410d8960` `0x1410d8f20` |
| `AcquireItem` | `0x1410d3660` `0x1410d7e80` `0x1410d89f0` `0x1410d8f60` |
| `AdjustRange` | `0x141195d60` |
| `Advance` | `0x14086f4a0` `0x140877260` |
| `Animate` | `0x14086f240` `0x1408772d0` |
| `Attack` | `0x141169290` `0x14116bcc0` `0x14116c540` |
| `AttackFromCover` | `0x1411d0770` `0x1411d0f40` `0x1411d4090` `0x1411d5510` |
| `AttackLow` | `0x14115e1f0` |
| `AvoidThreat` | `0x1410e68c0` `0x1410ec980` `0x1410ef370` |
| `AvoidThreatCover` | `0x1410ecd30` `0x1410ef3f0` `0x1410f0460` `0x1410f1450` |
| `Backoff` | `0x14086f500` `0x140877350` |
| `BlockThreat` | `0x1410f4920` |
| `BowAttack` | `0x14118a770` `0x14118abc0` |
| `CastConcentrationSpell` | `0x141163680` `0x141163760` `0x141163970` `0x141164100` `0x141164480` |
| `ChangeCoverPosition` | `0x1411d08c0` `0x1411d4290` |
| `ChargePast` | `0x14086f090` `0x14086f560` `0x1408773c0` |
| `Chase` | `0x141136fe0` |
| `CheckUnreachableTarget` | `0x14117bf60` `0x1411806d0` |
| `CircleDistant` | `0x1411041b0` |
| `Composite` | `0x141187c50` `0x141187ce0` `0x141187df0` `0x1411881b0` `0x141194260` `0x141194380` `0x141195320` `0x141195d00` |
| `ContextAcquireObject` | `0x1410d7ce0` `0x1410d8860` `0x1410d8ed0` `0x1410d94a0` |
| `ContextAvoidThreat` | `0x1410ef160` `0x1410f0360` |
| `ContextBlock` | `0x1410f4a00` `0x1410f5fb0` `0x1410f6070` `0x1410f6c00` |
| `ContextBow` | `0x141189ae0` `0x14118a540` `0x14118aab0` `0x14118ae60` |
| `ContextChargingMovement` | `0x14086fab0` |
| `ContextCloseMovement` | `0x141101dc0` `0x1411040b0` `0x141104df0` |
| `ContextCover` | `0x1411d04d0` `0x1411d0cb0` `0x1411d3ef0` |
| `ContextFindAttackLocation` | `0x14110b5e0` `0x141111e30` `0x141114830` |
| `ContextFlee` | `0x141148f00` `0x1411494c0` `0x141149690` |
| `ContextGrenade` | `0x140889870` `0x14088c7a0` `0x14088c830` `0x14088d560` |
| `ContextGun` | `0x140894210` `0x140897030` `0x1408970e0` `0x140898720` |
| `ContextHide` | `0x141141690` `0x141148f80` `0x1411495a0` `0x14114c2b0` `0x14114d410` |
| `ContextMagic` | `0x141161e20` `0x1411635c0` `0x141164030` |
| `ContextMelee` | `0x14116bb20` `0x14116bbe0` |
| `ContextMovementRequest` | `0x1408859f0` `0x1408864f0` `0x140886a40` `0x140886da0` |
| `ContextRangedMovement` | `0x141194180` `0x141194650` |
| `ContextSearch` | `0x1411ae140` `0x1411ae210` |
| `ContextThrow` | `0x14089ac80` `0x14089c030` `0x14089c370` |
| `ContextUsePotion` | `0x1411d8010` `0x1411d87b0` `0x1411d8920` `0x1411d8b40` `0x1411d8c70` |
| `CoverAdvance` | `0x1411d0960` `0x1411d10f0` `0x1411d4330` |
| `Distract` | `0x14111f2c0` `0x14112e470` `0x141137030` |
| `DodgeThreat` | `0x1410e69e0` `0x1410eca50` `0x1410ef470` |
| `EquipContext` | `0x1410de930` `0x1410dea10` `0x1410df830` |
| `EvadeThreat` | `0x1410e6a60` `0x1410ecac0` `0x1410ef540` `0x1410f04e0` |
| `FaceAngle` | `0x1411490f0` |
| `Fallback` | `0x14086f620` `0x1408774a0` |
| `FallbackToRanged` | `0x141104230` `0x141104e70` |
| `FindCover` | `0x1411d0580` |
| `FindObject` | `0x1410d45d0` `0x1410d7c10` `0x1410d7ee0` `0x1410d8a90` |
| `Flank` | `0x141137080` |
| `FlankDistant` | `0x14112e530` `0x1411370d0` |
| `Flee` | `0x141149090` `0x1411491b0` `0x14114c490` `0x14114d4c0` |
| `FleeThroughDoor` | `0x14114c510` |
| `FleeToCover` | `0x1411492a0` `0x141149900` `0x14114c5d0` `0x14114d5b0` |
| `FlipDynamicObject` | `0x1408558f0` `0x140858b60` `0x14086f690` `0x140877520` |
| `FlyingAttack` | `0x141156460` `0x141159c40` `0x14115af50` |
| `FollowPath` | `0x1410d7a90` |
| `ForceFail` | `0x14086f700` |
| `ForceSuccess` | `0x141149300` |
| `GrenadeFlushTarget` | `0x14088cb30` |
| `GroundAttack` | `0x141159cd0` `0x14115aff0` |
| `GunBurstFire` | `0x1408972d0` `0x1408977a0` `0x1408988d0` `0x140899150` |
| `GunFire` | `0x140897340` `0x140897830` `0x140898970` |
| `GunFireCharge` | `0x140897390` `0x140897890` `0x1408989d0` `0x1408991c0` |
| `GunReload` | `0x140894d20` `0x1408973f0` `0x140898a50` |
| `GunReloadBehindCover` | `0x140897440` `0x140898a90` |
| `Hide` | `0x141149360` `0x141149970` `0x14114c670` |
| `Hover` | `0x141159d30` `0x14115b060` `0x14115b540` |
| `IgnoreFailure` | `0x1411d0b70` `0x1411d6b80` |
| `Land` | `0x141159a40` `0x141159da0` `0x14115b0e0` |
| `LandNearby` | `0x1411565f0` |
| `MaintainOptimalRange` | `0x141191eb0` `0x1411944d0` `0x141195520` |
| `MoveToReference` | `0x1411418d0` `0x141149140` |
| `MovementIdle` | `0x141101ea0` |
| `MovementRequest` | `0x140886650` `0x140886aa0` |
| `OrbitDistant` | `0x14115b8c0` |
| `PerchAttack` | `0x141159eb0` `0x14115b2e0` |
| `SearchInvestigateDoor` | `0x1411ae070` `0x1411b4440` |
| `SearchInvestigateFromCover` | `0x1411adf40` `0x1411ae380` `0x1411b44f0` `0x1411b67a0` |
| `SearchLocation` | `0x1411ae3e0` |
| `SearchTakeCover` | `0x1411ae0d0` `0x1411ae410` `0x1411b45f0` `0x1411b6800` |
| `SetBlackboardData` | `0x141111f10` |
| `SetBlackboardFlag` | `0x14086f160` |
| `Sideswipe` | `0x14086f890` `0x1408777a0` |
| `SprintAway` | `0x14086f900` `0x140877820` `0x14087b530` |
| `Stalk` | `0x14112e580` `0x141137110` |
| `Surround` | `0x140858c70` `0x14086f960` `0x140877890` |
| `Throw` | `0x14089bc20` |
| `TrackTarget` | `0x141149430` |
| `UseTurret` | `0x1410d7c70` |
| `WaitBehindCover` | `0x1411c6210` `0x1411d0600` `0x1411d0c10` `0x1411d4650` `0x1411d5720` |
| `WaitForMovementRequest` | `0x140885b60` `0x140886700` |
| `WatchTarget` | `0x14112e3a0` |
| `Withdraw` | `0x140855e80` `0x14086f1b0` `0x14086f2c0` `0x14086f9b0` `0x1408778f0` |

All were marked with one `cargo xtask mark -` from a list with these lines (proofs are in the ledger):

```text
ported  f4_ai::combat::tree::choose::Machine::test  10
ported  f4_ai::combat::tree::outline::if_lucky  1
ported  f4_ai::combat::tree::outline::with_value  5
ported  f4_ai::combat::tree::outline::conditional  3
generated  f4_ai::combat::tree::thread::Frame  1
ported  f4_ai::combat::tree::outline::tell  1
ported  f4_ai::combat::tree::Machine::tell  4
generated  f4_ai::combat::tree::node::Node  6
ported  f4_ai::combat::tree::steps::Machine::abort_node  10
dropped  what nodes remember is a list of frames, which grows by itself  1
ported  f4_ai::combat::tree::steps::Machine::begin  63
ported  f4_ai::combat::tree::choose::Machine::choose_next  2
ported  f4_ai::combat::tree::Machine::tell_frame  2
ported  f4_ai::combat::tree::steps::Machine::exit  52
ported  f4_ai::combat::tree::steps::Machine::end_context  1
ported  f4_ai::combat::tree::thread::Thread::fail  1
dropped  names the kind of a node for a comparison; the kinds are an enum here  15
ported  f4_ai::combat::tree::Here::context  2
ported  f4_ai::combat::tree::choose::Machine::whole_value  25
ported  f4_ai::combat::tree::save::Machine::load_state  32
ported  f4_ai::combat::tree::thread::Thread::pause  1
ported  f4_ai::combat::tree::save::Machine::save_state  19
ported  f4_ai::combat::tree::steps::Machine::update_watch  1
ported  f4_ai::combat::tree::steps::Machine::update_node  21
ported  f4_ai::combat::tree::steps::Machine::update_context  1
ported  f4_ai::combat::tree::forest::check  19
ported  f4_ai::combat::tree::steps::Machine::update_await  1
ported  f4_ai::combat::tree::steps::Machine::add_child  1
ported  f4_ai::combat::tree::steps::Machine::send_child  1
ported  f4_ai::combat::tree::Machine::default  1
ported  f4_ai::combat::tree::Machine::stop  2
ported  f4_ai::combat::tree::Machine::start  1
ported  f4_ai::combat::tree::Machine::update  1
ported  f4_ai::combat::tree::steps::Machine::run_queue  2
ported  f4_ai::combat::tree::Machine::abort_at  1
ported  f4_ai::combat::tree::thread::Machine::add_to_order  1
ported  f4_ai::combat::tree::thread::Machine::add_all_to_order  1
ported  f4_ai::combat::tree::thread::Machine::enqueue  1
ported  f4_ai::combat::tree::save::Machine::running  1
ported  f4_ai::combat::tree::resource::Machine::resource_mut  2
ported  f4_ai::combat::tree::resource::Machine::priority_of  1
ported  f4_ai::combat::tree::resource::Machine::leave_resource  2
ported  f4_ai::combat::tree::save::Machine::save  4
ported  f4_ai::combat::tree::save::Machine::load  2
ported  f4_ai::combat::tree::Machine::find_at  2
dropped  the fighter is passed in as the `Mind`, and not found through the thread that runs  9
generated  f4_ai::combat::tree::forest::Forest  6
ported  f4_ai::combat::tree::choose::Machine::choose  6
ported  f4_ai::combat::tree::choose::draw  1
ported  f4_ai::combat::tree::steps::Machine::begin_together  2
ported  f4_ai::combat::tree::steps::Machine::update_together  1
ported  f4_ai::combat::tree::steps::Machine::update_while  1
ported  f4_ai::combat::tree::steps::Machine::update_repeat  1
ported  f4_ai::combat::tree::resource::Resource::new  1
ported  f4_ai::combat::tree::resource::Machine::claim  1
ported  f4_ai::combat::tree::resource::Machine::release  1
ported  f4_ai::combat::tree::resource::Machine::seize  1
ported  f4_ai::combat::tree::resource::Machine::give_back  1
ported  f4_ai::combat::tree::resource::Machine::reset  1
ported  f4_ai::combat::tree::resource::Machine::finish_reset  1
ported  f4_ai::combat::tree::resource::Machine::reprioritize  1
ported  f4_ai::combat::tree::resource::Machine::clear_owner  1
ported  f4_ai::combat::tree::save::Machine::load_resource  3
ported  f4_ai::combat::tree::steps::Machine::begin_claim  1
ported  f4_ai::combat::tree::steps::Machine::update_claim  1
ported  f4_ai::combat::tree::steps::Machine::begin_priority  1
ported  f4_ai::combat::tree::thread::Machine::add_thread_below  2
ported  f4_ai::combat::tree::thread::Machine::remove  1
ported  f4_ai::combat::tree::steps::Machine::begin_frame  1
ported  f4_ai::combat::tree::steps::Machine::step  1
ported  f4_ai::combat::tree::thread::Thread::ascend  1
ported  f4_ai::combat::tree::thread::Thread::ascend_to  1
ported  f4_ai::combat::tree::thread::Thread::descend  1
ported  f4_ai::combat::tree::thread::Thread::descend_to  1
ported  f4_ai::combat::tree::thread::Thread::restart  1
ported  f4_ai::combat::tree::Here::is_first_update  1
ported  f4_ai::combat::tree::Here::is_after_child  1
ported  f4_ai::combat::tree::thread::Machine::is_below  1
ported  f4_ai::combat::tree::thread::Machine::are_related  1
ported  f4_ai::combat::tree::thread::Machine::resume  1
ported  f4_ai::combat::tree::thread::Machine::abort  1
ported  f4_ai::combat::tree::thread::Machine::suspend  1
ported  f4_ai::combat::tree::thread::Machine::end_suspension  1
ported  f4_ai::combat::tree::thread::Thread::set_failed  1
ported  f4_ai::combat::tree::save::Machine::save_sized  1
ported  f4_ai::combat::tree::save::Machine::load_sized  1
ported  f4_ai::combat::tree::thread::Machine::mark_aborted  1
ported  f4_ai::combat::tree::save::Machine::save_thread  1
ported  f4_ai::combat::tree::save::Machine::load_thread  1
ported  f4_ai::combat::tree::outline::node  3
generated  f4_ai::combat::tree::outline::node  3
dropped  says yes to everything; `Forest::new` checks each node  2
ported  f4_ai::combat::tree::outline::link  1
ported  f4_ai::combat::tree::outline::all  3
ported  f4_ai::combat::tree::forest::Forest::new  3
ported  f4_ai::combat::tree::forest::Forest::root  1
ported  f4_ai::combat::tree::forest::Forest::root_named  2
ported  f4_ai::combat::tree::outline::whole::combat  1
dropped  does nothing, or gives a field  5
ported  f4_ai::combat::tree::forest::Forest::place_of_child  2
dropped  passes the call on to the node inside; a node has its value itself here  7
ported  f4_ai::combat::tree::outline::act  2
ported  f4_ai::combat::tree::Here::place  1
ported  f4_ai::combat::tree::steps::Machine::update_choice  2
dropped  does nothing; `Mind::update_context` does the same by default  1
ported  f4_ai::combat::tree::outline::context  1
dropped  settings are numbers in the structs that need them  1
ported  f4_ai::combat::tree::Here::running_child  1
```

## Slices that should follow

33 (`combat-base`) has the controller that owns a `Machine`, and the fighter's state that answers most questions. Then 46 to 51 in their order: each adds tasks to one `Mind`. Slice 51 puts the whole tree together.
