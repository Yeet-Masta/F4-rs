# 2-actor-graph: a person and their behavior graph (AI15 and AI16)

Points 1 and 2 of the brief, and what joins them. Points 3 to 5 are slices at the end. Begun at `claude/2-train15`, which has to be merged first.

**New dependencies between crates:** `f4-gameplay` uses `f4-animation` (graphs) and `f4-navigation` (the curve by which numbers follow others, `walk::smoothing::Following`). Both are below it. No crate from outside is new. The module is in `f4-gameplay` and not in `f4-scene`, as it draws nothing and who has a graph depends on labels, weapons and furniture.

**Files outside of the brief**, as a graph could not give up a part while it runs:

- `f4_animation::graph`: `added.rs` is new and has `Graph::add`, which was in `graph.rs`, with `remove`, `is_playing` and `takes_others`. A few lines changed in `graph.rs`, `active.rs`, `machines.rs` and `running.rs`, and three tests in `tests.rs`. `2-ragdolls` changes `running.rs` and `tests.rs` too, at other places.
- `f4_oracle::havok`: `Character::remove_graph` and `forget_removed`, and `Behaviors::game`.

## Result

In `crates/f4-gameplay/src/graphs/`:

| File | What |
|---|---|
| `parts.rs` | `sets_of_races`: the sets of all races out of their records. `Parts`: the graphs for walking, for the weapon, for furniture and for the Pip-Boy. `change` asks for another one, somebody keeps the old one until `is_ready`, and `exchange` lets it go. `Library` is what reads graphs in the background |
| `parts/roots.rs` | `Roots`: all graphs of somebody as idles see them: in which order, which ones play, whose folders count, and which one says how somebody stands |
| `channels.rs` | `Channels`: the 16 variables that everybody's graph is told in each frame, and 9 more for the player. `Moving` is what they come from. `Moment`: somebody starts, stops or turns, which is an action |
| `files.rs` | `files_of`: which files an idle can be for somebody (`$(Subgraph)`, `$(Archetype)`, `$(Flavor)`, `*`). `Recent`: not the same one again at once |
| `start.rs` | `Build::tell`: the 20 variables that a graph begins with |
| `body.rs` | `Body`: all of it for one person. `begin`, `take_first_state`, `play` |

**How one uses it**

1. `sets_of_races(&forms)` once.
2. `Body::new` with the project of the race (`race.behaviors`), and for the player the one for their own eyes as well. `begin` asks for the parts. A frame (`play`) takes in what the `Library` has read.
3. When `Parts::is_complete`, `take_first_state`.
4. Each frame `play` with `Moving`. It gives the pose, the movement, the events and the moments.
5. When a weapon or a label changes: `with_bodies`, then `Parts::change`. While it gives `true`, look at `is_ready` in each frame, and then call `exchange` and send the event for drawing the weapon.

**What others have to give**

| What | For | Who |
|---|---|---|
| Labels of a person with those of their race, and of their weapons with all parts | `Look` | `2-real-people`, `2-equipment`, and the instances of `2-weapons-made` |
| Speed, direction, turn and pitch | `Moving` | `f4_ai::movement::body::course::Course`. Who rides has the speed 0 |
| Speed of the weapon's animation (`CalcWeaponAnimationSpeed`), factor of time in V.A.T.S. | `Moving` | `2-weapon-in-hand`, `2-vats` |
| Which event an action has for somebody | `event_of` in `play` and `take_first_state` | Idles, slice 1 below |
| The speeds of the state machine that plays (`GetActiveContourFromHolder`) | `Frame::contour` | Slice 2 below. Without it the graph gets the speed as it is |
| Whether perks change a variable (entry "set boolean graph variable") | After `Build::tell` | Who makes the person |

## Proof

`crates/f4-oracle/tests/actor_graph/`, 8 tests, about 45 s in debug all together. Profiles: `exe base plugins meshes dlc`.

