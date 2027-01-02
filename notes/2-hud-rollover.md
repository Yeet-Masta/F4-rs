# 2-hud-rollover: what one looks at, and the small list of a container (U13, U14)

Slices 13 (`hud-rollover`) and 14 (`quick-container`) of `2-map-interface.md`. **No new dependency.** Begun at `claude/2-train12`. It contains `claude/2-hud-compass`, which is finished and gives `Aim` and `IsCrime`, the two values that the crosshair waits for.

## Result

| Module of `f4_ui::hud` | What it does |
|---|---|
| `rollover` | `Rollover`: the widget. `Host`: what both widgets need of the game |
| `rollover::sight` | `Sight`: what one looks at and what of the player matters, as plain data |
| `rollover::rules` | `Sight::shown`: name, buttons, legendary, looked for, crime, and which keys count. `Sight::aim`: what the crosshair is for. This is `DoUpdateActivatePrompt` with its 90 small functions |
| `rollover::command` | What a companion would do, in words. `Words`: the 21 settings that prompts use |
| `rollover::finder` | `Finder` keeps the answers as `Fact`s for the widgets, and takes the two buttons that perks add |
| `quick_container` | `QuickContainer`: the widget. `Contents`: what it shows |
| `quick_container::opening` | `Situation::allows`: when there is a list. `Kind`: for what, and what the buttons do |
| `quick_container::order` | `Shelf`: which things are in front. `best_core`: the fusion core that goes into a frame |
| `quick_container::keeper` | `Keeper`: the list from one change to the next, scrolling, taking, opening the menu. It gives back `Deed`s |

## For who joins this with the game

Nothing was added to `hud::kind`, which takes its parts from the caller:

```rust
(Place::QuickContainer, |scene, clip| Box::new(QuickContainer::new(scene, clip))),
(Place::Rollover, |scene, clip| Box::new(Rollover::new(scene, clip))),
```

| What | How | Who has it |
|---|---|---|
| Text of a thing, and whether using it is a crime | `Target::text`, `Errand::is_crime` | `f4_gameplay::activate` |
| The other questions about a thing and the player | `Sight`, `Picked`, `Now` | world, perks, combat, input layers |
| Which buttons perks, companions and scripts add | `Sight::buttons`, `choices`; `Now::choices` | `MultiActivateManager`, **which nobody has yet** |
| The things in a container | `Inventory`. `Shelf::fill` makes its list, `items::shown::Viewer::show` a line | `f4_gameplay::inventory` |
| What the player wears and shoots, for the order | `Equipped`, with `Piece::of` for each thing that is worn | the same |
| What to do | `Told`, `Deed`. `Deed::Exchange` is the menu's own `container::Deed` | menus, input, scripts, crime |

- **When to look again:** `Finder::look` whenever something in a `Sight` changes, `Keeper::look` whenever something in `Picked` or `Now` changes or `note_moved` was called, both when the HUD opens, and **the list before the prompt**, as `Sight::shows_contents` is `Keeper::contents`, and `Sight::is_suppressed` is `Keeper::is_suppressed`.
- **Each time buttons are read**, the Pip-Boy may open again after `Deed::BlockPipboy`.
- `Command` is the same list as `f4_ai`'s `CommandKind`, which `f4-ui` cannot see. Both should become one type in `f4-world`.

## Changes outside of my files

| File | Why |
|---|---|
| `f4-ui/src/hud.rs` | `Widget::recolor`, with what `Hud::recolor` did as its default. `2-hud-compass.md` proposes the same. The list needs it: only its parts have colors, and its things keep the color for warnings |
| `f4-ui/src/items/figures.rs` | `armor_rating` is `pub(crate)`, for the order of the list |
| `f4-oracle/tests/item_cards/{main,lists,player,moves,menus}.rs` | The list needs the same world of things as the menu of a container, so its test is a module there, `quick.rs`. The others only got a line each to let it hear of alarms and of the damage of ammunition |

## Proof

All C1, profiles `exe base plugins`. Each takes less than 20 seconds in debug.

| Test | What is equal |
|---|---|
| `hud_rollover::the_same_is_said` | `DoUpdateActivatePrompt` and the handlers for buttons as a whole: 60,000 looks at things, people, doors, tapes, water and mines, one after the other. Texts, flags, keys, crime, aim |
| `companions_are_told_the_same` | The words for all 12 commands, 20,000 times |
| `words_are_those_of_the_game`, `contexts_have_their_numbers` | The 21 settings with their defaults; the contexts of the keys |
| `the_list_does_the_same` | `HUDQuickContainerDataModel` as a whole, with changes, buttons and time: 2,000 series of 60 steps, and 20,000 once by hand |
| `the_movie_shows_the_same` | Both widgets of the game and ours in the real `HUDMenu.swf`, in the game's own player: 60 series of 20 steps. Every number, text and color of both parts |
| `item_cards::quick::the_small_list_does_the_same` | Containers with things of the plugins: the same entries in the same order, the same lines while scrolling, the same deeds when one is taken. 1,000 containers, and many more with `F4_ALL_ITEMS`, which was run |
| `item_cards::quick::the_best_core_goes_into_the_frame` | Which fusion core it is |

