# 2-combat-targets: whom to fight, from where, and where to stay (AI37)

No new dependency. Everything is in `crates/f4-ai/src/combat/area.rs`, `area/`, `target.rs` and `target/`; in `combat.rs` only the two lines for them are new. `claude/2-combat-groups` is merged in.

## The types

In `f4_ai::combat::target`:

| Type | What |
|---|---|
| `Selector`, `Selectors` | Says whom a fighter should fight: the best target, the best but one counts for much more, always the same one, or anyone. `Selectors` has those of everybody, by `SelectorKey` |
| `Choosing` | All that a selector looks at. `is_valid` and `score` are there |
| `ScoreSettings` and its parts, `OwnFacts`, `Noticed` | What makes the score of a target |
| `Ring`, `Rings`, `Angle`, `Stand` | Who stands where around a target: the circle is divided into arcs that are free or taken |
| `Approach`, `Goal`, `Plan`, `Journey` | The search for a place beside a target |
| `Waiting` | Who waits for such a search, in saves |
| `Quarry` | What a package wants somebody to attack, and whether they can |
| `Opponents`, `Ground` | The traits through which both ask about people and about the ground |

In `f4_ai::combat::area`:

| Type | What |
|---|---|
| `Area`, `Bounds`, `Areas` | An area that somebody stays in, its shape, and those of everybody by `AreaKey` |
| `Kind`: `Fixed`, `Around(Follow)`, `Standard`, `Hold` | How it changes: not at all, with a reference, as large as a fighter and their target need, or as positions that are given up one by one |
| `HeldArea` | One of up to three positions to hold, made from the place that a package names |
| `AreaNews` | What came of an update, and which `Event` that is |
| `Places`, `PlaceKeeper`, `Crowd`, `Way` | The map of places that are taken, and what a fighter keeps for it |
| `Grounds` | The trait with what matters for areas |

## How others use it

1. **When a fight begins:** `Areas::add` with `Area::standard`, `Selectors::add` with `Selector::best`, and `PlaceKeeper::begin`. All three let the right listeners hear of events. At its end: `Selectors::remove`, `PlaceKeeper::end`, `Areas::remove`.
2. **`Parts` of a fighter:** `update_selector` is `Selector::update` and then `rank`. Whom it chooses is `Selector::select`. The rank of an area is `Area::current_rank`. `hear` passes events on: to `hear_death`, `hear_merge` and `hear_given_up` for `Listener::Area`, `hear_unreachable` for `Listener::Selector`, and `Places::follow_way` and `take` for `Listener::Places`.
3. **Each frame:** `Area::update` for every area. What it gives back has to be told: `AreaNews::Moved` to the fighter, if that area counts, and `GivenUp` to the others of the group. What was held until the fight began also belongs into `keys::LOST_AREAS`. Then `Areas::choose`.
4. **`Choosing::squad` needs the balance of this frame** (`Squad::balance`). The original works it out while it asks for the score.
5. **After loading:** `Areas::finish_load`, `Selectors::finish_load` and `PlaceKeeper::listen` for each fighter. The original does so in `FinishLoadGame`, in this order.
6. **Packages:** `Areas::hold` and `stop_holding`. After a command of the player also `renew`, and then an update at once.
7. **The search for ways:** `Approach::plan` at its beginning, `arrive` for each triangle, `end` for where the way ends. `Bounds::search_limit` goes into the `shapes::Group` of the search.
8. **Who cannot come to a target:** if `Areas::allows` says no for where the target is, tell `Fighter::cannot_reach`, as `CheckTargetReachable` does.
9. **Questions of others:** `Scene::may_go` is `Areas::allows`.

## What comes in from elsewhere

| What | From whom |
|---|---|
| `Opponents::attack_range`, `extents`, `uses_melee`, `may_enter_zone_of`, `can_follow_to`, `Ground::height_gap`, `walk` and `can_go_straight` | 36, which ports `CombatUtilities` |
| The ranges in `OwnFacts`, `HoldFacts` and `LineOfFire` | 39, the inventory. `LineOfFire::range` is its largest range without the size of the fighter |
| `Ground::is_connected`, `footing`, `settle`, and whoever runs the search | 41, 43 |
| `Opponents::noticed`, `has_clear_view` | `detection` |
| `Quarry::Thing`: the square of the distance to the box around a thing | 36 (`CalculateBoundDistanceSquared`) |
| `Crowd::line_of_fire` of the player | What is under the crosshair |

## Proof

