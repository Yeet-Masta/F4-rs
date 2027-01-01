# 2-extra-data: what references carry with them

Dependencies: none that is new to the workspace. `f4-world` uses `glam` (HANDOFF.md, section 4) and `f4-formats` now, and `f4-oracle` uses `f4-world` in tests. So `Cargo.lock` and the `Cargo.toml` of both changed, which the brief does not name.

This is W1a. The original has a list of extra data for each reference, cell and pile of items, with 214 kinds of entries. All of them are in the table at the end.

## Result

| What | How it was compared | Result |
|---|---|---|
| Every reference of the seven official plugins, 1,792,842 of them | Each comes into the world, and each field of its last record is read a second time in the test and compared with what the reference has then | All are there. No field is without a place: it is taken over, or in the list of those that stay in the record |
| Doors of these plugins | 1,204 lead somewhere | All to another door |
| Owners, ranks and globals | With the game, for random things, doors, cells and areas with enemies: 300 cases, before and after somebody else gets the thing | The same, and the same changes to save |
| Locks | How hard, what menus call it, whether it is broken: 10,000 cases with other settings. Locking, unlocking and taking away locks of doors that lead to each other: 300 cases | The same, and the same references tell scripts of it |
| Doors | Where one comes out, which cell is behind, two flags: 300 cases | The same |
| Links | 300 cases with 20 changes each, and both ends after each | The same, also the order |
| What is only there with something else | 300 cases, prepared by the game's own `InitItemImpl`, with parents that do not exist and circles, and 8 changes each | The same |
| Place, angle, lock and door after a record was read | 300 cases with the game's own `InitItemImpl`, with numbers that are none or have no end | The same |
| Count, health, size | 10,000 cases each | The same bits |
| Names | 300 cases each, with the game's `GetDisplayFullName` | The same but for the change below |

The game makes all its objects itself, and its own functions fill them. Only the base, flags, cell and angle of a reference are written by the test. What saves references, tells scripts and finds forms by number is replaced by stand-ins, which also write down what they are asked for.

## Where things are

- **`Reference`** has what all references have: base, cell, place, angle, size, flags, and what using it does.
- **`References::extra`** (`Extra`) has a table with `ReferenceKey` for each thing that only some have: `ownerships`, `locks`, `doors`, `items`, `roles` (location, area with enemies, what it is for), `map_markers`, `attached_to`, `radii`, `power_links`. `actors` has `ActorKey`. `links` and `enabling` know both ends, so their tables are private.
- **`References::place`** makes a running reference from its record.
- **`item::Item`** is made for piles in containers too, and has no key in it.
- **`cell::Cells`** has what is different about cells. Nothing holds it yet: `Engine` needs a field for it, and that crate is not in this brief.
- **`tags`** puts something in the place of `<BaseName>`, `<Alias.ShortName=Boss>` and the like. Quests and `<Token.Name=...>` can use the same function.

## Decisions, with reasons

- **Only what can change is taken over from a record.** The rest is asked of the record. What can change was decided by the game's own table of which kind is saved for which reason (the column "Save"), and by who writes it.
- **Links to other references are numbers and not keys.** The cell of the other one comes and goes, and its key with it. In the original, such references are always loaded. So a door whose other side is not in the world leads to nothing for `other_door`, while `Door::other` still has the number.
- **What is linked to a reference, and what is only there with it, is kept by the number of that reference**, also if it is not in the world itself.
- **Taking a reference out of the world forgets its extra data.** What changed has to be saved before, as the original does when a cell is left.
- **The original forgets too many links, and so do we** (scripts can see it, so it is locked): if A is linked to B for two reasons and one link changes, B no longer knows of A at all. `SetLinkedRef` passes no keyword to `RemoveLinkedRefChild`.
- **References that are only there with each other in a circle:** the one with the lowest number is there on its own. The original takes the one that it prepares first. The plugins have one such pair (0301C6A4 and 0301C6A5, counted by the load order of the seven plugins).
- **An owner who is an actor is given as that actor** (`Who::Actor`). The original gives their base, and nobody if the actor does not exist. Whoever needs the base looks the actor up.
- **The areas with enemies around a reference are a parameter** (`Around`). Which one it is depends on locations and worlds, and has to be written with them.
- **`owner_rank` and `owner` can come from different places**, as in the original.

## What a save has to fill (for `2-save-forms`)

The save has the number of a kind, and then its contents. Which kinds are there follows from the changes of the reference, by the column "Save". `ExtraDataList::SaveGame` (0x14009bfa0) has the contents. For what has a place here:

| Kind | Contents | Here |
|---|---|---|
| 33 | form, form, byte | `Ownership::owner`. The second form is the actor and wins: `Who::Actor`. The byte is `is_no_crime` |
| 34, 35 | form; `i32` | `Ownership::global`, `Ownership::rank` (-1 is none) |
| 36, 37, 106 | `i16`; `f32`; `u32` | `Item::set_count`, `Item::set_health`, `Item::rounds` |
| 39, 40 | `f32` each | `Item::time_left`, `Item::charge` |
| 42 | `u8` level, `u8` flags, form, `u32` | `Lock`: `level`, `flags`, `key`, `failed_tries` |
| 43 | `DoorTeleportData::SaveGame` (0x1400e06d0) | `Door` |
| 44 | `u8` | `MapMarker::flags` |
| 46, 142 | `u32`; form | `Item::leveled_list`, `Item::outfit` |
| 61, 150 | nothing | `Item::is_not_to_wear`, `Item::is_to_wear`. 150 is never saved |
| 62, 155 | form, `u32`; form, `u16` | `Item::poison`, `Item::enchantment` |
| 73 | `i8` | `Item::favorite_key` |
| 80 | count, then form of the keyword and form each | `References::set_linked` |
| 89, 112, 137, 139 | `f32`; form; form; one form, even if there are more | `Extra::radii`, `Role` |
| 153 | form of the message, form of the quest, `u32`, `u16`, text only if the first two are none and the number is -2, count, then text and form each | `GivenName`: `source`, `quest`, `tokens` |
| 172, 208 | form; see `ExtraPowerLinks` | `Extra::attached_to`, `Extra::power_links` |
| 23, 30, 31, 38, 91, 101, 213 | two bytes; `i32`; `u8`; two `f32`; count, form and `i8` each, form, `u8`; form; form | `actor::Actor`. Of 23, each byte is 0 for "as the base", 1 for yes, 2 for no |

The size is not extra data: `Reference::scale`, as `f32`, with `Scale::from_factor`. Base, place and cell are fields of `Reference`. A save also has the flags of the form, and `DISABLED` among them wins over what the reference is only there with.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A name with a tag that nothing stands for and that asks for a large first letter, such as `<Alias.NameCap=Boss>` | Loses everything from `Cap` on | Keeps the tag and what is behind it | Mods with a mistake in the title of a message | `the_game_loses_text_behind_unknown_tags` in `crates/f4-oracle/tests/extra_data.rs` |

