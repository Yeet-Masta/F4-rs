# 2-crafting: making things at workbenches

Needs `2-inventory`, which has `2-weapons-made` in it. Neither was in `main` when this was written. Both are merged into this branch: the things come from `Inventory`, and what parts do from `Assembly`.

No dependency is new.

## Result

| What | How it was compared | Result |
|---|---|---|
| What is used up, also as parts of junk | With `ListHasRequiredItems` and `GenerateBestRecipe`: 3,000 rounds. Each has one to three containers with the owner's things, and a recipe of the owner or a made-up list of ingredients, also as a repair | The same things in the same number and order, and the same answer whether there is enough |
| The order in which things are used | With the lists of the game, unsorted and sorted both ways, in the same rounds | The same order |
| What is missing, and what is left over | With `RequiredItemArrayHasItem` and `GiveSpareChangeToPlayer`, in the same rounds | The same |
| Which containers are emptied first | With `RemoveItemFromWorkshopContainers`: 1,000 rounds with one to four containers | The same |
| Cooking and chemistry: recipes, categories, order, perks | With `FindValidRecipesAndCategories` and the rows of its menu: all 15 labels of workbenches in the owner's plugins, 20 times with other conditions true | The same, 5,077 rows |
| Parts for weapons and armor: which, how good, what they take, perks, order | With `BuildPossibleModList`: 600 things with up to five parts. Records made for this test add recipes for no part, ingredients from leveled lists, and labels for better parts | The same, 9,059 rows, of which 5,460 are of a rank above 1 and 5,642 take something from a leveled list |
| Whether a part can be made | With `CheckRequirements`, for the same rows | The same, 3,052 can |
| Putting a part on, and what comes off | With `ApplyChangesFunctor` and the function that gives loose parts back | The same parts with the same ranks |
| What scrapping gives, with perks | With `BuildWeaponScrappingArray`: everything that has a recipe for it, and 600 things with parts | The same |
| What tags mark | With `DoesItemProvideComponentForFavoritedItem`: each seventh kind of junk, after each of 60 changes | The same |
| The worth of recipes, their products, loose parts | All recipes and all junk of the official plugins | The same |

In these tests, the game reads and links the owner's records itself. Whether a condition is true is decided by the test, the same way for both. What gives things to somebody and takes them away is replaced, and writes down what it is asked. Names are made up, as the texts are in other files.

## Where things are

Everything is in `f4_gameplay::crafting`.

- **`Catalog`** is what the plugins say: which part a loose one is, which recipe makes something, which one says what something gives. Make it once for the forms. `BenchForms::find` has the labels for it.
- **`stock`**: `Stock::of` puts all containers together. `choose` says what is used for some `Needs`.
- **`bench`**: `Bench` is what an open menu keeps. `bill` says what is used up and what is left over, and `take_from` takes it.
- **`recipes`**: `Menu::of` has the recipes and categories of a workbench, and `offers` the rows of a category.
- **`parts`**: `Subject::offers` has the rows for a place on a weapon or armor, and `attach` puts one on.
- **`scrap`**: what one weapon or armor gives.
- **`tags`**: what is tagged, what that marks, and what the button for it does.

What a menu does when somebody builds something, in the order of the original:

1. Add what is made, or `attach` the part and give back what came off. Loose parts get the rank in `Particulars::part_rank`.
2. If the part was there as a loose one, take one of that with `take_from`. There is no experience for it.
3. Otherwise `bill`: give what is left over to the container of the workbench, take what is used, and count the experience for `worth` (`progress::experience::Crafting::points`).
4. Call `Bench::refresh`.

## What comes in from outside

| What | As |
|---|---|
| Whether a condition is true | The function `Judge`. `2-ai-package-rules` has the conditions. It has to know the thing on the workbench, as some are about that |
| Labels of a workbench | A list |
| Which containers belong to a workbench | Inventories in their order, which `Bench::new` describes. Finding them is the work of places and settlements |
| What is taken from leveled lists | The trait `Supply` of inventories |
| What perks do to scrap | A function. The game asks about entry point 49 |
| What magic costs | A function |

## Decisions, with reasons

