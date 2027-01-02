# 2-one-frame: one frame, and what waits for the main thread (slices 37 and 38)

No new dependency. Built on `claude/2-train12`, which was not in `main` yet. Nothing outside of `crates/f4-game/src/stage.rs`, the test, this note and the ledger changed.

## Result

- **The stages are in the right order.** `crates/f4-oracle/tests/one_frame.rs` lets the game build its ten lists of jobs and go through a whole frame, and compares all 114 calls with `Stage::ORDER`. No stage had to move. What `stage.rs` said about some of them was wrong, and is repaired.
- **Work that is put off is done at once here, in the same order.** All kinds share one list, and what a work asks for while it is done is done inside of it. So no `later.rs` was made.
- **Things that are deleted later** go with `Drop`. Six things happen besides when a reference goes, and `Cells::delete` does two of them (see "A reference goes").
- 565 rows are closed. 92 stay open, as they do more than wait or queue.

## What the map had wrong

`notes/2-map-rest.md`, section 5, was read from tables and code. Running it showed:

| The map | The original |
|---|---|
| Projectiles fly in `Effects` | They fly in `Actors`. `Projectile::Manager::Update` in `Effects` begins new ones, ends old ones, and makes a job for each of the others in the next frame |
| Fighters belong to `Minds` | `Actor::UpdateCombat` of each is a job in `Actors`, after all actors have moved. Only groups (`CombatManager::Update`) are in `Minds` |
| `Scripts` only has scripts | Scenes of quests (`TESQuest::StartOrEndScenes`, `RunActiveScenes`) run beside them, and so do searches for paths that ask physics |
| Jobs between a signal and a sync run side by side | More do. A sync only waits for what is **before the signal**. So `Senses` may run beside `Minds` and beside `Plans`, and all jobs of one part run side by side. Ours is one of the orders that can happen |
| `ProcessListsRemoveStaleHandles` runs in each frame | It is behind the end of its list and never runs there. Only moving the player to another place does it |
| Magic of the player while a menu is open: not said | `Actor::UpdateMagic` runs for the player in `Controls`, also in a menu, where its clock stands still |

## The jobs

"Calls it" is who does so in the running game now. "Nobody" means that a part is there, and the game does not use it yet.