`crates/f4-oracle/tests/combat_targets/`: 20 tests, all against the game's own code (C1). They need `exe`; the names of the original came from `pdb`. Together they take about 7 s in debug.

- **`selectors`:** whole scores, whom each of the four kinds chooses, how many random numbers that took, and saves both ways. People, targets and settings are made up, and the group is one that the game loads itself.
- **`areas`:** what is in an area, where ways are cut, what limits a search, positions that packages name, and up to eight updates of each kind with deaths, merged groups and time in between. After each one the save is the same to the last bit, and both told the same in the same order.
- **`fighters`:** the functions of the controller: positions to hold come and go, which area counts, what is asked about them, which targets packages can name, and who listens to what, also after loading.
- **`places`:** `CheckPosition` in all four forms, `CalculateUnreservedArc`, the map in saves, and what it makes of ways.
- **`rings`:** up to 50 times somebody takes or leaves a place around a target, with `GetReservedAngle`, `GetUnreservedAngle`, `CanReserveTarget` and the directions that are left after each.
- **`search`:** the whole search on made-up ground, with what it avoids, which goal it takes, and saves both ways.
- **Tests without the game** are in the modules and run in CI.

With 40,000 cases each, 19 of them passed. The one of the circles failed once in them; after that was repaired it passed 240,000. All passed 20,000 cases in release too.

### Planted errors

140 errors were put in by chance, one at a time, all over `area*` and `target*`: turned comparisons, `&&` for `||`, other numbers and signs, left for right. The tests with the game found 116 of them with their usual number of cases. The 24 others:

- **No difference is possible** (9): `None` written in another way, arms that are never reached, and limits where both sides give the same number.
- **Limits that only matter if two numbers are exactly the same** (11), such as seconds or distances. They were read again in the C++ or the machine code, and are the same there.
- **`Angle::points_to`** (4): a real gap. It had no test, though its row in the ledger would have named one. `places_look_in_one_direction` finds these now.

12 more were chosen for what was written last: who listens to what, `renew`, `Quarry`, `Waiting`, and which of several equally far goals comes first. The tests with the game found 10, and the compiler one. The last one, another middle when a list is halved, is left to `of_equal_distances_halving_finds_one` in `search.rs`, and to very many cases.

Before that, the comparison itself found errors of the port, among them: `stop_holding` did not say that no area counts any more, areas and selectors did not listen to events at all, and a division instead of a multiplication lost a direction about once in 20,000 cases.

## What was not tested

- **Saves of the owner.** Areas and selectors stand between other parts that are not there yet.
- **What the traits do.** The game's side had stand-ins at the same places.
- **Choosing without the game.** The modules have no test for scores in CI, as they need a whole world.
- **The axes of a box** that somebody holds are the same to a millionth: the game multiplies sines and cosines in another order than `glam`.
- **Negative numbers for `iCombatTargetLocationCount`.** They count as 0 here. The original would ask for a huge list.
- **Areas without a target.** The original reads through a null pointer there. Here they stay as they are, or only time decides.

## Decisions

- **Circles and places are two things.** `Rings` is about who attacks whom from which side, and only for those who fight hand to hand. `Places` is about everybody.
- **A `Stand` has a key**, as the original counts who holds on to one. Somebody has to `release` it.
- **The map of places is in an order** (`BTreeMap`) that is the same in each run. The original's depends on handles. It only decides the order in saves.
- **A selector does not know its fighter**, and gets everything through `Choosing`.
- **Kept though odd:**
  - After `find_goals` the search still goes on, even if a goal was taken at once. It is then taken again at the end of the way.
  - Of several goals that are exactly as far away, the one is tried first that halving the list finds.
  - Someone who shoots straight up or down blocks the way to the right around a target, from any distance. The original divides by 0 there.
  - A random selector draws a number even if there is a single target.
  - Who is in the middle of a fight does not care that too many others fight the same target.

## Notes on shared types

- **`keys::LOST_AREAS` is a list of `ReferenceKey`**, and cannot say that an area without a reference was lost. See the first row below.
- **`Timer` has no time below zero.** Where the original makes an update due with -1 seconds, this uses `Timer::STOPPED`. In a save of that very moment four bytes are other ones.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A group gave up a position that somebody held until the fight began, and that is not around a reference | Takes every such position of the group for lost, wherever it is | Only takes those for lost that have a reference | Somebody with such a package, whose friend gave up another place | `fighters_hold_positions_for_packages` in `crates/f4-oracle/tests/combat_targets/fighters.rs` ends there |
| A friend shoots straight up or down (found, not fixed) | Nobody goes around their target to the right | The same | Hardly anybody | `nobody_goes_where_somebody_is` in `crates/f4-oracle/tests/combat_targets/places.rs` |

