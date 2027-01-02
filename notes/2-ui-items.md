# 2-ui-items: items as a menu sees them, and the container (U5)

Most of slice 15 of `2-map-interface.md`. **New dependency inside the workspace:** `f4-ui` uses `f4-forms`, one line in its `Cargo.toml` and in `Cargo.lock`. `HANDOFF.md` has menus above forms already. No new package.

## Result

| Module of `f4_ui` | What it does |
|---|---|
| `items` | `Thing`: a stack with what a menu wants to know of it. `Object`: its form. `Judge`: the player, whose values and perks decide about numbers. `KnownForms`: the labels that decide, by the names of default objects |
| `items::figures` | Damage and resistance by kind: from the thing, its parts and its magic |
| `items::card` | `Writer`: the card, row by row, compared with what the player wears, and `Card::show`, which gives it to the movie |
| `items::list` | `List`: which stacks are one entry, which are shown, where a new one goes, and making only some entries anew. Each change comes back as an `Edit`, for the list of the movie |
| `items::order` | `SortBy`: the seven ways to sort, the next one for the button, and its text |
| `items::shown` | `Viewer`: the line of an entry. Name, count, how it is worn, pages, favorite, legendary, looked for, better than what is worn |
| `menus::container` | `ContainerMenu` and `kind`: the menu with all 17 functions that its movie calls, its buttons and messages |
| … `Access` | What each of the nine modes shows, and what a thief can take |
| … `Transfer` | Taking, storing, all at once, pockets, companions, power armor, planting a grenade. It says what happens as one `Deed` after the other |
| … `Line`, `View`, `Host` | What a line has besides; what the menu sees of the game for a moment; what it needs from the game |

All names that a movie calls or reads are those of the game.

## What others have to bring

Everything that is not there yet comes in through three traits and as plain data:

| What | How | Who |
|---|---|---|
| Damage, rate of fire, range, accuracy, armor, the strength of magic, perks | The trait `Judge` | Whoever joins menus and `f4-gameplay`. The formulas are in `f4-core` and `f4-gameplay` |
| Stacks with name, weight, price, where they are worn | `Thing`. `player.rs` of the test makes them from an `Inventory` in 30 lines | The same |
| Everything that changes the world: moving, sounds, scripts, statistics, crime | `Exchange::perform` with a `Deed` | The same. The documentation of each deed says what it has to do |
| Opening, the lid, the HUD, models, other menus, questions | The trait `Host` | The same, with the slices for models of items and for message boxes |

- **`Host::trade` gives the things and a way to change the game at the same time.** An engine can do that if it copies what somebody has before. Moving is rare, and a menu stands still meanwhile.
- **How the menu is opened** comes from `Host::opening`, not with the message: a `Payload` cannot have a reference, a mode and whether the lid moves. The one for picking locks does it in the same way.
- **The answer to "Take everything?"** comes back as a message of the kind `Custom` with `Payload::Bool`.
- **What changed in an inventory** comes from `Host::take_changes`, once a message `InventoryUpdate` says that something did. When the player's clothes change, drawing them anew belongs to the game too.

## Proof

`crates/f4-oracle/tests/item_cards`, C1. The game reads the owner's plugins and makes inventories with its own functions. Scaleform is replaced with a list of values. What values and perks of the player make of a thing is replaced with numbers that depend on the thing, on both sides.

| Test | What is equal |
|---|---|
| `cards_say_the_same` | The cards of 6,183 things with 27,604 rows: names, numbers, differences, marks, components, effects |
| `lists_have_the_same_entries` | 4,074 entries in 400 containers: what is shown in all nine modes, which stacks are one, the order, and each change, also when only some things changed |
| `lines_show_the_same` | 250 lists with all that the movie gets for each entry. 229 are better than what is worn, 77 stolen, 30 are grenades to plant |
| `the_button_for_sorting_goes_on_the_same` | All ways to sort on all pages, with the texts |
| `things_move_with_the_same_deeds` | 1,500 transfers with 26 kinds of deeds, in the same order with the same numbers. 30,000 were run once |
| `the_menu_tells_its_movie_the_same` | 200 visits with 25 steps of 21 kinds: calls, buttons, answers, changes. After each step the movies have the same in them, were told the same, and the deeds are the same. 3,000 visits were run once |
| `the_movie_can_call_the_same` | The names of the functions |
| `the_game_looks_at_the_wrong_stack` | Three things that ours does in another way, see below |

With `F4_ALL_ITEMS` set, the two about moving and the menu make up twenty times as many situations. 17 tests in `f4-ui` run without the game.

**Planted errors:** still running; the result comes here.

**What reading alone had wrong**, and the tests corrected: the place among entries that compare the same; that whoever gets a thing has to carry it, not who has it; that entries put together have their stacks in order; that somebody who carries too much already has room for a very great number; that storing junk makes both lists anew; that the title of somebody without a name is empty; that the number for the button to take everything counts a list that is not made anew yet; and that only what a companion puts on makes them choose their clothes anew.

