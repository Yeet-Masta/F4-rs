# 2-graph-rules: modifiers that set variables (H10, slice 21 of M6.5)

No new dependency. Begun at `claude/2-train7`, which is in `main` now.

## Result

All 16 kinds of modifiers that set variables or send events do what the game's do, **bit for bit**, each alone in a graph. `2-behavior-graph` had written nearly all of them and compared them within whole graphs, which do not get to most modifiers. Alone, they showed six mistakes. Players could have met the first two.

| What was wrong | In the game |
|---|---|
| `BSEventEveryNEventsModifier` without dice sent its event each time | It sends after as many events as the file says. Variables do not change that number |
| A modifier that a variable turned off always began anew | Only if it also tells variables something, if an event comes while it is off, or if it is a `hkbTimerModifier`. Others go on where they were, so an alarm that rang stays silent |
| Sines and angles were exact | The original has the approximations of the Cephes library, which differ in the last digits and give nonsense for huge angles |
| `ceil(2)` was 2 | It is 3: the original adds 1 to what it rounds down |
| What is no number (`0 / 0`) was treated as in other languages | It is equal to everything, counts as no, and its sign is 0 |
| Texts such as `1 + (rand01() * 2)` had a value, and `.` and `2.5.5` had none | The first is refused, as the original miscounts parentheses after `rand01()`. The others are 0 and 2.5 |

No expression of the owner's files uses a sine, `ceil`, `rand01` or an odd number. Those of mods may.

**New:** `f4_animation::graph::Tween` and `Tweening`, which carry a character to another place, as vertibirds do when they take off and land (`BSTweenerModifier`).

## Files outside of the brief

- `graph/modifier.rs`, `node.rs`, `read.rs`, `variables.rs`, `machine.rs` and `tests.rs`, all of `2-behavior-graph`: the mistakes above were there. `2-graph-clips` changes `node.rs`, `read.rs` and `tests.rs` too, at other places.
- `f4_oracle::havok::Behaviors::add_file` is new: it lets the game load a file that a test has made.

## Proof

`crates/f4-oracle/tests/graph_rules/` has 9 tests with the game. They take about 40 s together in debug.

Graphs of the owner are changed so that one modifier is all that is in them (`edited.rs`). The game loads them like any other. Both sides get the same random events, variables and steps from 0 to 0.7 s. After each step the events that came out and **all** variables have to be equal.

| Test | What it shows |
|---|---|
| `each_modifier_alone_acts_as_in_the_game` | 16 modifiers of each kind, 200 steps each |
| `modifiers_begin_and_end_as_in_the_game` | The same, turned on and off by events |
| `alarms_that_were_off_ring_again_as_in_the_game` | Two alarms that a variable turns off: one rings again, the other does not |
| `modifiers_with_made_up_numbers_act_as_in_the_game` | The same with other settings, also some that make no sense |
| `all_expressions_of_the_files_act_as_in_the_game` | All 105 modifiers with expressions that can be run alone |
| `all_conditions_of_the_files_are_true_when_they_are_in_the_game` | All 55 conditions of transitions that are expressions, with other variables of the same kinds |
| `made_up_expressions_have_the_same_value_as_in_the_game` | 315 modifiers with random expressions of all functions and operators, one in eight with a mistake |
| `tween::characters_are_carried_to_the_same_places` | 500 random ways with 30 steps each. Tolerance: 1e-6, as the game makes the length of rotations 1 with an approximation |
| `tween::vertibirds_land_with_what_the_file_says` | The two modifiers of this kind in the files |

**With `F4_ALL_RULES`** the three tests that sample take every modifier that can be run alone: 1,897 of them in the game and its add-ons. This ran in release, and all were equal. While the last mistakes were looked for, 12,600 more modifiers with random expressions ran, and all were equal in the end.

### Planted errors

33 errors were put in one by one. All were found: 29 by the tests with the game, 13 of these by them alone, and 4 only by unit tests (an alarm of random length that begins at 0, `clerp` up to what is no number, a number with two points, and events that are sent for ever). One of the 29 was missed at first, as the sample had no alarm of Bethesda's that a variable turns off; `alarms_that_were_off_ring_again_as_in_the_game` finds it.

