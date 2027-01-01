# 1-vm: scripts as objects, and the machine that runs them

Dependencies: `slotmap` for `f4-script`, which HANDOFF.md names in section 3 and not in section 4. It was in the workspace already, as was `f4-formats`, which `f4-script` uses now. `f4-oracle` uses `f4-script` in tests.

This is S1a, the first part of M5. It runs on one thread and nothing waits.

## Result

**The game's own machine runs in the test process (C1)**, so everything here is compared with it, and not with the source alone.

| What | How it was compared | Result |
|---|---|---|
| Linking | Every script of the owner, 10,271 of them | All link in both. Nothing is missing |
| Real functions | 54,026 calls of functions from these scripts, with made-up arguments: what they return, what the log says, and the state and variables afterwards | The same |
| Each operation | With values of every type, literals, `None`, `self`, `::State` and variables that are not there | The same |
| Operations in any order | 1,500 functions of 40 random steps each, always the same ones | The same |
| Calls, states, parents, properties, casts to other scripts on a thing | Made-up families of classes, with 20 kinds of wrong calls | The same |
| Classes that are refused | Made-up broken scripts | The same classes, for the same reasons |
| Properties from outside | Reading and writing, allowed or not | The same |

2,474 real functions with loops or recursion were left out, as one that never ends would stop the test. 43 of the 47 operations occur in real functions. The made-up ones have all 47.

**Nothing counts as an empty list** (`Argument for Vec` in `value.rs`): the guess was right. The game's own code that hands an array to its functions takes `None` for an array without items. `nothing_counts_as_an_empty_array` shows it. The line stays as it is.

## How it is made

- `class`: classes that are linked. `class/link.rs` gets the scripts of a class and of all that it names, finds what names mean, and checks that everything fits. `class/code.rs` turns instructions into steps, in which variables have places and no names.
- `machine`: objects, and functions that run on them. Everything that a function can do is in files by subject below it.
- `heap`: objects, arrays and structs by key.
- `report`: what the log says, as values. `Report::text` gives the words of the original.
- `surroundings`: the one trait that the game has to implement. It gives scripts, describes things for the log, and knows kinds of things.

## Decisions, with reasons

- **Arrays and structs are freed by looking for what can still be reached**, once there are 4,096 of them or twice as many as last time. The original counts references and looks for circles now and then. Nobody can see the difference.
- **Objects are never removed yet.** The original removes a script when nobody needs it, and that depends on stacks that wait. It belongs to S1b and S1c.
- **The signature of a native function is compared when it is called**, not when the class is linked. Mods can then add functions at any time. A function that is missing or has another signature says "Unbound native function", as in the original.
- **Native functions that take time** report "cannot be waited for yet" and give nothing. This text is not the original's and goes away with S1b.
- **The order of problems in the log while linking** is by text within a class. The original has the order of its hash tables.
- **The state of an object is a `Name`**, which never frees its text. A script that makes up new names of states without end would use more and more memory. None is known.

## Odd things that the original does, and that are kept

What scripts do is locked. Each of these has a test against the game.

- `Assign` puts nothing into a variable if the types do not match, with a warning. All other operations leave it as it was, with an error.
- A cast that fails can take the type from a variable: it is then `None` for good.
- Whole numbers are compared by the sign of their difference, which can wrap around: the lowest number is greater than 1.
- Numbers that differ by 0.0001 or less are equal, and dividing by a number closer to 0 than that is a division by zero.
- An empty array becomes none at all in a cast.
- `None` can be added to any array, also to one of numbers, and then has no type there.
- Looking for `None` in an array of numbers finds 0. In text it finds empty text.
- A `Var` is not equal to another, nor to itself.
- Scripts can make arrays with 128 items at most.
- A function in the state of an object goes before one without a state, also if only a parent has that state.
- Scripts can write to a property that is read-only, if it has a variable. Only the compiler prevents it.
- If a type does not exist, the log says `%s` and not its name.

## Not tested

