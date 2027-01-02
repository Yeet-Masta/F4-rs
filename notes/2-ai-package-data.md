# 2-ai-package-data: the inputs of a package

Slice 5 of `notes/2-ai-map.md`. No new dependency. It begins at `claude/2-train5`, which has `2-ai-package-places`.

## What is done

| Module | What it does |
|---|---|
| `packages::inputs` | `Inputs` is what one person's package gives its procedures: switches, numbers, places, targets, topics, and lists of found objects, each by number. A `Finder` says what a place or a target means now: `area`, `is_at`, `target`, `is_target`, `stands_for_something` |
| `inputs::saves` | `Inputs::save` and `load`. Only what is not as in the package is written. `is_current` says whether inputs in a save still fit the package |
| `inputs::made` | The five packages with steps that the game makes itself: to keep an eye on somebody, to tell somebody to leave, to wait until somebody talks to them, to flee, to follow somebody who escorts them |
| `inputs::older` | Packages of the older kinds, which the game makes itself too: `Older` has the place, the target and the `Details` that only its kind has. `Details` has a part in saves |

**What comes from where.** The brief asks which inputs come from the template and which the package replaces. In the game none come from there: a package always brings all of its inputs. Only the steps, the names of inputs and the version are those of the template. All 4,674 packages of the owner that are based on another one have the same numbers and types as that one.
An alias of a quest never replaces an input. The input itself says "alias 3", and the `Finder` finds out who that is, each time that somebody asks.

### For whoever uses it

- `Performer::has_input` is `Inputs::stands_for_something`. Procedures ask with the numbers in `Procedure::inputs`.
- Whoever gives somebody a package makes `Inputs::from(&package)` and keeps it beside `Progress`. If `uses_start` says so, they note where the person is. A package that interrupts others then needs `name_subject`, for example with the one whom the person fights.
- In a save, the part of a package is its version in four bytes, then the inputs, then the steps (`Progress::save`). If `is_current` says no, the game forgets how far the steps were, and takes the inputs of the package again. Slice 24 puts this together.
- `always_rechecks` is for `Turn::rechecks`: packages with a forced greeting look at their conditions each time.
- `Older` has what `rules::kind::Parts` and `Aim` ask for.
- `Following` has no "protect the leader", which the original keeps in the procedure and not in an input. Whoever writes `FollowTo` needs it beside.

## Proof

`crates/f4-oracle/tests/package_inputs.rs`, 11 tests, 2 s together in debug. One needs only the plugins, the others `exe pdb`.

| Test | What it compares with the game's own functions |
|---|---|
| `packages_of_the_game_give_the_same_inputs` | All 4,890 records of packages: the copy that a person gets, each of 256 numbers, whether the start is used, which versions still fit. Saves with all inputs, with none that changed, and with those of another package with the same template; the bytes, and what both read from them |
| `made_up_packages_give_the_same_inputs` | 3,000 made-up records with up to eight inputs, some without a value or a number |
| `made_up_inputs_mean_the_same` | 1,000 small worlds with up to eight inputs of all nine types: whether each stands for something, its reference, object, access and count, its area, and which of six things are there; then a subject gets a name |
| `made_up_inputs_are_the_same_in_saves`, `only_what_changed_is_saved` | 1,000 changed lists, and 44,100 pairs of the same type |
| `new_inputs_get_the_same_numbers` | Five first numbers up to 254, until no number is left |
| `the_game_makes_the_same_packages` | The five made packages, 50 times each: steps, numbers of inputs, values |
| `packages_with_a_forced_greeting_recheck` | All 37 procedures, alone and in a group |
| `older_packages_have_the_same_parts` | Each of the 45 kinds made new, and changed into each other one: place, target, details, second place, where to search, topic |
| `older_packages_are_the_same_in_saves` | 200 times each of the eight kinds of details |
| `packages_bring_all_inputs_themselves` | Packages of `Fallout4.esm` against their templates, without the game's functions |

**What answers in place of the rest of the game**, by a rule that both sides share: aliases, the size of people, looking up forms, the list of numbers in a save, and which package the leader of an escort has.

### Planted errors

79 different ones, one at a time, in all four files. 76 were found at once. The other three showed gaps, which the tests try now: a single number that is left for a new input, an alias for something that is gone, and a finished area with a direction to look.
The second one found a mistake here: what is gone counted as something, so that its steps could have begun.

## Decisions

