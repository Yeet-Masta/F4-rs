# 2-script-classes: small classes that scripts call (S6)

No new dependency. This is slice 16 of `notes/2-map-script.md`.

**Files outside of the brief that changed:**

| File | Change |
|---|---|
| `crates/f4-script/src/surroundings.rs`, `lib.rs`, `class/problem.rs`, `class/link.rs` | `Surroundings::script` gives `Result<Script, NoScript>`. The log says what is wrong with a file |
| `crates/f4-script/src/native.rs`, `machine.rs` | `Natives::iter`, in the order of adding, and `Machine::expect_natives`, which tells the machine of all of them |
| `crates/f4-script/src/class/tests.rs`, `machine/tests.rs`, `tests/*.rs`; `crates/f4-oracle/tests/script_machine/both.rs`, `script_natives/`, `script_linking/`, `statistics.rs` | The new answer of `script`, and three new tests |
| `.claude/skills/rust-port/references/recipes.md` | "A function for scripts" names the example, `F4_NATIVES` and `Signature::fits` |

**For whoever merges:** every implementation of `Surroundings::script` on another branch has to give a `Result`. `.ok_or(NoScript::Missing)` is enough, and `read_script(..)?` gives the reason. That is so for `2-script-frame` (which also changes `scripts.rs`, `native.rs` and `machine.rs`: keep both), `2-script-things`, `2-script-timers` and `2-script-saves`.

## What is there

`f4_gameplay::scripts` has 87 functions of 20 classes, a file for each class: `Activator`, `EncounterZone`, `Form`, `FormList`, `Furniture`, `GlobalVariable`, `InstanceNamingRules`, `Keyword`, `LeveledActor`, `LeveledItem`, `LeveledSpell`, `Math`, `Message`, `MiscObject`, `Package`, `Terminal`, `Topic`, `TopicInfo`, `Utility` and `Weapon`. `add_small_classes` adds all of them. `Perk` has no functions of its own; those about perks belong to `Actor` and `Game`.

`classes.rs` has the types of the classes that functions take and give. Others can add theirs there.

## What is not there yet

It comes in through small traits. Whoever joins it with `Engine` implements them:

| Trait | What it asks for | Who has it, or will |
|---|---|---|
| `Basics` | Forms, and where requests to the machine go | `Engine` |
| `ZonePeople` | Actors who do something, their zone, links and whether they are dead | `2-ai-life`, `2-script-things` |
| `FormFacts` | What a thing in the world is, its keywords, what the player knows, what magic costs | inventories, `2-magic` |
| `ChangingLists` | `AddedForms`, which is here | may move to `f4-forms`; has to be saved |
| `Variables` | `saved::Globals` and the calendar | there |
| `ChangingRules` | `MergedRules`, which is here. `f4_forms::naming` does not look at it yet | has to be saved |
| `StoryTeller` | Takes a `ScriptEvent`, and says later whether a quest began | quests |
| `ChangingLeveledLists` | `f4_forms::added::AddedEntries` | there |
| `Screen` | Texts of messages with their tags, conditions for the player, notices, boxes, help | menus |
| `Pipboy` | Shows a terminal | `2-ui-pipboy` |
| `Talk` | Begins with a branch, and knows what was said | `2-scenes` |
| `TimeAndChance` | Calendar, clock, dice, waiting, settings of the player's files | `2-script-timers`, `2-script-frame`; `f4_platform::settings::current` has the settings |
| `Shooting` | Whether a cell is loaded, in which hand a weapon is, a shot | `2-projectiles` |

## Proof

Oracle C1, profiles `exe` and `base` (plugins of the game without add-ons).

| Test | What it compares |
|---|---|
| `script_classes`: `scripts_change_the_same` | 40 worlds with 1,500 calls each, with random arguments, on forms that the game itself has read from its plugin and on made-up ones. After each call: the answer, the texts in the log, and all that was asked of the world. After each world: lists, leveled lists, variables, rules for names |
| `mathematics_is_the_same` | All 13 functions of `Math`, bit for bit, also with infinity and with what is no number |
| `forms_of_the_game_answer_the_same` | Forms of 122 types: price, keywords, quest, ammo, components. A sample; `F4_ALL_FORMS=1` takes all |
| `buttons_are_counted_the_same` | What a script gets when a button of a box is pressed |
| `texts_for_numbers_are_the_same` | 30,000 texts: whether numbers can go into them |
| `lists_keep_what_their_record_says` | The original's error in `RemoveAddedForm`, and what happens here |
| `script_natives`: `a_class_fits_the_game` | The signature of each function that `add_small_classes` adds. The game's own scripts link with them, and the log stays empty |
| `script_linking`: `functions_are_compared_in_the_same_order` | Two functions of a class that do not fit: the log names them in the same order |

