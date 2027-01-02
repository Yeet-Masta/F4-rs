# 2-conditions-world: what conditions ask about the world (W4)

No new dependency, and no `Cargo.toml` changed. Built on `2-conditions-people` and `2-ai-package-rules`, which are in `claude/2-train6`, where this branch begins.

## Result

`f4_gameplay::conditions::world::function` finds the 229 functions that `2-conditions-people` left. Together they are all 479 that conditions can have, and no number is in both; a test looks at that. Each has its number, its name, its `Signature` and its answer.

The owner's nine plugins have 130,627 conditions. **101,209 of them ask 145 of the functions here**; 84 are never asked, and are here too. The most frequent are `GetStageDone` (18,638), `GetIsID` (17,971), `GetVMQuestVariable` (11,742), `GetGlobalValue` (10,843), `GetIsAliasRef` (5,992), `GetDistance` (4,737), `HasRefType` (4,535) and `GetIsVoiceType` (4,233).

| File in `conditions/world/` | Functions | Conditions | The world is asked through |
|---|---:|---:|---|
| `objects.rs` | 38 | 34,553 | `Objects` |
| `quests.rs` | 4 | 22,864 | `Quests` |
| `scripts.rs` | 3 | 12,204 | `Scripts` |
| `game.rs` | 6 | 11,950 | `Game` |
| `locations.rs` | 34 | 9,252 | `Places` |
| `positions.rs` | 15 | 5,069 | `Positions` |
| `scenes.rs` | 9 | 1,834 | `Scenes` |
| `items.rs` | 17 | 1,613 | `Items` |
| `time.rs` | 14 | 586 | `Clock` |
| `behavior.rs` | 17 | 391 | `Behavior` |
| `commands.rs` | 8 | 327 | `Commands` |
| `motion.rs` | 14 | 162 | `Motion` |
| `vats.rs` | 1 | 162 | `VatsShots` |
| `weather.rs` | 7 | 93 | `Sky` |
| `camera.rs` | 5 | 52 | `Camera` |
| `workshops.rs` | 5 | 41 | `Workshops` |
| `health.rs` | 16 | 27 | `Health` |
| `perks.rs` | 6 | 21 | `Perks` |
| `relations.rs` | 10 | 8 | `Relations` |

**How a world uses it:** implement the traits, those of `people` too. `signature` is `world::signature(condition)`, and `ask` is `world::function(id)?.ask(self, question)`; a world that has both looks in `people` as well. Use `world::signature` and not the field of the function: what the second parameter of `GetVATSValue` is depends on the first.

**What is not there yet comes in through the traits.** They build on those of `people` where these already say it (`Things::location`, `Life`, `Equipment`, `Magic`, `Movement`, `Combat`, `Crime`, `Dialogue`).

| Trait | Who will know |
|---|---|
| `Objects` | `f4_world::References` itself for base, cell, place, flags and locks; `2-ref-actions` for doors and containers, `2-ai-crime` for owners |
| `Places` | `f4_world::places::locations` has nearly all of it (`2-places`), `2-cells` the cells |
| `Quests`, `Scenes` | `2-quests`, `2-scenes`, `f4_gameplay::scenes` and `dialogue` |
| `Scripts` | the script machine, with the bindings of `2-script-events` |
| `Items` | `f4_gameplay::inventory` |
| `Positions`, `Motion` | `2-ground`, `2-bodies`, the slices for movement |
| `Clock`, `Sky` | `2-calendar`, `2-weather` |
| `Health`, `Behavior` | the slices of the AI, `2-dismember`, `2-casters` |
| `Camera`, `VatsShots` | `2-camera`, and the slice for V.A.T.S. |
| `Commands`, `Relations`, `Workshops`, `Perks`, `Game` | `2-idles` for the note of an action, `2-ai-crime`, `2-settlements`, `2-progress`, `2-ui-stack` |

## Proof

