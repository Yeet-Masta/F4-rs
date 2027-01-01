# 2-statistics: what the player did, in numbers

No new dependencies. `f4-gameplay` now uses `f4-core`, `f4-formats` and `f4-save`, which are ours.

## Result

`f4_gameplay::statistics` has all 99 statistics of the game with their names and groups, counts what raises them, tells scripts that wait for a number, and reads and writes their block in saves.

| File | What |
|---|---|
| `statistics/stat.rs` | `Stat` and `Category`: one table, a line for each statistic. The titles that players see are not in it, only the names of their settings |
| `statistics/event.rs` | `Event` is what the player can do. `Statistics::count` says what raises what. `Labels` finds the keywords and forms that decide it |
| `statistics/watch.rs` | Scripts that wait until a number is large enough: `RegisterForTrackedStatsEvent` and its relatives, and their place in saves |
| `statistics/script.rs` | `Game.IncrementStat` and `Game.QueryStat` |
| `statistics.rs` | The numbers, the best scores of games on holotapes, and the block in saves |

The original has about 40 classes for its events. Here they are the lines of one `match`.

**What the program does not raise itself:** nothing in the source changes Paralyzing Punches, Robots Disabled, Animals Friended, Wasteland Whispers, Intimidations, Bright Ideas, Grand Slams, Fits of Rage, Money Shots, Grim Reaper Sprints, Four Leaf Clovers, Workshops Unlocked, Supply Lines Created and the six numbers of a settlement. Scripts can, by `Game.IncrementStat`. Which scripts do was not looked up, as they were not among the files of this task.

**Challenges:** this game has none as Fallout: New Vegas has. The only thing that the source calls so is persuading somebody, which is `Event::SpeechSucceeded`. How likely that is belongs to dialogue.

**Achievements and perks:** the program has no list of achievements that looks at statistics. What is left for them is that scripts wait for a number, which was not looked up in the scripts. Conditions ask by `GetPCMiscStat`, whose number is `Statistics::with_checksum`.

## How it was compared (C1)

`crates/f4-oracle/tests/statistics.rs`, 10 tests, 7 s in debug. The game's own objects count the events, its own `TrackedStatsEventHandler` tells scripts, and its own functions load and save.

| What | How |
|---|---|
| Any series of deeds | 400 series of up to 119 steps: deeds of 18 kinds, scripts that add, wait and stop waiting, scores, saving and loading in between. After each step all numbers are the same, and the same scripts were told the same in the same order |
| Names, groups, titles, what the Pip-Boy shows | All 99, and the settings of the titles |
| Saves | The blocks of all four saves of the owner: the same numbers, and the same bytes from both |
| Who waits, in saves | 500 cases in which scripts can be gone, in versions 12 and 17. What one writes, the other reads. Versions 0 and 11 by hand |
| Default objects | The names and letters, with Fallout4.esm, DLCCoast.esm and DLCNukaWorld.esm |
| `IncrementStat`, `QueryStat` | The same results and complaints, 7 names |
| Order and silence | Who stops waiting leaves a gap that the last one takes. Loading tells nobody, and adding 0 does not either |

What the events are about are stand-ins: a quest has only its kind, a weapon only its kind, a race only its keywords. What that code asks of other parts of the game (who has a keyword, the level of difficulty, how many caps there are) the test answers.

## What others have to give

Nothing sends events yet. Whoever does, calls `Statistics::count` with an `Event`, `Labels`, and the list of requests for scripts:

- **Whoever tells an event looks first whether it was the player.** The original does that in some of its classes, and in others before.
- Keywords are those that a thing really has, with those of a changed item.
- `ChestLooted`: only for a container that `Labels::is_chest`, and once. The reference keeps that in flag `0x10000` of its form flags, which saves have.
- `CapsChanged` needs the number before, after, and what the player carries now. `Statistics::raise_most_caps` is also called once at the start.
- `is_survival`: the level of difficulty is 6.
- Setting the difficulty writes the level plus 1 into `Stat::GameDifficulty`, and loading takes it from there (`PlayerCharacter::LoadGameDifficultyLevel`). Turning survival mode off writes 1 into `Stat::SurvivalDenied`. Both use `Statistics::set`.

Wanted outside of the files of this task:

1. **A field `statistics: Statistics` in `Engine`**, with `impl Counting for Engine`, and `statistics::script::add_to` where natives are registered. `Counting` is the only trait here.
2. **`f4_script::Object` does not say which script called.** `RegisterForTrackedStatsEvent` is for one script, not for all on the same thing. `Event::class` has room for that, but a method of `ScriptObject` only gets a `Handle`. So these three functions are `Statistics::watch`, `unwatch` and `unwatch_all`, and no natives yet. All other events that scripts register for have the same need. The texts of their complaints: `"%s" is not a valid stat, registration ignored` (an error, without the stack) and `Cannot register unbound script to receive tracked stats events`.
3. Saving scripts (S1d) calls `save_watches` and `load_watches` in the place of this block.

