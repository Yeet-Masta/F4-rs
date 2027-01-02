# 2-vats: V.A.T.S. (slice 61 of the map of the AI)

Builds on `claude/2-train14`. No new dependency, and no shared type is changed.

## Result

`f4_gameplay::vats` has the rules of V.A.T.S.: whom and what the player can choose, what hits and what it costs, and how the game shows it.

| Module | What it does |
|---|---|
| `targets` | Who counts as a target, which one is first, the next to the left and right, the one where the stick or the middle of the picture points, and the parts of a body in their order |
| `chance` | How exact a weapon is, and the chance to hit a part |
| `plan` | The queue of shots: what each costs, loading in between, why one is refused, taking back, what perks add, and the commands that come out of it |
| `critical` | The meter, and critical hits that are put aside |
| `command` | A command, and what it still needs: to sheathe, load, turn, aim, shoot |
| `playback` | Shows one command after the other, until nothing is left |
| `director` | Which camera path, which shot of it, for how long, and when the next one comes |
| `news` | What shots, models, hits and deaths change in that |
| `warp` | Going to somebody for a blow |
| `kill` | Kills that are shown in the middle of a fight, without the menu |
| `aiming` | Where a shot goes that has to hit or to miss, and how people turn |
| `time` | How fast time goes for the player and for others, and damage meanwhile |
| `light` | The light at the target in the menu |
| `stage` | What all of this needs from the world, and gives back |

**Nothing calls it yet.** The frame of `f4-game` has to call `Vats::update`, and the menu `Targets` and `Plan`.

What comes from outside:

| From | As |
|---|---|
| People, their places, weapons, bullets, perks, animations, ways, menus | trait `Stage`, and `Hunt` on top of it for kills in a fight |
| Camera paths and their conditions | `Stage::choose_path`. `camera::path` has the choice |
| Where the camera of a shot stands | `camera::staged`, which gets the shot of `Director::shot` and the target of `Vats::target` |
| The damage of a shot before it is fired | `Stage::foresee`, `Hunt::damage_of`, and a number for the menu |
| Lines of sight of the physics | A closure of `TargetSettings::is_seen` |
| What others have to do | The list of `Order`: shoot, turn, move, show a menu, play a sound, change the picture |

For the menu (`2-menus`), all is plain data: `Targets`, `Part`, `Plan::steps`, `Plan::groups`, `Plan::boost_of_next`, `Plan::whole_chance`, `health_left`, `Meter`, and `Refusal` for why a shot cannot be planned. Three settings are left for it, as they only say how often the picture is made anew: `fVATSTimeMultTargetSelect`, `fVATSPartChanceUpdateSec` and `fVATSTargetUpdateSec`.
It shows a chance of 95 percent at most.

## Proof

`crates/f4-oracle/tests/vats/`, 20 tests against functions of the executable (C1), profiles `exe plugins`. Both sides get the same made-up world, and the real weapons, projectiles, bodies, races, camera paths and shots of the owner's plugins. Seed 0 has the real settings, the others made-up ones.

| Test | How much | What |
|---|---:|---|
| `all_weapons_against_all_parts` | 19,200 | How exact, and the chance, with wounds, perks and distances |
| `the_same_people_are_targets` | 20,000 | Whether somebody can be a target |
| `targets_have_the_same_order` | 4,000 | Order, first choice, left and right |
| `a_stick_and_the_middle_of_the_picture_choose_the_same` | 10,000 | The other two ways to choose |
| `bodies_have_the_same_parts` | 6,000 | Parts of the bodies, also of the same name, and the next one |
| `the_same_is_planned` | 10,565 steps | Adding, refusing, taking back, loading, costs, commands |
| `perks_help_the_same_way` | 9,208 attacks | More damage and critical hits |
| `charging`, `hits_charge_the_meter`, `using` | 10,000 each | The meter |
| `whole_rounds` | 240,000 frames, 10,659 rounds | After each frame: all orders (1.02 million), commands, state, camera path, shot, times, target. Shots, hits, deaths and menus come at random |
| `the_same_kills_are_shown` | 12,000 | Kills with shots, blows and spells in a fight |
| `the_same_stranger_is_known` | | The Mysterious Stranger |
| `shots_fly_the_same_way` | 20,000 | Place and direction of a shot |
| `people_turn_the_same_way` | 10,000 | Turning to a target |
| `all_kinds_of_projectiles_are_there` | | That the plugins have what the test above needs |
| `time`, `slowed_time_and_harm`, `light`, `what_there_is_to_see` | 10,000 each | The small rules |

