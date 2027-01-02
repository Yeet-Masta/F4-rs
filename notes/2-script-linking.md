# 2-script-linking: the rest of loading and linking scripts (S5)

No new dependencies.

**Files outside of the brief that had to change:**

| File | Change |
|---|---|
| `crates/f4-script/src/lib.rs` | `class` is public, as tests and the rest of the game ask about classes |
| `crates/f4-script/src/machine.rs` | Three short methods that hand on to `class`: `expect_native`, `about`, `about_struct` |
| `crates/f4-script/src/machine/convert.rs` | `value_type` moved to `class`, which needs it too |
| `crates/f4-oracle/tests/script_machine/original.rs` | `text`, `memory` and the field `machine` are `pub`. `2-script-events` has the same change |
| `crates/f4-oracle/tests/script_machine/both.rs` | The warnings about orders and groups were left out of the comparison. Now they are compared, so it is stricter |

`2-script-saves` changes some of the same lines of `class.rs` and `class/link.rs` (`Function` gets a field `kind` there, and `flags` here). Whoever merges the second one keeps both.

## Result

All of it is compared with the game's own loader and linker in the test process (C1).

| What | How it was compared | Result |
|---|---|---|
| Groups of properties and the order of structs | 3,000 made-up classes in families of four, in which much is twice, missing or unknown | The same warnings, groups (17,234) and order of members (465 structs) |
| Files that end too early | One file with something of everything, cut off at each of its 673 bytes | The same text, 84 different ones |
| Files with wrong bytes | 4,200 files, each byte outside of the names set to 8 values | The same text, 206 different ones. 1,179 are only refused by the port, see below |
| Arguments of instructions | Each argument of each of the 47 operations with a value that it cannot have | The same text |
| Functions of the game | Each of 4 signatures against scripts that have it, have another one, have code for it, or have none; before and after linking; added twice | The same text, and the same function is used afterwards |
| Questions by name | All 10,271 scripts of the owner, all names in each and some that are not there | 6,949,046 answers about variables, properties, functions, states, flags and members, all the same |

## What is there now

- `class/layout.rs`: groups of properties and the order of members, without what a script says twice. `About::property_groups` puts those of parents together, for the console.
- `class/warning.rs`: eight warnings. The class can be used all the same.
- `class/file.rs`: `read_script` reads a file, and says in the words of the original why it is none. `f4_formats` only knows at which byte something else began, so a refused file is gone through a second time.
- `class/natives.rs`: functions of the game against the scripts that declare them.
- `class/about.rs`: questions about a class or struct by name.

## Found in the original, and done the same

- **A function of the game also takes the place of one that a script has code for**, if the signature is the same. Extenders of scripts rely on that if only their plugin is there, or an old script. Before, the port ran the code.
- **A function that the script does not declare is not added to the class.** The log says so, and calls of it fail.
- A class that has functions of the game is known, so a script that only names it does not link it any more.
- A function can belong to the game without a state and to the script in a state. The port refused such classes. **Fixed.**
- A broken property is still there for groups, and is not reported as missing. **Fixed.**
- Groups keep their flags only if those of parents come first.
- If a file ends between two names, the original goes on with what comes next, and says something about that.

## Decisions, with reasons

- **The port always looks at what a script says about its source.** The original does so only with `bLoadDebugInformation=1` in `[Papyrus]`, which is off. The port uses the lines in its log anyway. So warnings about groups and orders can be in the log here and not in the original's.
- **Comments for the editor are left out** (`GetDocString`): the game never loads them.
- **Variables stay in the order of the file.** The original sorts them by name.
- **Members without an order** come as they are in the file. In the original that depends on where their names are in memory. Eight of the owner's 130 structs have none.

## Not done, and not tested

- **The machine does not say yet why a file was refused.** `Surroundings::script` gives a script or nothing, so the log says "missing file?". Whoever writes the game's side uses `read_script` and logs the problem. Better: the trait returns a `Result`. It belongs to no running task, and a change now would break three of them.
- **Nobody calls `Machine::expect_native` yet.** `Natives` cannot list its functions, and `native.rs` belongs to `2-script-bridge`. Whoever fills the table for the game should call it for each function.
- Functions of the game in a state: `Natives` has none, and the game adds none in the files that were read.
- Once it is bound, the original asks the function of the game for its flags, and not the script. The port keeps those of the script. Nothing asks for them yet.
- **Files that only the port refuses**: with the number of a name that is not there, a wrong size, bytes behind the end, or a version from 3.0 to 3.8. This is from `f4_formats::script` and older than this slice. No compiler for the game writes them. Whether it should be as lenient as the game is a question for the owner.
- One changed byte was left out: a property whose variable has an empty name crashes the original.
- Real plugins of F4SE: none is there. Their functions are made up.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A property of a script whose variable has an empty name | Crashes | The class is refused, as for any variable that does not exist | Nobody: no compiler writes it | None against the game |
| Warnings about groups of properties and the order of structs | Only in the log with `bLoadDebugInformation=1` | Always in the log | Who reads the log | `groups_and_orders_are_checked_the_same` in `crates/f4-oracle/tests/script_linking/layouts.rs` |
| Compiled scripts of versions 3.0 to 3.8, or with bytes that mean nothing | Reads them | Refuses them | Nobody: no compiler for the game writes them | `files_that_are_no_scripts` in `crates/f4-script/src/class/tests.rs` |

## Tests

`crates/f4-oracle/tests/script_linking.rs` and the folder beside it: 10 tests, of which 4 need the archives with scripts (`base` and `dlc`). Each ends in 5 seconds in debug. `crates/f4-script/src/class/tests.rs` has 5 that CI runs.

**Planted errors:** 18, one at a time. 15 were found at once. 2 were missed, and the tests find them now: members without an order that come first, and variables of a parent that cannot be used. 1 changes nothing: the same name always has the same spelling.

## Ledger

263 rows of `bsscript` went from `todo` to `ported` (98), `generated` (47), `crate` (28) and `dropped` (90), with `cargo xtask mark -`. They can be read from the ledger: all rows that this pull request changes. Of the `generated` rows, 30 of 47 were read in full, and all others by name and callers, as the `crate` rows.

**19 rows of these files stay `todo`:**

| Rows | Why |
|---|---|
| 0x14278b1b0, 0x14278bca0, 0x14278bfd0, 0x14278d630, 0x14278dc00, 0x14278dd80, 0x14278f3c0, 0x14278f470, 0x14278f5f0, 0x14278f680, 0x14278f780, 0x14278f8e0, 0x14278f8f0, 0x14278fa80, 0x14278fb40, 0x1427938e0, 0x142793bc0 | They take a linked function apart to write it into a save. `2-script-saves` does that in `machine/saved/function.rs` |
| 0x142712790 | A loop over variables that only saves and the console use |
| 0x14274b100 | The check of arguments in a call. The map has it in slice 3 |

## Slices that should follow

1. `Surroundings::script` returns why a file is none, and the log says it.
2. The table of the game's functions tells the machine about each (`expect_native`), once `2-script-bridge` is merged.
3. The console command `PrintPapyrusObject` with `About::property_groups`, and conditions that look at variables with the flag `Conditional`.