| Stage | Jobs of the original | Answered by | Calls it |
|---|---|---|---|
| - | Signal render ok; MemCleanup (ten); TextureUpdate; ClonePools; ScriptClear; memory check | `Drop`, `Arc`, and the viewer's shelf | - |
| - | SerializePipboyChanges | Dropped: the app for phones | - |
| `Begin` | Settlements (`Workshop::Update`, or `UpdateOffline`) | `f4_gameplay::settlement` | Nobody |
| `Begin` | Time; calendar | `Game::begin`, `Calendar::go_on` | `Game` |
| `Begin` | `StartOfFrameUpdate`, `TES::UpdateCurrentGridCell` | `Cells::update` | `Game` |
| `Begin` | `ProcessLists::RunActorUpdates`: targets of those near, too many dead, tickets for greetings | Part of `f4_ai::life`; the rest is missing | Nobody |
| `Begin` | Scene fillers; formations | Missing | - |
| `Controls` | `Main::OnIdle_PollControls` | `Hands`, `f4_gameplay::controls` | `Game` |
| `Controls` | `Main::OnIdle_UpdatePlayer`: moves, animation, magic, camera | `Footing` stands in; `f4_gameplay::{camera, magic}` | Only `Footing` |
| `Actors` | Each actor near the player | `f4_ai`, `f4_animation` | Nobody |
| `Actors` | Each projectile | `f4_gameplay::projectile` | Nobody |
| `Actors` | Each thing with an animation | `f4_scene::moving` | Nobody |
| `Actors` | Each fighter | `f4_ai::combat::controller::Fighter::update` | Nobody |
| `Actors` | Each cell: wind in grass and trees | `f4_scene::grass` | The viewer |
| `Menus` | UI | `f4_ui` | Nobody |
| `Minds` | CombatManager | `f4_ai::combat` (groups) | Nobody |
| `Minds` | MiddleHighProcessLists, LowProcessLists and two helpers | `f4_ai::packages`; how often is with `2-ai-levels` | Nobody |
| `Minds` | VMUpdate | `f4_gameplay::scripts::frame` | Nobody |
| `Senses` | Detection | `f4_ai::detection` | Nobody |
| `Senses` | NonActorMagicCaster | `f4_gameplay::magic` | Nobody |
| `Senses` | Destructible | `f4_gameplay::furnishings` | Nobody |
| `Senses` | AutoAim_PickRef | `f4_game::doors` stands in | `Game`, in `Controls` |
| `Senses` | MovementAvoidBox | `f4_ai::movement` | Nobody |
| `Senses` | HazardManager; RagdollAnim; WaterAudio | Missing | - |
| `Plans` | QuestsForEvents | `f4_gameplay::quests` | Nobody |
| `Plans` | PathUpdates; AvoidanceManager; LowMovementMessages | `f4_navigation`, `f4_ai::movement` | Nobody |
| `Plans` | PlayerCharacterUpdateTimers | Missing. It gets the time of V.A.T.S. | - |
| `Plans` | PlayerCharacterUpdateNearbyMapMarkers | `2-hud-compass` | Nobody |
| `Physics` | Velocity of each ragdoll; contacts of ragdolls; what touches water | Missing | - |
| `Physics` | Changes that were collected, then the steps | `f4_physics::Engine` | `Game`, if there is one |
| `Scripts` | The jobs of VMUpdate | `f4_gameplay::scripts::frame` | Nobody |
| `Scripts` | Scenes of each quest | `f4_gameplay::scenes`, with `2-scenes` | Nobody |
| `Placement` | AudioUpdate | `f4_audio`, `f4_gameplay::radio` | Nobody |
| `Placement` | QueuedDetection | `f4_ai::detection`, its `tell` | Nobody |
| `Placement` | UpdateHUDDataModel; RepopulatePipboyItemCards | `f4_ui` | Nobody |
| `Placement` | ApplyActorFootIKResults | `2-graph-bones` | Nobody |
| `Streaming` | `Main::OnIdle_AI`: actors come nearer or go away | `2-ai-levels` | Nobody |
| `Streaming` | UpdatePartialBGSTerrainManager; grass; CellAttachJobs | `f4_scene::{distant, grass}`, the viewer | The viewer |
| `Streaming` | IO; Garbage | Threads of the viewer and of `Cells`; `Drop` | `Game` |
| `Streaming` | VMRenderSafe; the calls of VMTasksToJobsPostRender | `f4_gameplay::scripts::later` | Nobody |
| `Streaming` | PostSwap: eyes, turning heads, faces | `f4_ai::{faces, looking}` | Nobody |
| `Streaming` | Things that change their cell; stories hear what happened | `Cells::move_to`; `f4_gameplay::quests` | Nobody |
| `Streaming` | Explosions; animations of two; particles that break | Missing | - |
| `Surroundings` | Sky | `f4_world::weather`, `Day` | `Game` |
| `Surroundings` | Particles; cloth | `f4_scene::{particles, cloth}` | The viewer; nobody |
| `Surroundings` | Answers to rays; nodes of actors and things; second turn of scripts | Called at once; the viewer; `scripts::frame` | Nobody |
| `Effects` | Dismemberments | `f4_scene::limbs` | Nobody |
| `Effects` | TESAnim: begin and end projectiles | `f4_gameplay::projectile` | Nobody |
| `Effects` | Trees | The viewer | The viewer |
| `Effects` | Global effects; magic effects; lightning | `f4_scene::temporary`; `2-lightning` | Nobody |
| `Picture` | `Main::Swap`, visibility, image space, timers of shaders, decals, plants that bend | `f4_scene`, `f4_render` | The viewer |

**Five calls are out of our order**, and the test names them: settlements come after `Controls`. Work that is put off has a second turn after `Surroundings`, for commands of plugins and for everything else. Right after that, the time is measured. And physics gets what was collected a second time at the beginning of `Effects`.

**While a menu is open**, the same stages run as in `Stage::runs`. Their order differs: stories, quests, scripts, keys, the HUD, the picture, menus, sounds, paths, work that was put off. Ours shows a menu one frame earlier, which is free.

## Work that is put off

`TaskQueueInterface` has 138 numbers, of which 0, 1 and 65 do nothing. A function for each kind puts the work into one list for all kinds.

