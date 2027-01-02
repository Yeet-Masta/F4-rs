# 2-inventory: what people and containers have

Needs `2-weapons-made`, which was not in `main` and whose pull request still said `WIP:` when this was written. Its branch is merged into this one: `Particulars::assembly` is its `Assembly`, and `Dice` its `Assembler`.

Dependencies: none that is new to the workspace. `f4-gameplay` uses `bitflags` and `f4-core` now, and `f4-oracle` uses `f4-gameplay` in tests. So `Cargo.lock` and the `Cargo.toml` of both changed, which the brief does not name.

The test is a folder, `crates/f4-oracle/tests/inventories/`, as one file would have 2,000 lines.

## Result

| What | How it was compared | Result |
|---|---|---|
| When things are alike, for stacks and for menus | With the game: 300 seeds with 40 pairs each, which mostly differ in one thing | The same |
| Adding, taking, putting on and taking off, fixing, favorites, poison, enchantments, torches, removing by a condition | With the game's own list: 300 seeds with 40 deeds each, and the whole list after each deed | The same stacks in the same order |
| Things that are to be put on again | 200 lists | The same |
| Giving, taking, stealing, selling, throwing away, dropping, picking up, between two of whom each is a container or somebody | With `AddInventoryItem` and `RemoveItem`: 300 seeds with 25 deeds each | The same stacks, and the same events in the same order |
| The first look, and filling again | With `InitInventoryIfRequired` and `ResetInventory`, for containers and people with outfits: 300 seeds with a first look and three refills each | The same, and the same leveled lists are asked in the same order |
| Weight, price, health | All 7,259 things that the last records of the seven official plugins let one carry (those that a later plugin changes count twice), with other settings, also in survival | The same bits |
| Weight, price, shots and labels of whole inventories | 300 inventories of the owner's things | The same bits |
| What merchants trade | All lists with three labels and two components, all eight kinds of merchants, 128 goods | The same |
| When places are filled again | 10,000 cases | The same |
| All containers and people of the plugins | 4,993 of them, filled by the dice of the port | All that a record names is there. 12,074 stacks are from leveled lists, and 8,796 have parts |

The two tests with random deeds, that of what is alike and that of filling also ran five times with up to 3,000 seeds each in debug.

In these tests, somebody is a reference of the game that says that it is an actor. Chance is replaced, so that both get the same: `2-weapons-made` and the tests of records compare parts and leveled lists. What takes things off somebody, what puts them into the world, scripts and menus are replaced too, and write down what they are asked.

## Where things are

- **`inventory::Inventory`** is a list of kinds (`Held`), each with its stacks. Who it belongs to is not in it. Nothing holds inventories yet: `Engine` needs a `SecondaryMap<ReferenceKey, Inventory>`, and that file is not in this brief.
- **`stack`**: `Stack`, `Marks` with the bits of saves, `Particulars` with what makes things differ, and when they join.
- **`moving`**: `receive`, `hand_over`, `discard`, `drop`, `pay`. What others have to hear of is a list of `Event`s.
- **`filling`**: `first_look`, `refill`, and `Refilling` for when a place or a merchant is due.
- **`worth`**: weight, price, shots, labels.
- **`trade`**: what a merchant trades, when, and what they offer.

## What comes in from outside

| What | As |
|---|---|
| Parts and leveled lists | The trait `Supply`. `Dice` does it with what is there |
| What perks make of a weight | `perceived` in `Inventory::weight` |
| What magic costs, and what a merchant makes of a price | Functions in `PriceRules`. `f4_gameplay::magic` is in `main` now and has the first, `f4_core::formulas::trade` the second |
| Level, owner and kind of whoever has the things | `Holder` |
| Whether the place and the conditions of a merchant are right | The caller of `trade::is_open` |
| Lists that the parts of a robot add | `Source::lists_of_parts` |
| Putting dropped things into the world, and whose they are there | The caller of `drop`. They belong to the base of whoever drops them if they have no owner, the cell has one, and it is the player or an actor who does not own the cell. Then `Dropped::announce` |

## What a save has to fill

