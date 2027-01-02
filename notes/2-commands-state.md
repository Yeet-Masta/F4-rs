# 2-commands-state: the console shows scripts, quests, forms and settings (S3d)

No new dependency, and no `Cargo.toml` changed. Begun at `claude/2-train11`.

**Outside of the brief's paths:** `commands/running.rs` has a new field, `Running::lent`, as `notes/2-commands.md` says for what `Running` has not, and its trait `Files` has two new methods, which by default say that nobody can do it yet. In the tests, the programs `commands_about_scripts` and `commands_about_quests` are new, and `commands_about_people` and `commands_about_world` say that they do not use all of `asking.rs`. In `script_machine/original.rs`, the field `game` is public now.

## What is there now

Of the 211 rows of slices 45 and 46, 99 were closed here and 9 before; 103 stay open. Of the 116 commands in the two groups, 48 have code here now, two are done by the console itself (`GetSelectedRef`, `RunConsoleBatch`), four are empty in the released game, and 62 still wait. One of these is `PickRefByID`, which works but for one thing.

| File in `crates/f4-gameplay/src/commands/` | Commands |
|---|---|
| `scripts/calls.rs` | `CallFunction`, `CallQuestFunction`, `CallGlobalFunction`, `AttachPapyrusScript` |
| `scripts.rs` | `SetPapyrusVar`, `SetPapyrusQuestVar`, `DumpPapyrusStacks`, and seven that measure scripts, which the released game refuses |
| `scripts/printing.rs`, `scripts/words.rs` | Variables and properties of scripts as lines, and words as values |
| `state/search.rs` | `Help`, `FindForm`, `ShowGlobalVars`, `DumpFormList` |
| `state/quests.rs` | `ShowQuests`, `ShowQuestVars`, `ShowQuestAliases`, `ClearQuestAliases`, `ShowQuestLog`, `ShowFullQuestLog`, `ShowQuestTargets`, `SendDialogueEvent` |
| `state/controls.rs` | `ForceEnablePlayerControls`, `ResetForceEnabledPlayerControls`, `ResetInputEnableLayer` |
| `state.rs` | `SetConsoleScopeQuest`, `ShowLinkedLocations`, four settings of reflections, `RefreshINI`, `SaveIniFiles`, and those that only print a line |

### In `f4` today, most of them still say `not there yet`

`Engine` has no quests and no scripts, and `f4_game::Typing` keeps the list of commands for itself. So each part comes in through `commands::state::Lent`, and whoever has it lends it:

| Field of `Lent` | Who has it | Without it |
|---|---|---|
| `commands` | `f4_game::typing`: a copy of `console.commands`, as `enter` borrows the console | `Help` is not there for commands |
| `quests` | whoever puts `Quests` and a `quests::World` into the game | the eight commands about quests |
| `scripts` | `scripts::Together` with the `Scripts` of a frame and their `Host` | all but those that measure scripts |
| `scope_quest` | `f4_game::Typing`, which has to keep it from line to line | `SetConsoleScopeQuest` |
| `location_links` | `f4_world::places::LocationLinks` | `ShowLinkedLocations` |
| `controls` | `f4_platform::input::layers::InputLayers`, through the trait `Controls` | the three about controls |

`RefreshINI` and `SaveIniFiles` need `Files::refresh_settings` and `Files::save_settings` in `f4_game::typing`, which only have to call `CurrentSettings::refresh` and `save`. What these do is proven already (`the_console_and_scripts_do_the_same`); what is missing is that somebody can type them.

Without any of it, `FindForm`, `ShowGlobalVars`, `DumpFormList`, `Help` for forms and variables (filters 3 and 4), and the lines that are only printed work now. The settings of reflections work as soon as something declares them to `CurrentSettings`.

`Together` borrows the scripts and the `Host`. If the `Host` is what has the `Engine`, it cannot be lent at the same time as `Running::engine`. Whoever joins them has to split it, or implement `ScriptHost` in another way.

## Commands that are not there, and what they wait for

Their rows stay `todo`.

