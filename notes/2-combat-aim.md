# 2-combat-aim: where fighters aim and look (AI38)

No new dependency and no shared type is changed. Everything is in `crates/f4-ai/src/combat/aim*`. In `combat.rs` there is one new line, for the module.

## What is there

All are in `f4_ai::combat::aim`.

| Type | What |
|---|---|
| `Aim`, `Manner` | One place that a fighter could aim at, with a rank. A `Manner` is how it is found: fixed, following the target, following it for a strike, leading it for a shot, copying where somebody else aims, or keeping from aiming |
| `Shooting`, `Shot` | What an aim for a shot knows: how the fighter will stand, where the muzzle will be, where the target will be, how long the projectile flies, how far it misses on purpose, and since when something has been in the way |
| `Aims` | The arena of all aims, by `AimKey`, and the questions about those of one fighter: where and at whom they aim with a weapon, and whether they could hit from another place |
| `View`, `Gaze`, `ViewSettings` | Where the eyes go: to the target, along the way now and then, or to something for a moment |
| `Spread`, `Holder`, `Handling` | How wide the cone of a weapon is at the moment, where the shots of it go, and how the weapon kicks |
| `motion::{Act, Motion, Clip, Wanted, choose, time_until}` | Which action each thing needs that a fighter does with an animation, how far and where to an animation moves them, and which of several fits |
| `Moment`, `Aimer`, `Surroundings` | What an aim looks at while it is brought up to date |
| `angle_to_hit`, `flight_time` | How to shoot at something if the projectile falls |

## How to use it

1. A tree makes an aim (`Aim::shoot`, `strike`, `follow`, `at`, `copy`, `disable`), puts it into `Aims`, and gives the key to the `Fighter`. `Aims::remove` takes it away again. Every fighter also has `View::of_target` and `View::of_way`.
2. The `Parts` of a fighter pass these on:

| `Parts` | Here |
|---|---|
| `update_aim` | `Aim::update_if_due` |
| `renew_aim` | `Aim::renew` |
| `rank_aim` | `Aim::ranks` |
| `is_aim_new` | `Aim::is_new` |
| `aim_manner` | `Aim::body_manner` |
| `end_aim` | `Aims::remove` |
| `update_view`, `end_view` | `View::update` and `View::rank`; a view that `has_ended` and is a glance can go |

3. Before and after a shot: `Aim::begin_firing`, and `Aims::end_shot` once the projectile has left. `Spread::shoot` and `directions` belong to the weapon, `Spread::update` to each frame.
4. Whoever passes on that the way changed also calls `View::change_way`.

## What comes in from elsewhere

`Surroundings` asks for all of it. Its methods stand in the order of these topics.

| What | From |
|---|---|
| Who somebody is, where they stand, who fights whom | the world, 35 |
| What the fighter noticed of somebody else than the target, and what the group knows | `detection`, 35 (`GroupTraces`) |
| Parts of bodies, sizes, heights of eyes, directions, faces | bodies, head tracking |
| How the fighter and the target will stand after some seconds | movement |
| The muzzle: a node of the model, or a place that depends on stance and weapon | animations |
| What a shot meets, whether an explosion reaches somebody, whether a line is clear or can be walked | physics, navigation |
| How much damage something does if it is shot to pieces | 36 and whoever has destructible things |

- **`motion::Clip`** is what the files of animations say about a clip: its way, its length, and when its way has a certain length.
- **How fast a projectile is** comes in through `Shot::speed`. The original asks `CombatUtilities::CalculateProjectileSpeed`, which belongs to 36.
- **Accuracy and perks** come in through `Holder`. How far somebody misses on purpose (`Shooting::inaccuracy`) is set by the tree for guns (46, 47).

## Proof

`crates/f4-oracle/tests/combat_aim/`: 8 tests, all against the game's own code (C1). They need the profile `exe`; names came from `pdb`. All together take about 5 s in debug.

