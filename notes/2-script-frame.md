# 2-script-frame: when scripts run in a frame, and what they write into logs

No new dependency. These are slices 7 and 8 of `notes/2-map-script.md`. The branch begins at `claude/2-train5`.

Files outside of the brief that changed, each by a few lines: `crates/f4-script/src/native.rs` (three functions of `Call`), `machine.rs` (a line), `machine/calls.rs` (two places), and a new `machine/trace.rs`. What `Debug.Trace` writes has to stand in the log between what the machine writes, so it has to go through the machine.

The test is a folder, `crates/f4-oracle/tests/script_frame/`. There is no profile `scripts`: the tests here need only `exe`.

## What the original does in a frame

Read from the table of jobs in the executable, from `Main::OnIdle` and from `GameVM`. Two things differ from what `notes/2-map-rest.md` and `notes/2-stacks.md` say: **while the game runs, no setting limits scripts themselves**, and **they get two turns**.

| Stage of ours | While time goes on | While a menu stops it |
|---|---|---|
| `Begin` | The clocks of scripts go on | The same, but for the one without menus |
| `Minds` | Timers, who sees whom, distances; then the update of the machine, in 90 % of `fUpdateBudgetMS` | The same |
| `Scripts` | Each stack that can go on does 100 steps, once | Stacks run until all wait, or until `fExtraTaskletBudgetMS` is over |
| `Streaming` | What was put off: first spells that scripts cast (5 % of `fUpdateBudgetMS`), then all else (half a millisecond) | After the picture: all else but the spells, in 5 % of `fUpdateBudgetMS` |
| `Surroundings` | Each stack does 100 steps once more | Nothing |

After the player has travelled behind a loading screen, all of it is done again and again for `fPostLoadUpdateTimeMS`, which is half a second. The game keeps the first two settings between 0.1 and 10, and the third between 0.1 and 10,000.

## What is there

- `f4_gameplay::scripts::frame::Scripts<E>` has the machine, the functions for scripts and the clocks. Its module has the table above with the function for each place.
- `frame::Host` is what it needs of the game.
- `frame::file_of` says where the script of a class is among the files.
- `later::Later<D>` has what is put off, in two places (`Line`). `D` is the kind of thing that is put off.
- `debug` has all 29 functions of `Debug`, `debug::logs::Logs` writes the files, and `debug::Travel` is the script that waits until the player has arrived.
- `Call::say` and `Call::say_with_caller` write into the log without an error. `Call::done` is for a function that takes time but has nothing to wait for.

## What 2-wire has to do

1. **`Engine` gets fields** for `Later`, `Logs` and `Travel`, and implements `Surroundings`, `Host` and `DebugHost`. `Scripts<Engine>` is beside the engine and not in it.
2. **Call in each stage** what the table in `frame.rs` says. `now` is any clock that never goes back.
3. `tick` gets the seconds of the frame with slow motion in them, whether a menu stops the game, and the days that have passed. The console can stop time without a menu: then `is_in_menu` is false, and the rest is as in a menu.
4. `Logs::now` gets the local time once in a frame, and `Logs::flush` is called once. The folder is `My Games/Fallout4`.
5. `introduce` once when the program starts. `catch_up` when the player has arrived behind a loading screen. `freeze` and `thaw` around saving and loading. `begin_anew` before another game begins or is loaded.
6. `Travel::arrive` whenever the player comes into another cell. What it gives goes into the requests.
7. **Functions that put something off** call `Later::put_off` and return the `Waiting`, or nothing if it is full.

## Who else

- **`Host::Deed`** should be `f4_save::scripts::Deed`, which `2-script-saves` has with its 30 kinds and numbers. It was not merged when this began, and its branch conflicts with this one in six files of `f4-script`. `Later::parts` and `restore` have the two halves of each queue in the order of saves. `Logs::users` and `open_user` are for the names of logs in a save.
- What each of the 30 deeds does belongs to the slices 13, 14, 17, 21 and 22 of the map. `Host::carry_out` is where they meet. Only `Spell.Cast`, `Spell.RemoteCast` and `Scroll.Cast` use `Line::Casts`.
- **`2-script-timers`**: `Host::add_what_is_due` is called with the clocks, in the place and order of the original. `DebugHost::registrations` wants a line for each thing that a script asked to be told.
- `2-script-saves` marks the rows about freezing as dropped. They are left to it here. Here `freeze` only stops the clocks and everything that runs; what freezing does to the order of stacks is in `Machine::save`.

