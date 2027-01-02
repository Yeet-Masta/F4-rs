# 2-console: the console without its window (S2)

No new dependency. Begun at `claude/2-train5`, and `main` is merged in. Outside of the brief's paths, nothing changed.

## What is there now

`f4_script::console`, which knows nothing of the running game:

| File | What it does |
|---|---|
| `table.rs`, `program.rs` | Finds the 818 commands of scripts, the 521 of the console and the 36 blocks in the bytes of `Fallout4.exe`: names, short names, help, parameters |
| `kind.rs` | The 88 kinds of parameters, and which forms or words each takes |
| `group.rs` | Which of six groups a command belongs to |
| `word.rs`, `compile.rs`, `arguments.rs` | Take lines apart, and make of them what scripts of older games stored |
| `expression.rs`, `run.rs` | Work out expressions, and run what was compiled |
| `macros.rs`, `own.rs`, `console.rs` | Macros, `ForEachRef[...]`, batch files, what is selected |
| `forms.rs`, `world.rs` | The two traits below |

**How the game uses it:** `Commands::find(&bytes of the executable)`, `Console::new(commands)`, and `console.enter(line, &mut world)` for each line that the movie of the console sends. `enter` gives back a `Wish` if files with macros have to be read or written, and nothing otherwise. A click on something sets `console.session.selected`.

**What comes in through traits, as it is not there yet:**

| Trait | What it has to know |
|---|---|
| `Forms` | Forms by name and number, the player, whether a cell is inside, whether a reference is a marker on the map or has things in it, the text of a message, the statistics, the numbers of types of objects |
| `World` | Globals, the references around the player, batch files, printing, and one method for each group of commands |

| Method of `World` | Commands | Who can write it |
|---|---:|---|
| `answer` | 470, most of them also conditions | `2-conditions-people` and `2-conditions-world`: a command hands its arguments to the condition with the same number. `IsFurnitureEntryType` and `IsFurnitureExitType` want the side 16 bits higher |
| `change_people` | 166 | slice 43 of `notes/2-map-forms.md` |
| `change_world` | 154 | slice 44. `SetGameSetting` and `SetINISetting` are `f4_platform::settings::current` |
| `change_scripts` | 21 | slice 45 |
| `change_state` | 88, without the three that the console does itself | slice 46 |
| `change_display` | 171, without `Show`, and every command that is in no other group | slice 47 |

`Show`, `PickRefByID`, `GetSelectedRef` and `RunConsoleBatch` are done by the console itself. Of the others, 203 do nothing in the released game, and 62 have no code any more or only fail.

**Not ours:** the lines that were typed before. The movie `Console.swf` keeps them, and goes through them with the arrow keys (`PreviousCommand`, `NextCommand`). The game only calls it. So there is no history here.

## Proof

`crates/f4-oracle/tests/console.rs`, nine tests, all ignored, as they need the executable, and one of them the plugins. The game's own compiler, interpreter and console run in the test process. Only the commands themselves are stand-ins there, which read their arguments with the game's own function and note them.

| Test | What it compares |
|---|---|
| `lines_become_the_same` | 20,000 made-up texts, many of them broken. Compiled: the same bytes, references, variables and messages, as a console and as a script. Run with something selected and with nothing: the same commands about the same references with the same arguments, the same globals and messages |
| `every_command_takes_what_fits` | The same for each command, four times, with arguments that fit |
| `every_kind_of_parameter_takes_the_same_forms` | 50 kinds of parameters with each of 153 forms, of every type that the game can make |
| `limits_are_the_same` | The longest line, the deepest nesting, the most operators, numbers in a message and bytes of a script, each around its limit, and the highest and lowest numbers |
| `lines_are_about_the_same` | Which reference a line is about, as variables come and go |
| `questions_reach_the_function_for_conditions` | The game's own code of each command that answers: it asks the condition what our arguments say. 396 do so, and 16 do something else, see below |
| `macros_and_loops_do_the_same` | 4,000 times up to ten lines that make macros and use them, and loops around the player |
| `batch_files_do_the_same` | 2,000 batch files |
| `no_plugin_has_scripts_of_the_old_kind` | No record of the owner's plugins has a compiled script, its text or its head. So nothing but the console uses this language |

All of them take 15 seconds in debug.

`F4_CONSOLE_TEXTS=20000-500000` compares other texts. With the finished code, 1.6 million of them were the same.

Thirteen tests in `crates/f4-script` need nothing.

**Planted errors:** 30, one at a time. 20 were found at once, and one had been planted in the wrong way. Nine were missed: three because the made-up texts never had such a form, number or variable, four at limits, one about the reference of a line, and one about a variable that goes back to nothing. Words and the three tests `every_kind_of_parameter_takes_the_same_forms`, `limits_are_the_same` and `lines_are_about_the_same` were added for them. Now all 30 are found.

### What the comparison found in the port

- A line about something that is no reference, such as a quest, was about what the line before was about.
- A single `>` counted as a wrong sign, as it also begins `>=`.
- A script whose expression has no value never runs again. That shows in loops: the first reference without an answer ends them all.
- Several spaces become one, also if a line has no macro, and even in quotes.
- `set a to-.5` works, although the console complains about it.
- A command that does nothing takes any arguments, also wrong ones, and the next line runs.

