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

Since it was joined with the other script slices, `script_saves` has 14 tests, see "Joined with the other slices" at the end. Where that says something else than the text before it, it counts.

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
| `given` | The store of forms: what forms say about the scripts of a thing |
| `callback`, `ticket` | Whoever asks for results: who gets the result of a stack, as `f4_save::scripts::Callback` |
| `handle` | The store of forms: what a thing of the save is today. By itself the same |
| `moved_from` | The same: where its scripts were before. By itself nowhere |
| `class_of` | The list of the game's classes: which one takes the place of a lost script |

### What comes in and goes out as plain data

- `Loaded`: the objects by their numbers in the save, and the problems.
- `Machine::number_of`: the number that a save has for an object.
- All of `Waiting` but `custom_events`, which the machine has itself: waits, timers, registrations, what is done between two frames, logs. Names and numbers in it have types, but nothing is turned into something that runs.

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

These stay `todo` although their format is done: `SaveGame` and `LoadGame` of all in `src/game/script/eventhandlers` (`2-script-timers`, and who makes the callbacks for animations, paths, quests and sounds); `GameVM::SaveGameImpl` and `LoadGameImpl`, which call all of these; `DropAllRunningData`.

## Planted errors

21, one at a time, each with all tests of this slice. 19 were found at once. The other two got a better test and were then found:

| Planted | Found now by |
|---|---|
| Stacks that are only in functions of the game stay after another one is lost | `changed_scripts_keep_the_same`, as the random games now also have such stacks |
| Two fields of a deed are in the wrong order | `deeds_have_their_fields_in_order` |

The others: the order of stopped stacks, who forgets to stop, the order of waits that ended, a taken object, two saves in a row, constant variables, types of variables, the stack in an object, states, scripts that take the place of others, changed functions, detached objects, the receiver's type, names of parameters, distances of jumps, results, numbers of stacks, flags of objects, and the length of a deed.

Before that, the random games found what reading had missed: stacks that stop once more, results that come between two saves, and that a second save does not stop anything again. Once, all tests with random games ran with about ten times as many games. That found the two kinds of stacks that the original cannot save.

## Joined with the other slices

The branch has `claude/2-train9` in it, and then `main` with `2-script-timers`. No new dependency. What the files of `f4-script` had on both sides is all there. In 16 rows of the ledger both had another mark: the one of the train stays, which says that nothing leads to these functions.

### What saves have now

| What | In a save | How it was compared |
|---|---|---|
| Whether an object is ready, and how many of its properties functions still have to set | Yes | A, B |
| What a stack is for: a property, `OnInit`, or anything else | Yes | A, B |
| Who is to begin anew, and that nobody gets in until then | Yes. What its properties begin with is not: `Keeper::given` says it again | A, B, C |
| Who listens to events of things | Yes | A, B, D |
| Who listens to events that scripts make up | Yes, in `Waiting::custom_events`, which the original's `CustomEventHandler` has | A, B, D |
| Whether a script is on its thing because of a plugin | Yes. The machine knows it itself now | A, B |
| Objects that are only on a thing while stacks run (`unbindings`, `Stack::unbinds`) | Yes. Only saves of the original have any, as fragments are not ported. They go when the last stack ends | E |
| Properties that wait until all things have their scripts, and aliases that could not get theirs (`hold_properties`) | No. Nobody saves in the middle of loading. What is still waiting then stays in the machine | not compared |
| The order in which listeners began | No: the original has hash tables. They are told in the order of the file after loading | |

- **A**, `any_life_is_saved_as_by_the_game`: the made-up games of `2-script-events`, saved by both at any moment.
- **B**, `any_life_goes_on_after_loading`: the same games, loaded three times each into new machines, half from bytes of the port. Both go on the same. Half of the new machines already have the scripts of their forms, as in the game.
- **C**, `a_crowd_waits_for_an_object_that_begins_anew` and `who_is_in_an_object_that_begins_anew_comes_first`: up to 400 stacks.
- **D**, `damaged_wishes_do_the_same`: nine kinds of damage, with the same log.
- **E**, `objects_go_when_their_stacks_end`: made by changing saves, as no function here makes such objects.

An ordinary run plays 80 games in A and in B, and 600 to 800 were played before the last changes of tests. `real_saves_are_loaded_as_by_the_game` now loads the listeners, resets and unbindings of the four real saves too.

### Found in the original, and done the same

- **Loading changes the order of crowds** if a stack is in an object that is to begin anew. Such stacks go to the front if they came when the queue of 128 was full. In any case, one of each queue, or more, goes to the end.
- **New objects get what never changes from plugins** before the calls of the save. If forms have more scripts for the same thing than the save, these come there too, and their `OnInit` runs before everything that waits in the save.
- That counts their properties once more. So a new object that waits for a function to set a property can lose its `OnInit`, as in "giving scripts" (`2-script-events`).
- If somebody listened to a thing before loading and the save says nothing about it, they still do.

### Repaired on the way

- **Events without arguments that scripts make up** gave listeners an empty array. The original gives `None`. This was in `events.rs` of `2-script-events`, and a run of 450 games with saves found it.
- **The names of the lists of deeds were the wrong way round.** The first one of each pair is what the last frame had no time for, and the second one is what the next frame does. They are `left_over_deeds` and `new_deeds` now.