29 tests in `f4-gameplay` show the same without the game, with values worked out by hand.

All of it takes 19 s in debug in one process. Each test also passes alone, and all do in a random order.

**Planted errors:** 30, each on its own. 26 were caught at once. The other four were: a meter that is exactly full, looking through the sights before a spell, shots that go through people without the perk, and parts of a body with the same name. The tests had no such cases. Now they have, and catch all four.

## Not tested

- `TargetSettings::is_seen` (lines of sight to a target), against the game. It needs the physics of a loaded cell.
- `Plan::whole_chance`, `PlanSettings::{reach, reach_of_plans, can_reach}`, against the game. They were read out of larger functions of the menu.
- How it looks. Where the camera stands for a path and a shot is compared in `cameras` (`2-camera`); here it is compared which path and shot is on, and for how long.

## Decisions

- **Orders in place of calls.** The original shoots, moves people and opens menus in the middle of its rules. Here the rules give a list, in the same order, so that they do not need the whole game.
- **The damage of a shot is asked for.** The original fires a projectile without effect and makes a whole `HitData` for it. That belongs to hits and projectiles.
- **The blur between two shots is left out.** The original has code for it, but it never shows.
- Oddities that stay, as one could notice them or they are in the game's balance:

| What | What the original does |
|---|---|
| A weapon with 256 bullets loaded | Counts as empty, as the number has one byte |
| A chance of 0 for the meter to fill again | Still happens if the dice show 0 |
| `bVATSIgnoreProjectileTest` for spells | Works the other way around than for shots |
| A spell around the player, with nobody in front | Forgets whether all of them die |

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A missed shot in V.A.T.S. at something without a body, with a projectile that falls | Takes its direction from memory that nobody has written | Goes where the shooter looks | Nobody, as far as known | None, as the original has no fixed result |
| The cost of a command of V.A.T.S. without a shot | Divides by 0, and the cost is no number | Costs nothing | Nobody, as far as known | None |
| A camera path of V.A.T.S. whose shots go in a circle, and no model appears for any | Never ends | Ends after one round | Broken mods only | None |
| Somebody who vanishes while V.A.T.S. shows an animation of the player with them | Crashes | Goes on with the player's own blow | Nobody, as far as known | None, as the original crashes |
| A blow in V.A.T.S. whose target is gone, with nothing planned after it | Reads behind the end of its list | Stops | Nobody, as far as known | None |

## Ledger

`cargo xtask mark -` with a list of 75 lines for 103 functions: 85 `ported`, 10 `generated`, 8 `dropped`. Dropped are seven functions for listeners to events, as orders go out in place of them, and 0x140feeb90, which looks for a wall between the Mysterious Stranger and the target but says yes whatever it finds.

The rows of `VATSMenu` stay open for the slice of the menu. These of its functions need only the drawing and the buttons from now on:

| Function | Is here |
|---|---|
| `IsValidVATSTarget` 0x140bd48b0 | `TargetSettings`, `targets` |
| 0x140bda3c0, 0x140bde7b0, 0x140bd9740 (list, order, next target) | `Targets::new`, `choose_first`, `cycle` |
| 0x140bda7e0, 0x140bdabc0 (parts, next part) | `Chooser::parts`, `next_part` |
| `QueueAction` 0x140bd8890, 0x140bd9900, 0x140bdeb90 | `Plan::add`, `take_back`, `check` |
| `GetNumVATSRoundsToFire` 0x140bd5720 | `PlanSettings::shots_of` |
| `InitializeVATSPlaybackCommand` 0x140bde4a0 | `Plan::commands` |

## What should follow

| Slice | Functions that are open for it |
|---|---|
| Hits: the damage before a shot is fired (`HitData`) | 0x140fbf390, 0x140fdffa0 |
| Projectiles: shots without effect that only look for what they would hit | 0x140fe6510, 0x140fe6690, 0x140fe8990, 0x140fe8f10, 0x140fe90a0, 0x140fe9340, 0x140fec300 |
| Animation: how long a clip takes until its blow | 0x140fe7450 |
| Drawing: the lamp at the target | 0x140fe4d90, 0x140fe4e60 |
| `f4-game`: implement `Stage` and `Hunt`, call `Vats::update` in the frame, and carry out the orders | |