- **Each person has a copy of the inputs**, as in the original, because lists of objects and subjects change.
- **Finished areas are `Value::Area`**, one of our own types beside those of records. Only the package to follow an escort has one. `kept` gives it as the original's copy has it.
- **Place and target come from `Finder`.** `Inputs` gives it the targets of other inputs, so the caller's own `inputs` are not asked.
- **The type of input called `Ref` is left out.** The game could read it, but no plugin of the owner has it, and `f4_forms` rejects it. So would a third name for places, `LocationSelector`.
- **How packages compare** (`TESPackageData::Compare`) is left out, as nothing was found that asks.
- **A topic counts as there if the input names one.** The original also looks whether that record exists.
- **`Details` are made with their kind**, so a kind can never have those of another.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A package to tell somebody to leave | Leaves one of four inputs to chance: whatever was in memory says where the other one has to be for it to end | There is none | Nobody, or people who stop or never stop to follow | `the_game_makes_the_same_packages` leaves it out |
| A place that is about another input, which is not there or is no target | Crashes | Is nowhere | Nobody, unless a mod has one | None, as the original crashes |
| A save with an input of a type that there is not | Crashes | Is an error | Nobody | None, as the original crashes |
| A place that is nowhere in the record | Is written into each save, though everybody has the same one for it | Is not written | Nobody | `made_up_packages_give_the_same_inputs` |

Found, and kept as they are:

- What to look for and what people say have no value in saves, only their number and type. After loading they would be empty. That only concerns packages that the game made, as the others do not change these, and none of the five has such an input.
- Lists of objects lose how near one has to come to them.
- A place that is linked by a keyword loses the keyword in a save.
- A finished area loses the direction to look and that it was too small at first when it is copied.
- Two targets that differ only in their subject count as equal, so a change from one to the other is not saved.

## Not tested

- NaN as a number: the game counts it as equal to everything when it looks for changes.
- Nothing was compared with the running game, and no save of the owner was read.
- Areas that are triggers, or positions: only areas around references were inputs in the tests. `kept` is ported for the others from the C++.
- Places that are whole cells, or where the editor put somebody: `package_places.rs` tests those.
- Where the game adds to lists of objects while somebody searches.

## Ledger

253 rows: 114 `ported`, 105 `dropped`, 34 `generated`. 243 are of the 247 that were left of the slice's files. The other ten are functions of `Package` in the same ledger, which the map's slice 4 left to this one, and the one that fills the package to keep an eye on somebody.

**Left.** Four rows of `PackageDataUseWeapon.cpp` (0x140724b20, 0x140724b80, 0x140724b90, 0x1407250d0) are what is remembered while somebody does an older package to shoot. They belong to `old-packages` or `old-procedures` in the map. Of `Package`, `GetAcquireRadius` (0x140718120) needs the sizes of some objects, and `InitItemImpl` (0x140719c30) turns flags of old records into links; both stay `todo`.

These are the lines for `cargo xtask mark -`, with tabs between the columns:

