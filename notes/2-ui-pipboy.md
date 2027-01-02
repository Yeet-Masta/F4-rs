# 2-ui-pipboy: the frame of the Pip-Boy (U6)

Slice 17 of `2-map-interface.md` (`pipboy-frame`). No new package. `f4-ui` now names `f4-forms` in its `Cargo.toml` and in `Cargo.lock`, for `FormId`; `2-ui-items` adds the same line.

## What is there

| Module of `f4_ui` | What it does |
|---|---|
| `pipboy::data` | `Tree`: named values, lists and objects in eleven `Group`s. It knows which groups are different. `Source` fills one group |
| `pipboy::arm` | `Arm`: raising the arm, what opens when it is up, closing, making room for a book, perks or an item, saving and traveling afterwards, the light |
| `pipboy::arm::turn` | Turning the arm with the mouse or a stick, and the six numbers that the animation gets |
| `pipboy::pages` | `Page`, and which tab of each was shown last. Keys such as `QuickMap` |
| `pipboy::menu` | `PipboyMenu`: messages, keys, sticks, the mouse, and the 39 functions that the movie calls. `Part` shows one group |
| `pipboy::screen` | How the picture flickers with a new page, a new tab and so on |
| `pipboy::Pipboy` | What the game keeps of all this while the menu is closed |

## Most of the original's tree is for the phone

The brief asks for how often changes are handed on. **That is only about the app on a phone**, which is left out:

- Each value has two marks, one for the game and one for the phone. What is "throttled" marks itself for the game at once, and for the phone only now and then (`PipboyPrimitiveThrottledValue::Update`).
- The lists of what was added and removed, and `SerializeChanges`, are read by `PipboyCompanionService::SendDataUpdate` and by nobody else. That was looked up in all code of the executable.

So our tree has one mark and no clock. What the brief calls "the same list of what has changed" is which entries are marked, and which groups the game tells its menu about.

## For slices 18 to 21

- **Fill a group:** implement `data::Source`. Keep the `Entry` of what you have to change later, in a map of your own if need be. It is a number, and what is gone does nothing.
- **Show a group:** implement `menu::Part`. `show` sets members of `info`, which the movie reads; `call` answers the functions of your group, whose arguments are checked already (`menu/functions.rs` has the list); `hear` says that the page was entered or left.
- **The number of an entry is what the movie has** for markers and items: `Entry::number`, `Entry::from_number`. They are the same as in the original, from 0 on.
- **The radio** (20) has to do in `Event::Entered` and `Event::Left` what `PipboyRadioMenu::ToggleRadioMode` does, if it is not so already, and in `ToggleRadioStationActiveStatus` what `PipboyMenu::Call` does with `RadioManager`: switch the radio off if it plays that station, and on and to it otherwise.
- **The map** (21): `FastTravel` sets `Arm::destination` and sends `PipboyMenu` a `Hide`. `ShowQuestOnMap` and `ShowWorkshopOnMap` only keep the number; the menu turns the page. `CheckHardcoreModeFastTravel` answers with a `Bool`. At the first visit, `CheckFastTravel(-1)` says why one cannot travel, if the player is outside and not in survival mode (`PipboyMenu::PerformFastTravelCheck`).
- **Status** (18) has to keep `IsDataUnavailable`: while it is set, nothing is handed to the movie.

## What others have to give

Both traits are implemented by whoever has the whole game.

| Trait | For |
|---|---|
| `arm::Wearer`, beyond `stack::Surroundings` | Animations by their `ActionPipboy...`, power armor, the light, whether the game may save, the time, and `Effect`: what the arm wants of camera, sound, picture and world |
| `menu::Host`, beyond `Wearer` | The `Pipboy` itself, random numbers, where the mouse is on the glass, and `Request`: sounds, disturbances of the picture, tutorials |

Two shared types lack something:

- **`Menu` has no function for sticks.** `PipboyMenu::stick` is there and tested, but a `Stack` cannot call it.
- **`Menu::act` comes after the movie.** The original turns the arm by `Select` before it asks the movie. If a movie takes `Select` for itself, ours does not turn the arm.

Who calls what in a frame is said at the top of `pipboy.rs`. `PipboyHandler`, which opens the Pip-Boy when its key is let go, and turns on the light when it is held, belongs to `2-ui-names`. It needs `Pages::choose`, `Arm::open`, and `is_active` and `is_busy`, which both forbid it.

## Proof

`crates/f4-oracle/tests/pipboy/`, C1, profile `exe`, 9 tests in one second in debug. It is a folder, and not the single file that the brief names.