`crates/f4-oracle/tests/conditions_world.rs`, 7 tests, all ignored, as they need the executable, and two of them the plugins. They take 9 seconds in debug.

| Test | What it compares |
|---|---|
| `answers_about_the_made_up_world_are_the_same` | Each of the game's 229 functions and ours in 1,500 made-up worlds with three questions each, about a million questions: all with the same answer bit for bit. Each function gives at least two different answers, but for the 8 that always give the same |
| `functions_want_to_know_the_same` | Name, whether it needs a subject, and what its parameters are, with the game's table and its own functions for that |
| `no_function_is_missing` | Each of the 479 functions of the game is in `people` or in `world`, and none in both |
| `types_of_objects_have_the_same_numbers` | The numbers for `GetIsObjectType` with those of the game's own factories of forms |
| `who_changes_is_somebody_else_at_once` | The difference of the first row below, with the old result and the new one |
| `conditions_of_plugins_find_their_function` | All 101,209 conditions: each finds its function, names a form of the type that it expects, and has only numbers that it knows |
| `conditions_of_plugins_can_be_asked` | The same conditions, but for those with text, in many made-up worlds |

**The made-up world** is that of `conditions_people`, used as it is: this test includes its four files by `mod`, and changes nothing in them. About 130 more functions of the game have stand-ins, among them a small script machine, so that the game's own code runs that looks for a script at a thing or at its aliases.

**What that proves and what not** is as in `2-conditions-people`: the decisions inside each function, its defaults, and which getter it asks with which arguments are the game's. What the getters do is not compared, as they belong to other slices. The names that the traits give to facts are mostly from the program database and not proven by the test.

Five tests in `f4-gameplay` need nothing.

### What the comparison found

The first complete run differed for 5 functions. Three were mistakes of the test. These were in the port, or came up with it:

- A script that declares a variable, but is not at the alias that is looked at, gives 0 and ends the search. See "Bugs of the original that are kept".
- Five functions can be asked about nobody, or not, other than I had written it, and `GetTransmitterDistance` was missing. The two tests about the table of the game found that.

### Planted errors

81 different ones, one at a time, in all 19 files. 76 were found at once. **Five were missed at first**: how much rain the record scales down, and three about the spell or the gun of a shot in V.A.T.S. Now transitions often lie near the moment when rain begins, and the function with 22 questions in one is asked 80 times in each world; all four are found. The fifth changed a branch for variables without a name that could never change an answer. The branch is gone.

## Decisions

- **A scene in a condition is a form.** The game says that this parameter is no form, but corrects its number for the load order when it loads the condition. Ours has the corrected number only for forms.
- **A world gives its `References`**, and functions read base, cell, place, size, flags and locks there. So nobody has to answer for each of them.
- **The types of objects have the numbers of the editor's list**, 36 of them, written out like other enums. 0x74 in a plugin is a terminal.
- **Numbers of the game stay numbers** where their meaning is not known: causes of death, kinds of commands, refusals, kinds of bumps.

## Bugs of the original that are kept

All are what records see, so changing them needs the owner's word.

- **`GetWithinDistance`** takes the bits of the distance for a whole number. Three conditions of the owner's plugins say 10000.0 and one says 1000.0. They are true at any distance in the same place. Two others have a small whole number and work, and one has 0.
- **`Exists`** is false if it is asked about the same thing that it names.
- **Variables of scripts at aliases** (`GetVMScriptVariable`): if something is in two aliases of the quest and the script is at the second one, the answer is 0.
- **`GetActionDataFlag`** never sees the last of the 32 flags. Nobody asks for it.
- **`IsFacingUp` and `IsLeftUp`** are both true for who has no spine.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| What somebody is one of, or their voice, changes while only they are asked about (`GetIsID`, `GetIsVoiceType`) | Gives the last answer again until somebody else is asked about, or the perks of somebody are looked at | Looks each time | Nobody, or whoever waits for a condition that only then becomes true | `who_changes_is_somebody_else_at_once` in `crates/f4-oracle/tests/conditions_world/asking.rs` |
| `IsKillerObject` about somebody dead of whom the game did not note how | Crashes | Is false | Nobody, unless a mod asks | None, as the original crashes |
| `GetCommandLocationDistance` if nobody has a command, but the place of the last one is still there | Crashes | Is 0 | Nobody, unless a mod asks | None, for the same reason |
| `IsCellOwner` without a cell | Crashes | The cell has no owner | Nobody, unless a mod asks | None, for the same reason |