| Test | Oracle | Compared |
|---|---|---|
| `exchanges` | C1 | The game's own graph of a person gets and loses six graphs for walking and weapons at random, while events come: 3 runs of 1,200 steps. Events, states and clips with their times and weights are the same bit for bit. 12 runs with `F4_GRAPH_RUNS=12` were equal too |
| `sets::every_race_...` | C1 | The set of every race for each group of labels of weapons and of furniture, for the labels of everybody that a set wants. One in seven, or with `F4_ALL_SETS` all: 546,710 found, and as many questions without a set |
| `channels` | C1 | The game makes its own channels for people and for the player, in the same order. 120 lives of 600 frames, with real contours and other settings: all 25 numbers bit for bit, all moments, and all changes that contours want |
| `parts::graphs_come_and_go_...` | C1 | The game's own lists in `AIProcess` for a person and for the player, 1,500 steps each: which graphs are held, asked for, wanted, playing and read, and whose folders idles get |
| `files` | C1 | 6,000 names of idles, from the 207 in the plugins |
| `starts` | C1 | The 20 variables of 2,000 people |
| `everybody` | B | All 4,351 people of `Fallout4.esm` and the add-ons are of 179 kinds (race, sex, labels that matter). Each runs for 3 seconds, gets events, and changes the weapon. 45 kinds, or with `F4_ALL_PEOPLE` all, which ran |
| `parts::sets_come_from_...` | | `sets_of_races` is the same as what the tests of clips read |

**Made up in these tests:** in `parts`, sets are found by our code for both sides, as `sets` and `tests/clips` compare that. In `channels`, four variables that no graph of the game has take the names of others.

**Planted errors.** 27 errors were planted one at a time, each in a line of the new code: the order of added graphs and who else wants one (5), limits, signs, factors and memory of channels (10), lists of graphs (5), files of idles (3), the variables at the start (2), the sets of races (1) and reading in the background (1). Only the tests meant for each ran.

23 were found at once. Four were missed, and the tests were changed until they found them:

- The usual archetype as a way out, and files with `alt_`: no name or folder in `files` came to these. Now there are some, and the test counts them. It also compares how often each file is there.
- Sets of a race that only shares those of another one were added there. No race of the game has such sets, so a unit test in `parts.rs` has made-up records.
- Graphs that are read later: in `everybody` they were always there at once. Now each comes only when it is asked for again.

## Where the C++ misleads

- `GetSubGraphIdleManagerRoots` asks in both forms how many want a graph, and never whether it plays.
- A graph that goes leaves a hole in the list of states, which the last one fills (`removeAt`). So the order in which events find graphs is neither that of adding nor that of states, until the whole state machine begins again.
- `ActorDirectionSmoothed` takes the setting for the acceleration as the highest speed, and has a fixed acceleration of 0.1.
- In `InitializeAnimationGraphVariables` what looks like the pitch is the direction.
- Variable 15 is `pipboyUp`: the channels for the controller only count while the player looks at the Pip-Boy.
- `RunActionOnActorGetFile` looks for the labels `AnimArchetype` (7) and `AnimFlavor` (13), not for furniture and weapons.

## Decisions

- **Graphs are asked for through a trait** and looked at again in each frame, so that nothing here knows about threads. The original asks with a priority by the distance of the cell, and who reads can do that.
- **Whether a graph plays is looked at, not told.** The original sends an event from the graph to the person.
- **Changes for the legs that were told in the last frame are not told again**, as in the original.
- **Level:** feel for numbers and choices, and locked for the names of files, as mods have idles.

## Rows for `CHANGES.md`

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A `$` in the name of an idle in front of something unknown | Never ends | It stays in the name | Mods with such a name | `names_without_parts_stay` in `graphs/files.rs` |
| A graph that is given back more often than it was asked for | The count goes below 0, and it stays for ever | Nothing happens | Nobody | `graphs_come_and_go_while_others_play` in `graph/tests.rs` |
| Found, not fixed: the smoothed direction of the player after a save is loaded | What it was is divided by a whole turn. It means to take the direction of the player | The same | Nobody: it is right again after a moment | `graphs_are_told_the_same_in_each_frame` |
| Found, not fixed: `fDirectionSmoothedAcceleration` | Is the highest speed | The same | Who changes the setting | The same |

## Not tested

- `take_first_state` and the order in `play` (adjustments, then actions, then the step) were only read: they need the actions of an actor. So was what differs for the player in `Build::tell`.
- Settings in which something gets slower by getting faster, which `Following` does not do as the game does.
- Names for idles of graphs that wrap others (`Roots::for_idles`) are only counted. `Events::idles_of` is compared in `tests/anim_events`.
- When more than one thing wants the same new graph, the order of states can differ from the game by who reads first.
- Sounds, pictures and the running game: nothing calls this yet.
- Files of mods.