```text
ported	f4_ai::packages::inputs::Inputs::from crates/f4-oracle/tests/package_inputs.rs::packages_of_the_game_give_the_same_inputs	0x1406a6f80 0x1406a9520 0x1406ad300 0x1406ad380 0x1406ad480 0x1406b2120 0x1406b23b0
ported	f4_ai::packages::inputs::Inputs::get crates/f4-oracle/tests/package_inputs.rs::packages_of_the_game_give_the_same_inputs	0x1406a7120
ported	f4_ai::packages::inputs::Inputs::add crates/f4-oracle/tests/package_inputs.rs::new_inputs_get_the_same_numbers	0x1406a7320 0x1406a7c20
ported	f4_ai::packages::inputs::Inputs::name_subject crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_mean_the_same	0x1406a7740 0x1406a9d90 0x1406b1570
ported	f4_ai::packages::inputs::Inputs::uses_start crates/f4-oracle/tests/package_inputs.rs::packages_of_the_game_give_the_same_inputs	0x1406a77c0 0x1406a9e30 0x1406adfc0
ported	f4_ai::packages::inputs::saves::Inputs::save crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_are_the_same_in_saves	0x1406a7830 0x1406a7990
ported	f4_ai::packages::inputs::saves::Inputs::load crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_are_the_same_in_saves	0x1406a7a80
ported	f4_ai::packages::inputs::saves::Value::differs crates/f4-oracle/tests/package_inputs.rs::only_what_changed_is_saved	0x1406a9590 0x1406aa100 0x1406ace00 0x1406ace60 0x1406acfc0 0x1406ad060 0x1406ad100 0x1406ad1a0 0x1406b2400
ported	f4_ai::packages::inputs::Inputs::stands_for_something crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_mean_the_same	0x1406a96c0 0x1406aa110 0x1406ae3a0 0x1406b14f0 0x1406b24b0
ported	f4_ai::packages::inputs::saves::Value::type_name crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_are_the_same_in_saves	0x1406a96d0 0x1406aa1c0 0x1406adfe0 0x1406adff0 0x1406ae000 0x1406ae010 0x1406b2320 0x1406b2d80
ported	f4_ai::packages::inputs::saves::Value::save crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_are_the_same_in_saves	0x1406a96e0 0x1406a97e0 0x1406a9890 0x1406a9e50 0x1406aa130 0x1406aa250 0x1406b1740 0x1406ae120
ported	f4_ai::packages::inputs::saves::Value::load crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_are_the_same_in_saves	0x1406a9740 0x1406a9840 0x1406a98e0 0x1406a9e60 0x1406aa140 0x1406aa260 0x1406b1750 0x1406adf90
ported	f4_ai::packages::inputs::Inputs::area crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_mean_the_same	0x1406a9cf0 0x1406aa1d0 0x1406b1210
ported	f4_ai::packages::inputs::Inputs::is_at crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_mean_the_same	0x1406a9d30 0x1406aa200 0x1406b15e0
ported	f4_ai::packages::inputs::Inputs::target crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_mean_the_same	0x1406b1380 0x1406b13b0 0x1406b1430 0x1406b14c0 0x1406b14e0
ported	f4_ai::packages::inputs::Inputs::is_target crates/f4-oracle/tests/package_inputs.rs::made_up_inputs_mean_the_same	0x1406b1440
ported	f4_ai::packages::inputs::kept crates/f4-oracle/tests/package_inputs.rs::the_game_makes_the_same_packages	0x1406aa060
ported	f4_ai::packages::inputs::saves::is_current crates/f4-oracle/tests/package_inputs.rs::packages_of_the_game_give_the_same_inputs	0x1407205e0
ported	f4_ai::packages::inputs::always_rechecks crates/f4-oracle/tests/package_inputs.rs::packages_with_a_forced_greeting_recheck	0x1407203c0 0x140722650 0x140722720
ported	f4_ai::packages::inputs::made::keep_an_eye_on crates/f4-oracle/tests/package_inputs.rs::the_game_makes_the_same_packages	0x140720640 0x1407207b0
ported	f4_ai::packages::inputs::made::warn_to_leave crates/f4-oracle/tests/package_inputs.rs::the_game_makes_the_same_packages	0x1407209f0 0x140720b50
ported	f4_ai::packages::inputs::made::wait_for_dialogue crates/f4-oracle/tests/package_inputs.rs::the_game_makes_the_same_packages	0x140720d40 0x140721020
ported	f4_ai::packages::inputs::made::follow_escort crates/f4-oracle/tests/package_inputs.rs::the_game_makes_the_same_packages	0x140721260
ported	f4_ai::packages::inputs::made::flee crates/f4-oracle/tests/package_inputs.rs::the_game_makes_the_same_packages	0x1407218e0 0x140721a80
ported	f4_ai::packages::inputs::older::Older::new crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x140717660
ported	f4_ai::packages::inputs::older::Older::set_kind crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x140718190
ported	f4_ai::packages::inputs::older::Older::second_place crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x140717ee0
ported	f4_ai::packages::inputs::older::Older::set_second_place crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x140718790
ported	f4_ai::packages::inputs::older::Older::search_place crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x140717f60
ported	f4_ai::packages::inputs::older::Older::topic crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x140718000
ported	f4_ai::packages::inputs::older::Details::new crates/f4-oracle/tests/package_inputs.rs::older_packages_have_the_same_parts	0x14071fa20 0x140722760 0x140722df0 0x140723130 0x140723500 0x1407238d0 0x140723c20 0x140724070
ported	f4_ai::packages::inputs::older::Details::save crates/f4-oracle/tests/package_inputs.rs::older_packages_are_the_same_in_saves	0x14071fbd0 0x140722a70 0x140722fa0 0x140723340 0x1407236f0 0x1407239f0 0x140723dd0 0x140724690
ported	f4_ai::packages::inputs::older::Details::load crates/f4-oracle/tests/package_inputs.rs::older_packages_are_the_same_in_saves	0x14071fc50 0x140722c00 0x140723020 0x1407233e0 0x1407237a0 0x140723a70 0x140723e50 0x1407248f0
generated	f4_ai::packages::inputs::Inputs	0x1406a6b70 0x1406a6b90 0x1406a7660
generated	f4_ai::packages::inputs::Value	0x1406a9f80 0x1406a9fb0 0x1406ab8c0 0x1406ab950 0x1406ac190 0x1406ac220 0x1406ac2a0 0x1406ac330 0x1406ac900 0x1406ac980 0x1406aca00 0x1406acb40 0x1406ad540 0x1406ad5c0 0x1406ad7a0 0x1406b1df0 0x1406b2c50 0x1406b2cd0
generated	f4_ai::packages::inputs::older::Details	0x14071fa80 0x140722830 0x140722e50 0x1407231d0 0x140723590 0x140723930 0x140723c80 0x140724250
generated	f4_forms::package::InputName	0x1406a7e90
generated	f4_forms::placed::Patrol	0x140723ac0 0x140723b30 0x140723b50
generated	f4_ai::packages::places::area::Area	0x1406ad9d0
dropped	links are numbers of forms, so nothing has to be looked up after loading	0x1406a6f30 0x1406adac0 0x1406adaf0 0x1406b1760 0x140722a00 0x140723ba0 0x140724570
dropped	procedures keep the numbers of their inputs, so nobody looks for the number of an input	0x1406a74d0
dropped	describes it for the editor or the console; nothing was found that asks	0x1406a7fc0 0x1406a94f0 0x1406a97b0 0x1406a9870 0x1406a9cd0 0x1406aa180 0x1406aa230 0x1406b1720 0x1406b25a0 0x140720550
dropped	names of types are in the save functions, and there are no factories	0x1406a90b0 0x1406b25b0 0x142a561b0 0x142a56280 0x142a56350 0x142a56420 0x142a564f0 0x142a56570 0x142a56640 0x142a56710 0x142a56c80
dropped	only puts two arguments side by side	0x1406a94d0
dropped	empty	0x1406a97a0 0x1406a9860 0x1406a9900 0x1406a9e70 0x1406aa040 0x1406aa050 0x1406aa120 0x1406aa170 0x1406aa270 0x1406ad290 0x1406ada30 0x1406adb10 0x1406ae110 0x1406b14d0 0x1406b2500 0x14071fbc0 0x14071fdd0 0x14071fde0 0x14071fdf0 0x14071fe00 0x14071fe10 0x140720620 0x140720630 0x140722630 0x140722750 0x140722f90 0x140723330 0x1407236e0 0x1407239e0 0x140723dc0 0x140724b60 0x140724b70 0x1407250c0 0x1407250e0 0x1407250f0 0x140725100 0x140725110
dropped	an older type of input for a reference, which the owner's plugins do not have and f4_forms does not read	0x1406a9910 0x1406a9970 0x1406a9a30 0x1406a9a40 0x1406a9ab0 0x1406a9ac0 0x1406a9b30 0x1406a9b40 0x1406a9b50 0x1406a9b60 0x1406a9c70 0x1406acf20 0x1406ad2c0 0x1406adbf0 0x1406adfd0 0x1406ae370
dropped	the type of an input says whether it is a place of a package	0x1406a9d10 0x1406aa1f0 0x1406ada20
dropped	asks what somebody says, which f4_gameplay::dialogue::chooser::Chooser does for the topic of an input	0x1406b24f0
dropped	packages are read once and shared; nobody copies them	0x1407201d0
dropped	all packages of plugins have steps, so no record has data of the older kinds	0x1407227a0 0x140723160 0x140723520 0x1407238f0 0x1407240c0
dropped	compares packages; only tables lead to it, and nothing was found that asks	0x14071fb50 0x140722930 0x140722f20 0x1407232a0 0x140723660 0x140723980 0x140723d50 0x140724420
dropped	plain data: who makes the package sets its fields	0x1407186e0 0x140718a60 0x140719f30 0x1407245c0
ported	f4_ai::packages::tree::steps crates/f4-oracle/tests/package_tree/main.rs::every_package_has_steps	0x140720520
```

## Slices that should follow

1. **Which package now (24)**: `Inputs`, `Progress` and the version together are what is remembered of a package. `TESPackage::SaveGame` and `LoadGame` need `Older`.
2. **The procedures (25 to 28)**, which can ask for their inputs now.
3. `Scope::inputs` in `conditions` takes the inputs of the record. It should take `Inputs`, so that conditions see found objects and subjects.
