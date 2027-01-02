# 2-combat-frame: the frame of combat (AI33)

No new dependency. Everything is in `crates/f4-ai/src/combat/{events,board,state,controller}*`; only the lines for these modules in `combat.rs` are changes to what was there.

## The types that other slices build on

All are in `f4_ai::combat`. The numbers are those of the slices in `2-ai-map.md`.

| Type | What | Who fills or uses it |
|---|---|---|
| `controller::Fighter` | One fighter: target, stances, and the parts that have a say | All |
| `controller::Parts` | The trait through which a fighter asks and calls weapons, trees, areas, selectors, aims, views and their body | 34 to 39, 45 |
| `controller::{AimKey, ViewKey, AreaKey, SelectorKey, PathKey, ClusterKey, RequestKey, KeptKey}`, `board::{CoverKey, SuppressionKey}` | Keys for the arenas of those slices | 35, 37, 38, 42, 43, 50 |
| `controller::Choice` | Several that want to have a say, and the one that counts | 37, 38 |
| `controller::{Fights, Group, GroupId}` | All groups, and what they need of one | 35 |
| `controller::{Search, SearchSettings}`, `controller::{Music, MusicSettings, Battle, Duel}` | How near the player is to being lost, and the music of fights | 35, the HUD, sound |
| `controller::{Thing, Things, Saved, Loaded, Class}` | Things that saves write once and then name by number | All that save |
| `controller::{PlaceChecks, PlaceJudge, StraightPath, SideSettings}` | Whether a place is good, and how far a straight way goes | 36, 41, 46 to 51 |
| `board::{Board, Key, keys, Flags}`, `board::{save_timers, load_timers}` | What somebody, a group or everybody keeps in mind, and timers of a context | All |
| `events::{Event, EventKind, Listeners, Listener, tell}` | What happened, and who hears of it | All |
| `state::State` | How the fight goes: sight of the target, courage, reach, dangers, the past | All |
| `controller::{Line, LineSettings, Boards}` | What is said, and how long it is quiet after that | All |

## A fight from beginning to end

1. `Fights::attack` or `join` says which group somebody is in. With `Joining::Begins`, make a `Fighter::new`, add what says where they aim, look and stay and whom they choose, and call `change_style`.
2. Each frame, `update` is for those near the player and `update_far` for the others. `change_distance` is for the moment between both.
3. What happens to the fighter comes in through `be_attacked`, `be_hit`, `begin_shooting`, `attack`, `lose_weapon`, `use_door`, `cannot_reach` and `tell`.
4. `should_stop` says whether the fight is over. `end` ends it; then take the fighter out of the group. `Fights::clean_up` removes groups in which nothing goes on.
5. After a save was loaded: `Fighter::load`, then `change_style`, then `Fights::rejoin`.

## What comes in from elsewhere

- **Everything about the actor** comes through `Parts`: whether they can act, are dead, strike, crouch or move, and everything that they do. Nothing here knows an actor.
- **A group** is whatever implements `Group` (35). `2-combat-groups` can put its own type in `Fights`.
- **Dangers** come as a `DangerReport`, with who just missed the fighter (36).
- **The tree** is called through `Parts::{update_tree, restart_tree, abort_tree, end_tree}` and is a `tree::Machine`.
- **Things in saves** are written and read by who has them, through `Things`; weapons through `SavedParts`.
- **Words for a line** are found by who knows quests and topics. `Line::can_be_heard` says whether to look for them, and `Line::say` lets them be said.

## Proof

`crates/f4-oracle/tests/combat_frame/`: 27 tests, all against the game's own code (C1). They need `exe`; the names of the original came from `pdb`. All together take about 6 s in debug.

- **`fighter::whole_fights_go_the_same_way`:** made-up fights of up to 60 steps: frames near and far, hits, strikes, targets, stances, doors, aims that come and go, and the end. The same are: everything that is called, in order, and after each step the save of the state, the target, the stances and every choice. 1,000 cases each time; 6,000 were run at once.
- **`saves`, `objects`, `boards`, `fights`:** the game reads what ours wrote, and ours reads what the game wrote, for states, fighters, boards, all fights, and things that name each other. States also with old versions of saves.
- **`questions`, `lines`, `hearing`, `styles`:** what is asked of a state, who is quiet how long, who is told in which order, and which trees a style changes.
- **15 tests without the game** are in the modules and run in CI.

### Planted errors

126 were planted in the shipped code, one at a time and chosen by chance: another comparison, sign or constant, or a line left out. The tests with the game found 112 at once. 14 were missed, two of them the same one:

- **Ten showed gaps, and are found now.** That somebody was hit was filtered out of the comparison. Nobody looked whether stances follow a new way, whether two fighters can have things with the same number, whether places of groups are given up, or what happens for a target straight along an axis. The others were exact limits, such as two minutes after an attack.
- **Two are exact limits of distances** that random places do not hit: in `should_hide`, and the shortest way in `StraightPath::goal`.
- **One changes nothing:** how long a line is quiet that has no timer.