## Decisions, with reasons

- **Names are compared without case, and kept as the game spells them.** `Name` would take the spelling that was used first anywhere, and the block in saves would depend on that.
- **Names that are not in `Stat` are kept beside them**, because scores of games by mods have any name.
- **`Event` has the facts and not pointers to things**, so that nothing here needs the world. The original's checks for the player are left to the sender.
- **The order in which scripts are told is the original's**: the last one takes the place of each who was told. Scripts can notice.
- A victim without a race is not possible in `Victim`. The original counts only whether it was legendary then.

## Rows for CHANGES.md

Different on purpose:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Who waits for which number, in saves | In the order of a hash table | In the order in which the numbers were first waited for | Nobody | `scripts_wait_on_after_loading` |

Found and not fixed, as it changes what saves or scripts see. The owner decides:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The first score of a game on a holotape that a mod adds | The question for a score that is not there gives the last number in the list, so a first score that is not better than that one is not kept, and a wrong best score is shown | The same | Who plays such games | `the_same_deeds_give_the_same_numbers` |
| Scores of games that mods add | Saved, but after a new start not loaded, as only known names are | The same | Who plays such games | `what_is_not_known_is_not_loaded` |
| `Game.IncrementStat` for Game Difficulty and Survival Denied | Complains "Nope." and changes the number all the same. The console command really refuses | The same | Scripts | `functions_for_scripts_do_the_same` |
| A script is gone that waited for a number | When a save is loaded, all others that waited for the same number wait no longer | The same | Who takes out a mod while others wait | `others_wait_no_longer_if_a_script_is_gone` |

## Not tested

- The running game: who sends which event, and when. The comments say what the names of the events say.
- The holotape menu itself. The test calls the three functions that it calls, in the order of the C++.
- The array with both arguments of `OnTrackedStatsEvent`, as the test replaces the call of the script. Their order is from the C++ and the declaration.
- Names outside ASCII, and names of more than 65,535 letters, for which the original keeps the length modulo 65,536.
- Old saves with a script version below 12. None is there; the test makes up the bytes.

## Planted errors

28, one at a time, in all files of the module. 26 were found at once. The other two got a test each, and are found now:

| Planted | Found now by |
|---|---|
| Adding 0 tells scripts, which shows only if a save was loaded in between | `adding_nothing_tells_nobody` |
| Who stops waiting leaves no gap, so the others hear in another order | `the_last_takes_the_place_of_who_waits_no_longer` |

The tests found four mistakes that were not planted: a question for a score that is not there, a setting whose name has a letter missing in the original (`sMiscStatSuppyLinesCreated`), and two in the test itself.

## Review against the skill

Checked by the lines of the index: `own-`, `err-`, `num-`, `type-`, `api-`, `name-`, `pat-`, `coll-`, `conv-`, `trait-`, `macro-`, `doc-`, `test-`, `unsafe-`, `lint-` and `anti-`. Repaired: the events had a function of more than 100 lines, and three comments said more than is known. Left aside:

- `macro-prefer-functions`: a macro declares `Stat`, as an enum and its four tables would have to be kept equal by hand.
- `coll-map-choice`: names are looked for one after the other. There are about 100, and the order has to stay.
- `type-no-stringly`: scripts and games on holotapes name numbers by text, so there are functions with names beside those with `Stat`.

## Ledger

The marks were made with `cargo xtask mark -` and can be read from the ledger: all rows that this pull request changes. 506 rows:

| Status | Rows | Which |
|---|---:|---|
| `ported` | 85 | The functions of statistics, their events, and who waits |
| `generated` | 383 | Destructors and names of globals. 367 of them are four shapes of machine code that differ only in addresses: 146 of 12 bytes, 107 of 39, 75 of 79 and 39 of 15. The other 16 were sorted one by one |
| `crate` | 21 | `std`: arrays and hash tables |
| `merged` | 11 | Copies whose machine code was compared; they go to the same rows as other copies |
| `dropped` | 6 | Registering for events, and functions that do nothing |

Still `todo` in these files, 10 rows: the log of who waits (`DumpEventInformationToLog` and its texts), which belongs to the log of scripts, and 0x1414762a0, a copy of a function that has no row to go to yet. Also `todo`, and in files of others: the console command `ModPCMiscStat`, the condition `GetPCMiscStat`, and the three natives above.

## Slices that should follow

1. Send the events, with each slice that has one: kills and critical hits with combat, quests with quests, crafting with crafting, caps and junk with the inventory.
2. The page with statistics in the Pip-Boy: `Number::title`, `is_shown`, and the order of `Category::SHOWN`.
3. Difficulty: setting, loading, and survival mode.
4. Scripts that register for events of all kinds, once `Object` knows the script.
