# 2-menu-build: building a settlement, the menus (U29)

Slice 29 of `2-map-interface.md`. No new package. The branch began at `claude/2-train15`, with `claude/2-menu-models` merged.

## What is there

| Module | What it does |
|---|---|
| `f4_ui::menus::workshop` | `WorkshopMenu`: opening and closing, what others tell it, and what happens in each picture. `opening`, `closing`, `looked`, `tell` and `for_change` make its messages |
| `workshop/host.rs` | `Host`: everything that the menu asks and wants. `Deed` is what it wants to have done, `Moment` and `Thing` what it sees |
| `workshop/keys.rs` | What the keys, sticks and the mouse do, one function for each topic |
| `workshop/shelf.rs`, `icons.rs` | The rows of models: what is shown for each place of the tree, where it stands, how the rows slide and the chosen thing turns |
| `workshop/card.rs`, `title.rs` | Ingredients, icons and perks of the chosen thing or the one in front of the player, gates with what they are connected with, and what it is called |
| `workshop/buttons.rs`, `ratings.rs`, `look.rs` | The 23 truths behind the buttons, the bar about the settlement, and the colors |
| `workshop/tags.rs`, `origin.rs` | Marking what is missing, and which add-on has brought something |
| `workshop/questions.rs` | The questions before something is scrapped or stored, and the offer to come back |
| `f4_ui::menus::caravan` | `CaravanMenu` asks for a settlement: who can go where, which ones are full or taken, and what scripts hear. `Request::for_worker` is the question that the menu for building asks |

`f4-ui` does not know `f4-gameplay`. The tree, recipes, wires and placing come through `Host`: `tests/menu_build/building.rs` joins both in about 200 lines, and is where to look when the game gets its `Host`.

**In one picture**: `update` takes sticks and the mouse, lets the rows slide, asks which models are there, and shows the ratings. Then `WorkshopMenu::models` says which models stand where, for the stage `models::usual::workshop`.

**The Pip-Boy's map** shows supply lines already: `pipboy::map::page` tells the movie `workshopLinkedLocs`, and goes to a settlement with `ShowWorkshopOnMap`. There was nothing to add.

## What others have to give

| What | Who |
|---|---|
| The `Host` of both menus | The crate that has `f4-ui` and `f4-gameplay`. `settlement::menu::Menu` has rows, `settlement::session` begins and ends building |
| Where a held thing stands and whether it may be there | `settlement::placing`. The menu gets `Situation::CAN_PLACE`, and wants `Deed::Shift` and `Deed::Turn` |
| What `ExamineConfirmMenu` shows beside the question, and its answer | The slice with that menu. `settlement::scrapping` has the list. `Host::take_answer` takes the answer |
| `MessageBoxMenu` for `Deed::AskToStore`, `PromptMenu` for `ReturnOffer` | The slices with those menus |
| The sound of `UIMenuCancel` and the text of a `Notice` | The HUD's messages |
| Models, and the point `P-WS-Rotation` in them | `f4_scene::menus` |
| Saving for `Deed::Save` | Only if `bWorkshopAutoSaveOnExit:Workshop` is on, and not in survival mode |
| `is_paused` in `Moment` | A menu that stops time is open |

## Proof

C1, in `crates/f4-oracle/tests/menu_build`. Both movies of the owner run side by side in the game's Scaleform: the game's own menu works on one, and ours on the other. What the menus ask the rest of the game ends at one settlement that both see, and what they do changes it in the same way. So the second menu also has to do it in the same order.

- `building_shows_and_does_the_same`: 24 menus of 80 steps, and 480 with `F4_ALL_MENUS`. The tree is that of the owner's recipes, and begins anywhere in it. A step is a key, a stick, the mouse, something else in front of the player, a change in the settlement, time or other colors. After each one, everything is compared that the movies show, 17 values that they only keep, all calls in their order, who took the key, what is true in the settlement then, and the models: which, where, how turned, how large and how transparent. Every deed and message has to happen at least once in each part of the long run.
- `the_menu_for_settlements_shows_and_answers_the_same`, `settlements_are_offered_the_same`, `the_menu_opens_for_the_same_reasons`: 60 menus and 1,500 requests, and 20 times as many with the variable.
- `the_questions_are_the_same`, `the_player_can_come_back_the_same`, `it_opens_and_closes_for_the_same_reasons`.

`F4_ALL_MENUS=2/4` runs the second quarter, so that four processes share the work.

Settings, names of forms, and what stands in the settlement are made up. Models are empty nodes with a point that they turn around.

### Found by it

The test found these in what was written from reading alone: `Update Buttons` has a space; looking at something else shows the whole card anew, and not only the buttons; the bar with the buttons has the color of the HUD; the size of the settlement warns in the other color; models turn the other way; the game cuts off parts of pixels; any movement of a stick lets go of a thing, and not only when it is back in the middle; sticks do nothing under another menu; one cannot look for an ingredient without a name; the card of the next wire has no icons; a label behind one without a picture is not the chosen one, although it is in the middle; labels without names leave no separator at the beginning of the path.

