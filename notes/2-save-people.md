# 2-save-people: what a save says about people, quests and the rest (V1c)

No new dependency. Needs `2-save-forms`, which was not in `main` and is merged into this branch.

Two files of that slice changed besides the new ones: `base_actor.rs` has the face now, which was missing there, and `fields.rs` knows `u64`. One test in `extra.rs` used a changed face as its example of something that is not known. It checks now that the face is read; that unknown things stay as bytes is still tested in `reference.rs` and `form.rs`.

## Result

- **`f4_save::ChangedForm`** reads the contents of a changed form of any of the 50 kinds, and writes them again. People, quests, scenes, cells, locations, factions, lists, projectiles and so on have a type each, in a file each. Each kind has its bits as flags with names.
- **`f4_save::PartContents`** does the same for the 34 parts of global data. 29 have types. Five stay bytes, see below.

## All kinds of forms in the four saves

Every one is read to the last byte and gives the same bytes again.

| Kind | Number | | Kind | Number |
|---|---:|---|---|---:|
| REFR | 26,622 | | FACT | 73 |
| ACHR | 14,840 | | LCTN | 57 |
| NPC_ | 3,599 | | SMQN | 48 |
| QUST | 3,066 | | PHZD | 37 |
| INFO | 1,129 (only bits) | | ECZN | 14 |
| FLST | 386 | | INNR | 12 |
| CELL | 340 | | LVLN | 11 |
| LVLI | 231 | | BOOK | 2 |
| SCEN | 230 | | PGRE | 1 |

- REFR and ACHR are those of `2-save-forms`, with what stays as bytes there.
- The other 32 kinds do not occur. Their layouts are from the C++, and the game reads the same from made-up bytes.
- Only one thing of all kinds here stays as bytes: a package that the game itself made (`PACK`). It has places, targets and data of procedures, which belong to the AI. None is in the saves.

## Global data that stays as bytes

| Part | Why |
|---|---|
| Processes (100), Combat (101) | What actors think, for the slice about the AI |
| Scripts (1001) | For the slice about the script machine |
| Temporary effects (1000) | Decals with parts of meshes, and states of animation graphs |
| Poses of animation objects (1002) | States of animation graphs |

## Proof

Eleven tests in `crates/f4-oracle/tests/save_people.rs`, all ignored as they need the executable, saves or plugins, and 18 new ones in `f4_save` that need nothing. Together the eleven take about 3 seconds in debug.

- **B:** all 50,698 changed forms and all 136 parts are read to the last byte, and give the same bytes.
- **B, with `Fallout4.esm`:** forms that saves name have the type that their use asks for, for 27 uses and 15,631 forms: a class is a `CLAS`, the color of hair a `CLFM`, the meaning of a link between locations a `KYWD`. So these fields did not change places, which the same bytes cannot show.
- **B:** the player is in the cell that the save has as the middle of those loaded, or next to it; the number of the next form is free; the hour is one of a day; worlds of cells are in the list of worlds.
- **C1:** the game's own `LoadGame` of all 48 kinds besides REFR and ACHR takes as many bytes as we do, for up to 60 made-up contents each, and has the same values in its objects afterwards.
- **C1:** the same for a scene with all seven kinds of actions, a quest with everything that can change, and a person with a face, all written by us, with different values nearly everywhere.
- **C1:** the same for 25 parts of global data. Input layers have been compared with the game in `input.rs` since.
- **C1:** each of the game's kinds of events that can start a quest, with its details.
- **C1:** the bits of each kind have names in the game exactly where they have some here, but for five that the game uses without a name (`INFO` 30, `FACT` 30, `LCTN` 28 and 29, and the teleport of doors for `PHZD`).
- **C1:** where a cell is, for all combinations of its bits.

**Planted errors:** 29, such as two fields that changed places, a list with another kind of length, or a wrong bit. 27 of them compiled with the tests against the game, which found 25. The plain tests found 19. Only the plain ones found two: which forms count as made by the game, and the two numbers of an input layer. One compiled with neither, and one (the time of a short reference) only with the plain ones, which missed it.

## Decisions

- **Contents are plain data.** Loading them into the running game is the work of whoever owns the things. So rows of `LoadGame` that also change living objects stay `todo`.
- **Bits are given and not stored**, as in `2-save-forms`.
- **A cell that the player saw but never left** does not say whether it is outdoors; the original asks its record. Here the one is right that reads everything. Without a name, the two can never have the same length.
- **The world of a cell stays a place** in the save's list of worlds, as `Reader` only has the list of forms.
- **An unknown state of an objective, kind of action, or kind of detail is an error.** The original would take the number as it is, or read on at a wrong place.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A save with a scene whose action has a kind that does not exist, or an event whose detail has one | Crashes for the action, and goes on without the detail | Is an error | Broken saves only | `what_has_no_meaning_is_an_error` in `crates/f4-save/src/form.rs` |

For "Found, and not changed yet":

| What | Why it waits |
|---|---|
| The people who take empty places of scenes are saved, but the original forgets them as soon as it has read them | Whoever loads scenes decides whether to keep them |

## Found out

