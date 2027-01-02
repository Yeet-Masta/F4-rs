# 2-script-saves: what saves say about scripts

This is S1d. No new crates: `f4-script` now uses our own `f4-save`, which is below it and has the types of the format.

## Result

The part of a save about scripts (number 1001) is read to the last byte and gives the same bytes again. Its first half, the machine, becomes an `f4_script::Machine` and back.

| What | How it was compared | Result |
|---|---|---|
| The whole part, machine and all that waits | All four saves (39.1, 2.0, 2.8 and 2.9 MB), read and written | The same bytes |
| Writing the machine | 60 made-up games, saved by the game's own machine and by the port at any moment, up to three times without an update between. Everything in both files is compared: types, objects, variables, structs, arrays, stacks with their functions and steps, calls and lines that wait | The same, with about 15,600 stacks |
| Loading the machine | 60 made-up games, each loaded 4 times into new machines. Half of them load what the game wrote, and the other half what the port wrote | The same objects, variables, stacks and order, and both go on the same |
| Scripts that have changed | 20 changes, such as a class, parent, function, variable, struct, state or property that is gone or different, in 6 games each | The same is left, the log says the same, and both go on the same |
| Damaged saves | 16 kinds of damage in 8 games each, half of them with calls that were asked for before loading | The same |
| Real saves | The machines of all four, loaded with the scripts of the game by both, then saved again and compared. Together 315,025 objects and 9 stacks. Mods of the largest save are missing here, so it has more than a million problems | The same objects, variables, structs, arrays and stacks, and the same problems |

The test program `script_saves` takes 15 seconds in debug. The largest save is only loaded by both with `F4_ALL_SAVES=1`, which takes 16 seconds in release; it was run. Reading and writing it is always done.

Plain tests without the game are in `f4-save/src/scripts/tests.rs` (bytes written by hand, every shorter piece, every byte broken) and `f4-script/src/machine/saved/tests.rs`.

## What freezing does to the order of stacks

The original stops its scripts before it saves, as they run on other threads, and that changes what they do. The port does the same with `Machine::save`, as scripts can notice:

1. Each stack that is in the middle of a function stops before its next step. If a call has just ended, it still takes the result. Each goes to the **front** of a list.
2. Nothing happens until the next update. What the game gives to a stack that waits is only noted down.
3. In the next update, the queue of calls and returns comes first. Then the stopped stacks get their turns back, from the front of the list, as long as 40 % of the time of the update lasts. Then the waits end that were noted down, **the last one first**.

So **the stacks go on in the reverse order**: what would have been next is last. All of them come after the stacks that the queue made ready in that update. Both is so after every save, also if the player just goes on, and after loading.

4. A stack with a call or return in the queue of that moment is told to stop too, and only stacks that wait forget that. So it stops **once more** before its next step, some time after the save, and goes on an update later. This looks like an oversight, but order depends on it, so it is ported.

Stacks that wait for the game, for memory or for another stack keep their places.

## How it is made

- `f4_save::scripts`: the format. `Scripts` has `machine` and `waiting`. Names are places in a list of texts, and objects, structs and arrays have numbers. Everything that the files say is kept, also what the port does not use yet.
- `f4_script::machine::saved`: `Machine::save` and `Machine::load`, and what was stopped. `saved/write`, `saved/read`, `saved/function` (functions with names again in the place of numbers), `saved/problem` (what does not fit, in the words of the original).
- Loading makes all objects, structs, arrays and stacks first, and fills them then, as they name each other. A function that ran is kept in the save. If the script has another one now, the stack goes on in the old one.

### What others have to give: the trait `Keeper`

| Function | Who knows it |
|---|---|
| `is_from_plugin` | Whoever puts scripts on things (S1c): whether a plugin has the script |
| `callback`, `ticket` | Whoever asks for results: who gets the result of a stack, as `f4_save::scripts::Callback` |
| `handle` | The store of forms: what a thing of the save is today. By itself the same |
| `moved_from` | The same: where its scripts were before. By itself nowhere |
| `class_of` | The list of the game's classes: which one takes the place of a lost script |

### What comes in and goes out as plain data

