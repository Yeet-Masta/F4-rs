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

`crates/f4-oracle/tests/graph_rules/` has 8 tests with the game. They take 39 s together in debug.

Graphs of the owner are changed so that one modifier is all that is in them (`edited.rs`). The game loads them like any other. Both sides get the same random events, variables and steps from 0 to 0.7 s. After each step the events that came out and **all** variables have to be equal.

| Test | What it shows |
|---|---|
| `each_modifier_alone_acts_as_in_the_game` | 16 modifiers of each kind, 200 steps each |
| `modifiers_begin_and_end_as_in_the_game` | The same, turned on and off by events |
| `modifiers_with_made_up_numbers_act_as_in_the_game` | The same with other settings, also some that make no sense |
| `all_expressions_of_the_files_act_as_in_the_game` | All 105 modifiers with expressions that can be run alone |
| `all_conditions_of_the_files_are_true_when_they_are_in_the_game` | All 55 conditions of transitions that are expressions, with other variables of the same kinds |
| `made_up_expressions_have_the_same_value_as_in_the_game` | 315 modifiers with random expressions of all functions and operators, one in eight with a mistake |
| `tween::characters_are_carried_to_the_same_places` | 500 random ways with 30 steps each. Tolerance: 1e-6, as the game makes the length of rotations 1 with an approximation |
| `tween::vertibirds_land_with_what_the_file_says` | The two modifiers of this kind in the files |