### Planted errors

18 were planted one by one, and the usual number of menus finds all of them: how long a key is held until a thing moves, how far the mouse moves it, forgetting a thing when going back, numbers from 10,000 on, the gray of what is missing, a second output of a gate, one place in the row, places that are not seen, from when on the settlement warns, the count behind a name, ingredients without names, two buttons the other way around, gaps for labels without pictures, the warning color, where a label comes from, the order of saving and its sound, what a thing without a name is called, and what is asked about somebody who moves.

Three of them were missed at first. The test then got more gates and more ingredients without names, and labels without pictures. Those led to two real faults, which are in the list above.

## What was not tested

- Whether the glass and the models look right in the picture: `tests/menu_models` compares the stage, and no frame is drawn here.
- Models without a point to turn around, which turn around the middle of the sphere around them. The nodes of the test have none. `tests/menu_models/showcase.rs` compares how menus find that middle.
- What `GetBuildCount` says for wires: the game always says 999, so that `Notice::NotEnoughCopper` never comes there. The test lets it say nothing too.
- `Origin::Creation`, as the owner has no creations among the plugins that are read here. A test without the game has it.
- Names with more than 259 bytes, which the game cuts off.

## Decisions

- **The menu says deeds, and does not change the settlement.** `f4_gameplay::settlement` has those rules, and one list of deeds can be compared with the calls of the game one by one.
- **Everything about a thing is one value**, `Thing` with `Traits`. The original asks for each again and again, which does not change what one sees.
- **The number of the chosen thing is told once.** The game tells the movie once for each model that it looks at, and only the last call counts.
- **The harness of `tests/menu_build` is a copy** of the one of `2-menu-favorites`, as neither is in main yet. Once both are, `border.rs`, `theirs.rs`, `ours.rs` and `shown.rs` can become one.
- **`loaded.rs` is a copy** of that of `settlement_rules` which also reads art objects, people and perks.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The menu for settlements without somebody who asks | The game crashes | Every settlement counts | Scripts of mods | `settlements_are_offered_the_same` leaves it out |
| Models that load before the glass of the menu for building | Stay invisible until the player goes somewhere | Are shown with the glass | Everybody, on slow disks | `building_shows_and_does_the_same` leaves it out |
| Going back a row before the glass is there | Shows the things of another row | Shows the right ones | Fast players | the same |
| Opening the menu again far along a long row | All things that are more than five places to the left are drawn into each other at the left edge | Only the one that belongs there is shown | Everybody | the same test has the exception |
| The last thing on the right, after going back a row | Is missing, as that row has ten places and not eleven | Is shown | Everybody with more than five things to the right | the same test has the exception |
| A label without a picture | Can keep the mark of an add-on that belongs to another thing | Keeps the one from before | Labels of mods | the same |
| Things in the row behind a label without a picture | Move up by one place each, so that what is in the middle is not what is chosen | The same: nothing is turned or counted then | Labels of mods | the same |
| What a key did in the menu before | The next release of it does nothing, if the menu closed after a group of things was taken up | Every menu begins anew | Few | the same |
| Somebody is to lead a caravan, but the player lacks the perk | The text about it is played as if it was a sound, so nothing is heard or seen | The same silence, without looking for that sound | Nobody | the same |

The last one could show the message instead, which was surely meant. That is for the owner to decide.

## Rows

All 101 of the slice are closed: see below. `RequestScrapRef` 0x140213350 and `RequestStorePlacementItem` 0x1401f53c0 stay `todo` in `shared-misc`. `workshop::Questions` has their words, which are compared. The list of what one gets and the answer are missing, which needs `ExamineConfirmMenu` and `MessageBoxMenu`.

## Slices that should follow

1. `ExamineConfirmMenu`, `MessageBoxMenu` and `PromptMenu`: three small menus, for which the questions wait here.
2. The `Host` of both menus in the game, once `f4` has a player who can build.

## The `mark` commands

They went to `cargo xtask mark -`, with tabs between the three parts:

```text
ported	f4_ui::menus::workshop::WorkshopMenu crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bede90 0x140bef1e0 0x140bef5e0 0x140befe40 0x140bf1950
ported	f4_ui::menus::workshop::looked crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf2f60
ported	f4_ui::menus::workshop::opening crates/f4-oracle/tests/menu_build/questions.rs::it_opens_and_closes_for_the_same_reasons	0x140befd00
ported	f4_ui::menus::workshop::closing crates/f4-oracle/tests/menu_build/questions.rs::it_opens_and_closes_for_the_same_reasons	0x140befd70
ported	f4_ui::menus::workshop::for_change crates/f4-oracle/tests/menu_build/questions.rs::it_opens_and_closes_for_the_same_reasons	0x140bf30d0
ported	f4_ui::menus::workshop::keys crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140befe80 0x140bf1680 0x140bf18c0 0x140bf1bf0 0x140bf1c60 0x140bf1ee0
ported	f4_ui::menus::workshop::WorkshopMenu::hold_chosen crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf2130
ported	f4_ui::menus::workshop::buttons crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf2240
ported	f4_ui::menus::workshop::title crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf28f0
ported	f4_ui::menus::workshop::card crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf3d80 0x140bf84d0 0x140bf85b0 0x140bf88f0 0x140bf8c50 0x140bf9040
ported	f4_ui::menus::workshop::WorkshopMenu::fill_shelf crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf3be0 0x140bf5a60 0x140bf5ae0
ported	f4_ui::menus::workshop::shelf::Shelf::fill crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf3240 0x140bf3410 0x140bf9460
ported	f4_ui::menus::workshop::shelf::Shelf::arrive crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf4fc0
ported	f4_ui::menus::workshop::shelf::Shelf::models crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf54e0 0x140bf5480
ported	f4_ui::menus::workshop::shelf::Shelf::shows_chosen crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf7e60 0x140bf9720
ported	f4_ui::menus::workshop::shelf::Shelf::turn crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf7f90
ported	f4_ui::menus::workshop::shelf::Slide crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bffe60
ported	f4_ui::menus::workshop::tags crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf5b60 0x140bf8390
ported	f4_ui::menus::workshop::ratings crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf5ef0
ported	f4_ui::menus::workshop::look::Look::new crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf66b0
ported	f4_ui::models::usual::workshop crates/f4-oracle/tests/menu_models/stages.rs::what_can_be_built_is_shown_the_same	0x140bf7630
ported	f4_ui::menus::workshop::origin::Origin::of_place crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf7a10
ported	f4_ui::menus::workshop::origin::Origin::of crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf7bb0
ported	f4_ui::menus::workshop::host::Thing crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf7c70
ported	f4_ui::menus::workshop::host::Moment crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf8260 0x140bf82f0 0x140bf5e60
ported	f4_ui::menus::workshop::icons crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bfc5f0 0x140bfca20 0x140bfcb40 0x140bfd670
ported	f4_ui::menus::workshop::questions::ReturnOffer crates/f4-oracle/tests/menu_build/questions.rs::the_player_can_come_back_the_same	0x140bfe960 0x140bffc80 0x140c008f0
ported	f4_ui::menus::workshop::WorkshopMenu crates/f4-oracle/tests/menu_build/workshop.rs::building_shows_and_does_the_same	0x140bf30a0
dropped	the stack of menus tells redisplay(), which shows the stage or hides it	0x140bf3160
dropped	only draws the stage, which Stages::drawn says	0x140befce0
dropped	only asks the settlement to end building, which is Deed::End	0x140befe30
dropped	gives the renderer the triangles of the movie for the glass, which the image of the menu on its stage replaces	0x140bf19d0 0x140bf1a90 0x140bf1b20
dropped	gives the materials of a model the opacity of Model, which is for the renderer	0x140bf7cd0 0x140bf7dd0
dropped	does nothing	0x140bf2f50
dropped	lets animations of the glass begin, whose variables are always 0	0x140bffb40
generated		0x140bf9830 0x140bfaf80 0x140bfbbe0 0x140bfc1f0 0x140bfd0b0 0x140bfe630 0x140bfe820 0x140bff060 0x140bff920 0x140c00040 0x140c000a0 0x142a8e3d0 0x142bd2270
ported	f4_ui::menus::caravan::CaravanMenu crates/f4-oracle/tests/menu_build/caravan.rs::the_menu_for_settlements_shows_and_answers_the_same	0x140c00ab0 0x140c00cb0 0x140c00f70 0x140c00f20 0x140c011c0
ported	f4_ui::menus::caravan::opening crates/f4-oracle/tests/menu_build/caravan.rs::the_menu_opens_for_the_same_reasons	0x140c01480
ported	f4_ui::menus::caravan::destinations::Request::count crates/f4-oracle/tests/menu_build/caravan.rs::settlements_are_offered_the_same	0x140c01630 0x140c01830
ported	f4_ui::menus::caravan::destinations::Request::destinations crates/f4-oracle/tests/menu_build/caravan.rs::settlements_are_offered_the_same	0x140c02dc0 0x140c03710
ported	f4_ui::menus::caravan::destinations::Request::destinations crates/f4-oracle/tests/menu_build/caravan.rs::the_menu_for_settlements_shows_and_answers_the_same	0x140c02260 0x140c03860 0x140c019b0
generated		0x140c01dd0 0x140c02c10 0x140c03390 0x140c03dc0 0x140c03e30 0x140c03ea0 0x140c04000 0x142a8e750 0x142bd23c0
```