## Ledger

145 rows: 121 `ported`, 16 `generated`, and 8 `dropped` with their reason. The commands are one `cargo xtask mark -` with the lines at the end. Rows that named `Graph::add_part` name `make_part` and `link` now.
**356 rows of both slices stay `todo`** (`0x140`..., those with five letters after it), by what their names are about. Sorted by name only, so look at each:

- **Sounds** (10): 0d6e290 0d6e580 0d6e610 0d6e6a0 0d6e720 0e3c480 0e3c4a0 0e3cb10 0e3cb40 0e3cb60
- **Fading and levels of detail** (21): 0d6e4c0 0d74e00 0dbc9a0 0dbd110 0e451d0 0e488b0 0e488d0 0e67880 0e77fa0 0e77fd0 0e78eb0 0e78fb0 0e79180 0e839e0 0e8b180 0ec04f0 0ef9f30 0f05460 0f0cc10 0f12c20 2bdfe50
- **Other** (240): 0d6f1c0 0d6fa70 0d6fd00 0d6fd40 0d70870 0d71b70 0d74990 0d74b70 0d7d780 0d7d7d0 0d7d8a0 0d7dba0 0d7ddf0 0d7dfe0 0d7e820 0d7e890 0d7f2e0 0d7f520 0d87ef0 0d87fe0 0d89e60 0d89f00 0d8a1f0 0d8d9b0 0d8e220 0d8e250 0d8e270 0d96070 0d9c5e0 0d9c8e0 0d9d0d0 0daff70 0db2770 0db4840 0db6ba0 0db79c0 0db79f0 0db7a10 0db7b70 0db86e0 0db87e0 0db8da0 0db8de0 0db8ed0 0db91f0 0dbb280 0dbb400 0dbb4e0 0dbb910 0dbc770 0dbc790 0dbc900 0dbc990 0dbd290 0dbd490 0dbd4a0 0dbd6c0 0dbd6f0 0dbd750 0dbe530 0dbe7b0 0dc31b0 0dc3bf0 0dc4080 0dc40a0 0dc4200 0dc4210 0dc4220 0dc4280 0dc42e0 0dc4340 0dc43a0 0dc4400 0dc4460 0dc44f0 0dc4520 0dc4f30 0dcd720 0dd1830 0dd1bb0 0dd2680 0dd3030 0dd3960 0dd3c80 0dd3ea0 0dd4380 0dd4e60 0dd5cc0 0dd8b30 0dd9ee0 0dddb00 0dddbd0 0dddca0 0dddd70 0ddde30 0dddf00 0dddfc0 0dde0a0 0dde180 0dde260 0dde340 0dde420 0dde4f0 0dde5d0 0dde6a0 0dde780 0ddfbd0 0de4000 0de6a20 0df5d00 0e28d10 0e2a390 0e35da0 0e35dd0 0e38cf0 0e3bc40 0e3c9c0 0e451b0 0e46050 0e474d0 0e47ab0 0e47ad0 0e47af0 0e47b10 0e47b30 0e47b70 0e48310 0e48330 0e483a0 0e483f0 0e48450 0e48490 0e484d0 0e484f0 0e48510 0e486e0 0e4a000 0e60860 0e679c0 0e681e0 0e68820 0e6e190 0e710a0 0e71130 0e71c50 0e724a0 0e729d0 0e729f0 0e739b0 0e739d0 0e74920 0e74940 0e74960 0e74980 0e749a0 0e76980 0e76a20 0e77ff0 0e78030 0e78100 0e78120 0e783c0 0e78580 0e78f50 0e79ed0 0e7c9a0 0e83fb0 0e84f30 0e87450 0e87a90 0e8ad50 0e8b0b0 0e8b240 0e9fe90 0e9fed0 0e9ff10 0e9ff30 0ea0cc0 0ea5ab0 0ea5cc0 0ea61b0 0ea6650 0ebb890 0ebc080 0ebc130 0ebc170 0ebc3f0 0ebc550 0ebc580 0ebc5d0 0ebf760 0ebfe70 0ebffa0 0ec01a0 0ec0380 0ec0500 0ecec50 0ed4fc0 0ed5070 0ed5140 0ed5240 0f03ba0 0f03c50 0f06020 0f07130 0f0d1d0 0f10ef0 0f11090 0f12f70 0f15210 0f17960 0f19450 0f632a0 0f63310 0f63330 0f90350 0f90520 0f92990 0f92a20 0f92b90 0f92d10 0f93170 0f93680 0f95530 0f958b0 0f95b30 0f95fb0 0f960d0 0f963f0 0f96550 0f96790 0f96e60 0f97b30 0f98120 0f98460 0f98ef0 0f99270 0f9a0f0 0f9a200 0f9a220
- **Saving** (22): 0d6f7c0 0d7dd80 0d911d0 0db6b50 0dc44b0 0dc44d0 0dc47e0 0dc47f0 0e38270 0e71fe0 0e9f5b0 0ea65a0 0ec02e0 0f90670 0f90680 0f90cc0 0f90e10 0f91420 0f915c0 0f928e0 0f974b0 0f97700
- **Idles and actions** (45): 0d71da0 0d7d940 0d93bf0 0da6df0 0db14e0 0dc4870 0dc48b0 0dc4940 0dd0640 0de2540 0e352d0 0e35510 0e358c0 0e35d50 0e35d80 0e37930 0e46030 0e47530 0e48e50 0e63a00 0e70fe0 0e71040 0e717f0 0e77f20 0e77f60 0e77f80 0e78010 0e7b970 0e86160 0e88790 0ea0650 0ec0530 0ec0590 0ec06d0 0f90690 0f90850 0f90ab0 0f92190 0f921f0 0f92450 0f924d0 0f92560 0f94a80 0f95010 0f96f80
- **Controllers** (18): 0e90d70 0e90e20 0e91340 0e91440 0e914d0 0e91500 0e91510 0e91680 0e91970 0e919a0 0e91a80 0e91af0 0e91b70 0e91c20 2aa9400 2aa9450 2aa9500 2aa9650

