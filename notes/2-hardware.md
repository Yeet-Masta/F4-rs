# 2-hardware: real keys, mouse and gamepads, and looking around (P2b)

**New dependency: `gilrs` 0.11.2**, which HANDOFF.md section 4 names as the likely one. More about it under "Decisions".

**Builds on** `claude/2-input` and `claude/2-settings`. The second is not in the brief, but the player's speed and inversion are in files that only it can read.

**Outside of the paths of the brief:** `crates/f4/src/view.rs` (makes the devices, 26 lines), `main.rs` (the text that explains `f4 walk`), a new `crates/f4/src/view/hands.rs`, `.cargo/config.toml` and `deny.toml` (both for `gilrs`), and `Cargo.toml` of the workspace, `f4`,
`f4-platform`, `f4-gameplay` and `f4-oracle`.

## Result

- **`f4_platform::input::hardware::Devices`** implements `Hardware`. It takes events of a `winit` window, keeps them until the next frame, and reads and shakes gamepads.
- **`hardware::keys::key_of`** gives Windows' number for a key. Letters count by what the player's keyboard writes, digits by their place, and signs by a table for German, French, Italian and Spanish keyboards, as in Windows. So `W` is where the player reads it. Greek and Russian
  keyboards work like an American one.
- **`hardware::gamepads::Gamepads`** reads all makes as an Xbox controller, through `gilrs`. The first one counts, until somebody presses a button on another.
- **`f4_gameplay::controls`** is what the hands do to the view: `Looking::turn` (speed, curve, acceleration, snapping to an axis, inversion, sights), `fastest_turn`, and `Facing::turn` with the limits up and down. 25 settings, with the original's names and defaults.
- **`f4 walk`** goes through all of it, with the settings of `Fallout4.ini` and `Fallout4Prefs.ini`, the control map in `Fallout4.exe` beside the `Data` folder, and `ControlMap_Custom.txt` there. Without the program it knows the 12 usual actions and says so.

What changes for whoever uses `f4 walk`:

| Before | Now |
|---|---|
| E and Q go up and down | Jump (Space) and Sneak (left Ctrl), as E and Q are Activate and V.A.T.S. |
| The mouse turns 0.115 degrees for each step | 0.227 degrees to the sides and 0.128 up and down with the usual settings, as in the game for somebody who stands |
| One can look straight up and down | 80 degrees, as in the game (`fPlayerMaxLookUp`, `fPlayerMaxLookDown`) |
| No gamepad | Sticks, buttons, and both attacks shake it for 0.3 seconds, so that one can try that |

## Proof

`crates/f4-oracle/tests/turning.rs`, with `exe`:

| Test | What is equal |
|---|---|
| `hands_turn_the_view_alike` (C1) | 1,500 series of 100 frames, with usual and random settings: mouse or stick, speeds, sprinting, riding, sights, a camera that drifts, frames from 0 to 1 second. Speed, strength and the angles of the player, to the last bit |
| `nobody_looks_further_than_in_the_game` (C1) | 5,000 angles with any settings and limits |
| `keys::every_key_that_the_game_names_can_be_pressed` | Each of the game's names for keys has a key |
| `keys::keys_of_other_countries_have_the_numbers_that_the_game_names` | The four tables of other keyboards. Five of their 40 names are left out: no key writes them without Shift or Alt, or Windows disagrees |

The game's own functions run one after another, in its order. **Two steps between them are done by hand in the test**, as they are in movement code that does not run there: the part that the hand asks for times the fastest turn, and the speed times the length of the frame.
Only the sign of a 0 may differ.

Without the game: 18 tests for devices, with made-up events (a tap between two frames, a key that goes up under another layout, two keys that mean the same, a window that goes to the back and comes again), 5 for turning, 4 for what `f4 walk` does.

**The real program, here in the cloud:** `f4 walk` ran in a virtual X11 display with `ConcordMuseum01`, and `xdotool` played keys and the mouse. Walking 3 seconds gave 1,191 units of 1,200. 500 steps of the mouse gave 113 degrees, and 227 with twice the speed in
`Fallout4Prefs.ini`, which also turned up into down. A `ControlMap_Custom.txt` with Forward on I, a French layout, losing the focus with a key down, and a folder without the program worked as they should.

**Planted errors:** 48 in turning, of which the game's comparison found 46. One of the two others changes nothing (inverting before or after snapping to an axis), the other (`fLookSnapToAxisStrength` of exactly 1) has a test of its own now.
28 in devices, keys and `f4 walk`, of which 25 were found at once. Two of the others showed conditions that had no effect, which are gone, and one a missing test, which is there. The tests also found a mistake in the first version: a window that went to the back and came again between two frames kept its keys.

## What was not tested

- **Any real device**, and Windows: there it was only checked that it compiles. The list below is for the owner.
- **Shaking**, beyond that the right numbers reach `Hardware::shake`. `gilrs` changes the motors every 50 milliseconds, the original in each frame.
- Wayland. Touchpads: that 40 pixels are one step of a wheel is a guess.
- Somebody who rides, sits or is in power armor: `Facing::turn` has the limits of somebody who stands.

