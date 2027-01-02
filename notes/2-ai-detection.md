# 2-ai-detection: who sees and hears whom

Slice 14 of `2-ai-map`. No new outside dependency: `f4-ai` now uses `f4-core`, `f4-formats`, `f4-forms`, `f4-save`, `f4-world`, `glam` and `slotmap`, and `f4-oracle` uses `f4-ai`, `f4-world` and `slotmap` in its tests.

**It needs `f4_world::time` of `2-ai-values`.** The branch contains that task's first commit (4dd6acd), merged as it was.

## What is done

Everything is in `crates/f4-ai/src/detection/`, one topic for each file.

| File | Holds |
|---|---|
| `knowledge` | `Detection`: what each observer knows of each target, who asks, who listens, which pair is looked at when |
| `queue` | The five priorities with their times, and the order of pairs that wait |
| `rounds` | How often an observer looks around for people who matter: every 1 to 2 seconds, 2.5 to 5 in busy scenes, at most 100 in a frame |
| `reach` | Which pairs are near enough to be looked at |
| `survey` | From what the two are like to the numbers of the formulas: distance, cone, edges of sight, light, cover, bushes, weather, invisibility |
| `look` | One look: the target, or a shot that flies by, or a noise |
| `awareness`, `levels` | What is remembered, for how long, and how saves have it |
| `sight`, `cones` | Lines of sight, parts of a body, lights that reach somebody, directions |
| `light` | The light on somebody, muzzle flashes, torches |
| `noise` | The last noise of each actor |
| `reactions` | In which order an observer considers what to do about somebody |
| `collector` | Asks several observers once |
| `attraction` | Things that people notice |
| `stealth` | The meter of the player |

How knowledge goes: a level above 0 is "knows where the target is", 0 is "something was there", below is nothing. A new look replaces the levels. The places and times of the last sight and the last notice stay, and everything is forgotten 30 seconds after the last look.

## What it needs from others

It comes in as plain numbers or by these traits and closures:

| What | From whom |
|---|---|
| `Watcher`, `Quarry`, `Setting`: attributes, posture, speed, weight, light, weather | values (2), movement (11), equipment (19), weather |
| `GroupKnowledge`: what the group saw and suspects | groups (35) |
| `survey::World`: visible part, things that hide a little, head, lines near the target, hostility | physics, scene, crime (29) |
| `survey::Perks`: entry points 0x39, 0x2f, 0x0f, 0x30. `Reach::has` also asks for 0x80 | perks (2) |
| `sight::Lines`, `look::Aims`: the first thing on a line | `f4-physics`. The original uses layer 41 with the group of the observer |
| `Passing`: what flies near the head, in the last `Hints::projectile_seconds` | projectiles (52) |
| `light::Sample`: ambient, directional and point light at a place | renderer or scene |
| `reactions::Mind`: the questions and deeds | crime (29), combat (33, 35), packages (24) |
| `Hearers`: what listeners do | combat (35), crime, `reactions::hear` for the observer's own |

In each frame: `take_unlit` and `Lighting::update`, then `run`, then `tell`. In the original, `tell` is a job of its own (`UpdateQueuedDetectionListeners` in `JobListManager`).

