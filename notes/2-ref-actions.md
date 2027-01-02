# 2-ref-actions: using things, and things that stand there

`f4-gameplay` now uses `slotmap`, which the workspace has already. The branch contains `claude/2-ref-events`, whose `f4_world::events::Event` the requests use.

## Result

| File in `f4-gameplay` | What |
|---|---|
| `activate.rs` | `Activation::activate` decides whether somebody can use something and what follows. `Uses` is what using leaves behind, `Labels` the forms that the rules look for |
| `activate/request.rs` | `Request`: what has to happen, in order. `Notice`: what the player reads |
| `activate/surroundings.rs` | `Surroundings`: what the rules ask the rest of the game. `Player` and `User` |
| `activate/doors.rs`, `seats.rs`, `things.rs`, `items.rs` | Doors; furniture, beds, workbenches and terminals; containers, switches, radios and what talks; items, lamps, books, holotapes, plants |
| `activate/locks.rs` | Keys, lockpicks, how hard terminals are |
| `activate/crosshair.rs`, `words.rs` | What the crosshair says, whether using is a crime, and every word with its setting |
| `activate/refusal.rs` | Why a companion does not use something |
| `activate/parents.rs` | Things that are used together with others, at once or later |
| `furnishings/opening.rs` | `Opener`: doors, containers and lamps that open and close, and what follows |
| `furnishings/destruction.rs` | Things that break in stages, damage themselves, explode, and are a threat |
| `furnishings/area.rs` | Whether a point is in an area |

What belongs to the world changes at once: locks, harvested plants, who used or opens something. All else is a request.

## How it was compared (C1)

`crates/f4-oracle/tests/using_things.rs`, 13 tests, 27 s in debug on a machine with 4 threads. The game runs its own `ActivateRef`, the `Activate`, `GetActivateText` and `CalculateDoFavor` of each kind, and its own functions for locks, crimes, parents, opening and breaking. What they ask the rest of the world comes from stand-ins that answer both sides alike, and what they do is written down as lines and compared with our requests.

| What | How |
|---|---|
| Using something | 4,000 random cases and 20,000 fixed ones, of 17 kinds of things: the same answer, the same requests in the same order, the same flags, actions, lock and opener. `everything_happens` names 60 things that have to come up, such as each notice |
| The crosshair | 4,000 cases: the same text, and the same answer to whether it is a crime |
| Companions | 4,000 cases: the same refusal, and whether they can open a container |
| Words | All 42 settings with their texts |
| Labels | Six by their names in the executable and `Fallout4.esm`, two by their letters in the list of default objects |
| Opening and closing | 4,000 cases with and without animations or a behavior graph: the same steps and the same state |
| Parents | 4,000 cases: what waits comes in the same frame, and the same things can be parents |
| Breaking | 4,000 things with up to 5 stages: health, stages, effects in order, resistances, threats, explosions to come, what is left after a long time |
| Areas | 4,096 points, half of them near the border |

`activate/tests.rs` has six small tests that need no game.

### Planted errors

73 in all, in every module. In the end the tests catch 72.

- Seven were missed at first and showed gaps in the tests, which are closed: a door through which somebody goes at the moment, thefts from a list, whether a harvested plant is saved as such, whether the player walks out of the other door, a seat with the label that it is none, two resistances above 100 %, and a hit that leaves the health exactly where a stage begins.
- One makes no difference: the percentage of health is rounded up already, so it is only 0 without health.

Comparing the labels with the real plugin found an error that no random case could show: the lockpick was taken from the list of default objects.

## What was not tested

- Where the player comes out of a door that one passes unnoticed differs by up to 0.002 units: the game turns matrices with other instructions.
- Things that use each other in a circle are only in our own test, as the original crashes.
- What uses a terminal without being a person: the original takes it for one and looks into its pockets. The test leaves that out.
- That the lockpick is the item with number 0xA is read from `InitializeDefaultForms`, which cannot run in a test.
- How hard a terminal is if `fHackLevelMult` is not a number or negative.

## What is needed from others

`Surroundings` lists it, with a sentence for each function. The most important:

| Function | Who has it |
|---|---|
| `name`, `owner_name` | `2-extra-data` has names of references |
| `has_item`, `is_empty` | `2-inventory` |
| `may_use`, `is_seen`, `can_pass_lock` | `2-ai-crime`, `2-ai-detection` |
| `user` | `2-ai-values`, `2-ai-procedures`; fades and furniture have no owner yet |
| `has_free_place`, `knows_how_to_use`, `is_upright`, `movement` | Animations and models |
| `conditions_hold` | `2-conditions-people`, `2-conditions-world` |
| `can_pick`, `can_hack`, `harvest_count` | Perks (`2-ai-values`) |

Whoever joins them calls `Uses::remove` when a reference goes, `Parents::add` when one comes, `Activation::update` in each frame that no menu stops, and `Opener::end` when an animation is over.

## Decisions

- **Requests, no callbacks.** Using one thing can use many others. A list keeps the order of the original and can be compared line by line.
- **One trait for questions.** The rules ask some 30 things of seven other tasks, most of them only in certain cases. Plain data would mean to work out all of them for each look of the crosshair.
- **People and mines are `Outcome::Elsewhere`.** Talking to people, looting and pickpocketing belong to dialogue and inventory.
- **No doors with random destinations.** No plugin of the game has any.

