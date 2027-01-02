# 2-after-reading: what the game does with forms when it has read all plugins

No new dependency. Began at `claude/2-train5`, which is in `main` by now. Slice 1 of `notes/2-map-forms.md`.

## What is done

`Forms::finish` does for all forms what the game's `InitItem` does. It is called once, after the last `Forms::load`.

The game replaces numbers by pointers there. Here, links stay numbers, and following one that leads nowhere gives nothing. So only the rest is left, and each type has it beside its record, in `FormType::link`:

- **Lists lose what does not exist**: keywords, factions, perks, spells, items, effects, packages of scenes, tracks. Two kinds (models of armor, other races of a model) put the last entry in the place of a lost one, which changes the order, and the order counts.
- **Links whose type does not say enough** are taken away if the other form is none of the types that the game wants, such as what a plant gives.
- **Sounds**: a link to a sound in the world (`SOUN`) becomes one to what is heard (`SNDR`).
- **Labels** that are of another kind than the field asks for are taken away.
- **Values**: limits of weapons, explosions, projectiles, echoes and music; the flags of things that explode when they break, and of effects that make walls or bound weapons; decals that impacts take from textures.
- **From other forms**: levels of templates from the templates that they add to, and in `finish.rs` what depends on forms of the same type: armor from other armor, scrap at the price of its components, answers from their groups, extra parts of heads, and scenes in which the player talks.

`form/number.rs` has the numbers that the game has for types, and for types of objects. `finish::OBJECTS` are the 42 types of what the game calls bound objects.

What the brief wanted to be put right:

| What | Now | Compared in |
|---|---|---|
| `EncounterZone::highest_level` | `u8`, as `level_for` already took it | `simple.rs`, `levels.rs` |
| `SpecialPackages::default` | A link to a `FormList` | `people.rs` |
| `HeadPart::flags`, bit 8 | `HeadPart::IS_EXTRA`, and the constants for men and women | `head_parts.rs` |
| Order of `WorldLocation::cells` | `Forms::squares`: `Forms::load` notes for each square of land which location claimed it last. `Territories` uses it | `locations.rs`: 891 squares from 698 records, `DLCRobot.esm` among them |

## For others

- **Nobody calls `Forms::finish` yet.** The places that load plugins (`crates/f4/src/view/load.rs`, `f4-world`, tests of other crates) are not files of this task. It is one line behind the last `load`. Until then, lists keep what does not exist, as before.
- `f4_world::places::Atlas` can take its squares from `Forms::squares`, and then be made from finished forms at once.
- Two rules are not built again, as they are in `f4-ai`: attacks for a race (`with_those_of_race`) and the packages of every day (`everyday`).
- `f4_gameplay::dialogue` leaves topics without a branch out by itself (`quest_of`). Finished topics have no quest then, so it does no harm twice.
- What tells others is left out, as the brief says: topics and scenes tell their quest about them, and effects tell the actor values.

## Proof

All C1, in `crates/f4-oracle/tests/record_values/`. It needs `exe plugins`.

`compare` has a second part, in `linked.rs`. All official plugins of the owner and a made-up one are read in their order, here and by the game: it makes each form, runs its own `Load` and then its own `TESForm::InitItem`. Then the same comparison runs again that the records have. For that, the memory of a form gets numbers in the place of addresses for a moment.

The made-up plugin (`linked/made_up.rs`) has 150 to 375 forms of each type, like those of the owner. Some links lead nowhere, some to another type, some to what the game nearly takes, and some to other made-up forms. Values are out of range. There are chains of armor, templates and scenes, groups of answers, and perks with lists of items. The first version of it had 40 of each type and passed; better ones then showed thirteen more rules, so its quality matters more than the number of the owner's forms.

