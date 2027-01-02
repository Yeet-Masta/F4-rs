# 2-save-manager: saves as the player sees them (V1d)

**Dependencies:** nothing new from outside. `f4-save` uses `thiserror`, and `f4-game` uses `bitflags`, `f4-formats` and `f4-save`, all of which the workspace has. `f4-oracle` tests `f4-game` now. So these files outside of the brief have one to three new lines each: `Cargo.toml` of the workspace (an entry for `f4-game`), those of the three crates, `Cargo.lock`, and `lib.rs` of `f4-game`.

## Result

**`f4_save::files`**, the files:

- `name`: a new name (`NewName::file_name`), and what a name says: the kind, its number, and whose save it is.
- `character`: `CharacterId` is a random number with two marks, for mods and for survival. The same character has other numbers and limits for each combination. `Character` has the name for menus.
- `slots`: the number of the next save, and which older one it replaces.
- `folder`: the list from the newest, who has saves, what a menu shows about one, its picture, and writing. Only the beginning of a file is read for a list. A file is written beside the old one, synced, and then takes its place. The old one becomes `.bak`.
- `Saves` puts these together for the running game: save, save over, load, delete, the last quicksave, and what is loaded after death.
- `history`: the lines that `bUseSaveGameHistory` asks for.

**`f4_game::load`**, when and in which order:

- `Obstacles`: 18 things that are in the way of saving or loading.
- `Requests`: what keys, menus and scripts asked for, and in which frame it is done. An autosave waits 3 frames, then its message is shown, and 2 frames later it is written.
- `Question`: mods in a save without them, and missing plugins, with the text.
- `LoadStep::ORDER` (43 steps) and `SaveStep::ORDER` (18).
- `Made::fate`: which references that the game made are deleted after loading.

## Proof

14 tests in `crates/f4-oracle/tests/save_manager.rs`, all ignored, as they need the executable or saves. 34 more in the two crates need nothing.

- **C1, a whole game:** sessions of up to 40 deeds (save in each way, save over, delete, load, mods come and go, survival, another name, open the list) leave the same files with the same names, numbers and backups, and the same save to load after death. 250 sessions each time. 5,000 were run once.
- **C1, names:** 5,000 new names, and 20,000 names that are almost right.
- **C1, lists:** 600 folders: the order, whose saves they are, the characters with their names, the last quicksave, and which autosave the next one replaces.
- **C1, requests:** 3,000 runs of up to 30 frames: the same actions in the same frames.
- **C1, obstacles:** each of the 18 alone, in every way in which the game sees it.
- **C1, questions:** 72 combinations, with the text.
- **C1, order:** the game's `LoadGame`, `EndLoadGame` and `SaveGameOnMemory` run, with each step replaced by one that writes down its name. They give `ORDER` exactly.
- **C1, leftovers:** all 512 combinations.
- **B:** the four saves are listed, and have the header and picture that `f4_formats` reads.

What is replaced: functions of Windows, the object for an open file, the contents of a save, and who asks the player. The header of made-up files is not read by the game there. `saves.rs` does that.

**Planted errors:** 35, each in a place of its own. 34 were found at once. The missed one, which of two autosaves with the same number is replaced, has a test on both sides now, which finds it. Three are found only by the tests without the game: a `-` in front of an identity, empty files, and the words of the history.

## For whoever joins this with the game

- Each part of the game sets the `Obstacles` that it knows. `f4_ui` says whether the open menus allow saving (`MENU`).
- `Saves::save` takes a function that makes the whole file. It gets the number for the header. `PlayTime::text` and `Moment` give the two fields of the header that are not plain.
- `Requests::update` is called once in each frame without a loading screen. Whether a save is allowed is asked when its action comes, and `Notice::cannot` has the answer if it is not.
- A step of `LoadStep` belongs to the crate that it names. Nobody calls them yet: `2-save-load` has the contents.

## Left out of the order

These calls of the original have no step: lists of jobs are emptied, settings of old scripts and the depth of field are reset, V.A.T.S. forgets its commands (after it was left already), lights and garbage of the scene are dropped, traps and the camera in water are updated once, and instances of quests are chosen anew. The last belongs to `2-quests`.

