# 2-workbench: parts of things in the world, and what workbenches do

Needs `2-train11`, which has `2-weapons-made`, `2-extra-data`, `2-save-forms`, `2-inventory` and `2-crafting`. That is in `main` now.

No dependency is new.

## Changes that others meet

| What | Was | Is | Who |
|---|---|---|---|
| The labels that a part needs on the thing that it is for | `Part::associations` | `Part::needed_labels` | `2-after-reading` uses the old name |
| The labels that a part gives to what it is on | `Part::fits` | `Part::labels` | The same |
| A name that parts make | `NameSource::Written` | `NameSource::OfParts` | Whoever matches `NameSource` |
| `ChangedName::flags` in saves | Nothing was known about them | `ChangedName::IS_WRITTEN` is the lowest bit | - |
| `Assembly::detach` | Gives nothing | Says whether the part was there, and `Assembly::ANY_PLACE` stands for any place | - |
| The trait `inventory::moving::Supply` | `assemble` and `draw` | Also `rank`, for loose parts from leveled lists. It gives 1 for who does not write it; `Dice` has the rules | - |
| Saved parts as an `Assembly` and back | Private in `f4_gameplay::saved` | `f4_world::saved::{assembly, saved_mods}` | - |

Files outside of the brief, where the change was needed for these: `f4-save/src/extra.rs`, `f4-world/src/{extra,item,saved,cells/kept}.rs`, `f4-world/src/saved/{extra,order}.rs`, `f4-gameplay/src/crafting*`, `f4-gameplay/src/inventory*`, `f4-gameplay/src/saved/inventory.rs`, the names of fields in the tests `crafting` and `record_values`, a kind of extra data more in the test `save_load`, and instance data beside parts in the test `inventories`.

## Result

| What | How it was compared | Result |
|---|---|---|
| Parts of what comes into the world, its name, and how good it is as a loose part | `CreateInstanceDataForReference` and `CalcLooseModRank`, with the same dice: 6,000 of the owner's weapons, armor and loose parts, at seven levels, with and without the conditions of a leveled list | The same. 1,675 have parts, 1,323 a name from them |
| Loose parts from leveled lists | `AddCalcedObjectToInventoryFunctor`, with the same dice: 1,000 times | As good, in all four ranks |
| The six functions for scripts that change parts | The functions of the game themselves: 700 people with up to four stacks and a thing beside them, 8 calls each, also with parts that do not fit, without a part, with any place, and on things that are worn and cannot be taken off | The same answers, parts, names, stacks, complaints, and the same put on again |
| Which places for parts a workbench shows, and their order | `UIUtils::ShouldShowModSlot` and the search in the sorted list: 600 things with up to four parts. In a third of the rounds no condition is true, and in a third another list of the owner says the order | The same, 2,155 places |
| Putting a part on | `ExamineMenu::BuildConfirmed`: up to 3,000 rounds with one to three containers, and naming one of the things | The same things are taken, in the same order from the same containers, the same is left over, comes off, is worn and a favorite, and gives the same experience |
| Cooking, and taking things apart | `CookingMenu::BuildConfirmed` and `ExamineMenu::ScrapCurrentItem`: 1,000 and 600 rounds | The same |
| Repairing | `PowerArmorModMenu::BuildConfirmed`: 1,000 rounds with things that a recipe makes | The same |
| Everything with parts in the owner's four saves | Read, taken over, and written | The same bytes: 1,212 things that lie around and 8,422 that somebody carries, with 33,863 parts |

In these tests, the game reads and links the owner's records itself. The test decides which conditions are true, what magic costs, and what comes from Flash. What shows, plays and tells something is replaced, and writes down what it is asked. Two tests only do a third of their rounds, unless `F4_ALL_ROUNDS` is set; the numbers are with it. Each third part is marked as one that stands for none, as the owner has few of them where that decides something.

## Where things are

- **`f4_world::assembly`**: `References::{assembly, assemble, attach_part, detach_part, detach_all_parts, rank_loose_part}` for things in the world. `Item::name_after_parts` names a thing after its parts, unless somebody wrote a name or a quest gave one.
- **`f4_gameplay::workbench`**: a `Workbench` has the player and the containers. `build`, `cook`, `repair` and `take_apart` do everything that `BuildConfirmed` does without showing it. They give a `Built` with what others have to hear. `crafting` still says what is offered.
- **`workbench::places`**: which places are shown, and which things are pieces of power armor.
- **`workbench::changing` and `scripts`**: what scripts do to what somebody carries, and the functions for them.

## What comes in from outside, and who has to call this

Nothing calls this in the running game yet. These are small, but they are in files of others:

| What | Who |
|---|---|
| After a cell was loaded, for each reference that came: `assemble`, then `rank_loose_part` with the level of the place, and only then what the save says. The original does this in `InitItemImpl` and with the level of the encounter zone. `Engine` has no dice for it yet | The loader in `f4-game` |
| `workbench::scripts::add_to`, with the trait `Tinkering`: the inventory of somebody, wearing something anew, showing something anew | Where the other functions for scripts are registered |
| `Workbench`: which containers belong to it, and which gets what is left over. `Bench::new` and `Workbench` describe both | Furniture and settlements |
| `Built::worth` for `progress::Deed::Making`, and for `statistics::Event::ItemCrafted`; `Built::event` for scripts; `Built::is_worn` for the 3D | The menu |
| A piece of power armor that is on a frame: the frame has the same piece. `repair` is for the one of the player, and the frame's has to be healed too | The same |

## Found about stacks

Two rules of `f4_gameplay::inventory::stack` changed, as the game compares more than was known:

- Things with an empty list of parts and no template are never like those with parts or a template. The game compares whether there is calculated instance data beside the list. It matters for parts that only are collections, and in menus for templates. The test `inventories` did not have that data, which the game always has. It has it now, and would fail without the rule.
- A name that somebody wrote and the same name from parts are the same. Only the text is compared.

## Decisions, with reasons

- **The name from the parts is kept with the thing**, as in the original and in saves, and not calculated each time: it stays when all parts are taken off at once, and a save has it.
- **The instance data is not kept.** `MadeWeapon` and `MadeArmor` calculate it. So numbers change at once where the original waits until something is loaded again.
- **Whether a part is on already is asked in `build`.** The Flash file of the menu asks this, and without it one would pay for nothing.
- **What was done is a result, and not a call to others**, so that the rules know nothing of menus, sounds, experience and 3D.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A script puts the first part on something | Does not write which template the parts are from, so it is what was in the memory, and may add the changes of some template | From none | Players, by chance: wrong numbers after a script | `scripts_change_the_same_parts` |
| A script changes the parts of something in the world | The save does not have it if nothing else about the thing changed | The save has it | Mods that do this | `parts_come_and_go` |
| A script uses an item that is not there any more | Crashes | Nothing happens, and it counts as done | Mods | `scripts_change_one_of_a_stack` |
| A script complains about an item | Writes the name that it had in the editor, which the game does not know, so it is empty | Writes the title | Authors of mods | - |
| `RemoveAllMods` on something in the world | The numbers stay as they were with the parts until it is loaded again | They change at once | Mods | - |
| Which places a workbench shows | The answer is that of the last recipe looked at if none fits, which is always no | Just no | Nobody | `the_same_places_are_shown` |

Found and not changed, for the owner to decide:

- **Loose parts only show a place if they come first** in the list of the containers, and the list has them at the end. So a place for which there are only loose parts is mostly not shown. Only recipes count for it then.
- **When a save is loaded**, the original takes off parts that do not fit to the base of who *carries* the thing, and not to that of the thing. That is skipped for people. For things in containers it may take parts off. This is not ported: the saves of the owner keep all parts here.
- Who wears one of a kind and lets a script change another one of it puts the first one on again.

## Repaired in `f4-forms`

What `2-weapons-made` lists under "For those who own the types": the two fields of `Part` whose names said the wrong thing, and the comments of `NamingRules::object_type`, `Attachment::index` and `Equipment::properties`. The flag for keywords that only count if something names them was there twice, and is `Keyword::IS_RESTRICTED` now.

## Not tested

- `ShownForms::is_power_armor`, which was only read in the C++.
- Who repairs: which recipe is taken, and whether the menu offers it. The test asks the game's parts of that one by one.
- Whether a part is on already in `Workbench::build`: a plain test. The original leaves this to its Flash file.
- Parts that are off for now (`Attached::is_disabled`) do not come up in the tests against the game but in saves.
- Everything with more than one person, the running game, and plugins of mods. Nothing calls this in the game yet.

## Planted errors

29 were planted, one at a time, each against all tests of `workbench`:

- 24 were found at once.
- Three were found after the tests were made better: parts that stand for none, the order of places that the list does not have, and naming a whole stack.
- One showed a rule that changes nothing: the original makes a level negative that is above 32,767, and both are far above every rank. The rule is gone.
- One is not found here, as nothing in the owner's saves has it: how good a loose part is that lies around. `extra_data_changes_as_in_the_game` and `extra_data_has_its_meaning_in_the_world` have it now, and both find the error.

Before that, the tests found five errors of mine, which the commit "Compare workbenches and scripts about parts with the game" names.

## Slices that should follow

- **Wiring**: what the table above asks of the loader, the registration of functions for scripts, and furniture.
- **Robots**: `RobotModMenu` and scripts for `BuildABot`, with parts on people: `Buildable` and `MadePerson` know them.
- **Power armor at its station**: pieces move between the frame and the player (`PowerArmorModMenu::{EquipSelectedItem, UnequipSelectedItem, AddTemporaryItemsToPlayer}`).
- **Parts that come off with limbs**: `RemoveModsOnLimb`.
- **The menus** `workbench` and `weapon-bench`, which show all this.

