# 1-scaleform-start: the game's own Scaleform in tests (U0a, M8.0)

No new dependency from outside. `f4-oracle` has `flate2` among its dependencies for tests now, which HANDOFF.md section 4 names and `f4-formats` uses already: one line each of its `Cargo.toml` and of `Cargo.lock`.

## Result

`f4_oracle::scaleform` starts the game's own player as the game does, with the owner's fonts and English texts, on one thread. `f4_oracle::player` has the answers as plain data, without a word about Scaleform, so that M8.1 can compare Ruffle with them.

| Question | With |
|---|---|
| Open any movie of an archive, or a menu as the game opens it | `Scaleform::open`, `Scaleform::open_menu` with one of `MENUS` |
| The tree of what is shown: name, class, place, size, turn, transparency, text, frame | `Movie::shown` gives `Shown` |
| Variables by path, read and set | `Movie::variable`, `Movie::set_variable` |
| Calls from the movie to the game, with their arguments | `Movie::take_calls`. `Movie::answer` sets what a function gives back |
| Calls into the movie, with arguments and result | `Movie::call` |
| Mouse, wheel, keys, typed letters | `Movie::handle` |
| Errors of scripts, and what they `trace` | `Movie::take_messages` |
| Files that the movie loads by itself | `Movie::take_requests` |
| The names of the functions that the game offers to a menu | `Scaleform::functions`, from the game's own code |

`open_menu` does what `BSScaleformManager::LoadMovie` and `SWFToCodeFunctionHandler::RegisterCodeObject` do, in their order: first frame, functions into `BGSCodeObj`, `onCodeObjCreate`, `SetPlatform`, size of the screen, `SetSafeRect`. The list of menus (movie, path of the object, scaling, function that names the calls) is from their constructors.

## Which movies run

Of the 349 `.swf` and `.gfx` files in `Fallout4 - Interface.ba2` (308), `DLCCoast - Main.ba2` (16), `DLCNukaWorld - Main.ba2` (17) and `DLCRobot - Main.ba2` (8), **345 open and run 30 frames**, and a second run in the opposite order gives the same answers. The archives of the three workshop add-ons have none.

**Four do not**, all in `Interface\Exported`: `Placeholder.gfx`, `RaceSex_menu.gfx`, `SafeZone.gfx` and `TutorialMenu.gfx`. They have ActionScript 2, and the game starts Scaleform with ActionScript 3 only. Scaleform says "AS2 support is not installed". So `SafeZoneMenu` and `TutorialMenu` cannot open their movies in this version of the game either.

## What menus call at their start

Within the first 30 frames, without a game behind them. Calls before the first frame of the game are marked with *.

| Menu | Calls |
|---|---|
| BarterMenu, ContainerMenu | `onIntroAnimComplete` |
| CreationClubMenu | `InitCreationClub` |
| CreditsMenu | `requestCredits`*, `getScrollSpeed`*, `closeMenu` (in every frame, as there are no credits) |
| DialogueMenu | `registerObjects`* |
| LevelUpMenu | `RegisterPerkGridComponents`*, `GetXPInfo`* |
| MainMenu | `InitLoginObject` |
| MultiActivateMenu | `registerObjects`* |
| PipboyMenu | `PopulatePipboyInfoObj`* |
| PipboyOpeningSequenceMenu | `PlaySound` |
| SPECIALMenu | `initMenu`* |
| StreamingInstallMenu | `RequestRefreshInstallProgress` |
| TerminalMenu | `GetDisplayRate`* |
| HolotapeMenu: Automatron, AtomicCommand, Grognak, PipFall, ZetaInvaders | `registerSound` (2, 14, 7, 9 and 5 times), `playRegisteredSound` |
| HolotapeMenu: RedMenace | `registerSound` (7 times), `stopRegisteredSound`, `playRegisteredSound` |

No calls: BookMenu, ButtonBarMenu, Console, CursorMenu, ExamineConfirmMenu, ExamineMenu, FaderMenu (both), FavoritesMenu, HUDMenu, LoadingMenu, LockpickingMenu, LooksMenu, MessageBoxMenu, PauseMenu, PlayBinkMenu, PowerArmorHUDMenu, PromptMenu, ScopeMenu, SitWaitMenu, SleepWaitMenu, TerminalMenuButtons, VATSMenu, VertibirdMenu, VignetteMenu, WorkshopMenu, Workshop_CaravanMenu.

Files that they load by themselves in this time: HUDMenu `Components/ConditionClips/Condition_Head.swf`; MainMenu, PauseMenu and CreationClubMenu `Main_LoginHelper.swf`; the games of holotapes their `…Assets.swf`, often `fonts_programs.swf`, and one to three files `xml/….xml`.

## Proof

15 tests in `crates/f4-oracle/tests/scaleform/`, all ignored as they need the executable and the four archives.