## Decisions

- **The header is read a second time here.** `f4_formats::save::read_header` is private and needs the whole file. It should become public and take the beginning of a file, and then `Summary::read` can go. I did not change it, as it is not mine.
- **Who is played is always somebody.** The original has 0 for nobody, and then shows and counts the saves of all. Here, `CharacterId::default()` only has the saves that name nobody.
- **No thread for writing and listing.** The original has one with a queue. A list of 1,000 saves is a folder and 1,000 short reads.
- **Names are not checked for folders.** A name typed in the console may have `..\`, as in the original.

## Rows for `CHANGES.md`

**Changed:**

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Two quicksaves in the same second, also two autosaves with the same number or two exitsaves | Have the same name, so the second is deleted right after it was written | Stays | Who presses the key twice | `two_quicksaves_in_the_same_second_leave_one` in `crates/f4-save/src/files/tests.rs`; the original in `the_game_loses_the_second_quicksave_of_a_second` |
| A save with a name from the console, as the first one after loading | Has the number 0, and the next one begins with 1 again | Goes on from the newest | Who saves in the console | `numbers_go_on_from_the_newest`; the original in `the_game_forgets_to_look_for_a_number` |
| A save over another character's | Reads memory that was freed, and deletes a file with whatever name is there | Deletes the one that was chosen | Nobody, if menus only offer one's own | none |
| A long name of a character with marks for mods or survival | Cut at 25 bytes, also in the middle of a letter | Cut in front of that letter | Names in Cyrillic or Chinese | `no_letter_is_cut_in_half` |
| Saves that were changed at the same moment | In an order that depends on the number of files | By name | Who copies saves | `saves_are_listed_from_the_newest` |
| The list of characters | In the order of a hash table | Who was played last comes first | Everybody with several characters | `everybody_with_saves_is_there_once` |
| `iSaveGameBackupCount` of 0, and a save over one with the same name | The old one stays, and the new one is left as `.tmp` | The new one takes its place | Who sets it | `older_versions_move_on` |
| A newest save that is broken | The next one may get the number 0 | Goes on from the newest that can be read | Nobody | none |
| `iAutoSaveCount` of 0 | Crashes | Cannot be: the setting is `NonZero` | Whoever reads the setting has to choose 1 | none |

**Found, not changed:**

| What | Why |
|---|---|
| Exactly ten missing plugins are followed by `...`, as if there were more | It is only a text |
| A character with mods or in survival gets a new identity when the player confirms the same name again, as the game compares it with the name for menus (`Nora [Modded]`) | It changes which saves belong together |
| Quick loading does not ask about missing plugins | The player may rely on it |

## Ledger

148 rows of `ledger/game-savegame.csv` are marked, with `cargo xtask mark - < marks.tsv`; the rows of this branch show what was given. Two things to know:

- `StartLoadGame`, `EndLoadGame`, `StartSaveGame` and `EndSaveGame` are `ported` as `LoadStep` and `SaveStep`: that is the order. What the steps do have rows of their own elsewhere.
- **Six rows of the slice stay `todo`**, as nothing of ours does their work yet: `RevertUIFromBadSave` 0x140cf3980 and the two answers to questions, 0x140cf8840 and 0x140cf8870, belong to the pause menu. The locations around a cell, 0x140cf4260, and triggers that notice anew, 0x140cf5880, need the loaded world. 0x140cf55b0 looks for a reference among what a base container has.

## Not tested, and open

- On Windows. Renaming and the time of a file are `std`'s.
- The running game: nothing here is called by `Game` yet.
- On Linux, a save whose name ends with `.FOS` is listed, and then not found. The game never makes one.
- `history` and the check for a version that is too new are only compared with text and numbers from the C++.
- Names that begin their identity with a sign or `0x` are read by the game as numbers. No name of the game's has one, and the test leaves them out. So does it with a `-` in the first word.
- Obstacles were tried one at a time.

## Slices that should follow

- The pause menu with its list (`2-map-interface`, `UISaveLoadManager`), on top of `Folder` and `Saves`.
- Joining `Requests`, `LoadStep` and the contents of `2-save-load` in `Game`.