## Slices that should follow

1. **Actions and idles** (point 4, and what point 1 needs to begin): `TESActionData::DoIt`, `RunActionOnActor`, `RunActionOnActorGetFile`, `InitializeActorInstant`, an idle that is loaded while the graph waits (`AnimationFileManagerSingleton`), and the clip below `DynamicAnimationTaggingGenerator` that gets its file. `IdleTrees::choose`, `Roots::for_idles` and `files_of` are there, and so are conditions. Then `event_of` in `Body` goes away.
2. **The speeds of what plays** (`GetActiveContourFromHolder`, `AnimationSpeedInformationUtils`): which state machine is active whose name is in `AnimationSpeedInfo`. Gives `Frame::contour`, and the limits that `2-body-speeds` waits for.
3. **Answers of a graph** (point 3): `Actor::ProcessEvent` in its forms, who moves somebody (`BSTransformDeltaEvent`, 2,585 bytes), movement types of a graph, and graphs that sleep or are interpolated because somebody is far away.
4. **Fading and sounds that follow a person** (rest of point 3).
5. **Small controllers** (point 5): `BSDoorHavokController`, `BSSimpleScaleController`, `BSPlayerDistanceCheckController`. They need nothing of this.
6. **Saving** (`AnimationStreamSaveLoadGame`, idles and graphs that cannot be found again) is for `2-save-minds`. `Root::wanted` of 0 with `is_playing` is what `GetActiveButReleasedRootData` saves.
7. **Graphs that are read before somebody appears** (`ExtraAnimGraphPreload`).

## Review

The whole diff was read against the categories `own`, `err`, `name`, `pat`, `num`, `type`, `api`, `doc`, `test`, `unsafe`, `coll`, `closure`, `trait`, `lint` and `anti`.

Repaired: the choice between the places for walking and for the weapon stood in four functions of `parts.rs` and is now in `place` and `place_mut`; a `View` became an index by a cast and now does so in a `match` (`num-cast-try-from`, `pat-exhaustive-enum`); four tests were too long and have functions of their own for what they do and compare; a unit test changed a constant.

Left aside, with the reason:

- `err-no-unwrap-prod` only in tests. What ships has neither `unwrap` nor `expect`.
- `test-no-tautological` for the finding of sets in `parts`: our code answers for both sides there, and `sets` compares it with the game.
- `within_half_turn` is also in `f4_ai::combat::questions::directions`, where it is private. Both belong into `f4-core`, but that file is not of this task.

