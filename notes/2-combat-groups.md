# 2-combat-groups: who fights together (AI35)

No new dependency. Everything is in `crates/f4-ai/src/combat/group.rs` and `group/`; in `combat.rs` only the line for it is new.

## The types

All are in `f4_ai::combat::group`.

| Type | What |
|---|---|
| `Squad` | A group: targets, members, clusters, a board, the search for lost targets, and how strong both sides are. It is the `Group` that `Fights` asks for |
| `Target` | What a group knows of somebody: where they were known, noticed, seen and heard last, and from where they attacked; whether they are known, lost, suspected or confirmed; their stealth points |
| `Hunt`, `Clue`, `DoorToSearch` | The search: its area, the places where a target could be with their points, and the doors |
| `Cluster`, `Clusters` | Members who are near each other, and the box around them. `Clusters` has those of all groups, by `ClusterKey` |
| `Balance`, `Side`, `Strength` | How strong both sides are, and each person against the other side |
| `Scene` | The trait through which a group asks about people, places and ways, and says what is to be done |
| `SavedSeen` | Writes and reads what a group has seen of an area |
| `Moment` | Scene, clusters, settings, chance and time together, for whatever happens to a group |
| `Engaged` | A group as a `controller::Battle`, for the music |

## How others use it

1. **Use the functions of `Fights<Squad>` in `group/together.rs`**, and not those that `Fights` has for every group: `fight` for `attack`, `enlist` for `join`, `turn_against` for `split`, `return_to` for `rejoin`. Only these ask who may attack whom, let members watch new targets, and let a group fall apart where the original does.
2. Each frame: `update_squads`, then `take_walks` for those far away, then `remove_empty`.
3. `Scene::watch` asks for a listener in `detection`. What it hears goes to `Squad::hear`, whose answer is the next `Priority`.
4. `be_attacked` and `be_bereaved` are for what happens to members. `tell` passes an event on to all of them.
5. After loading: `Squad::load` for each group, then the fighters with `return_to`, then `finish_load`.
6. Trees that search ask `Hunt::find_clue` and `find_door`, and answer with `finish_place`, `finish_door`, `fail_door`, `reserve_door` and `set_searcher`.
7. For `detection::survey::GroupKnowledge`: `has_seen` is `Target::is_observed`, `suspects_place` is `is_suspected_at`, and `suspects` is `is_suspected`.
8. For `PlaceJudge::cut_at_cluster` and `SideSettings::takes_second`: `Cluster::cut_way` and `Cluster::position_of`.

## What comes in from elsewhere

Through `Scene`, which has a line for each question. Not there yet, as far as I know:

| What | From whom |
|---|---|
| `watch_area`, `see`, `seen_part`, `forget_seen`, `copy_seen`, `SavedSeen`: what was seen of an area | `BSPathingLOSGridMap` in `bspathfinding`. No brief names it. 20 rows from `0x14251b2f0` on, and `0x14248e6b0`, `0x14248e920` |
| `doors`: doors around a place | `Pathing::FindTeleportDoorsForLocation` |
| `is_open_ground`, `is_threatened`, `is_engaging` | 36 |
| `may_go`, `can_reach`, and the areas behind them | 37, and `state::Reach` |
| `glance` | 38 |
| `say`, `say_if_seen`: the words | Dialogue; `controller::Line` says when |
| `nearness` | `f4_core::formulas::perception::…::nearness`, with the distance at which one can be noticed |

## Proof

`crates/f4-oracle/tests/combat_groups/`: 10 tests, all against the game's own code (C1). They need `exe`; the names of the original came from `pdb`. Together they take about 17 s in debug.

- **`fights::whole_fights_go_the_same_way`:** eight people with groups that the game makes itself, and up to 60 steps: fights begin, people join, are noticed, attacked, killed, leave or are gone, groups merge and fall apart, time passes. After each step both wanted the same done in the same order, have used as many random numbers, and the save of each group is the same to the last bit. Settings are those of the game or made-up ones. 1,000 cases each time; 36,000 more with other seeds passed with the final code.
- **`parts::*`:** what is asked of targets, who is where, clues and doors, clusters, the music, who walks far away, and who attacks whom.
- **`parts::groups_in_saves`:** ours reads what the game wrote, and the game what ours wrote, also as version 17 had it. Then both put the groups in order.
- **16 tests without the game** are in the modules and run in CI.

