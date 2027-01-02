# 2-conditions-people: what conditions ask about people (W3)

No new dependency from outside. `f4-gameplay` now uses `f4-ai`, which is ours, and `glam`, which the workspace has. That changes `Cargo.toml` of `f4-gameplay` and `Cargo.lock`, and adds one line to its `lib.rs`; these were not in the brief.

Built on `2-map-forms` and `2-ai-package-rules`, which are in `main` by now.

## Result

`f4_gameplay::conditions::people::function` finds 250 of the 479 functions that conditions can have. Each has its number, its name, its `Signature` and its answer.

| File | Functions | The world is asked through |
|---|---:|---|
| `conditions.rs` | | `Function`, the kinds of answers, and how parameters are read. `2-conditions-world` can use all of it |
| `people/combat.rs` | 21 | `Combat` |
| `people/crime.rs` | 19 | `Crime` |
| `people/detection.rs` | 8 | `Detection` |
| `people/dialogue.rs` | 11 | `Dialogue` |
| `people/equipment.rs` | 20 | `Equipment` |
| `people/factions.rs` | 11 | `Factions` |
| `people/furniture.rs` | 7 | `FurnitureUse` |
| `people/identity.rs` | 13 | `Identity` |
| `people/idles.rs` | 4 | `Idles` |
| `people/life.rs` | 21 | `Life` |
| `people/magic.rs` | 17 | `Magic` |
| `people/movement.rs` | 23 | `Movement` |
| `people/packages.rs` | 11 | `Packages` |
| `people/player.rs` | 14 | `PlayerState` |
| `people/relationships.rs` | 6 | `Relationships` |
| `people/things.rs` | 14 | `Things` |
| `people/values.rs` | 12 | `Values` |
| `people/vats.rs` | 18 | `Vats` |

**How a world uses it:** implement `f4_ai::conditions::Surroundings` and the 18 traits and `Player`. `signature` is `people::function::<Self>(condition.function).map(|function| function.signature)`, and `ask` is `people::function(id)?.ask(self, question)`. `World` in the test does exactly that. With `2-conditions-world`, both look in its table too.

**What comes in through the traits is not there yet, or not in `main`.** Each trait says in words of the game what it wants to know, and only that.

| Trait | Who will know |
|---|---|
| `Values`, `Life` | `2-ai-values`, `2-who-appears`; the life of an actor has no slice of its own yet |
| `Factions`, `Crime`, `Relationships` | `2-ai-crime`, whose `Factions::member` and `law` answer most of it |
| `Detection` | `2-ai-detection`: `look_at` is its `Detection::request`, `noticed` is `Knowledge::awareness` |
| `Combat` | the slices of the AI for fights |
| `Equipment` | `2-inventory`, `2-weapons-made` |
| `Magic` | `magic::MagicItem` for spells; who is under which effect has to come from the slice for active effects |
| `Packages` | slice 24 of `notes/2-ai-map.md` (which package now) |
| `Dialogue`, `Idles` | `2-dialogue`, `2-scenes`, `2-idles` |
| `Movement`, `FurnitureUse` | the slices for movement, mounts and furniture |
| `PlayerState`, `Vats` | `f4_gameplay::statistics` (`Statistics::with_checksum`), `2-camera`, `f4_platform::input::layers` for the controls |
| `Things` | `f4_world` for locks and owners, `2-settlements`, `2-quests`, `2-radio` |

## How often plugins ask

Counted over all `CTDA` fields of the owner's nine plugins: 130,627 conditions with 293 functions. **29,418 of them ask 148 of the functions here.** The most frequent are `GetInFaction` (8,703), `GetIsSex` (4,143), `GetValue` (4,083), `HasPerk` (3,129), `GetDead` (814), `GetIsRace` (643), `GetDeadCount` (602), `GetQuestRunning` (510), `GetBaseValue` (488) and `MovementIdleMatches` (432). 102 are never asked by a plugin; they are here too.

## Proof

`crates/f4-oracle/tests/conditions_people.rs`, 4 tests, all ignored, as they need the executable, and one of them the plugins. They take 4 seconds in debug.

| Test | What it compares |
|---|---|
| `answers_about_made_up_people_are_the_same` | Each of the game's 250 functions and ours, in 1,200 made-up worlds with two questions each: about 590,000 questions, all with the same answer bit for bit. Each function gives at least two different answers, but for the 7 that always give the same |
| `functions_want_to_know_the_same` | Name, whether it needs somebody, and what its parameters are, with the game's table and its own functions for that |
| `conditions_of_plugins_find_their_function` | All 29,418 conditions: each finds its function, names a form of the type that the function expects, and has only numbers that it knows |
| `who_joins_a_faction_is_in_it_at_once` | The difference of the first row below, with the old result and the new one |

