# 2-commands: commands that answer, and the console in the running game (S3a)

No new dependency, and no `Cargo.toml` changed. Begun at `claude/2-train10`.

## What is there now

`f4_gameplay::commands::Running` is the running game as the console sees it. It implements the two traits of `f4_script::console` and all 37 traits that conditions ask through, with what `Engine` has today.

| File in `crates/f4-gameplay/src/commands/` | What is in it |
|---|---|
| `answers.rs` | The 470 commands that answer. 436 hand what was typed to the condition with their number. 34 have a line of their own, and ask the world through the trait `Knowledge` |
| `running.rs` | `Running`, and the trait `Files` for settings and batch files |
| `running/people.rs`, `running/world.rs`, `running/knowledge.rs` | What the game knows, for conditions and for commands |
| `object_types.rs` | The names that one types for types of objects |
| `people.rs`, `world.rs`, `scripts.rs`, `state.rs`, `display.rs` | One function each for the other five groups, which says of every command that it is not there yet |

**In the program:** a line `type player.getpos x` in the list of keys of `f4 walk ... by <list> <folder>` types that into the console and writes what it prints. `f4_game::Game::type_line` does it. If `Fallout4.exe` is not beside the `Data` folder, the program says so and has no console.

**What nobody knows yet is said.** Most parts of the game that conditions ask about do not exist, so most methods of those traits are in a list behind `unknown!`. If a question needs one of them, the command prints `GetDead is not there yet.` and fails, rather than to answer 0. Of the 470, 173 answer about the player without arguments today.

- Whoever builds a part takes its lines out of the lists and writes the methods. The compiler shows what is missing.
- **Conditions of packages, dialogue and quests can use `Running` too**, as it implements `f4_ai::conditions::Surroundings`. They do not see whether an answer was unknown: that is only known to `World::answer`. So a condition that asks the unknown gets 0 there.

### How a new command is added and tested

1. In the file of its group, add a line with its name to `carry_out`, as the documentation of `commands.rs` shows. `call.arguments` has what was typed, by parameter; `call.about` the reference. Give back `Some(0.0)` for done and `None` for failed. Print with `game.lines.push(...)` or `print`.
2. What it needs and `Running` has not comes in as a field of `Running`, or through a trait of the group's own.
3. Test it in `crates/f4-oracle/tests/commands/`, in a file for the group with its line in `main.rs`. `asking.rs` there runs the game's own code of a command: `replace_reader` once, then `Asked::carry_out` with arguments of `Typed`, made by hand or by `Asked::arguments`. `running::Stage` is a game that has only the player.
4. Functions that a test replaces stay replaced for the whole process. So two made-up worlds that differ need two test programs, as `commands_about_people` and `commands_about_world` are.

`no_command_says_nothing` goes through all commands that do something: each has to give a value or print a line.

## What others have to give

| What | Who will know |
|---|---|
| The player as a reference | Whoever puts them into the world: until then, `player.` is not found in `f4 walk` |
| `Knowledge`: who uses something, forced running and sneaking, packages, bribes, crimes, sleep, what is dragged | the slices of the AI, `2-ai-crime`, `2-calendar` |
| `Knowledge::objective` | `f4_gameplay::quests::Journal` has it, but `Engine` has no quests yet |
| `Knowledge::take_pressed_button` | the commands that show boxes, slice 47. It is always none now, as nothing shows one |
| Settings that no plugin changes | nobody has a list of them with their values; `GetGameSetting` is not there yet for them |
| The real calendar in `f4_game` | `2-weather` joined by `2-wire`. Until then `Game::type_line` takes the hour and the speed of time over from the stand-in and back, and a day that one sets is lost |
| `Globals` in `Engine` | they are in `f4_game::Typing` now, as nothing else changes one |
| Files with macros | `Fallout4ConsoleDefault.ini` and `Fallout4Console.ini`: `type_line` says that they are not kept yet |
| Where somebody was at first | `GetStartingPos` needs a method at `f4_world::cells::PlacedThing` |

## Changes in crates of others

- `f4_script::console::World::answer` gives back an `Answer`, which can have words of its own. The bits of a number of a form would have been printed as `0.00`.
- `f4_forms::Forms::name_of` and `GameSettings::bits` are new.
- `f4_gameplay::factions::liking` is open to the crate.
- `f4_game`: the field `typing`, and the file `typing.rs`. `f4`: the step `type`.

## Proof

| Test | What it compares |
|---|---|
| `commands_about_people_answer_the_same` | 262 commands: those with a question about people, and those that ask something else, but for the two about settings. The game's own code of the command and ours, 700 made-up worlds, three times each, bit for bit |
| `commands_about_the_world_answer_the_same` | The other 206 with a condition, in the same way |
| `settings_have_the_same_numbers` | `GetGameSetting` for two whole and two other numbers |
| `lines_ask_the_running_game` | Lines typed into `f4_game::Game` with `Fallout4.esm`: where the things of a room are, how they are turned and what they are, as the bytes of their records say |
| `lines_say_what_is_special_about_something` | Links, owners, locks, markers and sizes of a made-up chest |
| `lines_change_the_time_and_globals`, `no_command_says_nothing` | What is printed; every command says something |

`GetINISetting` was compared by `2-settings` already. That makes 470. All of it takes 14 seconds in debug.

