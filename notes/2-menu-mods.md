# 2-menu-mods: mods on the disk, in the menu (U33)

Slice 33 of `2-map-interface.md`. No new dependency. Begun at `claude/2-train15`, which is part of this branch until it is in `main`.

Changed outside the files of the brief: `crates/f4-oracle/tests/menu_start/border.rs` and `ours.rs`, a field for the folder with the mods and the new `Host` in place of `manage_mods`. Nothing that these tests compare changed.

## Result

| Module | What it does |
|---|---|
| `f4_ui::menus::mods` | The page in the movie `Main_ModManager`: the list, turning on and off, moving, deleting, options, closing. The trait `HasMods` belongs to both menus, as `HasSaves` does |
| `mods::shelf::Shelf` | The rules without the movie: lines of the list, what is wrong with a plugin, who needs it, how many there are of both kinds |
| `mods::question` | What the page asks (`About`, `Question`), and which files it names |
| `f4_platform::mods::ModFolder` | The disk: all plugins with their size, header and missing archives; `Plugins.txt`; which files go with a plugin; deleting them |

**What whoever joins the menus has to give:** `menus::mods::Host`, which `PagesHost` now includes.

| Function | Meaning |
|---|---|
| `mod_folder` | `ModFolder { game, chosen, manifests, language }`: the folder of the game, the one with `Plugins.txt`, and the settings `sModsDownloadDirectory` and `sLanguage` |
| `ask_about_mods` | Shows `question.text` in a message box with `question.about.buttons()`, and sends back `question.about.answered(button)`. The text has to go through `Translations::translate`, and is a line `$$Key` with more behind it if names follow |
| `release_plugin` | Closes the plugin and its archives, as Windows deletes no open file |
| `main::Host::start_again` | Was there already. It is called after the player has read that the game starts again. It also has to forget what `LooksMenuUtils` keeps |

`manage_mods` is gone. `manages_mods` stays, and says whether the folder is known.

## How it works

- **The list opens without signing in.** The movie gets two empty categories, says that it is ready, and then gets the button for the list as if the player had pressed it. If the player leaves the list, the whole page closes, as behind it is only what one could load.
- **In the menu that stops the game one can only look**, as in the original: its movie has a smaller mode for that, without the buttons. Calls of other movies change nothing there either.
- **Each change is written at once**, and the list is read again from the disk. When the page closes after a change, the original's message says that the game starts again. It has one button, `$OK`. So it is no question in the original, and is none here.
- **What is wrong is said where the original has the words of a mod's author**, beside the list. This text field is as large as half of the screen and scrolls.
- **The texts that the original does not have are in English only.** Its files of translations have no such texts.
- **Limits** are 254 plugins and 4,096 light ones, both with those of the game itself. A plugin is light by its name or its flag. The numbers are always shown, and from 20 and 100 on also how many are left. A plugin above the limit is not turned on, and the player is told why.

### What is safe about deleting

- `ModFolder::delete` is the only thing that deletes files of mods. It looks at each place again, right before it deletes.
- A file has to lie in `Data` after all links to folders are followed. `Data` itself may be a link, as some tools for mods make it. If a file is a link, only the link goes.
- The manifest of the mod is the only file outside of `Data`, and only if its folder lies in that of the game.
- The plugins of the game, its add-ons and creations stay, and so do all archives with their names, whatever a manifest says.
- The question names each file: twelve at a time, with `$NEXT` and `$CANCEL`, and then `$No` and `$Yes`. `$No` comes first, as in the original.

## `HandleAsyncCallbackResults`

Read completely (0x140b70390, 15 KB). It handles what the service answered: progress and end of downloads, subscriptions, ratings, reports, pictures, categories, accounts, legal texts. Only two parts have to do with the disk:

- Its last step fills the list and says `onInitDataComplete` once nothing is waited for. That is `HasMods::open_mods` now.
- After a download it unpacks the archive, writes the manifest and turns the plugins on. Without downloads, nothing leads there.

So no work is left in it. Its row is `dropped` and says so.

## Proof

**C1**, `crates/f4-oracle/tests/menu_mods/`: the game's own `MainMenu` and `PauseMenu` with its own `ModManager`, `PluginsFile` and the part of `TESDataHandler` that orders plugins, in the real movies in the game's Flash player, beside ours. Each has a folder of its own on the disk with the same made-up mods.

| Test | What is equal |
|---|---|
| `players_change_their_mods_the_same` | After each of ten things that a player does: what the movie called and what was asked; the lines of the list, with order, names, sizes, checks and which cannot be used; which line is chosen; and **all files of both folders**, byte for byte, so also `Plugins.txt` and what was deleted. 8 games, or others with `F4_MOD_GAMES=1..200` |
| `a_plugin_that_needs_nothing_stays_off` | A fault of the original, and that ours does not have it |
| `the_page_waits_for_the_plugins` | Both wait with closing until the plugins are read |
| `the_menu_that_stops_the_game_only_shows_the_list` | The same list, and no change |
| `the_order_stays_when_a_mod_is_deleted` | The order of the rest, if the file has another one |
| `the_page_says_what_is_wrong` | Only ours: the texts in the real movie |

It needs the profiles `exe` and `base` (`Fallout4 - Interface.ba2`). Beside the code there are 11 tests that CI runs.