- `Loaded`: the objects by their numbers in the save, which objects are new, which come from plugins, which had no `OnInit` yet, and the problems.
- `Machine::number_of`: the number that a save has for an object.
- `resets`, `unbindings` and `relays` of the machine's part: they belong to events (S1c). `Machine::save` leaves them empty, and whoever has them adds them with `number_of`. The same is so for `Object::properties_left`, `Stack::kind` and `Stack::unbinds`.
- All of `Waiting`: waits, timers, registrations, what is done between two frames, logs. Names and numbers in it have types, but nothing is turned into something that runs. Timers and registrations belong to `2-script-timers`.

## Decisions, with reasons

- **Files outside of what the brief gives had to change**, as the state to save is in them: `f4-script/Cargo.toml`, `lib.rs` (exports), `class.rs` and `class/link.rs` (a function knows whether it belongs to a property; one function can be linked alone), and in `machine/`: `calls.rs`, `schedule.rs`, `stack.rs` (a call that was asked for can have variables and not only values; stopping and going on), `cleanup.rs`, `crowd.rs`, `queue.rs` (small), `tests.rs` (its made-up kitchen can be used by other tests). Behaviour without saving is unchanged: all 43 tests of `script_machine` pass as they were.
- **`Machine::load` is for a machine whose scripts are not running**, as in the original: before the game loads, `GameVM::Revert` (0x141373e80) drops all that runs. Here a new `Machine` does that. Both stay `todo`. Calls that were asked for before are dropped, but for those of objects that the save does not know.
- **Only the layouts that 1.10.163 and 1.10.984 write are read** (3 for the machine, 17 for what waits). Older ones are an error. Nobody had a file to test them.
- **Texts are written in UTF-8**, as the port has them. Reading and writing a save without the machine keeps the bytes.
- **Two texts that differ only in case are two texts.** The original has one of them, in the spelling that came first in the whole game.
- **A broken number of a list ends with the data**: nothing is reserved for it.
- **Stacks of a save get their memory without a limit**, as there was room for them when the game was saved.
- **A step of `Is` has an argument of a kind of its own (8)**, which the C++ does not show clearly. None of the four saves has one. The game's own machine writes and loads it in the tests.

## Odd things of the original that are kept

- Two scripts of the same class whose things are both gone become one object. None of the four saves has such a pair.
- A saved function with a type that does not exist loses its stack, also if the function of today would fit.
- If a stack is lost, all stacks go too that are only in functions of the game.
- A variable that is constant now keeps the value of the script, and nobody is told.
- An object that cannot do anything any more does not get its variables.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A wait that ends while the game is being saved | If the game is loaded before the next update, the result is lost: the script gets nothing. A flag that can only be cleared begins cleared | The script gets its result | A script that waits while an autosave is made | `a_wait_can_end_while_everything_stands_still` |
| Stopped stacks, if the first of them cannot be loaded | All others behind it never go on, and stay in the save for ever | They go on | Who loads a save without one of its mods | `others_go_on_if_the_first_stack_is_lost` |
| The same, if it was the only one | The count of stopped stacks stays wrong, and the next save without any reads through a null pointer | Nothing | The same | `others_go_on_if_the_first_stack_is_lost` |
| A stopped stack whose object another one is in | Never goes on | Waits for the object | Nobody with an undamaged save | `a_stopped_stack_waits_for_its_object` |
| A stack in a function of a class that the object's class does not extend any more, or whose own class is gone | It goes on, but the game cannot be saved any more until it ends, as the names of its variables are looked for in the wrong class | It goes on, and can be saved | Who changes or removes a mod | `changed_scripts_keep_the_same` leaves these cases out |
| An array that has an object that is on nothing, which has the array | It is freed, and the object's variable is empty, although something else still has the object. The count of references only looks at the circle | It stays. This is so since S1b, which frees what nothing leads to | A script that keeps itself in an array of its own, after its thing is gone | `what_cannot_be_reached_goes_away` (S1b) |

The first version did all but the crash and the last two as the original does, and was compared so. The fixes are in a commit of their own. Since then the tests against the game leave these cases out.

## Not tested

