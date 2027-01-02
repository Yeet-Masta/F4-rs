# 2-combat-magic: magic and potions in a fight (slice 40)

No new dependency. Begun at `claude/2-train12`, with `claude/2-combat-weapons` merged in.

The code is `crates/f4-ai/src/combat/magic.rs` with its folder. The test is `crates/f4-oracle/tests/combat_magic.rs`, with its parts in the folder beside it, and runs with `--test combat_magic`.

## What is there

| Module | What |
|---|---|
| `appraise` | What magic is worth. The table `USAGES` has the 27 kinds of effects that fights know, and which of the 16 ways to use magic each one makes |
| `view` | When it is time to take something with magic into the hands: `View::calls_for`, one function for all 16 ways and all four things that magic can be in |
| `plan` | `Plan`: when to begin with magic that is in the hands, and when to stop. An enum has what each way to use magic remembers |
| `cast` | `Spell`: casting step by step, with one hand or both, and the aim for it |
| `tasks` | `Task`, `Question` and `Memory`: what the trees `Magic` and `UsePotion` do and ask. `Task::named` and `Question::named` know the words of `combat::tree::outline` |
| `known` | `KnownMagic`: what fights see of a spell, as plain data |
| `mage` | The trait `Mage`, by which all of it asks about the fighter and those around them |
| `rules` | The 48 settings, and the formulas of `combat::formulas` that belong to them |

The original has a class for each of the 16 ways, a template for each of the 64 kinds of items, and copies of its checks in both. Here the way is the enum `Caster` of `combat::weapons::magic`, and each decision is one `match`.

## How somebody uses it

- **The choice of weapons** calls `appraise`, `knows_enough`, `lasts_for_good`, `View::calls_for`, `View::price` and `Moment::lay_down`, for the methods of `Wielder` with the same meaning.
- **The mind of a fighter** (slice 46) gives each `Task` to `enter_context`, `enter`, `update`, `exit` and `exit_context`, and each `Question` to `choice` or `amount`. `trees.rs` in the test does all of that in about 80 lines.
- **Who owns the things of a fighter** keeps the `Plans`, which saves name as `Thing::Kept`, and passes the four calls of `Things` on to `Plan::class`, `of_class`, `save` and `load`. An item has to stay there for as long as a plan uses it.

### What `Mage` needs from others

| What | Who has it |
|---|---|
| `magic`, `cost`, `cost_for_both`, `purse`, `is_paid_while_held`, `suits`, `part_let_through`, `cast_*`, `progress`, `release`, `interrupt` | `f4_gameplay::magic`. `Book::known` in the test makes a `KnownMagic` out of a `MagicItem` |
| `range`, `wanted_range`, `is_in_range`, `flight_range`, `distance_squared`, `strikes_at`, `faces`, `aims_at` | The questions of combat, from the branch `claude/2-combat-threats` |
| `item`, `score`, `weapon_range` | `combat::weapons::Weapons` |
| `add_aim`, `update_aim`, `remove_aim`, `is_aim_in_range`, `can_aim_hit` | `combat::aim::Aims` |
| `shot` | The speed of projectiles (slice 52) |
| `release_seconds`, `take_with_animation` | Animations |
| Everything else | Whoever makes a fighter of an actor (45) |

`0x1410504f0` and `0x1410508b0`, which say what magic is in an item, stay `todo` until somebody implements `Mage::magic`.

## Changed in shared files

| File | What | Why |
|---|---|---|
| `combat.rs` | `pub mod magic` | |
| `combat/weapons.rs`, `weapons/choose.rs`, `weapons/item.rs`, `weapons/wielder.rs` | `Weapons::arms`, and `Wielder::should_cast` gets an `Arms` | Whether it is time for magic depends on the ranges that the same choice has just worked out. A wielder cannot ask the weapons for them, as these are borrowed then |
| `combat/weapons/magic.rs` | `Caster::class_name` can be seen in all of `combat` | Plans have the same names in saves |
| `combat/tree/save.rs`, `f4-save/src/buffer.rs` | `Writer::sized`. Each thread of a tree is written once | It was written twice, as its length comes first. A mind notes which things a save has already, so the second time only a number was left of each. All saves with a spell in the hands would have been broken |

## Proof

Nine tests in `combat_magic`. Ten more need nothing and run in CI: eight in `magic/tests.rs`, and one each for `Weapons::arms` and `Writer::sized`. Those with the game need the profile `exe`, and those with the owner's magic `plugins` too. The nine together take 17 s in debug.

Both sides see the same people and get the same answer to each question, which follows from a seed. The original's own functions run for everything in `CombatMagicCaster`, `CombatBehaviorMagic` and `CombatBehaviorUsePotion`, and for its items, its boards and its machine for trees. What they ask of the rest of the game comes from stand-ins.

