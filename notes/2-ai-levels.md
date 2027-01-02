# 2-ai-levels: how closely somebody is looked at (AI13)

Slice 13 of `notes/2-ai-map.md`. Begun at `claude/2-train12`, which has `2-ai-life` and `2-cells`. No new dependency, and no shared type is changed.

## What is there

Nobody calls it yet: the running game has no actors that think.

| Type | What |
|---|---|
| `f4_ai::levels::Levels` | Who gets how much `Attention` (the type of `f4_save`), when they thought last, and who is next |
| `Whereabouts`, `SkyRange` | Where somebody is, and the attention that follows from it |
| `Mind` | What is kept of each who thinks: attention, hour and day of the last thought, hours made up for, whether somebody leads them |
| `Levels::take_turns`, `rest`, `take_close_turns`, `arrive` | Who thinks in this frame, while the player sleeps or waits, close to the player, and after a journey |
| `Levels::change_waiting`, `change`, `set_attention`, `change_cell` | Changes of attention |
| `Parts` | What is kept only while somebody is close enough |
| `People`, `Person`, `Mover`, `Deed` | What others have to say and do. 88 deeds |
| `FrameTimes`, `Now`, `LookAway` | How long a frame may take for this, the time, and who close by can do without a turn |
| `f4_ai::lists::Lists` | The four lists, and who waits for a change |
| `Nearby`, `within`, `closest` | Who is around the player (64 at most), or a place |
| `EffectLists`, `Effects` | Effects that end by themselves: loose, attached to somebody, in a menu |

**Which attention**

| Where | Attention |
|---|---|
| Cell attached, and a model is there or being read | High |
| Cell loaded, the same | Middle high |
| No model, but the cell is loaded, or it keeps its people (extra data 9) | Middle low |
| In the sky, more than 10 cells from the middle of the grid | Middle low |
| Everywhere else, and who was placed dead | Low |

**How often they think**

| Attention | In each frame | Pause, in hours of the calendar |
|---|---|---|
| High | All, unless they only walk or wander about and are not drawn. Then they just look for a new package | None |
| Middle high | As far as there is time, from where the last frame stopped | 0.05 / time scale |
| Middle low | The same; one of them always | 0.15 / time scale |
| Low | The same | 0.3 / time scale |

There are 2 ms in a frame from 30 frames in a second on, and 0.5 ms below 20. Who waits for a change does not think.

**How much of them** (read in the C++; `AIProcess::UpdateHigh` and the three others are slices 24 to 32)

| | Middle high | Middle low | Low |
|---|---|---|---|
| Choose a package, and do it | Yes, by functions of their own for those who are not seen | By those for the low ones | The same. While the player rests, packages that were missed are made up for |
| Timers, events of the graph | Yes | No | No |
| `Recycled` ones come back | Yes | No | Yes |
| Unconscious ones | Only note the time | Nothing | Only note the time |

**What is given up** is in `Parts`: one number below middle low, everything of furniture, interruptions, weapons and remembered values below middle high, and everything of speech, looks, detection and fading below high. What else changes is in `levels/change.rs`, one function for each direction.

**What surprised**

- Who was placed dead is in the list of the closest ones once their cell is there, but keeps the lowest attention.
- A dead person in an area that never resets stays in the waiting list for good, and is asked about in each frame.
- Somebody who follows the player, or is in a quest that shows where they are, gets their turn at once after they went away: their last thought is set to an hour before now.
- `IsActorFollowingEscortingPlayer` (0x140ea2040) is asked as a question, but ends alarms and chooses packages. `Mover::keeps_up_with_player` is only the answer: whoever gives it has to do that first.

## Proof

`crates/f4-oracle/tests/levels/`, 6 tests, all with the game's own functions (C1). Profile `exe`; `pdb` was for reading. `plugins` and `saves` were not needed.

| Test | Compared |
|---|---|
| `crowd::the_same_crowd_walks_through_cells` | 300 crowds of 24 go through 200 frames each. In each frame some get into another cell or change wholly, ask for a change, and then all steps run in both: who waits, turns with more or less time, turns of those close. Now and then the player sleeps, travels, a cell goes away, or people vanish. After each step: every call in the same order with the same arguments, all five lists in order, hour, day and made up hours of each, flags, and which parts are there. All 80 deeds that are calls in the original have to occur at least 10 times. With `F4_ALL_CROWDS` there are 3,000 crowds: 600,000 frames in 94 s in debug, 13 s in release |
| `effects::the_same_effects_end` | 400 times 60 steps with 16 effects: lists, calls and cells |
| `small::*` | 20,000 times the time for a frame and the packed date; 20,000 times how long ago a thought was; 40,000 places in the sky; 3,000 crowds of up to 90 around the player and around places, also with a filter |

