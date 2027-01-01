# 2-stacks: several stacks, time for scripts, and functions that take time

No new dependencies. This is S1b, the second part of M5.

## Result

Many scripts run at once in `f4_script::Machine`, each waits when it has to, and time is a parameter. All of it is compared with the game's own machine in the test process (C1): which function of the game is called by which stack and in which order, what comes out, what the log says, and the state and variables of the objects after each frame.

| What | How it was compared | Result |
|---|---|---|
| Anything at any time | 300 made-up games of 40 frames: 1 to 5 objects, 14 kinds of functions that call the game and each other, waits that end at random, budgets that end in the middle | The same, in about 600,000 calls of the game |
| Too little memory | 40 times 500 stacks of random depth | The same |
| Real functions with loops or recursion | All 2,474 that S1a left out, each with two sets of arguments for up to 40 frames of 100 steps (4,948 calls) | The same. 129 of the calls did not end within 12 frames |
| Lines that are full | 127, 128, 129 and 300 stacks that wait for an object, 1,023 to 1,200 calls at once | The same |
| Warnings about too many stacks | 200 and 201 stacks, 101 and 102 that wait, at each second for a minute and a half | The same |
| What the log says about all stacks | 9 times, while stacks run, wait for others, and wait for the game | The same, but for what is listed below |
| Objects that go away | On things that the game made and on others, held by a variable, by a stack that waits, and by nothing | The same |

The tests of S1a pass unchanged on the new machine.

## How scripts get their time

Two steps of a frame, which `f4_game::Stage` already has:

- `Machine::run_scripts`, in `Stage::Scripts`: every stack that can go on does 100 steps, one after the other, and that again until the time is over (`fExtraTaskletBudgetMS`) or all wait. The clock is only looked at after a whole round. This is also what keeps endless loops from stopping the game: they never end, but all others get their turns.
- `Machine::update`, in `Stage::Minds`: calls the functions of the game that are not immediate, ends stacks, and lets those try again that had to wait for an object or for memory. Of its time (`fUpdateBudgetMS`), 45 % is for the first and 40 % for the second.

`Limits::for_update` and `Limits::for_scripts` say how much that is. `Machine::watch_crowd` comes after each update. With more than 200 stacks, more than 100 that wait, or no memory, all get more time and memory. After 5 seconds the log lists all stacks, and then once a minute.

The game hands over what it wants with `Machine::run` and `Machine::resume`, and gets results from `Machine::take_finished`. `call_method` and its relatives are still there for tests and tools, and run everything until the function ends.

## How it is made

- `time`: the settings of `[Papyrus]`, and the time that there is.
- `machine/schedule`: which stack does something, and when.
- `machine/stack`: functions that run one inside the other, and a turn of 100 steps.
- `machine/calls`: calls, returns, and who is in an object.
- `machine/queue`: a line in the order of the original.
- `machine/memory`: what stacks would take in the original.
- `machine/crowd`: what happens with too many stacks.
- `machine/cleanup`: what goes away.

## Decisions, with reasons

- **Memory for stacks is counted, and not used.** Variables are in a `Vec`. But scripts notice when the original has no memory left, as they then wait, so the port counts the same pages with the same sizes.
- **A call that has to wait is done again from the beginning**, as in the original: its arguments are read anew and can have changed.
- **Stacks are never frozen.** The original freezes them before it saves, as they run on other threads. Here none runs between two calls of the machine. After thawing, the original lets stacks go on in another order than before; S1d has to decide whether that matters.
- **`Execution` has its stack by value** while it runs, and the machine has all others. So nothing is borrowed twice.
- **Cleaning up looks at everything, but rarely**: after one update for each 256 objects, arrays and structs. With 100,000 objects of ten variables it takes 3.3 ms (release, in the cloud), once in 391 updates, so 8 µs for each on average. The original counts references and looks at a few objects in each frame. If 3 ms at once are too long, it has to be split.
- **Two files outside of what the brief gives** had to change: `crates/f4-script/tests/machine.rs` expected "cannot be waited for yet", which S1a said would go away, and the source of functions of the game to be `native` instead of `<native>`.

## Odd things that the original does, and that are kept