- **The control:** 246 movies have no scripts, so their files alone say what is shown. The test reads these itself (`swf.rs`) and compares 4,484 frames with 6,842 things, 497 of them with a name: number, order, name, place, size, turn and transparency are the same to 1e-6. This covers the main timeline, not what is inside of clips.
- Answers that follow from ActionScript: `join`, `indexOf` and `length` of a list that the test made.
- Somebody types a command into the console, and the game gets it. A click hits "CANCEL" and "OK" where `shown` has them. The wheel scrolls the console.
- `SafeX` and `SafeY` have the defaults of `fSafeZoneXWide` and `fSafeZoneYWide`, and a movie of 1280 x 800 is stretched.
- The names of the calls of V.A.T.S. are those of the C++.
- Code, file opener, screen size and random numbers of the game are as before afterwards.

19 errors were planted in the code that asks, and 18 of them make a test fail now: a child left out, width for height, memory not put back, another mouse button, another keyboard, signed numbers as unsigned, no scaling, arguments shifted by one, the wrong kind of message, no `onCodeObjCreate`, no `SetPlatform`, no `SetSafeRect`, the screen turned, messages and files of the movie before, the next function's name, a text file read wrongly, the wheel turned around.
The first round missed five: memory not put back, no scaling, no `SetPlatform`, messages of the movie before, and random numbers from another start. Tests were made stricter for the first four. **Still missed:** random numbers that begin differently but are the same each time, as no test knows the right ones.

## What M8.1 has to know

1. **Made-up names depend on when one asks.** Things without a name get `instance1`, `instance2` and so on when a script first sees them, and `shown` is such a look. Ask both players at the same moments, and do not compare these names.
2. Places are products of numbers with 32 bits and 0.05, so that 20.95 comes out as 20.950000000000003. Compare with a tolerance of less than 0.05.
3. **This Scaleform has no texts for errors of scripts**: an uncaught one is the message `null`. Only that there was one can be compared. Asking for a variable that a class does not have can be written down as an error too.
4. Text in `shown` is what the script reads. Some is translated (`CANCEL`) and some is still a key (`$hours`): when Scaleform translates was not looked into. Ruffle needs the same file of translations.
5. `Math.random` begins with the same numbers in each movie, and time passes only with `Movie::advance`. In Ruffle both must be made so.
6. A key reaches a menu only if the movie listens to it. Most menus get names of actions instead, by `ProcessUserEvent(name, is_pressed)`: use `Movie::call`.
7. A letter and its key are two inputs. The game sends both.

## What cannot be asked yet

- **What the game puts into an object that the movie gives it.** `PopulatePipboyInfoObj`, `GetXPInfo` and the lists of saves work like this, so the Pip-Boy does not open its pages here. Until then a test can set the variables with `set_variable` and call the function of the movie that looks at them.
- What is drawn: no pixels, no masks, no filters, no images from textures (`img://`), and no textures of the game within movies.
- Sizes of letters come from the owner's fonts, but were not compared with anything.
- What is in buttons of Flash (`SimpleButton`), as scripts cannot list it. Gamepads and several movies at once were not tried.
- V.A.T.S. and other menus get more from the game later, in code of their own (`VatsMenuObj`). Here they have only what they are opened with.

- Nothing was compared with the running game. Scaleform and Havok, or Scaleform and scenes, were not tried in one process.

## What mods need beyond this

- **Files that a menu loads by itself.** They are asked for by `OpenFileEx`, with a path beside the movie and mixed slashes (`Interface\Components/ConditionClips/Condition_Head.swf`). Mods can load `.swf` and `.xml` files of their own in this way. `Files` looks into archives only: loose files, which most mods of menus are, need a small addition there.
- **What F4SE adds.** From memory, not checked with its source: an object `f4se` at the root of each movie, with its version, functions, and a place for what plugins add. `set_variable` can put values there, but not functions: `offer_to` in `movie.rs` can, and would have to become public.
- Mods that replace a menu may call functions that this version of the game does not offer, or expect other objects. `take_messages` shows such errors only as `null`.
- No menu of a mod was tried, as none was there. M8.1 wants some.

## Decisions

- **`OpenFileEx` is replaced in the table of the file opener and not with `Game::with_replaced`**, which takes one function at a time: the start needs it for the text files. It is put back in the same way, also if a test panics.
- The start always reads `Fallout4 - Interface.ba2`, so that it does not matter which test is first.
- Scaleform stays started with a log of our own, where the game has one that throws everything away.
- One movie runs at a time. The borrow checker sees to it.
- The screen has 1280 x 720 pixels, as most movies, so that places are the same in both.
- `imports.rs` has five more functions: `_wcsicmp`, `wcscat_s`, `localeconv`, `srand` and `rand`.

## Rows for CHANGES.md, ledger

None: nothing is ported.

For HANDOFF.md section 5: the paragraph about the sketch can go, and "menus with the game behind them, their input" in "Not tried" is now only the first half.

## Slices that should follow

1. M8.1, the Ruffle experiment, with these questions.
2. Let `answer` fill objects that a movie gives, for the Pip-Boy, the level menu and the lists of saves. It decides how much of M8.1 can be seen of these menus.
3. Loose files and functions of F4SE, as soon as menus of mods are there to try.
