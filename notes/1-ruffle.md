# 1-ruffle: can Ruffle run the menus? (U0b, M8.1, session 1)

Dependencies: none for the workspace. The experiment is a workspace of its own in `experiments/ruffle`, with Ruffle (HANDOFF.md section 4) at commit `895b360e` of 1 January 2027 and what it brings along.

## Recommendation

**Use Ruffle, and do not port Scaleform.** All 46 menus that the game itself can open do the same in Ruffle as in the game's own player, and so do the two mods. With a made-up game behind them, so do all tabs of the Pip-Boy, a container, the list of saves and messages in the HUD. Ruffle needs small changes for this: 84 lines so far, in six files. A port would be 18,532 functions.

"The same" means what scripts do: what is shown where, which functions of the game are called with what, which files are loaded, which errors happen. **Pictures were not compared.** Nothing that we saw speaks against them, but they are what the next session has to settle.

What it costs:

- A copy of Ruffle with our changes that has to be kept up to date. I would keep it as patches in our repository and not wait for Ruffle to take them: most of them make it differ from Flash on purpose.
- Java on the computer that builds it, as Ruffle compiles its own ActionScript with Adobe's compiler. Players do not need it.
- About 160 more packages and 2.5 minutes for the first build.

## Which menus work

Each menu was opened in both players as the game does it, ran for a second, and then got clicks on every text and keys. Nothing of the game was behind them in this, so that lists are empty. The next section fills them.

| Result | Menus |
|---|---|
| The same in Ruffle as it is (14) | ButtonBarMenu, Console, CursorMenu, DialogueMenu, FaderMenu (both), FavoritesMenu, LoadingMenu, MultiActivateMenu, PipboyOpeningSequenceMenu, PlayBinkMenu, PowerArmorHUDMenu, PromptMenu, VignetteMenu |
| Work with translated texts (24) | BarterMenu, BookMenu, ContainerMenu, CreationClubMenu, CreditsMenu, ExamineConfirmMenu, ExamineMenu, LevelUpMenu, LockpickingMenu, LooksMenu, MainMenu, PauseMenu, PipboyMenu, ScopeMenu, SitWaitMenu, SleepWaitMenu, SPECIALMenu, StreamingInstallMenu, TerminalMenu, TerminalMenuButtons, VATSMenu, VertibirdMenu, WorkshopMenu, Workshop_CaravanMenu. Without them, they run but show `$CANCEL` and the like, and arrange themselves by that |
| Works if numbers that are none are ignored (1) | HUDMenu. Otherwise two of its meters vanish until the game sets them |
| Work if hidden clips stop (6) | HolotapeMenu with Automatron, AtomicCommand, Grognak, PipFall, RedMenace and ZetaInvaders |
| Works if functions may have surplus arguments (1) | MessageBoxMenu. Otherwise one of its functions fails in every frame |
| Do not work in the game either (2) | SafeZoneMenu, TutorialMenu: ActionScript 2 |

BarterMenu and ContainerMenu also need the change of focus: without it, a click on plain text makes their script call itself without end, and Ruffle crashes. LevelUpMenu and StreamingInstallMenu need surplus arguments too: StreamingInstallMenu asks the game for nothing otherwise.

**All movies:** of the 349 in the archives, 344 run in both players. After a second, 303 of them are the same in Ruffle as it is, and 335 with our changes. The other nine:

- BarterMenu, ContainerMenu and GJ_Defrag, opened without the game's functions: a script of a frame ends with an error, and the game's player stays there while Ruffle goes on. With the functions, as menus, they are the same.
- Main_CreationClub: two clips ask for a variable called `null`, which is an error in Flash only.
- Grognak without the game's functions: the game's player reports an error that Ruffle does not.
- Four files with fonts: their sample text has `<=>` in it, and Scaleform takes it for a tag.

Of the five that do not run in both, four do not run in the game. `TextEntry.gfx` runs there and not in Ruffle, as its file does not say that it has ActionScript 3. No menu of ours opens it by itself.

## Menus with things in them

The scripts of `f4_oracle::scaleform::scripts` hold whole conversations with both players: the game answers the calls of the movie, puts items into its lists and presses keys. At each look, everything that is shown and every call was compared.

| Conversation | Looked at | Things shown | Result |
|---|---|---:|---|
| Pip-Boy, with mouse and keyboard, and with a gamepad | All 16 tabs, each time | 126 to 508 | The same with four changes of Ruffle, below |
| Container | 2 times | 471 | The same |
| Main menu with its saves and settings | 3 times | 781 to 817 | The same |
| HUD with messages | 2 times | 332 and 339 | The same |

