# 2-menu-boxes: message boxes, prompts, waiting, the fader, help, videos and the loading screen (U7 and U8)

Slices 7 (`loading`) and 8 (`boxes`) of `2-map-interface.md`. **No new dependency.** Begun at `claude/2-train14`, as the brief asks; its later state was merged at the end, and so was `main`.

## Result

| Module of `f4_ui::menus` | What it does |
|---|---|
| `message` | `MessageBox`, the menu `MessageBoxMenu`. `Questions` keeps who asks what, in which order, and what is asked only once. An answer goes back to whoever asked, as `Host::answer(asker, button)` |
| `prompt` | `PromptMenu`: a line that says which key does something now, such as choosing a perk |
| `prompt::choices` | `Choices` finds the four actions around something, `ChoiceMenu` shows them (`MultiActivateMenu`), and `Commands` has those for a companion |
| `wait` | `RestMenu` (`SleepWaitMenu`) counts the hours down, and `SitMenu` (`SitWaitMenu`) offers to wait while one sits |
| `fader` | `Fade`, `Request` and `Fader`: covers the picture with black or white, and tells whoever waits when it is over |
| `help` | `HelpMessages`: help with the controls that comes and goes until the player has done it. The HUD shows its text |
| `video` | `VideoMenu` (`PlayBinkMenu`) asks `Host::play_video` for a video, and lets the player skip it |
| `loading` | `LoadingMenu`, `Hints` (which hint and which model), `Model` (how it turns, moves and sounds), `Lights` |
| `generic` | `Program`: movies that somebody opens by the name of their file, with `vertibird` and `vignette` |

## For who joins this with the game

Every menu has a trait `Host` with what it asks the game. Nothing in `f4-ui` knows `f4-gameplay`.

- **`Parcels<T>`**: what is too large for a message waits in the engine, and the message has its number. The engine keeps one for each of `Prompt`, `Rest`, `fader::Request`, `Video` and `Journey`. `unwrap` was no good name for a function that cannot fail, so it is `take`.
- **Messages to send:** `message::opening` after each question and when the loading screen goes, `loading::opening` and then `loading::set_out`, `generic::console_spoke` after each command.
- **The player uses or leaves furniture:** `wait::sit_down` and `stand_up`. **Looks at something:** `Commands::look`, then `Choices::look`. **Another menu opens or closes:** `Choices::menus_changed`.
- **How a movie fits the screen** is not in `MenuKind`, so whoever opens it has to know: message boxes `Fill`; prompt, `SitWaitMenu`, vertibird, vignette and fader `Stretch`; `SleepWaitMenu`, `MultiActivateMenu`, loading screen and videos `ShowAll`; programs what `Program::fit` says.
- **Whoever opens a movie has to call its `SetSafeRect(left, top)`** after the view is set, if it has one (`IMenu::OnSetSafeRect` 0x14210f0d0, still `todo`). The icon of the fader is at the wrong place without it. The tests do it in `pair::begin_movie`.
- **The model of the loading screen** belongs to whoever draws models in menus (`2-menu-models`): `load_model`, then `loaded_model` with a `Setup`, whose `limits` come from `loading::limits` and `Extent::of`. The room with `Lights`, the colors of `sLoadScreenLUT:Display`, sounds and the effect of V.A.T.S. are functions of `Host` too.
- **The veil of the fader** is for the renderer: `Host::show_veil`. The scope of `2-hud-compass` needs `scope::faded` when a fade is over or replaced, and `fade_is_over` comes in both cases.

## Proof

All C1, profiles `exe` and `base`: the game's menu and ours, each with the same movie of the game in the game's own Scaleform, get the same messages, keys, mouse and time at random. After each step everything that can be read of both movies is equal, so are the calls into the game, the depth, features, keys and answers. `menu_boxes` takes 39 seconds in debug, one test after the other.

| Test | What is equal |
|---|---|
| `message_boxes_ask_and_answer_the_same` | Questions of all kinds from the game's own functions, their order, buttons, answers, warnings that are silenced |
| `prompts_come_and_go_the_same` | Prompts, with all menus that hide them |
| `actions_are_offered_and_chosen_the_same`, `companions_can_be_told_the_same` | `MultiActivateManager` and `CompanionListener` with their menu, and the camera that the mouse turns |
| `nights_and_waits_go_by_the_same`, `sitting_offers_…`, `the_offer_to_wait_…` | Hours, steps of time, where one can wait |
| `the_picture_goes_and_comes_the_same`, `screens_of_16_to_10_…` | Fades from the game's three senders, the veil bit for bit, who is told |
| `videos_run_and_are_skipped_the_same` | All flags, and the window for the second key |
| `programs_run_the_same`, `vertibirds_…`, `the_edges_…` | Programs of the Pip-Boy, commands, answers of the console |
| `help_comes_and_goes_the_same` | The whole list of `HelpMessageManager` after each step, 400 series |
| `hints_and_models_are_the_same` | With the loading screens of the game and the same dice: hints, model, level, and then turning, moving, limits, sounds and lights. 60 series |