- **Sorting is the original's own**, in `sorting`, and not `sort_by`. Things with the same price change places there, and some comparisons of the menu do not fit together. Both decide what one sees and loses. `sort_by` may even panic for such comparisons.
- **The order of use is a part of `Bench`**, as it is a global variable in the original that is set when a menu opens.
- **Rules only.** Texts, lists for Flash, sounds, models, and choosing junk by hand are the menus' (slices 27 and 28 of `2-map-interface`).
- Experience is not here, since `progress` has it.
- `Needs` knows repairs, as the original's function does. `2-settlements` has the same formula in `RepairCosts::count`, and a function `scrap` for what stands in settlements. That one joins in another order, so both are needed.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A recipe asks for a rank of a perk whose ranks all need the same level | Never ends | The perk counts as the lowest rank | Nobody: it hung | `ranks_count_from_the_perk_with_the_lowest_level` |
| A weapon or armor is in several lists of things that are taken apart | It depends on a hash table which list counts | The first one does. For the official plugins, that is the same | Mods with such lists | `scrap_is_the_same` |

Found and not changed, for the owner to decide, as they are of the level "feel":

- **After something was made once, the dearest junk is used first**, until the menu is opened again. Before that, it is the cheapest. Test: `the_dearest_junk_goes_first_after_something_was_chosen`.
- If a recipe takes some junk as it is and also a component that is in it, the sums are wrong: less is used than needed, or all of that junk counts as taken apart. Of the owner's recipes, one is like that.
- There is room for 65,535 of each thing in the second choice.
- Parts that are there only as loose ones, and not of rank 1, are in the list twice.

## Not tested

- The loose parts that are added behind the sorted ones, and which row has a loose part: read in the C++ and a plain test. The original does this while it makes the rows for Flash.
- `Tags::action` and `Tags::press`, `can_be_scrapped`: plain tests, for the same reason.
- `BuildSharedContainer`: which containers belong to a workbench. Only what is done with their things was compared.
- Robots and power armor have menus of their own, which were not looked at.
- The running game, plugins of mods, and the owner's creations.

## Not done, of the functions that were looked at

These stay `todo`, as only their rules are here: `ExamineMenu::BuildConfirmed`, `ScrapCurrentItem`, `ConsumeSelectedItems`, `UpdateModChoiceList` and `UpdateOptimizedAutoBuildInv`, and the same of `CookingMenu`. `BGSConstructibleObject::InitItemImpl` also marks what can be built, which settlements ask for.

## Found in files of others

- `Held::change_one` in `inventory.rs` is private. Whoever puts a part on something in an inventory needs it, so that one of a stack changes and the others stay.
- `to_whole` is now in `crafting.rs` too. `2-inventory` lists the others: one in `f4-core` is enough.

## Planted errors

32 were planted, one at a time. The tests against the game found 26 at once, one of them as sorting never ended. Of the other six:

- Four were in rules that nothing of the owner reaches: ranks above 1 (two), leveled lists as ingredients, and tags on a component itself. The test makes records for these now, and finds them.
- One was about perks whose ranks all need the same level. The game would never end there, so only a plain test finds it.
- One changed nothing: the original calls two prices equal where one is lower, and its way of sorting treats both answers the same. The code is shorter since.

The plain tests, which CI runs, find 12 of the 32.

## Slices that should follow

- `workbench` and `weapon-bench` (27 and 28 of `2-map-interface`), which show all this.
- Robots (31), with `Subject` and `Offer` for their parts.

## Ledger

55 rows are `ported`. This was given to `cargo xtask mark -`:

```text
ported	f4_gameplay::crafting::stock::Stock::choose crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x1402e81e0
ported	f4_gameplay::crafting::stock::Stock::choose untested: asks whether there is a list and then does the same as 0x1402e81e0	0x1402e8170 0x1402e8400
ported	f4_gameplay::crafting::stock::Stock::choose_things crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x1402e8810
ported	f4_gameplay::crafting::stock::Stock::choose_junk crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x1402e9d10
ported	f4_gameplay::crafting::stock::Choice::missing crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x1402e8280 0x1402e8b00
ported	f4_gameplay::crafting::stock::Stock::of crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x1403fca00 0x140bed200
ported	f4_gameplay::crafting::stock::Stock::sorted crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x140bece00
ported	f4_gameplay::crafting::bench::Bench::choose crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x140beb170
ported	f4_gameplay::crafting::bench::left_over crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x140b25af0 0x140b25f50 0x140b26300
ported	f4_gameplay::crafting::bench::take_from crates/f4-oracle/tests/crafting.rs::the_same_containers_are_emptied_first	0x140bec360
ported	f4_gameplay::crafting::recipes::Menu::of crates/f4-oracle/tests/crafting.rs::the_same_can_be_cooked	0x140b11a30 0x140b11c90
ported	f4_gameplay::crafting::recipes::categories_of crates/f4-oracle/tests/crafting.rs::the_same_can_be_cooked	0x140b13720
ported	f4_gameplay::crafting::recipes::by_title crates/f4-oracle/tests/crafting.rs::the_same_can_be_cooked	0x140b11e00 0x140b11ec0
ported	f4_gameplay::crafting::recipes::Menu::offers crates/f4-oracle/tests/crafting.rs::the_same_can_be_cooked	0x140b12070
ported	f4_gameplay::crafting::sorting::divide crates/f4-oracle/tests/crafting.rs::the_same_can_be_cooked	0x140b12fd0 0x140b12d60 0x140b12eb0
ported	f4_gameplay::crafting::recipes::NeededPerk::new crates/f4-oracle/tests/crafting.rs::the_same_can_be_cooked	0x140bebd00
ported	f4_gameplay::crafting::ingredients crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x1402e80e0 0x1402e8640
ported	f4_gameplay::crafting::parts::Subject::offers crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x140b1b950 0x140b23960
ported	f4_gameplay::crafting::parts::Subject::add_loose crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x140b23c50 0x140b1bd00
ported	f4_gameplay::crafting::parts::Subject::add_loose untested: only for containers that nobody looked into, which are filled here before	0x140b23b60
ported	f4_gameplay::crafting::parts::Offer::compare crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x140b27aa0
ported	f4_gameplay::crafting::parts::Subject::player_rank crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x1402f2980
ported	f4_gameplay::crafting::parts::Offer::can_be_made crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x140b1eba0
ported	f4_gameplay::crafting::parts::Subject::attach crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x140b32230
ported	f4_gameplay::crafting::parts::came_off crates/f4-oracle/tests/crafting.rs::the_same_parts_can_be_put_on	0x140b256e0 0x140b2cfd0
ported	f4_gameplay::crafting::Catalog::loose_part crates/f4-oracle/tests/crafting.rs::recipes_and_loose_parts_are_found_the_same	0x140344dd0 0x140344e80
ported	f4_gameplay::crafting::Catalog::recipe_for crates/f4-oracle/tests/crafting.rs::recipes_and_loose_parts_are_found_the_same	0x1402e8480 0x1402e9220
ported	f4_gameplay::crafting::Catalog::new crates/f4-oracle/tests/crafting.rs::scrap_is_the_same	0x140b226c0
ported	f4_gameplay::crafting::scrap::scrap crates/f4-oracle/tests/crafting.rs::scrap_is_the_same	0x140b20c30 0x140b2d180
ported	f4_gameplay::crafting::scrap::add crates/f4-oracle/tests/crafting.rs::scrap_is_the_same	0x140b2dbd0
ported	f4_gameplay::crafting::scrap::left_of_component crates/f4-oracle/tests/crafting.rs::scrap_is_the_same	0x1402cd880
ported	f4_gameplay::crafting::worth crates/f4-oracle/tests/crafting.rs::recipes_and_loose_parts_are_found_the_same	0x140169b10
ported	f4_gameplay::crafting::tags::Tags::toggle crates/f4-oracle/tests/crafting.rs::things_are_marked_the_same	0x1412704b0
ported	f4_gameplay::crafting::tags::Tags::has crates/f4-oracle/tests/crafting.rs::things_are_marked_the_same	0x141270710
ported	f4_gameplay::crafting::tags::Tags::marks crates/f4-oracle/tests/crafting.rs::things_are_marked_the_same	0x1412707b0
ported	f4_gameplay::crafting::tags::Tags::action crates/f4-gameplay/src/crafting/tags.rs::the_button_tags_what_is_missing_and_then_takes_it_back	0x140b218f0 0x140b27840
ported	f4_gameplay::crafting::tags::Tags::press crates/f4-gameplay/src/crafting/tags.rs::the_button_tags_what_is_missing_and_then_takes_it_back	0x140b22850
ported	f4_gameplay::inventory::Inventory::count_needed_by_quests crates/f4-oracle/tests/crafting.rs::the_same_things_are_used_up	0x1401abbb0
```