## Ledger

43 rows are `ported`. This was given to `cargo xtask mark -`:

```text
ported	f4_world::assembly::References::assemble crates/f4-oracle/tests/workbench.rs::things_come_into_the_world_with_the_same_parts	0x140051700
ported	f4_world::assembly::References::rank_loose_part crates/f4-oracle/tests/workbench.rs::things_come_into_the_world_with_the_same_parts	0x1404804a0 0x140089630
ported	f4_world::assembly::Item::name_after_parts crates/f4-oracle/tests/workbench.rs::things_come_into_the_world_with_the_same_parts	0x140089dc0 0x14008a260
ported	f4_forms::naming::Assembly::name_for crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14003dba0
ported	f4_world::assembly::References::attach_part crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14003ca50
ported	f4_forms::instance::Assembly::attach crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14003c3b0
ported	f4_gameplay::workbench::changing::Particulars::change_parts crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x1401a8280 0x14003b9a0
ported	f4_gameplay::workbench::scripts::change_only_item crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x1414038b0
ported	f4_gameplay::workbench::scripts::change_item crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x141403a70
ported	f4_gameplay::workbench::scripts::finish crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x141403730
ported	f4_gameplay::workbench::scripts::attach_mod crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x141403b10
ported	f4_gameplay::workbench::scripts::attach_mod_to_inventory_item crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x141403bf0
ported	f4_gameplay::workbench::scripts::remove_all_mods crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14140d900
ported	f4_gameplay::workbench::scripts::remove_all_mods_from_inventory_item crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14140d990
ported	f4_gameplay::workbench::scripts::remove_mod crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14140d9c0
ported	f4_gameplay::workbench::scripts::remove_mod_from_inventory_item crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x14140db60
ported	f4_gameplay::workbench::changing::Inventory::find_unique crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x1403fb460 0x1401ac880
ported	f4_gameplay::inventory::Inventory::change_one crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x1403fb430 0x1401ac7f0
ported	f4_gameplay::inventory::stack::has_same_name crates/f4-oracle/tests/workbench.rs::scripts_change_the_same_parts	0x1400c1590
ported	f4_gameplay::workbench::places::Subject::shows crates/f4-oracle/tests/workbench.rs::the_same_places_are_shown	0x1412c1ce0
ported	f4_gameplay::workbench::places::Subject::shows untested: the menu asks 0x1412c1ce0 for what is selected, which the test does itself	0x140b213c0
ported	f4_gameplay::workbench::places::Subject::has_loose_part crates/f4-oracle/tests/workbench.rs::the_same_places_are_shown	0x1412c2580 0x1412c2850
ported	f4_gameplay::workbench::places::Subject::has_recipe crates/f4-oracle/tests/workbench.rs::the_same_places_are_shown	0x1412c26b0
ported	f4_gameplay::workbench::places::insertion_place crates/f4-oracle/tests/workbench.rs::the_same_places_are_shown	0x140b2a640
ported	f4_gameplay::workbench::places::Subject::places untested: the test does what it does, with the functions that it calls	0x140b2c3f0
ported	f4_gameplay::workbench::Workbench::build crates/f4-oracle/tests/workbench.rs::parts_are_built_the_same	0x140b19c80
ported	f4_gameplay::workbench::Workbench::pay crates/f4-oracle/tests/workbench.rs::parts_are_built_the_same	0x140b1ec30
ported	f4_gameplay::workbench::Inventory::rename crates/f4-oracle/tests/workbench.rs::parts_are_built_the_same	0x140b1d8e0 0x1401a81b0
ported	f4_gameplay::workbench::Workbench::cook crates/f4-oracle/tests/workbench.rs::food_is_cooked_and_things_are_taken_apart_the_same	0x140b10dc0
ported	f4_gameplay::workbench::Workbench::take_apart crates/f4-oracle/tests/workbench.rs::food_is_cooked_and_things_are_taken_apart_the_same	0x140b19080
ported	f4_gameplay::workbench::Workbench::repair crates/f4-oracle/tests/workbench.rs::damaged_things_are_repaired_the_same	0x140ba2fc0 0x1401a8160
ported	f4_gameplay::workbench::Workbench::repair untested: looks for the recipe and asks whether it can be done, which the test does itself	0x140ba36d0 0x140ba33e0
ported	f4_gameplay::inventory::moving::Inventory::receive_drawn crates/f4-oracle/tests/workbench.rs::lists_give_the_same_loose_parts	0x1404279d0
ported	f4_world::saved::extra::saved_mods crates/f4-oracle/tests/save_load.rs::inventories_go_into_the_game_and_back	0x14003da00
```
