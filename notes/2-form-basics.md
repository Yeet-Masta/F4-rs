# 2-form-basics: what every form has (W6)

**One dependency is new for a crate:** `f4-forms` uses `bitflags`, which `HANDOFF.md` section 4 names and other crates use already. `Cargo.lock` changed by that one line. Shared types are not changed.

The test is a folder, `crates/f4-oracle/tests/form_basics/`, and not one file. It runs with `--test form_basics`. Outside the paths of the brief there are only the lines `mod …` in `form.rs`, `list.rs`, `keyword.rs` and `equipment.rs`.

## What is there

All of it is in `f4_forms`. Most questions are asked of `Forms` with the number of a form, whatever its type is.

- **Numbers** (`form/find.rs`, `form/made.rs`): which plugin a form is from, whether the game made it, whether it is built in. `Forms::find` takes what a player or a mod writes: a name, a number, or `plugin|number`. `MadeNumbers` gives numbers to forms that the game makes while it runs, takes back those of forms that are gone, and keeps those that a save still needs.
- **Flags** (`form/flags.rs`): `FormFlags` with a name for each that the game sets by itself, which of them go into a save, and which come back from it. `GameFlags` are those that only a save has.
- **Plugins of a form** (`form/sources.rs`): `Sources` keeps which plugins change it. A master takes the place of all plugins that are none.
- **Parts of forms** (`form/parts.rs`): `Forms::parts` gives the title, keywords, model, what breaks, sounds, slot and object in menus of any form. `Forms::title` knows that water takes the name of its kind. `pick_up_sound` and `put_down_sound` know the usual ones.
- **Size and markers** (`form/bounds.rs`, `form/marker.rs`), and the **names of files** that come from others (`form/file_names.rs`).
- **Keywords** (`keyword/usual.rs`, `keyword/call.rs`): whether something has one, with the usual one of its type, and keywords that move a node of a model.
- **Lists**: objects that the code asks for by four letters (`Forms::needed`), what containers hold and weigh, what can be carried, what factions think of each other, packages and animations, and spells that somebody learns.
- **What is worn** (`equipment/slots.rs`): slots that an object takes, parts of the body that it covers, and how armor looks on the ground.

Names, descriptions and their language were there already (`Field::translated`, `Field::description`, `f4_formats` for the files of texts). They are marked with the tests that compare them.

## Ledger

Of the 568 open rows of slices 2 and 3, 482 are closed: 157 ported, 129 generated, 196 dropped. `cargo xtask mark -` got one file with a line for each Rust path or reason. Five that describe things were opened again after that, as the owner wants the tools for developers. Two are about the confidence of people, whose odds `f4_ai` has from `2-combat-frame`; only the comparison with the game was missing. Eight of the ported ones have `untested:` with the reason. Seven of these read texts from the files of a plugin, which the game of the test does not open; the eighth only calls a function that is tested.

86 rows stay `todo`. None of them is about forms alone:

| Rows | What it is | Slice that should take it |
|---|---|---|
| 25 | Keeps references in memory while something needs them, and lets them go (`BGSDynamicPersistenceManager`) | new: "References that stay", in `f4-world` |
| 16 | What breaks: health, stages, explosions, and the parts of the model that fly away | new: "Things that break" |
| 9 | Models of objects: clone, replace, show a marker | the scene, `f4-scene` |
| 8 | Other materials for a model | the scene, `f4-scene` |
| 7 | Plants without their fruit, as the scene shows them | the scene, `f4-scene` |
| 6 | Nodes that a keyword moves to another place (`ModelCall` says which) | weapons in the hand |
| 7 | Forms that scripts add to lists | `2-script-classes` has it in its pull request (`AddedForms`) |
| 5 | Describe forms and tasks, and name the build | tools for developers |
| 1 | Value of a variable in a text | calendar and variables |
| 1 | The type of form that the console's words name | console |
| 1 | Copies a form while the game runs | whoever first needs one; `MadeNumbers` gives it its number |

## What comes in as plain data