## What was not tested

- **`BSSpeedSamplerModifier` with its database** of speeds (2 objects). Without it, as here, it gives back the speed that is wanted. Its row stays `todo`.
- **Tweens within a running graph.** `Tween` is compared alone. No graph moves a character yet; `2-graph-clips` is at it.
- **Modifiers that lead to others which move bones** are left out of these tests, as are lists of modifiers. `graph_steps` has them within whole graphs.
- **Limits of variables** (`variableBounds`, in 104 files): the code of the original has them, but values of expressions go beyond them in the game too, so they do not count. Why not was not found out.
- Numbers so small that a processor gives up digits for them: the game counts them as 0, and we do not.
- Files of mods were not tried.

## Facts for others

- **Any graph can be changed and given to the game**: `edited.rs` leads links to other objects, changes numbers, and adds texts. `Behaviors::add_file` needs a new folder for each, as the game keeps what it loaded. 4,200 in one process went well, and with 10,500 the process ended.
- The game crashes on `x % 0` in an expression, and if a `hkbEventDrivenModifier` that is on from the start begins within another one. Ours gives 0 for the first, and goes on with the second.
- The game never checks the settings of modifiers (`isValid`): `m_checkNodeValidity` is off for all graphs.
- The state of modifiers in a save is Bethesda's own (`BShkbSaveLoadUtils`): how long a `BSTimerModifier` ran, and where a `BSTweenerModifier` is. Havok's own `...InternalState` of modifiers is dead code.

## Decisions

- **Level: locked**, oddities included, as files of mods may count on them. An expression that the original refuses has no value here either.
- `Tween` takes plain places and the time of what plays, and gives a place, so it needs no graph.

## Rows for `CHANGES.md`

| What | Original | Here |
|---|---|---|
| Expressions of graphs with `x % 0` | The game crashes | The rest is 0 |
| A `hkbEventDrivenModifier` that is on from the start, within another one | The game can crash when the outer one begins | It works |

## Ledger

104 rows: 27 `ported`, 42 `generated` and 35 `dropped`, each with its reason. In the original files of this slice, two rows with work to do are left:

- `BSSpeedSamplerModifier::update` 0x141f75c20, which needs the database of speeds.
- `hkbEventDrivenModifier::modifySyncInfo` 0x141ed39f0, which only hands the time of what plays to a tween within. No file has one there.

The start-up functions that describe these classes (35) belong to slice 29, and `hkString::sprintf` to slice 30.

## Slices that should follow

1. **Tweens in graphs**, once `2-graph-clips` is in: `Modifier::MovesBones` gets a `Tweening`, `modify` changes the place of the character, and the target follows its variables.
2. **The speeds of animations** for `BSSpeedSamplerModifier` (`AnimTextData\AnimationSpeedInfo`).
3. Lists of modifiers and those that move bones can be compared alone in the same way (`graph-bones`).

## `mark` commands

`cargo xtask mark -` with these lines:

```text
ported	f4_animation::graph::read::Reader::modifier crates/f4-oracle/tests/graph_rules/main.rs::each_modifier_alone_acts_as_in_the_game	0x141eceba0 0x141ed1d50 0x141ed3ab0 0x141ed4440 0x141ef6230 0x141f5cf00 0x141f66ff0 0x141f67400 0x141f67b10 0x141f68850 0x141f68b00 0x141f6f300 0x141f6f710 0x141f726d0 0x141f75b90 0x141f75ec0
ported	f4_animation::graph::read::Reader::every_nth crates/f4-oracle/tests/graph_rules/main.rs::each_modifier_alone_acts_as_in_the_game	0x141f669d0
generated	f4_animation::graph::node::Modifier	0x141ecea70 0x141eceb40 0x141ed15b0 0x141ed0a90 0x141ed2210 0x141ed3f60 0x141ed43f0 0x141ef61e0 0x141ef6000 0x141f5cf40 0x141f5d0b0 0x141f66b20 0x141f66c90 0x141f670a0 0x141f67130 0x141f67610 0x141f676b0 0x141f67b50 0x141f67bb0 0x141f688a0 0x141f68950 0x141f68c00 0x141f68c60 0x141f72720 0x141f72910 0x141f75bd0 0x141f75ce0 0x141f75f00 0x141f76040 0x141f76200
generated	f4_animation::graph::node::Assignment	0x141ed07f0
generated	f4_animation::graph::node::Driven	0x141ed3720 0x141ed38f0 0x141ed3b80
generated	f4_animation::graph::node::Kind	0x141f6f760 0x141f6f9c0 0x141f6faf0
generated	f4_animation::graph::expression::Expression	0x141a62df0 0x141a65b50
ported	f4_animation::graph::expression::Parser::name crates/f4-oracle/tests/graph_rules/main.rs::made_up_expressions_have_the_same_value_as_in_the_game	0x141a657c0
ported	f4_animation::graph::active::Graph::find_children crates/f4-oracle/tests/graph_rules/main.rs::each_modifier_alone_acts_as_in_the_game	0x141f6f810
ported	f4_animation::graph::random::Dice::part crates/f4-oracle/tests/graph_rules/main.rs::made_up_expressions_have_the_same_value_as_in_the_game	0x141891cc0
ported	f4_animation::graph::random::Dice::between crates/f4-oracle/tests/graph_rules/main.rs::made_up_expressions_have_the_same_value_as_in_the_game	0x1419cf560
ported	f4_animation::graph::rule::Tween::read crates/f4-oracle/tests/graph_rules/tween.rs::vertibirds_land_with_what_the_file_says	0x141f76360
ported	f4_animation::graph::rule::Tweening::new crates/f4-oracle/tests/graph_rules/tween.rs::characters_are_carried_to_the_same_places	0x141f76400
ported	f4_animation::graph::rule::Tweening::step crates/f4-oracle/tests/graph_rules/tween.rs::characters_are_carried_to_the_same_places	0x141f76450 0x141f76470
ported	f4_animation::graph::rule::Tweening::place crates/f4-oracle/tests/graph_rules/tween.rs::characters_are_carried_to_the_same_places	0x141f764b0
ported	f4_animation::pose::Placement::blend crates/f4-oracle/tests/graph_rules/tween.rs::characters_are_carried_to_the_same_places	0x141f765f0
generated	f4_animation::graph::rule::Tween	0x141f763b0 0x141f766f0 0x141f76830
dropped	keeps or gives back the state of a modifier, which only hkbBehaviorGraph::getInternalStateOfGraph and activateWithInternalState ask for, and nothing reaches these	0x141fcb0b0 0x141fcb100 0x141fcb140 0x141ed1690 0x141ed1750 0x141fcb530 0x141fcb590 0x141fcb670 0x141fcb9d0 0x141fcba20 0x141fcba30 0x141fcba90 0x141fcbaf0 0x141fcbba0 0x141fd43d0 0x141fd4420 0x141fd4430
dropped	checks the settings of a modifier, which graphs only ask for with m_checkNodeValidity, and nothing turns that on	0x141ed12d0 0x141ed4350 0x141f66b70 0x141f670f0 0x141f67660 0x141f68890 0x141f68c50 0x141f6f7c0 0x141f72790 0x141f763a0
dropped	lists the events or variables that are in use for hkbBehaviorQueryUtils, which nothing reaches	0x141ed1600 0x141ed3940 0x141a64ea0
dropped	works for a moment ahead of the graph, and the game always asks for now	0x141ed39d0
dropped	clears a number that is set again before anything reads it	0x141f688f0
dropped	says that a condition needs no script of Havok, and these never run	0x1419b0b90
dropped	starts random numbers for hkUuid, which nothing draws	0x141fd4c20 0x141fd4c90
```

## Review

Checked: `own-`, `err-`, `name-`, `pat-`, `num-`, `type-`, `api-`, `doc-`, `test-`, `unsafe-`, `coll-`, `lint-` and `anti-`. Repaired: a `_` in a match that a new kind of modifier has to decide (`pat-exhaustive-enum`), a comment that made up a reason, expressions with `rand01` without parentheses, which no test had, and a function that had grown too long. Left aside: `err-no-unwrap-prod`, in tests only.