**How the made-up world works:** everything in it follows from a hash of a key, one or two numbers and the number of the world. The key is the address of the game's function, or the place of a field. About 180 functions of the game are replaced by stand-ins that look there, and the fields of ten made-up references and 78 forms are written from there. Our traits look under the same keys.

**What that proves and what not:** the decisions inside each function, its defaults, and which getter it asks with which arguments are the game's. What the getters themselves do is not compared: they belong to other slices. So is the meaning that the traits give to a field: the tests read it from the same bits as the game, by names from the program database.

Seven tests in `f4-gameplay` need nothing.

### What the comparison found

The first run differed for 19 functions. Most were mistakes of the test, which gave other answers for nobody than the game does, or had a field one bit off. These were in the port:

- The rank of somebody who never was in a faction is -2 and not -1. So `SameFaction` is true for nearly everybody, see below.
- The game has 57.295776 for degrees in a radian, where the exact factor would be rounded to 57.29578.
- For somebody who has no path, `GetPathingTargetSpeedAngle` is 0, and not half a turn.
- Who has no faction that hears of crimes is in the faction "none", if a condition names none.
- `GetCurrentAIPackage` is 0 and not -1 for who does nothing, and `GetVampireFeed` needs somebody to be about.

### Planted errors

62 different ones, one at a time, in all files. 61 were found by the comparison with the game. **One was missed at first**: wrong limits for the directions in `MovementIdleMatches`, as too few questions matched what somebody does. Now they match more often, both it and another one like it are found, and a test without the game looks at the limits.

## Decisions

- **One line for each function, in the file of its subject**, and no table copied from the game. Where the answer is one thing that the world knows, the line names the method of the trait, such as `Life::is_dead`. Where the function decides something, it has a name of its own.
- **`Answer` has five shapes.** Whether something is true of an actor, and how much of something they have, are by far the most frequent, and both are 0 for what is no actor.
- **Only `GetDetected` and `GetVatsTargetHeight` may change the world**, as they make somebody look again. All others get `&W`.
- **Two functions can have no answer**: `IsWeaponSkillType` for what is no weapon, and `GetCurrentCastingType` without a spell. The condition is then false, whatever it compares with.
- **What a fight leads to because of factions is a number**, as in the game: 0 nothing, 1 enemy, 2 ally, 3 friend. `2-ai-crime` has `Attitude` and `2-ai-detection` has `FightReaction`. Whoever joins them can put one type here.
- **Names of states** (`LifeState`, `RestState`, `DrawState`, `GunState`, `Stance`, `FlightState`, `FallState`, `AttackStage`) are after the enums in the program database. They stand in the file that asks for them until the slice that changes them comes.
- **12 functions have little to do with people** (locks, owners, radio, electricity, workshops, `GetQuestRunning`), but the map has their rows in this slice. They are in `things.rs`.

## Bugs of the original that are kept

All are "feel" or what scripts and records see, so changing them needs the owner's word.

- **`SameFaction` and `SameFactionAsPC`** are true if the first one is in any faction by their base which the other one has not left. That the other one never was in it does not matter. No plugin of the owner asks them.
- **`IsCurrentSpell`** takes the spell for the source and the source for the spell. It is never true if a condition names a spell. Nobody asks it.
- **`GetEquippedItemType` and `HasBoundWeaponEquipped`** have a parameter for the hand and ignore it. Nobody asks them.
- **`GetPlayerControlsDisabled`** says 1 if the controls work. Nobody asks it.
- **`GetFactionRankDifference`** counts -2 for who never was in the faction.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Who joins or leaves a faction, if the same is asked twice in a row (`GetInFaction`), and the same for `GetIsPlayableRace` | Gives the last answer again, for ever, until another person or faction is asked about | Looks each time | Nobody, or whoever waits for a condition that only then becomes true | `who_joins_a_faction_is_in_it_at_once` in `crates/f4-oracle/tests/conditions_people/asking.rs` |
| `IsCurrentFurnitureRef` and `IsLastIdlePlayed` about somebody who does nothing, as they are too far away | Crashes | They have no furniture, and played no idle | Nobody, unless a mod asks | None, as the original crashes |
| A parameter for an actor that is something else, such as a chest | Takes its bytes for those of an actor | Is nobody | Nobody, unless a mod has one | None, as the original does something else each time |
| `MovementIdleMatches` with a speed or a direction that does not exist | Compares with what is left in memory | Is false | Nobody: the 432 conditions of the owner's plugins have none | None, for the same reason |
| `SpellHasKeyword` for a source that does not exist | Reads what is behind the four spells of an actor | Is false | Nobody, unless a mod has one | None, for the same reason |

