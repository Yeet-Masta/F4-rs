# 2-script-events: how things get their scripts, and how those learn what happens

No new dependencies. This is S1c, the third part of M5. It builds on `2-stacks`, which is in `main` by now.

## Result

`f4_script::Machine` gives things their scripts with the properties that plugins say, runs `OnInit`, lets scripts begin anew, and tells them what happens. Both machines do the same, the port and the game's own in the test process (C1): which functions of the game they call and in which order, all variables and states after each step, and what the log says.

| What | How it was compared | Result |
|---|---|---|
| Any life of things with scripts: getting them, events, listening, moving them to another thing, beginning anew, going away | 2,000 made-up games of 60 frames. 50 in an ordinary run, more with `F4_GAMES` | The same |
| Scripts of real forms, with all their properties, and each of their events once | All 17,264 scripts with 38,743 properties and 46,236 events, from the plugins and archives of the game and its add-ons (`F4_ALL_SCRIPTS`). An ordinary run takes every 20th | The same |
| What the game tells when something happens | 79 cases in the game's own handler of basic events: name, order, arguments, who is told | The same |
| What is wrong with forms | Wrong types, properties and members that are gone, things of the wrong kind, classes that are not there | The same lines in the log |

The tests of S1a and S1b pass on it: all 43 of `script_machine`. `crates/f4-script/tests/life.rs` has the most important things without the game, for CI.

## How it is used

- **Giving scripts**: `add_scripts` puts together what several plugins say about one form. `Machine::attach` takes that, with that of the base form of a reference. Between `hold_properties` and `fill_properties` no property is set, as others could still be missing.
- **Happenings**: a part of the game says what happened as a `Happening`, whose `events` are what scripts are told. So it need not know names of events.
- **Events**: `Machine::send`, or `take` for a list of `Request`s. `send_to_some` asks for each script whether it is told.
- **Listening**: seven functions of `ScriptObject`, such as `RegisterForRemoteEvent`, are in the machine itself, as functions of the game cannot reach it.
- **Beginning anew**: `Machine::reset`. Each script does so in an update in which nobody is in it.

What others have to do for it:

- Call `attach` before an effect of magic begins, `forget` after it ends, and `reset` before `OnReset` of a reference or quest. `Happening` says so where it matters, but does not do it.
- Say who is `related`: the aliases that a reference fills, then the effects on it. `names_sender` is for aliases of many references.
- Answer `Surroundings::kind`. Until then, nobody can listen to events of things. It is new in this shared trait, and gives nothing if it is not there.
- `UnregisterForAllEvents` has to call `Machine::stop_listening` too. It is a function of the game, and so cannot do that yet.

## Decisions, with reasons

- **An object is not ready until its `OnInit` is over.** Three kinds of stacks (`Purpose`) do what the original does with types of stacks: those that set properties or run `OnInit` get into any object, and all others wait.
- **What an event says is found when it is sent**, and not when the function begins. So an object in it stays the same, as in the original.
- **Listeners are in lists, in the order in which they began.** `contains` on them is a walk through the list. They are short.
- **`Happening` is an enum with one variant for each thing that can be said**, and not a type for each event. Simple ones have a table of names.
- **`Machine::unbind_all` keeps the handle** of an object, and empties its variables for objects, arrays and structs. S1b took the handle away; the original does not. Its plain test was changed for that.
- **Files of other tasks that had to change**, all a little: `machine.rs`, `machine/{calls,stack,schedule,crowd,cast,cleanup,tests}.rs`, `heap.rs`, `class.rs`, `report.rs`, `surroundings.rs`, `lib.rs`, and the helpers of `script_machine`. There, the original gets its own seven functions for listening too.

## Odd things that the original does, and that are kept

- A script that is there already only gets those of its variables that never change. If a function still has to set one of its properties, that can lose its `OnInit`.
- What the base of a reference says is removed counts as a value.
- If somebody is in an object that is about to begin anew, that one can stay and call more functions of it. Nobody else gets in.
- The one who made an event up is cast to the class that the first listener takes, and all others get the same.
- Nobody is told when a script cannot be on a thing, unless that is a reference, quest, alias or something like it.
- The function for an event of something else has the name of the topmost class that knows the event, so `OnActivate` of an actor is `ObjectReference.OnActivate`.

