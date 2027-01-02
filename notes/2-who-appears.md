# 2-who-appears: what the game does with people after it has read them

No new dependency. Shared types are not changed, but three of them are wrong, see below.

## What is there

All in `f4-forms`:

- **`inheritance::People`** has people as they are in the game. `People::new` first gives everybody what follows from race and class, then what comes from templates. `choose` and `appear` do the same for somebody who appears. Each list from which
  templates are taken gets a level of its own, as the original varies it from one to the next (F1a had cut that off).
- **`vitals`**: health and action points from class, level and race, and the base value of any actor value.
- **`levels`**: the level of people next to the player's, of areas with enemies, of cells of worlds, of a place (`Place`), and how it varies from one thing to the next (`LevelVariation`).
- **`territory`**: in which area something is, by way of itself, its cell, its location, greater locations and its world.
- **`zone_state`**: what happens to areas while the game runs: the level that they keep, and when enemies come back.
- **`legendary`**: who is legendary, with the difficulty and the count since the last one as arguments.
- **`added`**: what scripts add to leveled lists, and which types of forms each list can have. `draw::Draw` takes it as `added`.
- **`leveled_spells`**: the spells of somebody in a leveled list.
- **`looks`**: parts of the head, tints and places for parts that come from the race, and how faces can change if the race does not say it.

## Proof

Tests are in `crates/f4-oracle/tests/record_values/` and need the profiles `exe` and `plugins`. The game reads the records and runs its own functions, now also `InitItemImpl` of all races, parts of heads and people.

| Test | Compared |
|---|---|
| `templates::people_take_the_same_from_templates` | All fields of the owner's 4,363 people and 600 made-up ones, after race, class and templates |
| `templates::people_appear_the_same` | The same for people who appear, at other levels of the player |
| `templates::the_same_templates_are_chosen` | Choices for 20 levels of the place, 50 of the player and 100 seeds: a third of them, 1,256,666, or all 3,770,000 if `F4_ALL_CHOICES` is set, with the game's own legendary odds, difficulty and varying levels. Also the count since the last legendary one, and that as many dice were thrown |
| `vitals::people_have_the_same_health` | Everybody with automatic stats, 10 groups of settings, 60 made-up classes with odd numbers, and the player's own bonus |
| `vitals::people_become_stronger_with_the_player` | Everybody, for five levels of the player one after the other |
| `vitals::people_have_the_same_base_values` | Everybody, for all built-in actor values |
| `levels::…` (5 tests) | People beside players of 20 levels; all areas and 1,000 made-up ones with 20 groups of settings; the cells of all worlds with levels and of 30 made-up ones; 12,000 steps in the life of areas; 20 made-up maps of worlds, locations, areas and cells |
| `looks::heads_of_races_are_the_same` | Parts of heads and changes of faces of all races and 40 made-up ones |
| `added::…` (3 tests) | All leveled lists with entries that scripts add and take out again; spells in lists; all types of forms |

All bit for bit, without a tolerance. In debug, each ends within a minute on 4 slow processors.

**Planted errors:** 48, each found by the test that it was meant for. At first, 7 were missed, as the data was too kind: nobody had two scars, colors with a wrong number, sounds of somebody with a template or a count right at the limit for
legendary people, and nobody stood at the edge of a cell or in no cell. The made-up data has all of that now.

24 new tests in `f4-forms` show the same without the game.

## Decisions

- **Health and action points are calculated when `People` is made, when somebody appears, and for everybody when the player gets to another level** (`People::follow_player`, which has to be called then). The original does it at the same
  moments, and also when somebody comes near the player (`Actor::MovetoHigh`) or changes class, level or race. Those are for the slices with people in the world.