Without the game: two new tests in `f4-script`, five in `f4-gameplay`, and an example.

**What the comparison found here**, all repaired: hidden buttons of a box are a space and still count; `GameTimeToString` counts days from 0; the log says "is not an int".

**Planted errors:** 35 in a first round. 26 were found, nine not: three in lists, two in how numbers are written, and one each in the order of components, the kinds of packages, branches that are already a beginning, and furniture that is a radio. Then the tests got what was missing, and a second round of 12 was found completely. The order of components means nothing, as no record names one twice, so the code for it is gone. One more, the order in which functions are compared, was found by `script_linking`.

## Decisions

- **Settings** go through `change_setting` as a whole, as `f4_platform::settings::current` already knows their types and the texts for the log. The reason is a text, because gameplay does not know the platform.
- **Profiling** of scripts answers as if it were turned off in the settings. The port cannot do it.
- **A width of more than 1,000** in the text of a message counts as 1,000. The original would fill gigabytes.
- **The functions of `Math`** use Rust's sine, cosine and so on. The test gives the original the same ones, so what Microsoft's library gives in the last bit is not compared.

## Rows for CHANGES.md

| What | Original | Here |
|---|---|---|
| `FormList.RemoveAddedForm` | If a list has something from the world in it, it can take out what the record of the list names, or not find what a script added. After the first, `Revert` uses memory of others | What a script added is taken out. The record stays |
| `Topic.Add` | Crashes if the topic is in no branch | Nothing happens |
| `Message.Show` with ten numbers in its text | Shows what happens to be in memory for the tenth | Shows 0 |
| `InstanceNamingRules.MergeWith` with itself | Adds to a list while going through it | Each rule is there twice |
| `AddForm` of leveled lists with more than 255 entries | The count begins at 0 again | They stay |

## Not tested, and not known

- Forms that the game made itself have no type in `Forms`. Leveled lists refuse them, and `GetGoldValue` gives -1.
- The price of a thing in the world that has parts. `Carried::price` is tested for it elsewhere.
- `CallGlobalFunctionNoWait` and `CallGlobalFunction` do not write "Failed to call global function …" if there is no such function, as functions cannot ask the machine. Their two rows stay open. What arguments they hand on was not compared.
- Which changes have to be saved (the original sets flags) was not compared.
- Infinity in the text of a message: Microsoft writes `1.#INF`, this writes `inf`.
- `saves_have_the_same_numbers` in `statistics` needs the owner's saves, which are not in `exe` or `base`, so it did not run. Only `Surroundings::script` changed there.
- `HandPlace::NOWHERE` was not compared with the original's value.
- `CaptureFrameRate` never lets its script go on. That is so in the original.
- `IS_CONSTANT` in `global_variable.rs` is also in `saved::Globals`, where it is private. Whoever owns that file can share it.

## The ledger

112 rows of `ledger/game-script.csv`: 108 `ported`, 2 `generated`, 2 `dropped`, by `cargo xtask mark -` with lines like

```text
ported	f4_gameplay::scripts::weapon::fire crates/f4-oracle/tests/script_classes/main.rs::scripts_change_the_same	0x141446900
ported	f4_gameplay::scripts::weapon::add_to crates/f4-oracle/tests/script_natives/calls.rs::a_class_fits_the_game	0x141446aa0
dropped	does nothing	0x1413a4e40 0x1413b18a0
```

Left open: the 22 bytes long `Bind…TypeToScript`, which are numbers of kinds and belong to `Surroundings` for `Engine`; `BindEverythingToScript`, until all classes are there; and the two rows of `CallGlobalFunction…`.

Rows of other tasks that are done by this too: in `shared-tesforms`, 0x1404b07c0, 0x1404b0880, 0x1404b09c0, 0x1404b09d0, 0x1404b0ac0 and 0x1404b0c70 (lists with what scripts added) are `f4_gameplay::scripts::form_list::AddedForms` with the proof `scripts_change_the_same`, and 0x1404b5cf0 is `f4_gameplay::scripts::message::with_numbers` with `texts_for_numbers_are_the_same`.

## What should follow

1. The traits for `Engine`, after `2-script-frame`: then real scripts can call all of this.
2. `AddedForms` and `MergedRules` in saves, and `MergedRules` in the names of weapons.
3. Slice 22: the classes of magic, sounds and effects, in the same way.
4. A way for a function to ask the machine whether a function exists, for the two open rows.