They found four things that empty menus do not show, each of which would have broken the Pip-Boy: a frame that is not there ended the script of the quests, `colorTransform = null` ended another one, and two measures of texts put the title and its brackets up to 81 pixels too far right.

**The script extender:** the object `f4se` that F4SE puts at the root, with a made-up plugin that has one function, works in PipboyMenu, HUDMenu, MainMenu and ContainerMenu.

## Mods

| Mod | How it gets into the HUD | Result |
|---|---|---|
| HUDFramework 1.0f | See below | Loads, finds its place, takes messages, keeps those that come too early, moves, scales and fades what it has loaded, switches to power armor and back, and runs the scripts that come within messages with a compiler of its own. The same log in both players |
| Immersive HUD 3.0 | HUDFramework loads its movie, and passes its messages on | Hides and shows the parts of the HUD by its settings, as in the game's player |

**How they talk to it.** The scripts of both use nothing of F4SE for menus. HUDFramework asks for its version once and then does the same either way ("TODO" in its source). So there is one way, and it was tried in both players:

1. Numbers go as `Message.Show`, whose text begins with `|`. Words go through `Game.ShowPerkVaultBoyOnHUD`, which takes any text and passes it to `SWFLoad` of the HUD's `PerkVaultBoy_mc`.
2. In the movie, HUDFramework gets them in `callback`. Immersive HUD gets its own in `processMessage`.

**What is missing in the package that we have:** nothing in it loads `HUDFramework.swf` or calls `callback`. `SWFLoad` of the game's HUD does load the file, but then wants to write the variable `SwfLoaderURL` into it and fails, in both players with the same error. So I conclude that the package for players has a changed `HUDMenu.swf`. I have not seen it. In its place, a few lines of our own load the mod into a copy of the HUD (`Injector.as`), also in both players, and the class `HUDMenu` in this copy allows new variables. The tests call `callback` themselves.

**One difference:** HUDFramework has a picture that it links to the class `bg` and makes as `BG`. Scaleform finds it, Flash and Ruffle do not, and show an empty clip. The mod puts it where it cannot be seen. If more mods do this, it is a small change.

**What no menu here can show:** neither mod replaces a whole menu, as FallUI or DEF_UI do. Nor was a movie of a mod there that uses the object `f4se`. Menus of the game's own size and kind work, so that I expect others to, but that is a guess until one was tried.

## What had to be added

**Outside of Ruffle**, through its ordinary interfaces:

| What | How |
|---|---|
| The classes `scaleform.gfx.*` | ActionScript of our own, put into each movie in front of its own classes, where the first of a name counts. Menus use `Extensions` (63 movies), `TextFieldEx` (34), `InteractiveObjectEx`, `FocusManager`, `MouseEventEx` and the like less often |
| Functions of the game, and variables | `ExternalInterface` of Flash |
| Files from archives | A `NavigatorBackend` |
| Fonts | The movies of `FontConfig.txt`, whose fonts Ruffle takes under the names that menus use, such as `$MAIN_Font` |
| The event `render` | `Player::render_no_draw` after each frame. Most menus arrange themselves only then |

**In Ruffle** (`experiments/ruffle/ruffle.patch`, 84 lines added and 58 removed):

| What Scaleform does | Lines |
|---|---:|
| Translates text that begins with `$` when it is set | 20 |
| Ignores a place, scale, turn or transparency that is not a number. Flash takes it, and the meters of the HUD vanish | 25 |
| Reports nothing if a script goes to a frame that is not there. It does not even look whether the name was found | 8, and 43 removed |
| Takes `colorTransform = null` for the colors as they are | 5 |
| Counts the places of letters (`getCharBoundaries`) from the beginning of their line, and that of a line (`getLineMetrics`) from the beginning of the text | 9 |
| Stops clips that are hidden, if the movie asks for it | 10 |
| Lets functions have more arguments than they take | 1, and 6 removed |
| Does not give the focus to text that one can only read, when it is clicked | 2 |
| (A mistake of Ruffle: a counter goes below zero if a movie imports from one with scripts, as all menus do for their fonts. This stops a debug build) | 4 |

All but the last could not stay outside: translation would need a look at every text in every frame, and the others change what the machine for scripts does.

**Still different, and not changed yet:**