- **Rotations of projectiles are quaternions** in a save, although the game has matrices. The one grenade of the saves showed it.
- `FACT` bit 30 is the day on which merchants of the faction last got new goods.
- **`INFO` bit 30** sets the flag 0x4000 of the line in the running game. Who reads that flag was not looked for.

## Not tested

- **Links to forms are not compared with the game**, as it finds no form in the test, except where it keeps their numbers. The test with `Fallout4.esm` covers 27 uses. Others, such as the owner of a hazard or who shot, are only read from the C++.
- Layouts before 68, as no save has one.
- The functions for the place of the player and for held buttons need the running game, so these two parts are only compared with real saves.
- Of animations that belong together, and of magic that the game made, no save has any. The game read those that we wrote.
- Nothing was put into a running world, and no save that we wrote was given to the original.

## Ledger

165 rows, by `cargo xtask mark -` with these lines (columns separated by tabs). `0x141b22310` and `0x140076280` were marked by others at the same time, and their rows were kept.

```text
ported	f4_save::reference::FormFlags crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140152a00
ported	f4_save::form::ChangedForm::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140149cf0 0x14014cfa0 0x140167ce0 0x1405a2a40 0x1405bb310 0x1402a4f70
ported	f4_save::form::ChangedForm::read crates/f4-oracle/tests/save_people.rs::the_game_reads_what_we_write	0x14014d060 0x140167e20 0x1405a2ac0
ported	f4_save::form::ChangedForm::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x1405d8020
ported	f4_save::quest::TextSet crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140574880
ported	f4_save::quest::TextSet crates/f4-oracle/tests/save_people.rs::the_game_reads_what_we_write	0x140574a50
ported	f4_save::quest::StoryEvent crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x1407ec760
ported	f4_save::quest::StoryEvent crates/f4-oracle/tests/save_people.rs::events_have_the_details_of_their_kind	0x1407ec940
ported	f4_save::scene::ChangedScene::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x14058e710
ported	f4_save::scene::Action::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140597830 0x14059a240 0x14059c240 0x14059d460 0x1402c36d0 0x1402c5d80 0x1402c7bd0 0x1402c8df0
ported	f4_save::scene::Action::read crates/f4-oracle/tests/save_people.rs::the_game_reads_what_we_write	0x1405977c0 0x14059d3d0 0x1402c36c0 0x1402c5d00 0x1402c7ad0 0x1402c8d40
ported	f4_save::scene::Phase crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x14059f7d0
ported	f4_save::scene::Phase crates/f4-oracle/tests/save_people.rs::the_game_reads_what_we_write	0x14059f770
ported	f4_save::quest::QuestNode::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x1407f6420
ported	f4_save::quest::QuestNode::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x1407f64e0
ported	f4_save::cell::ChangedCell::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x1403c0a00 0x140d570c0 0x140d57190
ported	f4_save::cell::ChangedCell::read crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140d570f0 0x140d57280
ported	f4_save::cell::ChangedCell::read crates/f4-oracle/tests/save_people.rs::cells_are_where_the_game_finds_them	0x140ceaaa0 0x140ceab70 0x140ceadf0
ported	f4_save::form::ChangedForm::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140382070 0x140372ed0 0x1405a59f0 0x140165d30 0x1404b0d50 0x14015d490 0x14031ce40 0x14031bf00 0x1402d3420
ported	f4_save::form::ChangedForm::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140382260 0x140372f70 0x1405a5b40 0x140165e20 0x1402d34a0
ported	f4_save::faction::ChangedRelationship::write crates/f4-save/src/form.rs::who_made_a_form_can_decide_what_is_saved	0x140588d50
ported	f4_save::list::AddedEntries::write crates/f4-save/src/form.rs::lists_count_in_three_ways	0x14031ed40
ported	f4_save::form::ChangedForm::write crates/f4-save/src/form.rs::things_have_what_their_kind_saves	0x140169cc0 0x14030d250 0x140344d50 0x140321d50 0x140075ac0 0x1405a3580
ported	f4_save::form::ChangedForm::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140169d20 0x14030d290 0x140344d90 0x140321d90 0x140075b10 0x1405a3590
ported	f4_save::item::ChangedBook::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140337140
ported	f4_save::item::ChangedBook::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x1403371b0
ported	f4_save::item::ChangedActivator::write crates/f4-save/src/form.rs::things_have_what_their_kind_saves	0x1403292b0 0x140306390 0x140308600
ported	f4_save::item::ChangedActivator::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140329300 0x1403063e0 0x140308610
ported	f4_save::projectile::ChangedHazard::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140fbbb30
ported	f4_save::projectile::ChangedHazard::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140fbbcc0
ported	f4_save::projectile::ChangedProjectile::write crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x140fb99d0
ported	f4_save::projectile::ChangedProjectile::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140fb9a10 0x140fa57d0
ported	f4_save::projectile::FlightKind::write crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140fa24e0 0x140fa3430 0x140fa57c0 0x140fa7cd0 0x140fb8180
ported	f4_save::projectile::FlightKind::read crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140fa2530 0x140fa3490 0x140fa7e10 0x140fb8210
ported	f4_save::projectile::Impact crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x140fc8680
ported	f4_save::projectile::Flight crates/f4-oracle/tests/save_people.rs::forms_are_read_and_written_again	0x1402abb20
ported	f4_save::projectile::Flight crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_forms	0x1402abb70
ported	f4_save::item::MagicEffect crates/f4-oracle/tests/save_people.rs::the_game_reads_parts_that_we_write	0x14006cb60 0x14006d0a0 0x14006d110
ported	f4_save::item::CreatedMagicItem crates/f4-oracle/tests/save_people.rs::the_game_reads_parts_that_we_write	0x140d15990
ported	f4_save::sky::Weather::write crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140654a90
ported	f4_save::sky::WeatherEffect crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x14072e650 0x140c7c280
ported	f4_save::sky::WeatherEffect crates/f4-oracle/tests/save_people.rs::the_game_reads_parts_that_we_write	0x14072e730 0x140c7c390
ported	f4_save::sky::EffectController::write crates/f4-oracle/tests/save_people.rs::the_game_reads_parts_that_we_write	0x140c7d2b0 0x140c7d690
ported	f4_save::sky::EffectController::read crates/f4-oracle/tests/save_people.rs::the_game_reads_parts_that_we_write	0x140c7c840 0x140c7d3a0
ported	f4_save::sky::Audio crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140c8e9d0 0x140c8f170 0x140c90680 0x140e90170
ported	f4_save::quest::StoryTeller crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x1407f9d40 0x1407fb570
ported	f4_save::quest::StoryTeller crates/f4-oracle/tests/save_people.rs::the_game_reads_parts_that_we_write	0x1407fb670
ported	f4_save::quest::StoryEvents crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x1407ed6e0
ported	f4_save::quest::StoryEvents crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x1407ed790
ported	f4_save::quest::SharedQuests crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x1405d94d0 0x14058f810
ported	f4_save::quest::SharedQuests crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x1405d9520 0x14058f8a0
ported	f4_save::location::SharedLocations crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140381960
ported	f4_save::location::SharedLocations crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x140381ae0
ported	f4_save::player::SpokenLines crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140623960
ported	f4_save::player::SpokenLines crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x1406239a0
ported	f4_save::player::KnownIngredients crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140075790
ported	f4_save::player::KnownIngredients crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x140075800
ported	f4_save::player::KnownStations crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140cc0e80
ported	f4_save::player::KnownStations crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x140cc0ed0
ported	f4_save::player::Interface crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x1412bdb60 0x141276e30 0x141277600 0x141270960 0x140b81fb0
ported	f4_save::player::Interface crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x141276f40 0x1412777a0 0x141270af0
ported	f4_save::player::Conversation crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140ca4270
ported	f4_save::player::Conversation crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x140ca4510
ported	f4_save::player::Statistics crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140d55870 0x140d55c60
ported	f4_save::player::InputLayer crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x141b22310
ported	f4_save::people::ActorCauses crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140699f60 0x14069a0e0
ported	f4_save::people::ActorCauses crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x14069a1b0
ported	f4_save::people::Formations crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x14001a710 0x14001a930 0x140019680 0x140019760 0x140019930
ported	f4_save::people::SceneFillers crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x14002a210 0x140029f00
ported	f4_save::people::Explosions crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140faa520
ported	f4_save::people::Explosions crates/f4-oracle/tests/save_people.rs::the_game_reads_the_same_parts	0x140faa620
ported	f4_save::player::SlowTime crates/f4-oracle/tests/save_people.rs::parts_are_read_and_written_again	0x140fe5c40
generated	f4_save::player::KnownStations	0x140ccb050
generated	f4_save::quest::SharedQuests	0x1405e9c20
generated	f4_save::player::KnownIngredients	0x140076280
generated	f4_save::sky::Audio	0x140c93ce0
generated	f4_save::location::SharedLocations	0x1403850d0
generated	f4_save::base_actor::Face	0x1405c70a0
dropped	it does nothing in this version of the game	0x1401838d0 0x1401838e0 0x140d3cb80 0x140d3cb90
```

Where the path is a type and no function, a macro writes its `read` and `write` from the list of its fields.

Not marked:

- `LoadGame` of people, quests, scenes, cells, lists of forms, leveled lists, relationships, projectiles, globals, statistics and the sky: they also change living objects, or look some up. The layouts are done.
- `SaveLocationData`, `TES::SaveGame`, `SaveGlobals`, `SaveEffects`, `SaveAllSkyCellIDs`, `AnimationObjects::SaveGame` and the like: they collect what is saved from the running game.
- `AITimeStamp`: whoever loads has to add the clock of the AI.

## Slices that should follow

1. **Loading these types into `f4_world` and `f4_gameplay`**, now that each has its data: globals, statistics and weather first, then quests with their aliases.
2. **Processes, combat and packages that the game made**, with the slice about what actors think.
3. **Temporary effects**: bullet holes and the like, once the scene can keep them.
4. `f4 inspect` could show a changed form with its parts, as all of them have `Debug`.