12 tests in `f4-ai` have numbers worked out by hand, and run in CI.

60 errors were planted, one at a time, in all files: conditions left out or turned around, other limits, a wrong order of the lists, wrong numbers. 59 were found by the tests with the game. The one that was missed let somebody who has never thought wait for their turn. That only matters if the calendar goes slower than 0.3 times as fast as play. The crowds have such a calendar too now, and it is found.

One real error was found only by the 3,000 crowds: that somebody was in a wrong list was forgotten when they stopped thinking. So 300 crowds are the default now and not 60.

**What the comparison cannot show**

- What the functions do that stand-ins replace, above all thinking itself (`Actor::Process`).
- `Deed`s that are only a bit or a number in the original: that they happen is compared, but not when. These are `MarkDead`, `MarkDown`, `UpdateAnimations`, `LeaveRandomScene`, `UpdateQuestTargets`, `NoteSeen`, `Make` and `Forget`.
- The order of the lists of one frame: in the original, one thread has the middle high and low ones, and another one the middle low and low ones.
- The running game, as nothing calls it.

## What others have to give

| What | From |
|---|---|
| `People`: all fields of `Person`, `Mover` and `LookAway` say what they are | Whoever owns actors. Life, posture, fading and packages are in `f4_ai` already |
| `Whereabouts::cell` and the calls of `change_cell` | `f4_world::cells`: a loaded and an attached cell |
| `Deed`s that `life` has: `FinishDying` is `ActorLife::end_dying`, `GetUp`, `GetUpHealthy`, `Resurrect`, `Appear`, `MarkDown`, `JoinLiving` and `LeaveLiving` | Whoever joins them |
| `Deed::Forget` has to take `Life::near` and `Life::close` away, and the entries of all other maps for those who are close | The same |
| After `Deed::Delete`: `Levels::end` | The same |
| A clock for `take_turns`: whether `FrameTimes::milliseconds` are over | `f4_game` |

What the original does in a frame, as read: unless a menu is open or time stands still, `UpdateProcessLists` gives the far ones their turns. Then `RunActorUpdates` runs with 0 seconds, so that the close ones only look at their targets anew. Each of these has a job of their own after that: movement, animation, `RunActorUpdate` with 0 seconds (`Levels::take_close_turn`), magic. `RunActorUpdates` with seconds gives them their turns at once, and is for sleeping and travelling.

## Decisions

- **`Levels` owns attention.** `Life` and the chooser of packages get it as a parameter, as they do already. `packages::choose::Closeness` has the same four values and could become `Attention`.
- **Deeds and questions go through one trait.** `Mover` is asked for again behind deeds that change it, as the original does: after `EndInterruption` there may be another package.
- **One order, no threads.** So who thinks when does not depend on the machine, but for how far it gets in the time.
- **The time comes in as a question** (`is_time_over`), so that tests have no clock.
- **Effects are keys**, and what they are is behind a trait, as nobody has made them yet.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Who thinks in a frame among those far away | Two threads share the lists, so the order is another one each time | One after the other: middle high, middle low, low | Nobody | `the_same_crowd_walks_through_cells` compares each list |
| When a cell goes away and somebody cannot change | Begins with the whole cell again | Goes on with the next one | Nobody | None |
| Found, not fixed: with a faster calendar, pauses get shorter twice | The pause is divided by the time scale and measured in hours of the calendar | The same | Nobody: it only costs time | `nobody_thinks_twice_in_a_moment` |
| Found, not fixed: the time for a frame jumps | From 1.5 ms at just under 30 frames in a second to 2 ms | The same | Nobody | `a_slow_frame_leaves_less_time` |
| Found, not fixed: the 65th around the player is never taken, even if they are the nearest | By the order of the list | The same | Who walks through a crowd of more than 64: somebody next to the player is not seen by what uses this | `the_nearest_come_first` |

## The ledger

75 rows: 62 `ported` (two of them untested, which the ledger says), 7 `dropped`, 4 `crate`, 2 `generated`. Of the 163 open rows of slice 13, 75 are closed and 88 stay open.

Rows that belong to slice 11 or 2, and so were not marked, although they are here and compared. Whoever owns them can run:

```text
ported	f4_ai::levels::change::Levels::raise crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9a170
ported	f4_ai::levels::change::Levels::move_to_middle_high crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9b9b0
ported	f4_ai::levels::change::Levels::lower_to_middle_low crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9b2c0
ported	f4_ai::levels::change::Levels::lower_to_low crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9a9f0
ported	f4_ai::levels::change::Levels::keep_parts crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140e34d00 0x140e34e60 0x140e34fd0 0x140e35130
ported	f4_ai::lists::effects::EffectLists::update crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f0dc80
```

What stays `todo`, and where it belongs (`0x140`...):

| Rows | What |
|---|---|
| `d7a6c0` `e28240` `e2d800` `e2e200` `e4bab0` `e4ddd0` `e7d130` `e7dbd0` `e77520` `e605f0` `e7a670` | What thinking is: `Actor::Process`, the updates of the four levels, and what ends with a package (packages and procedures, 24 to 32) |
| `f041e0` | `UpdateProcessLists`. Here are the time, the followers and the turns. Missing: remarks about what the player does, doors of physics, the list of crimes |
| `f0bd00` | `RunActorUpdate`. Here is all but how finely a face moves: within 750 units of the camera and in sight, or in a dialogue with the player (faces, 7) |
| `f0c260` `f0c4b0` `f12530` `f12550` `f1b0e0` `f1b160` `f16820` `f16910` | Jobs: for each one close, movement, animation, picking, `RunActorUpdate`, magic, in this order (`f4_game`) |
| `f0c580` `f12ee0` `f16450` | Ragdolls and cloth before physics (hurt, 22) |
| `d6f440` `d75b80` `ea0240` `dadae0` `db67f0` `d88870` `da21b0` `e34b00` `f07230` `f08750` | A new actor, one who goes into a cell, and one who is destroyed: nearly all of it is for others |
| `d74840` `d7ca90` `d7cb40` `f05220` `d7dac0` `d7c730` `d964b0` | Models and physics of those who get into the sky or out of it, and after the player has slept; fading |
| `f0db00` `f15030` `f0de40` `f0df50` `f0e060` `f0e180` `f0e5d0` `f16360` `f0fc20` `f0fdb0` | Effects: search `EffectLists::of_kind` for those of somebody, to end, suspend, draw or save them. They need the effects themselves |
| `dda160` `dda3f0` `e0c680` `ecdaa0` `f07000` `f0ec80` `f0f4c0` `f10c20` `f1abb0` `f135f0` `f51a80` `fbcf20` `156890` `f069f0` `f08030` `f08160` `f118b0` | Something for everybody in a list: `Lists::members`, and what it does is for the slice that wants it |
| `e32a90` `e672e0` `e6c320` `e87890` `e89940` `e65b20` `e65c40` `e65d80` | Loops over equipped items, and arrays of animations and knowledge (equipment, 19; animation, 16; detection, 14) |
| `ebd2f0` `eeda20` `f070d0` `f070f0` `f093c0` `f093d0` `d73c00` `d9c290` `dea8d0` `f0eb90` `f11100` `f123b0` | The player's timers, `ToggleAI`, a clock that begins anew after 100,000 seconds, head tracking, health bars, mounts |

The six rows of `HighActorCuller` (`e92b90` `e92c00` `e92d30` `e92f70` `e93100` `e93520`) are named in the map without an address. They decide whom walls hide, and belong to `f4_scene`.

All were marked with `cargo xtask mark -` and these lines:

```text
ported	f4_ai::levels::whereabouts::Whereabouts::attention crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d8c710
ported	f4_ai::levels::whereabouts::SkyRange::is_outside crates/f4-oracle/tests/levels/small.rs::the_sky_ends_at_the_same_place	0x140d74700
ported	f4_ai::levels::change::Levels::change crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d8c020
ported	f4_ai::levels::change::Levels::set_attention crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d8c470
ported	f4_ai::levels::change::Levels::change_waiting crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f03c70 0x140f13180
ported	f4_ai::levels::change::Levels::change_cell crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f19130
ported	f4_ai::levels::change::Levels::change_cell untested: the loop over the references of a cell was only read. It begins again when somebody cannot change, and here everybody has one turn	0x140f03a20
ported	f4_ai::levels::change::Levels::stop_thinking crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d96440
ported	f4_ai::levels::turns::LookAway::skips_turn crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d740d0
ported	f4_ai::levels::turns::Levels::can_think crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140e6e3d0
ported	f4_ai::levels::turns::Levels::middle_high_round crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f04dc0
ported	f4_ai::levels::turns::Levels::middle_low_round crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f04b50
ported	f4_ai::levels::turns::Levels::low_round crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f11650
ported	f4_ai::levels::turns::Levels::find_place_in_low crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f18400 0x140f1bed0
ported	f4_ai::levels::turns::Levels::rest crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f049a0
ported	f4_ai::levels::turns::Levels::take_close_turns crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f0c0d0 0x140f07150
ported	f4_ai::levels::turns::Levels::arrive crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f0edf0
ported	f4_ai::levels::Levels::ask_for_change crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f097d0
ported	f4_ai::levels::Levels::stop_waiting crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f09940
ported	f4_ai::levels::Levels::attention crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d73dd0 0x140db8920
ported	f4_ai::levels::Mind::new crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140e28120
ported	f4_ai::levels::Mind::note_thought crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140e29120 0x140d73d30
ported	f4_ai::levels::Mind::hurry crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140e291d0
ported	f4_ai::levels::Mind::seconds_since_thought crates/f4-oracle/tests/levels/small.rs::the_last_thought_was_as_long_ago	0x140e290b0
ported	f4_ai::levels::Mind::last_date crates/f4-oracle/tests/levels/small.rs::the_last_thought_was_as_long_ago	0x140e29200 0x140e29210 0x140e29220
ported	f4_ai::levels::Now::new crates/f4-oracle/tests/levels/small.rs::there_is_as_much_time_in_a_frame	0x140deb6b0 0x140e2cd40
ported	f4_ai::levels::Now::new untested: it writes the same four numbers as the part of ProcessLists::UpdateProcessLists that crates/f4-oracle/tests/levels/small.rs::there_is_as_much_time_in_a_frame compares	0x140f05520
ported	f4_ai::lists::Lists::add crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f03790 0x140f03850
ported	f4_ai::lists::Lists::remove crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f03950
ported	f4_ai::lists::Lists::forget_missing crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140f04650
ported	f4_ai::lists::nearby::Nearby::new crates/f4-oracle/tests/levels/small.rs::the_same_people_are_near	0x140f06120 0x140f12080
ported	f4_ai::lists::nearby::within crates/f4-oracle/tests/levels/small.rs::the_same_people_are_near	0x140f10a50 0x140f17050
ported	f4_ai::lists::nearby::closest crates/f4-oracle/tests/levels/small.rs::the_same_people_are_near	0x140f10a20 0x140f175b0
ported	f4_ai::lists::effects::EffectLists::add crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f11390 0x140f16230
ported	f4_ai::lists::effects::EffectLists::remove crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f114a0
ported	f4_ai::lists::effects::EffectLists::update crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f0db90 0x140f0dd80 0x140f155f0 0x140f196a0
ported	f4_ai::lists::effects::EffectLists::uncover_for crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f161a0 0x140dd9750
ported	f4_ai::lists::effects::EffectLists::leave_cell crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f0d960 0x140f158e0
ported	f4_ai::lists::effects::EffectLists::clear crates/f4-oracle/tests/levels/effects.rs::the_same_effects_end	0x140f0e380
dropped	f4_ai::levels::Levels::take_turns goes through all lists in one order, without other threads to wake	0x140f04a80 0x140f04af0 0x142aad120 0x142aad1f0
dropped	f4_ai::lists::EffectLists is changed at once, as no other thread uses it	0x140f0d920 0x140f0d940
dropped	does nothing in the original	0x140f0f740
crate	std	0x140f147e0 0x140f148f0 0x140f14a00 0x140f14be0
generated		0x140f02e70
generated		0x140f03160
ported	f4_ai::lists::nearby::within crates/f4-oracle/tests/levels/small.rs::the_same_people_are_near	0x140f107f0 0x140f108a0 0x140f10960 0x140f16e30 0x140f172f0
```

## Found beside this

`game::tests::the_ground_of_cells_carries_the_player_until_they_fly` in `f4-game` fails now and then: 80 pieces of ground instead of 100, in 5 of 24 runs of all tests of that crate, and never in 6 runs alone. `crates/f4-game/src/game/tests.rs` is the same in `main`. The test gives the threads that make the ground 60 frames, which seem not to be enough on a busy machine. It was not changed, as it is in no file of this brief.

## Slices that should follow

1. Somebody implements `People` and `life::Others` for actors in `f4_game`, with the clock.
2. `packages::choose::Closeness` becomes `Attention`.
3. Effects themselves: particles, glows and models on people, for `Effects`.