People answer from a made-up world that is the same for both. The box around a cluster is made by our function on both sides, as the game's own is an approximation; `combat_shapes` compares it.

### Planted errors

60 errors were put in by chance, one at a time, all over `group.rs` and `group/`: turned comparisons, `&&` for `||`, missing lines, other numbers. The tests with the game found 55 of them with one seed. The five others:

- **Limits that only matter if two numbers are exactly the same** (3): the distance at which a target is suspected, how much of the area counts as all of it, and a strength of exactly 0, where the ratio decides the same anyway.
- **A radius of less than 1 counts as none** (1): there is none between 0 and 64.
- **A clue stops to be a good one when it has 1 point left, not 0** (1): a real gap, which 15,000 more fights did not show either. `a_clue_is_good_until_it_has_no_points_left` in `hunt.rs` finds it now.

## What was not tested

- **Saves of the owner.** Groups stand between other parts that are not there yet.
- **The layout of version 17** was put together from what the C++ reads, and compared with what the game makes of it. Only members without clusters were compared, as the place of a cluster depends on its size. No old save was there.
- **That the listener finds both people** (`0x141024ea0`): it only passes on what is tested.
- **What `Scene` does.** The game's side had stand-ins at the same places.
- **Settings that make the game divide by 0**, such as no weight for where people look, or clues without points.

## Decisions

- **`Scene` is one trait**, as `Parts` is for a fighter: the order of questions and deeds is what the comparison is about.
- **Joining asks `Fights`, not the group**, as a new target can split a group in two, and each of these again.
- **A clue is open, investigated or replaced.** The original has two special times for that.
- **Clusters are in an arena of their own**, as ways hold on to them too. When a group needs fewer, or is gone, they are removed, and a key that is left finds nothing. The original keeps them as long as somebody holds on to them.
- **The time limit for strengths is a clock that is passed in.** Who wants the same result in each run gives it a counter.
- **Kept though odd:**
  - Who leaves a group with others during a search forgets how large the area was, until it is worked out again.
  - Beyond the distance for a low priority members look less often, and beyond the larger one for a *very* low priority they do not look even less often: the larger one is never asked for.
  - When two groups become one, whether a target is known or lost comes from the group that is gone, also if the other one knows better.
  - Only what is seen counts for whether a target is noticed (`Target::level`), not what is heard.

## Notes on shared types

`Group::new` gets neither time nor settings, so `Fights::create` cannot start the clock of a group. `begin_squad` does. `Group::add_member` and `add_target` cannot ask who may attack whom. Nothing was changed there.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A group begins to search, and none of its clues has any points | Divides by 0, and searches nowhere | Searches at one of the clues | Nobody, as far as known: it takes a place outside of all rooms and worlds, or other settings | None: there is nothing to compare |
| Nobody in a cluster counts for its direction, as `fCombatClusterHeadingLookAtTargetWeight` is 0 | The box around it is no box | It looks north | Who sets that to 0 | None: as above |
| A save names somebody in a cluster, or somebody who was killed, who is not in the game any more | Keeps an entry for nobody | Leaves them out | Nobody | `groups_in_saves` in `crates/f4-oracle/tests/combat_groups/parts.rs` keeps away from it |
| Two members are equally far from a friend who dies | The later one speaks | The earlier one does | Nobody | None |

## The ledger

All 162 open rows of this slice are closed: 155 of `CombatGroup.cpp`, and the seven that `2-combat-frame` had left for it. 2 `dropped`, 12 `generated`, 148 `ported`, of which one is `untested:`. They were marked with one `cargo xtask mark -` from a list with these lines (the number says how many rows; proofs are in the ledger):