- **The running game**: no save that the port made was given back to it. Only its machine has loaded what the port wrote.
- **30 deeds between two frames and 6 kinds of results for the game**: none of the four saves has any. They are read from the C++, and the tests have their lengths and bytes counted by hand. The same is so for lists of what waits that are empty in all four.
- Whether the game itself finds the same for handles that were moved or renumbered: the tests have made-up ones.
- Objects that are being reset (the flag `RESETTING`): the original puts stacks that wait for them in another order after loading. Resets do not exist here yet, so this is not ported. It belongs to S1c (`DeadlockedStacksCollectionFunctor`, 0x14274ead0).
- If a class cannot be used because its parent is missing, what the original keeps depends on where texts are in memory: sometimes the object stays without variables. The port always drops it. The test uses a file whose classes are in a fixed order.
- A step behind the end of a function, which only a damaged save has: the original reads whatever is there.

## Seen on the way

- If a script has a function of its own where the game has one of the same name, the original still puts the game's function there. `f4_script` runs the script's. That is in the binding of functions (S1a and S1b), and was not changed here.
- The note of S1b says that stacks are never frozen. Since this slice, `Machine::save` and `Machine::load` do that.
- `GameVM::LoadGameImpl` ends the wait of stacks whose deed cannot be loaded, with a text in the log. Whoever makes the deeds of `Waiting` run has to do that.

## Ledger

238 rows went from `todo` to something else, 163 of `bsscript` and 75 of `game-script`:

| Status | Rows | Which |
|---|---:|---|
| `ported` | 174 | Saving and loading of the machine, freezing (113); the format of deeds between two frames and of results for the game (61) |
| `generated` | 39 | Tables that are made when first used, constructors, functions that only give a field, loops over containers |
| `dropped` | 25 | What writes an empty entry, waiting until other threads have stopped, steps as bits, a patch for stacks that does nothing, small functions without work |

The marks were made with two calls of `cargo xtask mark -`, in three columns. All rows that this pull request changes are from these.

`ported` for deeds is only their `SaveImpl` and `LoadImpl`: how they are written. What they do stays `todo`.

These stay `todo` although their format is done: `SaveEventRelays`, `LoadEventRelays`, `SaveQueuedUnbindArray`, `LoadQueuedUnbindArray` and the class `EventRelay` (they turn into something with S1c); `SaveGame` and `LoadGame` of all in `src/game/script/eventhandlers` (`2-script-timers`, and who makes the callbacks for animations, paths, quests and sounds); `GameVM::SaveGameImpl` and `LoadGameImpl`, which call all of these; `HandleLoadedBinding`, `DropAllRunningData`.

## Planted errors

21, one at a time, each with all tests of this slice. 19 were found at once. The other two got a better test and were then found:

| Planted | Found now by |
|---|---|
| Stacks that are only in functions of the game stay after another one is lost | `changed_scripts_keep_the_same`, as the random games now also have such stacks |
| Two fields of a deed are in the wrong order | `deeds_have_their_fields_in_order` |

The others: the order of stopped stacks, who forgets to stop, the order of waits that ended, a taken object, two saves in a row, constant variables, types of variables, the stack in an object, states, scripts that take the place of others, changed functions, detached objects, the receiver's type, names of parameters, distances of jumps, results, numbers of stacks, flags of objects, and the length of a deed.

Before that, the random games found what reading had missed: stacks that stop once more, results that come between two saves, and that a second save does not stop anything again. Once, all tests with random games ran with about ten times as many games. That found the two kinds of stacks that the original cannot save.

## Slices that should follow

1. **S1c** (`2-script-events`): implements `Keeper::is_from_plugin`, gives `resets`, `unbindings` and `relays` to the save and takes them back, and runs `OnInit` for `Loaded::uninitialized`. New objects in `Loaded::created` get their properties from plugins before the save fills them.
2. **S1e** (`2-script-timers`): turns the timers, waits and registrations of `Waiting` into what it has, and back. Objects have the numbers of `Loaded::objects` and `Machine::number_of`.
3. **Deeds between two frames and results for the game**: whoever makes them run implements `Keeper::callback` and `ticket`, and takes `deeds` of `Waiting`.
4. **The block in a whole save** (M7): `Part::Scripts` through `f4_save::Saved`, and `PartContents::Scripts` in `f4_save::state`, which says that it is not known yet, in the order of the original: forms first, scripts last. Then a save of the port can be given back to the original game, which is the real proof.
