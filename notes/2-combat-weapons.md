# 2-combat-weapons: choosing a weapon (slice 39)

No new dependency. Shared types are not changed.

The code is `crates/f4-ai/src/combat/weapons.rs` with its folder. The test is `crates/f4-oracle/tests/combat_weapons.rs`, with its parts in the folder beside it, and runs with `--test combat_weapons`. Shots that are thrown back have a test in `crates/f4-oracle/tests/projectiles/thrown_back.rs`.

## What is there

**`Weapons`** is what somebody in a fight knows of everything that they could use. It holds an **`Item`** for each thing and each place in which they can hold it: a knife that fits into either hand is there twice.

- `prepare` looks at everything at the beginning of a fight. `update` is for each frame. Once a second it rates all items anew and chooses. `take_stock_soon`, `choose_soon` and `start_over` let it do so earlier.
- It chooses two sets. `wanted` is the best for any distance, and `current` the best for where the target is. `ranges` says at which distance somebody wants to be because of that.
- `can_equip`, `equip` and `can_change` say when they may take something else into their hands, and note that they did.
- `strongest`, `best_score`, `damage_per_second`, `score_of` and `could_hold` answer what others ask: whether to flee, or whether a weapon on the ground is better.

| Module | What |
|---|---|
| `choose` | Ranks everything, fills both sets in the order of the original, and says what somebody can pay for |
| `stock` | Finds out what somebody has, and makes items of it |
| `item` | One item: its category, its kind, how far it reaches, whether it is busy |
| `rating` | Attacks and shots in a second, ranges, and the score of a weapon |
| `slots` | Which places a slot takes, and which of them have to be healthy |
| `magic` | The 4 things that can have magic in them and the 16 ways to use it, as far as the choice needs them |
| `save` | Everything in saves |
| `wielder` | The trait `Wielder`, by which all of it asks about somebody |

### What `Wielder` needs from others

Nothing calls `Weapons` yet.

| What | Who has it later |
|---|---|
| `appraise`, `should_cast`, `price`, `knows_enough`, `lasts_for_good`: what magic is worth, when it is time for it, and what it is paid from | Slice 40. The original's rows for that stay `todo`, see below |
| `lay_down`: ends what goes on with an item. Only magic that heals does something there | Slice 40 |
| `situation`: distances, and factors that follow from a fighter. The formulas are in `combat::formulas::ranges`, and the documentation of each field names the one that it needs | Whoever makes a fighter of an actor (45) |
| `predicted_damage`, `damage_per_second` | Hits (slice 36 and the one for hits) |
| `stacks`, `weapon`, `held_in`, `can_use`, `is_shield`, `slots` | Inventories, equipment and races |
| `new_key`, `drop_key` | The owner of the `KeptKey`s of a fight |
| `Holdings`, for saves: which stack has which parts | Inventories |

An item is a `Thing::Kept` of `combat::controller`, as that is how saves name it. Whoever owns the things of a fighter passes the four calls about items on: `class`, `create`, `save_item`, `load_item`.

**Two things are missing in `f4-forms`**, whose types I may not change:

- `EquipSlot` does not keep the second bit of its flags: that a slot can do without what it is made of, as `BothHandsOptional`. So `Wielder::optional_slots` lists them.
- All lights have the same slot in the game, whatever their record says. The program knows it, and so `Wielder::slot_of` has to.

## Proof

Three tests in `combat_weapons` and one in `projectiles`. They need the profiles `exe` and `plugins`. Ten tests in the crate need nothing.

| Test | What it compares |
|---|---|
| `both_choose_the_same_at_the_same_moment` | 1,000 random fights, 5,000 in release, of up to 15 moments. Both sides have the same things of the owner's plugins, often with made-up parts, and made-up staffs, bows, daggers, spells and potions. After each step everything that a save has is the same bit for bit: items, slots, scores, their order, both sets, all distances. So is every answer that others can ask for. Each side goes on with what the other one saved, also in an older version, and both read saves with things that do not exist any more |
| `all_weapons_are_as_fast_and_reach_as_far` | Every weapon of the plugins, also with parts: attacks and shots in a second, and its range with three kinds of bullets. Every slot: which places it takes. The range of all made-up magic |
| `all_magic_has_the_same_class_and_category` | All 64 kinds of magic: their number in saves, and what they are good for at any duration |
| `they_throw_back_the_same` | 4,000 shots, 40,000 in release, at somebody with and without the perk, with any health and chance: whether the shot goes back, whom and where it hits, and who counts as the shooter from then on |

The game's own functions run for everything in `CombatInventory` and `CombatInventoryItem`. Answers about the rest of the game come from stand-ins that follow from a random seed, so that both sides get the same.

