# 2-menu-start: the menu that stops the game, the main menu and credits

Slices 5 and 6 of `2-map-interface.md`. No new package. Changed outside the files of the brief:

- `crates/f4-ui/src/menus/lock/bar.rs`: `Bar::open_in` (a bar in another color than that of the HUD), `Bar::colored` (for the renderer) and `Bar::recolor`. Nothing changes for menus that use it already.
- `ledger/game-savegame.csv`, one row: what tells both menus that a game was not loaded.

The branch begins at `claude/2-train14`.

## Result

| Module | What it does |
|---|---|
| `f4_ui::menus::pause` | `PauseMenu`: what there is in the list, saving, quick saves, quitting with and without a save, survival, help |
| `pause::pages` | `Pages`, and `HasPages` for menus that have them: what both menus share. Colors, areas behind the lists, sounds, changing keys, settings, saves |
| `pause::question` | `Question`: what the menus ask the player, with its texts and buttons. The answer comes back as a message |
| `f4_ui::menus::settings` | `SettingsPages`: the 28 lines of the three pages, what each shows, and which settings a choice changes |
| `f4_ui::menus::saves` | `SaveList`: lists of saves and characters, a few lines at a time, with the details and the picture of one |
| `f4_ui::menus::main` | `MainMenu`: first picture, video, music, going on, new game, loading, add-ons, credits, quitting |
| `main::titles` | `TitleSequenceMenu` and `SafeZoneMenu` |
| `f4_ui::menus::credits` | `CreditsMenu` |

**How they get what is missing.** Each menu has a trait `Host`, which whoever joins them implements for the engine, with a sentence for each function.

| `Host` of | Needs | Who has it |
|---|---|---|
| `saves` | `saves_of`, `characters`, `read`, `delete`, `show_picture` | `f4-save`: files, and the small pictures in them |
| `settings` | `settings`, `volumes`, `set_volume`, `difficulty` | `CurrentSettings`, `f4_audio::loudness`, the player |
| `pause::PagesHost` | `ask` | The menu with messages. It sends back `question.answered(button)` |
| | `manage_mods` | Slice 33. As long as `manages_mods` says no, there is no entry for it |
| | `load` | Whoever loads games. If that fails, `pause::not_loaded` or `main::not_loaded` has to be sent |
| `pause` | `request` | Saving, and leaving the game. The menu has closed or hidden itself by then |
| `main` | `play_video`, `play_music`, `begin_game`, `prepare_world`, `start_again` | Slice 31 for videos; the others belong to the loop of the game |
| `credits` | `text` | The file that `sCreditsFile:Interface` names |

`pause::toggle` says what the key for the menu does. `main::opening` opens the main menu.

## How it was compared (C1)

`crates/f4-oracle/tests/menu_start/`, with the game's own `PauseMenu`, `MainMenu` and `CreditsMenu` in the real movies in Scaleform. About 110 functions of the rest of the game are stand-ins that write down what they are asked. Our menus run through `Stack`, with a `Host` that writes the same lines. After each step these have to be the same: whether the menu is open and drawn, what the movie called and which answer it got, in order; what was asked of the game; 37 settings; and after every fourth step all places, sizes, colors, texts and the focus in the movie, and the areas that are colored and darkened. All saves are made up.

| Test | What is equal |
|---|---|
| `players_do_the_same_in_both` | 8 random players, or others with `F4_MENU_GAMES=1..200`. They choose entries, change all 28 settings, save, load, delete, look at characters and help, quit, answer questions, and change their minds |
| `players_do_the_same_in_the_main_menu` | 4 players, with the first picture, going on, new games, add-ons, credits, and games that could not be loaded |
| `the_menu_opens_the_same`, `the_main_menu_opens_the_same` | How they open and close, with and without the entry for mods |
| `any_key_ends_the_first_picture`, `every_difficulty_follows_every_other` | Each key at the first picture. All 49 pairs of difficulties, with both answers to the question about survival |
| `the_credits_go_by_the_same` | A made-up file, until the menu closes itself |
| `the_menus_are_of_the_same_kind`, `the_settings_begin_the_same` | Features, depth, names of functions, and what each setting is at first |
| `the_newest_save_goes_on_if_it_can`, `a_save_goes_while_the_list_is_filled` | Broken and missing saves, and all lines of the list, also those that one does not see |
| `each_line_names_its_own_save` | A fault of the original, and that ours does not have it |