| Test | Compared |
|---|---|
| `aims_go_the_same_way` | An aim of each of the six kinds through 12 steps in a made-up world: updates, new targets, shots, and every way to ask whether something can be hit, is in range or in the arc. After each step the save is the same byte for byte, and so are the questions to the world that have numbers in them, in order, and the number of dice thrown |
| `new_aims_are_the_same` | The constructors, by their saves |
| `fighters_use_their_aims_alike` | What a fighter does with several aims: target and place for a weapon, lines of sight, hits from elsewhere, and the end of a shot |
| `views_go_the_same_way` | The three kinds of views, in the same way |
| `weapons_spread_and_kick_the_same` | A weapon with any numbers in any hands, 30 steps of time, shots and kicks: the cone, where up to 12 projectiles go, and the kick |
| `animations_move_people_the_same_way` | Length, direction and goal of made-up clips, whether they fit, which idle is chosen, and how long it takes until something happens |
| `acts_need_the_same_actions` | All 41 acts, by the game's own table |
| `directions_have_the_same_numbers` | The eight directions as numbers |

**Saves both ways:** each aim and view begins with made-up bytes that both sides read, and both write the same after each step.

**How often:** 1,500 to 5,000 cases of each in every run, and once 100,000 of each of the six that make up a world, and 30,000 after the last change.

**Where the last digits may differ:** places, by 1 in 100,000, and only after the body of the fighter leaned, as matrices are multiplied in another order here; when a glance begins, by 1e-5 s, as it is added up in another order; directions of shots, by 2e-5. All else is the same bit for bit.

**29 tests without the game** are in the modules and run in CI.

### Planted errors

180 were planted in the shipped code, one at a time and chosen by chance: another comparison, sign, constant, setting or flag. The tests with the game found 153 (the tests without it 59). 27 were missed:

- **Two showed gaps, and have tests now:** how precisely the body turns to an aim (`body_manner`, which only has a test without the game), and a glance of exactly 0 seconds, for which chance decides.
- **Four were in code that did nothing,** which is gone: a timer that was set twice, and a time limit for whether a target is suspected. The game asks for that in one place only, always without a limit.
- **15 are exact limits** that chance does not hit, such as a distance that is exactly the limit, or a target exactly above the muzzle.
- **Five change nothing,** such as a full turn more before a cosine.
- **One cannot be compared:** whether a line is clear if there is no target. The game does not look whether there is one.

Two tests were wrong themselves and failed once in many thousand cases, which the first round of planted errors showed: one gave only our side a spell with an area of 0, and one compared headings of shots that go straight down, where a heading says nothing. A third one let go of the game too early after it was split into functions. All three are repaired. After that, 100,000 cases of each test and 24 runs of all of them in a row passed.

## Decisions

- **One `Aim` with a `Manner`** in place of six classes. What is the same for all of them stands beside it.
- **The world is a trait and nothing is stored about it.** An aim has no pointer to its fighter; the `Moment` says who it is.
- **A node is kept by its name** and looked up whenever it is needed. The original keeps the node and looks it up again after a save was read.
- **Two slots, one number:** `Purpose` is the form and the slot in one number, as in saves. The plugin of a form does not fit in completely, and the game compares it like this too.
- **`angle_to_hit`, `flight_time` and the turning of vectors** are needed for every shot and are here. The functions of the original that they stand for are in `CombatUtilities`, which is 36, so their rows stay `todo`. `2-combat-threats` can use these.

## What the decompiled text gets wrong

The machine code decided in each of these, and the tests show it.

- The limits of memory and the times of a glance look like constants, and are settings (`fCombatAimLastKnownLocationTimeLimit`, `fCombatViewGlanceTimeMin` and `Max`).
- `iCombatAimMaxIterations` is 10 by default.
- A view turns by the heading of the body, not by where the fighter aims.

## Found and kept

These are "feel", and nobody asked for a change.

- **The settings for the cone of somebody with crippled arms are the wrong way around:** those that are called `MinCone` widen the widest cone, and those called `MaxCone` the narrowest one. By default all of them are the same in pairs, so only changed settings show it.
- **Whether something in the way goes away is asked with a full turn in radians where degrees belong.** So the check is for about 3 degrees to either side, and a fighter who aims elsewhere counts as blocked sooner.
- **Whether a shot from elsewhere would hit** counts with the height of where the fighter stands now, if the projectile falls.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A negative `iCombatAimMaxIterations` | Guesses some billion times where a target will be, and stands still if the guesses do not get better | 1,000 guesses at most | Nobody with the game's own settings | none |