Found and not changed: the links that are forgotten, see above.

## Not tested

- The fields of `actor::Actor` but for `level_choice`, those of `Item` that no record has, and `CellState`. They only hold what they are given. What they mean was read in the C++.
- `GivenName` with a quest or tokens. What the tags of quests stand for is not written yet.
- `MapMarker` loses "can travel" if the map does not show it. That was read in the C++, and no marker of the plugins is like that.
- An owner that is an actor: the plugins have none. `f4_forms` keeps that number as it is in the plugin, as the original does, so it would be wrong for a plugin that is not the first. Not changed, as shared types are not in this brief.
- Plugins of mods, and the owner's creations.
- Speed and memory in a busy place. Placing all references in a debug build, with the checks, takes 27 s.

## Not done, of the functions that were looked at

These stay `todo` in the ledger, as only a part of them is here:

- `SetLinkedRef` and `GetLinkedRef`: what stays loaded because of a link, and links that aliases of quests make.
- `SetScale`, `GetScale`: the 3D, markers (which the original does not resize) and the height of people.
- `UpdateEnableStateChildrenFlagsRecursive`: gives actors that come a mind (`AIProcess`). `update_enabled_with` says which references came.
- `DoorTeleportData::InitItem`: drops a door that leads to something that is no door, and makes the cell on the way public.
- `InitItemImpl`: bounds, templates of actors, locations of other plugins, destructible things, locks of cells with a list of who has keys, settlements.
- `GetDisplayFullName`: looks for a name in the container that a thing is lent from.
- `IsAnOwner` and `IsCrimeToActivate`: need values of things, factions of actors and the player.
- `LoadGame`, `SaveGame`, `Revert` and `InitLoadGame` of the list: `2-save-forms`.

## Rule for the ledger (for DECISIONS.md)

Three rules were used for many rows at once in `shared-extradata`:

- **113 deleting destructors** are `generated`. The machine code of all of them was compared, without the addresses in it: it is the same, and only frees the memory.
- **193 members of `BSTArray`, `BSSimpleList`, `BSTScatterTable`, `BSTBTreePolicy`, `NiPointer` and the like** are `crate std`. 52 were picked at random and read: all only handle the container. Those with a functor or a lambda in their name were left out.
- **13 functions of the list itself** (find, add, remove) are `crate slotmap`.

## Ledger

368 rows, by `cargo xtask mark -`. 1,480 of `shared-extradata` are still `todo`, mostly kinds that belong to other parts of the game. The `ported` ones, with tabs between the columns:

```text
ported	f4_world::lock::Lock::level_at crates/f4-oracle/tests/extra_data.rs::locks_are_as_hard	0x1400b7db0
ported	f4_world::lock::LockLevels::difficulty crates/f4-oracle/tests/extra_data.rs::locks_are_as_hard	0x1400b7d40 0x1400b7eb0
ported	f4_world::lock::Difficulty::is_closed_for_good crates/f4-oracle/tests/extra_data.rs::locks_are_as_hard	0x1400b7e90
ported	f4_world::lock::Lock::is_broken crates/f4-oracle/tests/extra_data.rs::locks_are_as_hard	0x1400b7e30
ported	f4_world::lock::References::lock crates/f4-oracle/tests/extra_data.rs::doors_share_their_locks	0x14047fee0 0x14008ae80
ported	f4_world::lock::References::lock_holder crates/f4-oracle/tests/extra_data.rs::doors_share_their_locks	0x140480070
ported	f4_world::lock::References::set_locked crates/f4-oracle/tests/extra_data.rs::doors_share_their_locks	0x14047ffe0 0x140480020 0x1403edba0
ported	f4_world::lock::References::remove_lock crates/f4-oracle/tests/extra_data.rs::doors_share_their_locks	0x14047fdc0 0x140094830
ported	f4_world::ownership::References::owner crates/f4-oracle/tests/extra_data.rs::things_have_the_same_owner	0x14008afa0 0x14047eda0 0x1403b3220
ported	f4_world::ownership::References::owner_rank crates/f4-oracle/tests/extra_data.rs::things_have_the_same_owner	0x14008b190 0x14047efb0 0x1403b32a0
ported	f4_world::ownership::References::owner_global crates/f4-oracle/tests/extra_data.rs::things_have_the_same_owner	0x14008b160 0x14047eed0 0x1403b3290
ported	f4_world::ownership::References::set_owner crates/f4-oracle/tests/extra_data.rs::things_have_the_same_owner	0x140086740 0x1400b8520 0x14047f0e0
ported	f4_world::door::References::exit crates/f4-oracle/tests/extra_data.rs::doors_lead_to_the_same_places	0x14047fc40 0x14047fc80 0x140486730 0x1400dff90 0x1400dffa0
ported	f4_world::door::References::cell_behind crates/f4-oracle/tests/extra_data.rs::doors_lead_to_the_same_places	0x1400dffb0
ported	f4_world::door::References::other_door crates/f4-oracle/tests/extra_data.rs::doors_lead_to_the_same_places	0x140486670 0x14008aee0
ported	f4_world::links::References::linked crates/f4-oracle/tests/extra_data.rs::references_have_the_same_links	0x1400b9f20
ported	f4_world::links::Links::add_child crates/f4-oracle/tests/extra_data.rs::references_have_the_same_links	0x14008dda0
ported	f4_world::links::Links::remove_child crates/f4-oracle/tests/extra_data.rs::references_have_the_same_links	0x14008df50
ported	f4_world::enabling::Enabling::parent crates/f4-oracle/tests/extra_data.rs::references_come_and_go_with_the_same_ones	0x14008bef0
ported	f4_world::enabling::EnableParent::is_disabled crates/f4-oracle/tests/extra_data.rs::references_come_and_go_with_the_same_ones	0x14008c080
ported	f4_world::enabling::References::follow_enable_parent crates/f4-oracle/tests/extra_data.rs::references_come_and_go_with_the_same_ones	0x14008c230
ported	f4_world::enabling::References::lowest_in_circle crates/f4-oracle/tests/extra_data.rs::references_come_and_go_with_the_same_ones	0x140481c80
ported	f4_world::item::Item::count crates/f4-oracle/tests/extra_data.rs::items_have_the_same_count_and_health	0x14008b350
ported	f4_world::item::Item::health crates/f4-oracle/tests/extra_data.rs::items_have_the_same_count_and_health	0x14008b320
ported	f4_world::item::Item::is_broken crates/f4-oracle/tests/extra_data.rs::items_have_the_same_count_and_health	0x14008b240
ported	f4_world::item::Item::is_damaged crates/f4-oracle/tests/extra_data.rs::items_have_the_same_count_and_health	0x14008b270
ported	f4_world::item::Item::health_points crates/f4-oracle/tests/extra_data.rs::items_have_the_same_count_and_health	0x14008b2b0
ported	f4_world::item::Item::set_health_points crates/f4-oracle/tests/extra_data.rs::items_have_the_same_count_and_health	0x140086e60
ported	f4_world::item::Item::rename crates/f4-oracle/tests/extra_data.rs::items_have_the_same_names	0x140089440 0x1400c0b30
ported	f4_world::tags::replace crates/f4-oracle/tests/extra_data.rs::names_get_the_same_large_first_letters	0x1400cf8e0
```

