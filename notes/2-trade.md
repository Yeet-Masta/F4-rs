# 2-trade: merchants, what they offer, and what a deal does

No new dependency. It begins at `claude/2-train15`.

## Result

| Module | What |
|---|---|
| `factions::vendors` | Who sells for which faction now (`Selling`, `sells_now`), what a faction trades (`trades`, `Ware::find`), and when its containers get new things (`Restocking`). This is the one that stays; the copy in `inventory::trade` is gone, and both tests ask this one |
| `inventory::trade::offer` | `containers`, `surroundings` and `display` say where the things of a merchant are. `Offer` is the list, where `lent_by` says who really has each stack |
| `inventory::trade::prices` | `Prices::of` in both directions, with charisma and perks. `Offer::price` has one more rule, for what lies in the shop |
| `inventory::trade::deals` | `Shop` with `buy`, `sell`, `pay`, `receive` and `invest` on inventories. Events for scripts come out of `Exchange` |
| `inventory::trade::opening` | `open` for everybody, `open_by_command` for the console, and `Actor.ShowBarterMenu` in `add_to` |
| `menus::container::colors` | What both menus with two lists color. `colored()` of each menu gives it to who draws |

What the player invests does not change prices. It only gives the merchant more caps when their containers are filled again.

## Proof

`crates/f4-oracle/tests/merchants/`, 3 seconds in debug; `F4_ALL_MERCHANTS=1` makes 20 times as many shops and asks about every thing of the owner, 14 seconds. Both were run.

| Test | What is compared | Default | Also run |
|---|---|---|---|
| `offers_and_deals_are_the_same` | `CreateBarterContainer` with `FillBarterContainer`, prices of each stack in both directions, buying, selling, paying, investing, getting caps, and the events. After each deed, everybody's whole inventory | 150 shops with 4 visits | 3,000 |
| `a_basket_changes_hands` | A whole `Basket` with its `Deed`s | 150 | 3,000 |
| `the_same_faction_is_found` | `CalculateCurrentVendorFaction` and `CalculateOffersServices` | 300 people with 20 steps | 6,000 |
| `the_owners_merchants_trade_the_same` | The 121 factions of the owner that sell: open at each half hour, and what they trade | 269 things | all: 2,244,429 questions |
| `the_same_people_trade` | `OpenBarterMenu`, its command and its function for scripts | 18 cases | |
| `saves_keep_what_is_invested` | Loading and saving `ExtraInvestedGold` | 4 numbers | |
| `losses::*` | What the original loses, and that the port does not | 4 cases | |
| `merchants_colors.rs` | The constructors of both menus and of the box for numbers, and the destructor: which parts get which color | | |
| `menu_people::barter` | That each of these parts is in the real movie, and that dark areas go and come back with the menu | 32 visits | |

Made up for both: whom a merchant is linked to, what lies near them, day and hour, what perks do, and whether conditions hold.

**Planted errors:** 21, one at a time. 19 were found by the tests with the game, one only by a test beside the code (the chest itself stands in the shop). One changed nothing: taking the last of several stacks that are the same, as there never are several.

## Not tested, or not done

- **No implementation of `barter::Host` in a crate that ships.** `f4-gameplay` and `f4-ui` do not know each other, so its place is `f4-game`, which is not in the brief. `perform` in `tests/merchants/main.rs` is its central function, and `a_basket_changes_hands` proves it. See "What others have to give".
- **The whole of `PlayerCharacter::PickUpObject`.** Only what it does to the inventory is compared (`AddReferenceItem`). If the cell of a shop has an owner, the original may take buying from the floor for theft; that was not looked into.
- **References that persist** keep their number as `origin`. This was read, not compared.
- **The player's own rules** of `AddInventoryItem` (things that they own lose that note): plain tests of `2-inventory` have them. In the tests with the game, the player is somebody with another number.
- **Finding what is near a merchant** (`EnumReferencesCloseToPointFromInterior` and its kin) is not ported. In rooms it goes through doors, up to the land outside.
- **The day on which a faction got new things** belongs into its part of a save (`0x40000000` of its changes). `Restocking::day` and `set_day` are ready for it.
- **The constructor of `ContainerMenuBase`** stays open: it also makes the scene for models and its lights.
- `GameColors` that change while a menu is open only count from the next opening.