- **The factors of the difficulty are those of `f4_core::formulas::difficulty`.** `legendary::difficulty_from_setting` makes a `Difficulty` from the number in the settings. It could move to `f4-core`, which was not mine to change.
- **`Encounters` holds what goes on from one who appears to the next**: the count for legendary people and the variation of levels. The original has two global numbers. The world should have one of it. It is not saved.
- **Entries of scripts are kept in the order of their levels**, not in that in which scripts added them, as that has no effect. Whoever writes them into a save writes them in this order.
- **Tints are sorted exactly as in the original**, also where several have the same place. 62 of the owner's people have only tints of the other sex, which the original puts in another order than they had.
- **Leveled spells**: the original only takes spells of the school that it looks for, and its function for the school of a spell always says "none". So only lists that give all have spells. The port says just that.
- Links to forms that do not exist stay in the record. Whoever follows them finds nothing.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A location that is a part of itself, by way of others, and in no area | Never ends | Is in no area | Mods with such locations. The owner has none that is known | `greater_places_count_if_smaller_ones_say_nothing` in `crates/f4-forms/src/territory.rs` |
| The level of a place to the west or the north of the cells for which a world has levels | Reads what is in memory before its list | Is that of a cell about which the world says nothing | Nobody, as far as known | `cells_of_worlds_have_levels` in `crates/f4-forms/src/levels.rs` |
| Parts of a head that come with each other in a circle | Never ends, and crashes | Takes each once | Mods with such parts | `heads_have_what_the_race_says_unless_people_do` in `crates/f4-forms/src/looks.rs` |
| A person with a color for a tint for which the race has no colors | Reads something else as the colors | Keeps the color of the person | Nobody, as far as known | None |
| The 256th entry of a leveled list, if a script adds it | Forgets all entries | Keeps them all | Mods whose scripts add very many | None of its own, see the row for long lists |

Found and kept:

- The setting `uDefaultLevelZone09max` has no effect: cells of that kind have no highest level.
- If the least level of somebody is above the highest one, the least one counts.
- A chance for legendary people that is not a number makes everybody legendary.

## Wrong in shared types, not changed

- `EncounterZone::highest_level` is an `i8`. The original takes the byte without a sign, up to 255. `level_for` does too.
- `SpecialPackages::default` links to a `Package`. In the original it is a list of packages (`FormList`).
- `HeadPart::flags` has one more bit than its text says: 8 for parts that only come with others. `looks` has a constant for it.

## Files outside the brief

`draws.rs` (the new field of `Draw`, and a function that the new test shares), `numbered.rs` (more links get new numbers; made-up classes and races), `races.rs` (what the game says about animations is now kept for each thread, as two tests read races side by side), and a `mod` line for each new test in `main.rs`.

## Not done or not tested

- **`TESRace::InitItemImpl` is still `todo`.** Heads and sliders are ported. The names of skeletons, the height from files with stances, and regions of the face from files (`ReadFacialBoneRegions`) are not. The last two are cut off in the test.
- **`TESClass` has no `InitItemImpl` of its own**; its actor values are only linked.
- **`BGSLocation::InitItemImpl`** (markers, unique people and special references that do not exist) is not ported.
- Cells that plugins move from one location to another: the forms do not say which plugin said what, so `Territories::new` goes by the order of locations. The test makes up one plugin only.
- The list of default looks of player characters (`CharGenPresetFaceList`), and other parts of the head after a change of race (`AlternateHeadPartList`).
- `CalcTemplateForRef` stays `todo`: what it does to somebody in the world.
- Who casts leveled spells (`AIProcess::GetLeveledSpells`) belongs to the AI. Abilities and diseases are left out there.
- Saving: entries of scripts and what happened in areas are types now, but nothing writes them. Areas are saved as `left_at`, `entered_at`, `reset_at`, `level`; added entries as form, level and count.
- The functions of scripts (`AddForm`, `Revert`, `EncounterZone.Reset`, `CalculateEncounterLevel`) are not bound. What they call is there.
- `uLegendaryRarity` and the others are taken as given: nothing reads the owner's settings yet.

## Slices that should follow

1. The rest of `TESRace::InitItemImpl`, once files of animations and faces are read at the same time.
2. `BGSLocation`: cleared locations, unique people, special references.
3. Somebody in the world who appears: `CalcTemplateForRef`, with `Encounters`, `Territories` and `ZoneState` in `f4-world`.
4. The script functions above, in `f4-gameplay`.


## Ledger

53 rows with one call of `cargo xtask mark -`, whose lines were (`T/` is `crates/f4-oracle/tests/record_values/`):