```text
ported    f4_ai::combat::group::together::Fights::against  1
ported    f4_ai::combat::group::together::Fights::attackers_of  1
ported    f4_ai::combat::group::together::Fights::turn_against  1
ported    f4_ai::combat::group::together::Fights::part_from_player  1
ported    f4_ai::combat::group::Squad::tell  1
ported    f4_ai::combat::group::together::Fights::update_squads  1
ported    f4_ai::combat::group::together::Fights::take_walks  1
ported    f4_ai::combat::group::together::Fights::finish_load  2
ported    f4_ai::combat::group::save::save_combatant  1
ported    f4_ai::combat::group::target::Target::new  1
ported    f4_ai::combat::group::target::Target::merge  1
ported    f4_ai::combat::group::target::Target::set_suspected  1
ported    f4_ai::combat::group::save::save_target  1
ported    f4_ai::combat::group::save::load_target  1
ported    f4_ai::combat::group::together::Fights::copy_member  2
ported    f4_ai::combat::group::save::load_member  1
ported    f4_ai::combat::group::hunt::HuntSettings::score  1
ported    f4_ai::combat::group::save::Hunt::save  1
ported    f4_ai::combat::group::save::Hunt::load  1
ported    f4_ai::combat::group::hunt::HuntSettings::importance  1
ported    f4_ai::combat::group::hunt::Hunt::add_door  2
ported    f4_ai::combat::group::notice::Squad::hear  1
dropped   a group is found by its number, which no other group ever has, so nobody has to forget it  1
ported    f4_ai::combat::group::cluster::Cluster::update  3
ported    f4_ai::combat::group::cluster::Squad::copy_clusters  3
ported    f4_ai::combat::group::cluster::Cluster::cut_way  1
ported    f4_ai::combat::group::cluster::Cluster::position_of  1
ported    f4_ai::combat::group::cluster::Cluster::shape_id  2
ported    f4_ai::combat::group::save::Cluster::save  1
ported    f4_ai::combat::group::save::Cluster::load  1
ported    f4_ai::combat::controller::objects::Class::named  1
ported    f4_ai::combat::group::together::Fights::begin_squad  1
ported    f4_ai::combat::group::together::Fights::remove_empty  1
ported    f4_ai::combat::group::Squad::update  1
ported    f4_ai::combat::group::together::Fights::target  3
ported    f4_ai::combat::group::together::Fights::copy_target  1
ported    f4_ai::combat::group::Squad::remove_target  2
ported    f4_ai::combat::controller::fights::Group::is_target  1
ported    f4_ai::combat::group::together::Fights::can_merge  2
ported    f4_ai::combat::group::together::Fights::enlist  2
ported    f4_ai::combat::group::Squad::remove_member  1
ported    f4_ai::combat::controller::fights::Group::is_member  1
dropped   a loop over the members: whoever ends the fight goes over `Squad::members` and ends that of each  1
ported    f4_ai::combat::group::together::Fights::merge  2
ported    f4_ai::combat::group::Squad::is_empty  1
ported    f4_ai::combat::group::Squad::add_attacker  1
ported    f4_ai::combat::group::Squad::remove_attacker  1
ported    f4_ai::combat::group::together::Fights::split_off  1
ported    f4_ai::combat::group::notice::Squad::hear  1
ported    f4_ai::combat::group::target::Target::level  1
ported    f4_ai::combat::group::target::Target::report  1
ported    f4_ai::combat::group::target::Target::is_lost  1
ported    f4_ai::combat::group::target::Target::is_known  1
ported    f4_ai::combat::group::target::Target::is_suspected  1
ported    f4_ai::combat::group::target::Target::seconds_since_known  1
ported    f4_ai::combat::group::target::Sighting::place_within  4
ported    f4_world::time::TimeStamp::elapsed  1
ported    f4_ai::combat::group::target::Target::seconds_since_suspected  1
ported    f4_ai::combat::group::Squad::target  1
ported    f4_ai::combat::group::target::Sighting::is_any  2
ported    f4_ai::combat::group::target::Target::is_observed  1
ported    f4_ai::combat::group::target::Target::suspected_place  1
ported    f4_ai::combat::group::target::Target::is_suspected_at  1
ported    f4_ai::combat::group::Squad::seen_places  1
ported    f4_ai::combat::group::Squad::highest_level  1
ported    f4_ai::combat::group::notice::Squad::be_attacked  1
ported    f4_ai::combat::group::notice::Squad::be_bereaved  1
ported    f4_ai::combat::group::Squad::target_near  1
ported    f4_ai::combat::group::Squad::member_near  2
ported    f4_ai::combat::group::Squad::nearest_target  1
ported    f4_ai::combat::group::Squad::nearest_member  1
ported    f4_ai::combat::group::Squad::random_member  1
ported    f4_ai::combat::group::Squad::member_engaging  2
ported    f4_ai::combat::group::Squad::is_aimed_at  2
ported    f4_ai::combat::group::Squad::member  3
ported    f4_ai::combat::group::Squad::is_valid_target  1
ported    f4_ai::combat::group::Squad::guard  1
ported    f4_ai::combat::group::Squad::is_fleeing  1
ported    f4_ai::combat::group::Squad::target  3
ported    f4_ai::combat::group::hunt::Squad::update_hunt  2
ported    f4_ai::combat::group::hunt::Hunt::update_clues  3
ported    f4_ai::combat::group::hunt::Squad::begin_hunt  1
ported    f4_ai::combat::group::hunt::Hunt::update_area  1
ported    f4_ai::combat::group::hunt::Hunt::refresh_area  1
ported    f4_ai::combat::group::hunt::Hunt::add_doors  1
ported    f4_ai::combat::group::hunt::Squad::end_hunt  1
ported    f4_ai::combat::group::hunt::Squad::set_searcher  1
ported    f4_ai::combat::group::hunt::Hunt::find_clue  1
ported    f4_ai::combat::group::hunt::Squad::finish_place  1
ported    f4_ai::combat::group::hunt::Hunt::add_clue  1
ported    f4_ai::combat::group::hunt::Hunt::find_door  1
ported    f4_ai::combat::group::hunt::Hunt::door_mut  1
ported    f4_ai::combat::group::hunt::Hunt::finish_door  1
ported    f4_ai::combat::group::hunt::Hunt::fail_door  1
ported    f4_ai::combat::group::hunt::Hunt::reserve_door  1
ported    f4_ai::combat::group::cluster::Squad::update_clusters  3
ported    f4_ai::combat::group::Squad::is_aggressor  1
ported    f4_ai::combat::group::strength::Squad::update_strength  1
ported    f4_ai::combat::group::Squad::watch_targets  2
ported    f4_ai::combat::group::save::Squad::save  1
ported    f4_ai::combat::group::save::Squad::load  1
ported    f4_ai::combat::group::notice::Squad::ask_everybody  1
ported    f4_ai::combat::group::Squad::watch_target  1
ported    f4_ai::combat::group::Squad::remove_member_at  1
ported    f4_ai::combat::group::Squad::should_forget  1
ported    f4_ai::combat::group::Squad::update_counts  1
ported    f4_ai::combat::group::Squad::update_attackers  1
ported    f4_ai::combat::group::Squad::forget_targets  1
ported    f4_ai::combat::group::Squad::notice_from_afar  1
ported    f4_ai::combat::group::stealth::Squad::update_stealth  1
ported    f4_ai::combat::group::notice::NoticeSettings::apparent_place  1
ported    f4_ai::combat::group::Squad::members_near  2
ported    f4_ai::combat::group::strength::Combatants::new  1
ported    f4_ai::combat::group::hunt::sort_by_weight  1
ported    f4_ai::combat::group::hunt::Hunt::has_good_clue  1
ported    f4_ai::combat::group::strength::Combatants::strength_against  1
ported    f4_ai::combat::board::Board::has  1
ported    f4_ai::combat::board::keys  1
generated f4_ai::combat::group::cluster::Cluster  1
generated f4_ai::combat::group::target::Target  4
generated f4_ai::combat::group::Member  2
generated f4_ai::combat::group::hunt::Clue  2
generated f4_ai::combat::board::Value  2
generated f4_ai::combat::shapes::clusters::clusters  1
```

## What should follow

- 37 (`combat-targets`) and 45 (`combat-actor`), which were waiting for this one.
- A small slice for `BSPathingLOSGridMap`: what a group has seen. It needs navmeshes, and implements `SavedSeen` and the six functions of `Scene`.
