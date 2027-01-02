# 2-ui-stack: which menus are open

No new package. `f4-ui` now depends on `f4-platform`, for the contexts of keys (`input::controls::Context`), and `f4-oracle` tests `f4-ui`. For that, both `Cargo.toml` and `Cargo.lock` changed by a line each, which the brief does not name.

## What is there

| Module | What it does |
|---|---|
| `f4_ui::stack` | `Stack`: messages that open, close and reach menus (`process`), time for movies (`advance`), keys (`act`), the mouse for movies (`input`), closing everything, and taking menus out of memory (`let_go`) |
| `stack::open` | Their order, and what all open ones together do: time, saving, blur, items, the pause menu, the picture behind, walking as directions. Also which menus are drawn, on the screen or on a model |
| `stack::links` | `BGSCodeObj` with the functions of the menu, `onCodeObjCreate`, `onCodeObjDestruction`, `SetPlatform`, `ProcessUserEvent`, and functions that extenders add |
| `stack::idle` | Since when the player does nothing |
| `f4_ui::cursor` | `Cursor`: where the mouse is, its margins, stick and mouse. `CursorMenu`: its picture as a menu |

**Order in a frame:** `process`, `advance`, `let_go`, then the picture. `act` comes before, with the controls. `f4-game` does not call any of it yet.

## What was wrong in `f4_ui::menu`

| Before | Now | Why |
|---|---|---|
| `call`, `receive` ... got a movie and the engine | They get a `Reach`: movie, engine, the menu's own `Behavior`, the mouse, and who is open | Menus of the original change their features and depth while they are open (fader, message box, container), and ask for others |
| No way to call a movie that calls back into the same menu | `Reach::invoke(self, ...)` | The original's menus rely on it |
| Without an answer of its own, a menu said `Handled` to everything | `PassOn`, but for showing and hiding | `IMenu::ProcessMessage` |
| 9 features | 20 | Four that the map names, and those for what one sees, the mouse, buttons, and the menu that stops the game |
| `MenuKind` had `depth` and `features` | `behavior`, with keys and the surface besides, and `each_frame` | The map, "How a menu lives" |
| `Menus` was a `HashMap` | In the order of registration | `each_frame` and closing everything go through all of them |
| `Action` | Also `is_forbidden` | Layers of `2-input` |

## What others have to give

- `Surroundings`, for the engine: the list of messages, contexts of keys, whether an action has a button, whether there is a gamepad, and `tell` for what changed. `f4_gameplay::Engine` can implement it with its `messages` and `Input`. As neither the trait nor the type belongs to `f4-game`, either a type of `f4-game` has to wrap the engine, or `tell` and keys become fields of it.
- `Player::open`: a movie by its file name. `2-ui-objects` opens movies with their size; if it has a function for this, the two should become one.

## Proof

`crates/f4-oracle/tests/menu_stack.rs`, C1, profile `exe`. The game's own `UI`, `IMenu`, `UIMessageQueue`, `MenuCursor`, `UIBlurManager` and `BSIdleInputWatcher`; the menus are its own `IMenu` with a made-up `ProcessMessage`. Replaced: the control map's contexts, what listens to events, the gamepad, and Scaleform.

| Test | What is equal |
|---|---|
| `menus_open_and_close_as_in_the_game` | 300 games of 30 frames with 9 menus: each call, event and context in its order, the stack, all counters, features, depth, what is shown and drawn, who takes a key, what is in memory |
| `menus_that_change_their_depth_find_their_place` | The same, while menus change their depth |
| `menus_cannot_talk_for_ever` | The limit of 16 rounds |
| `the_mouse_goes_where_it_goes_in_the_game` | 300 series of 40 frames: position, margins bit for bit, and each movement that movies get |
| `the_picture_of_the_mouse_goes_where_it_is_wanted` | `CursorMenu`: its keys and surface |
| `movies_hear_the_same` | All 32 sets of functions that a movie can have: what is called, with what, and who takes a key |
| `messages_and_menus_have_what_they_were_given` | Nine functions that send messages, and the list of menus |
| `plain_menus_answer_the_same` | `IMenu::ProcessMessage`, and lists of items in the HUD |
| `doing_nothing_becomes_idle_at_the_same_time` | 300 series of 200 frames |

**45 errors were planted.** 43 were caught at once. One was missed, 17 rounds in the place of 16; `menus_cannot_talk_for_ever` was written for it and finds it. One changes nothing: whether "show whatever is on top" goes to nobody at once or after a look for a menu of that name.

