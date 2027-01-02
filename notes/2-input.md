# 2-input: keyboard, mouse and gamepad

No new package. `f4-platform` now depends on `f4-core` and `bitflags`, which the workspace already had. For that, `crates/f4-platform/Cargo.toml`, one line of its `lib.rs` and `Cargo.lock` changed, which the brief does not name.

## Two things that the brief has differently

- **The control map is not in `Fallout4 - Interface.ba2`.** No archive of the base game has one. The original has it as a text inside `Fallout4.exe`, as well as the names of keys and buttons for five kinds of keyboard. `Tables::find` finds them in the
  owner's executable by how each begins, so that nothing of them is in this repository. So proof B is: that text is read completely.
- **How fast the camera turns is not part of this.** That is done by `PlayerControls` (`ProcessLookInput` and others), of which the brief wants only the events. What is here: dead zones, and how often a held stick repeats itself in menus.

## Result

`f4_platform::input`:

| Module | What it does |
|---|---|
| `input` | `Input` holds all of it. `Input::poll` asks a `Hardware` and gives the events of a frame, each with its meaning. `Input::label` says what a text shows for an action |
| `tables` | Finds the original's tables in the executable |
| `buttons` | Numbers and names of keys and buttons |
| `controls` | The control map with its 33 contexts, remapping, and `ControlMap_Custom.txt` as bytes |
| `event` | What the player did, and what it means: an action, a forbidden action, or nothing |
| `keyboard`, `mouse`, `gamepad` | State of the devices, how long buttons are held, dead zones, directions of sticks, the gamepad's light |
| `layers` | What quests and menus forbid (`BSInputEnableManager`), and its part of a save |
| `rumble` | What makes a gamepad shake, and how strongly it should |
| `pictures` | Which letter of the font with buttons stands for a button |

`Hardware` is the small trait for a window and a gamepad: `read`, `shake`, `shine`. **Nothing implements it outside of tests yet**, and `f4 walk` is as it was.

## Proof

In `crates/f4-oracle/tests/input.rs`, all against the game's own code (C1), which constructs its control map, devices, queue of events and layers itself. Only Windows, the gamepad and the file system are stand-ins.

| Test | What is equal |
|---|---|
| `the_tables_are_those_that_the_game_uses` | The text of the map, and each name and key code for 65,536 numbers of each device, with five keyboards |
| `every_key_means_the_same_in_every_context` | Every mapping in all 33 contexts |
| `made_up_maps_are_read_alike` | 300 made-up maps with odd numbers, several keys and links |
| `players_change_their_controls_alike` | 300 series of 30 changes, the bytes of the file with them, and a start with that file |
| `the_same_contexts_count` | The stack of contexts |
| `the_same_presses_make_the_same_events` | 250 series of 60 frames: keys, text, mouse, gamepad that comes and goes, layers, contexts, text fields |
| `windows_means_the_same_key` | What Windows calls a key, to the number that the map has |
| `sticks_and_triggers_give_the_same_numbers`, `sticks_point_to_the_same_side`, `menus_change_how_fast_a_stick_repeats` | Bit for bit, 5,000 cases each for the first two |
| `layers_forbid_the_same`, `flags_have_the_same_names` | Layers, who is told what, and the bytes of a save |
| `saves_have_their_layers` | Their part of the four saves in `private/saves`, without unread bytes (B), and loaded as the game loads it. Needs the profile `saves` |
| `gamepads_shake_and_shine_alike` | Strength of both motors, and the color of the light |
| `labels_are_the_same` | What `UIUtils::GetButtonHTMLFromUserEvent` writes |

Planted errors: 44 (`tests/input.rs` in debug). 39 were caught at once. Four were missed and are caught now, after the tests got more cases: an action that belongs to no group, a stick exactly on its dead zone, a gamepad that is turned off in the settings,
and a shaking that lasts exactly one frame. The last one, `>` for `>=` at the dead zone of a trigger, gives 0 either way.