| What | From whom |
|---|---|
| `MadeNumbers::take(is_used)` | whoever keeps forms that were made, such as `f4_gameplay::inventory` |
| `Sources::add(plugin, is_master)` | the load order |
| `Contents::weight(forms, weight_of)` | inventories, which know what was done to an object |
| `IdleAnimations::playable(can_play)` | conditions of animations, in `f4-ai` |
| `FormFlags::switch` and `load` with `has_model` | whether the form is an object that can lie in the world |
| `instead` at keywords and slots | what parts do to one object (`f4_forms::instance`) |

Nothing is called by the running game yet, except by what uses `f4_forms` already.

## Proof

Profiles: `exe`, `plugins`, `base`; `pdb` only to read. The tests let the game read records of `Fallout4.esm` with its own `Load`, and ask its functions and ours the same. 60 forms of each type are taken, and all forms with `F4_ALL_FORMS=1`. All 25 tests together take about 3 s in debug.

| Tests | What they compare |
|---|---|
| `flags::` (3) | 21 functions that set a flag, for random flags; what a save changes |
| `numbers::` (3) | questions about numbers; thousands of random steps of taking, releasing and reserving; finding forms by text |
| `sources::` (1) | random plugins that change a form, masters or not |
| `objects::` (3) | sizes, also of boxes too large for their numbers; markers; names of files |
| `shared::` (2) | parts, titles and sounds of forms of all types but those below |
| `keywords::` (3) | keywords of each form, their kinds, and 3,000 made-up names that move nodes |
| `lists::` (8) | containers, what can be carried, reactions, packages, animations, spells, the odds at which people flee |
| `worn::` (2) | slots, also of a weapon that was changed; covered places; models of armor |

In `f4-forms`, unit tests without the game are beside the code.

**Planted errors:** 65 different ones, one at a time, in all 19 new files and in the odds of fleeing. 58 were found at first. For six more the tests were made sharper, and they are found now: the number of markers of rooms, letters of another case in the name of a marker's model, a keyword of another kind with the name of a moving one, an object that a list names and nobody has, the slot of a changed weapon, and a slot that is missing. One is not found, as it changes nothing that one can see: a number in a text that is too large becomes none at once, and not the largest number, which no form has.

### Not tested

- Parts of races, regions, animations (`IDLE`), camera paths, image spaces and their changes, topics and their answers. The game's function for reading these needs more of the game than a test has. What we say for them is what their records have, which `record_values` compares.
- Models of people, which come from their race and looks.
- Descriptions and names from files of texts inside the game. Our reader of these files has tests of its own (`translations`).
- The profile `meshes` was not there, so `impacts` and `limbs` were not run.

## What the comparison found

- The name of the material for a size, such as `rock.nif.1.00Dm`, has no second point in front of the letters. It is the original's slip and is kept.
- The size of a box larger than 32,767 is wrong in the original, and is kept.
- The game's list of needed objects has places for a keyword of each type of item (`TKWP` and others). `Fallout4.esm` leaves all of them empty, so the tests fill them.
- The game collects all keywords of an object without those that its parts gave it, other than when it asks for a single one. Nothing calls the function for that, so `Forms::keywords` has only the other way.
- A text that is missing in the files of texts is `LOOKUP FAILED!` in the original, and empty here. That was so before this task. It is for the owner to say whether it should be a row in `CHANGES.md`.
- The stand-in for `strtoul` in `f4-oracle/src/imports.rs` answers with the largest number for a negative one, which Windows does not. Only text like `-1` as the number of a form shows it. A unit test has the right answer.

## For others

- `f4_gameplay::crafting` has a `title_of` of its own, and several places look up needed objects by hand. `Forms::title` and `Forms::needed` do the same. They were not changed, as they belong to others.
- No rows for `CHANGES.md`.

## Commands

```bash
cargo test --workspace --test form_basics -- --include-ignored
F4_ALL_FORMS=1 cargo test --workspace --test form_basics -- --include-ignored
cargo xtask mark - < marks.tsv
```
