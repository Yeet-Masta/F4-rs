# 2-ui-names: names, modes, markers, and who gets a key (U1)

Slices 1 (`names`) and 4 (`keys`) of `2-map-interface.md`. **No new package.** `f4-ui` has `glam` among its dependencies now, which the workspace already had: one line each in its `Cargo.toml` and in `Cargo.lock`, which the brief does not name. The test is a folder, `crates/f4-oracle/tests/ui_names/`, as it has four parts.

## Result

| Module of `f4_ui` | What it does |
|---|---|
| `names` | `GameMenu` and `Word`: the names of all menus and of what they tell each other. `Workbench`: which bench opens which menu, or says why not. `News`: heading, sound and pause for quests and places. `Named` is the trait of everything here that has a fixed set of names |
| `hud::modes` | `Mode`, and `Part` with the modes in which each part of the HUD is shown, also inside of power armor and while the camera shows who talks |
| `hud::markers` | `Kind`, the 90 kinds of places on the map with their symbol and music. `Marker`: where something is from the player, which frames and symbol the movie shows, how large and how faint |
| `controls` | `Keys::hand_out`: who gets a key. Keys for the movie on top, mouse buttons, quicksaves, console, V.A.T.S., the pause menu, screenshots, the Pip-Boy and its light, and what happens when the window goes to the back |
| `controls::remap` | The list of changeable keys for the movie, waiting for the next key, and the usual keys |
| `hints` | The names of both buttons for an action, for the bar of buttons |

## For other slices

- **Order in a frame:** `Input::poll`, `Keys::hand_out`, then with what is left in `HandedOut::rest`: favorites, the mouse (`controls::moves_cursor`), the open menus (`Stack::act`). Then `Stack::process`.
- **`Situation` is plain data** that whoever owns the frame fills: half of it comes from `Stack`, and its documentation says from which function. The rest is the Pip-Boy, V.A.T.S., saves, the camera and the player.
- **`Request` is what the game has to do**, in order. Nobody carries them out yet.
- **`hud-frame` (9)** takes `hud::modes` as it is: keep a `Vec<Mode>`, and ask `Part::shown().is_shown(&open)`. `Shown` can also be made for parts of its own.
- **`stack::names`** has five names as texts of its own. They can become `GameMenu` and `Word`. That file is not mine.
- **Flash has no event for a stick.** Scaleform gives its `GamePadAnalogEvent` to the movie. `movie::Input` has nothing for it, so it is `Request::Stick`. Whoever builds the player should see which movies listen to it.

## Proof

All C1, in `crates/f4-oracle/tests/ui_names/`, profiles `exe` and `plugins`. 16 tests, 6 seconds together in debug.

| Test | What is equal |
|---|---|
| `menus_…`, `modes_…`, `markers_…`, `actions_have_the_same_names` | The text that each function of the game gives, letter by letter: 76 names of menus and words, 34 modes, 88 symbols, 35 actions. Each of ours has to be in the table |
| `parts_are_shown_in_the_same_modes` | The list of each of the 27 parts, and with the game's own `HUDModes` what is shown for 20,000 stacks of modes |
| `markers_say_the_same` | 60,000 markers that the game's constructor makes, with 600 sets of settings: direction, distance, height, frames, symbol, sizes, transparency and place in the movie, bit for bit |
| `symbols_belong_to_the_same_numbers`, `the_same_markers_are_alike` | 200 numbers of kinds, and 30 markers with each other |
| `every_place_of_the_plugins_has_a_symbol` | Every kind in the game's plugins (70 different ones) is one that we know |
| `news_sound_the_same` | Heading, sound and pause for each group of quests and each kind of place |
| `workbenches_open_the_same_menus` | 1,536 cases: twelve kinds, somebody else there, what the player has. And which menu closes |
| `the_same_keys_do_the_same` | 6,000 series of 50 frames in the game's own `MenuControls` with all eight handlers: what is done, in which order, and which events go on to others |
| `every_key_has_the_same_number_in_flash` | 65,536 keys, down and up |
| `the_same_events_move_the_mouse` | `MenuCursor::ShouldHandleEvent` |
| `keys_are_changed_the_same` | 40 series of 30 changes with the game's control map: what the movie gets, and the names of both buttons for each action |
| `names_become_the_same_text` | `movie::decode` of `2-ui-objects` against `UIUtils::CreateManagedString`, 20,000 texts |

The player, the Pip-Boy and the list of open menus are memory with the few values that the handlers read, and what the handlers call is replaced. So this proves the decisions, and not what is done afterwards.

**Planted errors:** 55 in all files. 54 were caught at once. One was missed, `>` for `>=` at the distance from which the height of a quest does not matter; the test has markers at exactly that distance now and finds it.
The comparisons themselves found one mistake of the first version: sizes and transparency that are no number.