| Test | What it compares |
|---|---|
| `worth::made_up_magic_is_worth_the_same`, `worth::magic_of_the_game_is_worth_the_same` | All 1,800 spells, enchantments and potions of a made-up plugin with 20 seeds, and all magic of the owner's plugins with 8: whether it is of use, which effect counts, how it would be used, its score, time, strength, cost and category, and whether somebody has the skill for it |
| `plans::all_ways_to_use_magic_are_the_same` | 24 × 64 walks of 16 steps: each of the 16 ways in a spell, a staff, a potion and a scroll. Each step is one of: take it into the hands, begin, stop, how likely, how long, at whom, note the start, note the end, lay it down, save and load. After each step the same are: the answer, the pauses on the board, the aim, and the bytes of the save |
| `plans::magic_of_the_game_is_used_the_same` | The same with the owner's magic |
| `plans::nothing_is_always_refused` | That each way to use magic is begun and ended now and then |
| `trees::spells_are_cast_the_same`, `trees::magic_of_the_game_is_cast_the_same`, `trees::potions_are_taken_the_same` | The trees `Magic` and `UsePotion` as the original builds them, walked by its machine, against ours for 40 frames. After each frame the same are: everything that the fighter did, in order, the pauses, the aim, and the bytes of the machine's save. Now and then both go on from the save |
| `trees::all_tasks_do_something` | That each task, with one hand and with both, began and went on |

Before the last changes to the tests, 600 cases of each of the five tests with random seeds were run, which are 38,400 walks for the first one. All were the same.

`combat_weapons::whole::both_choose_the_same_at_the_same_moment` now also compares what the choice of weapons tells magic: the ranges, the kind of the best weapon and its score.

That the original's functions really ran was looked at once with a debugger: of the 209 rows that are marked, all but the tops of trees and what runs only when the game starts stopped there. Those were added or are compared elsewhere.

**What the tests found** that reading did not:

- An aim got its place before the dead were chosen, so for one frame it was for the wrong person.
- A ward of a length between both settings looked at them in the wrong order, which only changed settings show.
- Each thread of a tree was written twice, see above.

**Planted errors:** 34, one at a time, and each is found now. Two were missed at first, and the tests got better for it: a ward that goes up while others still charge their spell (people now cast more that flies), and both hands needing more than the cost instead of as much (people now often have exactly that). Some of the others:

| Error | Found by |
|---|---|
| A cloak is cast at any distance | `all_ways_to_use_magic_are_the_same` and four others |
| Healing ends before its least time | `magic_of_the_game_is_used_the_same`, `nothing_is_always_refused`, `all_tasks_do_something` |
| Of equally strong dead, the last one is woken | `all_ways_to_use_magic_are_the_same` and three others |
| Walls stop scrolls too | `all_ways_to_use_magic_are_the_same` |
| One more stage of an attack counts as raising a gun | `spells_are_cast_the_same`, `all_tasks_do_something` |
| Of equally good effects, the last one counts | `made_up_magic_is_worth_the_same`, `magic_of_the_game_is_worth_the_same` |
| The right hand casts alone while both do | `spells_are_cast_the_same` and two others |
| Held magic goes to a target that nobody knows | `spells_are_cast_the_same` and two others |
| A thread of a tree is written twice | All four tests of trees |
| Magic learns the farthest distance of the target instead of the nearest | `both_choose_the_same_at_the_same_moment` in `combat_weapons` |
| Every task is interrupted at its end | `a_spell_is_charged_held_and_released`, without the game, and three others |

## Not tested

- **With a real fighter.** Every answer about somebody is made up, as there are no actors in fights yet.
- **Scrolls.** The game has no records of them any more. Enchantments stand for them, as the original only asks whether it is a spell.
- **Both hands.** Nobody in the game has a spell for the right hand. The tests give them one.
- **What is asked of others**, such as how far somebody reaches or whether a cast works: that belongs to those slices.
- **The speed**, which nobody measured. `Mage::magic` makes a list of effects each time. If that matters, its owner can keep them.

## Decisions

- **One enum and one `match` for each decision**, as the brief says. What is different between four things with magic is only where the magic is, and that is for `Mage::magic` to know.
- **A plan keeps a copy of its item** (`Charm`), as the original holds on to the item. After loading, it is asked for when it is needed first.
- **The trees do not know the plan**, and the plan does not know the trees. So the original's three classes became `Plan`, `Spell` and `Task`, and each can be tested alone.
- **Kept, although it looks odd:** held magic that both hands cast never counts as begun, so magic that hurts others ends at the first look, after a second. Magic that keeps others from moving, scripts and light do not look again at their pause when they begin. Walls only matter for spells, and not for the same magic in a staff.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Magic that is aimed, but of which no effect costs anything | Crashes when somebody in a fight takes it into their hands | Is cast, with nothing that flies | Who has a mod with such magic | None: there is nothing to compare |
| Magic that makes a weapon, but does not say which | Crashes when somebody in a fight thinks of it | Is never used | The same | None: the same |
| A save of somebody who casts something that does not exist any more, after a mod is gone | Crashes | They stop | Who removes a mod in the middle of a fight | None: the same |

For "Found, and not changed yet":

| What | Why it waits |
|---|---|
| Held magic that both hands cast counts as never begun, so it ends after a second | It changes how people fight. Nobody in the game without mods has a spell for both hands |
| Whether somebody with a gun could hit, before a ward goes up, is asked with the setting for bows | Only changed settings show it |

## The ledger

209 rows are marked with `cargo xtask mark -`: 207 `ported`, 2 `dropped`. They stand in `ledger/game-ai.csv`. None of the functions in `picked.tsv` is among the dropped ones.

## What should follow

- **Slice 46** (the mind of a fighter and what is in the hands), which gives tasks their names and passes them on.
- **45**, whoever makes a fighter of an actor, with the implementation of `Mage`.
- `ContextMagic` and `ContextUsePotion` need the context around them that says which item is in the hands.
