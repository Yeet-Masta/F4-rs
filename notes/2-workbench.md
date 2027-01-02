# 2-workbench: parts of things in the world, and what workbenches do

Needs `2-train11`, which has `2-weapons-made`, `2-extra-data`, `2-save-forms`, `2-inventory` and `2-crafting`. It is merged into this branch.

No dependency is new.

## Changes that others meet

| What | Was | Is | Who |
|---|---|---|---|
| The labels that a part needs on the thing that it is for | `Part::associations` | `Part::needed_labels` | `2-after-reading` uses the old name |
| The labels that a part gives to what it is on | `Part::fits` | `Part::labels` | The same |
| A name that parts make | `NameSource::Written` | `NameSource::OfParts` | Whoever matches `NameSource` |
| `ChangedName::flags` in saves | Nothing was known about them | `ChangedName::IS_WRITTEN` is the lowest bit | - |
| `Assembly::detach` | Gives nothing | Says whether the part was there, and `Assembly::ANY_PLACE` stands for any place | - |
| Saved parts as an `Assembly` and back | Private in `f4_gameplay::saved` | `f4_world::saved::{assembly, saved_mods}` | - |

Files outside of the brief, where the change was needed for these: `f4-save/src/extra.rs`, `f4-world/src/{extra,item,saved,cells/kept}.rs`, `f4-world/src/saved/{extra,order}.rs`, `f4-gameplay/src/crafting*`, `f4-gameplay/src/inventory*`, `f4-gameplay/src/saved/inventory.rs`, and the names of fields in the tests `crafting` and `record_values`.

## Result

| What | How it was compared | Result |
|---|---|---|
| Parts of what comes into the world, its name, and how good it is as a loose part | `CreateInstanceDataForReference` and `CalcLooseModRank`, with the same dice: 6,000 of the owner's weapons, armor and loose parts, at seven levels, with and without the conditions of a leveled list | The same. 1,675 have parts, 1,323 a name from them |
| The six functions for scripts that change parts | The functions of the game themselves: 700 people with up to four stacks and a thing beside them, 8 calls each, also with parts that do not fit, without a part, with any place, and on things that are worn and cannot be taken off | The same answers, parts, names, stacks, complaints, and the same put on again |
| Which places for parts a workbench shows, and their order | `UIUtils::ShouldShowModSlot` and the search in the sorted list: 600 things with up to four parts | The same, 2,089 places |
| Putting a part on | `ExamineMenu::BuildConfirmed`: up to 3,000 rounds with one to three containers | The same things are taken, in the same order from the same containers, the same is left over, comes off, is worn and a favorite, and gives the same experience |
| Cooking, and taking things apart | `CookingMenu::BuildConfirmed` and `ExamineMenu::ScrapCurrentItem`: 1,000 and 600 rounds | The same |
| Repairing | `PowerArmorModMenu::BuildConfirmed`: 1,000 rounds | The same |
| Everything with parts in the owner's four saves | Read, taken over, and written | The same bytes: 1,212 things that lie around and 8,422 that somebody carries, with 33,863 parts |

In these tests, the game reads and links the owner's records itself. The test decides which conditions are true, what magic costs, and what comes from Flash. What shows, plays and tells something is replaced, and writes down what it is asked.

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

## Decisions, with reasons

- **The name from the parts is kept with the thing**, as in the original and in saves, and not calculated each time: it stays when all parts are taken off at once, and a save has it.
- **The instance data is not kept.** `MadeWeapon` and `MadeArmor` calculate it. So numbers change at once where the original waits until something is loaded again.
- **Whether a part is on already is asked in `build`.** The Flash file of the menu asks this, and without it one would pay for nothing.
- **What was done is a result, and not a call to others**, so that the rules know nothing of menus, sounds, experience and 3D.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A script puts the first part on something | Does not write which template the parts are from, so it is what was in the memory, and may add the changes of some template | From none | Players, by chance: wrong numbers after a script | `scripts_change_the_same_parts` |
| A script changes the parts of something in the world | The save does not have it if nothing else about the thing changed | The save has it | Mods that do this | `scripts_change_what_lies_around` |
| A script uses an item that is not there any more | Crashes | Nothing happens, and it counts as done | Mods | `scripts_change_one_of_a_stack` |
| A script complains about an item | Writes the name that it had in the editor, which the game does not know, so it is empty | Writes the title | Authors of mods | - |
| `RemoveAllMods` on something in the world | The numbers stay as they were with the parts until it is loaded again | They change at once | Mods | - |
| Which places a workbench shows | The answer is that of the last recipe looked at if none fits, which is always no | Just no | Nobody | `the_same_places_are_shown` |

Found and not changed, for the owner to decide:

- **Loose parts only show a place if they come first** in the list of the containers, and the list has them at the end. So a place for which there are only loose parts is mostly not shown. Only recipes count for it then.
- **When a save is loaded**, the original takes off parts that do not fit to the base of who *carries* the thing, and not to that of the thing. That is skipped for people. For things in containers it may take parts off. This is not ported: the saves of the owner keep all parts here.
- Who wears one of a kind and lets a script change another one of it puts the first one on again.