| Waits for | Commands |
|---|---|
| The minds of people in the running game (`2-ai-life`, `2-ai-choose`, `2-ai-detection` and who joins them) | `ToggleAI`, `ToggleHighProcess`, `ToggleLowProcess`, `ToggleMiddleHighProcess`, `ToggleMiddleLowProcess`, `ToggleAiSchedules`, `ToggleDetection`, `ToggleDetectionStats`, `ToggleCombatAI`, `ForceDetect`, `PrintNPCDialog`, `ToggleEmotions`, `SetFaceTarget`, `ShowHeadTrackTarget` |
| People who follow paths (`2-path-follow`) | `PathToRef`, `GetDistanceFromActorsPath` |
| Values of actors, and spells that they know, in `Engine` | `GetValueInfo`, `PlayerSpellBook` |
| A way for commands to select something. `f4_script::console::Session` is not in reach of `World`; a method there that gives the new selection would do | `PickLastRef`, `PickNextRef`, `PickNextActor`, `PickClosestActor`, `IsLastRef`. The row of `PickRefByID` is open only for what it says about combined meshes |
| Small things in `f4_gameplay::quests`, which have code but are private: `fill_aliases`, `begin`, and a stage of a quest that does not go on | `SetQuestAliases`, `StartAllQuests`, `CompleteAllQuestStages` |
| Commands that move or disable (`2-commands-world`) | `MoveToQuestTarget`, `DisableDistantReferences`, `PlaceFurnitureTester` |
| Scenes and talk in the running game (`2-scenes`), and a way to pause a `Performance` | `PauseScene`, `SetForceSpeechChallengeAlwaysSucceed`, `SetForceSpeechChallengeAlwaysFail`, `ResetDialogueFlags`, `ToggleConversations` |
| A list of what `Registrations` and `Timers` have, which are private | `DumpPapyrusTimers`, `DumpPapyrusLOSEvents`, `DumpPapyrusDistanceEvents`, `DumpPapyrusEventRegistrations` |
| "References that stay" (`notes/2-form-basics.md`) | `ForcePersistent`, `DumpPapyrusPersistenceInfo` |
| A machine that can read a class again | `ReloadScript` |
| Inventories in `Engine` | `ShowInventoryVars` |
| A log of the story, and the names of events | `EnableStoryManagerLogging` |
| The menu that lists saves | `DisplayPlayerIDs`, `SetDisplayPlayerID` |
| Power of settlements in the running game | `DumpPowerGrids`, `WorkshopBudget` |
| The flag of a form that says that the player knows it | `SetFormKnown` |
| The renderer, V.A.T.S. and models | `ToggleCellNode`, `SetTargetRefraction`, `ToggleRefractionDebug`, `SetGlobalRadialBlur`, `RefreshGlobalTexture`, `RenderTestCell`, `RunCellTest`, `VatsTarget`, `ProcessValidDismemberments`, and `SetTargetRefractionFire`, which in fact joins meshes and writes them into a file |
| The mixer in the running game | `ForceKillSound` |
| A program that can begin anew | `ForceReset` |
| Saving the world of Havok | `SaveWorld` |

**20 rows of slice 46 belong to commands of other groups**, so they are done by the files of other tasks: `ToggleGodMode`, `ToggleImmortalMode`, `SetRace`, `SetNPCWeight`, `SetAngryWithPlayer`, `SetOutfit` and `DismemberActor` in `people.rs`; `SetWetnessLevel`, `SetRainLevel`, `CenterOnCell`, `SaveGame`, `AttachMod`, `RemoveMod`, `LinkLocations`, `SetLinkedRef`, `ResetContainer`, `SpawnDupe`, `StoreInWorkshop` and `StartWorkshop` in `world.rs`. `ShowLightBounds` of slice 45 is in `display.rs`. Nobody's brief names them.

## Proof