## Not tested

- Nothing uses the functions yet, as no crate has a world that answers all traits.
- The getters of the game behind the traits, see above.
- People without a race. The original says that two such people have the same race. Every person of the plugins has one.
- `GetPCMiscStat` was compared with a made-up list of statistics. `f4_gameplay::statistics` has the real one.

## Ledger

256 of the 257 rows are closed: 253 `ported`, 2 `generated`, 1 `dropped`. **One belongs elsewhere** and stays `todo`: `PlayerCharacter_UpdateTotalPlayingTime` 0x1404dec20, which only the console calls, to slice 46 (`console-data`) or to whoever keeps the time played for saves.

`Actor::IsOnMount` 0x140024370 in `shared-ai.csv` is what `movement::is_on_mount` does, and was compared with it. Its row is not of this slice, so it was not marked.

## For others

- **`2-conditions-world`**: `conditions.rs` has `Function` with its constructors, and `subject`, `actor`, `reference`, `form` and `number` for parameters. They are private to `conditions`, which `conditions/world.rs` can reach. The stage of the test can be shared if it moves to `f4-oracle/src`.
- `Condition::has_flag_16` swaps the subject and the target (as `2-ai-package-rules` says already).
- Slice 42 (commands that answer) can use `Function::name` and `signature`.

## Slices that should follow