- On the main thread while it works through the list, and as long as there is no list, the work is done at once.
- The list is done twice in a frame: in `Streaming` (`fTaskQueueBudgetMS`, 5 ms), and after `Surroundings` with half of that. In a menu, once after the picture, with half.
- **The time only counts between rounds.** All that is in the list is done, however long it takes. What other threads add meanwhile waits for the next round, of which there are eight at most.

So a kind never overtakes another one, and nobody can tell an order of ours from the original's. What differs is the moment: who dies in `Actors` is dead at once here, and there only in `Streaming`, so a script in `Scripts` of the same frame notices it one frame earlier here. Who writes the jobs that run side by side has to collect what they want to change, as `Stage` says, and do it in the order of the list of actors.

**No request in `Engine` is needed for any kind.** What does the work, by the numbers of the kinds:

| What | Kinds | With us |
|---|---|---|
| The weather; decals that go; perks that begin | 53; 61; 87 | `Course::set`; `Marks::remove`; `progress::rank::consequences` |
| Effects of magic begin and end on somebody, displacing, a quick release | 110, 111; 113; 126 | `magic::active::Affected`; `Affected::displace`; `cast::steps::AtWork::quick_release` |
| The arm with the Pip-Boy; a camera that is animated | 101, 102; 130 | `f4_ui::pipboy::arm::Arm`; `camera::changes::Camera::start_animation` |
| Damage | 7 | `f4_ai::life::harm` for actors, and nobody for things |
| A greeting, a fight that begins | 96, 97 | `dialogue::chooser` and `crime::law` have parts of it |
| A model goes into or out of the scene, its collision, its layers and its mass | 3 to 5, 16, 17, 22, 31 to 35, 40, 41, 44, 51, 71, 88, 134 | `Cells` and the `Change`s that `Solids` and the viewer follow; for a single thing nobody |
| Where things and actors stand, whether they are there | 27, 29, 30, 74, 76, 136 | `Cells::move_to`, `f4_world::enabling`, with `2-commands-world` |
| Open and close, and what is in the way then | 23, 24, 26, 132 | `f4_world::door`, `f4_navigation`; nobody joins them |
| Weapons, light and ammunition on a body; what is worn | 18 to 20, 46 to 48, 64, 91, 133 | Nobody: bodies |
| Hits, blood, pain, falling, getting up, dying, disarming, follow, help | 6, 8 to 14, 38, 39, 49, 75, 83, 84, 98, 99, 107, 109, 120, 123 | Nobody, or parts of `f4_ai::life` and `combat`: actors in the frame |
| How an actor looks: models, heads, faces, bones, skin | 25, 77, 81, 89, 90, 105, 106, 108, 114, 117, 124 | Nobody: bodies. `f4_scene::head` makes heads |
| The body that walks, flies or is a ragdoll | 42, 43, 60, 66 to 68, 70, 82 | Nobody: `f4_physics::character` |
| Projectiles, shots, hazards | 28, 54 to 58, 135 | `projectile`, and nobody for hazards |
| Looks of magic and other effects | 2, 15, 45, 50, 52, 59, 72, 73, 78, 112, 115, 116 | `f4_scene::temporary`; nobody joins them |
| Spells and perks that are taken away | 80, 85, 86 | `f4_ai::perks::remove`, `magic::active` |
| Water: splashes and ripples | 36, 37 | Nobody |
| Decals on many things | 62, 63 | `Marks`; an emitter nobody |
| V.A.T.S., slow time, tinted models | 92 to 95, 104 | Nobody |
| The player: arms, waiting, lamp of the Pip-Boy, a tip, leaving a seat | 69, 79, 100, 103, 131 | Nobody |
| Lamps and ropes | 121, 122; 118 | `f4_scene::light`; `2-lightning` |
| Settlements, the list of an inventory | 119, 125, 127 to 129, 137 | `settlement`; `inventory` tells at once |

`TaskUnpackFunc` stays `todo`: kinds 4, 27, 29, 68, 71, 84, 96, 97, 99 and 134 do more than one call. Who owns one of them has to read its `case`.

## A reference goes