| Test | What it compares |
|---|---|
| `lines_call_the_same_functions` | 6,000 random lines that call functions of made-up scripts, with the game's own commands and its own machine: what is printed, whether the command fails, and all variables of all scripts afterwards |
| `lines_change_the_same_properties` | 3,000 random lines that set properties, in the same way |
| `lines_put_the_same_scripts_on_things` | 60 scripts put on things, with and without a function |
| `scripts_are_shown_in_the_same_way` | 20 filters for none to four scripts, with groups, parents, lists, constants, things and long texts |
| `the_log_says_the_same_about_what_runs` | What `DumpPapyrusStacks` writes into the log |
| `lines_about_measuring_say_the_same` | The seven commands that measure scripts |
| `lines_show_the_same_quests` | 3,000 random steps of 294 quests of the owner's plugins, and after each one of six commands: the same lines |
| `lines_tell_the_same_about_talk` | The event that `SendDialogueEvent` tells |
| `lines_find_the_same` | `Help` with nine words, six filters and seven types, `FindForm`, and `ShowGlobalVars`, with the game's table of commands and forms that the game has read |
| `lines_change_the_same_controls_and_settings` | 500 times eleven commands |
| `forms_of_all_types_are_found` | A form of every type that the game has and the port has a table of |
| `lines_read_and_write_the_files_of_settings` | What `RefreshINI` and `SaveIniFiles` ask for and say, against the C++ |
| `lines_show_lists_and_links` | `DumpFormList`, `ShowLinkedLocations` and `SetConsoleScopeQuest` against lines worked out from the C++, and not against the game |

`F4_` variables are not needed: all of it takes about 15 seconds in debug.

**Planted errors:** 24, one at a time. 22 were found at once. Two were missed: a property set on all scripts and not only on the first, and groups of properties in the wrong order. Two scripts of the same class on one thing, and a class whose parent has no groups, were added. Now all 24 are found.

### What the comparison found in the port

- `ShowQuests` has the name for the editor, and not the title.
- `SetPapyrusVar` does not set properties that a script has from its parent.
- `SetSSRVerticalBlurPower` prints six digits, the other three four.

### Found in the original, and kept

- `ShowQuestLog` shows all entries of each quest but the newest one. It looks as if it was meant to show only the newest.
- If an argument of a called function is wrong, only the last one decides whether the function runs. It then gets nothing in the place of the wrong one, although the console says that it failed.

## Review

Checked over the whole diff: `own-`, `err-`, `num-`, `name-`, `pat-`, `type-`, `trait-`, `api-`, `conv-`, `doc-`, `mem-`, `perf-`, `coll-`, `closure-`, `macro-`, `test-`, `unsafe-`, `lint-`, then `anti-`.

| Rule | Repaired |
|---|---|
| `type-no-stringly` | The number of digits of a setting came from comparing its title |
| `coll-set-membership` | `ShowQuestLog` looked through a list for the quests that it had seen |
| `own-slice-over-vec` | Three parameters were `Option<&String>` |
| `unsafe-sound-abstractions` | A test kept a pointer to the game while the machine had borrowed it |

| Rule | Left aside, because |
|---|---|
| `trait-dyn-vs-generic` | `Lent` is one type in `Running`, and must not get parameters for who lends something |
| `err-custom-type` | Why a word is no value is only ever printed, so it is a text |
| `macro-prefer-functions` | `all_forms!` goes through tables of 120 types, which no function can |
| `num-cast-try-from` | `whole_number` cuts 64 bits to 32, as the original does |

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| `Help`, `FindForm` and other commands that show names | Know the names for the editor only of some types of forms | Know all that plugins have | Whoever searches: more is found | `lines_find_the_same` in `crates/f4-oracle/tests/commands/state_commands.rs`, for the types of which the game keeps them |
| The order of what `FindForm` and `ShowLinkedLocations` list | That of a table of hashes | By type and name, and by number | Nobody | The same |
| `Help` with a word | Says that the strings of a viewer are not there | Does not mention them | Nobody | The same |
| Commands that read their arguments and do nothing, such as `SetDebugQuest` | Say nothing | Say that they do nothing in the released game | Whoever types them | `no_command_says_nothing` in `crates/f4-oracle/tests/commands/running.rs` |
| `UpdateGodraySettings` | Changes settings of NVIDIA's library | Says that there are none | Whoever types it | The same |
| `ShowQuestVars` | Lists the timers of each script | Does not list them yet | Whoever writes scripts | None |
| `ShowQuestVars` about a quest that was stopped while its references were loaded | `Waiting For Promotion` | `Stopped` | Nobody | None |
| `ShowQuestTargets` | Also names the door on the way | Does not yet | Whoever types it | None |
| `selected` as an argument of a called function | What was selected in the console | What the line is about, which is the same unless the line names something else | Nobody | None |

## Not tested