- 106 types and about 266,000 forms are compared like this.
- It ran with 20 other random seeds, too. Seventeen had no difference. With three, the game itself crashed on a made-up condition.
- `form_numbers.rs` asks the game's factories for the numbers, and its own `dynamic_cast` for the objects.
- Seven unit tests (`finish.rs`, `store.rs`, `impact.rs`) run without the game, also in CI.
- **Which functions the tests reach was measured**, not guessed: each test ran once with a breakpoint on each of the 557 functions. Rows are `ported` only if their test ran them and compares what they write.

Not linked against the game, only compared as records: land, cells, what is placed in them, packages, regions, worlds, races, quests, nodes of the story manager, locations, actor values and default objects.

### Time

On four cores, the whole suite took 3 min 53 s before, and takes 2 min 29 s now with the second part (debug, shared crates optimized for this measurement). With the profiles of the repository it takes 4 min 27 s in debug and 1 min 19 s in release. That is still more than the minute that `common.md` wants for eight threads; most of it are cells, land and what is placed, for which the game can only do one thing at a time. Of large types, `compare` now reads and changes a share of the records, and always the first ones with each field; of types with more than 20,000 forms the second part takes every eighth, and all made-up ones; leveled lists are asked in turns. `F4_ALL_RECORDS=1` takes all: 7 min 16 s, all 87 tests pass.

`Game::number_forms_from` in `crates/f4-oracle/src/records.rs` is new. `record_values` begins the numbers of its forms at `0xa00000` with it, above those of `Fallout4.esm`. Before, a long run reached numbers of the owner's forms, and the game, which keeps some things by number, mixed them up. All other tests keep their numbers: `everything_happens` in `using_things` wants a message that comes up once in 20,000 tries, and fails with others.

### Planted errors

30 errors in the rules, one at a time. In the end, the tests found all of them. 14 slipped through at first, as no made-up form had such a case; each led to better made-up forms, and not to an exception. Two more changed nothing, because the code there was not needed; it is gone.

## Found on the way

- Conditions of an effect that does not exist go to the effect before it, even to that of another record if it was the first.
- Lists of pairs (damage, resistances, components, actor values, chances of labels) keep any form that exists, of whatever type.
- Armor that is made from other armor takes nearly all from it, also kinds of damage and actor values. Of models, it only takes the file and the color, not the swapped materials.
- Armor takes no places for parts that do not exist from its base, but keeps its own.
- A scene without its quest loses its actors, phases and actions. If it only lacks one actor, the others move up, and get the bits of those before them.
- An empty list of special packages counts as none.
- Collections do not use the path in their record, but `SCOL\<plugin>\CM<number>.NIF`.
- The reset time of a group of answers can lose 1 on the way to its answers, by rounding.
- The game keeps the number of a missing footstep of armor. Here it is a link to nothing.
- A topic that the player says belongs to no quest if it has no branch. The quest itself drops it.
- A compound sound and the radio of a scene take no sounds in the world, although nearly everything else does.
- For the game, an action is a keyword, a key is a misc item, and what physics can move is a static. Links here have one type, so `Link<Keyword>` to an action stays in such a list, and gives nothing when it is followed.
- An entry of a terminal for a terminal does not take a holotape, and the other way round. `MenuEntry::is_for_holotape` says which it is.
- Idles lose a parent that is an action. Here, `Idle::parent` keeps it: who looks for an idle there finds none.

## Rows for `CHANGES.md`

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Conditions of a magic effect that does not exist, if it is the first of its record | Count for the last effect of the record that was read before | Are lost | Mods with such a mistake | `linked.rs` empties that memory of the game |
| Armor that is made from itself, by way of others | Never ends, and crashes | Stays as it is in its record | Mods with such armor | `armor_takes_what_its_base_has_from_its_base` in `crates/f4-forms/src/finish.rs` |
| Scenes that are their own templates, by way of others | Never end, and crash | End. Whether the player talks is then what the last of them says | Mods with such scenes | `scenes_need_a_quest_with_their_actors`, same file |
| Templates of objects that add to each other in a circle | Never ends | Have no levels | Mods with such objects | None |

