# 2-pipboy-items: things in the Pip-Boy (U6e)

Slice 19 of `2-map-interface.md`. It begins at `claude/2-train11`.

## Result

| Module of `f4_ui::pipboy::items` | What it does |
|---|---|
| `source` | `Items` fills `Group::Inventory` and keeps it as the player's things are: a line for all stacks that look the same, in the order that the player chose |
| `line` | `Line`: reads a line of the tree, its stacks, its card and its parts |
| `card` | The card of a line, from `items::card`, with what the Pip-Boy writes in another way. Differences to what is worn come later and on their own. How much health food gives |
| `components` | What all junk together is made of, and what the player looks for |
| `icon` | The picture of a favorite |
| `order` | Which line comes first, and the next way to sort |
| `body` | What lights up on the little figure, and what is worn below armor. `covered_places` is for the page about the player |
| `page` | `ItemPage`: the nine functions that the movie calls, and what the player does with a thing |
| `view` | How the movie gets lines, favorites, components, cards and the figure |

`Pipboy::items` keeps what the player chose on each tab: the line, which another game forgets, and the sorting, which it does not.

All names that a movie calls or reads are those of the game.

## What others have to bring

| What | How | Who |
|---|---|---|
| Things, what happened to them, whether two stacks look the same, what is looked for, health without wounds, jail, survival mode, a playing holotape | The trait `Stock` | Whoever joins menus and `f4-gameplay`. `stage.rs` of the test makes the things from an `Inventory` |
| Using and wearing, learning from a book, the holotape in the Pip-Boy | The trait `Hands` | The same |
| Dropping, favorites, models, reading, the HUD, statistics, the holotape's sound | `Hands::perform` with a `Deed`. The documentation of each says what it has to do | The same |
| `sItemCardMax`, when something counts as better, and numbers on cards | `card::Rules` | Whoever reads the settings |
| Putting `Items` among the sources and `ItemPage` among the parts of the menu | `Items::new(rules, &forms)`, `ItemPage::default()` | The same |

`Stock::changes` is in place of the seven listeners of the original. The order counts: a thing that is worn comes as `Worn` and not also as `Thing`.

## Proof

`crates/f4-oracle/tests/pipboy_items`, C1, with the game's executable and the owner's plugins. The player and the plugins come from the files of `item_cards`, taken over with `#[path]`, without a change there. Scaleform is a list of values, and what values and perks of the player make of a thing is a number that depends on the thing, on both sides.

| Test | What is equal |
|---|---|
| `all_things_have_the_same_line` | Each thing of the plugins that a player can have, a few hundred at once: the whole tree |
| `the_list_is_the_same_whatever_happens` | 60 players with 25 steps each, 22,894 lines. After each step: all values, and which entries are marked as changed |
| `actor_values_make_the_same_cards_outdated` | Which actor values make which cards new, with survival mode and without it |
| `all_armor_is_worn_in_the_same_places` | The figure, the covered places and the clothes below, for all armor |
| `the_page_does_the_same` | 40 visits with 40 steps: what the movie has in it, what it is told, and the deeds |
| `pictures_follow_from_the_labels` | The picture among favorites for weapons, armor, junk and food with any two of 51 labels |
| `books_that_teach_are_used_up` | Books that teach something, which is too rare above |
| `the_game_counts_components_wrong`, `the_game_keeps_shots_that_are_gone` | Two things that ours does in another way, see below |

With `F4_ALL_ITEMS` set, the made-up situations are twenty times as many: 1,200 players and 800 visits. That was run once in release, in 51 seconds, and passes. The first such run found two ties that the tests took for differences, and the charge of fusion cores below.

| Test of `f4-ui` | What it shows |
|---|---|
| `components_go_into_the_list_that_the_movie_has_for_them` | A movie can have a list of its own for components. That the original does so too was read, as the stand-in for movies has no lists with members |
| `places_without_a_line_have_none`, `another_game_has_other_lines_but_the_same_sorting`, three more | What their names say |

**Planted errors:** 43, one after the other, in all nine modules. 35 were caught at once. Eight were missed:

- Four showed gaps, and tests for them were added, which catch all four now: the picture of a laser rifle, which no form of the plugins has without its parts (`pictures_follow_from_the_labels` tries all pairs of 51 labels), a movie with its own list for components, the last shot but one, and a key that is pressed a second time.
- Two make no difference: where a line goes among others that are the same in everything, and that only weapons show ammunition among the favorites, as nothing else has such a row.
- Two cannot be caught with the owner's plugins: that conditions do not count for syringes, as the only one where it would show meets its condition here, and that an effect which is undone at its end gives no health, as no food changes health in that way.