- A variable of the console as an argument of a called function (`ref r; ... cf "f" r`): the original knows them, and `Call` does not have them.
- A flag `HasBeenDisplayed` of entries in the journal. All entries that the port writes down count as displayed.
- The names of things in lines are left out of the comparison of quests, as the released game does not know them. So is the case of names, as the game keeps the one that it has seen first.
- What a C library of Windows says about a half in the last digit is from `f4_script`'s text of numbers, and tested without the game.
- None of it was typed into the running game.

## For others

- `scripts/words.rs` has its own text of values, as the console cuts off at 255 letters and shows things without their class. `text_of_number`, `whole_number` and `number` are a second version of private functions in `f4_script::machine::text`. If those were public, this one could go.
- `About` in `f4_script` could say what a class extends and which variable a property has. Now `Together::parent` reads the file of the script again for the first, and `printing.rs` counts on the name `::Name_var` that the compiler gives for the second.
- `TESQuest::OutputAliases`, its helper and `TESQuest::GetQuestLog` were ported and compared here (`print_aliases`, `entries_of`), but their rows belong to slices of others: `0x1405dca50`, `0x1405e3cd0`, `0x1405d7420`.
- `ShowVars` in `display.rs` can use `printing::variables_on`, with a heading for each thing.

## Slices that should follow

