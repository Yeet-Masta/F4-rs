# 2-menu-favorites: favorites, books and holotapes (U23)

Slice 23 of `2-map-interface.md`. It begins at `claude/2-train14`. No new package, and no shared type changed. One line outside the slice did: clippy refused `hud_frame/marks.rs`, and `claude/2-joints` has the same repair.

## Result

| Module of `f4_ui` | What it does |
|---|---|
| `favorites` | `Favorites`: who has which key, what goes back to its place when the player gets it again, two things with one key after loading, using a place, the shots in weapons that were put away, stimpaks, and the shots for a save. `Wish` is what a key wants, and `Hindrances` what keeps the player from it. `shown` is what the cross shows |
| `menus::favorites` | `FavoritesMenu`, the cross |
| `menus::book` | `open` begins to read something. `BookMenu` has pages, buttons, turning, taking, and the way of the book to the reader. `prepare` makes the text ready for the movie and lists its pictures |
| `menus::holotape` | `HolotapeMenu`, programs on the Pip-Boy or on a terminal, with the 17 functions that they call. `Saved` is what programs saved |

Holotapes with a voice or pages need no menu of this slice: `pipboy::arm`, `radio` and `menus::terminal` have them.

## What others have to bring

Each trait has a sentence for every function. What is not obvious:

| Trait | What to know |
|---|---|
| `favorites::Bag` | `tree` is the Pip-Boy's. It has to be filled also while the Pip-Boy is closed, as favorites are looked up there |
| `favorites::Host` | `f4_gameplay::Inventory::set_favorite` is `set_key`. Whoever has the favorites in the host itself calls `prepare`, puts them back, and then calls `toggle`, as the menu does, because using a thing can change keys. Call `Favorites::hear_new` when the player gets a kind of thing that they did not have, `hear_key` when a key moves with a stack, `forget_shots` when a weapon is loaded, `finish_load` and `keep_models` after loading. V.A.T.S. sets `allows_stimpaks` |
| `menus::favorites::Host` | Send `things_changed` when the player's things change |
| `pipboy::items::page::Hands` | `Deed::SetFavorite` is `Favorites::assign`, `Deed::LoadFavorite` is `favorites::keep_model`, `Deed::Read` is `book::open` |
| `menus::book::Host` | See "For slice 26" |
| `menus::holotape::Host` | `tell_scripts` is `Event::HolotapeSpoke`. The names in `named_form` are those of `f4_world::tags` |
| `menus::terminal::Host` | `show_program` is `holotape::open(file, Device::Terminal, menus)`, and then its message. As `Menus` belongs to nobody that a menu can reach, this has to wait until the stack is done with the frame |
| Saves | `f4_save::player::Interface`: `loaded_ammo` goes to `Favorites::load_shots`, `holotapes` to `Saved::set` one after the other |
| The stack | When the menu that stops the game opens or closes (`Change::Toggled`), send `holotape::pause_menu_toggled` |
| The player | `Book` has to be stretched to the whole picture (`Fit::Stretch`), all others are `Fit::ShowAll` |

### For slice 26: the model of a book

`menus::book::Host` asks for it: `load_model`, `place_model`, `show_model`, `forget_model`, `point_in_space`, `is_turning` and `turn`. Facts from `BookMenu::LoadBook`:

- The model is `Book::menu_model` with its swapped materials, or else `Note01/Note01.nif`. The movie is drawn on its part `Base Page1`, and the world is behind it.
- Its animation begins with the event `Open`. `PageForward` and `PageBack` turn a page, and the variable `bPageFlipping` says that one turns. Events for sounds name sounds of menus.
- One light: `fBookMenuLightPosX` and so on, `fBookMenuLightDiffuse…`, `fBookMenuLightSpecularX`, `fBookMenuLightDimmerVal`. The part of the screen: `fFPBookViewportX1` and so on.
- The menu asks again in each message while `load_model` says no, and takes no key until then.

## Proof

C1. Two programs, with the profiles `exe plugins base`.

`tests/menu_favorites`: the game's own `FavoritesMenu`, `BookMenu`, `PipboyHolotapeMenu` and `TerminalHolotapeMenu` in their real movies in Scaleform, and ours through the real `Stack` in a second movie of the same file. After each step: what both want of the game, in its order, who takes a key, and all that is shown in the movie (16 values for each thing).

| Test | What is equal |
|---|---|
| `the_cross_shows_and_does_the_same` | 30 series of up to 30 steps: keys, mouse, other things, other colors, with a gamepad and without, and what the layer forbids |
| `keys_mean_the_same`, `the_same_keeps_the_player_from_favorites` | The names of all keys, and all 256 sets of hindrances |
| `books_show_and_do_the_same` | 40 books of up to 40 steps, and each key for turning by itself in `each_key_turns_the_same_page`: made-up texts with tags, pictures and page breaks, turning, taking, loading late, and where the model is in each step |
| `names_of_files_are_the_same` | How names of pictures are written |
| `programs_run_the_same` | Seven programs of the game, 24 series of up to 25 steps, on both devices, also with sticks |
| `programs_are_answered_the_same` | 200 series of up to 40 calls of all 17 functions |
| `what_programs_saved_is_kept_the_same` | Saving, loading over it, and forgetting |
| Three more | Features, depth, keys, and what menus want although it is forbidden |