## Proof

Oracle C1, profile `exe`. The game's own `GameVM::UpdateTime`, `Update`, `UpdateTasklets`, `DispatchRenderSafeCalls`, `DispatchPostRenderCalls`, `ForceFullUpdate`, `TasksToJobs` and its queues run around the game's own machine.

| Test | What it compares |
|---|---|
| `any_frames_do_the_same` | 300 made-up games of 50 frames, in which scripts begin, wait, and have things put off for them. Of the frames, 10,632 run, 2,916 are in a menu, and in 1,452 everything stands still. About 190,000 calls in the same part of the same frame, 8,476 results, and the same log |
| `scripts_catch_up_after_travelling` | 60 games behind a loading screen, with three settings |
| `there_is_room_for_as_much` | 512 things can be put off for each place, and nobody casts in a menu |
| `clocks_go_on_the_same` | 5,000 frames of any length, also impossible ones |
| `scripts_debug_the_same` | 60 games in which scripts call all functions of `Debug` with any arguments, about 7,200 calls: results, the log, logs of users, and what the game is asked to do |
| `files_are_the_same` | 200 logs: names, times, ends of lines, and which older files are kept, byte for byte |
| `aliases_are_listed_the_same` | What `DumpAliasData` writes |
| `scripts_are_in_the_same_files` | Names of classes as paths |
| `the_log_begins_with_the_settings`, `settings_are_those_of_the_game` | The first lines, written by hand from the texts of the executable; names and defaults |

What stands in for the game: timers (which end some waits by what the clocks say), the calendar, and what the functions of `Debug` call. 15 plain tests are in `f4-gameplay`, for CI.

## Decisions, with reasons

- **The queues are swapped in each frame, and the rest of one waits until the other had its turn**, as in the original. So what does not fit into a frame comes after what was put off later. Scripts can see that order.
- **Requests are handed to the machine at the beginning and at the end of each part.** So a wait that ends in a deed still gets its second turn in the same frame.
- **Measuring scripts is left out.** The functions for it say what the original says while `bEnableProfiling` is off, which it is unless somebody turns it on.
- **The local time comes in from outside**, as `std` has none, and no crate for it is in the plan.
- **If a log cannot be written, nobody is told**, as in the original. A script log is no reason to stop a game.

## Different from the original

For `CHANGES.md`:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| An entry of the log with many functions | Cut off after 1,023 letters, with `<truncated stack>` | Whole | Who reads the log | none: the tests allow it |
| Something that has to be tried again while 512 new things were put off | Is forgotten, and its script waits for ever | Is kept | Nobody, unless a mod puts off hundreds of things in each frame | none |
| `bEnableProfiling:Papyrus` | Writes files with the times of scripts | Does nothing | Who measures scripts | none |
| Logs in letters that are not English | In the code page of Windows | In UTF-8 | Who reads such a log | none |

Not fixed, as scripts can see it: if `PlayerMoveToAndWait` gets a name that does not exist, the script waits until the player comes into another cell for some other reason.

## Not tested, and open

- **The running game**: that these places in the frame are the right ones was read from tables and code. The order of the jobs was not watched.
- **Events that a function of the game causes**, such as `OnActivate` from `Activate`. In the original they go into the machine at once, and its update calls them in the same frame if there is time. Here the function puts a request into a list, which the machine only gets when its update is over. So these events run one frame later. To repair it, `Machine::update` has to take requests between two errands, which needs a new function in `Surroundings`. That is a shared type, so it was not changed.
- **What is wrong with the file of a class** begins in the original with the name of the file, as `name : error: ...`. `LinkProblem` does not know it, so these lines lack it here. It fits into the same slice as `Surroundings::script` with a `Result` (`notes/2-script-linking.md`).
- `PlayerMoveToAndWait` with a name that exists, against the game.
- `DumpEventRegistrations` has its heading from here. The lines below it come from the game, and the machine does not list who listens to what yet.
- `Scripts::begin_anew` against the game, as the original wants all its handlers of events for that. A plain test has it.
- Turns beside each other on several threads, which the original has. Here they come one after the other.