## Decisions

- **Marks for changed entries.** The original marks a value as changed also when it writes the same number again. Ours marks only what is different. The test asks for both: each line that we mark is marked there too, and each line that differs from before is marked here. The same goes for the whole group.
- **Numbers of entries** are not equal after cards were written again, as the original makes some entries that it throws away. The test pairs them. Nothing that stays depends on them.
- **Lines are found through the tree**, not through pointers that are kept beside it. Only the lines of each form have a table.
- **Three small functions are here a second time**: where a new line goes, the flag of a hidden effect, and the way to change a value of an object. They are private in files that are not ours. One slice can join them later.
- **The seven rows of `PipboyInventoryUtils`** are marked with what `notes/2-ui-items.md` says. That clothes are worn again is not in `Wearing`, so that row names `Items::describe`.

## For CHANGES.md

Changed:

| What the original does | What ours does | Test |
|---|---|---|
| The list of components counts wrong when several lines are made of the same, or when there are more or fewer of a thing: 8 and 11 in a case where 6 and 8 are right | Each line adds what it is made of, and takes the same away | `the_game_counts_components_wrong` |
| The card of a weapon keeps its number of shots after the last one is gone: 33 in the test | It says 0 | `the_game_keeps_shots_that_are_gone` |
| When all lines of a kind go, every other one stays in the list by sections, which only the app for the phone showed | All go | `the_list_is_the_same_whatever_happens` |
| After another game is loaded, the list is sorted by name, while the button says something else | The button says how the list is sorted | None: it was read |
| Food that does not heal any more keeps the health that it gave before | The number goes | None: it was read |
| A row whose ammunition changes from a dash to a number writes one over the other | The value is replaced with its kind | None: it was read |
| A line or a place that does not exist crashes the game | Nothing happens | `places_without_a_line_have_none` in `f4-ui` |
| Lines that are the same in everything change places when the list is sorted again | They stay as they are | `the_list_is_the_same_whatever_happens` asks only for equal keys in the order |
| After something was dropped, the next model is shown while the list is still the old one | It is shown when the list is right | `the_page_does_the_same` |

Found, and not changed:

- The list is not sorted again when only cards change, for example the damage of weapons after the player gets stronger. A new line then goes where a search by halves finds a place.
- A fusion core's card says `0/0` if `fNewBatteryCapacity` is negative, and the game says numbers beyond four billions. That is a cast in `items::card`, which is not ours here. Only a mod could ask for it.
- The model of the next ammunition is shown when one shot is left, not when none is.

## Not tested

- The real movie, and a real `Hands` or `Stock`. Nothing in the program makes an `Items` yet.
- `Model::Gone` when the menu closes was only read, not compared.
- A weapon that is marked as worn again: the game makes only armor so, and the test too.
- Lists of forms for survival mode and for the holotapes with games exist only as made-up ones in the test.
- Numbers on cards beyond what fits into an `i32`: `items::card` has rounded them already.
- `next_version`, which only the app for the phone read. The value stays in the tree, as it costs nothing.

## Ledger

139 rows with `cargo xtask mark -`: 113 `ported`, 16 `dropped`, 10 `generated`. The rest of what the page needs stays `todo`:

| Row | Why |
|---|---|
| `PlayItemAnimOnClose`, 0x140c20040 | It plays the animation of food after the menu closed. That belongs to whoever makes `Effect::Use` true |
| `GetItemHPGain`, 0x140af0000, and `GetEffectHPGain`, 0x1412c1530 | `card::health_gain` does what they do for the list. Other menus call them for their own, so their slices can mark them |
| `CanFavorite`, 0x14126fc00 | `source::can_be_favorite` does it for lines. It belongs to the slice of favorites |

## What should follow

1. Favorites: the wheel, their keys and models. `Deed::SetFavorite` and `Deed::LoadFavorite` wait for it.
2. Joining `Stock` and `Hands` with `f4-gameplay`, and registering `Items` and `ItemPage`.
3. The models of things in the Pip-Boy: `Deed::Model`, `Deed::Inspect`.
4. Holotapes that can be heard: `Deed::PauseHolotape`, `EjectHolotape`, `InsertHolotape`.