## The ledger

Of the 220 open rows of this slice, 194 are closed: 154 `ported`, 34 `generated`, 6 `dropped`. None is `untested:`. They were marked with `cargo xtask mark -` from a list with these lines (the number says how many rows; proofs are in the ledger):

```text
ported    f4_ai::combat::target::Quarry::is_valid  1
ported    f4_ai::combat::area::Areas::finish_load  2
ported    f4_ai::combat::area::Areas::allows  3
ported    f4_ai::combat::area::Areas::renew  1
ported    f4_ai::combat::area::Areas::hold  1
ported    f4_ai::combat::area::Areas::stop_holding  5
ported    f4_ai::combat::area::Areas::allows_position  1
ported    f4_ai::combat::area::Areas::allows_way  1
ported    f4_ai::combat::area::Areas::can_reach_target  1
ported    f4_ai::combat::area::Areas::add  1
ported    f4_ai::combat::area::places::PlaceKeeper::begin  1
ported    f4_ai::combat::area::places::PlaceKeeper::end  1
ported    f4_ai::combat::area::places::Places::follow_way  1
ported    f4_ai::combat::area::save::PlaceKeeper::save  1
ported    f4_ai::combat::area::save::PlaceKeeper::load  1
ported    f4_ai::combat::area::save::PlaceKeeper::class  1
ported    f4_ai::combat::area::places::Places::take  2
ported    f4_ai::combat::area::places::Places::is_free  1
ported    f4_ai::combat::area::places::Places::is_empty  1
ported    f4_ai::combat::area::places::Places::is_good_to_shoot  1
ported    f4_ai::combat::area::places::Places::is_out_of_fire  1
ported    f4_ai::combat::area::places::Places::of  1
ported    f4_ai::combat::area::places::Places::leave  1
ported    f4_ai::combat::area::places::Places::leave_all  1
ported    f4_ai::combat::area::places::Places::free_arc  1
ported    f4_ai::combat::area::places::PlacesSettings::fire  1
ported    f4_ai::combat::area::save::Places::save  2
ported    f4_ai::combat::area::save::Places::load  1
ported    f4_ai::combat::area::save::Area::save  5
ported    f4_ai::combat::area::save::Area::load  5
ported    f4_ai::combat::area::Bounds::contains_position  1
ported    f4_ai::combat::area::Bounds::contains  2
ported    f4_ai::combat::area::Bounds::cut_way  1
ported    f4_ai::combat::area::Bounds::place  1
ported    f4_ai::combat::area::Bounds::search_limit  3
ported    f4_ai::combat::area::Bounds::distance  1
ported    f4_ai::combat::area::save::Area::class  5
ported    f4_ai::combat::area::standard::Standard::update  2
ported    f4_ai::combat::area::Follow::update  2
ported    f4_ai::combat::area::Area::standard  1
ported    f4_ai::combat::area::hold::HeldArea::new  1
ported    f4_ai::combat::area::hold::Area::hold  1
ported    f4_ai::combat::area::hold::Area::update_hold  1
ported    f4_ai::combat::area::hold::Area::can_be_held  1
ported    f4_ai::combat::area::hold::Area::change_held  1
ported    f4_ai::combat::area::hold::Area::give_up  1
ported    f4_ai::combat::area::hold::Area::seconds_to_wait  1
ported    f4_ai::combat::area::hold::Area::hear_death  1
ported    f4_ai::combat::area::hold::Area::hear_merge  1
ported    f4_ai::combat::area::hold::Area::hear_given_up  1
ported    f4_ai::combat::board::keys  1
ported    f4_ai::combat::target::ring::Angle::new  1
ported    f4_ai::combat::target::save::Stand::save  2
ported    f4_ai::combat::target::save::Rings::load_stand  2
ported    f4_ai::combat::target::ring::Angle::points_to  1
ported    f4_ai::combat::target::save::Stand::class  1
ported    f4_ai::combat::target::search::Approach::new  1
ported    f4_ai::combat::target::search::Approach::arrive  2
ported    f4_ai::combat::target::search::Approach::find_goals  1
ported    f4_ai::combat::target::search::Approach::take_goal  1
ported    f4_ai::combat::target::ring::RingsSettings::size  1
ported    f4_ai::combat::target::ring::RingsSettings::width  2
ported    f4_ai::combat::target::save::Approach::save  1
ported    f4_ai::combat::target::save::Approach::load  1
ported    f4_ai::combat::target::save::Approach::class  1
ported    f4_ai::combat::target::save::Waiting::save  1
ported    f4_ai::combat::target::save::Waiting::load  1
ported    f4_ai::combat::target::save::Waiting::class  1
ported    f4_ai::combat::target::search::Approach::take_stand  1
ported    f4_ai::combat::target::ring::Ring::directions  2
ported    f4_ai::combat::target::ring::Rings::can_take  2
ported    f4_ai::combat::target::ring::Rings::take  2
ported    f4_ai::combat::target::ring::Rings::release  2
ported    f4_ai::combat::target::ring::Rings::restore  2
ported    f4_ai::combat::target::ring::Rings::angle_of  2
ported    f4_ai::combat::target::ring::Rings::gap_around  2
ported    f4_ai::combat::target::ring::Rings::stand_of  2
ported    f4_ai::combat::target::ring::Ring::take  1
ported    f4_ai::combat::target::ring::Ring::free  2
ported    f4_ai::combat::target::ring::Rings::take_here  1
ported    f4_ai::combat::target::search::Approach::plan  2
ported    f4_ai::combat::target::ring::Rings::others  2
ported    f4_ai::combat::target::search::Approach::end  1
ported    f4_ai::combat::target::Choosing::is_valid  1
ported    f4_ai::combat::target::save::Selector::save  4
ported    f4_ai::combat::target::save::Selector::load  4
ported    f4_ai::combat::target::save::Selector::class  4
ported    f4_ai::combat::target::Selector::best  1
ported    f4_ai::combat::target::Selector::preferring  1
ported    f4_ai::combat::target::Selector::fixed  1
ported    f4_ai::combat::target::Selector::random  1
ported    f4_ai::combat::target::Selector::select  3
ported    f4_ai::combat::target::Selector::update  1
ported    f4_ai::combat::target::Selector::hear_unreachable  1
ported    f4_ai::combat::target::Selectors::remove  1
ported    f4_ai::combat::target::Selectors::finish_load  1
ported    f4_ai::combat::target::Choosing::best_target  2
ported    f4_ai::combat::target::score::Choosing::score  1
ported    f4_ai::combat::target::score::Choosing::is_going_to_last_trace  1
ported    f4_ai::combat::target::Choosing::any_target  1
ported    f4_ai::combat::target::score::Choosing::candidate  1
dropped   does nothing  4
dropped   forgets a pointer to the fighter, which selectors here do not have  1
dropped   names the class of all selectors, of which the game never makes an object  1
generated f4_ai::combat::area::places::Places  6
generated f4_ai::combat::area::hold::HeldArea  3
generated f4_ai::combat::area::hold::Hold  1
generated f4_ai::combat::area::save::Areas::create  3
generated f4_ai::combat::target::save::Selectors::create  3
generated f4_ai::combat::board::Value  3
generated f4_ai::combat::target::ring::Rings  2
generated f4_ai::combat::target::ring::Ring  2
generated f4_ai::combat::target::ring::Stand  1
generated f4_ai::combat::target::search::Approach  3
generated f4_ai::combat::target::search::Waiting  2
generated f4_ai::combat::target::Selector  5
```