`DeferredDeleter::Add` with a reference does this at once: links to it are cleaned up, somebody unique may come again, scripts are told that the form is deleted if it was made in the game, the handle and the form ID become invalid. The rest happens in `Streaming` of this frame or a later one (`fDDUpdateBudgetMS`), in `ReferenceHandleProcessPolicy::ProcessItemImpl`:

| In this order | `Cells::delete` |
|---|---|
| **A reference that persists stays**, unless all data goes | Not asked |
| Water that somebody has placed leaves the collision of its cell | No |
| What only persisted for it does not do so any more (`RemoveParentsFromPersistentChildren`) | No |
| It is marked as deleted | Yes |
| Its model goes, or is not read any more | `Change`s only know whole cells |
| An actor stops to fight, and nobody changes how closely it is looked at | No |
| Its changes of inventory are forgotten | No |
| Whoever uses it stops that (`RefrInteraction::ClearAllInteractions`) | No |
| It leaves its cell, and its handle is free | Yes |

Who needs to hear of it and has a function for that: `f4_gameplay::crime::law::Law::forget_reference`, `radio::Radio::remove_receiver`, `activate::remove`, `f4_ai::life::dying::remove`, `detection::knowledge::remove`, `looking::attention::forget_missing`, `f4_world::places::Places::forget_made`. Nobody calls them together.

## Start, end, focus, pictures

- **Without focus**, the original stops: no frame, 50 ms of sleep, all sounds paused. It goes on if `bAlwaysActive` is set, and while it loads. `bPauseOnAltTab`, which is on, also opens the pause menu (`MenuControls::ForcePauseGame`). Going back measures the time anew, so the world does not jump, and lets go of held keys. While Alt and Tab are down, a frame ends right after it has begun.
- **Here**, `Devices` forgets keys when the window loses focus, and nothing else happens: the world goes on.
- **The mouse** is kept in the middle half of the window while no pointer is shown.
- **Going back to the main menu** (`Main::PerformGameReset`): loading screen, no changes are saved, sounds stop, paths stop, the player leaves their cell, all cells go, what waits is deleted, changes are undone, the main menu opens, paths go on. If add-ons have changed, all data is read again.
- **Ending**: what waits is deleted first, and then nothing is put off any more. Ours is `Drop`.
- **Pictures of the screen**: `ScreenShot%d.png` beside the game, with a number that goes up and is kept in the settings (`iScreenShotIndex`), and the line "ScreenShot: File '%s' created.". `f4_ui::controls::Keys::take_screenshot` says when, and nobody takes one.
- **Sizes of memory** (`MemoryLevelManager`, `MemoryManagerFile`): Rust has one allocator. `AppResourceCaching` copies files to a faster disk, and is off (`bEnableFileCaching`).

## What `2-wire` has to change in `game.rs` and `crates/f4/src`

1. Call each part in the stage that the table names. Above all: fighters and projectiles in `Actors`, scenes in `Scripts`, magic of the player in `Controls` also while paused.
2. Settlements in `Begin`, after the calendar.
3. `doors::in_reach` runs in `Controls`. What the player aims at belongs to `Senses`, after all have moved.
4. Stop the frame and the sounds without focus, as above, and give the next frame no time from before.
5. `Cells::delete` needs the question whether the reference persists, and somebody has to tell all those above.

## Proof

Oracle C1, profile `exe`. All six tests take 0.1 s together in debug.

| Test | What it compares |
|---|---|
| `a_frame_goes_through_the_stages` | The game's `JobListManager::Init`, `RunJobLists` and `Main::OnIdle`, twice: 114 calls of jobs and 33 of the main thread, in order, and their stages with `Stage::ORDER` |
| `a_menu_stops_the_same_stages` | The same in a menu: no job runs, and the stages are those of `Stage::runs` |
| `jobs_are_divided_by_signals` | Which jobs of a list can wait for which, and what ends a list |
| `jobs_wait_only_for_what_is_before_the_signal` | The game's own list of jobs, with a second thread that comes by during a job |
| `work_done_at_once_has_the_same_order` | 100 orders of 120 kinds of work, up to 40 of them asked for by others: the game with its list against the game without one |
| `only_what_comes_during_the_work_has_to_wait` | Time and rounds |

**Planted errors: 13, all found.** Eight in `stage.rs`: five pairs of stages swapped, menus after senses, a menu that stops plans, and one that does not stop physics. Three in the game's tables of jobs, and two in its lists of work. One of those in the tables was no error at first, as it swapped two entries back again; written properly, it was found.