## Ten steps for the owner

Start `f4 walk "<game>\Data" ConcordMuseum01`, with a gamepad unplugged at first. Each step should do what it says; if not, the number of the step is enough to tell.

1. W, A, S, D walk, Space goes up, the left Ctrl down, the left Shift makes it fast.
2. Click on the window and move the mouse: it turns as fast as in Fallout 4, and up is up. Escape lets go of the mouse.
3. In the game, change the speed of the mouse and turn on "Invert Y". Start again: both are so here too.
4. In the game, put Forward on another key. Start again: that key walks, and W does not.
5. Hold W, press Alt and Tab, and let go of W. Come back: one stands still.
6. Hold W, and tap D quickly many times: each tap is a small step, and nothing keeps going.
7. Plug in the gamepad while it runs. The left stick walks, slower if it is moved only a little. The right one looks around. The keyboard does nothing now but Escape.
8. Hold the right stick at its edge: turning gets faster for about a second. Barely moving it does nothing.
9. Both triggers shake the gamepad, the right one deeply, the left one finely. Hold one and close the window at once: it stops.
10. Unplug the gamepad: keyboard and mouse work again. If there is a gamepad of a PlayStation, do 7 to 9 with it too: the lowest of its four buttons has to be A.

## Decisions

- **`gilrs`**: Apache-2.0 or MIT, kept up to date, knows the layouts of hundreds of gamepads, and can shake them. It brings 9 packages on Linux (itself, `gilrs-core`, `fnv`, `inotify`, `inotify-sys`, `libudev-sys`, `nix`, `uuid`, `vec_map`), and 5 on
  Windows (the same without the four for Linux), where `wgpu` already has the large one, `windows`. `inotify` and `inotify-sys` have the ISC licence, which only asks to keep the notice, so `deny.toml` names them.
- **Windows.Gaming.Input and not XInput** on Windows, as `gilrs` has it by default. It also knows gamepads of a PlayStation, which the original supports with a library of Sony.
- **`libudev` without its files for building.** `libudev-sys` asks `pkg-config`, which fails where `libudev-dev` is missing: on the cloud machines, perhaps in CI, and on the owner's PC. `.cargo/config.toml` names the library itself, which each Linux with systemd has.
  Without that, everybody would have to install a package before anything builds.
- **A tap between two frames counts.** The game asks for the state of a key once in a frame. `Devices` tells of one change for each key in a frame, and the next one later.
- **No `unsafe`.** On Windows, `MapVirtualKey` would know the numbers of keys for every layout in the world. The table covers those that the game knows. A British keyboard has its `'` and `#` as an American and a German one.
- **The light of a gamepad stays as it is**: `gilrs` cannot change it.
- A gamepad has to have two sticks and the button A. Some mice and keyboards say that they are joysticks, and a gamepad turns the keyboard off.

## Rows for CHANGES.md

| What the original does | What happens here | Who could notice | Test |
|---|---|---|---|
| Loses a key that goes down and up again between two frames | It counts, for one frame | Whoever taps quickly while the game is slow | `a_tap_between_two_frames_is_not_lost` |
| On a British keyboard, the console is on `'` | On the key left of the 1, as elsewhere | British players | None |
| Changes the light of a PlayStation's gamepad for the Pip-Boy and power armor | Does not | Who has one | None |

## Ledger

8 rows, all `ported` with `hands_turn_the_view_alike`:

```
cargo xtask mark ported "f4_gameplay::controls::Looking::turn <test>" 0x140f437f0 0x140f46000
cargo xtask mark ported "f4_gameplay::controls::Looking::count_time_at_edge <test>" 0x140f4bc80
cargo xtask mark ported "f4_gameplay::controls::Looking::set_drift <test>" 0x140f437d0
cargo xtask mark ported "f4_gameplay::controls::snap_to_axis <test>" 0x140f45e90
cargo xtask mark ported "f4_gameplay::controls::fastest_turn <test>" 0x1424cb7b0 0x1424eb210 0x1424eb280
```

Used and proven only in part, so still `todo`: `Actor::SetLooking` 0x140d982c0 (no riding, no sitting), `Actor::SetHeading` 0x140d720c0 (no animations that hold the actor), `PlayerCharacter::FilterControllerOutput` 0x140ec1700 (only turning), both `LookHandler::HandleEvent`
(0x140f49770 and 0x140f49830, which also stop a dialogue's camera), and the spring 0x1404a6960, here for two axes and not three.

## Slices that should follow

1. The rest of `PlayerControls` (slice 55 of the AI's map): walking with its curves (`InitLerpGraph`, `GetLerpGraphValue`), smoothing, handlers of the other actions. It can use `Looking` and `fastest_turn` as they are.
2. Cameras: who turns, the camera or the player (`AllowCharacterRotation`, `IsCameraDrivingLooking`), is asked before `Facing::turn`.
3. Menus: `Devices` already gives the pointer, the wheel and typed text. `f4 walk` only leaves them out.