## Where ours differs

Rows for `CHANGES.md`:

| What | Original | Ours | Why |
|---|---|---|---|
| How much armor stops, if somebody has several of a kind | Each card and comparison uses the condition of the first stack of the kind | Its own condition | A mistake: a worn piece and a good one had the same number |
| A weapon that is held only in another place than the first (a grenade) | Compared as if it had no parts, weight and price | With itself as it is | The original looks for a stack with the number -1 |
| Sorting by weight | What the player carries without effort counts for the second thing only if the first kind has a stack with the same number | Always | A mistake, and the order was not the same both ways around |

Kept, although they look like mistakes:

- The usual damage or resistance counts once more if a part adds some of the same kind.
- The row about a legendary part has the number of the row before it. The movie does not show it.
- After a partial change, other entries keep their mark for being better and their card.
- Giving something back while stealing counts as stolen in the statistics.
- Whether a thing in a container is the player's own depends on the first stack of its kind that belongs to anybody.
- A companion who carries too much already gets everything, if the movie lets the player give it. It does not.

## Not tested

- **No real movie yet.** The next test should let the game's `ContainerMenu.swf` run on both sides, with the player of `scaleform/objects.rs`.
- `Judge` with the real formulas, and `Exchange` and `Host` with the real world. They are traits without an implementation outside of tests.
- `Exchange::shares_quest`: no quest runs in the test, so that things of quests never go into a container there.
- `ContainerMenu::close`, the flags and the place of the menu, and when it takes buttons, were read in the code. The first two are only called or compared in parts.
- `Mode::for_container` has a test by hand only.
- What `HandleRemoveItemFromContainer` of each form does. The game's own ran in the test, and it is part of moving things in the world.

## What is left of the slice

| Rows | For |
|---|---|
| `ItemChangeComparator`, `ItemSorter`, `GetInventoryDisplayDamageHelper` and their copies | The list of a container in the HUD (slice 14), which sorts in its own way |
| `GetItemHPGain`, `SetQuickkeyIndex` | The Pip-Boy (slice 19) and favorites |
| `AddTempDroppedItems`, `AddTempFusionCore`, `RemoveTempItems`, `RemovePowerArmorBatteries`, `PlantExplosiveWeapon`, `InspectFeaturedItem`, `FindDroppedItemReference` | Whoever implements `Host` and `Exchange`. The documentation of the methods and deeds says what they do |
| `PreDisplay`, `AdvanceMovie`, `HandleEvent` for the stick, and the constructors with their brackets and colors | Models of items in menus (`Inventory3DManager`) |

**For the Pip-Boy (slice 19):** these of `PipboyInventoryUtils` are ported here, but belong to that slice, so that their rows are not marked:

```
cargo xtask mark ported "f4_ui::items::figures::Figures::damage crates/f4-oracle/tests/item_cards/cards.rs::cards_say_the_same" 0x140c0ac70
cargo xtask mark ported "f4_ui::items::figures::Figures::add_resistance crates/f4-oracle/tests/item_cards/cards.rs::cards_say_the_same" 0x140c0b0d0
cargo xtask mark ported "f4_ui::items::shown::Wearing::of crates/f4-oracle/tests/item_cards/lists.rs::lines_show_the_same" 0x140c0b4a0
cargo xtask mark ported "f4_ui::items::shown::Pages::of crates/f4-oracle/tests/item_cards/lists.rs::lines_show_the_same" 0x140c0b610
cargo xtask mark ported "f4_ui::items::card::Ratings::rate crates/f4-oracle/tests/item_cards/cards.rs::cards_say_the_same" 0x140c0b750
cargo xtask mark ported "f4_ui::items::card::overlaps crates/f4-oracle/tests/item_cards/cards.rs::cards_say_the_same" 0x140c0aae0
cargo xtask mark ported "f4_ui::items::Object::is_underwear crates/f4-oracle/tests/item_cards/lists.rs::lists_have_the_same_entries" 0x140c0ab30
```

**Slices that should follow:** the same menu with its real movie; `Judge`, `Exchange` and `Host` for the engine; merchants (`BarterMenu`), which share the base of this menu and can use `items` and `View` as they are; the list in the HUD; models of items.

## Decisions

- **The crate knows no rules of the game.** So `Judge` has one method for each number that perks change, and the order in which they are added up is here.
- **Moving things says what happens, and does nothing itself.** The original does it all in one function of 3,100 bytes. Here the rules can be read and tested without a world.
- **The card is data** (`Row`, `Amount`, `Detail`) before it is a movie's object, so that a menu that is not in Flash can use it.
- **The list of the movie is changed entry by entry** as in the original, because movies of mods can listen to that.
- **`ContainerMenu` is done but for what it shows in 3D.** The brief asked for the data and the calls; with the trait `Host`, the menu itself was the shortest way to compare all of them in their order.

The `mark` commands come here when the rows are marked.
