# 2-plugin-forms: what plugins ask of forms, scripts and menus (F2)

**Dependency:** `f4-forms` has `half` now, which the workspace already had and HANDOFF.md section 4 names: one line each in its `Cargo.toml` and in `Cargo.lock`. It reads the vertices of models, whose numbers have 16 bits.

**Merged first:** `claude/2-train11`, for the finished tasks 2-ui-names, 2-ui-pipboy, 2-ui-items and 2-idles.

## Result

The 202 rows of `picked.tsv` for forms, scripts and menus: **153 ported, 14 made by Rust itself, 35 still `todo`**. None is `dropped`.

Of the 153, **58 were in the port already** under another name or as a field. They only got the path, and where there was none, a test:

- 34 numbers of `CombatStyle` and 3 of weapons (reach, effect of critical hits, sound of fast equipping), which are fields,
- `Scripts::attached`, `Arm::to_use`, `hud::modes::Shown`, `Message`, which are fields or whole values,
- 17 functions: `Assembler::assemble`, `Forms::get`, `State::collect_texts`, `Memory::forget_topic`, `Arm::is_turning`, and 12 in `f4_script`.

The other 95 are in new functions:

| Module | What it does |
|---|---|
| `f4_forms::instance::extra_filter` | Filters for objects with parts, such as `( Damage > 20 & Rank >< 1, 3 )`: text to code, and code run for an object |
| `f4_forms::instance::extra` | Changes of single weapons, armor and people that no part makes |
| `f4_forms::store::extra` | A name that no form has. Trees of idles and camera paths: put in, take out, ask who is below whom |
| `f4_forms::model::extra` | The box around a model, and its nodes for a stage of damage |
| `f4_forms::script::extra` | Scripts written as the field `VMAD`, and looked for on a thing and its base |
| `f4_forms::{combat, destructible, dialogue, camera, equipment, faction, form, furnishing, item, scene, template}::extra` | One to six small functions each |
| `f4_script::report::extra`, `timers::extra` | Lines of the log, names of files for running times, how long timers still run |
| `f4_ui::{items, pipboy, controls}::extra` | Fusion cores among things, what the camera of the Pip-Boy sees, no more waiting for a key |
| `f4_animation::idles::extra`, `f4_world::door::extra` | Questions about trees of idles; two doors that lead nowhere. Both types are there, so their functions belong there, although the brief names other crates |

Small changes elsewhere: `f4_formats::reader::text_bytes` is the way back from `text`. `MadeWeapon`, `MadeArmor` and `MadePerson` let the module beside them use how they apply a change. `is_core` in the container is `KnownForms::is_battery` now, so that it is there once. `Severity::text` came out of `Report::text`.

## For who leads plugins here

Some paths in the ledger name a type, because the original has a function for what is a public field here. These are the fields:

| Function | Field |
|---|---|
| `TESCombatStyle::Q…Mult`, 14030e920 to 14030e9d0 | `CombatStyle::general`: `offensive`, `defensive`, `group_offensive`, `avoid_threat_chance`, `dodge_threat_chance`, `evade_threat_chance`, `melee`, `ranged`, `magic`, `shout`, `unarmed`, `staff`, in this order |
| 14030e9e0 to 14030ea70 | `CombatStyle::melee`: `attack_incapacitated`, `attack_when_incapacitated`, `power_attack_incapacitated`, `power_attack_blocking`, `bash`, `bash_recoiled`, `bash_attack`, `bash_power_attack`, `block_when_incapacitated`, `special_attack` |
| 14030ea80, 14030eb30 | `CombatStyle::accuracy`, `cover_distance` |
| 14030ea90 to 14030ead0 | `CombatStyle::close`: `circle`, `fallback`, `flank_distance`, `flank_variance`, `stalk_time` |
| 14030eae0 to 14030eb20 | `CombatStyle::far`: `strafe`, `adjust_range`, `crouch`, `wait`, `range` |
| `GetItemAnimOnClose` 140f8bdf0 | `Arm::to_use` |
| `HUDModes::Init` 140a4eff0 | A `Shown` of one's own |
| `HasBoundInfo` 1426e29d0 | `Scripts::attached` is not empty |

## Made by Rust itself

Each has a reason why it can mean nothing here:

| Functions | Reason |
|---|---|
| `CloneNameKeywords` | A list of labels belongs to its item, and is cloned with it |
| `FreeFormBuffer` | The memory for reading a record ends with the function that reads |
| `KillSDM`, `InitializeFactories` | There is no single object to destroy, and no table of factories to fill |
| Assignment of `AttachedScript` and of `ModChoiceData`, `CreateT<LoadingMenuData>` | Copies and allocations |
| `Object::DestructVariables`, `Struct::Reset`, `SetLocalCount` | The heap drops variables; a `Vec` makes its own room |
| `AddToStringTable` | Collects texts so that equal ones are there once, which `Name` does |
| `SelfTraits::IsValid` | Asks whether a pointer is there. A receiver always has a handle |
| `ErrorLogger::Reset` | Forgets how many problems each thread had. Nothing counts them here: a problem is a value |
| `IsDwordAt1FCPositive` | Whether an open menu wants a larger cache of Scaleform, which draws nothing here |

## Still `todo`