`f4_save::inventory::Stack` has the same three things: `count`, `flags` are `Marks`, and `extra` are `Particulars`. Kinds that `notes/2-extra-data.md` has no place for: 28 is `origin` (the first of its two references), 53 `assembly`, 136 `aliases`, 149 `given_for`, 159 `unique`, 160 (the second bit) `is_known`, 201 `part_rank`, 47 `scale`. 32 is `lent_by` and never saved.

## Decisions, with reasons

- **Events are for scripts and statistics.** The original also tells menus of each stack. They can look at the inventory of whoever an event names.
- **The original tells of things with parts one by one, and each time says how many came in all.** Scripts can see that, so it is locked.
- **A number is enough for a single thing that was in the world** (`Particulars::origin`). Whoever has it now is in the event, and the original notes that at the reference and not at the item.
- **What is not filled at once has no owners.** See `first_look`. The original only looks for them where leveled lists are.
- **`TESNPC` and its death items in the decompiled `InitLeveledItems` are a wrong name**: the type is that of weapons, and the field their list of ammunition. So are the labels in `InitInventoryIfRequired`: they are templates. The game decided both.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Somebody puts on a part of a stack that cannot be taken off | Both halves share their extra data from then on: poison, a name or a favorite of one is that of the other too | They are apart | Nobody who did not see the mistake | `the_game_confuses_halves_of_a_stack`, and `halves_of_a_stack_are_changed_apart` beside the code |
| The same, if nobody says which things are meant | The other half has no extra data, and reading it crashes | It keeps what it has | Nobody | `the_same_deeds_lead_to_the_same_stacks` leaves it out |
| Somebody takes something that looks like a favorite of theirs | What looks the same in the container becomes a favorite too, but it is in no menu | It does not | Nobody | `the_game_makes_favorites_of_others` |
| A container says how whole things from a leveled list are | Only the one thing is that has the same place among those drawn as the list has in the container. If there are fewer, the game writes behind them in memory | All are | Mods that say so | `all_from_a_list_are_as_whole_as_the_container_says` |

Found and not changed:

- **Of more than 65,535 things that move at once, only the rest after dividing by 65,536 arrives.** 70,000 caps become 4,464. That is a clear bug, but "feel", so the owner has to agree.
- If a stack that is worn goes and another one looks the same, and then a second stack goes, the game takes that second one off: `the_wrong_stack_is_taken_off_in_both`.
- Things from different leveled lists or outfits lie in one stack, and only the first list is known. So a list can count as missing and be drawn again.
- If all in a container is filled again, things lose the owners that the record gives them.
- A weapon whose list of ammunition leads back to it never ends, here as in the original. No plugin of the owner has one.

## Not tested

- The player. What the game does only for them was read in the C++ and has plain tests: things that they own lose that note when they come back, leveled lists are forgotten, and companions borrow. What menus, books and the list of found junk do with new things is not here.
- Names in quests (`aliases`, `origin`), and so what keeps a container from being filled completely: only with made-up forms and without the game.
- What is worn while an actor of the game has it on: the marks are compared, and putting on is another task.
- `Offer`, the days of merchants and `is_open`: plain tests.
- Weight and price of things with parts: `2-weapons-made` compares the weapon and armor behind them.
- Saves, the running game, plugins of mods, and the owner's creations.

## Found in files of others

- `f4_world::item::Item::set_health` keeps a health that is no number. The game takes it as whole.
- `f4_gameplay::magic` has a private `truncated` that is the same as `to_whole` in `worth.rs`, and `lowest_bytes` is in `f4_forms::draw`, `f4_forms::instance::change` and `worth.rs`. They came from tasks that ran at once. One of each in `f4-core` is enough.

## Not done, of the functions that were looked at

These stay `todo`, as only a part is here:

- `AddInventoryItem`, `RemoveItem`, `RemoveInventoryRef`, `AddObjecttoContainer`: the player, their menus, holotapes, power armor and whoever had the thing as a target.
- `ResetInventory`, `InitInventoryIfRequired`: things that somebody dropped, processes and power armor.
- `AddCalcedObjectToInventoryFunctor`: how good loose parts from leveled lists are. `Assembler` has that number, but not for others.
- `CreateBarterContainer`, `FillBarterContainer`: finding the containers and what lies in a shop. `GetWeightInContainer`: what people can carry at most.
- `CheckShouldReset` is done. Going through a cell and filling its containers again (`HandleExpiredReferences`) is not.
- `BGSInventoryInterface`: numbers that menus have for things. Here, a kind and the place of a stack are enough.
- Loading and saving, and `RemoveQuestAlias`.