## For those who own the types

- **`f4_gameplay::camera::spring::Spring`** is what `Spread` needs for the kick. `f4-gameplay` is above `f4-ai`, so there is a small one of its own in `spread.rs`. It should move to `f4-core`.
- **`detection::cones` has private functions** that turn a vector and find where somebody has to look (`aim`, `pitch`). `angles.rs` has the same once more. Both should be one.

## Not done or not tested

- **Playing an animation:** `CombatAnimation::Execute`, `CanExecute` and the turning at its start (`ExecuteTween`) need the idles of an actor and their movement. `Motion::turning` works out how far and how fast they turn, and is compared. Their rows are `todo`, like those that read clips (`LoadClipData`, `GetEventTime`, `GetLength`).
- **`FinishLoadGame` of an aim for a shot** is not compared, as nodes are looked up by name here.
- **Nothing in the world implements `Surroundings`** or `Parts` yet.
- **What is asked of the world** is made up in the tests. Whether those functions of the game answer as the docs of `Surroundings` say was only read.
- Broken saves, settings that are no number, and places that are no number.
- **Who has a spread:** `Actor::GetAimModel` and the lists in `AIProcess`, which perks change a cone (`AIProcess_ForEachEquippedWeapon`), the wobble through a scope (`CombatFormulas::CalculateAimModelWobble`), and the record `BGSAimModel` are `todo`. They belong to weapons in hands and to records.

The rows for animations that are left: `0x140ff9600` `0x140ff96c0` `0x140ff9750` `0x140ff98b0` `0x140ff98d0` `0x140ff98e0` `0x140ff9960` `0x140ff9b20` `0x140ff9b40` `0x140ff9ed0` `0x140ff9f20` `0x140ffa0d0`
`0x140ffa210` `0x140ffa350` `0x140ffa6b0` `0x140ffa890` `0x140ffaa50`. Those for a spread: `0x1402e4d50` `0x1402e4dd0` `0x1402e4e50` `0x1402e4ec0` `0x1402e51b0` `0x1402e51f0` `0x140661430` `0x1408437b0` `0x140843920`
`0x140e01600` `0x140e78370`.

## Slices that should follow

1. `Surroundings` and `Parts` for a real actor, once movement, physics and navigation are there. It can be built in parts, topic by topic.
2. Trees for guns, strikes and throwing (45, 46, 49): they make these aims and say when to shoot.
3. Playing idles with a motion: `ExecuteTween` and the mover of an actor.
4. `Spring` to `f4-core`.

## Ledger

161 rows with one call of `cargo xtask mark -`. The tests are `A` `aims_go_the_same_way`, `N` `new_aims_are_the_same`, `L` `fighters_use_their_aims_alike` (all in `combat_aim/aims.rs`), `V` `views_go_the_same_way` (`views.rs`),
`S` `weapons_spread_and_kick_the_same` (`spreading.rs`) and `M` `animations_move_people_the_same_way` (`motions.rs`). Long lines are broken here.