1. `2-conditions-world`, the other 229 functions.
2. Whoever builds the world of the AI implements the traits. A good first step are those that perks and idles ask most: `Values`, `Factions`, `Identity` and `Life`.

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::conditions::people::combat::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ca510 0x1404ca700 0x1404cc0c0 0x1404cf100 0x1404cf1f0 0x1404d0500 0x1404d0d10 0x1404d6530 0x1404d6580 0x1404d65e0 0x1404d6640 0x1404d6780 0x1404d6bf0 0x1404d79d0 0x1404d7cf0
ported	f4_gameplay::conditions::people::combat::has_target_keyword crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d7850
ported	f4_gameplay::conditions::people::combat::is_attack_of_kind crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d6d70
ported	f4_gameplay::conditions::people::combat::is_in_combat crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cf3b0
ported	f4_gameplay::conditions::people::combat::is_last_hostile crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d66a0
ported	f4_gameplay::conditions::people::combat::threat_ratio crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c7160
ported	f4_gameplay::conditions::people::combat::urge_to_attack crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ca600
ported	f4_gameplay::conditions::people::crime::bounty crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d47a0 0x1404d4860 0x1404d4940 0x1404d4a00
ported	f4_gameplay::conditions::people::crime::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cd3a0 0x1404cf6f0 0x1404d0900 0x1404d1560 0x1404d6180 0x1404d6240 0x1404d6300 0x1404d63c0 0x1404d7b20 0x1404d7ba0
ported	f4_gameplay::conditions::people::crime::is_crime_faction crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d5ab0
ported	f4_gameplay::conditions::people::crime::shares_crime_faction crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d6080
ported	f4_gameplay::conditions::people::crime::stolen_worth crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d6c70 0x1404d6cf0
ported	f4_gameplay::conditions::people::crime::suffered_crime crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cc6e0
ported	f4_gameplay::conditions::people::detection::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d15e0 0x1404d1650 0x1404d7d70 0x1404d9420 0x1404d94b0 0x1404d9540 0x1404d9630
ported	f4_gameplay::conditions::people::detection::is_detected crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c8930
ported	f4_gameplay::conditions::people::dialogue::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d0b50 0x1404d80b0 0x1404d90c0 0x1404d9150 0x1404d9220
ported	f4_gameplay::conditions::people::dialogue::has_talked_to_player crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c9600
ported	f4_gameplay::conditions::people::dialogue::is_in_dialogue_with_player crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d39d0
ported	f4_gameplay::conditions::people::dialogue::is_player_in_conversation crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d3b50
ported	f4_gameplay::conditions::people::dialogue::is_voice_of_activator crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cfd80
ported	f4_gameplay::conditions::people::dialogue::players_answer crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d8040
ported	f4_gameplay::conditions::people::equipment::fits_slot crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c7090
ported	f4_gameplay::conditions::people::equipment::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c9020 0x1404cba90 0x1404cbbc0 0x1404cbd20 0x1404cf520 0x1404d3030 0x1404d75c0 0x1404d81c0 0x1404d83f0
ported	f4_gameplay::conditions::people::equipment::has_equipped crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cd5e0
ported	f4_gameplay::conditions::people::equipment::has_main_weapon_with crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d76d0 0x1404d9cd0 0x1404d9e00
ported	f4_gameplay::conditions::people::equipment::has_skill crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cc2c0
ported	f4_gameplay::conditions::people::equipment::has_two_handed_weapon crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d5cf0 0x1404dc570
ported	f4_gameplay::conditions::people::equipment::has_weapon_of_list crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cbb20
ported	f4_gameplay::conditions::people::equipment::kind_of_weapon crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cc190
ported	f4_gameplay::conditions::people::equipment::place_of_weapon crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d8db0
ported	f4_gameplay::conditions::people::equipment::what_is_out crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d6eb0
ported	f4_gameplay::conditions::people::factions::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cd880 0x1404cd8f0 0x1404cd960 0x1404cd9e0
ported	f4_gameplay::conditions::people::factions::is_in_faction crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cad70
ported	f4_gameplay::conditions::people::factions::rank crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cb2c0
ported	f4_gameplay::conditions::people::factions::ranks_above crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c9ae0
ported	f4_gameplay::conditions::people::factions::reaction crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d0650
ported	f4_gameplay::conditions::people::factions::reaction_of_faction crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d0220
ported	f4_gameplay::conditions::people::factions::share_faction crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c8630 0x1404c88d0
ported	f4_gameplay::conditions::people::furniture::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c9140 0x1404c9200
ported	f4_gameplay::conditions::people::furniture::has_entry crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d2a30 0x1404d2ba0
ported	f4_gameplay::conditions::people::furniture::has_keyword crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c94e0
ported	f4_gameplay::conditions::people::furniture::is_furniture crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c92c0
ported	f4_gameplay::conditions::people::furniture::is_furniture_of_base crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c93c0
ported	f4_gameplay::conditions::people::identity::are_alike crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c8750 0x1404c8800 0x1404c88f0 0x1404c8910
ported	f4_gameplay::conditions::people::identity::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cb040 0x1404cc7b0 0x1404ce450 0x1404cfbe0
ported	f4_gameplay::conditions::people::identity::has_playable_race crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cac90
ported	f4_gameplay::conditions::people::identity::is_of_class crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404caa60
ported	f4_gameplay::conditions::people::identity::is_of_race crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cab00
ported	f4_gameplay::conditions::people::identity::is_of_sex crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cac00
ported	f4_gameplay::conditions::people::identity::is_suggested_class crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ce3b0
ported	f4_gameplay::conditions::people::idles::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cc680 0x1404cf660 0x1404cf7d0
ported	f4_gameplay::conditions::people::idles::was_last_idle crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d06f0
ported	f4_gameplay::conditions::people::life::deaths crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cb4d0
ported	f4_gameplay::conditions::people::life::deaths_at crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d3480
ported	f4_gameplay::conditions::people::life::deaths_at_alias crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d3850
ported	f4_gameplay::conditions::people::life::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c8a30 0x1404c8ac0 0x1404ca190 0x1404cbf90 0x1404cc030 0x1404ce460 0x1404ce4e0 0x1404cfb80 0x1404cfff0 0x1404d16c0 0x1404d1750 0x1404d73f0 0x1404d7470 0x1404d7570 0x1404d7df0
ported	f4_gameplay::conditions::people::life::hours_dead crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cfc40
ported	f4_gameplay::conditions::people::life::is_bleeding_out crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ca0b0
ported	f4_gameplay::conditions::people::life::is_limb_gone crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cffa0
ported	f4_gameplay::conditions::people::magic::casting crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ce060
ported	f4_gameplay::conditions::people::magic::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c8490 0x1404cdac0 0x1404cdbc0 0x1404cdc70 0x1404ce270 0x1404d19c0 0x1404d1a40 0x1404d59d0 0x1404d5a60 0x1404d5bd0 0x1404d69c0 0x1404d7030
ported	f4_gameplay::conditions::people::magic::has_skill crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d6a40
ported	f4_gameplay::conditions::people::magic::has_spell_ready crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cdfd0
ported	f4_gameplay::conditions::people::magic::is_chosen_spell crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ce1e0
ported	f4_gameplay::conditions::people::magic::needs_perk crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d6970
ported	f4_gameplay::conditions::people::movement::angle_of_speed crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d53e0
ported	f4_gameplay::conditions::people::movement::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ca240 0x1404ca300 0x1404cd6c0 0x1404ceeb0 0x1404cefa0 0x1404cf9f0 0x1404d4f20 0x1404d4fc0 0x1404d5120 0x1404d52d0 0x1404d77b0 0x1404d8140 0x1404d9390 0x1404da360
ported	f4_gameplay::conditions::people::movement::is_flying crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d3fd0 0x1404d4080 0x1404ddfa0
ported	f4_gameplay::conditions::people::movement::is_ridden crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cf8d0 0x1404de3d0
ported	f4_gameplay::conditions::people::movement::is_riding crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cf880 0x1404de5e0
ported	f4_gameplay::conditions::people::movement::is_sneaking crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ceec0
ported	f4_gameplay::conditions::people::movement::matches_change crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d8420
ported	f4_gameplay::conditions::people::movement::quarter crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d3ea0
ported	f4_gameplay::conditions::people::movement::turning crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d03d0
ported	f4_gameplay::conditions::people::packages::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c9c20 0x1404ccf50 0x1404d5950 0x1404d7200 0x1404d9070
ported	f4_gameplay::conditions::people::packages::has_package crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cd1b0
ported	f4_gameplay::conditions::people::packages::is_at_place crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d4d30
ported	f4_gameplay::conditions::people::packages::lacks_value crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d4b60
ported	f4_gameplay::conditions::people::packages::number_of_input crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d4c50
ported	f4_gameplay::conditions::people::packages::number_of_kind crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cc390
ported	f4_gameplay::conditions::people::packages::warnings crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ccd70
ported	f4_gameplay::conditions::people::player::are_controls_enabled crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cb5d0
ported	f4_gameplay::conditions::people::player::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c7320 0x1404c8520 0x1404cd320 0x1404cf530 0x1404cfb20 0x1404cfc10 0x1404cfcc0 0x1404cfd00 0x1404d0890 0x1404d1550 0x1404d7140
ported	f4_gameplay::conditions::people::player::is_first_person crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cfe50 0x1404de2c0
ported	f4_gameplay::conditions::people::player::is_in_region crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d7c20
ported	f4_gameplay::conditions::people::relationships::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d2d10 0x1404d2dc0 0x1404d2e70 0x1404d3130 0x1404d44d0
ported	f4_gameplay::conditions::people::relationships::is_parent crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d45d0
ported	f4_gameplay::conditions::people::things::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c98e0 0x1404cd4c0 0x1404ce980 0x1404d0810 0x1404d4e30 0x1404d4ea0 0x1404d5c60 0x1404d82c0 0x1404d8780 0x1404d8fe0 0x1404d9f20 0x1404da2a0
ported	f4_gameplay::conditions::people::things::is_in_players_settlement crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d98f0
ported	f4_gameplay::conditions::people::things::is_owned_by crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ce8d0
ported	f4_gameplay::conditions::people::values::base_value crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c8050
ported	f4_gameplay::conditions::people::values::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cc8b0
ported	f4_gameplay::conditions::people::values::has_perk crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d0780
ported	f4_gameplay::conditions::people::values::is_last_crippled crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d86c0
ported	f4_gameplay::conditions::people::values::is_zone_above_player crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d9ea0
ported	f4_gameplay::conditions::people::values::level crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cb440
ported	f4_gameplay::conditions::people::values::levels_above_player crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404d7390
ported	f4_gameplay::conditions::people::values::part_left crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c7ed0
ported	f4_gameplay::conditions::people::values::permanent_value crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c7f60
ported	f4_gameplay::conditions::people::values::value crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404c7e20
ported	f4_gameplay::conditions::people::vats::function crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cdd00 0x1404cdd70 0x1404cdf70 0x1404d0db0 0x1404d0e30 0x1404d0eb0 0x1404d0f40 0x1404d0fd0 0x1404d1050 0x1404d10d0 0x1404d1190 0x1404d1210 0x1404d1290 0x1404d1310 0x1404d13b0 0x1404d1440 0x1404d14c0
ported	f4_gameplay::conditions::people::vats::height_of_target crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404cddf0
ported	f4_gameplay::conditions::people::movement::Movement::flight crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404ddf90
dropped	nothing in the executable refers to it	0x1404dc750
generated	f4_gameplay::conditions::Function	0x1404dedc0 0x1404dee70
```