## What others have to give

| For | What |
|---|---|
| `vendors::sells_now` | Conditions of the faction on the merchant, and `f4_ai::packages::places::Finder::is_person_at`, which takes the place and the radius as they come |
| `Selling::update` | `Member::factions` in its order, the seconds of play, and a `Selling` for each actor |
| `Shop` | Inventories of the player, the merchant and the containers; the chest is the first of `containers` if the faction has one |
| `Shop::lying` | What is within `surroundings`, by `display`. Containers among them go behind the others in `Shop::containers` |
| `Taken` | Taking a reference out of the world, or leaving `left` of it there |
| `Restocking::is_due` | `Inventory::refill` for each container, with what is invested in it, and `respawns` for whether all is new |
| `invest` | A number for each till, a message (`sInvestedInStore`), and `statistics::Event::InvestmentMade` |
| `barter::Host::colors`, `container::Host::colors` | New: the colors that are set |
| `opening::Counter` | Who talks for an intercom, open menus, and `Speaker::stop` |
| Quests | The original tells them of each kind that is traded (`AddPlayerAddItemEvent` with the kind 5), in both directions. No event for that exists yet. Trade gives no experience |

## Decisions

- **Losses are mended, prices are not.** The brief wants the first; prices are "feel", so the owner has to agree.
- **`Stocked` of the workbench** is used for who has what, rather than a second type like it.
- **A container is offered once**, even if it is the chest and linked as well.
- **Selling takes parts of stacks first.** The original takes as many as it wants from the first stacks.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The player buys what a merchant carries or what lies in the shop | One more of its kind is gone from the chest | Only what was bought goes. This row is there already, and now it is carried out | Whoever buys again | `the_game_loses_what_is_not_in_the_chest` |
| A container of the faction stands in the shop | It hides everything else, and its things can be paid for but never come | It is offered beside the rest | Mods only: no faction of `Fallout4.esm` owns a container near its shop | `a_container_in_the_shop_hides_all_else_in_the_game` |
| The player sells something that they bought from another merchant | It still counts as that one's. Whoever buys it back pays and gets nothing, and it is gone | One gets it | Who sells on what they bought | `the_game_forgets_who_has_what` |
| A chest is linked to the merchant as well | Its things are offered twice, and the second time one pays for nothing | They are offered once | Mods | `the_game_offers_a_container_twice` |
| The player buys some of several things that lie there | All of them go | The others stay | Mods | `what_is_not_bought_stays_on_the_floor` |
| The player sells some of several stacks that differ | As many go from the first ones | As many of each as one wants | Who sells parts of several entries of one kind | `as_many_of_each_stack_are_sold_as_one_wants` |
| Caps that lie in the shop pay the player | They count as paid, but do not come | The player gets them | Mods | `caps_on_the_floor_pay_as_well` |

Found and not changed:

- **A weapon or armor with parts that lies in a shop costs as much as one without them**, but one gets the parts. The owner has to agree to a change.
- A merchant who wears something offers it all the same if it is not the first stack of its kind.

## Ledger

`cargo xtask mark -` with:

```text
ported	f4_gameplay::factions::vendors::Selling::update crates/f4-oracle/tests/merchants/vendors.rs::the_same_faction_is_found	0x140d7ef90
ported	f4_gameplay::factions::vendors::sells_now crates/f4-oracle/tests/merchants/vendors.rs::the_same_faction_is_found	0x140dcd290
ported	f4_gameplay::factions::vendors::offers_services crates/f4-oracle/tests/merchants/vendors.rs::the_same_faction_is_found	0x140d96f20
ported	f4_gameplay::factions::vendors::trades crates/f4-oracle/tests/merchants/owners.rs::the_owners_merchants_trade_the_same	0x140d7ee00 0x140dd9570 0x140dd9880
ported	f4_gameplay::factions::vendors::Restocking::is_due crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x1405a5260
ported	f4_gameplay::inventory::trade::deals::Shop::offer crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x140119fe0
ported	f4_gameplay::inventory::trade::offer::display crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x14011a3e0
ported	f4_gameplay::inventory::trade::deals::Shop::invest crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x14009bb10 0x14009bae0
ported	f4_save::reference::ChangedReference crates/f4-oracle/tests/merchants/saves.rs::saves_keep_what_is_invested	0x1400c9150 0x1400c91a0
ported	f4_gameplay::inventory::trade::opening::open crates/f4-oracle/tests/merchants/vendors.rs::the_same_people_trade	0x140af9e70
ported	f4_gameplay::inventory::trade::opening::show_barter_menu crates/f4-oracle/tests/merchants/vendors.rs::the_same_people_trade	0x14138b680
ported	f4_gameplay::inventory::trade::opening::open_by_command crates/f4-oracle/tests/merchants/vendors.rs::the_same_people_trade	0x140500490
ported	f4_gameplay::inventory::trade::deals::Shop::buy crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x140afdcf0
ported	f4_gameplay::inventory::trade::deals::real_stack crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x140afd7b0 0x140afe490
ported	f4_gameplay::inventory::trade::deals::Shop::receive crates/f4-oracle/tests/merchants/main.rs::offers_and_deals_are_the_same	0x140b013b0
ported	f4_ui::menus::barter::menu::BarterMenu::open crates/f4-oracle/tests/merchants_colors.rs::the_same_parts_have_colors	0x140af9b70
ported	f4_ui::menus::barter::menu::BarterMenu::close crates/f4-oracle/tests/merchants_colors.rs::the_same_parts_have_colors	0x140af9d50
ported	f4_ui::menus::barter::menu::BarterMenu::set_hidden crates/f4-oracle/tests/menu_people/barter.rs::trade_goes_the_same	0x140afbe90
ported	f4_ui::menus::container::menu::ContainerMenu::open crates/f4-oracle/tests/merchants_colors.rs::the_same_parts_have_colors	0x141263750
ported	f4_ui::menus::container::colors::Part::paint crates/f4-oracle/tests/merchants_colors.rs::the_same_parts_have_colors	0x140b0c430
dropped	throws away the container with the offer, which is a value here	0x14011a350
dropped	asks whether something in the shop is offered already, which each is once	0x140120680
dropped	goes through the stacks of a thing, which is an iterator here	0x140b01200
dropped	looks into the form of a container that has no inventory yet; here everybody has one	0x140b004b0 0x140b00540
```

`SaveGame` and `LoadGame` of `ExtraInvestedGold` name `ChangedReference`, as `Extra` is made by a macro and the check does not find it. `TESObjectREFR::CopyInventoryList` and `SetItemOriginalReference` are behind `Offer` too, but their rows were not in the brief.

## Review against the rules

Read for the whole diff: `own-`, `err-`, `num-`, `type-`, `api-`, `coll-`, `name-`, `doc-`, `test-`, `unsafe-`, `pat-`, `anti-`. Repaired: `Shop::buy` and `receive` have to be used (`api-must-use`), as things would stay in the world otherwise, and looking for a stack copied every stack (`own-borrow-over-clone`).

Left aside: `coll-set-membership` in `containers`, which are a handful and keep their order; `pat-exhaustive-enum` for the places of a faction, as every kind but seven means that nobody is ever there.

## What should follow

1. **`barter::Host` in `f4-game`**, with what is near a merchant.
2. **The event for quests** when something is traded, stolen or picked up.
3. **Prices of things with parts in a shop**, if the owner wants them right.