- `TextFieldEx.setVerticalAlign`, `setVerticalAutoSize` and `setTextAutoSize` are kept but do nothing. Names of things that one looks at stand 62 pixels too high in the HUD. Long texts are not made smaller. This is the largest piece that is left, and it has to go into Ruffle's text fields.
- Widths of texts differ by up to a pixel each, so that a bar of eight buttons is 6.5 pixels wider. Flash rounds to whole pixels. Areas for the mouse around text are 2 pixels higher.
- A clip that a script makes starts one or two frames later.
- A text of nothing but spaces has no width in Ruffle. In the Pip-Boy, this moves only names of tabs that are empty.
- A variable called `null` on a clip is an error in Ruffle. CreationClubMenu has 16 of them in its first second, and nothing else comes of it.
- `FocusManager.findFocus` and `moveFocus` find nothing. Only the parts of CLIK use them, for gamepads.
- **Ruffle has no limit for functions that call themselves.** In Flash this is an error of the script. In Ruffle the whole program ends. A mod with such a mistake would crash the game, so this should be added.

## Building

- **Licence:** MIT or Apache-2.0, as ours.
- **Packages:** 211 for Ruffle's core on Linux, 237 with those that only build it. For all platforms 267, of which our `Cargo.lock` does not know 158. None wraps C or C++, and none brings a library for the computer.
- **`cargo deny`** is not installed here, so I read the licences out of `cargo metadata`. Our `deny.toml` would need an exception for `simple_asn1` (ISC), and permission for four addresses at GitHub, as Ruffle and three of its packages are not on crates.io.
- **One clash:** Ruffle wants `thiserror` 2.0.21 exactly, through `flash-lso`, and we want 2.0.27 or later. Cargo refuses both together. The next commit of `flash-lso` has 2.0.27 and is used here with a `[patch]`. This can come back with every update.
- **Java** is needed to build: version 8 or later has to be there as `java`. CI and the owner's PC would need it, or we keep the compiled classes, which is a binary file.
- **Time:** 2 minutes 25 seconds for everything in release from nothing on 4 cores, and 55 seconds after a change in Ruffle's core.
- **Drawing:** Ruffle's own renderer uses `wgpu` 30, and we use 31. It was neither built nor tried. Either it is moved to 31, or we write a `RenderBackend` of our own, which is one trait with about 20 functions.

## Speed

Release, 2,000 frames of the HUD with both meters moving, without drawing, on this cloud machine. Two runs:

| | The game's player | Ruffle |
|---|---|---|
| HUD, half of the frames below | 0.16 and 0.24 ms | 0.51 and 0.74 ms |
| HUD, 99 % below | 0.33 and 0.31 ms | 0.93 and 0.99 ms |
| HUD with both mods, half below | 0.23 and 0.32 ms | 0.63 and 0.88 ms |
| Opening the HUD | 26 ms | 102 ms |
| Opening the main menu | 22 to 33 ms | 115 ms |

Ruffle takes three times as long. Of the 16.7 ms that a frame has at 60 a second, this is 4 to 6 %, and menus can have a thread of their own. Opening includes reading all fonts anew each time, which need not be.

## Proof

17 tests in `experiments/ruffle/tests/players`, all ignored as they need the game's files, and two of them the mods. They compare with the game's own player and not with values of ours:

| Test | What is the same |
|---|---|
| `menus_do_the_same_when_they_are_opened` | 46 menus: the tree of all that is shown, calls, files and the number of errors after a second |
| `clicks_on_texts_reach_the_game` | A click on each text that can be seen, in 40 menus: the calls after each, and the tree at the end |
| `keys_and_names_of_actions_reach_the_game` | 12 keys and 14 names of actions in each: answers, calls and tree |
| `a_typed_command_reaches_the_game` | Letters, Enter and the wheel in the console |
| `the_hud_shows_what_the_game_tells_it` | Meters, ammunition and subtitles that are set from outside |
| `texts_are_translated`, `what_flash_does_not_allow_is_no_error` | The changes in Ruffle one by one |
| `movies_do_the_same` | One of eight movies, or all 349 with `F4_ALL_MOVIES` |
| `credits_roll_with_their_fonts`, `letters_are_added_to_a_story` | Text that is put together from pieces of HTML |
| `every_tab_of_the_pipboy_is_the_same`, `a_container_is_the_same`, `saves_are_the_same`, `a_message_in_the_hud_is_the_same` | See "Menus with things in them" |
| `menus_can_use_what_the_script_extender_adds` | What `f4se` has, and two functions of it |
| `mods_in_the_hud_do_the_same`, `the_hud_without_changes_refuses_the_mod` | See "Mods" |