Places and limits of the model are equal to a thousandth and a hundredth of a unit, and its rotation to 0.00001, as the original takes an approximation of sine and cosine.

17 tests without the game run in CI.

## Planted errors

66 errors were planted. 56 were found at once. Four more were found after the tests got what they lacked: all menus that hide a prompt, parts of a thousandth of a second, a prompt that begins anew, and hints without models whose lines end as in Windows. What is still missed:

| Error | Why |
|---|---|
| An edge of the screen for the mouse begins one pixel later (two errors) | The speed there is 0 either way |
| A choice in another slot is taken for the same | The slots follow from the order, so that cannot happen |
| The third light of the loading screen has the angle of the second | Both are 10 |
| The background of `SleepWaitMenu` is half as dark | The renderer does this, and the movie does not say it |
| `canLand` of the vertibird is the wrong way round | The movie takes the value and shows nothing of it. The machine code was read for it |

The level bar below zero and the keys before the first frame were missed too. The first has a test without the game now. The code for the second was removed, as there is no model yet by then.

## What the comparison found

All of these were ours, and are repaired: a second fade tells who waited for the first; a fader that is busy passes the message on; the offer to wait hides while the arm with the Pip-Boy goes up; the loading screen begins with its icon alone; its model turns from its first frame on, and a turn on its own counts for the time before; `Game.ShowPipboyBootSequence` has an event for the body, which the C++ text leaves out; programs are on the Pip-Boy's screen also if they do not raise it. Nothing could reach the sticks of the loading screen, so `Host::sticks` says where they are.

## Decisions

- **`lock/bar.rs` is not mine and got one function**, `Bar::open_without_color`, as the sleep menu colors its bar together with the rest.
- **The video is asked whether it runs**, in each frame. The original gets an event. So a game without a player of videos goes on at once.
- **Keys of the loading screen go by their action**, and not by the first letter of the key's name.
- **`TutorialMenu` is dropped.** Its movie needs ActionScript 2, and the function to open it is empty. Its list in saves stays `todo` (0x1412b56f0).
- The order of hints needs the original's own quicksort, which mixes what is equal. With any other sort, the same dice would choose other hints.

## Rows for CHANGES.md

| What | Before | Now |
|---|---|---|
| Keys that move the model of a loading screen | By the first letter of the key's name, so arrow keys do nothing useful | By their action |
| A program without a thing to work on | Its commands work on the thing of the program before | On none |
| Waiting while another menu opens in the same frame | `SitWaitMenu` can be hidden and keep its keys | The keys go with it |
| The fader is closed by force | The player can stay blocked | The player is let go |
| The room of the loading screen is closed | Also if it was not shown | Only if it was |

## Found and not repaired

- A fourth question overtakes the third, as the place for a new one is searched as in a sorted list.
- Who asks never hears of it if a message box is closed by loading.
- Two settings are called `fLoadingModel_MouseToRotateSpeed`, so the one in the file changes the keys and not the mouse. Those for the height have the names of those for the width, so nothing changes them.
- The side of a model is the root of a length, which makes its limits wider.
- Sitting down again on the same thing closes the offer to wait.
- The keyword at 0x708 of the default objects, with which nobody can wait, has no name here.
- The title of a message box goes to nobody: no movie shows it.

## Not tested

- Nothing runs in a game yet: no engine implements the traits.
- `goes_inside` was compared, but when the game sets it was not looked at. The same goes for the flag for a new game, with which the menu does not open at all.
- What the original's player of videos does with its flag for skipping.
- The game stops everything else during a video (0x145aa425c). That is for whoever plays it.

## Slices that should follow

- `2-menu-models`: `SetForegroundModel` 0x1412984b0, `InitModel` 0x1412993a0 and its visitor 0x141299b30, `Render` 0x141297be0, `InitializeSounds` 0x1412982d0, `GenericMenu::PreDisplay` 0x140b33710.
- Whoever joins menus with the game: the hosts, `OnSetSafeRect`, and `EndCompanionCommandState` 0x1409ffd90, which `LooksMenu` calls too.
- A player of videos.

## Ledger

`cargo xtask mark` was run for the rows of slices 7 and 8 and five senders in `UIMessageData`: `ported` with the function that took over and its test, `generated` for lists, singletons and factories of menus, and `dropped` for `TutorialMenu` and for two functions that only listen to what ours does not need.