## Not tested

- Nothing uses the functions yet, as no crate has a world that answers all traits.
- The getters of the game behind the traits, see above.
- `GetRealHoursPassed` for more than 292 million years of play.
- `GetEventData` with its real event: the stand-in gets the same question from both.

## Wrong types elsewhere

`Things::location` and `Life::location_in_alias` in `conditions/people` give a `Link<f4_forms::location::Location>`, which is a place of a package. They mean `f4_forms::world_location::WorldLocation`. The functions here turn one link into the other. Whoever may change `people` can correct both, and then take out the two conversions in `locations.rs`.

## Ledger

245 rows are closed: 241 `ported`, 3 `generated`, 1 `dropped`. One of them, `GetVATSValue` 0x1404c62b0, was in no slice; no other brief names it.

**One row of the slice stays `todo`:** 0x1404dc970 looks whether anything of a list is equipped, for `GetEquipped`. `people::equipment::Equipment::has_equipped` says that the world does this, so whoever implements the trait closes it.

## Slices that should follow

1. Whoever builds the world implements the traits. `Objects`, `Quests`, `Scripts` and `Game` answer 80 of 100 conditions here.
2. A small one: what `people` and `world` both have (`angle_from_level`, `in_degrees`, the degrees in a radian) moves to `conditions.rs` or `f4_core::maths`, with the two types above. This task could not change `people`.

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::conditions::world::behavior::Behavior::has_no_rumors crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cf830
ported	f4_gameplay::conditions::world::behavior::Behavior::is_alert crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cb550
ported	f4_gameplay::conditions::world::behavior::Behavior::is_in_action crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d9b10
ported	f4_gameplay::conditions::world::behavior::Behavior::is_starting_action crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d9a80
ported	f4_gameplay::conditions::world::behavior::Behavior::is_trespassing crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cce40
ported	f4_gameplay::conditions::world::behavior::Behavior::is_waiting crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cc600
ported	f4_gameplay::conditions::world::behavior::Behavior::offers_services crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404ce640
ported	f4_gameplay::conditions::world::behavior::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404ca7a0 0x1404cc9c0 0x1404ce140 0x1404d04a0 0x1404d09a0 0x1404d46f0 0x1404d6de0 0x1404d8ac0 0x1404d9300 0x1404d97c0
ported	f4_gameplay::conditions::world::camera::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cfed0 0x1404d3d20 0x1404d3da0 0x1404d3e20 0x1404da040
ported	f4_gameplay::conditions::world::commands::about_action crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d8500 0x1404d8540 0x1404d8580 0x1404d85d0 0x1404d8620
ported	f4_gameplay::conditions::world::commands::about_commands crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d8800 0x1404d8890
ported	f4_gameplay::conditions::world::commands::kind_of_command crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d8970
ported	f4_gameplay::conditions::world::game::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7c20 0x1404cb360 0x1404cb3d0 0x1404cfa60 0x1404cfac0 0x1404d1570
ported	f4_gameplay::conditions::world::health::Health::action_points_left crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cc830
ported	f4_gameplay::conditions::world::health::Health::has_planted_explosive crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d0560
ported	f4_gameplay::conditions::world::health::Health::is_injured crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d41c0
ported	f4_gameplay::conditions::world::health::Health::is_reanimating crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404da460
ported	f4_gameplay::conditions::world::health::Health::is_unique crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7d10
ported	f4_gameplay::conditions::world::health::Health::was_eaten crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c6e70
ported	f4_gameplay::conditions::world::health::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c6dc0 0x1404ce320 0x1404ce590 0x1404cf2e0 0x1404cfde0 0x1404cff00 0x1404d0090 0x1404d0150 0x1404d0b40 0x1404d0c90
ported	f4_gameplay::conditions::world::items::Items::is_overloaded crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d8ea0
ported	f4_gameplay::conditions::world::items::about_contents crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c85b0 0x1404c8d40 0x1404c8e30 0x1404c8f20 0x1404c9090 0x1404d18a0 0x1404d8b50
ported	f4_gameplay::conditions::world::items::about_item crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c6f10 0x1404d0a90 0x1404d7fc0 0x1404d8680 0x1404d9860
ported	f4_gameplay::conditions::world::items::count crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c8b50
ported	f4_gameplay::conditions::world::items::count_of crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404dc4a0 0x1404dcb10 0x1404dd0c0
ported	f4_gameplay::conditions::world::items::covers_body_part crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d17e0 0x1404dc1b0
ported	f4_gameplay::conditions::world::items::wears_labeled crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d1ac0 0x1404dca80
ported	f4_gameplay::conditions::world::locations::about_aliases crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d20a0 0x1404d2210 0x1404d2330 0x1404d2520 0x1404d26a0 0x1404d28e0 0x1404d2980 0x1404d36c0 0x1404d37c0 0x1404d3910
ported	f4_gameplay::conditions::world::locations::about_cells crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c73b0 0x1404ca840 0x1404ca8e0 0x1404ca9b0 0x1404ccec0 0x1404ce840 0x1404cf480 0x1404d1da0
ported	f4_gameplay::conditions::world::locations::about_locations crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d1b60 0x1404d1be0 0x1404d1c80 0x1404d1d20 0x1404d1e20 0x1404d1eb0 0x1404d1f30 0x1404d22c0 0x1404d24b0 0x1404d27d0 0x1404d2860 0x1404d3510 0x1404d3650 0x1404d3750
ported	f4_gameplay::conditions::world::locations::is_at_any crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d1fb0
ported	f4_gameplay::conditions::world::locations::shares_location crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404db040 0x1404db0e0
ported	f4_gameplay::conditions::world::motion::Motion::height_of_used crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d6920
ported	f4_gameplay::conditions::world::motion::Motion::is_on_path crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d74f0
ported	f4_gameplay::conditions::world::motion::Motion::is_sprinting crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cf050
ported	f4_gameplay::conditions::world::motion::Motion::is_turning crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d64e0
ported	f4_gameplay::conditions::world::motion::angle_of_speed crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d5700
ported	f4_gameplay::conditions::world::motion::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7480 0x1404cbe10 0x1404cbed0 0x1404d4270 0x1404d4320 0x1404d5600 0x1404d5d90 0x1404d6480
ported	f4_gameplay::conditions::world::motion::side crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d0260
ported	f4_gameplay::conditions::world::objects::about_identity crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7290 0x1404ca5a0 0x1404caba0 0x1404cae60 0x1404caf60 0x1404cb0c0 0x1404cb230 0x1404cd7c0 0x1404d0450 0x1404d0480 0x1404d1940 0x1404d2150
ported	f4_gameplay::conditions::world::objects::about_owners crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cd420 0x1404cd550 0x1404ce760 0x1404d35a0 0x1404d4ac0 0x1404d7f20 0x1404d9720
ported	f4_gameplay::conditions::world::objects::about_state crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c6ff0 0x1404c72a0 0x1404c75b0 0x1404c7da0 0x1404c8170 0x1404c83d0 0x1404ccfe0 0x1404cd070 0x1404cd130 0x1404cda50 0x1404cdb70 0x1404cf9c0 0x1404d2740 0x1404d67e0 0x1404d6840 0x1404d68a0
ported	f4_gameplay::conditions::world::objects::has_key crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404da1a0
ported	f4_gameplay::conditions::world::objects::is_of_type crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cb190 0x1404d05b0
ported	f4_gameplay::conditions::world::perks::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d6ad0 0x1404d6b10 0x1404d8350 0x1404d83a0 0x1404da420
ported	f4_gameplay::conditions::world::perks::has_damage_type crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d6b80
ported	f4_gameplay::conditions::world::positions::Positions::is_under_water crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404da150
ported	f4_gameplay::conditions::world::positions::about_distances crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7630 0x1404c76c0 0x1404c7770 0x1404c82a0 0x1404d72b0 0x1404d9fc0
ported	f4_gameplay::conditions::world::positions::about_positions crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7810 0x1404c78b0 0x1404c7960 0x1404c7a10 0x1404c7b80 0x1404cf920 0x1404da0f0
ported	f4_gameplay::conditions::world::positions::heading_to crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cb940
ported	f4_gameplay::conditions::world::quests::event_says crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d2fa0
ported	f4_gameplay::conditions::world::quests::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c9970 0x1404c99e0 0x1404c9a60
ported	f4_gameplay::conditions::world::relations::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cd750 0x1404cdfb0 0x1404cdfc0 0x1404d2f00 0x1404d43d0 0x1404d5b40 0x1404d5ea0 0x1404d5f40 0x1404d5fe0 0x1404d7a60
ported	f4_gameplay::conditions::world::scenes::Scenes::is_talking crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404cc930
ported	f4_gameplay::conditions::world::scenes::Scenes::line_seconds crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d8240
ported	f4_gameplay::conditions::world::scenes::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d3210 0x1404d32e0 0x1404d33c0 0x1404d8a40 0x1404d8c40 0x1404d8f10
ported	f4_gameplay::conditions::world::scenes::has_rumor crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404d8cc0
ported	f4_gameplay::conditions::world::scripts::find crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404da9a0 0x1404dd760
ported	f4_gameplay::conditions::world::scripts::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c9680 0x1404c9810 0x1404c9890
ported	f4_gameplay::conditions::world::scripts::look_into crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404da810
ported	f4_gameplay::conditions::world::scripts::variable_of_form crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404dae10
ported	f4_gameplay::conditions::world::time::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c7c90 0x1404c8100 0x1404cd2b0 0x1404ce6f0 0x1404cea30 0x1404ceab0 0x1404ceb30 0x1404cebb0 0x1404cec30 0x1404cecb0 0x1404ced30 0x1404cedb0 0x1404cee30 0x1404d7e40
ported	f4_gameplay::conditions::world::vats::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c62b0
ported	f4_gameplay::conditions::world::weather::falls crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404de550 0x1404de670
ported	f4_gameplay::conditions::world::weather::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404c9cc0 0x1404c9d70 0x1404c9e20 0x1404c9ea0 0x1404c9f20 0x1404c9fa0
ported	f4_gameplay::conditions::world::weather::is_weather_now crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404ca010
ported	f4_gameplay::conditions::world::workshops::function crates/f4-oracle/tests/conditions_world/asking.rs::answers_about_the_made_up_world_are_the_same	0x1404ca3f0 0x1404ca470 0x1404d9ba0 0x1404d9d70 0x1404da4e0
ported	f4_gameplay::conditions::people::equipment::has_weapon_of_list crates/f4-oracle/tests/conditions_people/asking.rs::answers_about_made_up_people_are_the_same	0x1404dc0c0
generated	f4_gameplay::conditions::world::scripts::variable_of_form	0x1404dec70 0x1404ded10 0x1404ded70
dropped	nothing keeps the last answers, as each question looks again	0x1404da5c0
```