**Ledger.** 60 random rows of those closed were read again in the machine code, with their callers. **Two were wrong:** `PlayerCharacterUpdateTimers` changes the time for V.A.T.S. and is open again, and `NoWin32FaultHandler` does not do nothing, but says yes. So all 65 rows with that reason were read, and three more were opened again: limbs with decals on skin, rumble of power attacks, and the cloth of the player.

## Not tested, and open

- **What the jobs do.** The test only says when they are called, and which stage has them is read from their code.
- **The running game** and its threads. Which of the jobs that may run side by side comes first is chance there.
- 18 kinds of work were not put into the list, as they look at more of an object than a test without the game's data has: 0, 1, 22, 24, 27, 41, 45, 52, 71, 113, 115, 118, 125 to 128, 130, 134. They share the code of the others.
- While time stands still without a menu (`bFreezeTime`). `Pace` has no such state, as DECISIONS.md says.
- Cells that wait, a vertibird, settlements that are on, and cloth of the player: their branches of the frame did not run.
- `ReferenceHandleProcessPolicy`, `PerformGameReset`, focus and pictures of the screen were only read.

## Decisions

1. **No `later.rs`.** The order is the same without it, and the script's own list exists (`scripts::later`).
2. **No stage moves for the five calls out of order.** Settlements and the clock are between the same neighbors in the circle of frames, and a second turn for work has nothing left to do here.
3. **Functions that only put work off are `dropped`.** What does the work has a row of its own.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Work for the main thread, such as a death or a thing that disappears | Is done later in the frame, or after `Surroundings` | At once | A script that asks in the same frame | `work_done_at_once_has_the_same_order` in `crates/f4-oracle/tests/one_frame.rs`, for the order |

## Ledger

One `cargo xtask mark -`: 490 `dropped`, 72 `generated`, 3 `ported` (`Main::OnIdle`, `JobListManager::Init`, `RunJobLists`, all `f4_game::game::Game::frame`).

These stay `todo`, without the leading `0x14`:

| Who | Rows |
|---|---|
| AI levels (2-ai-levels) | d3c8b0 d3c920 cbda00 cbda40 cbdaa0 |
| The picture | d38700 d39a60 d39b30 d3a0a0 d3a330 d3a5a0 d3a9c0 d3c120 d3cbe0 d3cbc0 d3d590 d3e270 d3ca70 d40840 d41ab0 d56710 d55d60 d55e40 d55e60 |
| The running game (2-wire) | d39c70 d39e40 d3bf50 d3b5c0 cbfe30 d43940 cbd090 |
| Riding a vertibird | d40eb0 d41170 d41330 d414f0 d43890 |
| Sleeping and waiting, paths, walking | d3bef0 d516d0 d51730 d51810 d51870 d51970 d519e0 d51a50 d51ac0 d51b30 d51b90 d51bd0 d51c30 d51c70 d48da0 d48e40 d534e0 |
| The HUD and menus | d44f70 d478b0 d4b150 d4bdf0 d515e0 d4aba0 |
| Cloth and distant land | cbdff0 cbdf50 cbdfa0 cbe1b0 cbe2c0 |
| Settlements | cbd710 d5f230 d5f310 d5f430 |
| Limbs, and rumble | cbd5d0 d39db0 |
| Saves | d56870 d56960 |
| Bodies | d56250 d56460 d56620 d64280 d64360 d65a50 |
| Work that is put off | d60440 d586f0 d63810 d5c450 d5f120 d5ddc0 d63790 d64930 d64a30 d64b00 |
| Deleting a thing | d241c0 d32b90 d2d160 d32d60 |

Not touched: the 55 rows of slice 5 (start and end).

## Slices that should follow

1. **Without focus**, and going back to the main menu, with slice 5.
2. **A single thing changes**: a model that comes, goes or moves while its cell is there, for the viewer and `Solids`. Eighteen kinds of work above wait for it, and `2-wire` names it too.
3. **A reference goes**: one function that tells everybody, in the order above.
4. **Explosions and hazards**: nobody has them, and projectiles already send events for them.
5. **A picture of the screen**: short, and everything for it is there.