Two more in `end` and `use_door`, which came later, were found.

## What was not tested

- **`Fighter::new` as a whole.** The original needs a whole actor for it. The state, the board and the timers that it makes are compared.
- **`Fights::rejoin` and `has_target`** have tests by hand only.
- **What `Parts` does.** The game's side had stand-ins at the same places.
- **The owner's saves.** What fighters hold on to (aims, weapons, trees) belongs to other slices, so a real save cannot be read to its end yet.
- **Saying something while nobody has a group or a controller.** Ours always has both boards.

## Decisions

- **One trait for all parts**, and not one for each slice. The order in which things are asked and called is what this slice is about, and one list of calls can be compared with the original's.
- **A board is a list of values by name**, with typed keys. The original keeps bytes at offsets in a stack of memory. Saves name values, so names it is.
- **Events are told at once.** The original also queues some for another thread.
- **Nobody keeps the list of local actors** that the original has beside its groups: nothing reads it. Saves get a list with nothing in it, and entries of old saves are skipped.
- **Names of trees that a fighter has for themselves** are kept in the order in which they came. The original has a table whose order depends on memory.
- **Kept though odd:** of two doors on boards that merge, the first one stays with the later time. Selectors with the same rank stand in the order that the original's way of sorting leaves. Somebody who can be reached already, and is noted so again, makes the fighter look for weapons anew. Music that was about to stop, in a fight that deserves it again, stops a little later all the same.
- **Where the decompiled C++ was wrong,** the machine code was followed. That was so for the odds (own strength divided by that of the targets), for what `SetTarget` asks of the group, for the traces of a target, and for the test for crouching.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Somebody stops listening while an event of a fight is told | Is told all the same if others listen too, also if they are gone by then | Is not told | Nobody, unless the game crashes | `who_leaves_is_told_no_longer` in `crates/f4-ai/src/combat/events.rs` |
| A save has a thing of a class in a fight that there is not | Crashes | Loading gives an error | Who loads a save of another program or a broken one | `things_are_written_once` in `crates/f4-oracle/tests/combat_frame/objects.rs` |
| A line about a dead friend | Has no timer, and the game crashes if it is set for that line alone | Nothing has to wait | Nobody, as the game never does it | None: there is nothing to compare |

## The ledger

350 of the 410 rows of this slice that were open are closed, with `cargo xtask mark -`: 155 `ported`, 126 `dropped`, 66 `generated`, 3 `merged`. Nine of the ported ones are `untested:`, each with its reason. The other 60 stay `todo`, as they do somebody else's work:

| Rows | What | Slice |
|---|---|---|
| `0x1408a0240` `0x1408a0320` `0x1408a0420` `0x1408a04e0` `0x1408a06c0` `0x1408a06f0` `0x1408a07c0` `0x14089db30` `0x1409bced0` | Where and at whom an aim points, lines of sight, and what an aim and a view do after a shot or on a way | 38 |
| `0x1408a0b00` `0x1408a0b90` `0x1408a0c10` `0x1408a0d40` `0x1408a2e40` `0x1408a2eb0` `0x1408a2f50` `0x140ffe4a0` `0x140ffe510` `0x140ffe590` `0x1410a48f0` `0x14089df70` `0x1408a10f0` `0x1408a1120` `0x1408a1150` `0x1408a1930` `0x1408a1a30` | Areas: hold a position, keep inside, and whom a selector may choose | 37 |
| `0x1408a1b60` `0x1408a1d80` `0x1408b16a0` `0x1408c28b0` `0x140884800` `0x140886780` `0x140886af0` | Paths and requests to move | 41, 43 |
| `0x14108dda0` | Who just missed the fighter. What comes of it is here | 36 |
| `0x1409b7bb0` `0x14089de40` `0x141084610` `0x1410848e0` `0x141086c80` `0x1406dfc10` `0x140f007a0` | Groups: tell members, add targets, their frame, and after loading | 35 |
| `0x141022d00` `0x141022e80` `0x1410231b0` `0x1410235c0` | Find words for a line, and the player's voice | Dialogue |
| `0x14089ec60` `0x1410850c0` `0x140dd6240` | A new package, spectators, and who sees a body | 45 |
| `0x1408a2680` `0x14089fe70` | Begin the tree of a fighter, and tell each part after loading | 46, 37, 38 |
| `0x141086d90` `0x1411cabd0` | Edges of cover after loading, and the context of cover | 42 |
| `0x14088b260` `0x1408957e0` `0x14089b270` `0x1410d5680` `0x1410dd7c0` `0x1410ff430` `0x14110dc70` `0x14116a660` | Make the contexts of behaviors. Their timers are saved with `board::save_timers` | 46 to 51 |

## What should follow

35 (groups) first: it puts a real group into `Fights`. Then 36 to 39, which implement `Parts` piece by piece, and 45, which makes fighters of actors.