Differences whose reason is known are let through by `Difference::reason` in `compare.rs`, each with its limit: widths of texts, heights of text fields, clips that start late and what is in them, edges of a 20th of a pixel, spaces, text at the bottom of its field, and ends of lines. Everything else fails.

9 more tests need no files: they check the comparison itself, the translations, and the values on their way.

**Planted errors.** With Ruffle as it is, 9 of the 10 tests that there were at first failed, and only the one for the console passed. 13 errors were planted in the experiment: no fonts, no event `render`, the safe edge turned, no functions of the game, the wheel turned, hidden clips that go on, the rest of a `$$` text lost, half as many frames, the screen turned, calls without arguments, Enter as Escape, HTML added as Flash does it, and a file of the mod that is not found. 12 of them made a test fail at once.
The one for HTML was missed. The test that I wrote for it also found a mistake of mine: line breaks were lost. Both are repaired.

Five more were planted for the conversations: objects that the game does not keep, lists that are not emptied first, answers in the wrong order, no `f4se`, and no pictures. All five were found.

**The game's player needed one thing** to be compared: a clock that goes on, as it stands still in tests.

**To run them:** `experiments/ruffle/get-ruffle.sh` gets Ruffle into `private/ruffle` and changes it, and then `F4_MODS=<folder> cargo test --release -- --include-ignored` there. CI does not build the experiment. `cargo run --release --example menus`, `scripts`, `movies` and `speed` show the numbers above.

**Run:** `cargo fmt --check` and clippy with `-D warnings` for the experiment and the workspace's format; the 17 tests and the 9 small ones in debug (12 seconds, four at once) and release, each in a process of its own; `movies_do_the_same` over all 349 movies; `xtask tidy` and `xtask ledger`. Profiles: exe, base, dlc. Nothing of the workspace was changed, so that its own tests were left to CI.

**Checked against the skill rust-port:** `test-`, `unsafe-`, `num-`, `err-`, `api-`, `name-`, `doc-`, `lint-`, `proj-` and `anti-`. Repaired: missing documentation of public fields, a function that was public for no reason, tests without files beside the code, and dependencies built without optimization in debug. Left aside: `err-custom-type` and `err-no-unwrap-prod`, as the experiment is only for tests and its errors are only printed; `api-avoid-statics` for the clock, as the game's function for it has no arguments; `test-integration-dir`, as tests in `f4-oracle` would bring Ruffle into every build; and the rule that only `f4-oracle` has `unsafe`, see "Decisions".

## Not tested

- What is drawn: no pixels, no filters, no pictures of the game (`img://`, for which an empty one is loaded), no shader of the Pip-Boy's screen.
- Conversations with the other menus, such as workshop, terminal, barter and crafting: `f4-oracle` has no scripts for them yet.
- Sticks of a gamepad, sound, several menus at once, languages other than English.
- The games of holotapes only run side by side for a second and with some input. They roll dice, and each player has its own.
- Whether the real HUDFramework for players works, as its `HUDMenu.swf` is not here.
- Windows. Wine was not used.

## Decisions

- **One process for both players.** `f4_oracle::player` was made for it, and `compare.rs` can look at both trees at once.
- **The questions are asked by ActionScript** (`Questions.as`) that is put into each movie and leaves the screen in the first frame. Ruffle gives programs no other way to objects of a script.
- **The changes ask the program through `ExternalInterface`**, so that the experiment also builds with Ruffle as it is. In the real thing this should be an interface of its own.
- **`unsafe` in the experiment** (`both.rs`): the game's player needs a clock that goes on. `imports.rs` of `f4-oracle` answers `GetTickCount64` always with 0, and was not mine to change. M8.2 should give it a clock that tests can move. Everything that moves by `getTimer` stands still in tests of `f4-oracle` until then.

## For other files

- HANDOFF.md, section 4, row "Scaleform", and section 9 ("Ruffle with the game's menus" was untried): Ruffle runs them, see here.
- CHANGES.md: no rows, as nothing is ported. No `mark` commands.

## What should follow

1. **Pictures (session 2 of M8.1, or the start of M8.2).** Draw the HUD and the main menu with Ruffle into a picture of our renderer, and let the owner compare them with the game by eye. This decides between moving Ruffle's renderer to `wgpu` 31 and writing one. It is the only thing left that could still speak against Ruffle.
2. Text fields: alignment at the bottom, and texts that shrink.
3. A limit for functions that call themselves.
4. Conversations with the menus that have none yet.
5. A mod that replaces a whole menu, as soon as the owner has one for the tests, and the HUDFramework that players install.
