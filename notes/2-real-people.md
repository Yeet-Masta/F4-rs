# 2-real-people: people in the running game, first part

No new dependency. Begun at `claude/2-train15`. This part has the state, coming and going, commands and conditions, recovery and experience, and saves. **Magic at work, scripts and crimes do not ask it yet**: see "What comes next".

## Files of others that changed

| File | What |
|---|---|
| `f4_forms::inheritance` | `CompletePeople` is what `People` worked out, without a borrow of `Forms`, so that the engine can keep and change it. `take_vitals` moved there. The results are the same |
| `f4_forms::{vitals, person, race}` | A `Default`, and names for four flags |
| `f4_world::saved` | `SavedReferences::person`, `leveled` and `keep_person`, `Order::kept`: what a save says of somebody, which was kept but could not be read |
| `f4_game::game`, `f4_game::saved` | Only the calls, see below |
| `f4_gameplay::commands::running` | Conditions ask `Engine`. Who is from a leveled list has a race, sex and class now |
| `f4_oracle::settings` | `Game::set_settings` gives the game the settings of the plugins |
| `tests/{commands, save_load, actor_values, record_values}` | New tests beside the helpers that they share. `commands/running.rs` and `people_changing.rs` expected "not there yet" from commands that work now |

## What goes where, and why

`Engine::people` is `f4_gameplay::people::People`, a table for each part by `ActorKey`. `Engine::inventories` is beside it, as containers have things too.

| The original | Here | Why |
|---|---|---|
| `TESNPC` of somebody, or the one that the game makes for leveled people | `bases` and `appeared` | A script that changes a base changes it for everybody made from it, so both have to be reached |
| `Actor::AVStorage` and the delays in `MiddleHighProcessData` | `values` | One type has both already |
| Perks in `MiddleHighProcessData`, and in `PlayerCharacter` | `perks` | The same for everybody |
| `Actor::AddedSpellsA` | `spells` | |
| Life state, killer and bleedout in `Actor` and `HighProcessData` | `lives` | |
| `AIProcess` and its level | `levels` | `f4_ai::levels` keeps it. Everybody begins with the least attention, and nobody raises it yet |
| `BGSInventoryList` | `Inventories` | |
| `ExtraFactionChanges`, ghosts and the like | `References::extra`, as before | Records and saves say them |
| Level of the player in `TESNPC` 7 | `bases`, number 7 | As the original |
| Level of `BGSEncounterZone` | private in `People` | `f4_world::cells::Zones` has no level |

What waits for others is in lists that `forget_news_of_people` empties in each frame: `consequences`, `deeds`, `perk_results`, `news`, `Inventories::events`.

**Places for the others:** `2-equipment` sets the marks in an inventory and answers `Somebody::armor_rating`. `2-player-story` puts its state beside `perk_points`. `2-trade` has `Inventory::refill` with what was invested. `2-fighter` fills the fields of `State` and `Scene` that say who fights whom.

## Coming and going

1. Everybody who came with a cell, in its order: parts by chance, then templates from leveled lists for the level of the place, then parts again, perks, life.
2. Then everybody and every container in the cell is filled, if chance has a part in it.
3. A save comes before that: `load_bases`, then `load_items` and `load_person` for each, then `let_come`.
4. Who leaves with their cell waits under their number if anything about them is not as their record says. A reset of the cell forgets it.

Who is always there, but far away, gets templates when the game begins, and things when their cell is loaded.

## For the session `wire`

- `Game::new` calls `begin_with_people` and `let_come`; `Game::follow` calls `load_people` and `let_people_follow`; `Stage::Actors` calls `let_people_recover`; `begin` empties the lists. These five are in.
- Whoever deletes a reference for good has to call `Engine::forget_person` first.
- Whoever puts somebody into the world in another way than by a cell has to call `let_come`. Until then, nobody knows who they are.
- `Engine::people.difficulty` has to follow the setting.
- The reference of the player exists now (`0x14`). Nobody moves it: `position` has to follow `Viewpoint`, and the cell too.
- To write a save: `keep_people` before `SavedReferences::saved`, with `Engine::saved_items` for the inventories. No save is written by the program yet.

## Commands

These do all of what the original does, and are `ported`: `SetValue`, `ModValue`, `ForceValue`, `RestoreValue`, `UpdateLevel`, `SetClass`, `DuplicateNPCStats`, `SetEssential`, `AddFormToLeveledList`, `RevertLeveledList`, `AddPerk`, `RemovePerk`.

These work, but something is missing, so their rows stay `todo`:

| Command | Missing |
|---|---|
| `DamageValue` | A limb that gets crippled: whether somebody lies or can move |
| `KillActor` | People whose torso bursts: then the command says that it is not there |
| `ResurrectActor`, `SetNoBleedoutRecovery` | The body |
| `AddItem`, `RemoveItem`, `RemoveAllItems` | Dressing anew, messages, and things that cannot be taken away (see below) |
| `AddSpell`, `RemoveSpell` | Abilities do not begin to work, as no magic does |
| `ResetInventory`, `SetLevel` | The model, and wearing |

All others still wait for what `notes/2-commands-people.md` names: fights, packages, graphs, drawing, riding, talk. Conditions that still answer "not there yet" are in the lists behind `unknown!` in `commands/running/people.rs` and `world.rs`.

## Proof