## Decisions

- **The code of older games stays, as bytes.** It is a format that plugins could have, every strange case comes out as in the original, and a test can compare it byte by byte.
- **Only parts of scripts are compiled**, as the console does. What only whole scripts have to keep to, such as a name at their start, is left out: nothing in the game compiles one.
- **The groups of commands are ours**, after the slices of `notes/2-map-forms.md`. The names in `group.rs` are all that is copied from the table.
- **All names of forms count that `Forms::named` finds.** The released game only keeps the names of a few types.
- **Messages are those of the original**, word by word.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| `GetConcussed`, `IsInScene`, `IsCloserToAThanB`, `GetMovementSpeed`, `GetPathingTargetSpeed`, `GetPathingCurrentSpeed`, `GetStolenItemValue` and `GetStolenItemValueNoCrime` in the console | Always fail, as they ask only if their arguments are wrong, or want arguments that they do not have | Answer | Whoever types them. Conditions always worked | `questions_reach_the_function_for_conditions` in `crates/f4-oracle/tests/console.rs`, which names them |
| `IsWeaponSkillType`, `IsCurrentSpell`, `IsWarningAbout`, `HasValidRumorTopic`, `IsSeatOccupied` and `GetWithinDistance` in the console | Lose what was typed: half of the place of the form, all of it, or what is behind the point | Ask with it | The same | The same |
| What the console says about an answer | Has its own format for each command, such as `>> 1` or `>> 1.00` | Always two decimals | Whoever reads it | None |
| Words with `%` in messages, and lines with `%` that were typed | Are taken for formats, so that something else is printed, or the game crashes | Are printed. In a few messages, `%` still is `0` | Whoever types macros | None, as the original prints what is left in memory |
| Words of more than about 200 letters, if there is a message about them | Writes behind the end of its memory | Prints them | Nobody | None |
| Lines that become more than 512 bytes, and expressions with more than 32 values that wait or arguments of more than about 50 bytes | Writes behind the end of its memory | Are an error, or work | Nobody | None |
| A variable of a script at the place in memory where one with the same number was before | Can have the value of the old one | Is zero | Whoever uses variables in the console | None: the test makes the game forget |
| The lowest whole number, divided by -1 in an expression | Crashes | Is the lowest number | Nobody | None |
| `EssentialDeathReload` | Reads the message as if it were a text, and then does nothing | Gets the message, its numbers and its buttons | Nobody | None |
| The value of a command that has none, such as `show`, in an expression | Is whatever the expression was working on | Is 0 | Nobody | None |
| A letter right behind a closing quote in an expression | Is taken for the start of a number of a variable | The same, but never reads behind the end | Nobody | None |
| Macros that grow because they have each other in their texts | End the game if there are more than 1,023 letters | Are cut off there | Nobody | None |
| Batch files that run themselves | Never end | End after 1,000 files | Whoever writes one | None |
| Commands with arguments that no command can read | Say `Param type '55' (referenced object) unimplemented in Script::ParseParameters.` | Say nothing | Nobody | None |

**Bugs that are kept**, as all of this is what somebody typed or wrote for the original: a declared reference within an `if` that is not true makes it leave out one line too many (`lines_until_next_part`); commands for sounds want the markers of older games, and so never work with the sounds that one can type; a sum of `&&` and `||` binds `||` stronger.

## Ledger

502 rows through `cargo xtask mark -`: 471 `ported`, 25 `generated`, 6 `dropped`.

- 409 of the ported ones are commands that answer. One function took them over, and for each of them `questions_reach_the_function_for_conditions` has seen the game's own code ask the condition. Commands for which it has not stay open, such as those that want an alias, which nobody can type.
- `RunConsoleBatch` is `untested:` against the game.
- Dropped are `VerifyBlocks`, as only whole scripts need it and nothing compiles one; `NeedsUpdate` and the two comparisons that it uses, as a script is compiled only once; and two functions that only empty caches.

## Not done, and not tested

- **Most of what commands do.** That is in slices 42 to 47 of the map. `change_state` also has `Help`, whose list of commands is in `Commands`.
- **Hotkeys** (`hotkey ctrl-f5 tgm`, and `[Hotkeys]` in the same file). They need the names of keys from `f4_platform::input::tables`. `bUseConsoleHotkeys` is off, and then the files are not read at all. `ProcessCommand` and the reader and writer of the file stay open in the ledger for them.
- **Picking with the mouse**, and the window of the console (`Console::ProcessMessage`, `CalculateConsolePickRefs`, `DisplayRef`).
- **`prid` on something that is part of a combined mesh** says so in the original.
- **The paths of batch files** are tested without the game: `x`, `x.txt`, and then `BatchFiles\x.txt`.
- **Scripts that hang on things** (`OnActivate` and the other blocks, what they remember in saves, `ScriptEffect`): no plugin has any, but the code of the original is still reachable from old effects. Their rows stay open.
- Nobody has used it in the running game, as no crate has a world for it yet.

## Slices that should follow

1. **`console-world`**: `World` for the running game, with `answer` through the two tasks for conditions. Small, and then the console works in `f4`.
2. Slices 43 to 47 of `notes/2-map-forms.md`, one method of `World` each.
3. **`console-menu`**: the movie, its history, picking and hotkeys. After `2-ui-stack`.