```text
ported | f4_ai::combat::aim::Aim::new N | 0x140fef110
ported | f4_ai::combat::aim::Aim::at N | 0x140fef1b0
ported | f4_ai::combat::aim::Aim::follow N | 0x140ff0e40
ported | f4_ai::combat::aim::Aim::strike N | 0x140ff13d0
ported | f4_ai::combat::aim::Aim::shoot N | 0x140ff1a00
ported | f4_ai::combat::aim::follow::Aim::disable N | 0x140ff4bc0
ported | f4_ai::combat::aim::Aim::copy N | 0x140ff4ed0
ported | f4_ai::combat::aim::Aim::set_place A | 0x140fef4e0 0x140ff1f90
ported | f4_ai::combat::aim::Aim::clear A | 0x140fef510
ported | f4_ai::combat::aim::Aim::score A | 0x140fef520
ported | f4_ai::combat::aim::Aim::update A | 0x140fef590
ported | f4_ai::combat::aim::Aim::update_if_due A | 0x14088e190
ported | f4_ai::combat::aim::Aim::renew A | 0x140ff0a80
ported | f4_ai::combat::aim::Aim::begin_firing A | 0x140ff2e50
ported | f4_ai::combat::aim::Aim::end_firing A | 0x140ff2e70
ported | f4_ai::combat::aim::check::Aim::can_hit A | 0x140fef2d0 0x140ff2140
ported | f4_ai::combat::aim::check::Aim::is_in_range A | 0x140ff2030
ported | f4_ai::combat::aim::check::Aim::is_in_arc A | 0x140ff20e0
ported | f4_ai::combat::aim::check::Aim::can_hit_from A | 0x140fef450 0x140fef460 0x140fef470 0x140fef480 0x140fef4a0 0x140fef4c0 0x140ff1640 0x140ff16d0 0x140ff23b0 0x140ff24e0 0x140ff2630
  0x140ff2670 0x140ff26f0 0x140ff2860 0x140ff29f0
ported | f4_ai::combat::aim::check::Aim::passes A | 0x140ff2b70
ported | f4_ai::combat::aim::check::muzzle_from A | 0x140ff2e80
ported | f4_ai::combat::aim::shoot::muzzle_offset A | 0x140ff3070
ported | f4_ai::combat::aim::shoot::Shooting::find_muzzle A | 0x140ff4960
ported | f4_ai::combat::aim::shoot::Shooting::lead A | 0x140ff41f0
ported | f4_ai::combat::aim::shoot::Shooting::choose_miss A | 0x140ff46a0
ported | f4_ai::combat::aim::shoot::Aim::update_shot A | 0x140ff1da0 0x140ff0920
ported | f4_ai::combat::aim::shoot::Aim::aim_at_target A | 0x140ff3930
ported | f4_ai::combat::aim::shoot::Aim::aim_at_last_place A | 0x140ff3d40
ported | f4_ai::combat::aim::knowledge::Aim::target A | 0x140898120
ported | f4_ai::combat::aim::knowledge::Aim::is_unobstructed A | 0x140fef5b0
ported | f4_ai::combat::aim::knowledge::Aim::was_unobstructed A | 0x140fef740
ported | f4_ai::combat::aim::knowledge::Aim::is_known A | 0x140fef920
ported | f4_ai::combat::aim::knowledge::Aim::is_suspected A | 0x140fefad0
ported | f4_ai::combat::aim::knowledge::Aim::is_obstructed A | 0x140fefc90
ported | f4_ai::combat::aim::knowledge::Aim::is_seen A | 0x140fefe10
ported | f4_ai::combat::aim::knowledge::Aim::seen_place A | 0x140feffe0
ported | f4_ai::combat::aim::knowledge::Aim::visible_place A | 0x140ff01f0
ported | f4_ai::combat::aim::knowledge::Aim::attack_place A | 0x140ff0400
ported | f4_ai::combat::aim::knowledge::Aim::known_place A | 0x140ff0530
ported | f4_ai::combat::aim::knowledge::Aim::suspected_place A | 0x140ff0690
ported | f4_ai::combat::aim::knowledge::Aim::hint_place A | 0x140ff07f0
ported | f4_ai::combat::aim::follow::Aim::follow_target A | 0x140ff0e90
ported | f4_ai::combat::aim::follow::Aim::follow_for_strike A | 0x140ff1420
ported | f4_ai::combat::aim::follow::Aim::update_disabled A | 0x140ff4c70
ported | f4_ai::combat::aim::follow::Aim::end A | 0x140ff4d90
ported | f4_ai::combat::aim::follow::Aim::copy_aim A | 0x140ff4f10
ported | f4_ai::combat::aim::save::Aim::save A | 0x140ff0bd0 0x140ff12b0 0x140ff18f0 0x140ff3200
ported | f4_ai::combat::aim::save::Aim::load A | 0x140ff0d40 0x140ff1340 0x140ff1950 0x140ff3540
ported | f4_ai::combat::aim::save::Aim::class A | 0x140ff0e00 0x140ff1390 0x140ff19c0 0x140ff38f0 0x140ff4e90 0x140ff50f0
ported | f4_ai::combat::aim::save::Aim::of_class A | 0x140ff8bb0 0x140ff8c30 0x140ff8d30 0x140ff8e50
ported | f4_ai::combat::aim::list::Aims::place_for L | 0x1408a0240
ported | f4_ai::combat::aim::list::Aims::target_for L | 0x1408a0320
ported | f4_ai::combat::aim::list::Aims::can_hit_from L | 0x1408a0420 0x1408a04e0 0x1408a06c0
ported | f4_ai::combat::aim::list::is_line_clear L | 0x1408a06f0 0x1408a07c0
ported | f4_ai::combat::aim::list::Aims::end_shot L | 0x14089db30
ported | f4_ai::combat::aim::view::View::of_target V | 0x1409bc040
ported | f4_ai::combat::aim::view::target_view V | 0x1409bc0a0
ported | f4_ai::combat::aim::view::View::glance V | 0x1409bc4a0
ported | f4_ai::combat::aim::view::View::update_glance V | 0x1409bc560 0x1409bc730
ported | f4_ai::combat::aim::view::View::of_way V | 0x1409bc7b0
ported | f4_ai::combat::aim::view::View::update_way V | 0x1409bc8d0
ported | f4_ai::combat::aim::view::View::change_way V | 0x1409bced0
ported | f4_ai::combat::aim::save::View::save V | 0x1409bbec0 0x1409bc5e0 0x1409bcb10
ported | f4_ai::combat::aim::save::View::load V | 0x1409bbf80 0x1409bc670 0x1409bcb50
ported | f4_ai::combat::aim::save::View::class V | 0x1409bc000 0x1409bc380 0x1409bc6f0 0x1409bcc10
ported | f4_ai::combat::aim::save::View::of_class V | 0x1409bdc40 0x1409bdcc0
ported | f4_ai::combat::aim::spread::Spread::new S | 0x140842230
ported | f4_ai::combat::aim::spread::Spread::update S | 0x1408422f0
ported | f4_ai::combat::aim::spread::Spread::directions S | 0x1408424e0
ported | f4_ai::combat::aim::spread::Spread::shoot S | 0x1408429a0
ported | f4_ai::combat::aim::spread::Spread::radii S | 0x140842c40
ported | f4_ai::combat::aim::spread::Spread::radius S | 0x140842f40
ported | f4_ai::combat::aim::spread::Spread::take_kick S | 0x140842f90
ported | f4_ai::combat::aim::motion::Motion::way M | 0x140ff9c50
ported | f4_ai::combat::aim::motion::Motion::place_after M | 0x140ff9d80
ported | f4_ai::combat::aim::motion::Motion::distance M | 0x140ff9f50
ported | f4_ai::combat::aim::motion::Motion::direction M | 0x140ff9fd0
ported | f4_ai::combat::aim::motion::Motion::fits M | 0x140ffa780
ported | f4_ai::combat::aim::motion::Motion::goal M | 0x140ffa940
ported | f4_ai::combat::aim::motion::choose M | 0x140ffa070 0x140ffad90 0x140ffaee0
ported | f4_ai::combat::aim::motion::time_until M | 0x140ffa4a0
generated | f4_ai::combat::aim::Aim | 0x140fef280 0x140ff0af0 0x140ff11c0 0x140ff17f0 0x140ff3180 0x140ff7510 0x140ff76d0 0x140ff8670 0x140ff8750 0x140ff87f0 0x140ff8870 0x140ff88f0 0x140ff8a00
  0x140ff9230
generated | f4_ai::combat::aim::shoot::Shooting | 0x140ff9240
generated | f4_ai::combat::aim::view::View | 0x1409bda00 0x1409bda80 0x1409bdb00 0x1409bdbb0
dropped | empty: nothing is left to do after an aim or a view was read, and nothing to update | 0x140ff0df0 0x1409bbe80 0x1409bbff0
dropped | an aim or a view does not point back to its fighter | 0x140ff8b80 0x1409bdc30
dropped | only for a debugger: lists of shots that show how well somebody aims | 0x140ff51d0 0x140ff5a60 0x140ff6590 0x140ff7740 0x140ff7bb0 0x140ff91f0
ported | f4_ai::combat::aim::shoot::Shooting::find_muzzle untested: looks the node up by its name once after a save was read, and here it is looked up whenever it is needed | 0x140ff3700
dropped | memory of a short list, which `Vec` takes care of | 0x140845aa0 0x140845e00
dropped | lets a view listen to changes of the way. Whoever passes these on calls `View::change_way` | 0x1409bca70 0x1409bcbc0
```