## The ledger

455 rows: 387 `ported`, 68 `dropped`. Of the 557 of the slice, 47 were closed by others, and 55 stay open:

| Open | How many | For |
|---|---|---|
| `CopyComponent` of parts of forms that no armor has, and `TESForm`'s | 14 | Who makes forms while the game runs. Here it is `Clone` |
| Icons: `BGSMessageIcon`, `TESTexture` | 5 | The interface. No type keeps them yet |
| Names of factories | 5 | `2-form-basics` or the console, which shows them |
| Soul gems, shouts, words, eyes, menu icons, old scripts | 13 | Nobody: none of the seven plugins has such a record |
| Tints of races and `TESRace::InitItemImpl` | 9 | `looks` and races |
| Locations, default objects | 3 | `2-places` and `2-form-basics`. They need references and all types |
| The rest: `OLD_PART_DATA` (old bodies), textures from materials, lists of weathers, loaders of cells, callbacks of scenes and quests | 6 | The slices of their files |

`cargo xtask mark -` with these lines (tabs between the three parts). `V` is `crates/f4-oracle/tests/record_values`.

```text
dropped  it does nothing: it only returns  0x140046da0 0x140046db0 0x140046dc0 0x140048cb0 0x140048f40 0x140049970 0x140049db0 0x140049fa0 0x1400528d0 0x140052a30 0x140054a10 0x140054d00 0x140054da0 0x140054fe0 0x140055430 0x1400557b0 0x140138150 0x140138a20 0x140138a30 0x140138e30 0x14013f3e0 0x140140fb0 0x1401412d0 0x140142140 0x140146430 0x140146e50 0x140147200 0x14014e570 0x14014fa50 0x140150470 0x140152130 0x140152140 0x140152220 0x140159770 0x14015afa0 0x140161fd0 0x140164d10 0x140166880 0x140169190 0x140169a80 0x14016a230 0x1402eade0 0x1402ec450 0x1402ec460 0x1402ec590 0x14031b680 0x1403468c0 0x140563910 0x14056e9b0 0x1405735d0 0x140573830
ported  f4_forms::form::FormType::again V/equipment.rs::armor_means_the_same  0x140046e70 0x14004a000 0x140052d30 0x140054500 0x140140fc0 0x14014d6c0 0x140152230 0x14015fe50
ported  f4_forms::part::Part::read V/parts.rs::parts_and_ammo_mean_the_same  0x140048f80 0x1402f23b0
ported  f4_forms::magic::Ingestible V/magic.rs::magic_means_the_same  0x140049960
ported  f4_forms::magic::Ingestible::link V/magic.rs::magic_means_the_same  0x1400499a0
ported  f4_forms::item::Item V/items.rs::items_mean_the_same  0x140049b50
ported  f4_forms::form::FormType::again V/items.rs::items_mean_the_same  0x140049b60 0x140336210 0x140344640
ported  f4_forms::item::Item::link V/items.rs::items_mean_the_same  0x140049b90
ported  f4_forms::furnishing::Container V/furnishings.rs::furnishings_mean_the_same  0x140049da0 0x1400544f0 0x140338fb0
ported  f4_forms::store::Table::get V/furnishings.rs::furnishings_mean_the_same  0x140049dc0
ported  f4_forms::equipment::Equipment V/equipment.rs::armor_means_the_same  0x140049ff0 0x140138e10 0x14013f3d0 0x14014fa40 0x140150450
ported  f4_forms::store::Table::get V/equipment.rs::armor_means_the_same  0x14004a010 0x140052e70 0x140054a60 0x140055530 0x140138e40 0x14013f3f0 0x14014d720 0x140164d70
ported  f4_forms::equipment::Armor::copy V/equipment.rs::armor_means_the_same  0x14004a080 0x140138a40 0x140138f10 0x14013f460 0x140146e60 0x14014d760 0x14014fa60
ported  f4_forms::model::SwappedModel::copy V/equipment.rs::armor_means_the_same  0x140052f20
ported  f4_forms::furnishing::Container::link V/furnishings.rs::furnishings_mean_the_same  0x140054510
ported  f4_forms::form::Form V/equipment.rs::armor_means_the_same  0x140054a00
ported  f4_forms::form::Form::read V/equipment.rs::armor_means_the_same  0x140054a20
ported  f4_forms::form::FormType::again V/furnishings.rs::furnishings_mean_the_same  0x140054db0 0x14014e580 0x14033b140
ported  f4_forms::class::Properties::link V/furnishings.rs::furnishings_mean_the_same  0x140054e70
ported  f4_ai::packages::rules::attacks::with_those_of_race untested: only asks for the attacks or takes those of the race; `package_rules.rs::people_have_the_same_attacks` is about the rest  0x140138260
ported  f4_forms::equipment::Armor V/equipment.rs::armor_means_the_same  0x140138a10 0x14014d660 0x140164d00
ported  f4_forms::destructible::Destructible::link V/equipment.rs::armor_means_the_same  0x140139bd0
ported  f4_forms::furnishing::IdleAnimations V/head_parts.rs::head_parts_messages_and_markers_mean_the_same  0x14013feb0
ported  f4_forms::furnishing::IdleAnimations::link V/head_parts.rs::head_parts_messages_and_markers_mean_the_same  0x1401400c0
ported  f4_forms::magic::MagicEffect V/magic.rs::magic_means_the_same  0x140142130
ported  f4_forms::magic::MagicEffect::link V/magic.rs::magic_means_the_same  0x1401421a0
ported  f4_forms::person::SpecialPackages::link V/people.rs::people_mean_the_same  0x140145cb0
ported  f4_forms::person::Person::link V/people.rs::people_mean_the_same  0x140146630 0x140148490 0x140166c80
ported  f4_forms::item::ItemSounds V/equipment.rs::armor_means_the_same  0x140146e30
ported  f4_forms::item::ItemSounds::link V/equipment.rs::armor_means_the_same  0x140146eb0
ported  f4_forms::person::Person V/people.rs::people_mean_the_same  0x1401471f0
ported  f4_forms::store::Table::get V/people.rs::people_mean_the_same  0x140147260
ported  f4_forms::form::FormType::again V/people.rs::people_mean_the_same  0x14014c990
ported  f4_ai::packages::rules::everyday untested: only calls what `package_rules.rs::lists_keep_the_same_packages` is about  0x14014ca10
ported  f4_forms::item::Contents::link V/furnishings.rs::furnishings_mean_the_same  0x14014e310 0x14014e700
ported  f4_forms::equipment::Equipment::keep_enchantment V/equipment.rs::armor_means_the_same  0x140150480
ported  f4_forms::form::number::object_number V/form_numbers.rs::types_have_the_same_numbers  0x140151b20 0x1402a2be0 0x1402cb0c0 0x1402cdfd0 0x1402d1ac0 0x1402d24b0 0x1402d5bc0 0x1402d8800 0x1402da7d0 0x1402ddf50 0x1402e0410 0x1402e11c0 0x1402e40f0 0x1402e51f0 0x1402e6cb0 0x1402e74b0 0x1402ea3c0 0x1402ec580 0x1402ee350 0x1402ef720 0x1402f0260 0x1402f14f0 0x1402f6770 0x1402f8d50 0x1402f9570 0x1402fbba0 0x140304e80 0x14030a210 0x14030e800 0x14030fda0 0x140313240 0x140314120 0x14031b0c0 0x14031b670 0x14031c620 0x14031dc20 0x14031f8a0 0x14032dd00 0x140330630 0x140335610 0x140338130 0x140345dc0 0x140346f60 0x140347f30 0x14035bef0 0x1403738e0 0x140374420 0x140379910 0x14038a370 0x14038d670 0x14038e7d0 0x140390910 0x140399490 0x14039a030 0x14039c290 0x1403abe20 0x14048b9f0 0x14048f110 0x14049f2d0 0x1404a8280 0x1404a8e10 0x1404aa6a0 0x1404ab690 0x1404b1690 0x1404b2e10 0x1404b4290 0x1404b4d20 0x1404b65d0 0x1404bb1e0 0x1404bc4e0 0x1404bcf90 0x1404be150 0x1404bfa10 0x1404c1700 0x1404c4870 0x1404df6a0 0x1404e05d0 0x1404e68f0 0x140559780 0x14055a5d0 0x14055b000 0x14055b7c0 0x1405601b0 0x140565e90 0x140567660 0x140568450 0x14056a170 0x14056dce0 0x14056f1b0 0x1405737d0 0x140589f80 0x1405a1850 0x1405a3bf0 0x1405a42d0 0x1405a7b60 0x14060f7d0
dropped  no caller of `GetFormFactory` asks for it  0x140151b30 0x1402a2bc0 0x1402cb0a0 0x1402d2490 0x1402e40d0 0x1402ea3a0 0x1402f14d0 0x140304e60 0x14031f880 0x1403738c0 0x14055b7a0
ported  f4_forms::finish V/equipment.rs::armor_means_the_same  0x140152bc0
ported  f4_forms::class::Properties::link V/equipment.rs::armor_means_the_same  0x1401558d0
ported  f4_forms::item::Item V/equipment.rs::armor_means_the_same  0x1401596e0
ported  f4_forms::explosion::Explosion V/effects.rs::effects_mean_the_same  0x14015af90
ported  f4_forms::explosion::Explosion::link V/effects.rs::effects_mean_the_same  0x14015afb0 0x1402ed750
ported  f4_forms::leveled::Leveled V/leveled.rs::leveled_lists_mean_the_same  0x14015b670
ported  f4_forms::leveled::Leveled::link V/leveled.rs::leveled_lists_mean_the_same  0x14015ced0
ported  f4_forms::model::Model V/equipment.rs::armor_means_the_same  0x14015fda0
ported  f4_forms::model::Model::copy V/equipment.rs::armor_means_the_same  0x14015ff70
ported  f4_forms::activator::Flora V/usable.rs::usable_things_mean_the_same  0x140161fb0
ported  f4_forms::activator::Flora::link V/usable.rs::usable_things_mean_the_same  0x140162040 0x1403138a0
ported  f4_forms::faction::Faction V/simple.rs::more_records_mean_the_same  0x1401652c0
ported  f4_forms::form::FormType::again V/simple.rs::more_records_mean_the_same  0x1401652d0 0x1404b3520 0x1405a4700
ported  f4_forms::faction::Faction::link V/simple.rs::more_records_mean_the_same  0x140165490
ported  f4_forms::item::Worth V/items.rs::items_mean_the_same  0x140169a70
ported  f4_forms::item::Worth V/furnishings.rs::furnishings_mean_the_same  0x14016a220
ported  f4_forms::form::number::number V/form_numbers.rs::types_have_the_same_numbers  0x1402a2ba0 0x1402cb080 0x1402cdf90 0x1402d1a80 0x1402d2470 0x1402d5b50 0x1402d8760 0x1402da730 0x1402dde60 0x1402e0370 0x1402e1180 0x1402e4030 0x1402e51b0 0x1402e6c70 0x1402e7470 0x1402ea320 0x1402ec510 0x1402ee300 0x1402ef6e0 0x1402f0220 0x1402f14b0 0x1402f6630 0x1402f8d10 0x1402f9530 0x1402fbb10 0x140304dc0 0x14030a1d0 0x14030e7b0 0x14030fd60 0x140313200 0x1403140e0 0x14031b010 0x14031b630 0x14031c5e0 0x14031db80 0x14031f840 0x14032dcc0 0x1403305a0 0x1403355c0 0x1403380e0 0x140345d20 0x140346f20 0x140347ef0 0x14035beb0 0x1403738a0 0x1403743e0 0x1403798d0 0x14038a180 0x14038d630 0x14038e790 0x1403908d0 0x140399450 0x140399ff0 0x14039c250 0x1403abde0 0x14048b9b0 0x14048f090 0x14049f290 0x1404a81e0 0x1404a8dd0 0x1404aa660 0x1404ab650 0x1404b1650 0x1404b2dc0 0x1404b41f0 0x1404b4ce0 0x1404b6570 0x1404bb1a0 0x1404bc490 0x1404bcf50 0x1404be110 0x1404bf9a0 0x1404c16c0 0x1404c4830 0x1404df660 0x1404e0590 0x1404e6810 0x140559740 0x14055a590 0x14055afc0 0x14055b780 0x140560170 0x140560bb0 0x140565e50 0x140567610 0x1405683f0 0x14056a0d0 0x14056dc40 0x14056f170 0x140573730 0x140589ee0 0x1405a1810 0x1405a3bb0 0x1405a4290 0x1405a7aa0 0x1405a9e00 0x14060f5f0 0x14061e1d0 0x14062b3f0
ported  f4_forms::store::Table::get V/scenes.rs::scenes_mean_the_same  0x1402c0fd0 0x1402c4380 0x1402c8560 0x140598740
ported  f4_forms::scene::ActionKind::link V/scenes.rs::scenes_mean_the_same  0x1402c7110 0x14059bb30
ported  f4_forms::form::FormType::again V/scenes.rs::scenes_mean_the_same  0x1402c8850 0x14059cf60
ported  f4_forms::store::Table::get V/sounds.rs::sounds_mean_the_same  0x1402cb4b0 0x1404be990 0x1404c1b70
ported  f4_forms::sound::Sound::link V/sounds.rs::sounds_mean_the_same  0x1402ce060 0x1404beb20
ported  f4_forms::part::NamingRules::link V/parts.rs::names_and_recipes_mean_the_same  0x1402d26d0
ported  f4_forms::form::FormType::again V/materials.rs::materials_are_swapped_the_same_way  0x1402d6380
ported  f4_forms::acoustics::SoundSnapshot::link V/acoustics.rs::acoustics_mean_the_same  0x1402d9330
ported  f4_forms::sound::SoundMapping::link V/sounds.rs::placed_sounds_and_mappings_mean_the_same  0x1402db780
ported  f4_forms::sound::SoundTags::link V/sounds.rs::placed_sounds_and_mappings_mean_the_same  0x1402df060
ported  f4_forms::effect::AddonNode::link V/effects.rs::looks_mean_the_same  0x1402e1640
ported  f4_forms::store::Table::get V/aim_models.rs::aim_models_and_splines_mean_the_same  0x1402e6fe0
ported  f4_forms::part::Recipe::link V/parts.rs::names_and_recipes_mean_the_same  0x1402e7c80
ported  f4_forms::form::FormType::again V/effects.rs::effects_mean_the_same  0x1402eb2b0 0x14038ecf0
ported  f4_forms::explosion::Hazard::link V/effects.rs::effects_mean_the_same  0x1402eed40
dropped  only notes that it has run, so that it does nothing when it is called again  0x1402efb50 0x1402f9020 0x14032d900 0x14038e2b0 0x140390920
ported  f4_forms::light::LensFlare::read V/lights.rs::light_means_the_same  0x1402f0290
ported  f4_forms::furnishing::MovableStatic::read V/furnishings.rs::furnishings_mean_the_same  0x1402f0da0
ported  f4_forms::furnishing::MovableStatic::link V/furnishings.rs::furnishings_mean_the_same  0x1402f1160
ported  f4_forms::part::Part::link V/parts.rs::parts_and_ammo_mean_the_same  0x1402f2890
ported  f4_forms::form::FormType::again V/simple.rs::records_mean_the_same  0x1402f84c0 0x1404b02d0
ported  f4_forms::list::Outfit::link V/simple.rs::records_mean_the_same  0x1402f8880
ported  f4_forms::projectile::Projectile::link V/projectiles.rs::projectiles_and_shaders_mean_the_same  0x1402fa6c0
ported  f4_forms::form::FormType::again V/parts.rs::parts_and_ammo_mean_the_same  0x1402fc3c0 0x14030d350
ported  f4_forms::furnishing::StaticCollection::link V/loading_screens.rs::loading_screens_and_collections_mean_the_same  0x1402fce40
ported  f4_forms::form::FormType::again V/loading_screens.rs::loading_screens_and_collections_mean_the_same  0x140305f70
ported  f4_forms::activator::TalkingActivator::link V/loading_screens.rs::loading_screens_and_collections_mean_the_same  0x140306040
ported  f4_forms::activator::Terminal::link V/usable.rs::terminals_mean_the_same  0x140307e40
ported  f4_forms::store::Table::get V/simple.rs::small_records_mean_the_same  0x140309b80 0x1404aa330 0x1405605a0
ported  f4_forms::camera::Zoom V/simple.rs::small_records_mean_the_same  0x140309bf0
ported  f4_forms::equipment::Ammo::link V/parts.rs::parts_and_ammo_mean_the_same  0x14030cfc0
ported  f4_forms::combat::CombatStyle V/combat_styles.rs::combat_styles_mean_the_same  0x14030efe0
ported  f4_forms::shader::EffectShader::link V/projectiles.rs::projectiles_and_shaders_mean_the_same  0x140311510
ported  f4_forms::activator::Furniture::link V/usable.rs::usable_things_mean_the_same  0x140314fe0
ported  f4_forms::activator::Activator::link V/usable.rs::usable_things_mean_the_same  0x140328840
ported  f4_forms::equipment::ArmorModel::link V/equipment.rs::armor_means_the_same  0x14032eb60
ported  f4_forms::finish::Forms::copy_base_armor V/equipment.rs::armor_means_the_same  0x140332900
ported  f4_forms::item::Book::link V/items.rs::items_mean_the_same  0x140336790
ported  f4_forms::item::MiscItem::link V/items.rs::items_mean_the_same  0x140344c00
ported  f4_forms::store::Table::get V/navigation.rs::statics_and_meshes_mean_the_same  0x140346830
ported  f4_forms::store::Table::get V/lights.rs::light_means_the_same  0x1403794c0
ported  f4_forms::form::FormType::again V/effects.rs::looks_mean_the_same  0x14038df60 0x1404c2fb0
ported  f4_forms::effect::Precipitation V/effects.rs::effects_mean_the_same  0x14038ebc0
ported  f4_forms::sky::Climate V/weather.rs::climates_mean_the_same  0x140398980
ported  f4_forms::landscape::GroundTexture::link V/landscape.rs::landscape_means_the_same  0x1403ab150
ported  f4_forms::water::Water::read V/water.rs::water_means_the_same  0x1404885d0
ported  f4_forms::water::Water::link V/water.rs::water_means_the_same  0x14048a470
ported  f4_forms::weather::Weather::link V/weather.rs::weather_means_the_same  0x14048d330
ported  f4_forms::acoustics::AcousticSpace::link V/acoustics.rs::acoustics_mean_the_same  0x14049ecf0
ported  f4_forms::store::Table::get V/cameras.rs::cameras_and_images_mean_the_same  0x1404a2e40
ported  f4_forms::physics::CollisionLayer::link V/simple.rs::more_records_mean_the_same  0x1404a70c0
ported  f4_forms::footstep::FootstepSet::link V/simple.rs::small_records_mean_the_same  0x1404aac10
ported  f4_forms::impact::Impact::link V/effects.rs::looks_mean_the_same  0x1404abee0
ported  f4_forms::form::FormType::again V/effects.rs::sets_of_impacts_mean_the_same  0x1404ac980
ported  f4_forms::list::FormList::link V/simple.rs::records_mean_the_same  0x1404b0650
ported  f4_forms::physics::MaterialType::link V/simple.rs::more_records_mean_the_same  0x1404b33a0
ported  f4_forms::message::Message::link V/head_parts.rs::head_parts_messages_and_markers_mean_the_same  0x1404b5310
ported  f4_forms::music::MusicTrack::link V/music.rs::music_means_the_same  0x1404b6b60 0x1404ba9d0
ported  f4_forms::store::Table::get V/music.rs::music_means_the_same  0x1404ba280
ported  f4_forms::music::MusicType::link V/music.rs::music_means_the_same  0x1404bbc70
ported  f4_forms::acoustics::Reverb::link V/acoustics.rs::acoustics_mean_the_same  0x1404bcab0
ported  f4_forms::store::Table::get V/sounds.rs::sound_categories_and_outputs_mean_the_same  0x1404bd420 0x1404c00b0
ported  f4_forms::message::LoadingScreen::link V/loading_screens.rs::loading_screens_and_collections_mean_the_same  0x1404dfdd0
ported  f4_forms::store::Table::get V/effects.rs::effects_mean_the_same  0x140559d60
ported  f4_forms::store::Table::get V/body.rs::body_parts_mean_the_same  0x14055cae0 0x14055f510
ported  f4_forms::store::Table::get V/perks.rs::perks_mean_the_same  0x1405624f0 0x1405626b0 0x1405628f0
ported  f4_forms::perk::Perk::link V/perks.rs::perks_mean_the_same  0x1405625c0 0x14056f600 0x14056f8b0 0x14056ff20 0x1405707c0
ported  f4_forms::finish::Forms::link_extra_parts V/head_parts.rs::head_parts_messages_and_markers_mean_the_same  0x1405668c0
ported  f4_forms::keyword::Keyword V/labels.rs::keywords_mean_the_same  0x140568820
ported  f4_forms::form::FormType::again V/labels.rs::keywords_mean_the_same  0x140568830
ported  f4_forms::store::Table::get V/labels.rs::keywords_mean_the_same  0x140568cf0
ported  f4_forms::movement::names::MovementNames::new crates/f4-oracle/tests/races/movements.rs::names_mean_the_same_movement_types  0x14056cc20
ported  f4_forms::person::Person::read V/people.rs::people_mean_the_same  0x140570360 0x1405a44b0
dropped  it does nothing: it only says that all went well  0x1405738f0
ported  f4_forms::relationship::Relationship::link V/simple.rs::records_mean_the_same  0x1405885a0
ported  f4_forms::class::Class untested: gives the value of a setting and the first number for each skill, which each record replaces  0x1405a3210
ported  f4_forms::answer::Answer::link V/dialogue.rs::answers_mean_the_same  0x140612150
ported  f4_forms::dialogue::Topic::link V/dialogue.rs::topics_mean_the_same  0x1406191d0
ported  f4_forms::finish::Forms::take_from_groups V/dialogue.rs::answers_mean_the_same  0x1406203b0
```

## Not tested

- Scripts of records. Another test compares those.
- Light plugins (`.esl`) in the second part: the owner has none that it reads. `StaticCollection::file` has the rule for their numbers from the original's code.
- The setting `bLoadMarkers`, with which the game gives idle markers a model. It is left out: no player has it.
- Forms of which a later plugin only changes a part, or that it deletes, are left out of the second part. The first one has them.

## What should follow

`2-form-basics` and `3-components` (they use `Forms::finish`), then the line in `crates/f4`, with a look at one cell before and after.