| Missing | Functions |
|---|---|
| `f4_gameplay::scenes::Performance` takes part, which 2-scenes changes now | `CompleteActionforRef`, `CompleteREFSceneAction`, both `AllowFaceTarget`, the sound of a radio's action |
| A list of branches that can grow, in `dialogue::topics` | `TESQuest::AddBranch` |
| Scripts in saves (2-script-saves, not on a train yet) | Eight functions that write objects, filters of events and calls that wait |
| Classes that can be loaded again while the game runs | `BuildReloadListFunctor` |
| Old scripts of forms: text, lists, parent quest, actions of references, times | `CopyActionList`, `CopyResultScript`, `CheckParentQuest`, `ClearAllProfilerTimers` |
| Nodes that say where debris is, in `f4_formats::nif` | `FindDebrisNodes` |
| Joined clones of models in the scene | `BGSStaticCollection::CreateClone` |
| Movies that are loaded and not shown | `LoadMovieDef` |
| Things and lamps in menus, and the camera of the effect of V.A.T.S. | `GetHasOffscreen3D`, `AttachLightsToNode`, `SetVatsEffectCamera` |
| A list of others who get keys, in `controls::Keys` | `MenuControls::RegisterHandler` |
| The reference that stands for a target on the map (2-pipboy-map) | `GetQuestTargetInfoFunctor`, two functions |
| The frame of the HUD (2-ui-hud) | `ShowRolloverNoun`, `HUDActionPointData::AddSegment` |
| Menus that are not there: workbenches, faces, warnings, tutorials, settlements | `CreatePropertyModList`, `LooksMenu::AddControl`, `DisableCurrentWarningContext`, `TutorialMenu::LoadGame`, `PlaceAndAttachItem` |

What comes in as plain data or a trait, until somebody has it:

- `Filtered`: the names and values of an object's properties. The port has no list of the names that the original has for properties, so no type has this trait yet. `CreatePropertyModList` needs the same list.
- `write` for scripts takes a closure that gives the number of a form in the plugin. It leaves out fragments and the scripts of aliases, which no function of this group writes.
- `import_bone_scales` takes what is in a file. `Listening` and `Trouble` take the names of things as text.

## Proof

C1: the game's own function is called at its address, for the owner's records and for made-up data, and compared with ours. Profiles `exe`, `plugins`, `meshes`.

| Test | What is equal |
|---|---|
| `plugin_forms/filters.rs` (7) | Made-up filters, their code byte by byte, broken code, every comparison |
| `combat_styles.rs` | 34 numbers and the whole text of every style |
| `forms.rs` (12) | All weapons and pieces of armor of the plugins. Made-up lists of reactions, stages, topics, answers, objects, actors, books, names |
| `models.rs` (2) | 306 meshes: 599 boxes, and the nodes for 5 stages. The corners of a box may differ in the last bits of their numbers, so 0.01 and a hundred-thousandth are allowed, and 1 in the whole numbers of a form |
| `trees.rs` (3) | Series of changes in trees of idles and camera paths |
| `scripts.rs` (2) | 16,356 fields of the plugins are written as they were. 4,000 made-up pairs of a thing and its base in the game's own `ObjectBindPolicy` |
| `logs.rs` (4), `menus.rs` (2) | Texts, 20,000 timers, 2,000 cameras, all kinds of things that can be fusion cores |
| `record_values/instances/single_changes.rs` (2) | The size of each of the plugins' parts, and single changes of weapons, armor and people |
| `idles/trees.rs`, one more | The first idles and the loose ones of every behavior graph |

Names of scripts are compared without their case: the game and we both spell a name as it came first.

**Planted errors:** 46, in two rounds. 44 were caught at once. Two were not caught by the tests with the game:
- Topics that wait go back into the list in the wrong order. No two topics of the test had the same name. Now some do, and the test finds it.
- Scripts that a thing removes are found on its base. Here the original is wrong (below), so that test leaves the case out; the unit test `removed_scripts_are_not_found` finds it.

**Not tested against the game:** `References::part_doors` and `Remapping::stop` have only unit tests. `Forms::get` for links to terminals and `complain_about` have none of their own.

## Decisions

- **Bugs in filters stay**, as the code of a filter has to mean the same here and there, and mods could have been made by trying out.
- **Everything else that loops for ever or writes to a wrong place** does not do so here: see the rows below.
- **A function that looks for one of several** gives all where the game gives the first of a list that has no order here: `actions_of_root`.

## Rows for CHANGES.md

| What | Original | Here |
|---|---|---|
| Filters compare the wrong way round: `Rank < 3` means that 3 is less than the rank | found | kept |
| What stands in front of a `(` in a filter counts for what follows its `)` too | found | kept |
| A text in a filter is equal to nothing, as its place in memory is compared | found | kept |
| The box around a model with turned or scaled shapes is wrong | found | kept |
| If a thing removes any script of its base, all scripts of the base count as removed when one is looked for | found | only that one |
| `SetSceneActorFlagValue` for somebody who does not take part writes to a wrong place | found | does nothing |
| Parts within themselves, models below themselves and circles in trees never end | found | end |
| A child that is added at the end of a tree leaves a gap in the list | found | no gap |
| A timer that is late runs for 49 more days | found | nothing is left of it |
| A book that stops teaching a thing remembers it, and teaches it again when the flag is set again | found | it forgets it |
| Texts of scripts that have more than 65,535 bytes are written with a wrong length | found | cut off |

## Slices that should follow

1. **Names of properties of made objects**: those of `BGSMod::Property`, with `Filtered` for `MadeWeapon`, `MadeArmor` and `MadePerson`. Then filters work for plugins, and `CreatePropertyModList` can follow.
2. **After 2-scenes**: five functions of scenes. **After 2-script-saves**: eight functions that write. **After 2-ui-hud and 2-pipboy-map**: four functions.
3. **Others who get keys**: `controls::Keys` with a list that plugins can add to.

## Commands

`cargo xtask mark -` with a line for each group of functions, once for all 202. What it wrote is in the ledger.