**What the tests found** that reading did not: fists need a label to block and all other weapons do not (it was the other way around); the best distance is limited by the greatest range and not the least; a projectile's explosion counts only with the flag for it; a staff takes only magic that is made for staffs; and a potion takes one slot in a fight, whatever its own is.

**Planted errors:** 112, one at a time, 101 in the choice of weapons and 11 in shots that are thrown back. 104 were found at once. For seven of the other eight the test got better: two spells that are paid from the same value, staffs of which there are two, healing before protecting, staffs with the wrong magic, thrown weapons that explode at once, daggers that cannot be helped by the second hand, and spells, which nobody throws back. One is still missed: of two things whose scores are less than 0.0001 apart, the one that stands first wins. Both are as good.

## Not tested

- **With a real fighter.** Every answer about somebody is made up, as there are no actors in fights yet.
- **Scrolls.** The game has none, so their row is `untested:`.
- **Numbers that are not numbers.** Some made-up settings give them. The test leaves these settings for bows at what they are.
- **Which of two things comes first that are the same in everything**, such as a weapon that is also what the race has for fists. The original sorts in a way that does not keep the order.
- **The speed**, which nobody measured. It allocates lists for each choice, once a second for each fighter.

## Decisions

- **One struct with enums for the kinds of items**, not a trait with 70 classes: the set is closed, and saves name each by a number.
- **Somebody is asked through a trait**, as most of what the choice needs belongs to slices that are not there yet. Everything that is only a number for one moment comes in one plain struct, `Situation`.
- **What has parts is known by a number for the parts** (`Object::parts`), as an inventory has them by stack and the original by address. The order between equals follows from that number.
- **Lists are plain `Vec`s in the order of the original.** A fighter has some dozens of things.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Magic that has a price, but nothing that it is paid from | Takes the price from whatever somebody chose before, and crashes if there is nothing | Is free | Nobody: the game has no such magic | None: there is nothing to compare |
| A save of somebody who holds magic that does not exist any more, after a mod is gone | Crashes | Is written | Who removes a mod in the middle of a fight | None: there is nothing to compare |
| Bullets and weapons in the save of a fight that do not exist any more | Keeps empty places for them until somebody looks at their things again | Leaves them out | Nobody | `both_choose_the_same_at_the_same_moment` in `crates/f4-oracle/tests/combat_weapons/whole.rs` |

For "Found, and not changed yet":

| What | Why it waits |
|---|---|
| Whoever fights forgets what they can throw when a save is loaded, as it has no bullets and counts as broken. They find it again once something in their inventory changes | Enemies throw fewer grenades after loading. A fix is one line, `Item::is_whole` |
| A weapon to throw that has bullets in its record is never used | Mods only. The game has none |

## For others

- **`Projectile`, slices 52 and 53:** some records name an explosion without the flag for it (`Projectile::EXPLODES`), such as `000B45EB`. The original forgets that explosion when it loads the record. `Design::new` in `crates/f4-gameplay/src/projectile.rs` keeps it, so such a shot may have a charge that it should not have. I did not check what comes of it.
- **Shots that are thrown back** have to come from a weapon in the original. Here it is enough that they come from no spell. A trap without a weapon could differ.

## The ledger

303 rows are marked with `cargo xtask mark -`: 272 `ported`, 31 `dropped`. They stand in `ledger/game-ai.csv`, and one in `ledger/shared-tesforms.csv`.

These belong to the same classes and stay `todo`:

| Rows | What | Slice |
|---|---|---|
| `0x1410500a0` `0x1410504f0` `0x1410508b0` | From what magic is paid, and which magic is in an item | 40 |
| `0x141076240` `0x141076470` `0x1410765e0` `0x14107bd90` `0x14107c260` `0x14107c370` `0x14107c3d0` `0x14107c6f0` `0x141083b60` | Whether it is time for magic, who casts it, and the end of healing | 40 |
| `0x141106180` | What an item counts as in a place. `Item::role_in` does it, once there are behaviors | 46 |

These are ported here as well, as the choice needs them, but are rows of other slices. Whoever has these slices can mark them:

| Row | Function | Proof |
|---|---|---|
| `0x14065f340` | `f4_ai::combat::weapons::rating::AttackRates::attacks` | `all_weapons_are_as_fast_and_reach_as_far` |
| `0x14065f920` | `f4_ai::combat::weapons::rating::Rating::of_weapon`, which gets the damage | `both_choose_the_same_at_the_same_moment` |
| `0x1410b7a30` | `f4_ai::combat::weapons::rating::UseRanges::of_weapon` and `of_spell` | `all_weapons_are_as_fast_and_reach_as_far` |

## What should follow

Slice 40 (magic and potions) fills the part of `Wielder` about magic. Then 46, whose behaviors take out what `current` says with `can_equip` and `equip`.