## Slices that should follow

1. **`Engine` gets `Cells`**, and somebody who places what is in a cell when it is loaded. `Forms` does not keep placed things, so where their records come from has to be decided first.
2. **Which area with enemies and which location a place belongs to** (`GetEncounterZone`, `GetCurrentLocation`, `GetCalcLevel`), for `Around` and `Lock::level_at`.
3. **Containers:** piles of `Item`, which of them can lie together (`CompareList`, `ClearListFor`), and modifications of items (`BGSObjectInstanceExtra`).
4. **Whether somebody owns something and whether using it is a crime** (`IsAnOwner`, `IsCrimeToActivate`).
5. **Activation:** who uses something, activate parents, blocked activation.
6. **Saves** of all of this.

## All kinds of extra data

- "Plugins" counts objects, actors and cells that have the field in their last record (for cells: all records), over the seven official plugins. Cells were counted with a script, the others by the test.
- "Save" has the bits of `ReferenceChanges`, `ObjectChanges` and `ActorChanges` with which a save has the kind, from the game's own table. `CREATED` is only for references that the game made. Nothing there: the kind is only in the running game or the plugin.
- "Writes" and "Reads" are up to three files with the most places that do so, found by the number of the kind in the machine code and by who calls those functions. What is done in another way is missed, so nothing there does not prove that nobody does.
- "No use found" means the same search found nothing, and the meaning is only guessed from the name. The other meanings were read in the C++ or are those of the fields of records.
- "Not copied": the game does not copy it from one list to another.
- When an item goes into a container, these stay: 11, 12, 14, 28, 33 to 35, 37, 39, 40, 46, 47, 53, 61, 62, 70, 72, 73, 136, 140, 142, 149, 150, 153, 155, 159, 160 (one bit), 186, 201. When it comes out, 28, 47, 61, 70, 73 and 149 go too, and 145 stays.
- Two piles look different in menus if these differ: 37, 40, 53, 61, 62, 70, 153, 155, 186, 201.