## Planted errors

26, one at a time, in copies whose tests were green before. 25 were found at once, 24 of them by the tests against the game. One is found only by a plain test, as the made-up game has whole milliseconds: that spells and all else get different times. One was not found at first, that the time is over when exactly as much has passed as there is: `one_deed_is_done_however_long_it_takes` finds it now.

They were in clocks (in menus and while frozen), turns, budgets, the order of the two places and of what is left over, room for 512, catching up, names and times of files, severities, hidden and long names of variables, functions that are called at once, and the player's journey.

While the tests were written, they showed what reading had missed: that a function can end its own wait before it returns (`Call::done`), and that results of deeds belong into the same frame.

## Ledger

146 rows, 9 of `bsscript` and 137 of `game-script`, with one `cargo xtask mark -` in three columns: 71 `ported`, 62 `dropped`, 7 `generated`, 6 `crate`. They can be read from the ledger: all rows that this pull request changes.

- **Dropped**: 43 that measure scripts; 11 that read a file piece by piece; loading all scripts at the start to save time (`ScriptArchiveOrder.txt`); counting errors for the reader of files; waiting for other threads; and three that do nothing.
- **`2-script-saves` closes 21 more** of these files: freezing, and the format of deeds and callbacks. They are not touched here.

These stay `todo` (104, without those 21):

| Which | Who |
|---|---|
| `SaveGame`, `LoadGame` and their parts, `StartSaveLoad`, `EndSaveLoad`, `PreSave`, `Revert`, `DropAllRunningData` | `2-save-load`, once timers and deeds are there. `freeze`, `thaw` and `begin_anew` are the parts from here |
| Things that go away, move, or get another number: `ForceReleaseObject`, `HandleChanged`, `HandleIDRemap`, `UnregisterForAllEvents`, and the events that call them | whoever has registrations (`2-script-timers`). The machine's part is `Machine::forget`, `move_scripts` and `stop_listening` |
| `SetQuestStage`, `DispatchFragment`, tables of fragments | quests, with slice 4 of `notes/2-script-events.md` |
| `CallGlobalFunctionLatent` and its three relatives, `LatentCallback`, `EventCallbackAdapter`, `BaseCallbackAdapter` | slice 3 of `notes/2-script-events.md`: functions that need the machine. `Host::finished` gets the results |
| `SendEventToObjectAndRelated`, `SendEventToRelated` | They are `Event::also`, which nobody has compared with the game yet |
| `DumpPersistenceInformationToLog`, `GetStackFrame`, `ReloadScripts`, `ConvertObjPathToName` | the console. Whether `ReloadPapyrusScript` is wanted is for the owner |
| The name of a file before what is wrong with it: `PostCachedError` with a name, `FormatError` without a stack | the slice for `Surroundings::script` |
| `Store::Open` | whoever implements `Surroundings::script`; `frame::file_of` has the path |
| Who forgets whom they have noticed (`ForEachActorKnowledge`, `ForHighProcessArray`) | the AI |

The functions of `BSLog` are in `bsmain`, which the brief does not give, and were not marked. `files_are_the_same` proves `BSLog::BSLog` (0x141cf37f0), `CycleLog` (0x141cf3990), `WriteEntry` (0x141cf3d20) and `MakeLogFilename` (0x141cf4060): they are `f4_gameplay::scripts::debug::logs::File::write` and `open`.

## Slices that should follow

1. Requests inside of `Machine::update`, so that events that functions cause run in the same frame.
2. What each deed does, with `f4_save::scripts::Deed` as `Host::Deed`.
3. Functions that need the machine: `CallFunction`, `GetPropertyValue`, `SetPropertyValue`, and `Utility.CallGlobalFunction`.
4. The console commands that print what scripts do.

For the skill, in "A function for scripts" of `recipes.md`: a function that puts something off uses `Later::put_off`; one that ends its own wait uses `Call::done`; one that only writes a line uses `Call::say`.