- A stack leaves its object when it calls a function of another object or a global one. Others can get in, and it has to wait before it goes on.
- Those who come when a line is full are served last, and the last one of them first.
- A stack whose turn did not come in the second part of an update is served after all that began to wait since then.
- If all stacks need memory and nobody gives any back, nothing goes on any more. Only `watch_crowd` helps, which then lets them have more than there is.
- When the limit is back and more than that is in use, functions still get pages of up to `iMaxMemoryPageSize`.
- A function of the game that takes time and does not begin costs the script its turn. Any other one that fails does not.
- A function without steps is not called at all: the answer is there at once.
- Only objects of classes of the game itself are taken off things, and only off what the game made: items that somebody carries and forms with numbers from `FF000000`. All other scripts stay until the thing is gone.

**The decompiled source is wrong in one place**: `GameVM::HandleOverflows` sets the flag at 0x18 of the memory policy, which lets stacks have more than the limit, and not `bOutOfMemory` at 0x19, as the C++ has it. The machine code and the test `more_memory_helps` say so.

## Not tested

- The running game: threads, and how the original splits the time between jobs there.
- `Limits::for_update` against `GameVM::Update`, which needs all its handlers of events. A plain test has values that were worked out by hand.
- Time to less than a clock's tick: where a part of the budget is a whole number of milliseconds, rounding can differ. In the update, the original looks at the clock once more than the port.
- Functions of the game that end their own wait before they return. The port ends waits only with `Machine::resume`.
- `Machine::unbind_all`, against the game. A plain test has it.
- How fast scripts run.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| What the log says about all stacks | Also whether they are frozen, their type, whether an object is unbound at the end, and where the packed instruction is. Those that run are in the order of a hash table | Without these, as they have no meaning here. Those that run are in the order of their numbers | Who reads the log of too many stacks | `the_log_describes_stacks` |
| Before the log lists all stacks | All are frozen, which can take a while | Nothing | Nobody | none |

## Planted errors

37, one at a time. At first, 10 that matter were not found. Each got a better test and was then found:

| Planted | Found now by |
|---|---|
| A stack stays in an object although its call has to wait, for the next update or for memory | `any_frames_do_the_same`, `any_crowd_does_the_same` |
| A call that fails keeps the object, or the last result | `any_frames_do_the_same` |
| A failed call whose own object is shut ends the function | `any_frames_do_the_same` |
| A function that the game does not have is called at once | `any_frames_do_the_same` |
| Those that wait get 45 % of the time and not 40 % | `crowds_hurry` |
| The hurry goes on for those that came when the line was full | `crowds_hurry` |
| A function takes 16 bytes more | `any_crowd_does_the_same` |
| The last page cannot be small | `any_crowd_does_the_same` |

Two more were added later and not found at first: what was taken without a limit (`what_has_no_limit_can_take_more_than_there_is`), and an array that only a stack has that waits to return (`any_frames_do_the_same`). One is still not found, as nobody could tell: not looking at the clock when the queue is empty.

## Ledger

160 rows of `bsscript` went from `todo` to something else, and 12 that were `ported` name their new functions:

| Status | Rows | Which |
|---|---:|---|
| `ported` | 81 | The machine's functions for stacks, queues, memory, locks, what goes away, and what the log says about stacks |
| `generated` | 46 | Destructors, copies of pointers, places of variables in pages, small functions that only give a field |
| `crate` | 43 | `std`: queues, arrays and hash tables of stacks and messages |
| `dropped` | 2 | Jobs for scripts on other threads |

All 89 rows that are `generated` or `crate` were read. The marks were made with `cargo xtask mark -`, in three columns as it wants them, and can be read from the ledger: all rows that this pull request changes.

These stay `todo` though they are in the same files: saving and loading, freezing, events, resetting objects, `DispatchUnboundMethodCall`, classes that are unloaded, and `SetCallableFromTasklets`, as `ClassNatives::immediate` does not say when a name is wrong. Rows of `game-script` were not in the brief: `GameVM::HandleOverflows` (0x1413776c0) and its handler of numbers (0x141373570) are in `watch_crowd`, and the budgets of 0x141372150 and 0x1413723b0 in `Limits`.

## Slices that should follow

1. **S1c**: events, `OnInit`, properties from plugins, objects that are reset. `Request::Event` is still not taken by the machine. A call of an object that has not had its `OnInit` has to wait, as for a shut one.
2. **S1d**: saving. What to do about freezing, above. Saves have the stacks with their variables, the two lines and the waits.
3. **Timers of scripts** (`BGSGameScriptTimerEventHandler`): `Utility.Wait` and its relatives keep a `Waiting` and a time, and hand over `Waiting::done`.
4. **The frame**: `f4_game` calls `run_scripts`, `update` and `watch_crowd` in their stages, with a clock.
