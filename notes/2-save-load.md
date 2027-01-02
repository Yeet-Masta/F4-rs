# 2-save-load: what a save says goes into the running world (V1e)

**Outside of the files of the brief**

- `f4-platform` depends on `f4-save` now, as its layers of input were one more layout that two crates had. No crate that is new to the workspace.
- `crates/f4-world/src/weather*` and `calendar*` are those of `claude/2-weather` (pull request 82), byte for byte. That branch is finished, but not in the branch where this one begins. It conflicts with `f4 walk` there, which is not for this slice to settle, so only these files are here, with their two lines in `lib.rs`.
- `f4_world::cells` has five small things for whoever loads a save: `Cells::bring`, `Cells::home` and `Cells::put_into` (the part of `move_to` that notes nothing), times of `Zones`, and `CellStates::iter`. Some functions beside them can be seen in the whole crate now. `Inventory::append_kind` is new.
- `f4_save::extra::Essential` was wrong, see "Found". `OBJECT_EXTRA` and `ACTOR_EXTRA` of `f4_save::reference` are public.

`2-quests` is not merged (pull request 67 is still `WIP`), so step 3 of the brief is not done. What quests need is below.

## One owner for each layout

`f4_save` has the bytes. The others make its plain types out of theirs (`saved`) and back (`load` or `From`), and `PartContents` reads and writes them.

| Part | Before also in |
|---|---|
| Statistics | `f4_gameplay::statistics` |
| Causes | `f4_ai::packages::rules::causes` |
| Formations | `f4_ai::packages::range::formations` |
| Who fills scenes | `f4_ai::packages::places::saves` |
| Layers of input | `f4_platform::input::layers` |
| Numbers of variable size | twice in `f4_ai` |

Nothing implements the trait `f4_save::Saved` any more, as it gives bytes. Whoever makes the order of loading can drop it.

Left: `f4_ai` has layouts for what actors think (packages, trees, groups of combat, detection). Nobody else has them, as `f4_save` keeps the parts Processes and Combat as bytes. They belong into `f4_save` once somebody reads these parts.

## Result

| What | Where | How it is loaded and saved |
|---|---|---|
| References: place, size, flags, base, extra data | `f4_world::saved::SavedReferences` | `load`, `follow`, `saved` |
| What they carry | `f4_gameplay::saved::SavedInventory` | `load`, `saved` |
| Cells, who died | `f4_world::saved::SavedCells` | `load_around`, `load`, `saved_around`, `saved` |
| Areas with enemies | `f4_world::saved::SavedZones` | `load`, `saved` |
| The player's place | `f4_world::saved::PlayerPlace` | `load`, `enter`, `update`, `saved` |
| Weather | `f4_world::saved::SkyRest`, with `weather::Course` | `load`, `saved` |
| Globals, with those of the time in `Calendar` | `f4_gameplay::saved::Globals` | `load`, `saved` |
| Statistics | `f4_gameplay::statistics::Statistics` | `revert`, `load`, `saved` |

- **What the world does not know is kept beside it** and is in the next save again: what people think, blocks of physics and animations, aliases, and all extra data without a place in `f4_world`. A value that the world knows is never kept a second time, so that no old one can come back.
- **References wait for their cell**, as in the original. Only some change at once: those in the world, those that are in another cell than their record says, those that have to be there always, and those that the game made.

## What `2-wire` has to call

`Engine` needs these fields: `globals: Globals`, `statistics: Statistics`, `calendar: Calendar`, `course: Course` with its `sky_rest: SkyRest`, `player: PlayerPlace`, `saved_references: SavedReferences`, `saved_cells: SavedCells`, `saved_zones: SavedZones`, and inventories by `ReferenceKey` with a `SavedInventory` each.

**To load**, after `Cells::start` of a new game, in this order:

1. Make the list of form numbers with `SavedPlugins::convert_all`. Keep it: the next save has to begin with it, as what is kept names forms by their place there. The same goes for the list of worlds.
2. `Statistics::revert` and `load`, `Globals::load` (it also sets the calendar), `SkyRest::load`.
3. **Put the player into the world**, which nobody does yet: `Reference::actor(0x14)` with the base 7 and the flag `CellRecords::IS_ALWAYS_THERE`. Without a base, the player is lost when their cell is reset.
4. `PlayerPlace::load`, `SavedCells::load_around`, `PlayerPlace::enter`. If `load` gives nothing, the place is gone with a plugin, and the original takes the marker of `sSaveGameSafeMarkerID`.
5. `SavedReferences::load` with the changed `REFR` and `ACHR`, `SavedZones::load` with `ECZN`, `SavedCells::load` with `CELL`.
6. For each reference in the world, `SavedReferences::take_inventory`, and `SavedInventory::load` with it. Who has none there gets `first_look`.

**In each frame**, give the changes of `Cells::update`, `enter_room` and the like to `SavedReferences::follow`, before drawing, physics or sound look at them. After that, take the inventories of what came. Before something leaves with its cell, call `keep_inventory`.

**To save**: `PlayerPlace::update`, then `saved` of each. `SavedForms::left_out` names people who changed and of whom no save has said anything so far. They cannot be saved before the state of actors is there.

The parts for the cells of the sky (8) and for forms that are not loaded (11) have to be kept as they are. `Loading::sky` needs the first.

## What quests need

`ChangedQuest` has all of it, and the references with `Extra::Aliases`, `Promoters` and `FromAlias` are kept. `f4_gameplay::quests` of `2-quests` needs a function from `ChangedQuest` to its running quest and back: flags, stages with their hours, objectives, aliases with what fills them, texts with their numbers and globals, and what waits. `SharedQuests`, `StoryTeller` and `StoryEvents` belong to it. Then `Aliases` in the world have to be made of the quests, and no longer kept.