## Planted errors

32 were planted, one at a time, and the tests against the game ran for each. 29 were found at once. Of the three others, two showed what the tests did not do: a stack that is worn and goes before another one, and an entry with none of something. Both are tested now, and the errors are found. The third changed nothing that one can see, and the code is shorter since. Two outfits that were the same in the test hid an error in their order; they differ now, and it is found.

## Slices that should follow

1. **`Engine` gets inventories**, and somebody fills them when a cell is loaded and when it is due.
2. **Putting on and taking off** (`ActorEquipManager`), which answers `Event::TakenOff` and sets the marks.
3. **Scripts:** `AddItem`, `RemoveItem`, `GetItemCount` and the events of containers.
4. **Merchants in the world:** their faction, place and containers, and the price with charisma.
5. **Saves** of inventories.

## Ledger

By `cargo xtask mark -`, with tabs between the columns. Besides these, 12 members of containers are `crate std`, and 6 constructors and destructors `generated`.

```text
ported	f4_gameplay::inventory::Inventory::add crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401ab3b0 0x1401ab460 0x1401ad640
ported	f4_gameplay::inventory::Inventory::count crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401abb40 0x1403fb480
ported	f4_gameplay::inventory::Inventory::get crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401abc40 0x1403fdf20 0x1403fdf70
ported	f4_gameplay::inventory::Inventory::remove crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401abfb0 0x1401a7af0 0x1401ad570 0x1401a8180
ported	f4_gameplay::inventory::Inventory::remove_where crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401ac0a0 0x1401ac270 0x1401ac290 0x1401adec0 0x1401adee0
ported	f4_gameplay::inventory::Inventory::put_on crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a6fd0
ported	f4_gameplay::inventory::Inventory::set_fixed crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401abde0 0x1401a6e90 0x1401a8130 0x1401a8050
ported	f4_gameplay::inventory::Inventory::take_all_off crates/f4-oracle/tests/inventories/things.rs::things_move_the_same	0x1403fe600 0x140424370 0x1401a8110
ported	f4_gameplay::inventory::Inventory::take_to_wear_again crates/f4-oracle/tests/inventories/main.rs::the_same_things_are_put_on_again	0x1401abe70
ported	f4_gameplay::inventory::Inventory::set_favorite crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a7210 0x1401aaf10
ported	f4_gameplay::inventory::Inventory::poison crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a76f0 0x1401ac6c0 0x1401aaf20
ported	f4_gameplay::inventory::Inventory::enchant crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a77e0 0x1401ac760 0x1401aaef0
ported	f4_gameplay::inventory::Inventory::set_torch_time crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401ac2d0 0x1401b11f0
ported	f4_gameplay::inventory::Inventory::change_torch_time crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401ac3e0 0x1401b10e0
ported	f4_gameplay::inventory::Held::count crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a61d0
ported	f4_gameplay::inventory::Held::used_slots crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a6c60
ported	f4_gameplay::inventory::Held::favorite_key crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a7190
ported	f4_gameplay::inventory::stack::join crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a7ca0
ported	f4_gameplay::inventory::stack::take_out crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a78d0 0x1401a8580 0x1401aae60 0x1401a8060
ported	f4_gameplay::inventory::stack::split_one crates/f4-oracle/tests/inventories/main.rs::the_same_deeds_lead_to_the_same_stacks	0x1401a8630 0x1401a84b0 0x1401aa510 0x1401a80b0 0x1401a7f80
ported	f4_gameplay::inventory::stack::Stack::can_join crates/f4-oracle/tests/inventories/main.rs::the_same_things_are_alike	0x1401a5900
ported	f4_gameplay::inventory::stack::Stack::looks_like crates/f4-oracle/tests/inventories/things.rs::things_move_the_same	0x1401a5940
ported	f4_gameplay::inventory::stack::Particulars::can_join crates/f4-oracle/tests/inventories/main.rs::the_same_things_are_alike	0x1400828b0 0x1400a2310
ported	f4_gameplay::inventory::stack::Particulars::looks_like crates/f4-oracle/tests/inventories/main.rs::the_same_things_are_alike	0x1400828d0 0x1400a2330
ported	f4_gameplay::inventory::stack::Particulars::is_alike crates/f4-oracle/tests/inventories/main.rs::the_same_things_are_alike	0x140082770
ported	f4_gameplay::inventory::stack::has_same_parts crates/f4-oracle/tests/inventories/main.rs::the_same_things_are_alike	0x14003dbe0 0x14003dc10 0x14003e6f0 0x14003e7f0 0x140040aa0 0x1400413d0 0x140040c30
ported	f4_gameplay::inventory::stack::QuestAlias::is_needed crates/f4-gameplay/src/inventory/worth.rs::what_a_quest_needs_weighs_nothing	0x1400c0110
ported	f4_gameplay::inventory::moving::Inventory::next_number crates/f4-oracle/tests/inventories/things.rs::things_move_the_same	0x1403fb740
ported	f4_gameplay::inventory::moving::Inventory::pay crates/f4-gameplay/src/inventory/moving.rs::one_cannot_pay_more_than_one_has	0x1403fa9c0
ported	f4_gameplay::inventory::filling::Inventory::add_contents crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x1401ab350 0x1401ad9c0 0x14040a370 0x1403fc990
ported	f4_gameplay::inventory::filling::Inventory::add_leveled crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x1403fd150
ported	f4_gameplay::inventory::filling::Inventory::has_from_list crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x140401180 0x140421930
ported	f4_gameplay::inventory::filling::Inventory::add_outfit crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x140400c00
ported	f4_gameplay::inventory::filling::Inventory::add_missing crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x140417000
ported	f4_gameplay::inventory::filling::Inventory::give_to_owners crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x1403fdc80
ported	f4_gameplay::inventory::filling::Inventory::remove_outfits crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x1403fac60 0x140417af0
ported	f4_gameplay::inventory::filling::own crates/f4-oracle/tests/inventories/things.rs::containers_are_filled_the_same	0x14007ec90
ported	f4_gameplay::inventory::filling::Refilling::is_due crates/f4-oracle/tests/inventories/worth.rs::places_are_filled_again_at_the_same_time	0x1403bc4e0 0x1403bc440
ported	f4_gameplay::inventory::worth::Carried::weight crates/f4-oracle/tests/inventories/worth.rs::things_weigh_and_cost_the_same	0x14016a290
ported	f4_gameplay::inventory::worth::Carried::full_health crates/f4-oracle/tests/inventories/worth.rs::things_weigh_and_cost_the_same	0x14015acb0
ported	f4_gameplay::inventory::worth::price crates/f4-oracle/tests/inventories/worth.rs::things_weigh_and_cost_the_same	0x1401a8830 0x1401505a0 0x140150610
ported	f4_gameplay::inventory::worth::Held::price crates/f4-oracle/tests/inventories/worth.rs::inventories_add_up_to_the_same	0x1401a74f0
ported	f4_gameplay::inventory::worth::Inventory::price crates/f4-oracle/tests/inventories/worth.rs::inventories_add_up_to_the_same	0x1403fe140
ported	f4_gameplay::inventory::worth::Held::weight crates/f4-oracle/tests/inventories/worth.rs::inventories_add_up_to_the_same	0x140427d40 0x14042a050
ported	f4_gameplay::inventory::worth::Inventory::weight crates/f4-oracle/tests/inventories/worth.rs::inventories_add_up_to_the_same	0x1401ac960 0x1401ab250 0x140427e30
ported	f4_gameplay::inventory::worth::Held::shots crates/f4-oracle/tests/inventories/worth.rs::inventories_add_up_to_the_same	0x14030d110 0x14030db60
ported	f4_gameplay::inventory::worth::Inventory::count_with_label crates/f4-oracle/tests/inventories/worth.rs::inventories_add_up_to_the_same	0x1403ffea0 0x1404284d0
ported	f4_gameplay::inventory::trade::will_trade crates/f4-oracle/tests/inventories/worth.rs::merchants_trade_the_same	0x140d7ee00 0x140dd9570 0x140dd9880
```