## Not tested

- The running game: threads, and when in a frame the parts of it call this.
- In `Happening`: `LocationCleared`, `CellLoaded`, `SpellCast`, and the events of quests and aliases that begin. The original sends these from elsewhere. Their names and arguments are from the decompiled source and the scripts.
- `Event::also`, and the sender for aliases of many references, against the game.
- The share of an update for beginning anew (5 %) against the game with a clock that runs. A plain test has it, with values that were worked out by hand.
- Listeners that name different classes for the sender of the same event.
- How fast it is.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| In which order a thing gets its scripts, and a script its properties | That of a hash table by address, so another one each time the game starts | The thing's own scripts first, then those of its base, each in the order of the form | Scripts whose `OnInit` needs another script on the same thing | `a_reference_changes_what_its_base_says` |
| In which order those are told who listen to the same event | By address, too | In the order in which they began to listen | Scripts that depend on each other | `many_listen_to_one` |
| In which order members of a struct are set | By address, too | That of the form | Only who reads the log | none: messages about them are compared without order |

## Planted errors

36, one at a time, each in copies of the repository whose tests were green before. 28 were found at once by the tests against the game. Seven got a test and were then found:

| Planted | Found now by |
|---|---|
| A property gets a constant script of a class that extends the wanted one | `constant_scripts_are_not_taken_for_others` |
| A script that still waits for its properties is given those that never change | `a_script_that_waits_for_its_properties_is_not_given_others` |
| `OnInit` begins after the first of two functions that set properties | `all_properties_are_set_before_a_script_begins` |
| The function for an event has the name of the lowest class that knows it | `events_belong_to_the_first_class_that_has_them` |
| An object that only listens, or only waits for its properties, goes away (two errors) | `who_still_has_something_to_do_stays` |
| Beginning anew gets half of the time | `beginning_anew_gets_a_twentieth_of_the_time`, which is without the game |

One is still not found: that the sender of an event that a script made up is cast anew for each listener. It only matters if listeners name different classes for it, and then the result depends on the order, which the original does not fix.

The first try showed something else: the test of the happenings left its own functions in the game, so that all others failed if they came after it. It puts them back now, and the tests pass in any order.

## Ledger

271 rows went from `todo` to something else:

| Status | `bsscript` | `game-script` | Which |
|---|---:|---:|---|
| `ported` | 49 | 135 | Giving scripts, properties, `OnInit`, beginning anew, listening and events; the handler of basic events |
| `generated` | 27 | 13 | Destructors, copies, small functions that only give a field |
| `crate` | 19 | 24 | `std`: arrays and hash tables |
| `dropped` | 0 | 4 | Registering that handler, and messages about what no plugin can have |

All rows that are `generated` or `crate` were read. The marks were made with `cargo xtask mark -`, in three columns, and can be read from the ledger: all rows that this pull request changes. Where `main` has marked a row in the meantime, its mark stayed.

12 of the rows belong to functions of other files (`BGSGameScriptArgumentHelpers` and its like). They turn a form into an argument of an event, and those of the handler of events are copies of them.

These stay `todo` though they are in the same files: saving and loading, what the log says about events, and in `BGSScriptObjectBindPolicy` the parts that follow the running game, such as `HandleObjectDeletion` (0x14131c6f0), which would call `Machine::forget`.

## Slices that should follow

1. **S1d**, saving: whether an object is ready, how many properties it waits for, who listens to what, and what is about to begin anew.
2. **The frame**: `f4_game` gives the machine its `Request`s, calls `attach`, `reset` and `forget`, and answers `Surroundings::kind`.
3. **Functions for scripts that need the machine** itself: `CallFunction`, `GetPropertyValue`, `SetPropertyValue`, `CastAs`, `GotoState` with its events, and `UnregisterForAllEvents`. The seven for listening show the way (`machine/events/functions.rs`).
4. **Fragments** of quests, scenes, packages and the like: `DispatchUnboundMethodCall`.
5. **Scripts of items**: when those in an inventory get theirs (`EnsureBaseDataLoaded`), and `ClearBoundInfo`.
6. **Events that scripts have to ask for**, such as `OnHit`: their filters fit into `send_to_some`.

The brief names a profile `scripts`, which does not exist. The scripts came with `exe plugins base pdb dlc`.