```text
ported | f4_forms::vitals::KnownValues::vitals T/vitals.rs::people_have_the_same_health | 0x1405badf0
ported | f4_forms::vitals::divide T/vitals.rs::people_have_the_same_health | 0x1405c17c0 0x1405c1880
ported | f4_forms::vitals::KnownValues::base_value T/vitals.rs::people_have_the_same_base_values | 0x1405bb060 0x1405a25d0
ported | f4_forms::vitals::Properties::of T/vitals.rs::people_have_the_same_base_values | 0x140054d70 0x140154fb0
ported | f4_forms::inheritance::People::take_vitals T/vitals.rs::people_become_stronger_with_the_player | 0x1405b8d30
ported | f4_forms::inheritance::People::take_from_race_and_class T/templates.rs::people_take_the_same_from_templates | 0x1405b76b0
ported | f4_forms::inheritance::People::new T/templates.rs::people_take_the_same_from_templates | 0x14030efa0
ported | f4_forms::inheritance::Choice::take T/templates.rs::the_same_templates_are_chosen | 0x14015c590
ported | f4_forms::levels::PersonStats::level_beside T/levels.rs::people_have_the_same_level_beside_the_player | 0x1401497f0
ported | f4_forms::legendary::LegendaryOdds::is_next T/templates.rs::the_same_templates_are_chosen | 0x140148b50
ported | f4_forms::legendary::difficulty_from_setting T/templates.rs::the_same_templates_are_chosen | 0x140eb06b0
ported | f4_forms::levels::EncounterZone::level_for T/levels.rs::areas_have_the_same_level | 0x140372d70
ported | f4_forms::levels::CellLevels::level_for T/levels.rs::cells_of_worlds_have_the_same_level | 0x1404980d0
ported | f4_forms::levels::LevelVariation::next_level T/levels.rs::places_are_in_the_same_areas | 0x14047f570
ported | f4_forms::zone_state::ZoneState::choose_level T/levels.rs::areas_change_the_same_way | 0x140372df0
ported | f4_forms::zone_state::ZoneState::enter T/levels.rs::areas_change_the_same_way | 0x140372cb0
ported | f4_forms::zone_state::ZoneState::is_over T/levels.rs::areas_change_the_same_way | 0x140372e30
ported | f4_forms::zone_state::ZoneState::is_newer_than T/levels.rs::areas_change_the_same_way | 0x140372d10
ported | f4_forms::zone_state::RespawnSettings::is_over T/levels.rs::areas_change_the_same_way | 0x1403bc4e0
ported | f4_forms::territory::Territories::new T/levels.rs::places_are_in_the_same_areas | 0x140372bd0
ported | f4_forms::territory::Territories::zone T/levels.rs::places_are_in_the_same_areas | 0x14047f420
ported | f4_forms::territory::Territories::zone_of_cell T/levels.rs::places_are_in_the_same_areas | 0x1403b3420 0x1403b3400
ported | f4_forms::territory::Territories::zone_of_world T/levels.rs::places_are_in_the_same_areas | 0x140493450
ported | f4_forms::territory::Territories::zone_of_location T/levels.rs::places_are_in_the_same_areas | 0x14037f080
ported | f4_forms::territory::Territories::location_at T/levels.rs::places_are_in_the_same_areas | 0x140496360
ported | f4_forms::territory::Territories::location_of_world T/levels.rs::places_are_in_the_same_areas | 0x140493890
ported | f4_forms::added::AddedEntries::add T/added.rs::lists_that_scripts_changed_give_the_same | 0x14015d3d0 0x14015c850
ported | f4_forms::added::AddedEntries::clear T/added.rs::lists_that_scripts_changed_give_the_same | 0x14015d1e0
ported | f4_forms::added::can_be_in T/added.rs::lists_can_have_the_same_types | 0x14031c8b0 0x14031bee0 0x14031ed20 0x14014f1f0
ported | f4_forms::leveled_spells::leveled_spells T/added.rs::the_same_spells_are_in_lists | 0x14031e7d0 0x14031eb20 0x14031ee00
ported | f4_forms::looks::Person::take_looks_of_race T/templates.rs::people_take_the_same_from_templates | 0x1405b9050
ported | f4_forms::looks::HeadParts::add T/templates.rs::people_take_the_same_from_templates | 0x1405cd410
ported | f4_forms::looks::HeadPart::is_single T/looks.rs::heads_of_races_are_the_same | 0x140566c20
ported | f4_forms::looks::Race::default_head_parts T/looks.rs::heads_of_races_are_the_same | 0x1406072b0 0x140607920
ported | f4_forms::looks::Race::tint T/templates.rs::people_take_the_same_from_templates | 0x140604140
ported | f4_forms::looks::Tint::take_color T/templates.rs::people_take_the_same_from_templates | 0x1402a6530
ported | f4_forms::looks::Head::place_of_tint T/templates.rs::people_take_the_same_from_templates | 0x1402a8750
ported | f4_forms::looks::sort_tints T/templates.rs::people_take_the_same_from_templates | 0x1402a4bc0 0x1402a7590 0x1402a7b80 0x1402a7c70
dropped | a list of numbers for one calculation, which each thread keeps | 0x1405c19f0
```
