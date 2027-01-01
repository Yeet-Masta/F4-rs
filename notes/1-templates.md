# 1-templates: what leveled lists give, and what people take from their templates

No new dependency. Shared types are not changed: `Person` has a new field in its looks (`face_of`) and names for flags, and nothing else reads the field yet.

## What is there

- **`f4_forms::draw`**: `Draw::take` gives what `CalculateCurrentFormList` gives for items, people and spells. Levels, chances, counts, lists in lists, "all", "for each", limits, names, owners, keywords with their chances, ammunition
  that comes with weapons, and special loot, which has its own level (`LVSG`, settings `fEpicLoot…`). `Challenge` is how strong somebody is who was placed as easier or harder (`XLCM`).
- **`f4_forms::inheritance`**: `People::new` completes all people from their templates, part by part and through templates of templates (`CopyFromTemplateForms`). `People::choose` chooses people from the lists that are templates, and `People::appear`
  makes the person who appears (`CreateTemplateActorBase`).
- The field `special_global` of a leveled list is explained now: it says how likely what is taken is special loot.

## Proof

Tests are in `crates/f4-oracle/tests/record_values/`: `draws.rs` and `templates.rs`, with `numbered.rs` for records whose links the game can follow. They need the profiles `exe` and `plugins`. The game reads the records itself and runs its own functions.

| Test | Compared | Time in release |
|---|---|---|
| `leveled_lists_give_the_same` | All 3,143 leveled lists of the owner and 600 made-up ones, each at 20 levels with 100 seeds: 7,486,000 draws. Also globals with odd numbers, such as NaN. Forms, names, numbers, owners and conditions, and that as many dice were thrown | 42 s |
| `people_take_the_same_from_templates` | All fields of the owner's 4,363 people and of 600 made-up ones, after all took from their templates | 1 s |
| `the_same_templates_are_chosen` | For all people with lists as templates, 20 levels with 100 seeds: 3,760,000 choices, 40,480 of them legendary. People whose templates and flags are the same are compared once | 24 s |
| `people_appear_the_same` | All fields of 14,547 people who appear with templates that were chosen | 1 s |

What varies with the seed: the settings, the level of the player and whether it is a limit, which levels can be taken, how often, how hard somebody was placed, and whether there is a person to fall back on.

18 tests in `f4-forms` show the same without the game, with values worked out by hand.

**Planted errors:** 39, each switched on alone. 37 were caught by the tests against the game. The other two change nothing: entries of level 0 are never taken in any way, and a level of 0 becomes 1 twice. At first, 7 more were missed, as the
owner's people agree with their templates in those fields; the made-up people and some more alike items came from that, and they showed two mistakes in the port (attacks that come back to the own race by way of another one, and the flag for own sounds without sounds).

## Decisions

- **Globals come from a function (`Draw::globals`)**, as scripts change them and forms are read-only. `ChanceLegendary` is 0 when a game starts, and a quest raises it.
- **The default objects are arguments** (`special_keyword`, `fallback`): whoever calls has them at hand.
- **`People` completes everybody once**, instead of when somebody is asked for. All 4,363 take a moment, and then nothing needs a lock.
- **A missing template is the one of the part before, or an empty person.** This is how the original works, and it happens for everybody whose template is a list, until somebody appears.
- **`Looks::face_of`** is the person whose face it is. Files with faces that were made before are under that person's number.
- **Attacks of a race** are `Attacks` with only `default_race`, or nothing if it is the own race. The original shares one object.
- `numbered.rs` gives all forms new numbers, as the game in the tests takes every number for one of the first plugin.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A leveled list that leads back to itself | Never ends, and crashes | Gives nothing at the place where it is in itself | Mods with such a list. The owner has none | `lists_in_a_circle_end` in `crates/f4-forms/src/draw.rs` |
| A leveled list with 255 entries, of which all are taken up to a limit | Begins anew when it reaches the limit, and never ends | Ends | Nobody, as far as known | `a_full_list_with_a_limit_ends` in `crates/f4-forms/src/draw.rs` |
| People who are their own templates, by way of others | Never ends, and crashes | The first one takes what the other has in its record | Mods with such people. The owner has none | `templates_in_a_circle_end` in `crates/f4-forms/src/inheritance.rs` |

Found and kept, as odds of loot are "feel" or as it was not asked for:

- An entry of a leveled list is missing one percent more often than it says (`<=` instead of `<`). The chance of the whole list is exact.
- Who takes looks from a template does not get the shape of the body (`MRSV`) and the strength of the face (`FMIN`).
- The items of a template are copied in reverse order, so dice give other results for them than for the template itself.
- Who appears with templates that were chosen loses the text for using the person (`ATTX`), and box and sound tags unless the traits are from a template.

## Not done or not tested

- **`TESActorBaseData::CalcTemplateForRef` is still `todo` in the ledger.** What it chooses is ported and compared; what it does to somebody in the world (model, inventory, scripts, race) is not, as there is no such person yet.
- **Whether somebody is legendary** (`ShouldCalcLegendary`, with a counter and the difficulty) is an argument of `People::choose`. The test replaces the factors of the difficulty.
- **The level of a place** (`TESObjectREFR::GetCalcLevel`, from encounter zones) is an argument of `Challenge::new`. The test replaces it.
- **Health and action points that follow from class and level** (`AutoCalcSkillsAttributes`) are not calculated. It was cut off in the game for the test. It concerns people without templates as well.
- The person who stands in for a missing template has the first race and the first class of all. The test sets these two in the game by hand.
- Races are empty forms in the test, as only their attacks matter as an object. Class, outfit and the like stay numbers, as they are only copied.
- The combat style of people who have none (a default object) is left empty.
- Entries that scripts add to leveled lists, and leveled spells of people (`TESLevSpell::GetLeveledSpells`).
- Scripts of templates: the original takes them when it makes the scripts of somebody in the world.

## Slices that should follow

1. `InitItem` of people: automatic health and action points, tints by the race, and parts of the head.
2. Who is legendary, and the level of places from encounter zones.
3. Leveled lists that scripts change.
4. The parts of what was taken: `BGSMod::Template` with `Conditions` (`CreateInstanceDataForReference`).

## Ledger

59 rows with one call of `cargo xtask mark -`, whose lines were (`D` is `crates/f4-oracle/tests/record_values/draws.rs::leveled_lists_give_the_same`, `C`, `P` and `A` are
`the_same_templates_are_chosen`, `people_take_the_same_from_templates` and `people_appear_the_same` in `templates.rs` beside it):

```text
ported | f4_forms::draw::Draw::take D | 0x14015bdb0
ported | f4_forms::draw::Drawing::pick D | 0x14015d6d0
ported | f4_forms::draw::DrawSettings::special_level D | 0x14015dac0
ported | f4_forms::draw::add D | 0x14015c940
ported | f4_forms::draw::Conditions::chance_of D | 0x14015b3d0
ported | f4_forms::draw::Draw::chance_of_none D | 0x14015b770
ported | f4_forms::draw::Drawing::add_keywords D | 0x14015e4d0
ported | f4_forms::draw::Draw::list D | 0x14015d1b0 0x14015f4f0 0x14015f560 0x14031bed0 0x14031c7f0
ported | f4_forms::draw::Draw::entries D | 0x14015c690
ported | f4_forms::draw::Taken::is_same D | 0x14007ea90 0x14007eaf0
ported | f4_forms::draw::add D | 0x14007eac0
ported | f4_forms::draw::Draw::ownership D | 0x14007e9c0
ported | f4_forms::draw::Challenge::new C | 0x1400bc380 0x1400bc3b0 0x14008f5d0
ported | f4_forms::inheritance::People::take_parts P | 0x1405b81b0 0x1405c1c30 0x1401488f0
ported | f4_forms::inheritance::People::template P | 0x140148890 0x140148850
ported | f4_forms::inheritance::People::complete P | 0x140148a90 0x1401487f0
ported | f4_forms::inheritance::People::list_for P | 0x140149690
ported | f4_forms::inheritance::People::new P | 0x1405c07b0
ported | f4_forms::inheritance::People::appear A | 0x140149340 0x1405b0ea0 0x140148280 0x14014c9a0 0x140164d20 0x140147210 0x140049e30
ported | f4_forms::inheritance::take_traits P | 0x1405b12f0 0x140139950 0x1400478b0
ported | f4_forms::inheritance::take_part P | 0x14014a270 0x14014ca30 0x14014ca50 0x140140fd0 0x14014e590 0x140146450 0x140166900 0x140145ab0 0x140054590 0x140054dc0 0x1400557c0 0x140051140 0x140324940 0x140159780
ported | f4_forms::inheritance::attacks P | 0x140138190 0x140138410
ported | f4_forms::inheritance::take_sounds P | 0x1405a1a90
generated | f4_forms::draw::Conditions | 0x14015b2d0 0x14015dfe0 0x14014b430
```
