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
| `templates::the_same_templates_are_chosen` | Choices for 20 levels of the place, 50 of the player and 100 seeds, with the game's own legendary odds, difficulty and varying levels. Also the count since the last legendary one, and that as many dice were thrown |
| `vitals::people_have_the_same_health` | Everybody with automatic stats, 10 groups of settings, 60 made-up classes with odd numbers, and the player's own bonus |
| `vitals::people_have_the_same_base_values` | Everybody, for all built-in actor values |
| `levels::…` (5 tests) | People beside players of 20 levels; all areas and 1,000 made-up ones with 20 groups of settings; the cells of all worlds with levels and of 30 made-up ones; 12,000 steps in the life of areas; 20 made-up maps of worlds, locations, areas and cells |
| `looks::heads_of_races_are_the_same` | Parts of heads and changes of faces of all races and 40 made-up ones |
| `added::…` (3 tests) | All leveled lists with entries that scripts add and take out again; spells in lists; all types of forms |

All bit for bit, without a tolerance. 16 new tests in `f4-forms` show the same without the game.

## Decisions

- **Health and action points are calculated when `People` is made and when somebody appears**, for the level that the player has then. The original does it at the same moments.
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