| Test | What is equal |
|---|---|
| `the_tree_is_the_same_after_the_same_changes` | 150 series of 25 frames: every value, number, mark and order of lists in the game's own `PipboyDataManager`, and the groups that it tells about, in their order |
| `groups_are_emptied_and_filled_in_the_same_order` | What happens when a game begins |
| `the_arm_does_the_same` | 400 series of 60 steps with the game's own `PipboyManager`: each call, message and number of the animation in its order, and its state |
| `other_settings_mean_the_same` | The mouse with 200 sets of speeds, bit for bit |
| `the_menu_does_the_same` | 300 series of 60 steps: functions with right and wrong arguments, keys, sticks, mouse, messages, menus in front, changed groups. The game's own arm is behind its menu |
| `the_menu_is_of_the_same_kind` | The game's own constructor: features, depth, surface, keys, speed of the mouse |
| `the_movie_finds_the_same_functions`, `keys_choose_the_same_page`, `the_screen_is_disturbed_the_same` | Names, keys, and each disturbance with its numbers for 40 sets of settings |

The tests for arm and menu also check that everything that they are about came up at least once. That showed that the light had never been on, and that nobody had ever let go of the key that turns the arm.

**40 errors were planted.** 38 were found at once. Two were missed, and the tests are stricter now and find them: a stick that is held on the map while the page changes, and the kind of any argument but the first.

**Where the game is not itself in these tests:** its functions for camera, animations, sounds, pages, Scaleform and so on only write down that they were called. The menu is made-up memory with the fields that are used, but for the test of the constructor.

## What was not tested

- **No real movie.** The script `scripts::pipboy()` of `2-scaleform-answers` needs the pages first.
- What an `Effect` or a `Request` does, as others do it. `Effect::Active` and `Effect::Look` each stand for several calls of the original, which their documentation names and no test compares.
- `PipboyMenu::close` beyond its messages: what the original does in its destructor was read, not run.
- The place of the mouse on the glass.
- The bar with what the buttons do: `MenuBar` of `2-ui-objects` is not connected yet.

## Decisions

- **Entries are numbers in one map**, and parts of the game keep those. The original keeps pointers.
- **The menu asks for changes when its time goes on**, and not at once when something changes. Each changed group is handed over once in a frame, as in the original.
- **What hides the menu and takes its keys is looked up** in the list of open menus, where the original counts messages.
- **No list of who listens to the animation.** Whoever moves the player gives all events to `Arm::hear`.
- **Movements wait in the arm** until `Arm::move_on`, where the original has a queue for tasks of all kinds.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Test |
|---|---|---|---|
| A movie that asks for a sixth page | Reads beyond its list of tabs | Nothing happens | `the_menu_does_the_same` leaves it out |
| A holotape that is gone when the arm is up, as another game was loaded | Crashes | Nothing starts | `the_arm_does_the_same` leaves it out |
| The name of a quest's target that changes only in capital letters | The map shows the old one | Shows the new one | `tree.rs` leaves it out |
| A movie that calls a function with another kind of number than the game's movie does | Nothing happens | It works | `a_function_needs_the_right_arguments` in `menu/functions.rs` |
| A program on a holotape and the view of an item, open together | The menu shows itself behind the program when the other closes | Stays hidden | `the_menu_does_the_same` leaves it out |
| The player closes the Pip-Boy while holding the key that turns the arm | The next time, the mouse and sticks still turn the arm and do nothing in the menu, until that key is pressed again | The turning ends with the menu | `the_menu_does_the_same`, at each closing |

Found and not fixed:

| What | Effect |
|---|---|
| `PipboyManager::HandleEvent` for the mouse multiplies with the time since the program began, and not with that of the frame | The mouse turns the arm faster the longer one plays |
| A value of the tree that is no number (NaN) cannot be changed any more | Nobody is known who sets one |
| `fPipboyRotateSpeed` is divided by itself | The setting does nothing |

## Ledger

144 rows, given to `mark -` as one list: `ported` with its test for what is in the modules above, `generated` for constructors, destructors and hash tables, and `dropped` with these reasons: "only the app on a phone, which is left out, gets this" (21), "whoever moves the player hands all events of its animation to the arm" (3), "the tree belongs to one job" (2), "menus run on one thread" (1).

12 rows of the slice stay open:

| Rows | Who should take them |
|---|---|
| `EnablePipboyShader`, `DisablePipboyShader`, `RefreshPipboyRenderSurface` and its function, `AddMenuToPipboy`, `PipboyMenu::PreDisplay` (6) | Whoever draws the screen. `AddMenuToPipboy` has the parts of it that a menu covers |
| `TriggerVScan`, `TriggerFlicker` (2) | The console, as only its command calls them |
| `RefreshMapMarkers` with its loop, `CheckHardcoreFastTravel` (3) | Slice 21 |
| `PlayItemAnimOnClose` (1) | Slice 19. `Effect::Use` says when |

## Slices that should follow

18 to 21 can begin, and do not touch each other. A function for sticks in `Menu`, and `Wearer` and `Host` for the engine.