**How the game's commands get their arguments:** the function that reads them is replaced by one that writes them, as the made-up forms have no line that could be compiled. That lines become these arguments was compared by `2-console`.

**13 commands are compared with their condition instead**, as the command itself is broken in the game: it fails always, or loses what was typed. They are in `BROKEN` in `asking.rs`.

### What the comparison found in the port

- `GetCrime` without a kind asked about theft, and not about any crime.
- `GetTalkedToPCParam` is only about whom one names, whoever is selected.
- `IsCellOwner` without an owner is about the player.
- `GetActivationHeight` is the only one that fails for what is no actor.
- `GetWithinDistance` hands over a whole number. With the bits of what was typed, as conditions of plugins have them, it would be true at any distance. The row of `2-console` for it is wrong about that.

### Planted errors

39 different ones, one at a time, in `answers.rs`, `running.rs`, its three files and `typing.rs`. 37 were found at once. One could not be seen: the number that `GetLeveledEncounterValue` has if none is typed, as the command always has one. One was missed: two rooms counted as one if they were different, as nobody asked for a distance. Now `lines_ask_the_running_game` asks for the distance between the things of the room, by their records, and finds it.

## Decisions

- **One method says `not there yet`, for all groups**, and fails. So lines behind it do not run.
- **A reference that is not in the world now is none.** The original finds those that are always loaded; here these are in the world too.
- **`GetGameSetting` says `NOT FOUND` never**, as we cannot tell a wrong name from a setting that no plugin changes.
- **All 104 names for types of objects are there**, as the game accepts them, although only 36 can be in the world.
- **A base with templates, or a list of people, is unknown** for race, sex and class, rather than wrong.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| `GetVATSValue` in the console, for what wants a form | Takes the number for a place in memory, and crashes | Takes it for the number of the form | Nobody | None, as the original crashes |
| `GetObjectiveCompleted`, `GetObjectiveFailed` and `GetObjectiveDisplayed` with `0` for the quest | Read what is left in memory | Are 0 | Nobody | None, for the same reason |
| `GetIsFormType` and `GetSelf` about something without a base | Crash | Are 0, and the thing itself | Nobody | None, for the same reason |
| A question to which nobody knows the answer yet | Has the answer | Says that it is not there yet, and fails | Whoever types it | `lines_change_the_time_and_globals` in `crates/f4-oracle/tests/commands/running.rs` |

In the row of `2-console` about commands that lose what was typed, `GetWithinDistance` has to go: it still leaves out what is behind the point.

## Not tested

- `f4 walk ... by` itself, as it needs models and a graphics card. `Game::type_line` is tested with the real plugin.
- Commands that name an alias, a part of an event or an input of a package: a line has no quest and no package, so they always answer the same, in both. Nobody can type an alias either.
- That the two sides of furniture are 16 bits higher: the made-up furniture has no such sides, so only a missing shift would be found. `2-console` has seen the number itself.
- What `Running` says about locations, encounter zones and worldspaces: each is one call of a function that has a test of its own.
- Batch files on Linux need the same case as what was typed.
- The words of answers are ours, and only some are like those of the original.

## Slices that should follow

1. `2-commands-people`, `-world`, `-state`, `-show` and `2-empty-commands`, which can begin now.
2. Small: the player as a reference in `f4_game`, as `player.` is in nearly every line that one types.
3. Small: `Globals`, the real calendar and the quests into `Engine`.

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::commands::answers::about_actors crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x1404ff9b0 0x1404ffb70 0x1404ff550 0x1404ff640 0x140502f30 0x14050d230
ported	f4_gameplay::commands::answers::about_references crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x140507b10 0x1404f0910 0x1404ff390 0x1404ff430 0x1404ff4d0 0x1404ff730 0x140502c00 0x1404ff8c0 0x1404f69e0 0x1405112d0 0x140501a70 0x140501bb0
ported	f4_gameplay::commands::answers::about_the_game crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x1404fd660 0x1404f9d50 0x1404fec80 0x140506750 0x140506820 0x1405068f0 0x1405075d0 0x14050fe60
ported	f4_gameplay::commands::answers::about_the_game crates/f4-oracle/tests/commands/settings.rs::settings_have_the_same_numbers	0x1404f16b0
ported	f4_gameplay::commands::answers::answer crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x1404ef510
ported	f4_gameplay::commands::answers::arithmetic crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x14050f9e0 0x14050fac0 0x14050fba0
ported	f4_gameplay::commands::answers::ask_condition crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x1404f7a90 0x1404f7ae0 0x1404f7b30 0x1405115c0 0x140507290 0x140507ff0 0x14050b0f0 0x1405114a0 0x140511530
ported	f4_gameplay::commands::answers::ask_condition crates/f4-oracle/tests/commands/world_answers.rs::commands_about_the_world_answer_the_same	0x14050f3b0 0x140510950 0x140510700 0x14050aa00 0x140510790 0x140510820 0x140511420 0x14050afa0 0x14050b1a0 0x140510a90 0x140510b30 0x140510e50 0x140510fb0 0x14050ade0
ported	f4_gameplay::commands::answers::controls crates/f4-oracle/tests/commands/people_answers.rs::commands_about_people_answer_the_same	0x1404fc920
```