1. Small, and worth most: in `f4_game::typing`, lend the commands and the scope quest, and let `Files` read and save the settings. Then quests and scripts, once the game has them. `help` needs only the first of it.
2. Small: a way for commands to select something, and the five commands that do.
3. Small: open `fill_aliases`, `begin` and stages in `f4_gameplay::quests`, and the three commands that need them.
4. The switches for minds, when people think in the running game.

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::commands::scripts::calls::on_reference crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x140528520
ported	f4_gameplay::commands::scripts::calls::on_quest crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x1405288f0
ported	f4_gameplay::commands::scripts::calls::global crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x140528cd0
ported	f4_gameplay::commands::scripts::calls::run crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x140533d20
ported	f4_gameplay::commands::scripts::calls::find_on crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x140533770
ported	f4_gameplay::commands::scripts::calls::method crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x140533290
ported	f4_gameplay::commands::scripts::words::value crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x1405419a0
ported	f4_gameplay::commands::scripts::words::thing crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x1405411a0 0x140541330 0x140541520 0x1405416b0
ported	f4_gameplay::commands::scripts::words::Scope::form crates/f4-oracle/tests/commands/script_commands.rs::lines_call_the_same_functions	0x140533420
ported	f4_gameplay::commands::scripts::calls::attach crates/f4-oracle/tests/commands/script_commands.rs::lines_put_the_same_scripts_on_things	0x140528220
ported	f4_gameplay::commands::scripts::set_property crates/f4-oracle/tests/commands/script_commands.rs::lines_change_the_same_properties	0x140521eb0 0x1405220c0 0x14054bd20
ported	f4_gameplay::commands::scripts::Together::describe_stacks crates/f4-oracle/tests/commands/script_commands.rs::the_log_says_the_same_about_what_runs	0x140529270
ported	f4_gameplay::commands::scripts::carry_out crates/f4-oracle/tests/commands/script_commands.rs::lines_about_measuring_say_the_same	0x14052e170 0x14052e260 0x14052e350 0x14052e460 0x14052e570 0x14052e710 0x14052e8b0
ported	f4_gameplay::commands::scripts::printing::variables_on crates/f4-oracle/tests/commands/script_commands.rs::scripts_are_shown_in_the_same_way	0x1405449d0 0x140544c40 0x140545120
ported	f4_gameplay::commands::scripts::printing::object_lines crates/f4-oracle/tests/commands/script_commands.rs::scripts_are_shown_in_the_same_way	0x140541f20 0x1405426e0 0x140542e80
ported	f4_gameplay::commands::scripts::printing::property_lines crates/f4-oracle/tests/commands/script_commands.rs::scripts_are_shown_in_the_same_way	0x140544480
ported	f4_gameplay::commands::scripts::printing::variable_line crates/f4-oracle/tests/commands/script_commands.rs::scripts_are_shown_in_the_same_way	0x140532e60
ported	f4_gameplay::commands::scripts::printing::variables_of crates/f4-oracle/tests/commands/script_commands.rs::scripts_are_shown_in_the_same_way	0x1405408c0 0x140532bc0
ported	f4_gameplay::commands::scripts::printing::anywhere crates/f4-oracle/tests/commands/script_commands.rs::scripts_are_shown_in_the_same_way	0x140532d60
ported	f4_gameplay::commands::state::search::help crates/f4-oracle/tests/commands/state_commands.rs::lines_find_the_same	0x14051bb40 0x14053f800
ported	f4_gameplay::commands::state::search::list_forms crates/f4-oracle/tests/commands/state_commands.rs::lines_find_the_same	0x14054bbd0
ported	f4_gameplay::commands::state::search::find_form crates/f4-oracle/tests/commands/state_commands.rs::lines_find_the_same	0x1405211f0
ported	f4_gameplay::commands::state::search::show_globals crates/f4-oracle/tests/commands/state_commands.rs::lines_find_the_same	0x140521ad0 0x140534610
ported	f4_gameplay::commands::state::search::show_form_list crates/f4-oracle/tests/commands/state_commands.rs::lines_show_lists_and_links	0x14052a130 0x14053f8e0
ported	f4_gameplay::commands::state::show_linked_locations crates/f4-oracle/tests/commands/state_commands.rs::lines_show_lists_and_links	0x14052aba0
ported	f4_gameplay::commands::state::set_scope_quest crates/f4-oracle/tests/commands/state_commands.rs::lines_show_lists_and_links	0x140527ac0
ported	f4_gameplay::commands::state::set_reflections crates/f4-oracle/tests/commands/state_commands.rs::lines_change_the_same_controls_and_settings	0x14051b230 0x14051b410 0x14051b4b0 0x14051b550
ported	f4_gameplay::commands::state::say_output_file crates/f4-oracle/tests/commands/state_commands.rs::lines_change_the_same_controls_and_settings	0x14052d5c0
ported	f4_gameplay::commands::state::carry_out crates/f4-oracle/tests/commands/state_commands.rs::lines_change_the_same_controls_and_settings	0x140517cd0 0x140520060 0x14051ff60
ported	f4_gameplay::commands::state::carry_out crates/f4-oracle/tests/commands/running.rs::no_command_says_nothing	0x140529960 0x140528130 0x1405281a0 0x14052af90 0x140525e10 0x140525fe0
ported	f4_gameplay::commands::state::controls::force crates/f4-oracle/tests/commands/state_commands.rs::lines_change_the_same_controls_and_settings	0x140524d70
ported	f4_gameplay::commands::state::controls::end_force crates/f4-oracle/tests/commands/state_commands.rs::lines_change_the_same_controls_and_settings	0x140524f10
ported	f4_gameplay::commands::state::controls::reset_layer crates/f4-oracle/tests/commands/state_commands.rs::lines_change_the_same_controls_and_settings	0x14052a520
ported	f4_gameplay::commands::state::quests::show_all crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x140521dd0 0x1405346c0
ported	f4_gameplay::commands::state::quests::show_state crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x140521b50
ported	f4_gameplay::commands::state::quests::show_aliases crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x1405222e0
ported	f4_gameplay::commands::state::quests::clear_aliases crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x140522420
ported	f4_gameplay::commands::state::quests::show_log crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x140525010
ported	f4_gameplay::commands::state::quests::show_full_log crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x140525180
ported	f4_gameplay::commands::state::quests::tell_of_dialogue crates/f4-oracle/tests/commands/quest_commands.rs::lines_tell_the_same_about_talk	0x14052ccf0
ported	f4_gameplay::commands::state::quests::show_targets crates/f4-oracle/tests/commands/quest_commands.rs::lines_show_the_same_quests	0x1405252f0 0x14054c1a0
dropped	its settings are for a library by NVIDIA that draws god rays, which the port runs without; the command says so	0x14052fac0
dropped	its whole code says that it failed, and f4_script's Group::Gone does the same	0x140532570 0x140529080 0x140529230 0x1405278d0
generated		0x1405543c0 0x1405543d0 0x1405543e0 0x1405543f0 0x140554400 0x140554410 0x140554420 0x140554430 0x140554440 0x140554450 0x140554460 0x140554470 0x140554480 0x140554490 0x1405544a0 0x1405544b0 0x1405544c0 0x1405544d0 0x1405544e0 0x1405544f0
generated		0x140545e30
generated		0x14054af30
```
