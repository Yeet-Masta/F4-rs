# 2-script-bridge: what a call hands over

No new dependency. This is slice 1 of `notes/2-map-script.md`.

Files outside of the brief that changed, each by a few lines: `crates/f4-script/src/surroundings.rs`, `lib.rs`, `machine/calls.rs`, `machine/convert.rs` and `tests/made_up_class.rs`; `crates/f4-oracle/tests/script_machine/outside.rs` and `original.rs` (two items are `pub` now). The test is a folder, `crates/f4-oracle/tests/script_natives/`.

There is no profile `scripts`. The scripts of the game without its add-ons are in `Fallout4 - Misc.ba2`, which is in `base`.

## What is there

**What a function takes and gives** (`f4_script::value`, with a table at its top):

| In Rust | Scripts see | What is special |
|---|---|---|
| `u32` | `int` | 0 for a negative number. As an answer, a number that is too high becomes negative |
| `Option<Object<K>>` | `K` | Nothing if the thing is no `K`, or gone. An item in an inventory arrives as the reference that it was, if the game still has that |
| `Option<ReferenceOrItem>` | `ObjectReference` | In the world, or carried by somebody, with the reference that it was. A reference that somebody carries arrives as an item |
| `Option<FormOrItem>` | `Form` | The same, for forms |
| `Option<Scripted>` | `ScriptObject` | The script itself: its class, and what it is on. Nobody looks whether that is still there |
| `Vec<T>` | `T[]` | `None` is an empty list on the way in, and **an empty list is `None` on the way out** |

**What a method is called on** is a `Receiver`: `Object<K>`, `ReferenceOrItem` or `Scripted`. If it is not there, the method is not called, and the log says what the original's does.

**What the world has to say** are three new functions of `Surroundings`: `is_there`, `reference_of` (an item) and `item_of` (a reference). They have defaults, so that nothing that other tasks write stops compiling. **Whoever implements `Surroundings` for `Engine` has to write all three**, or functions get things that are gone.

`Native::readings` and `Native::receiver` say how a function reads what it gets. Scripts cannot tell `u32` from `i32`, so the types that scripts see are not enough to find a wrong signature.

## For whoever writes functions

- A file for a class looks like `crates/f4-oracle/tests/script_natives/example.rs`: all six functions of `RefCollectionAlias`, on a list in a made-up world.
- This writes all 876 functions of the game into a file, one line each, as Rust would declare them:

```text
F4_NATIVES=$PWD/private/work/natives.txt cargo test --workspace --test script_natives the_game_has -- --include-ignored

ObjectReference.AddItem(Object<ObjectReference>, Option<FormOrItem>, u32, bool) -> Option<Waiting<()>> at once
```

  It is the game's: keep it in `private/`.
- `Signature::fits` compares a function of the port with the executable. `a_class_fits_the_game` does so for the example. `f4_gameplay::scripts` has no function that adds all its classes yet. Whoever writes it (`2-script-classes` owns `scripts.rs`) should let that test go through all of them: a line that adds them to `natives`, and `functions` that are in it.
- "at once" is `immediate`, which 159 functions are. 55 take time.

## Proof

Oracle C1, profiles `exe` and `base`. The game's own `BindEverythingToScript` registers all its functions with the game's own machine, and its `BindNativeMethod` checks each against the game's script. Then a trap takes the place of each function. It sees registers and stack as the processor has them, and gives back what the test wants.

| Test | What it compares |
|---|---|
| `the_same_arrives_and_comes_back` | Each of the 876 functions 40 times, and once to learn how it reads: 35,916 calls with random numbers, texts, lists, and 179 handles of every kind. 11,049 calls were on something that is gone or of another kind: neither calls the function. Answers that are things go through the port's machine |
| `every_thing_arrives_the_same` | Every one of the 179 handles, for each class and way to read it (68): 23,000 calls more |
| `the_game_has_these_functions` | 876 functions; how many read in which way; five signatures that are known from names of templates in the program database |
| `a_class_fits_the_game`, `scripts_call_a_class` | The example: same signatures, and calls by the port's machine with the script of the game |
| `items_become_values` | `CreateVarFromValue` for a `FormOrInventoryObj` and a `RefrOrInventoryObj` |
| `the_same_script_comes_back` | `CastAs`, the only function that gives a script itself |

