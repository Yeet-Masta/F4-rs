# 2-scaleform-answers: the game answers its menus, in tests (U0c)

No new dependency, and no ledger row: nothing is ported.

## Result

A made-up game stands behind the movies. What it does is plain data in `f4_oracle::player`, without a word about Scaleform.

| What | With |
|---|---|
| Fill what a movie hands over, now or later; call functions of the movie in between | `Answer` with `Action::{Keep, Set, Fill, Call}`, on a `Target`: a path in the movie, an argument of the call, or what was kept from an earlier call |
| One answer after the other | `Answers::in_turn`, the last one stays. `Answers::always` for a single one |
| Answers that are there before the menu opens, as menus call the game while they are opened | `Opening`, with `Scaleform::open_menu_with` |
| A whole conversation, and what was seen in it | `Script` with its `Step`s. `Scaleform::play` gives a `Seen` for each `Step::Look`: the tree, the calls and the messages |
| Objects of a class of the movie, and functions of the game anywhere in it | `Data::New`, `Data::GameFunction` |
| Gamepads | `Controls::Gamepad` for `SetPlatform`, `Input::Stick`, and `Action::user_event` for what buttons stand for |
| Loose files before archives | `Files::with_loose` |
| `f4se` at the root of each movie | `Opening::extender` with `scripts::f4se`, or `Movie::extend` |
| Pictures of the game (`img://`) | `Opening::pictures`: blank ones of a size |

The scripts are in `f4_oracle::scaleform::scripts`. Names, kinds and order of what the game sets are from the C++, the values are made up.

| Script | What is seen |
|---|---|
| `pipboy(controls)` | All 16 tabs of the 5 pages, by keyboard or gamepad: health, action points, level, damage and resistance, SPECIAL, a perk, 8 items each in its tab with its card, a quest with its objective, a settlement, a number of the statistics, both maps with a marker, two radio stations |
| `hud()` | 64 percent of health, 12 and 87 rounds, and a message that comes and goes |
| `saves()` | The main menu, LOAD, three saves with their times, and the details of two of them when they are selected |
| `container()` | Three kinds of things in a toolbox, the weight and caps of the player. One thing is taken, and is on the other side then |

`GetXPInfo` has a test without a script: the level menu shows the level.

## Proof

16 new tests in `tests/scaleform/answers.rs` and `mods.rs`, 31 in the program now. All need the executable and the four archives with movies, and take 17 seconds together in debug.

- **Every text that can be seen** in each of the 16 tabs is compared as a whole list, so that nothing may be missing or too much. The buttons below are left out, apart from three of them. The expected texts follow from the values: `2287` from year 287, `9:30 AM` from 9.5 hours, `3` from a weight of 3.5 without a precision.
- **The marker of the world map** is where the corners of the map and the margins that the movie has put it, calculated by hand, within 0.05 pixels.
- **Two runs are the same**, in the opposite order, with all calls and messages.
- **Each of the answers is needed:** a test takes each one away and wants another result.
- An answer that cannot be given as it is written ends the test with a message, where the game would silently go on.

24 errors were planted in the code that answers, and 23 of them make a test fail now: a list that is not emptied, always the first answer, only the first variable or the first action, arguments shifted by one, no result, answers that cannot be given passed over, a gamepad shown as a mouse, no word to what is in the root, no event, no object of F4SE, loose files ignored or found only by their exact name, sticks exchanged or upside down, no pictures, a picture of another shape, the last digit lost, items in reverse, answers that come too late, objects shared without counting, kept objects that are not let go, calls noted after their answers.
The first round missed the last one, and the test was made stricter. **Still missed:** F4SE coming after the first frame and not before it. No movie here looks at it that early.

## What was found on the way