`tests/menu_favorites_keys`: the game's own `FavoritesManager` with real inventories of the owner's things, which come from the tests for the Pip-Boy by `#[path]`. `favorites_are_kept_and_used_the_same` has 60 players with 30 steps: giving and taking keys, losing things and getting them back, using, loading, weapons and their shots, models, stimpaks. After each step the keys of all stacks, what was last at each place, and all shots are equal. `another_game_forgets_the_same` is for a new game.

`F4_ALL_MENUS` makes twenty times as many. That was run for each test, and passes.

72 errors were planted, one after the other. The tests found 60 at first. The other 12 showed what was too rare or not looked at: the shots of a weapon whose key changes, colors, messages about somebody else, what movies are told about buttons and sticks, which keys reach the movie of a book, and a program that takes the key for closing. The tests have that now, and find all 72. A 73rd, favorites that are missing in the host while a thing is used, was a mistake of the first version, which the review found.

## What was not tested

- Only Scaleform was used as the player, not Ruffle.
- The model of the book, its lights and its sounds: see above. In the test the way of the model is compared up to the last frame, and the camera is made up.
- `Automatron.swf` and movies of mods, as their files were not fetched.
- The bar with buttons of the book asks `ButtonBarMenu` for things, which was not compared here; `2-ui-objects` did that for the bar.
- `BookMenu::call` (the movie of the game never calls it), hiding the model, and `keep_models` as a whole.
- The owner's books one by one: texts are made up.
- No real host: nothing in the program opens these menus yet.

## Something that a shared type lacks

**A movie can call the game while a value is set, and `Movie::set_member` has nobody who could answer.** The cross plays `UIPipBoyFavoriteMenuDPadA` (or `B`, `C`) when `favInfoArray` or `selectedIndex` changes its selection, and these sounds get lost: with Ruffle too, as its `set_member` has no `Calls` either. The test hands them to a stand-in and shows that all else about them is right. `set_member` needs a `&mut dyn Calls`, like `invoke`, or a second function that has one.

`Menu` also hears only of buttons. Sticks for programs come through `Host::take_sticks`, as for locks in `2-hacking`.

## Review

The whole diff was read against the rules `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `test`, `unsafe`, `closure`, `coll`, `mem`, `lint`, and then `anti`. Repaired: the host had no favorites while a thing was used, a line for debugging was left in a test, and the colors of the cross were black on both sides in the tests. Left aside: `pat-exhaustive-enum` for messages in `book` and `holotape`, as all others go on to the next menu, and `type-no-stringly` for the names that movies call.

## Decisions

- **A book has one page at a time.** The original has code for two beside each other, but nothing ever sets the flag for it. So `fBookDistance` is never used.
- **Favorites are found through the tree of the Pip-Boy**, as in the original, by the public functions of `Tree`.
- **The movie of a program is registered when it is opened**, as `MenuKind` has a fixed movie.
- **Numbers from programs may be of any kind.** The original wants exactly `uint` for sounds and `int` for scores, and does nothing otherwise. Players do not agree on kinds.
- **Reading a model again** is up to the host: `load_model` says only whether it is there.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A book that comes closer | Stays where it was in the last frame before the end | Ends at the reader | Nobody | `a_book_waits_and_then_ends_at_the_reader` in `f4-ui` |
| Pictures in books without `img://`, if a later one has it | Cuts off the first six letters of the name | Takes the whole name | Mods with such books | `pictures_are_found_by_their_files` in `f4-ui` has the rule. The original's was read |
| Letting go of Shift while reading | Only the menu below gets it | The movie of the book gets it too, as `Stack` gives a movie all that its menu leaves to others | Nobody: the movie does nothing with it | `books_show_and_do_the_same` leaves this one key out |
| Programs that give a number of another kind | Nothing happens | It counts | Mods whose programs did nothing there | None: it was read |
| The spelling of what a program saved | The one that any part of the game used first for these letters | The program's | Programs that save letters whose case counts | `programs_find_what_they_saved_by_its_name` in `f4-ui` |
| Taking a key away | Also looks anew at the keys of the first thing that has none, which can change what the game remembers for another place | Changes only that thing | Nobody | `assign` in `menu_favorites_keys/keys.rs` leaves such cases out |
| A thing with the key -1 | Takes the key from another one with -1 | Any number of things can be favorites without a place | Nobody: no caller gives -1 | None: it was read |
| A save with fewer than twelve numbers of shots | Reads behind the end of its list | Nothing is known about the others | Nobody | `saves_have_a_number_for_each_place` in `f4-ui` |

Found, and not changed: the second stimpak of a place is refused without a word while V.A.T.S. forbids it, as the sound for that is the same as for an empty place.

## Ledger

98 rows with `cargo xtask mark -`: 71 ported, 24 generated, 3 dropped. These stay `todo`:

| Rows | Who should take them |
|---|---|
| `BookMenu::LoadBook`, 0x141259250, and its animation: 0x141259710, 0x141259760, 0x1412597b0, 0x1412597d0 | Slice 26. What the movie gets from `LoadBook` is done and compared |
| `FavoritesManager::IsModFavorite`, 0x141270670 | Whoever lists parts at a workbench. Nothing in the game can mark a part any more, so that only old saves have some (`favorite_mods`) |
| `GetTextReplaceForm`, 0x140b83550, and finding the holotape that plays among the player's things, 0x140b83e30 and 0x140b83f50 | Whoever implements `holotape::Host` |

## Slices that should follow

1. `Movie::set_member` with somebody who answers.
2. Joining the traits with `f4-gameplay`: favorites first, as they work without any menu.
3. The model of a book (26), and then books and notes.