## Proof

`crates/f4-oracle/tests/save_load.rs`, 9 tests, all ignored as they need the executable, saves or plugins. SECONDS in debug. 16 more need nothing.

| Test | What it compares |
|---|---|
| `references_go_into_the_world_and_back` (B) | All 41,462 objects and actors of the four saves. With the official plugins that a save has, 18,613 of them change at once, and more when the player goes to up to 8 places where something waits. Before and after that, the world gives the same bits and bytes for all, but for 7, see below |
| `parts_go_into_the_world_and_back` (B) | Statistics, weather, the player's place, loaded cells: the same bytes for all four |
| `cells_go_into_the_world_and_back` (B) | All 340 cells and 14 areas: the same bytes |
| `globals_go_into_the_game_and_back` (B) | The same numbers for every variable of the official plugins, and the same bytes for the save that has no other plugins |
| `inventories_go_into_the_game_and_back` (B) | All 19,773 stacks: the same |
| `extra_data_changes_as_in_the_game` (C1) | 3,000 times, three lists of extra data are loaded one after the other, by `ExtraDataList::LoadGame` and by us. After each, the game's `SaveGame` and ours have the same, for 15 kinds |
| `the_same_flags_change` (C1) | Which flags `TESForm::LoadGame` and `TESObjectCELL::LoadGame` change, for 2,000 random pairs |
| `the_sky_is_loaded_and_saved_alike` (C1) | `Sky::LoadGame` and `SaveGame`: the same numbers, flags and bytes, 500 times |
| `a_no_is_not_a_yes` (C1) | What the game's own `OverrideEssential` and `OverrideProtected` leave for a save |

The 7 are only there with another reference, and the save has them in another state than that one. The original lets them follow it after loading, whatever the save says (`TESObjectREFR::InitLoadGame`, read in the machine code), and so do we. The test checks that each of them is as the other one says.

PLANTED

## Decisions, with reasons

- **The order of extra data is kept** (`Order`), and so is that of stacks. It means nothing, but the original saves it as it came.
- **A reference that is reset is as its record says**, also if the save says something about it, as the time that the save has for its cell decides that. Areas with enemies had to be loaded for this, although the brief does not name them: without them, all cells in such areas were reset.
- **Forms are not looked for while loading.** A link to something that is gone finds nothing later. The original forgets it at once. Only globals, and things in inventories whose plugin is gone, are forgotten as in the original, as both would show.
- **Stacks that are alike after loading join with the next change**, and not at once.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The leveled list that an item comes from, once the load order changed | Is saved with its plain number, and is another list or none | Moves with its plugin | Who changes the load order: containers are filled again as they should | `leveled_lists_move_with_their_plugins` in `crates/f4-world/src/saved/tests.rs` |
| A weather, region or climate whose plugin is gone | Is forgotten when the game is loaded | Stays in the save until the weather changes | Nobody | None |

The first was in "Found, and not changed yet" since `2-save-forms`.

## Found

- **`f4_save` turned a "no" into a "yes"**: a script's `SetEssential(false)` is saved as 2, which was read as a plain yes or no and written as 1, and so nobody could have killed that person any more. No save of the owner has one. It is repaired in a commit of its own.
- **`Get3D` in the decompiled `TESForm::LoadGame` is `AsReference`** (place 51 in the table of functions). So references take over more flags than it says, and one of them, `0x400000`, never goes away again.
- The table in `notes/2-extra-data.md` says that `DISABLED` in a save wins over what a reference is only there with. It is the other way around, see above.

## Not tested

- **Nothing was given to the original**, and nobody has played on with a loaded save.
- Plugins of mods: in the two saves with mods, what belongs to them waits, and goes out as it came. 
- Links, doors, power links, factions, aliases and poison are not compared with the game, as it finds no forms in the test. Real saves have links and factions.
- Kinds that no save has: teleports, power links, radius, location, and a changed name of a cell. Those of them that have no form are only tested with what is made up here.
- The order of globals from add-ons: in the saves with all of them it is another one than in the plugins. Why was not found out, and nothing depends on it.
- `NameSource` other than what people wrote, in a text that is not ASCII: it is written as UTF-8.

## Not done, of the functions that were looked at

These stay `todo`, as only a part is here:

- `LoadGlobals`: notes which variables the save does not have.
- `Sky::LoadGame`: begins the effects of the weather again. They are kept.
- `TESForm::LoadGame`: other forms than references take over fewer flags.
- `TESObjectREFR`, `Actor`, `ExtraDataList`, `TESObjectCELL`, `SaveInitialData`, `LoadInitialData`: models, physics, animations, what people think, and the kinds of extra data without a place here. What the player saw of a cell is kept, but no map shows it.
- `LoadLocationData`: the marker for a place that is gone.
- `TES::LoadGame` and `SaveGame`: references whose models are still being loaded. No save has any, and they are kept.
- `BGSInventoryList::LoadGame`: leaves out what no container can hold, and joins stacks.
- `BGSObjectInstanceExtra::LoadGame`: leaves out parts that do not fit to the thing any more, as after an update of a mod.

## Slices that should follow

1. Quests and their aliases, as above.
2. The state of actors and what they think. Then people can be saved of whom no save has said anything.
3. Keywords, mods and aliases of things in the world: each has a place in saves and in inventories, but none in `f4_world::Extra`.
4. What the player saw, for the local map. How many actors died, for conditions (`GetDeadCount`): `SavedCells::deaths` has the numbers, and nobody counts on.

## Ledger

LEDGER