All results are equal. Without the game: one new test in `crates/f4-script/tests/made_up_class.rs`, and more cases in another.

What is made up: a form of each of 159 kinds, three aliases, an effect, a layer of controls, an item with its reference and one without. The lookups of these are stand-ins (16 functions). What a handle means is decided by the game's own `HandlePolicy`: `HandleIsType`, `IsHandleLoaded`, `GetObjectForHandle`, `GetHandleForObject` and the two for items.

**Found on the way:**

- The map said that a thing of the wrong kind or one that is gone arrives as `None`. That is right, but an item in an inventory is not always `None` for an ordinary parameter, see above.
- The port gave scripts an array without items where the original gives `None`. Scripts can tell them apart. Repaired.
- `Actor.DoCombatSpellApply` takes its spell by reference. For none, the original passes an empty spell of its own. Here it is `None`: whoever ports it has to do nothing then, or what an empty spell does.

**Planted errors:** 18, one at a time. 15 were found at once. Two in how a `FormOrItem` is read were not, as items came up too rarely among random things: `every_thing_arrives_the_same` was added for that and finds both. One is still not found, as nobody can tell: not asking `is_there` about a reference. The game's rules already say of a gone one that it is no `ObjectReference`.

## Decisions

- **The world is asked when the function is called**, and not by each function. So no function can forget it, as in the original.
- **`from_value` gets the world as `&dyn Surroundings`.** `Natives<E>` can still be filled for an `E` without `Surroundings`; only `Native::call` needs it. So functions for `Engine` can be written before it has that.
- **The class of an answer counts** if it extends the one that the function declares. Before, `CastAs` could give another script on the same thing.
- **The line that turns a reference that is carried into an item is in the machine** (`variable_from`), so that it holds for answers, ends of waits and what events say.

## Different from the original

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A script that is on nothing, given to a function that takes a `ScriptObject` | Gets the script | Gets `None`, as a `Value` always is on something | The log says `None` and not that it is unbound. 25 parameters, nearly all of registrations for events | `the_same_arrives_and_comes_back` counts them |

`Value::Object` would need `Option<Handle>` for this. It is a shared type, so it was not changed.

## Not tested, and open

- Forms that are still being loaded. The original gives them to functions that take items and to no others. Here everything is loaded before scripts run.
- **A reference in an inventory that has no number yet.** The original gives it one when it is handed to a script (`GetHandleForObject`). `item_of` only looks. Whoever writes inventories should number things when they are put in.
- An answer of the wrong kind, such as a weapon as an `Actor`. The original makes a script that is on nothing, and the port gives `None`. Its functions cannot do this.
- Results of functions that take time: they end with `None` in the test. The conversion is the same as for others.
- Structs: none of the 876 functions takes or gives one. Lists as arguments are always `Var[]`.
- The running game.

## Ledger

`cargo xtask mark -`, 23 lines with 718 rows of `game-script` and `bsscript`: 699 `ported`, 9 `generated`, 10 `dropped`. They can be read from the ledger: all rows that this pull request changes. The rows are the 727 of the slice, found by the appendix of the map and by name. Nine are those of `BGSGameScriptInventoryObj`, which the map had given to slice 3.

- Constructors of `NativeFunction…` are `into_native`, `MarshallAndDispatch` and `CallStub` are `Native::call`. All 876 functions were called, and so every instance that they use.
- `CreateVarFromValue…` and `BindCObject…` for classes that only events hand over (`BGSProjectile`, `BGSMessage` and a few others) are the same template as those that were compared, with another number for the kind.

Left `todo`, as they belong to others: `NativeFunctionStub` (functions of stacks in a save), `BindNativeFunction` and `TypeTraits<Object>::TypeMatches` (linking), `GameScript::CreateVarFromValue` with a handle (0x14135baf0, story events), and two functions for scripts with a list in their names.

## Slices that should follow

1. Those of part C of the map, which can begin now.
2. `Surroundings` for `Engine`: `is_kind`, `is_there`, `reference_of`, `item_of`, as the game's `HandlePolicy` says. `is_kind` has a few surprises: a `LocationRefType` is a `Keyword`, flora and furniture are an `Activator`, keys are a `MiscObject`.
3. For the skill, in "A function for scripts" of `recipes.md`: name `example.rs`, `F4_NATIVES` and `Signature::fits`.