| Test | What it compares | Result |
|---|---|---|
| `record_values::templates::arriving` (C1) | 1,757 people with leveled templates, 20 levels, 4 seeds, all ways to be placed: the game chooses, and `let_come` with the same dice, plugin settings and legendary odds | 66,768 arrivals the same: templates, conditions, count since the last legendary one |
| `actor_values::people::in_engine` (C1) | People without templates who came into the engine: 192 values each, after a permanent change of each | 331 of 992 people the same, bit for bit, and all 992 with `F4_ALL_PEOPLE=1` |
| `save_load::people` (B) | All in the world of the four saves after visits to 8 places: taken over, saved, hurt, saved and loaded into another game | 1,816 people of whom the save says all, 4,838 from leveled lists and every inventory are the same again. The level of the player is that in the header of the save |
| `commands::people_changing` | About 60 lines typed into the running game | As worked out by hand |
| `people::tests` in `f4-gameplay` | Seven tests without the game. In one, a hundred people and chests come, change and go, three times | Nothing of them is left |

The review against the rules found two errors of its own, which are repaired: parts that a save has of somebody were chosen anew, and how rare legendary people are did not follow the plugins.

### Planted errors

23, one at a time. 13 were found at once. Of the ten others, one was in a line that did nothing, and the line is gone. Eight showed what the tests did not look at, and are found since: who thinks after they are gone, dice that are not put back, health of exactly 0, things after coming back to life, health and skills after a new level of the player, who lives in a save, and owners of things that are all taken.

**One is still missed:** parts of somebody who is put together after templates were chosen (robots). The made-up people have no parts, and the comparison with the game leaves those with parts out.

## Not tested, and not done

- **4,900 of the people in the saves think**, also the player. `f4_save` keeps how they are as bytes, behind what they think. So their health, perks and spells after loading are those of their record, and the save gets the old bytes back. Without a reader for the part behind `OnlyActor::Thinking`, a loaded player has their level and things, but not their experience or health.
- People of whom no save has said anything are still in `SavedForms::left_out`.
- Things were not compared with the game's whole chain: `2-inventory` and `2-weapons-made` compare filling and parts, with other dice. Perks and factions of people who came are those types too, and have their tests there. 137 people with parts are left out of the first test for the same reason.
- **Conditions of perks do not count for values.** Six entries of the official plugins at the five places that values ask have some, among them the first two ranks of Ghoulish.
- Asking for a value does not keep the base that was worked out, as the original does; changing does. It can only be seen if the source of a base changes without telling.
- The robots' leveled lists from parts, power armor in which people begin, and scripts of templates.
- `RemoveAllItems` in the original skips what a method of the object forbids. Which one that is, is not known, so all goes.
- Only the player, and people whose cell is loaded, recover. All but the player die at once, as the original does far away.
- The running program with a window.

**Found in another test:** in one process, `commands` fails in `display::*` and `settings::*` after `changing::*`, as the stand-ins for printing of the latter stay. Each alone passes, as the gate runs them. I did not check whether the train had this before, but none of the files involved are changed here.

## Decisions

- **Nothing answers for somebody who has not come**, rather than what the leveled list would say.
- **A save wins over chance, and over perks**: abilities that perks give are only added to people of whom no save spoke, as saves list them among the learned spells.
- **Two more questions are answered with no**: whether somebody has a model, and nothing is done for markers of quests, as nobody keeps either.
- **Who becomes somebody is decided when they come, also if they are always there.** The original does that when it reads them too.

## Rows for CHANGES.md

None. What is missing is above, and nothing differs on purpose.

## What comes next

1. **Magic on people**: `World` and `Deeds` (about 155 methods) over `Engine`, `ActiveEffects` as one more table, abilities on arrival, and time for effects and drugs. Conditions of perks need the same: somebody who can ask conditions about a game that is being changed.
2. **What somebody who thinks is like in a save**: the layout behind `LastThought`, for the player above all.
3. **Scripts**: `Engine` has neither `f4_script::Surroundings` nor the `Marks` of scripts, so `Values`, `Things` and the functions of `Actor` have nobody to run on. With those, each method is one call: `Engine` has the functions.
4. **Attention**: `f4_ai::levels::People` for `Engine`, then `near`, `is_processed`, slow deaths and bleedout.
5. **Crimes**: `f4_gameplay::crime::people::People` needs who notices and who fights.
6. Values of things that are nobody.

## Ledger

`C` is `crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way`, and `P` is `f4_gameplay::commands::people`.

```text
ported | P::values::change_value C | 0x1404f0f90 0x1404f1180 0x1404f2b90 0x1404f15c0
ported | P::values::update_level C | 0x1405017b0
ported | P::values::set_class C | 0x140500f30
ported | P::values::copy_class_and_level C | 0x140503ba0
ported | P::life::set_essential C | 0x1404f2ec0
ported | P::things::add_to_list C | 0x140511880
ported | P::things::revert_list C | 0x140511ab0
ported | P::magic::add_perk C | 0x140504af0
ported | P::magic::carry_out C | 0x140504c10
ported | f4_forms::inheritance::CompletePeople::take_vitals (as before, it moved) | 0x1405b8d30
ported | f4_gameplay::people::asking::Engine::level untested | 0x140d79e90
ported | f4_gameplay::people::asking::Engine::is_child untested | 0x140da7660
ported | f4_gameplay::people::asking::Engine::is_invulnerable untested | 0x14014bf00
ported | f4_gameplay::people::asking::Engine::is_ghost untested | 0x14014bf10
ported | f4_gameplay::people::changing::Engine::set_player_level crates/f4-gameplay/src/people/tests.rs::others_follow_the_level_of_the_player | 0x140ea1b30 0x140df76a0
```

Still `todo`, as only a part is here: `CalcTemplateForRef` (`0x140148c40`: scripts, race of the body, guards and mounts), `InitInventoryIfRequired` (`0x1403fd7c0`: power armor), `Actor::ResetInventory` (`0x140d79120`), `RemoveAllItems` (`0x1403fe6d0`), `AddSpell` and `ForEachSpell` of actors (`0x140e10890`, `0x140e14500`: magic that begins, leveled spells).