26 rows stay `todo`, as nothing took them over:

- **25 parts of templates for ways**, which the original's compiler put into the file of this slice, as they have the search for a place as their goal. Who ports `CombatPathT`, `CombatPathingRequestGeneric` and `CombatNavmeshSearchT` closes them: `0x141096310`, `0x141096330`, `0x141098250`, `0x141099a60`, `0x141099b20`, `0x141099c60`, `0x141099e00`, `0x141099ed0`, `0x141099fb0`, `0x14109aa90`, `0x14109d470`, `0x14109d600`, `0x14109d810`, `0x14109e270`, `0x14109e730`, `0x14109ea90`, `0x14109ecb0`, `0x1410a0270`, `0x1410a04b0`, `0x1410a0b90`, `0x1410a1350`, `0x1410a1740`, `0x1410a1780`, `0x1410a2550`, `0x142abaae0`.
- **`0x1408c3f30`**, the largest range of an inventory without the size of the fighter. It belongs to 39.

## Slices that should follow

- **41 and 43, paths:** the 25 rows that are left, and `Ground` for real.
- **Packages in a fight:** who calls `Areas::hold` and `stop_holding`, and adds selectors.
- **Whoever puts the parts of a fighter together:** an owner for `Areas`, `Selectors`, `Places` and `Rings` that is the `Things` of saves.