## Found in the original

- A door without a name does nothing for people, unless a room is shown on the way through it.
- The list of default objects has a lockpick (`LKPK`), but the game never asks for it. A mod that changes it changes nothing.
- A terminal that gets harder with its place is never harder than "very hard", so one that needs its key can be hacked then.
- An area in the form of an egg counts as a ball.
- What was harvested from a list is never stolen by a companion, other than what is always the same.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Things that use each other in a circle | Crashes | Stops after 64 | Mods that do so work | `levers_that_use_each_other_come_to_an_end` in `crates/f4-gameplay/src/activate/tests.rs` |
| Names of containers with an owner that are longer than 259 letters together | Ends the program | Shows them whole | Nobody, as far as known | None: the original ends |

## Ledger

Run with `cargo xtask mark -`: 57 `ported`, 45 `generated` (destructors, factories, start-up code), 51 `dropped` (empty functions, constant answers, parts of forms by letters, and links that are resolved after reading).

**For whoever joins the branches:** these functions are done and compared as well, but are not in the rows of this task, so they were left alone:

```text
ported	f4_gameplay::furnishings::opening::Opener::swing crates/f4-oracle/tests/using_things/themselves.rs::things_open_and_close_the_same	0x140142c10
ported	f4_gameplay::furnishings::opening::Opener::set crates/f4-oracle/tests/using_things/themselves.rs::things_open_and_close_the_same	0x140143c30
ported	f4_gameplay::furnishings::opening::Opener::end crates/f4-oracle/tests/using_things/themselves.rs::things_open_and_close_the_same	0x1401430f0
ported	f4_gameplay::furnishings::opening::Opening::of crates/f4-oracle/tests/using_things/themselves.rs::the_same_things_are_open	0x1401439b0
ported	f4_gameplay::furnishings::opening::Opening::is_for crates/f4-oracle/tests/using_things/themselves.rs::the_same_things_are_open	0x140142ba0
ported	f4_gameplay::activate::parents::Activation::use_children crates/f4-oracle/tests/using_things/themselves.rs::what_waits_comes_at_the_same_time	0x140481850
ported	f4_gameplay::activate::parents::Activation::update crates/f4-oracle/tests/using_things/themselves.rs::what_waits_comes_at_the_same_time	0x1404819b0
ported	f4_gameplay::activate::items::Activation::harvest crates/f4-oracle/tests/using_things.rs::using_things_does_the_same	0x1401620f0 0x1403138e0 0x140347660
ported	f4_gameplay::activate::items::Activation::take crates/f4-oracle/tests/using_things.rs::using_things_does_the_same	0x140325660
ported	f4_gameplay::activate::items::Activation::use_book crates/f4-oracle/tests/using_things.rs::using_things_does_the_same	0x140336b00
ported	f4_gameplay::activate::items::Activation::take_note crates/f4-oracle/tests/using_things.rs::using_things_does_the_same	0x14056eb60
ported	f4_gameplay::activate::crosshair::Activation::text crates/f4-oracle/tests/using_things.rs::the_crosshair_says_the_same	0x140313900 0x1403476d0 0x140336e00
ported	f4_gameplay::activate::crosshair::Activation::text_of_item crates/f4-oracle/tests/using_things.rs::the_crosshair_says_the_same	0x1403256d0
ported	f4_gameplay::activate::refusal::Activation::refusal crates/f4-oracle/tests/using_things.rs::companions_refuse_the_same	0x1403139d0 0x1403257b0
```

`cargo xtask mark -` accepts them (tried, and taken back).

357 rows of the two slices are left, and they are no part of using things:

| Rows | What they are |
|---|---|
| 181 of slice 12 | Nearly all `TESObjectREFR`: speech and scenes of references, actor values, keywords, magic, looping sounds, and loops over inventories |
| 41 `TESFurniture`, 1 more | Furniture for several people, what parts change, obstacles for ways |
| 36 `BGSDestructibleObjectForm` | Nodes of the model that fly off, explode or show damage; files of the models that come instead |
| 34 doors | Rooms that are shown on the way, doors with random destinations, the fade and the arrival of the player with their followers |
| 16 `TESLight` | The light itself and its flicker: `2-lamps` |
| 24 terminals and talking activators | Pages of terminals, voices, copying of fields |
| 12 `TESObjectACTI`, 10 `BGSPrimitive`, 3 `TESObjectCONT`, 2 more | Water, portals and hiding areas; fields after reading |

## Slices that should follow

1. **Rooms on the way** (`AttachTransitionCell` 0x14033e510 and its helpers, 9 functions, 5 KB): `Request::ShowWay` and `LeaveWay` ask for it.
2. **Through a door** (`HandlePlayerTeleport` 0x14033cd30, `DoorTeleportPlayerArrivalCallback` 0x14033d9c0, `PlayerPullFollower` 0x14033dbb0): with `2-cells`.
3. **Breaking models** (`SpawnExplosionsAtBlastNodes` 0x14013b930 and its neighbors): once things in the world have their models.
4. **Furniture for several people** (`HandleMultiActorFurniture` 0x140316230): with the AI that sends people to furniture.
5. **Join it**: implement `Surroundings` in `f4-game`, and carry out the requests.