`MeterScale::most` gets only people who count. The original leaves out the dead, those who are not updated, and, for the player, those whom the player commands. Four of the flags that it tests have no known name (bits 9 and 26 of `m_uFlags`, 26 of `uiFlags`, and 21 of the form's). Whoever fills the list has to find out.

## Tests

`crates/f4-oracle/tests/detection.rs`, with its parts in `tests/detection/`. All compare with the game's own functions (C1), bit for bit unless stated. Together they take about 6 seconds in debug.

- **`knowledge::frames`** is the proof that the brief asks for: 1,000 made-up histories of up to 60 steps with four people and three listeners. The game's own manager, queue, knowledge and states run on one side, ours on the other. After each step everything is compared: who was looked at and in which order, what each listener heard, levels, places, times, listeners.
- **`people::looks`**: 10,000 looks, through `Actor::CalculateDetectionFormula`, `GatherDetectionFormulaData` and the formulas, with other settings each time. Also `CalculateDetectionRange`.
- **`world::*`**: lines of sight, parts of bodies, lights, what the player sees, directions, reach. Start and end of lines may differ by 0.01 units, as the game has them in Havok's units.
- **`others::*`**: light, torches, the meter, reactions, collector, noises, attraction, saves, levels.

Made up in these tests: actors are memory with the fields that are read. What they ask of other systems is replaced by answers from a table.

**Left out of the comparison:** settings that make the formula for noises 0 / 0. The game takes the result for noticed in one place and for unnoticed in another.

**Planted errors:** 63, one at a time, in all files but `rounds`. 60 were found. Of the other three, two change no result (a level of the formula is never 0, and two equal levels are the same whichever is taken), and one was in a check that was made twice. It is made once now.

## What was not tested

- No line went through real physics, and no light was measured. Both need the systems above.
- `Rounds` is read from `AIProcess::UpdateHigh`, which is too large to call. It has a plain test only.
- `Detection::restore`, and the callers that take one field of a result, have no test against the game. The rows say so.
- `Detection::notices` was compared for observers without a combat group. With one, the group's level counts, which is the caller's work.
- Flying was tested with the flag of the target alone, mounts not at all: who gives `Setting::is_flying` has to ask the mounts.

## Decisions

- **Listeners are names (`L`), not objects.** They hear in `tell`, and what they do comes back from there. Nobody changes knowledge while it is told.
- **Knowledge has a key of its own**, as it lives a little longer than what the observer has of it: listeners still have to hear that it is over. The original does this with counted references.
- **The heap is written out** instead of `BinaryHeap`. Requests of one frame have the same time, and the order among them is the original's only with the same steps.
- **The budget is a closure** that says how many milliseconds were spent. Who wants the same result in each run gives it a counter.
- **`Mind` is a trait with questions and deeds**, as whether somebody begins to fight decides what is asked next.
- The C++ text says that a forced look sees the torso. The game says the head.

## Rows for `CHANGES.md`

Found and **not fixed**, as they decide what people do ("feel"):

| What the original does | What would be better | Test |
|---|---|---|
| A shot that flies past somebody draws attention only if no other projectile is before it in the list: the loop goes on while projectiles are noticed, and ends at the first that is not | Go on until one is noticed | `people::looks` |
| The stealth meter shows what the best observer sees instead of what they hear if the **last** one asked notices nothing, and not if the best one does | Ask the best one | `others::who_notices_most` |
| Whether pairs come early compares seconds with milliseconds: a pair that is due in 0.4 seconds comes early if less than 0.1 milliseconds were spent | Any rule with one unit | `knowledge::frames` |

Different on purpose, and nobody should notice:

| What the original does | What happens here |
|---|---|
| Somebody who is gone and comes back with the same number finds the knowledge of them from before, until the next clean-up | They are new |
| A save with an unknown number for a part of the body or a cause keeps the number | It counts as none, or as the target. The game never writes one |

## Ledger

128 rows, all by one `cargo xtask mark -`:

- 114 `ported`. 17 of them have no test of their own, and begin with `untested:` and the reason.
- 12 `generated`: constructors, and the hash table of `AttractionObjectLOSManager`.
- 2 `dropped`: a lock, and a loop over things that come as a list.

15 rows of the slice stay `todo`, as they belong to other topics:

| Rows | What they are | Slice |
|---|---|---|
| 0x140d98f10 | Looks for gaps in a path | 12 |
| 0x140ea54f0 | Length of the way through doors | 12 |
| 0x140d74d70, 0x140da87d0 | When the **player** last saw somebody, for respawning | 13 |
| 0x140e35ff0, 0x140e36080, 0x140e360b0 | Where the target of a package was last | 24 |
| 0x140e378d0, 0x140e378f0 | Whether a weapon was drawn for an alert | 18 |
| 0x140dba000 | The weight of a body | 2 |
| 0x140ea7490 | Sounds inside power armor | 59 |
| 0x140836480 | Lets a line pass its own actor | physics |
| 0x140da7490 | Sets bit 26 of `uiFlags`, not known | open |
| 0x140f5de90, 0x140f5df50 | Work out the reaction and the damage that `Knowledge` has fields for | 29, 36 |

## Slices that should follow

- **crime** (29) and **combat-groups** (35) can begin: they implement `Mind` and `Hearers`, and fill `GroupKnowledge`.
- **levels** (13) calls `look_around`, `forget_old` and `remove` when somebody comes near or goes away.
- A small slice that connects `World` and `Lines` with `f4-physics`, once actors have bodies.