## `mark` commands

`cargo xtask mark -` with these lines:

```text
ported	f4_animation::graph::added::Graph::make_part crates/f4-oracle/tests/graph_steps.rs::a_person_with_a_weapon_acts_as_in_the_game	0x141741fb0 0x1418b15d0 0x1418b1790 0x1416f4da0 0x1416f4eb0 0x1416f5010 0x1416f5120 0x1417036f0
ported	f4_animation::graph::added::Graph::link crates/f4-oracle/tests/actor_graph/exchanges.rs::graphs_take_each_others_place_as_in_the_game	0x1416f56f0 0x1416f6850 0x1416f62d0 0x1416f6200 0x1416f6c40
ported	f4_animation::graph::added::Graph::add crates/f4-oracle/tests/actor_graph/exchanges.rs::graphs_take_each_others_place_as_in_the_game	0x1416f3890 0x1416f59b0
ported	f4_animation::graph::added::Graph::remove crates/f4-oracle/tests/actor_graph/exchanges.rs::graphs_take_each_others_place_as_in_the_game	0x1416f3bc0
ported	f4_animation::graph::added::Graph::forget_unused crates/f4-oracle/tests/actor_graph/exchanges.rs::graphs_take_each_others_place_as_in_the_game	0x1416f3350 0x1416f5450
ported	f4_animation::graph::added::Graph::sort_added crates/f4-oracle/tests/actor_graph/exchanges.rs::graphs_take_each_others_place_as_in_the_game	0x1416f4330 0x1416f4580
ported	f4_animation::graph::added::Graph::follow_closing crates/f4-oracle/tests/actor_graph/exchanges.rs::graphs_take_each_others_place_as_in_the_game	0x1416f4250
dropped	Roots::look asks the graph which parts play, so nobody has to be told	0x1416f48e0 0x1416f4a50 0x140dbd700
dropped	Library says whether a graph has been read	0x1416f3a80
ported	f4_gameplay::graphs::channels::Channels::new crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140dbb9d0 0x140ebf810
ported	f4_gameplay::graphs::channels::Kind::value crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140deecf0 0x140deed30 0x140deed80 0x140deefb0 0x140def0a0 0x140def140 0x140f62ad0 0x140f62b00 0x140f62cd0 0x140f63180 0x140f631e0 0x140f63240 0x140f63260 0x140f63350 0x140f63390 0x140f633d0 0x140f63910 0x140f63790 0x140f63870 0x140f639c0 0x140f63f90 0x140f63fc0
ported	f4_gameplay::graphs::channels::Kind::restart crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140df2980 0x140df29f0 0x140df2a20 0x140f63750 0x140f63830
ported	f4_gameplay::graphs::channels::steps::Speed::next crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f627f0 0x140f929f0
ported	f4_gameplay::graphs::channels::steps::Speed::restart crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f62a70
ported	f4_gameplay::graphs::channels::steps::Turn::next crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f62b40
ported	f4_gameplay::graphs::channels::steps::Turn::restart crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f62ca0
ported	f4_gameplay::graphs::channels::steps::Direction::part_of_turn crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f62d20
ported	f4_gameplay::graphs::channels::steps::Direction::degrees crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f62fc0
ported	f4_gameplay::graphs::channels::steps::Direction::restart crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f62f50 0x140f630c0
ported	f4_gameplay::graphs::channels::smoothed::Smoothed::next crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f63440 0x140f63620
ported	f4_gameplay::graphs::channels::smoothed::Smoothed::restart crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f636a0
ported	f4_gameplay::graphs::channels::smoothed::Smoothed::look crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f63e00 0x140f63f00
ported	f4_gameplay::graphs::channels::smoothed::Circling::next crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f639f0
ported	f4_gameplay::graphs::channels::smoothed::Circling::restart crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f63b70
ported	f4_gameplay::graphs::channels::smoothed::Sum::next crates/f4-oracle/tests/actor_graph/channels.rs::graphs_are_told_the_same_in_each_frame	0x140f63bb0 0x140f63ca0
generated	f4_gameplay::graphs::channels::smoothed::Smoothed	0x140f636d0 0x140f637c0 0x140f638a0 0x140f63950 0x140f63d90 0x140f63e90
generated	f4_gameplay::graphs::channels::smoothed::Sum	0x140f63ba0 0x140f63c80 0x140f63c90 0x140f63d80
generated	f4_gameplay::graphs::channels::smoothed::Circling	0x140f639e0
generated	f4_gameplay::graphs::channels::steps::Speed	0x140f627d0
generated	f4_gameplay::graphs::channels::steps::Turn	0x140f62b30
generated	f4_gameplay::graphs::channels::steps::Direction	0x140f62d00 0x140f62fa0
generated	f4_animation::speeds::contour::Change	0x140f64360
dropped	does nothing, as this channel remembers nothing	0x140df2960
dropped	Told has what somebody begins to do and what the graph needs, and Body::play uses it at once	0x140e39300 0x140e39320 0x140e39350
ported	f4_gameplay::graphs::parts::Parts::begin crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e384c0 0x140e63820
ported	f4_gameplay::graphs::parts::Parts::clear crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e38100
ported	f4_gameplay::graphs::parts::Parts::change crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e38ba0 0x140e38dc0
ported	f4_gameplay::graphs::parts::Parts::exchange crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e38ca0 0x140e38ec0 0x140e66010 0x140f91f80
ported	f4_gameplay::graphs::parts::Parts::is_ready crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e38b20 0x140e38d40 0x140f91e50
ported	f4_gameplay::graphs::parts::Parts::is_complete crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e386a0
ported	f4_gameplay::graphs::parts::Parts::can_use_furniture crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e38aa0
ported	f4_gameplay::graphs::parts::Parts::go_to_furniture crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e39170
ported	f4_gameplay::graphs::parts::Parts::use_furniture crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e39250
ported	f4_gameplay::graphs::parts::Parts::leave_furniture crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e39280
ported	f4_gameplay::graphs::parts::Bodies::find crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140f916b0 0x140f917c0 0x140f91980 0x140f91b80 0x140f91c10 0x140f91d20 0x140f93d30 0x140f97cc0
ported	f4_gameplay::graphs::parts::Look::find crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e63520 0x140e63620 0x140e636c0 0x140e63780
ported	f4_gameplay::graphs::parts::are_same crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e63d10 0x140e63e80
ported	f4_gameplay::graphs::parts::roots::Roots::ask_for crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e71390 0x140f950b0
ported	f4_gameplay::graphs::parts::roots::Roots::release crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e71700 0x140f91ee0 0x140f97fb0
ported	f4_gameplay::graphs::parts::roots::Roots::began crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e71490
ported	f4_gameplay::graphs::parts::roots::Roots::ended crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e71580
ported	f4_gameplay::graphs::parts::roots::Roots::playing crates/f4-oracle/tests/actor_graph/parts.rs::graphs_come_and_go_with_what_somebody_does	0x140e71aa0
ported	f4_gameplay::graphs::parts::roots::Roots::for_idles untested: the order and the number of names are checked, but not against the original function	0x140e71820 0x140e71920
ported	f4_gameplay::graphs::files::search crates/f4-oracle/tests/actor_graph/files.rs::idles_can_be_the_same_files	0x140f93fb0
ported	f4_gameplay::graphs::files::without_start crates/f4-oracle/tests/actor_graph/files.rs::idles_can_be_the_same_files	0x140f93e30
ported	f4_gameplay::graphs::files::Recent::choose crates/f4-gameplay/src/graphs/files.rs::nobody_does_the_same_again_at_once	0x140da2170 0x140da2190 0x140e3b380 0x140e3b3c0
ported	f4_gameplay::graphs::start::Build::tell crates/f4-oracle/tests/actor_graph/starts.rs::graphs_begin_with_the_same_variables	0x140dbb570
ported	f4_gameplay::graphs::start::Build::stance crates/f4-oracle/tests/actor_graph/starts.rs::graphs_begin_with_the_same_variables	0x140cad1b0 0x140cad300
ported	f4_gameplay::graphs::start::Build::tell untested: for the player it was only read	0x140ec0030
ported	f4_gameplay::graphs::body::Body::take_first_state untested: needs the actions of an actor, so it was only read	0x140f925f0
ported	f4_gameplay::graphs::body::Body::play untested: needs the actions of an actor, so it was only read	0x140e39370
```