It needs the profiles `exe` and `base` (`Fallout4 - Interface.ba2`).

What the comparison found in the first version: the page for the picture also set the difficulty again; the list for going on was made from all saves and not from those of one character; the first `Accept` also chose an entry; the lines of the credits were too low; after a game that was not loaded, the list had no entries; and closing twice in one frame gave the keys back twice.

### Planted errors

36 in all. In the end the tests catch 33.

- Five were missed at first and showed gaps, which are closed: two wrong steps between difficulties, the first `Accept` that also chose an entry, a broken newest save, and a save that was deleted while the list was still being filled.
- Three are still missed. They move a limit of time by one frame or by nothing at all (`<` in place of `<=`): the first picture twice, and the time between two groups of saves. The comparison allows the main menu one frame.

The last runs also compared 48 other players in the menu that stops the game and 40 in the main menu. This showed no fault of ours, but one of the made-up game.

## What was not tested

- The mouse, and the right stick in help. Clicks on the bar go through `Bar`, which has tests of its own.
- `TitleSequenceMenu` and `SafeZoneMenu`: the files of the game have neither movie. Nothing in the game opens the second.
- The page for keys is left out of the comparison of the movies. `f4_platform::input::remap` has its own, in `ui_names/remapping.rs`.
- Real files with saves, videos and sounds, as all of this is behind the traits.
- The movie's entry for mods, behind which slice 33 begins.

## Decisions

- **Nothing signs in.** The movie is told that somebody did (`OnLoginSuccess`), as it shows its list only then. All functions for accounts are there and do nothing, as movies of mods may call them. The shop has no entry, and the news are gone.
- **Add-ons** are those whose plugin is on the disk. None is for sale.
- **What the main menu waited for begins one frame later** than in the original, as `Menu::update` comes before the movie goes on, and not after it.
- **Difficulty and gamepad change when the player leaves the pages**, as in the original. All other settings change at once.
- **The order of colored areas** depends in the original on which page was shown before. Ours always has the backgrounds first.
- `StreamingInstallMenu` and what signs players in on consoles are left out.

## Rows for CHANGES.md

| Original | Ours | Why |
|---|---|---|
| With more than three saves, the list for saving leaves out the fourth, shows all behind it one line too early and ends with an empty line. Whoever chooses one of them replaces or deletes the save before it | Each line names its own save | Players lose saves by it |
| "Reset to default" does not change "Show Active Effects on HUD", as the movie gives a whole number back and the game takes only others | It is reset, too | The page shows that it was |
| The credits end at the first line of the file that has nothing in it, not even a carriage return | Such a line is an empty line | Files from other systems than Windows |
| A color share above 1 in the file wraps around in the sample of the Pip-Boy's color | It is as bright as can be | One sees the color that one gets |
| News, accounts, the shop and the list of banned mods come from Bethesda.net | Nothing of this is there | `DECISIONS.md`: no Bethesda.net |
| The store says which add-ons the player has, and sells others | The plugins on the disk do | The same |

## Ledger

172 rows: 112 `ported`, 54 `dropped` (accounts, consoles, the installation while one plays), 5 `generated` and one that `std` replaces. They were given to `cargo xtask mark -` as one list. These stay `todo`, as others have to do them:

- `MainMenu_ModManager.cpp` and what belongs to it, 72 rows: slice 33.
- `UISaveLoadStaticData`, 3 rows: in which order help messages, favorites, Pip-Boy and holotapes are read from a save. `f4-save` has that order.
- The questions about plugins that are missing or saves that are too old, 2 rows (`LoadGameMissingContentCallBack`, `ObsoleteSaveCallback`): whoever loads games asks them.

## What should follow

- Joining: the `Host`s for the engine, `main::banners` for the pictures of add-ons, and `colored()` of the three menus for the renderer.
- `Bar` is now used by menus that have nothing to do with locks, and could move to `f4_ui::buttons`.
- Slice 33 takes over `manage_mods`, with `MOD_FUNCTIONS` as the list of what the movie asks.
