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
| `rules` | The 49 settings, and the formulas of `combat::formulas` that belong to them |

The original has a class for each of the 16 ways, a template for each of the 64 kinds of items, and copies of its checks in both. Here the way is the enum `Caster` of `combat::weapons::magic`, and each decision is one `match`.

## How somebody uses it

- **The choice of weapons** calls `appraise`, `knows_enough`, `lasts_for_good`, `View::calls_for`, `View::price` and `Moment::lay_down`, for the methods of `Wielder` with the same meaning.
- **The mind of a fighter** (slice 46) gives each `Task` to `enter_context`, `enter`, `update`, `exit` and `exit_context`, and each `Question` to `choice` or `amount`. `trees.rs` in the test does all of that in about 80 lines.
- **Who owns the things of a fighter** keeps the `Plans`, which saves name as `Thing::Kept`, and passes the four calls of `Things` on to `Plan::class`, `of_class`, `save` and `load`. An item has to stay there for as long as a plan uses it.

### What `Mage` needs from others

| What | Who has it |
|---|---|
| `magic`, `cost`, `cost_for_both`, `purse`, `is_paid_while_held`, `suits`, `part_let_through`, `cast_*`, `progress`, `release`, `interrupt` | `f4_gameplay::magic`. `Book::known` in the test makes a `KnownMagic` out of a `MagicItem` |
| `range`, `wanted_range`, `is_in_range`, `flight_range`, `distance_squared`, `strikes_at`, `faces`, `aims_at` | The questions of combat, which the task `2-combat-threats` makes at the moment |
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

PLANTED