## What is easy to get wrong

- The C++ of the marker's constructor calls icon 3 "quest door". By the names of the frames it is the marker that the player puts on the map. That is the one whose height does not count.
- While walking counts as a direction, a **forbidden** key for walking counts too. All other forbidden actions are only the key itself.
- Sizes and transparency with settings that make them no number are the smallest, and not the largest.

## Decisions

- **Developer tests are left out.** `ForcePauseGame` does nothing while the game tests all cells by itself (`bRunningCellTests`).
- **`ConsoleToggles` still counts as a menu that opened**, although the function behind it is empty. So Pause in the same frame does nothing, as in the original.
- **Two markers of places are alike whatever kind they have**, as in the original.
- **`_` in matches on our own enums** is used where most have the same answer: the music of places (`Kind::discovery_sound`), and the keys of Flash (`Known::menu_key`, `walking_key`). A new kind should get the usual answer.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A stick that is moved without pointing somewhere new | Tells the movie each time that key 229 goes up and down, which no keyboard has | Tells it nothing | Nobody, as far as known | `the_same_keys_do_the_same` in `crates/f4-oracle/tests/ui_names/keys.rs` leaves that key out |

Found and **not** fixed, as it is about how the game feels:

| What | Effect |
|---|---|
| `iMapMarkerFadeStartDistance` and `iMapMarkerFullAlphaDistance` | The original squares them before it reads any file. So a mod that changes them changes nothing. Here they are constants |
| A gamepad's button without a meaning in a menu | Counts as the key with the same number: the button `Back` is the space bar |
| A key for the Pip-Boy that is let go counts whichever key went down | Pressing one of its six keys and letting go of another opens the page of the second |

## Ledger

349 rows, marked with one list, `cargo xtask mark -`: 332 `ported`, 10 `generated`, 7 `dropped`. One of them, `BSInputEventUser::HandleInputEvent` 0x1409f5280, lies in `BuildABot`, and one, `MenuCursor::ShouldHandleEvent` 0x142113e50, was left to this task by `2-ui-stack`. The lines have this form:

```text
ported	f4_ui::controls::Keys::open_menu crates/f4-oracle/tests/ui_names/keys.rs::the_same_keys_do_the_same	0x1412ab100
ported	f4_ui::names::Named::text crates/f4-oracle/tests/ui_names/main.rs::menus_have_the_same_names	0x14204a830 0x14204a890 …
dropped	all handlers of keys are functions of f4_ui::controls::Keys	0x1412a8010 0x1412a80f0 0x1412a8630
generated	f4_ui::controls::Keys	0x1412a7af0 0x1412a7b90 0x1412a9c00 0x1412aa100
```

One is `untested`: `StartMenuBase::UpdateRemapMode`, which only hands on the events of a frame.

**40 rows stay open**, as what they need is not here:

| Rows | Who should take them |
|---|---|
| `ObjectiveData`, `ShowHUDMessageEvent`, `ThrottleMessageData` (4) | What the HUD tells (11), with its queue. `News` has heading, sound and pause |
| `StartMenuBase::SaveControls` | Pause and settings (5): write `Controls::custom` to its file, call `onSettingsSaved` |
| `UIUtils`: sounds of menus and of the Pip-Boy (4) | The first slice with sound in menus |
| `UIUtils::GetHUDTextForCommandOnTarget` | What one looks at (13): it asks about furniture, doors, locks and owners |
| `UIUtils::SetText` | `hud-frame` (9), which uses it most |
| `UIUtils::KillScreenEffects` | The player's effects on the picture |
| `UIUtils::GetEffectHPGain`, `GetPlayerHPGain` (2) | Meters (10) or items (15) |
| The mouse on a screen in space: `PickScreen`, `GetMouseScreenPos`, `GetRefractionOffset`, `SetScreenGeometry`, start-up code of their variables (7) | The frame of the Pip-Boy (17) |
| What can be changed at a workbench: `HasNullMods`, `PlayerHasWeapons`, `ReferenceHasArmor`, `ShouldShowModSlot` and their functions (12) | Workbenches (27, 28). `Workbench::when_used` takes the answer |
| Choosing a robot (3) | Building robots (31) |
| The seven attributes of `UIUtils`, kept as pointers (4) | Whoever needs them: `ActorValue` is known here |

## What was not tested

- No real menu, movie, window or gamepad.
- Loading the picture for a save, the console and all that `Request` asks for.
- `HelpMessageManager`, favorites and other receivers of events that look at them by themselves.
- Mods: that their movies use these names was not looked up.

## Slices that should follow

1. Whoever calls this from the frame: fill `Situation`, carry out `Request`. Best together with `Surroundings` and `Player` of `2-ui-stack`.
2. `hud-frame` (9), which was waiting for the modes.
3. Favorites (23), which get the events right after `Keys`.
