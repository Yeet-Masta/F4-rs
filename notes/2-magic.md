# 2-magic: what magic does, how strong it is and what it costs (G1a)

No new dependency from outside. `f4-gameplay` now uses `bitflags`, `f4-core` and `f4-formats`, and `f4-oracle` has `f4-gameplay` for tests. That changes both `Cargo.toml`, `Cargo.lock` and a line in `crates/f4-gameplay/src/lib.rs`, which were not in the brief. Shared types are not changed.

The test is a folder, `crates/f4-oracle/tests/magic/`, and not one file, as `record_values` is. It runs with `--test magic`.

## What is there

`f4_gameplay::magic`:

- **`MagicItem`** joins a spell, an enchantment, food, a drug or an ingredient with its effects. It answers what the game asks its magic: kind, flags, costs, the most expensive effect, the effect that decides how it looks, charge time, what one learns from it, labels, what can be enchanted with it.
- **`Effect`** is one of its effects with the actor values that it refers to: magnitude, area, duration, conditions, and its description with `<mag>`, `<dur>`, `<area>` and `<global=Name>`.
- **`Nature`** says for each archetype what it works with, which actor value it changes, and what is special about it.
- **`MagicItem::part_let_through`** is what resistances leave of an effect.
- **`Strength`** is how strong and how long an effect is after resistances, dual casting and the difficulty.
- **`abilities`** gives the spells that a perk casts at a rank.

Nothing calls it yet.

**There is no strength that follows from a level.** None of the functions of this slice has one. Skill changes only costs, and not even one cost of the owner's magic. What changes the strength is a factor from the caster or from resistances, the difficulty, and perks.

## Proof

14 tests in `crates/f4-oracle/tests/magic/`. They need the profiles `exe` and `plugins`; `real_texts_are_the_same` needs `Fallout4 - Interface.ba2` of `base` too. All of them take about a second in debug. The game reads the same plugins with its own `Load` and `InitItem`, and its own functions answer. **All results are equal, floats to the last bit.**

There are two sets of plugins: the owner's (1,196 pieces of magic with 2,688 effects), and one that is made up (2,000 with 4,787), for what the owner's do not have: skills, staffs, fixed costs, disabled effects, numbers out of range.

| Test | What it compares |
|---|---|
| `archetypes_need_the_same` | All 50 rows of the game's list |
| `effects_are_the_same` | Numbers, actor values, resistance, labels and conditions of each effect |
| `magic_is_the_same` | Everything that depends on no setting |
| `costs_are_the_same` | Costs without a caster, the most expensive effects, what one learns; with 4 sets of settings |
| `casters_pay_the_same` | Costs for 8 casters, half of them the player, with 4 kinds of perks. Skill changed 13,996 costs |
| `resistances_let_the_same_through` | 4 people with 4 sets of settings. 28,556 effects were weakened |
| `strength_changes_the_same_way` | 5 factors, with one hand and with both |
| `difficulty_changes_the_same_effects` | All 7 difficulties |
| `real_texts_are_the_same`, `made_up_texts_are_the_same` | 211 and 1,429 different texts, each also with 3 other strengths |
| `enchantments_fit_the_same_objects` | Six kinds of objects |
| `perks_cast_the_same_spells` | All perks of the owner at all ranks: 55 abilities |
| `the_same_effects_are_equal` | 24,319 pairs of effects with the same base |
| `made_up_magic_has_all_kinds` | That the made-up plugin has what the others rely on |

Tests in the crate need nothing: 7.

**Planted errors:** 68 different ones, one at a time. 66 were found by the tests above. The other two:

- The flag for resistances in percent was looked at where none can have it. That code is gone.
- The kind of a resistance was not tested, as none of the plugins changes it. `resistances_that_a_plugin_made_something_else_are_in_percent` tests it now, without the game.

### What the game has to do without in the test

Numbers of forms are looked up in a list of the test. Forms that magic does not need, such as quests in conditions, are labels with the right number. `VMAD` is left out, as there is no machine for scripts. Perks are asked about costs only.

## Decisions

- **An enum (`Source`) and not a trait** for the four records: the original has virtual functions, but the set is closed.
- **`Caster` is a trait**, as people do not exist yet. It gives a skill within its limits, and lets perks change a cost. `ActorValueInfo::ClampActorValue` is not ported: the test calls the game's.
- **An effect looks up its actor values once**, when `MagicItem` is made, and so does the value that some archetypes have if the effect names none (`EffectSetting::InitItemImpl`).
- **No text around numbers.** The original can put one before and after each, but both callers pass none.
- **Flags 18 and 25 of an effect are not among `EffectFlags`**: the game sets them itself, from the archetype (bound weapons) and from the projectile.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| An effect that does damage and works with something that is no kind of damage | Reads the resistance from the memory of that other form | Has no resistance of its own | Mods with such an effect. The owner has none | None: the game's answer is not defined |

## Ledger

`cargo xtask mark` with 86 `ported`, 125 `generated` and 3 `dropped` functions, all in `shared-magic`. 323 of its rows are still `todo`.

**Bulk rules** for `shared-magic`, to go into DECISIONS.md. All four are `generated`:

- 48 destructors. 50 random ones of all 60 were read. Those that hand models back to the queue for loading, and those of scrolls and dual casting, stay `todo`.
- 26 functions that set up or free globals: factories, lists, singletons. All were read.
- 21 members of lists, sets and strings. All were read.
- 30 members of factories: the type, its name, and making an empty form. All were read.

Not marked, as the rows belong to others, but ported and compared here:

| Function | Rust |
|---|---|
| `Actor::CheckResistance` 0x140e11940, without what somebody wears | `magic::resistance::MagicItem::part_let_through` |
| `MagicUtilities::GetSpellResistance` 0x140c73c50 | `magic::item::MagicItem::new` |
| `ActiveEffect::Adjust` 0x140c4e780, without the choice of hostile effects only | `magic::strength::Strength::scaled` |
| The part for the difficulty of `ActiveEffect::AdjustForPerks` 0x140c4e860 | `magic::strength::Strength::for_player` |
| `ApplyPerkVisitor` 0x140572ee0, for abilities | `magic::item::abilities` |

## Not done or not tested

- **Dual casting (`DUAL`)**: there is no type for its records, so projectile, explosion, shader, art and impacts for both hands are `todo`.
- **Ingredients**: what the player has learned about them, and its saving. The owner has one ingredient, which is not used.
- **Scrolls (`SCRL`)** have no type either.
- **Magic that is made while the game runs** (`AddEffect`, `RemoveEffect`, `Copy`, `SetMagnitude`) and its saving. Of `AddEffect`, the limit for the effect that counts usage is in `MagicItem::new`.
- Loading of models before magic is used, names of nodes, texts for why one cannot cast, and lists of all effects (`EffectSettingCollection`).
- `MagicItem::HasScript`: it wants scripts of older games.
- Records with numbers that have no meaning as a kind, casting or delivery. They are `None` here.

## Slices that should follow

1. **Effects at work** (`game/magic`, `ActiveEffect` and its kinds), once people have actor values: `Nature`, `Strength` and `part_let_through` are made for it.
2. **Limits of actor values** (`ClampActorValue`), which `Caster` wants.
3. **`DUAL` records**, a small one in `f4-forms`.
4. `truncated` exists in `f4-script` and in `magic.rs`. It could move to `f4-core`.