What stands for the rest of the original: files and folders (`BSSystemFile`, `BSSystemDir`, `fopen_s`), signing in, which goes on as after a login where nothing can be loaded, and `RemoveListFile` without freeing memory. `UpdateModManager` runs without `HandleAsyncCallbackResults`.

**What the comparison found in ours:** after a mod was deleted, the order came from `Plugins.txt` again and not from what the player saw. The two differ if the file has a plugin in front of its master.

### Planted errors

22, one at a time, against the tests that CI runs and 24 games. 21 were found.

| Planted | By CI | By the game |
|---|---|---|
| The order of the player reversed; turning off does nothing; sizes without archives; `$No` agrees | yes | yes |
| Places from 0; what cannot be used listed first; no limit; only direct users; files outside of `Data`; links followed; files of the game go; later pages of files not shown; lost texts not noticed; a cut archive counts as whole | yes | no: these are ours, or the movie sorts |
| A wrong order looked for above | yes | yes, by the test for the texts |
| Deleting without the answer; what is gone stays in `Plugins.txt`; no message that the game starts again; closing while plugins are read; changes in the menu that stops the game | no | yes |
| After deleting, the order of the file instead of that of the player | no | at first only in one of about 30 games, now by `the_order_stays_when_a_mod_is_deleted` |
| The text is not shown again if the movie hides it for the same line | no | **missed**: the movie was never seen to do that. The check is there in case another movie does |

### Not tested

- Real mods, a real manifest and a real `Plugins.txt`, as there are none here.
- On Windows. Links there are not tested either.
- The mouse on this page, and how it looks on a screen: only the place and size of the text field were read from the movie.
- `UpdateModManager` itself (0x140b60360), as a stand-in does the same without the service.
- `SetLibraryFreeSpace` is never called: the movie hides the free space on PCs.

## Rows for CHANGES.md

| What | The original | Here | Test |
|---|---|---|---|
| A plugin that the game cannot read | Is in the list like any other that cannot be turned on, which says that files are missing | The page says that it cannot be read, and why; also if it is for a newer version | `what_cannot_be_used_is_last_and_says_why` in `crates/f4-ui/src/menus/mods/shelf/tests.rs` |
| A plugin in front of one that it needs | Says nothing | The page says what it has to be below | `a_wrong_order_is_said`, same file |
| A plugin that needs itself through others | The game never ends when it starts | The page says so, and the plugin cannot be turned on | `what_cannot_be_used_is_last_and_says_why` |
| An archive of a mod that is missing or damaged | Says nothing; things have no model or no text | The page names the archive | `plugins_say_what_is_wrong_with_them` in `crates/f4-platform/src/mods/folder.rs`, `missing_archives_are_said` |
| Too many plugins | Some get the same numbers, and the game breaks | The page shows how many there are, and turns on no more than can be | `nobody_can_turn_on_more_than_the_game_loads` |
| A plugin that is turned off, but needed by another | Is loaded all the same and says nothing | The page says who needs it, and that it is loaded | `who_needs_a_plugin_is_said` |
| Turning on a plugin that needs no other | It looks turned on until the game starts again | The list shows at once that it stays off, and the page says why | `a_plugin_that_needs_nothing_stays_off` |
| Deleting a mod | Asks without saying which files go; a manifest can name files anywhere in the game's folder, also the game's own | Names each file, and deletes only in `Data`, never outside through a link, and nothing of the game itself | `only_files_of_the_mod_are_deleted`, `links_are_not_followed_out_of_the_folder` |
| The page with mods | Begins with signing in at Bethesda.net | Begins with the list of plugins | `players_change_their_mods_the_same` |

One row of `1-drops2` (manifests with paths out of the game's folder) is narrower now: only files in `Data` are deleted.

## Ledger

74 rows: 28 `ported`, 42 `dropped`, 4 `generated`, given to `cargo xtask mark -` as one list. All of `MainMenu_ModManager.cpp` is closed, and also `GetModFileSize`, `IsCCFile`, `IsDLCMasterFile` and `IsDLCMasterOrCCFile`. Dropped with "no Bethesda.net" are also those for a mod as a whole (`InstallMod`, `UninstallMod`, `DoDeleteMod`): the movie calls them only for entries with a title from the service. `CreationClubMenu` was dropped before.

## The rules of `rust-port` that were checked

The whole diff was read against `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `trait-`, `conv-`, `doc-`, `num-`, `mem-`, `coll-`, `closure-`, `test-`, `unsafe-`, `proj-`, `lint-` and last `anti-`.

Repaired: reading the folder kept three results beside each other and is now one function with `?` (`err-question-mark`). Files that are deleted were looked up in a list and are now in a set, as a manifest can have thousands (`coll-set-membership`). The length of a header was taken from the file without a limit (`mem-with-capacity`). A folder `Data` that is not there counted as empty, which would have deleted `Plugins.txt`; it is an error now. The movie could name any file in `Data` to be deleted, and now only plugins of the list. The message about a plugin that cannot be read gave the original's reason, which is another one.

Left aside: `type-no-stringly`, as the movie names functions and plugins by text; `test-proptest-properties`, as a game takes a fifth of a second and goes by a number that can be repeated.

## Slices that should follow

1. Joining: the `Host` for the engine. `f4_platform`'s `Folders` has both folders.
2. The archives that the settings name and that are missing (`Files::problems`) belong to no plugin, so this page does not show them. Whoever starts the game could say so in a message box.
3. Translations for the new texts, if the owner wants them.