- **Numbers as text, and text as numbers, beyond simple ones.** The game gets these from Microsoft's C library, for which the test process has a stand-in. So they are written after what is known of that library (17 digits, halves up, `1.#INF00`), with tests of known values that need no game. C2 could prove them: a script that writes such numbers into the log of the running game.
- Order of text with letters outside ASCII. The bytes 0x80 to 0x9f of Windows-1252 could come in another order.
- Endless loops: nothing stops them before S1b brings the time that scripts get in each frame.
- Limits of the original on memory for stacks. Only the depth of 100 calls is there.
- Waiting, events, several stacks, saving: later slices.
- The warnings about groups of properties, which only editors use, and those about members that the file gives an order for but does not have.
- How fast it is. Nothing was measured.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A script that divides the lowest whole number by -1 | Crashes | Gives the lowest number, and 0 for the remainder | Nobody, as far as known | `the_lowest_number_can_be_divided` in `crates/f4-script/tests/machine.rs` |
| A struct that has itself, turned into text | Never ends, and crashes | Ends in dots after 16 levels. So do structs in structs in structs that are deeper than that | Files that no compiler makes | `circles_end` in `crates/f4-script/tests/machine.rs` |
| How text is spelled that differs only in case from text that the game had before | Takes the older spelling | Keeps its own | Text that scripts put together and show | None against the game: the comparison ignores case |
| Classes with more than 1,023 variables or properties, or 2,047 functions | Refuses them, as its counters are too small | Takes them | Mods with such scripts | None |

## Tests

`crates/f4-oracle/tests/script_machine/` has 24 tests that need the executable; those in `owned.rs` need the archives too. Run them with `cargo test --workspace --test script_machine -- --include-ignored`. `crates/f4-script` has 15 of its own that CI runs, besides the 5 that were there.

- `compiled.rs` writes scripts in the format of the compiler from a short text, so that the game and the port read the same bytes.
- `original.rs` starts the game's machine, with stand-ins for what the game would give it. It needs `_strtoi64`, which `imports.rs` of `f4-oracle` does not have. That file is not part of this task, so the test puts it in place itself. It should move there.

**Planted errors:** 34, one at a time, in linking and in all files of the machine. 26 were found at once. 8 were not, and each got a test that finds it now:

| Planted | Found now by |
|---|---|
| An empty array stays one in a cast | `empty_arrays_become_none` |
| A script whose variables never change counts for a class of the game that it only extends | `casts_find_other_scripts_on_the_thing` |
| A `Var` without anything is not found in an array | `arrays_change` |
| A call of the parent's function begins at the class of the object | `functions_come_from_states_and_parents` |
| The log names the class that has a function, and not the one of the object | `functions_come_from_states_and_parents` |
| Two limits of text in brackets are one off | `long_text_is_cut_off` |
| A state without functions counts as the one that objects begin in | `objects_begin_in_a_state` |

## Ledger

656 rows of `bsscript` went from `todo` to:

| Status | Rows | Which |
|---|---:|---|
| `ported` | 207 | 96 functions for texts of errors, the operations, linking, looking up, objects |
| `generated` | 310 | **Bulk rules:** names that are constants of each source file (as for other constants before); the code that the compiler makes around each error text and each callback (`CachedErrorMessageImpl`, `std::function`: make, copy, move, delete); destructors that only release |
| `crate`, `std` | 98 | **Bulk rule:** hash tables, trees, arrays and sorting that only the linker, the operations and the lists of a class use |
| `dropped` | 41 | 30 that pack instructions into bits, and 11 that read or fill the union behind a variable |

50 random rows of each bulk rule were read, or all if there are fewer. The other 717 rows of these eight files stay `todo`: saving and loading, waiting, events, message queues, bound objects, flags of the editor, groups of properties.

`BindObject` stays `todo` though `Machine::bind` puts scripts on things: the original also asks whether the thing is of the kind that the script extends, and tells others.

The marks were made with `cargo xtask mark -`, in three columns as it wants them. They can be read from the ledger: all rows that this pull request changes.

## Slices that should follow

1. **S1b**: several stacks, the time that they get in each frame, native functions that take time. `Execution` holds all that a stack needs: its frames and their variables.
2. **S1c**: events, `OnInit`, properties filled from plugins, scripts that come to things and leave them, removing objects.
3. **S1d**: saving. `GetChecksum`, `GetOffsetForInstructionNumber` and the two functions for arguments in `BSScriptByteCode` are for that, so they are still `todo`.