| | Kind | What for | Plugins: objects, actors, cells | Save | Writes | Reads | Here |
|---|---|---|---|---|---|---|---|
| 0 | NONE | nothing |  |  |  |  | - |
| 1 | HAVOK (not copied) | the world of physics of a cell |  |  | TESObjectCELL, BGSActorBindings, TESScriptFunctions | TESObjectCELL, LoadedAreaBound, TESLand | physics |
| 2 | CELL3D (not copied) | the 3D node of a cell |  |  | TESObjectREFR, BGSTESObjectREFRBindings |  | scene |
| 3 | WATERTYPE | the water of a cell | `XCWT` -, -, 630 |  | TESObjectCELL | TESObjectCELL | record (Cell) |
| 4 | REGIONLIST (not copied) | the regions of a cell | `XCLR` -, -, 23,228 |  | TESObjectCELL | TESObjectCELL | record (Cell) |
| 5 | SEENDATA | what the player has seen of a cell, for its map |  |  | TESObjectCELL | TESObjectCELL | CellState later: save bit of cells |
| 6 | EDITOR_ID | the name for the editor of a reference | `EDID` 10,143, 745, - |  | TESObjectCELL | TESObjectCELL | record |
| 7 | CELLMUSICTYPE | the music of a cell | `XCMO` -, -, 333 |  |  | TESObjectCELL | record (Cell) |
| 8 | SKYREGION | the region whose sky a room has | `XCCM` -, -, 88 |  |  | TESObjectCELL | record (Cell) |
| 9 | CELL_MID_LOW_PROCESS | actors of a cell that are only simulated roughly |  |  | TESObjectCELL | TESObjectCELL | AI |
| 10 | CELLDETACHTIME | when the player left a cell |  |  | TESObjectCELL | TESObjectCELL | CellState::left_at |
| 11 | PERSISTENT_CELL (not copied) | the cell to which something that is always loaded belongs |  |  | TESObjectREFR, TESObjectCELL_Reference, BGSSaveLoadStructs | TESObjectREFR, Console, TESWorldSpace | loading of cells |
| 12 | KEYWORDS | labels that scripts gave to a single reference |  | GAME_ONLY |  |  | scripts: not taken over yet |
| 13 | ACTION | what using it does: the usual, open at first, and who uses it now | `XACT` 1,074, 0, -; `ONAM` 1,074, 0, - |  | TESObjectREFR | TESObjectREFR | Reference::actions; who uses it: activation |
| 14 | STARTINGPOSITION (not copied) | where a reference was at first, and in which location |  |  | TESObjectREFR | TESObjectREFR, TESQuest, TESObjectCELL | the record has it |
| 15 | ANIM (not copied) | by name: animation. No use found |  |  |  |  | - |
| 16 | HAVOKANIM (not copied) | the animation graph of a reference |  |  | TESObjectREFR_Animation | TESObjectREFR_Animation, TESObjectCELL_Reference | animation |
| 17 | BIPED (not copied) | the body parts and clothes of an actor as 3D |  |  |  |  | animation |
| 18 | USEDMARKERS | which places of furniture are taken |  |  | AIProcess_MiddleHigh, BGSProcedureSleep, AIProcess_High | AIProcess_MiddleHigh, BGSProcedureSandbox, AIProcess_High | AI |
| 19 | DISTANTDATA | the plane of land far away under a big object |  |  |  |  | scene |
| 20 | RAGDOLLDATA | how a body lies | `XRGD` 11,506, 1,423, -; `XRGB` 0, 1,132, - |  | AIProcess_MiddleHigh, TESObjectREFR, AIProcess_High | Actor, TESObjectREFR | record |
| 21 | CELL_PREVISREFS (not copied) | what is visible from where in a cell | `XPRI` -, -, 3,611; `RVIS` -, -, 10,287 |  | TESDataHandler | TESObjectREFR | record (Cell) |
| 22 | INITACTIONS (not copied) | what a door or an activator does as soon as it is ready |  | GAME_ONLY | BGSConveyorBelt, BGSMotorAction | BGSConveyorBelt, BGSMotorAction, TESObjectREFR | activation |
| 23 | ESSENTIAL_PROTECTED (not copied) | whether an actor cannot die, if not as their base says |  | GAME_ONLY | BGSActorBindings | Actor | actor::Actor |
| 24 | PACKAGESTARTLOC | where a package began |  | PACKAGE | Actor, AIProcess | Package, PackageLocation, Actor | AI |
| 25 | PACKAGE | the package that an actor runs, with its step |  | GAME_ONLY | AIProcess, Actor, TESNPC | AIProcess, AIProcess_High, Actor | AI |
| 26 | TRESPASS_PACKAGE | the package for somebody who trespasses |  | GAME_ONLY | Actor, PlayerCharacter, TrespassPackage | AIProcess_High, Actor | AI |
| 27 | RUN_ONCE_PACKAGES | packages that run once a day |  | GAME_ONLY | Actor | Package | AI |
| 28 | REFERENCE_HANDLE | for an item in a container: the reference that it was, and the container |  | ITEM | TESObjectREFR, Actor, BGSGameScriptObjectBindPolicy | TESObjectREFR, BGSTESObjectREFRBindings, Actor | inventory |
| 29 | FOLLOWER | who follows an actor |  | PACKAGE | ProcessLists, Actor, Package | ProcessLists, PlayerCharacter, Actor | AI |
| 30 | LEVCREA_MOD | how strong somebody from a leveled list is | `XLCM` 15, 7,791, - | CREATED | BGSTESObjectREFRBindings, TESQuest, TESScriptFunctions | TESLeveledList | actor::Actor::level_choice; of 15 things: record |
| 31 | GHOST | nothing can hurt the actor |  | GAME_ONLY | Actor | Actor, AIProcess_MiddleHigh | actor::Actor |
| 32 | ORIGINAL_REFERENCE | the reference that a copy was made from |  |  | BGSInventoryList, TESDataHandler | TESDataHandler, TerminalMenu, HolotapeMenu | inventory |
| 33 | OWNERSHIP | whose it is | `XOWN` 7,257, 83, - | OWNER ITEM | TESObjectREFR, BGSTESObjectREFRBindings, Actor | BGSTESObjectREFRBindings, Actor, TESObjectREFR | Ownership::owner |
| 34 | GLOBAL | a global that has to be 1 for the owner (only items of containers have it, `COED`) |  | OWNER ITEM | TESObjectREFR, TESObjectCELL, Actor | DoorLock, TESObjectCELL | Ownership::global |
| 35 | RANK | the rank in the faction of the owner | `XRNK` 1,692, 8, - | OWNER ITEM | TESObjectREFR, TESObjectCELL, Actor | Actor, PlayerCharacter, BGSProcedureSleep | Ownership::rank |
| 36 | COUNT | how many | `XCNT` 136, 0, - | ITEM | TESObjectREFR, TESObjectCELL, BGSTESObjectREFRBindings | Workshop, BGSTESObjectREFRBindings, Console | Item::count |
| 37 | HEALTH | what part of its health is left | `XHLT` 3, 0, - | ITEM | TESObjectREFR, TESObjectCELL, BGSInventoryItem | Actor_Combat, PowerArmor, PowerArmorModMenu | Item::health |
| 38 | RANGEDISTOVERRIDE | from how far an actor shoots |  | GAME_ONLY | Actor |  | actor::Actor::shooting_distance |
| 39 | TIMELEFT | for how long a torch burns |  | ITEM | BGSInventoryList | BGSInventoryList, Console | Item::time_left |
| 40 | CHARGE | what is left of an enchantment's charge |  | ITEM |  | CombatInventory, TESObjectREFR, Actor_Magic | Item::charge |
| 41 | LIGHT (not copied) | the light object of a lamp |  |  | TESObjectREFR, BipedAnim | TESObjectREFR | scene |
| 42 | LOCK | the lock | `XLOC` 1,797, 0, - | LOCK | BGSTESObjectREFRBindings, LockEffect, TESScriptFunctions | HUDQuickContainerDataModel, BGSTESObjectREFRBindings, TESConditionFunctions | lock::Lock |
| 43 | TELEPORT | where a door leads | `XTEL` 1,204, 0, - | TELEPORT | TESObjectDOOR, TESObjectREFR | TESObjectDOOR, PlayerCharacter, BGSTESObjectREFRBindings | door::Door |
| 44 | MAPMARKER | what the map shows | `XMRK` 416, 0, - | GAME_ONLY |  | BGSTESObjectREFRBindings, PlayerCharacter, PipboyMapData | extra::MapMarker (flags); name and picture: record |
| 45 | LEVELEDCREATURE | who was chosen from a leveled list for an actor |  | LEVELED_ACTOR | BGSQuestInstanceText, TESObjectREFR, BGSAnimAudioStateManager | BGSTESObjectREFRBindings, TESObjectREFR, Actor | spawning of actors |
| 46 | LEVELITEM | the leveled list that an item came from |  | ITEM | TESObjectREFR, PowerArmor | TESObjectREFR, PowerArmor | Item::leveled_list |
| 47 | SCALE | the size of an item in a container |  | ITEM | TESObjectREFR | TESObjectREFR | inventory |
| 48 | SEED | by name: seed of a tree |  |  |  |  | - |
| 49 | MAGICCASTER | something that is no actor casts a spell |  | GAME_ONLY |  | BGSTESObjectREFRBindings, TESObjectREFR, TaskQueueInterface | magic |
| 50 | MAGICTARGET | effects on something that is no actor |  | GAME_ONLY |  | TESObjectREFR | magic |
| 51 | MASTERFILECELL (not copied) | by name: the cell of the first plugin. No use found |  |  |  |  | - |
| 52 | PLAYERCRIMELIST | crimes of the player that an actor knows of |  | GAME_ONLY | Actor, BGSActorBindings, TESScriptFunctions | Actor, AlarmPackage, ProcessLists | AI |
| 53 | OBJECTINSTANCE | the modifications of an item |  | ITEM GAME_ONLY | TESObjectREFR, PowerArmor, ExamineMenu | PowerArmor, BuildABot, ExamineMenu | modifications of items |
| 54 | ENABLESTATEPARENT | what it is only there with | `XESP` 36,964, 2,497, - |  | TESObjectREFR | TESObjectREFR, TESScriptFunctions, Actor | enabling::EnableParent |
| 55 | ENABLESTATECHILDREN (not copied) | what is only there with it |  |  | TESObjectCELL, TESObjectREFR | TESObjectREFR, ProcessLists | Enabling::children |
| 56 | ITEMDROPPER | who dropped it |  | GAME_ONLY | Actor, TESObjectREFR, ProcessLists | BSRagdollContactListenerModifierInterface, BarterMenu, TESObjectREFR | inventory |
| 57 | DROPPEDITEMLIST | what an actor dropped |  |  | Actor, TESObjectREFR, BGSInventoryItem | TESObjectREFR, TESNPC, TESObjectACTI | inventory |
| 58 | TELEPORTMARKER | a place that a door leads to at random |  |  | TESObjectREFR | TESObjectDOOR | Door: nothing sets it in the records |
| 59 | UNUSED_WAS_INACTIVE_POWER_ARMOR | not used |  |  |  |  | - |
| 60 | SAVED_HAVOK_DATA | the state of physics from a save, until 3D is there |  |  | TESObjectREFR, Actor, BGSLoadGameSubBuffer | TESObjectREFR, Actor, BGSTESObjectREFRBindings | saves |
| 61 | CANNOTWEAR | may not be worn |  | ITEM |  |  | Item::is_not_to_wear |
| 62 | POISON | the poison on a weapon |  | ITEM | BGSInventoryItem, BGSInventoryList | Actor_Magic, BGSInventoryList | Item::poison |
| 63 | MAGIC_LIGHT (not copied) | the light of a spell |  |  | TESObjectREFR | TESObjectREFR | magic |
| 64 | LASTFINISHEDSEQUENCE | the last sequence of animation |  |  | TESObjectREFR, TESObjectREFR_Animation, TESScriptFunctions | TESObjectREFR_Animation, TESObjectREFR | animation |
| 65 | SAVED_ANIMATION | the state of animation from a save, until 3D is there |  |  | TESObjectREFR, TESScriptFunctions, TESScriptFunctions_Console | TESScriptFunctions_Console, TESObjectREFR | saves |
| 66 | NORTHROTATION | where north is in a room |  |  |  | TESObjectCELL | map |
| 67 | SPAWNCONT | the container that things which appear here go into | `XSPC` 2, 0, - |  |  | TESObjectREFR | record (used while loading) |
| 68 | FRIEND_HITS | when friends hit the actor |  | GAME_ONLY | Actor_Combat | TESConditionFunctions | AI |
| 69 | HEAD_TRACK_TARGET | whom an actor looks at |  | GAME_ONLY | BGSActorBindings, TESScriptFunctions | TESScriptFunctions_Console | AI |
| 70 | BOUND_ARMOR | by name: armor that a spell made. No use found |  |  |  |  | - |
| 71 | REFRACTION_PROPERTY | how strongly it bends light |  |  | PlayerCharacter, Actor_Magic | Actor_Magic, AIProcess_High, Actor | scene |
| 72 | STARTINGWORLDORCELL | where an actor was at first: world or cell |  | ITEM | TESObjectREFR, TESWorldSpace, TESDataHandler | TESObjectREFR, TESWorldSpace, TESObjectCELL | the record has it |
| 73 | FAVORITE | the key for a favorite |  | ITEM | BGSInventoryItem, BGSInventoryList, ExamineMenu | BGSInventoryItem, BGSActorBindings, FavoritesMenu | Item::favorite_key |
| 74 | EDITOR_REF3D_DATA (not copied) | only the editor |  |  |  |  | - |
| 75 | EDITOR_REFMOVE_DATA | only the editor |  |  |  |  | - |
| 76 | INFO_GENERAL_TOPIC | by name: a topic. Saves could have it. No use found |  | GAME_ONLY |  |  | - |
| 77 | NO_RUMORS | nobody tells rumors about the actor |  | GAME_ONLY | TESScriptFunctions | Actor | dialogue |
| 78 | SOUND | sounds that run on it |  |  | Actor, TESObjectREFR | TESObjectREFR, Actor | sound |
| 79 | TERMINALSTATE | by name: state of a terminal. No use found |  | GAME_ONLY |  |  | - |
| 80 | LINKED_REF | what it is linked to | `XLKR` 68,679, 7,400, -; `XLKT` 83, 44, - | LINKS | TESObjectREFR, BGSSaveLoadManager | Workshop, Package, BGSTESObjectREFRBindings | links::Links (XLKT: record) |
| 81 | LINKED_REF_CHILDREN (not copied) | what is linked to it |  |  | Workshop, TESQuest, VATS | Workshop, BGSTESObjectREFRBindings, TESObjectREFR | Links::children |
| 82 | ACTIVATE_REF | what it is used with, and after which time | `XAPD` 3,048, 1,356, -; `XAPR` 3,048, 1,356, - |  | TESObjectREFR | TESObjectREFR, HUDQuickContainerDataModel, TESObjectREFR_Animation | record; activation |
| 83 | ACTIVATE_REF_CHILDREN (not copied) | what is used with it, and a timer |  | ACTIVATED_CHILDREN | TESObjectCELL, TESObjectREFR | TESObjectCELL, TESObjectREFR, TESObjectREFR_Animation | activation |
| 84 | TALK_TO_PLAYER (not copied) | whether an actor may talk to the player |  | GAME_ONLY | BGSActorBindings | Actor | dialogue |
| 85 | OBJECT_HEALTH | the health of something that breaks |  | GAME_ONLY | BGSDestructibleObjectForm | BGSDestructibleObjectForm, TESObjectREFR, MissileProjectile | destruction |
| 86 | IMAGESPACE | the look of the picture in a room | `XCIM` -, -, 401 |  | TESObjectCELL | TESObjectCELL | record (Cell) |
| 87 | NAVMESH_PORTAL | the triangle of the mesh to walk on that a door is on | `XNDP` 1,183, 0, - |  | TESObjectDOOR, NavMesh | TESObjectDOOR, NavMesh | record |
| 88 | MODEL_SWAP | the model of a stage of destruction |  | GAME_ONLY | BGSDestructibleObjectForm, TESObjectREFR | TESObjectREFR, TESObjectCELL, BGSDestructibleObjectForm | destruction |
| 89 | RADIUS | how far it reaches, such as light | `XRDS` 60,385, 0, - | CREATED |  | BGSPackageDataObjectList, BGSPackageDataRef, PlayerCharacter | Extra::radii |
| 90 | RADIATION | by name: radiation. Saves could have it. No use found |  | CREATED |  |  | - |
| 91 | FACTION_CHANGES | factions that an actor joined or left |  | GAME_ONLY | Actor, BGSActorBindings, TESScriptFunctions | Actor, BGSActorBindings, BGSProcedureAcquire | actor::Actor |
| 92 | DISMEMBERED_LIMBS | limbs that an actor lost |  | LOST_LIMBS | Actor, TESObjectREFR, PlayerCharacter | Actor, TESObjectREFR, CombatInventory | combat |
| 93 | ACTOR_CAUSE | who is to blame for what something does |  | GAME_ONLY | Hazard |  | combat |
| 94 | MULTIBOUND | the box that hides what is in it, as 3D |  |  | TESWorldSpace, TESObjectCELL, TESObjectCELL_Reference | TESObjectCELL_Reference, BGSDecalManager, TESObjectREFR | scene |
| 95 | MULTIBOUND_DATA | the size of that box | `XMBO` 1,847, 0, - |  | TESObjectREFR | Main, TESWorldSpace, TESObjectREFR | record |
| 96 | MULTIBOUND_REF | the box that it is in | `XMBR` 977, 1, - |  | TESObjectCELL, TESObjectREFR, PlayerCharacter | TESObjectCELL, TESObjectCELL_Reference, TESObjectREFR | record |
| 97 | REFLECTED_REFS | what water reflects it |  |  |  |  | scene |
| 98 | REFLECTOR_REFS | what it reflects |  |  |  |  | scene |
| 99 | EMITTANCE_SOURCE | what gives it its color of light | `XEMI` 28,162, 0, - |  |  | TESObjectCELL_Reference, TESObjectCELL | record |
| 100 | RADIO_DATA | how a radio station is heard | `XRDO` 106, 0, - |  | BGSRefAlias | RadioManager, BGSTESObjectREFRBindings, BGSRefAlias | record |
| 101 | COMBAT_STYLE | how an actor fights |  | GAME_ONLY | Actor_Combat | Actor_Combat | actor::Actor::combat_style |
| 102 | LINK_COLOR_PAIR | only the editor |  |  |  |  | - |
| 103 | PRIMITIVE | the shape of a trigger | `XPRM` 30,028, 0, - | CREATED |  | TESObjectREFR, TESObjectCELL, Workshop | record |
| 104 | OPENCLOSEACTIVATE_REF | what hears that a door opened |  | GAME_ONLY | BGSOpenCloseForm, HUDQuickContainerDataModel, TESObjectREFR | BGSOpenCloseForm, PlayerCharacter, TESObjectREFR | activation |
| 105 | ANIMNOTE_RECEIVER | by name: receives notes of animation. No use found |  |  |  |  | - |
| 106 | AMMO | how many rounds are in it | `XAMC` 5, 0, - | AMMO | Actor, TESObjectREFR | CombatBehaviorAcquire, TESObjectREFR | Item::rounds |
| 107 | PATROL_REF_DATA | where somebody stops on a patrol, and what they do | `XPRD` 10,272, 0, -; `XPPA` 10,272, 0, -; `INAM` 10,272, 0, -; `PDTO` 10,272, 0, - |  |  | BGSProcedureSandbox, BGSProcedurePatrol | record |
| 108 | PACKAGE_DATA | numbers of the running package |  | GAME_ONLY | AIProcess | AIProcess, Actor | AI |
| 109 | OCCLUSION_SHAPE | a shape that hides what is behind it, as 3D |  |  | TESObjectCELL_Reference, TESObjectREFR | TESObjectREFR, TESObjectCELL, TESObjectCELL_Reference | scene |
| 110 | COLLISION_DATA | what it collides with | `XTRI` 1,481, 0, - |  |  | TESObjectREFR | record |
| 111 | SAY_ONCE_A_DAY_TOPIC_INFO | what an actor says only once a day |  | GAME_ONLY | TESScriptFunctions_Console |  | dialogue |
| 112 | ENCOUNTERZONE | the area with enemies | `XEZN` 4,260, 213, -; `XEZN` -, -, 219 | ENCOUNTER_ZONE | BGSTESObjectREFRBindings, PlayerCharacter, TESQuest | Actor, TESObjectREFR, TESObjectCELL | Role::encounter_zone; of cells: record |
| 113 | SAY_TO_TOPIC_INFO | what a talking object says now |  | GAME_ONLY | Actor, TESObjectREFR, AIProcess_High | TESObjectREFR, Actor, BGSSceneActionNPCResponseDialogue | dialogue |
| 114 | OCCLUSION_PLANE_REF_DATA | planes that hide together with this one | `XORD` 1, 0, - |  |  | TESObjectCELL | record |
| 115 | PORTAL_REF_DATA | the two rooms of a passage | `XPOD` 1,747, 0, - |  | TESDataHandler | TESObjectCELL, TESObjectREFR, TESObjectCELL_Reference | record |
| 116 | PORTAL | a passage between rooms, as 3D |  |  | TESObjectREFR, TESObjectCELL_Reference | TESObjectCELL, TESObjectREFR, TESObjectCELL_Reference | scene |
| 117 | ROOM | a room, as 3D |  |  | TESObjectREFR, TESObjectCELL_Reference | TESObjectCELL_Reference, TESObjectREFR, TESDataHandler | scene |
| 118 | GOD_RAYS | beams of light in a cell | `XGDR` -, -, 10 |  |  | TESObjectCELL | record (Cell) |
| 119 | ROOM_REF_DATA | a room, its light and its neighbors | `XRMR` 1,106, 0, -; `XLRM` 894, 0, - |  | TESObjectCELL_Reference, TESObjectREFR | TESObjectCELL_Reference, Sky, TESObjectCELL | record |
| 120 | GUARDED_REF_DATA | who guards it |  | GAME_ONLY | PlayerCharacter, TelekinesisEffect, TESObjectREFR |  | AI |
| 121 | CREATURE_AWAKE_SOUND | the sound of a creature that is awake |  | GAME_ONLY | Actor, PlayerCharacter | Actor, TESObjectREFR, PlayerCharacter | sound |
| 122 | WATER_ZONE_MAP | by name: map of zones of water. No use found |  |  |  |  | - |
| 123 | HORSE | the horse of an actor |  |  | Actor, BGSActorBindings, TESScriptFunctions |  | AI |
| 124 | IGNORED_BY_SANDBOX | people do not use it when idle | `XIS2` 632, 31, - |  |  |  | record |
| 125 | CELL_ACOUSTIC_SPACE | what it sounds like in a cell | `XCAS` -, -, 336 |  |  | TESObjectCELL | record (Cell) |
| 126 | RESERVEDMARKERS | which places of furniture somebody is on the way to |  |  | AIProcess_MiddleHigh, Actor, BGSProcedureSleep | AIProcess_MiddleHigh, BGSProcedureSandbox, TESFurniture | AI |
| 127 | CELL_TRANSCOUNT | how often a cell is used for a way between cells |  |  | TESObjectDOOR, ExteriorCellLoader, TES | BGSSaveLoadManager | loading of cells |
| 128 | WATER_LIGHT_REFS | lights that shine on water |  |  |  |  | scene |
| 129 | LIT_WATER_REFS | water that a light shines on |  |  |  | TESObjectREFR, TESLight | scene |
| 130 | RADIO_REPEATER | a transmitter that carries a station on |  | GAME_ONLY | BGSTESObjectREFRBindings, RadioManager | RadioManager, BGSTESObjectREFRBindings | radio |
| 131 | ACTIVATE_LOOP_SOUND | the sound while something is used |  |  | TESObjectDOOR | TESObjectDOOR | sound |
| 132 | PATROL_REF_IN_USE_DATA | who is on this place of a patrol |  |  | PatrolPackage |  | AI |
| 133 | ASHPILE_REF | the pile of ash that an actor became |  | GAME_ONLY | BGSActorBindings, TESScriptFunctions | TESObjectREFR, Actor, MagicUtilities | combat |
| 134 | CREATURE_MOVEMENT_SOUND | the sound of a creature that moves |  |  |  |  | sound |
| 135 | FOLLOWER_SWIM_BREADCRUMBS | where a follower swims |  | GAME_ONLY | AIProcess_High |  | AI |
| 136 | ALIAS_INSTANCE_ARRAY | the aliases of quests that it fills |  | ITEM GAME_ONLY | TESObjectREFR, BGSInventoryList | Workshop, BGSTESObjectREFRBindings, TESObjectREFR | quests; also changes links and owners |
| 137 | LOCATION | the location | `XLCN` 0, 841, -; `XLCN` -, -, 1,341 | CREATED | TESQuest, BGSLocation | TESObjectREFR, TESObjectCELL, Actor | Role::location; of cells: record |
| 138 | MASTERLOCATION (not copied) | by name: the location of a plugin's cell. No use found |  |  |  |  | - |
| 139 | LOCATIONREFTYPE | what it is for in its location | `XLRT` 6,669, 2,428, - | CREATED | TESQuest, BGSLocation | BGSLocation, Actor, BGSTESObjectREFRBindings | Role::kinds |
| 140 | PROMOTED_REF | who wants it to stay loaded |  | PROMOTED | BGSDynamicPersistenceManager, DeferredDeleter, TESObjectREFR | TESScriptFunctions_Console, TESObjectREFR | loading of cells |
| 141 | ANIM_SEQUENCER | a list of animations to play |  |  |  | TESObjectREFR | animation |
| 142 | OUTFIT_ITEM | the outfit that an item belongs to |  | ITEM | TESObjectREFR | TESObjectREFR, TESScriptFunctions | Item::outfit |
| 143 | EDITORLOCATION | by name: the location in the editor |  |  |  |  | - |
| 144 | LEVELED_ITEM_BASE | the leveled list that is placed here | `XLIB` 2,567, 0, - |  | TESObjectREFR | TESObjectCELL, TESObjectREFR | record |
| 145 | LIGHT_DATA | changes to a light | `XLIG` 59,567, 0, - |  |  | TESLight | record |
| 146 | SCENE | the scene that an actor is in |  | GAME_ONLY | TESObjectREFR, Actor | TESObjectREFR | quests |
| 147 | BAD_POSITION | an actor is in a place where they cannot be |  |  | Actor, AIProcess, PowerArmor |  | AI |
| 148 | HEADTRACKING_WEIGHT | how much people look at it | `XHTW` 2, 0, - |  |  |  | record |
| 149 | FROMALIAS | the alias that an item was made for |  | ITEM | TESObjectREFR |  | quests |
| 150 | SHOULD_WEAR | has to be worn |  |  |  |  | Item::is_to_wear |
| 151 | FAVOR_COST | what a favor costs | `XFVC` 2, 0, - |  |  | Actor | record |
| 152 | ATTACHED_ARROWS_3D | arrows that stick in it |  | GAME_ONLY | Actor, MissileProjectile, TESAmmo | Actor | combat |
| 153 | TEXTDISPLAY_DATA | another name |  | ITEM GAME_ONLY | TESObjectREFR, TESObjectCELL, BGSInventoryList | TerminalMenu, TESObjectREFR, BGSInventoryItem | item::GivenName |
| 154 | ALPHA_CUTOFF | how see-through a pixel may be | `XALP` 2,826, 0, - |  | TESObjectREFR |  | record |
| 155 | ENCHANTMENT | an enchantment of its own |  | ITEM | BGSInventoryItem, Actor | Actor_Magic, PipboyInventoryData, Actor | Item::enchantment |
| 156 | SOUL | the soul in a stone (not in this game) |  | ITEM |  |  | - |
| 157 | FORCED_TARGET | whom an actor has to fight |  | GAME_ONLY | BGSProcedureUseWeapon, Actor_Combat, TESObjectWEAP |  | AI |
| 158 | SOUND_OUTPUT | other loudspeakers for its sounds |  | GAME_ONLY | Actor |  | sound |
| 159 | UNIQUE_ID | a number for scripts on an item in a container |  | ITEM GAME_ONLY | TESObjectREFR, BGSGameScriptObjectBindPolicy, BGSGameScriptHandlePolicy | BGSTESObjectREFRBindings, BGSGameScriptHandlePolicy, TESObjectREFR | scripts |
| 160 | FLAGS | bits: using it is blocked, the player took it, power cannot be taken away |  | ITEM GAME_ONLY |  |  | activation |
| 161 | REFR_PATH | a way through the air that a script gave |  | GAME_ONLY | BGSTESObjectREFRBindings, TESObjectCELL | BGSTESObjectREFRBindings | scripts |
| 162 | DECAL_GROUP (not copied) | marks such as blood on it |  |  | TESObjectREFR |  | scene |
| 163 | LOCK_LIST | who or what the locks of a cell are for | `XILL` -, -, 21 |  |  | TESObjectCELL | record (Cell) |
| 164 | FORCED_LANDING_MARKER | where a flying creature has to land |  | GAME_ONLY | BGSActorBindings | Actor, BGSActorBindings | AI |
| 165 | LARGEREF_OWNERCELLS | cells that show a large object |  |  | BGSLargeRefData |  | scene |
| 166 | CELL_WATER_ENV_MAP | what water in a cell reflects |  |  |  | TESWater | scene |
| 167 | CELL_GRASS_DATA (not copied) | grass of a cell |  |  | TESObjectCELL, TES, BGSGrassManager | BGSGrassManager, TESObjectCELL | grass |
| 168 | TELEPORT_NAME | what a door says about where it leads | `XTNM` 52, 0, - |  |  | TESObjectDOOR, PipboyMapData | record |
| 169 | ACTOR_INTERACTION | what actors do together, such as riding |  | GAME_ONLY | Interactions, PassengerInteraction, RefrInteraction | Actor_Interaction, PassengerInteraction, RefrInteraction | AI |
| 170 | WATER_DATA | water that flows | `XWCN` 179, 0, -; `XWCU` 179, 0, -; `XWCN` -, -, 1 |  | TESObjectREFR | TESObjectREFR, TESObjectCELL | record |
| 171 | WATER_CURRENT_ZONE_DATA | how it makes water flow | `XCVL` 5, 0, -; `XCVR` 1, 0, - |  |  | TESObjectREFR | record |
| 172 | ATTACH_REF | what it is fixed to | `XATR` 5,677, 0, - | CREATED | BGSTESObjectREFRBindings | TESObjectREFR, FOIslandActivationListener, BGSDestructibleObjectForm | Extra::attached_to |
| 173 | ATTACH_REF_CHILDREN (not copied) | what is fixed to it | `XATP` 1,260, 0, - |  | BGSDestructibleObjectForm, TESObjectREFR, BGSTESObjectREFRBindings | TESObjectREFR, BGSDestructibleObjectForm, Workshop | record (a flag) |
| 174 | GROUP_CONSTRAINT (not copied) | a body that is tied to others |  | GAME_ONLY |  |  | physics |
| 175 | SCRIPTED_ANIM_DEPENDENCE | scripts of animation that need another actor |  | GAME_ONLY | BGSTESObjectREFRBindings |  | animation |
| 176 | CACHED_SCALE | the size on screen, for comparing |  | GAME_ONLY | AIProcess_MiddleHigh, Actor | AIProcess_MiddleHigh | scene |
| 177 | RACE_DATA | files of a race that are loaded early |  |  | Actor |  | animation |
| 178 | GID_BUFFER | a texture of an actor's face as numbers |  |  | BGSGrassManager, TESObjectCELL | BGSGrassManager | scene |
| 179 | MISSING_REF_IDS | numbers of references that a plugin no longer has |  |  | TESObjectREFR | TESObjectREFR, BGSDestructibleObjectForm, BGSTESObjectREFRBindings | not needed: links are numbers here |
| 180 | BENDABLE_SPLINE_PARAMS | how a wire hangs | `XBSD` 9,847, 0, - | GAME_ONLY | Workshop | Workshop, TESObjectREFR | record |
| 181 | REFERENCE_GROUP | groups of the editor | `XRFG` 70,764, 101, - |  |  |  | only the editor |
| 182 | LAYER | layers of the editor | `XLYR` 524,133, 3,497, - |  |  |  | only the editor |
| 183 | MOVEMENT_CONTROLLER | by name: a controller of movement. Saves could have it. No use found |  | GAME_ONLY |  |  | - |
| 184 | REFERENCE_CHARACTER_CONTROLLER | by name: a controller of a character. Saves could have it. No use found |  | GAME_ONLY |  |  | - |
| 185 | MATERIAL_SWAP | other materials | `XMSP` 239,532, 65, - |  |  | Actor, TESObjectREFR, TESObjectCELL | record |
| 186 | INSTANCE_DATA | what modifications make of an item |  |  | TESObjectCELL, TESObjectREFR, TESScriptFunctions_Console |  | modifications of items |
| 187 | POWER_ARMOR | power armor that somebody wears or left |  | GAME_ONLY | PowerArmor, BGSSaveLoadManager, Actor_Interaction | PowerArmor, Actor, MenuControls | power armor |
| 188 | ACOUSTIC_PARENT | the room that its sounds are in | `XASP` 11, 0, - |  |  | TESAudio | record |
| 189 | INPUT_ENABLE_LAYER (not copied) | which keys a script took from the player |  | GAME_ONLY | TESObjectREFR | TESObjectREFR, AnimationEventHandlers | input |
| 190 | PROJECTED_DECAL_DATA | how large a decal is that it throws | `XPDD` 5,402, 0, - |  | TESObjectREFR |  | record |
| 191 | WORKSHOP | a settlement: its lines of power, and who does what | `XWPG` 6, 0, -; `XWPN` 6, 0, - | WORKSHOP | Workshop | Workshop | record; workshop |
| 192 | RADIO_RECEIVER | a radio that plays |  | GAME_ONLY | BGSTESObjectREFRBindings, TESObjectACTI | BGSTESObjectREFRBindings, Actor, TESObjectACTI | radio |
| 193 | CULLED_BONE | bones that are hidden |  | GAME_ONLY | TESObjectREFR, BipedAnim |  | animation |
| 194 | ACTOR_VALUE_STORAGE | actor values of something that is no actor |  | GAME_ONLY | TESObjectREFR | TESObjectREFR | gameplay |
| 195 | DIRECT_AT_TARGET (not copied) | a creature turns to its target |  | GAME_ONLY | BGSTESObjectREFRBindings | BSDirectAtModifierInterface | AI |
| 196 | ACTIVATE_TEXT | another text for using it |  | GAME_ONLY | BGSTESObjectREFRBindings | TESObjectREFR | activation |
| 197 | CELL_COMBINEDREFS (not copied) | meshes made of many objects of a cell | `XCRI` -, -, 7,463; `PCMB` -, -, 9,762 |  | TESObjectCELL, TESObjectCELL_Reference, TESDataHandler | TESObjectCELL, BGSCombinedCellGeometryDB, TESScriptFunctions_Console | record (Cell) |
| 198 | OBJECT_BREAKABLE (not copied) | pieces of something that breaks |  | GAME_ONLY | TESObjectREFR | Projectile | destruction |
| 199 | SAVED_DYNAMIC_IDLES | idles from a save |  |  | BGSAnimationSystemUtils | BGSAnimationSystemUtils | animation |
| 200 | IGNORED_ATTRACT_KEYWORDS | labels that do not draw people to it any more |  | GAME_ONLY | TESObjectCELL, TESObjectREFR | TESObjectREFR | AI |
| 201 | MODRANK | the rank of a modified creature |  | ITEM GAME_ONLY | TESObjectREFR, TESObjectCELL, ExamineMenu | ExamineMenu, RobotModMenu | spawning of actors |
| 202 | INTERIOR_LOD_WORLDSPACE | the world that one sees from a room | `XILW` -, -, 25 |  |  | BGSTerrainManager, TES, TESObjectCELL | record (Cell) |
| 203 | ACTOR_BONE_SCALE_MAP | sizes of an actor's bones |  |  | Actor, AIProcess | AIProcess, TaskQueueInterface | animation |
| 204 | ACTOR_FX_PICK_NODES | places on a model for effects |  |  | Actor | Actor | scene |
| 205 | POWER_ARMOR_PRELOAD | files of power armor that are loaded early |  | GAME_ONLY | PowerArmor | PowerArmor, TESObjectREFR | power armor |
| 206 | ANIM_GRAPH_PRELOAD | files of animation that are loaded early |  | GAME_ONLY | PowerArmor, Actor, AIProcess_High | Actor, PowerArmor | animation |
| 207 | ANIM_SOUNDS | sounds that animation started |  | GAME_ONLY | BGSAnimAudioStateManager | TESObjectREFR | sound |
| 208 | POWER_LINKS | what it shares power with | `XPLK` 139, 2, - | WORKSHOP | Workshop | Workshop, WorkshopMenu | Extra::power_links |
| 209 | SAVED_UNRECOVERABLE_SUBGRAPHS | animation from a save that cannot be continued |  |  | BGSAnimationSystemUtils | BGSAnimationSystemUtils | animation |
| 210 | REF_WEAPON_SOUNDS | sounds of a weapon that lies there |  |  | TESObjectWEAP | TESObjectWEAP | sound |
| 211 | REF_INVESTED_GOLD | what the player invested in a shop |  | GAME_ONLY | BarterMenu | BarterMenu, TESObjectREFR | gameplay |
| 212 | REF_FURNITURE_ENTRY_DATA (not copied) | ways into furniture that are loaded early |  |  | ModelLoader, TESObjectREFR, PowerArmor |  | animation |
| 213 | VOICE_TYPE | another voice |  | GAME_ONLY | BGSActorBindings, TESScriptFunctions_Console, TESObjectREFR |  | actor::Actor::voice |