### Who has to call what, and when

Nothing calls these yet. `f4_world::saved` and `f4_gameplay::saved` have the world, and scripts come **after all of it**: the part `Scripts` is the last one in the original too, as it names forms and references that have to be there.

**Saving**, between two frames:

1. `frame::Scripts::freeze`, which stops the clocks.
2. `Machine::save` with the natives, the engine and a `Keeper`. It gives `f4_save::scripts::Scripts`, in which `waiting` only has `custom_events`.
3. Whoever has the rest of `Waiting` adds it. Objects are named by `Machine::number_of`, and names with `texts.add` of the machine:
   - `left_over_deeds` and `new_deeds` are the two `Later::parts` of `Line::Casts`, in this order. Those with `_after_drawing` are the parts of `Line::Changes`.
   - `logs` are `Logs::users`.
   - Waits, timers and registrations are in `f4_script::timers` and `registrations` (`2-script-timers`). Times are what is left of them.
4. `Scripts::write` into `Part::Scripts`. Then `thaw`. Stacks go on with the next `Machine::update`.

**Loading**:

1. `frame::Scripts::begin_anew`, as `Machine::load` is for a machine in which nothing runs. Then `freeze`, and `Machine::hold_properties`.
2. All forms and the world from the save. Each form that has scripts gets them by `Machine::attach`, and so does each reference in the cells around the player.
3. `Machine::fill_properties`.
4. `Machine::load`. `Keeper::handle` needs the numbers of forms that the game has made, and `Keeper::given` what `attach` was given.
5. The rest of `Waiting`, with `Loaded::objects`: timers and waits, `Logs::open_user`, `Later::restore`, then registrations. If a deed cannot be loaded, its stack gets nothing by `Machine::resume`.
6. What `Loaded::problems` says goes into the log. Then `thaw`.

`frame::Host::Deed` has to be `f4_save::scripts::Deed`: a `PutOff` with it has the two fields of a `DelayedDeed`. That is for whoever implements `Host` for the engine (`2-wire`), as the trait has no implementation outside of tests, and its files were not this task's.

### Files outside of the brief

- `crates/f4-script/src/machine/events.rs`, `events/listeners.rs`, `binding.rs` and `heap.rs`: what saves need from them, and the repair above.
- `crates/f4-oracle/tests/script_events/`: the generator of made-up games moved from `life.rs` into a file of its own, `play.rs`, as `script_saves` plays them too. In `world.rs`, a function is public now. The same 60 games pass.
- `crates/f4-oracle/tests/script_machine/both.rs`: a function is public, and what the original says when it goes on after a save is left out.

### Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A save while a script still has something to do whose thing is gone, such as an effect of magic that is over | The script is not in the save. If one of its functions runs, that ends. If one is still to be called, the save cannot be loaded at all | It is in the save, on nothing, and goes on | Who would lose a save. The original loads what the port writes then | `any_life_goes_on_after_loading`, `scripts_go_on_without_their_thing` |
| A stack whose call cannot be loaded, as its class is gone | If nothing else makes up for it, the save cannot be loaded | The stack goes away, and the log says so | Who loads a save without one of its mods | `a_call_that_cannot_be_loaded_ends_its_stack` |
| The order in which things get scripts that are not in the save yet | That of a hash table | That of the save | Mods whose new scripts depend on each other | none: made-up games have one such thing at most |
| Who listens to events of no thing at all. One real save has one | Stays in every save | Goes away when it is loaded | Nobody: nothing ever happens to it | none |

### Planted errors

26 in what is new, one at a time. 21 were found at once, and four more after tests were added for them: which of two queues comes first, objects that only the list of `unbindings` has, stacks that stay after their call was lost, and scripts of plugins that begin after the calls of the save. One changes nothing: whether stacks forget that they were to stop before or after objects begin anew.

### Ledger

24 more rows: 23 `ported` and one `dropped`. They are the saving and loading of listeners (also those of events that scripts make up) and of `unbindings`, `HandleLoadedBinding`, and the order of crowds (`DeadlockedStacksCollectionFunctor`). `EnsureBaseDataLoaded` (0x14131c7c0) stays `todo`: `Loader::refresh` does it, but not for fragments.

### Not tested

- Two things that get new scripts while a game is loaded, as said above.
- Saves while properties are held back.
- Real fragments. Their objects were made by changing saves.
- As before, the running game: nobody gave a save of the port back to it.

## Slices that should follow

1. **Timers, waits and registrations** of `Waiting` become `f4_script::timers` and `registrations`, and back.
2. **Deeds between two frames and results for the game**: whoever makes them run implements `Keeper::callback` and `ticket`, and takes the deeds.
3. **Fragments** (`DispatchUnboundMethodCall`, 0x1427369d0): they put an object on a thing for as long as stacks run. The machine has the end of that (`end_loan`), and needs the beginning.
4. **The block in a whole save** (M7): `Part::Scripts` through `f4_save::Saved`, in the order above. Then a save of the port can be given back to the original game, which is the real proof.