1. **The game's calls come before one expects them.** The Pip-Boy wants its object, and the level menu its experience, while the movie is being opened. Another player has to have the answers by then.
2. **`PrepSaveGameScreenshot` comes once before anybody sees the list**, 0.2 seconds after the menu has filled it at its start. So the answers for it begin with the first save twice.
3. **The Pip-Boy shows no marker without the picture of the map**: it makes them when `img://WorldMap` is loaded. The game has a picture loader of its own, which comes only with the renderer. Here Scaleform's plain one is used, which has no pictures, so that we hand it blank ones.
4. **The Pip-Boy throws no error with these data**, and with its object left empty it does (`StatusTab_mc: null`).
5. **`HUDMenu` shows the texts that its artists left in it** (`MUSEUM OF FREEDOM DISCOVERED`, `RAIDER`, `HIDDEN`), until the game has set each part of it. Our HUD has to do so for all of them.
6. In `HUDMenu`, messages are not in an `Array` but in a `Vector`, and only objects of its class `HUDMessageItemData` fit.
7. A function of the game that is given to a movie is an object for scripts that ask, and no `Function`.

## F4SE

Read: **0.6.23**, the last one for version 1.10.163 of the game, at commit `4d7ba869` of `ianpatt/f4se`, and 0.7.9 (`6f6a7caa`). In `f4se/Hooks_Scaleform.cpp` they differ only in addresses. Nothing was copied but the names of what menus see.

- It comes in right after the movie is made, before its first frame runs and before the menu gets the functions of the game.
- `root.f4se` has `version` (`major`, `minor`, `beta`, `releaseIdx`), `plugins` with an object for each plugin, and eight functions: `GetMembers`, `AllowTextInput`, `SendExternalEvent`, `CallFunctionNoWait`, `CallGlobalFunctionNoWait`, `GetDirectoryListing`, `MountImage`, `UnmountImage`.
- Then it calls `onF4SEObjCreated(f4se)` of the root and of what is directly in it, where there is one, and sends the root an event `F4SE::Initialized`. It asks first whether `onF4SEObjCreated` is a function. We call whatever has the name.
- Here the functions only note their calls and give the answers of the test. What they do in the game is for M11.
- Not taken over: translations of plugins, tinting of menus (`onApplyColorChange`), menus that plugins add, and the F4SE functions of scripts for menus.

## What was not tested

- Nothing was compared with the running game, as no such recording is there.
- No menu of a mod, as none is there. F4SE was tried with the game's menus and a movie without scripts.
- Loose files were tried with one of the game's movies in the place of another. That mods want `bInvalidateOlderFiles` is not looked at: here loose files always win.
- What the sticks do in menus: no menu of the game listens to them itself. The test listens in their place. The game tells the Pip-Boy about them by functions such as `OnLeftStickInput`, which were not called.
- Of the Pip-Boy: active effects are filled in but not opened, and neither are the view of components, favorites and how many to drop. Of containers: barter, pickpocketing and companions.
- The menus that DLCs and workbenches add, V.A.T.S. and terminals have no script yet.

## Decisions

- **Answers do things and do not run code.** A closure in Rust would be shorter here, but another player could not be given it.
- **Kept objects are kept because an answer says so**, as in the game, and not always: an object that is kept lives longer, which a movie can notice.
- **A path goes by names, and by numbers for items of lists.** The game changes entries of the list of saves in place.
- **`_vsnprintf_s` is put in from `scaleform.rs`** and not from `imports.rs`, which this task does not own. Scaleform writes numbers into text with it, which the first 15 tests never did. It can move there: one line in `find_for_text`.
- The version of F4SE is that of the game here, and not the newest.

## Rows for CHANGES.md, ledger

None.

## Slices that should follow

1. M8.1: run these scripts in Ruffle. It needs `Scaleform::play` once more, for its own movie: the steps, and `SetPlatform`, `onCodeObjCreate` and the rest of `open_menu`.
2. Scripts for V.A.T.S., terminals, workbenches, barter and dialogue, as soon as the menus are built.
3. Menus of mods, when the owner puts some there.