Six small tests in `f4-ui` run without the game.

**FallUI's HUD runs the same** in `the_movie_shows_the_same`, all 60 series. As `2-ui-hud.md` says, `f4_oracle::imports` needs `_ftime64` and `GetTimeZoneInformation` for it. Both were only there for that run.

**Planted errors:** 76, one at a time. 61 were found at once. 13 got past at first, and each is found now. For them the tests got: different pictures for each action, a name with marks of HTML, the dark area behind the lines, all menus of the game, scrolling up, things that are worn, clothes whose prices decide, a reference that nobody dropped, and more containers, so that some loot is worth nothing. Two are still missed, as the plugins have nothing for them: no weapon is a bow, and no strength is "not a number".

**What the stricter test found:** the game rates all armor of a kind with the parts of the worn one. That was first read as "without parts".

## Decisions

- **`Sight` is plain data and no trait.** The original asks each question only when it needs the answer. All of them are cheap, and a test can write them down.
- **The word on the button decides about a crime**, as in the original: whoever translates `sPickpocket` keeps it.
- **Names in a prompt keep their spelling.** The original puts them into its pool of names, where the first spelling of a word counts for all.
- **The keeper gives back a list of deeds**, and only puts what was dropped into a container, and out of it, at once, as the list depends on it.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Armor in the small list | All of a kind count with the parts of the one that is worn, if one is, otherwise without any, and with the health of the first | Each counts as it is, as in the menu | A piece with good parts can be higher up | `the_small_list_does_the_same` |
| A companion who has nothing to do, in front of a door | "(null)" and the name | Nothing | Nobody | `companions_are_told_the_same` |
| A list without entries | No line and the first line are chosen in turns | The first line | Nobody: it shows only if it is locked afterwards | `the_list_does_the_same` |
| A list that got shorter than the chosen line before it was looked at again | Reads beyond its end | Takes nothing | Nobody | None |
| Length of texts in a prompt | 511 bytes | No limit | Mods with very long names | None |

Found and **not** changed:

| What | Effect |
|---|---|
| Something without a name | Its next line stands in the place of the name |
| The setting for the word "Disarm" is called `sDisram` | Mods have to spell it like this |
| The weapon in the player's hands has a place in the order of the list, and nobody ever fills it | Weapons are not compared with it |
| A full fusion core is 100 in `fNewBatteryCapacity`, while what is left in one is a share of 1 | A core that was never used always wins |

## Ledger

193 rows: 141 `ported`, 52 `generated`, with one list, `cargo xtask mark -`. Four of them are not in the slices, but done here: the order of the list (`ItemSorter` 0x140af0a60, 0x140af0b00, `CompareItem` 0x140af0630) and the words of commands (0x1412be630). That the tests run each `ported` function was checked with a debugger.

```text
ported	f4_ui::hud::rollover::rules::Sight::shown crates/f4-oracle/tests/hud_rollover/prompts.rs::the_same_is_said	0x140ab8d10 …
ported	f4_ui::hud::quick_container::keeper::Keeper::look crates/f4-oracle/tests/hud_rollover/container.rs::the_list_does_the_same	0x140a903a0 …
generated		0x140a8a4d0 …
```

**13 rows stay open.** Most of them tell a part that it has to look again, which is for who joins it:

| Row | What is missing |
|---|---|
| `HUDRolloverModel::UpdateHUDModel` 0x140ab66a0 | Calling `look` when something changed, and hearing of the light of the Pip-Boy |
| 0x140ab8610, 0x140ab8690 | Commands begin and end: another reason to look |
| 0x140ab6aa0, 0x140a90fb0 | Passing buttons on, and letting the Pip-Boy open again |
| 0x140a91600, 0x140a918f0 | `Keeper::set_fitting` when modes change; looking again when a menu closes |
| 0x140a91630, 0x140a96980 | Opening the menu of a container when a script asks: `Keeper::allows_menu` has the rule |
| `CloseContainer` 0x140a934b0 | `Deed::Close` |
| 0x140a98470 | `Inventory::add_dropped` |
| `HUDRollover::ShowRolloverNoun` 0x140ab1e80 | Only the console calls it, for the name of what was clicked |
| 0x140acca00 | Belongs to fights |

## What was not tested

- **That our own game fills a `Sight` like the original.** The answers were made up for both sides. What a thing says comes from `f4_gameplay::activate`, which has tests of its own.
- Bows, and strengths that are no number, in the order of the list. See the planted errors.
- HUDFramework inside of a HUD, and both widgets inside of our own `Stack`.
- No picture was compared, and nothing was drawn.

## Slices that should follow

1. **`MultiActivateManager`**: which buttons perks, companions and scripts add, and what they do.
2. Joining `Finder` and `Keeper` with world, input and menus, in `2-wire` or after it, with the open rows above.
3. One type for commands in `f4-world`.