The comparisons found four mistakes in the first version: the order of linked mappings, a gamepad that already counted in the frame in which it is found, a gamepad's buttons that were not forgotten when the window goes to the back, and what is forced after
`revert`.

## What was not tested

- A real window, keyboard or gamepad. Gamepads of a PlayStation.
- Windows' choice of keyboard: `Input::new` takes the `Layout`.
- `GetAllActiveDisables` and the two functions that list the names of several flags were not called themselves; what they consist of was.
- Time: nothing was measured. Searching the executable for the tables happens once.

## Decisions

- **Events of a frame are a list.** The original has a pool of objects, a queue, and a count for each receiver of what it has seen. Here everybody reads the same slice. `handled`, by which a menu stops an event, is not there: that belongs to who hands out events (`MenuControls`).
- **Every gamepad reports the buttons of an Xbox controller** (`gamepad::State`). So the library for gamepads of a PlayStation and the second set of bindings are dropped.
- **Order of equal buttons.** `find` and `sort` are the original's, and not those of the standard library, as they decide which of two actions with the same button counts.
- `Controls::remap` also updates linked mappings. In the original that waits until the file is written, which the menu does when it closes.
- Errors instead of crashes: a line of the map with too few columns, a custom file that ends too early or has a part without a size, a pattern of shaking without any time.

## Rows for CHANGES.md

| What the original does | What happens here | Who could notice | Test |
|---|---|---|---|
| Forgets the first buttons of a frame if there are more than 30, and characters beyond 15 | Keeps all | Somebody with both hands on the keyboard | `the_same_presses_make_the_same_events` knows the difference for buttons |
| Does not count how long a key without a name is held | Counts it | Nobody: no action can have such a key | The same |
| Writes a wrong size into `ControlMap_Custom.txt` from 51 changeable actions on one device on, as it drops bits of it | Writes the right one | Nobody with the original's map, which has 27 | None for so many |
| Reads the entries of the device before again (from the C++, not tried) if `ControlMap_Custom.txt` ends too early | Refuses the file and keeps the usual controls | Somebody with a broken file | `what_the_player_changed_is_stored_by_line` |
| Gives a gamepad of a PlayStation other numbers, and stores them in `ControlMap_Custom.txt` | Numbers as for an Xbox controller | Somebody who changed controls with such a gamepad: those changes mean something else or nothing | None |
| Keeps shaking if shaking is turned off in the settings just then | Stops | Few | `gamepads_shake_and_shine_alike` |

Found and **not** fixed, as it is about how the game feels and the owner has to agree:

- After the window was in the background, a button that had been down counts as held for its old time as soon as it is pressed again. A short press can then count as a long one.
- The pattern `Wave` of shaking is too strong from its second period on.
- Remapping an action that has no place on the mouse (`Quickkeys`, `Quicksave` and `Quickload`) to a key that is taken gives its key number to the mouse for the other action. It does nothing, but ends up in the file.

## Ledger

391 rows of `bsdevices`, which has no `todo` any more: 117 `ported`, 185 `dropped`, 89 `generated`. They were marked in one go with `cargo xtask mark -`, one line for each function with its path, test or reason.
Functions of `game/interface/UIUtils` that `pictures` and `Input::label` replace are not marked, as those rows belong to others: `0x1412bea10` (`Input::label`) and `0x1412c05b0` (`pictures::picture`), both proven by `labels_are_the_same`.

## Slices that should follow

1. `Hardware` for `f4`: the window with `winit` and a crate for gamepads (`gilrs` is the likely one), then `f4 walk` with `Input`.
2. `PlayerControls`: looking and moving from events, with sensitivity, acceleration and the curves of the sticks.
3. `MenuControls`: events for menus, and who stops them. Scripts of `InputEnableLayer` on top of `Layers`.
4. `Part::InputLayers` of a save to `Layers::save` and `Layers::load`, by whoever puts saves together.
