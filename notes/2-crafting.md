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
| Parts for weapons and armor: which, how good, what they take, perks, order | With `BuildPossibleModList`: 600 things with up to five parts | The same, 1,596 rows |
| Whether a part can be made | With `CheckRequirements`, for the same rows | The same, 942 can |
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
3. Otherwise `bill`: give what is left over to the container of the workbench, take what is used, and count the experience for `worth` (`Crafting::points` of `2-progress`).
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
- Experience is not here, since `2-progress` has it.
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

- Ingredients from leveled lists: only a plain test, as no recipe of the official plugins has any.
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

PLANTED

## Slices that should follow

- `workbench` and `weapon-bench` (27 and 28 of `2-map-interface`), which show all this.
- Robots (31), with `Subject` and `Offer` for their parts.

## Ledger

MARKED rows are `ported`. This was given to `cargo xtask mark -`:

```text
MARKS
```