The comparison found three mistakes of the first version: what "visible" means in the game (it does not ask whether another menu covers it), the place of a menu among others that are out of order, and a speed of the mouse that was set and not used.

## What was not tested

- **No real menu and no real movie.** What movies hear was compared at the border to Scaleform.
- A missing movie, added functions, `input` of a movie and functions that the movie calls: only unit tests.
- Threads. The original locks a lot here; we have one job for menus.
- The place of the mouse inside of a movie that does not begin at the corner of the window: the original subtracts that corner (`IMenu::ProcessScaleformEvent`). That is up to the player.
- The features of `CursorMenu` are from the C++, as its constructor opens a movie. Its color comes with `2-ui-objects`.
- Time was not measured.

## Decisions

- **What all menus do together is looked up, not counted.** The original counts up and down and has to read the same flags twice for that. `Change::Paused` and `Change::Blurred` come at the same moments as its events.
- **The mouse keeps its movements until the stack takes them**, so menus can move it while they work. They come behind the messages that were there before.
- **Each menu in memory has its movie.** One whose movie cannot be opened does not open.
- **Extenders' functions are known to the movie by their whole path**, so one can have the name of a function of a menu.

## Rows for CHANGES.md

Changed:

| What | Before | Now |
|---|---|---|
| A movie that is missing | The original works with a menu without one | The menu does not open |
| A key that the player may not use now | The movie and the menu got it under the name `DISABLED` | They get nothing, unless the menu wants it (`Menu::wants`), and then under its own name |

Found and not fixed:

| What | Effect |
|---|---|
| `BubbleSortMenus` goes over the list too few times | A menu that has to go down far after a change of its depth is at a wrong place for some frames |
| What menus send after 16 rounds of messages is lost | Only if they answer each other without end |
| A message that closes `TopMenu` tells everybody that `TopMenu` closed, and the menu stays in memory | Nobody was found in the source who sends one |
| `SetCursorConstraintsRaw` with an area outside of the window takes the mouse to -2147483648 | Seen in the test; whether the Pip-Boy's settings can do this in a small window was not looked up |

## Ledger

146 rows of the slice are closed, 55 stay open:

| Rows | Who should take them |
|---|---|
| Drawing, 32: `UI_BeginRender`, `EndRender`, `ScreenSpace_…`, `ImageSpace_…`, `CustomRenderer…`, `EnumerateMenuStack` with its functions, `IMenu::DisplayMenu`, `ShutdownRendering`, `CacheShaderFXQuads…`, and of `GameMenuBase` its quads and viewport | Whoever draws movies. `Stack::drawn_on` says which, in what order |
| `GameMenuBase`: constructor, bar with buttons, modes of the HUD (5) | `2-ui-objects` and `2-ui-hud`. `Menu::redisplay` says when the bar is shown |
| `IMenu::OnSetSafeRect` | `2-ui-objects`, with the safe zone |
| Messages to the fader, loading screen and dialogue, and `SendInventoryUpdateMessage` (13) | Their slices. `f4_world::Payload` has nothing for what they carry: several values at once |
| `SendUIPtrMessage`, `HasMessage` for several menus (3) | The first slice that needs them |
| `UIBlurManager`: the effect, and no blur in pictures of saves (3) | Saves and effects on the picture. `Stack::blurs_world` is there |
| `MenuCursor::ShouldHandleEvent` | `2-ui-names`, which hands out events |
| `BSTEventSource<IdleInputEvent>::Notify` | `hud-frame`, with all templates of events |

The `mark` commands, by what they were given (proofs are in the ledger):

- `mark ported "<path> <test>"` for 93 rows, each with its own function.
- `mark generated ""`: destructors, factories, and the lists and maps of `UI` and `UIMessageQueue`.
- `mark dropped "empty"`: 7 functions of `IMenu` and `SWFToCodeFunctionHandler` that do nothing.
- `mark dropped "menus run on one thread"`: `BeginMenuStateChange`, `EndMenuStateChange`, `SetCaptureThreadID` and the loop over it.
- `mark dropped "menus go with the program that ends"`: `PreShutdown_ForceCloseAllMenus` and its function.
- `mark dropped "memory of Scaleform's drawing"`: the question for the large cache.

## Slices that should follow

- `Surroundings` for the engine and `Player` with Ruffle, called by `Stage::Controls`, `Stage::Menus` and `Stage::Picture`. Then the first real menu can open: a message box or the fader.
- A payload with several named values in `f4_world::Payload`.
