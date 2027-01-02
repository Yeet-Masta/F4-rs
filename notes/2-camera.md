# 2-camera: where the eye is and where it looks (slices 56 and 57 of the map of the AI)

New dependencies: `f4-gameplay` uses `f4-core`, `f4-physics` and `glam`. For its tests, `f4-oracle` uses `f4-gameplay`, `f4-world` and `slotmap`. All were in the workspace already.

## Result

`f4_gameplay::camera` says for each frame where the eye is, how it is turned and how wide one sees. `Camera` is the one of the player, with a stack of 13 views as in saves.

| Module | What it does |
|---|---|
| `first_person` | Out of one's own eyes: lag on stairs, how arms and camera share the pitch, sights, sitting |
| `third_person`, `third_person::search` | From behind: distance, height, shoulder and delay, zoom, looking around, moves from animations, looking for a free place at walls |
| `seated`, `mounted`, `bleedout`, `vanity`, `free`, `menu` | The other views of the player |
| `staged`, `shot`, `path` | V.A.T.S. and dialogue: shots (`BGSCameraShot`), which path (`BGSCameraPath`) fits, and turning to where nothing is in the way |
| `dialogue`, `talking` | Whom a dialogue shows and when the shot changes; when the player turns to somebody, walks or steps back, and sees less of the rest |
| `picking` | The camera of the menu of V.A.T.S. |
| `changes`, `views` | Buttons, and going from view to view |
| `shake`, `field_of_view`, `spring` | Shaking, widths, soft movement |
| `walls`, `solid` | Keeping out of walls, making people invisible who are too close, and which bodies count |

**Nothing calls it yet.** The frame of `f4-game` has to, once player and controls are there.

What comes from outside, as plain data or a small trait:

| From | As |
|---|---|
| Player and mount: place, angles, eye height, seat, weapon, speed | `Followed`, `Doing`, `Drawn`, `Seat`, `Mount` |
| Mouse, stick, buttons | `Frame::look`, `FreeInput`, `Press` |
| Bones of the body and of the arms | `Bones`, `Arms` |
| Physics | trait `Walls`. `Solid` has it on top of `f4_physics::Physics` and the trait `Bystanders` (to whom a body belongs, and whether a triangle was met from behind) |
| People, their parts, the picture on the screen | trait `Scenery` |
| Voices, conditions, recorded movements of cameras (NIF) | trait `Surroundings` of `dialogue` |
| Effects on others: show arms, fade somebody, turn, stop the dialogue | a list of `Effect` and `Cue` |

## Proof

`crates/f4-oracle/tests/cameras/`, 17 tests, each against functions of the executable (C1). Both sides get the same made-up people, settings and input, and are compared **after each of hundreds of frames**: place, turn, width, heading, who was turned or made invisible, which view is on and which ones wait. Seed 0 has the real settings, the others made-up ones.

| Test | Frames | What |
|---|---:|---|
| `out_of_ones_own_eyes`, `through_iron_sights` | 31,200 | First person, arms, sights, shaking |
| `from_behind` and four like it | 96,000 | Third person: quiet, with everything that one does, between walls, by bones, somebody else |
| `on_a_mount` | 40,000 | Riding |
| `from_one_view_to_another` | 80,000 | All changes at random, also sitting, bleeding out, menus, free camera, animations |
| `buttons_change_the_view` | 60,000 | `HandleEvent` of the views |
| `shots_follow_people`, `shots_of_vats`, `dialogues` | | Shots, the 20 balls, and the whole view of dialogue, with scenes, menus and voices |
| `the_same_paths_are_chosen` | | Made-up plugins with trees of paths |
| `the_same_bodies_stop_the_camera` | | `IsValidCollision` with any body |
| `the_player_looks_at_who_talks` | 24,000 | Turning, and the width while the menu is open |
| `what_the_player_picks_in_vats` | 24,000 | The camera of the menu |

Places are right within 0.0001 to 0.001 of their distance, as the original builds rotations from tables and we do not. Each larger tolerance has its reason beside it.

Without the game, 15 tests of `f4-gameplay` have values worked out by hand.

### Planted errors

104 different ones, one at a time. 91 were found at once by the tests against the game. The other 13:

- **8 showed gaps, which are closed**, and are found now: the timer for short lines, the shoulder, the camera at somebody else, the global variable for looking around in a seat, how the arms follow and how far they may be behind, a sight that says 0, and whether a rider looks as far aside as they can.
- **1 showed a condition that changes nothing**, which is gone.
- **1 is only found by a test without the game**: how close the camera has to be for somebody to become invisible.
- **3 are not found.** All three need states that the tests do not reach: sitting down with a heading below minus half a turn, letting go of the button while the view may not change and one sits, and an animation that begins while one looks around and walks by the directions of the screen. The machine code says the same in all three.

Closing the gaps also **showed a real error in the port**: if somebody who sits zooms in to the first person, the last picture from behind has to be level already.

## Not tested

- **The running game.** Nobody has looked through this camera.
- **Real physics.** The tests answer "what is in the way" on both sides with the same made-up walls. Which bodies count is proven (`IsValidCollision`); what `Solid` asks of `f4_physics`, and `Near::is_close`, are only tested by hand. Physics does not say whether a triangle was met from behind, which the camera passes: `Bystanders::is_back` has to. If `f4_physics::Hit` told it, that function could go.
- `Walls::is_way_free` passes over whoever owns the body. The original goes by the group for collisions.
- Answers of the 20 balls come in the next frame here. In the game they come when its threads are done.
- Real bones, animations and recorded cameras. They were made up.
- The camera for trailers (a flag that nothing in the game sets) is left out.

## Decisions

- **One `Camera` with a stack of views**, as views come back to each other and saves have their numbers. What a view remembers is in its own type.
- **Third person, sitting, riding, bleeding out and animations share `ThirdPerson`**, as in the original, where they are derived from it.
- **Effects are a list and not calls.** So the camera knows nothing of actors, and the order can be compared with the game.
- **Two angles that the original turns into a matrix and back stay as they are**, except where its roundings or mix-ups show.
- **The machine code decides.** The C++ has wrong names or signs in some places: which buttons ask whether the view may change, and which field of a default object limits looking around in a seat.

Errors of the original that are **kept**, as they are part of how it feels or as data could depend on them:

| What | What happens |
|---|---|
| A path that may be without shots, but has some | Plays nothing |
| A shot at an attacker without a model | Moves where the camera stands, instead of where it looks |
| The recorded camera of a shot | Stays for the next shot that has none, even in the next dialogue |
| A shot of V.A.T.S. about nothing | Keeps the last turn |
| A dialogue that begins right after another one ended | Loses what it knows in its first frame, with what was left of the one before |
| The list of shots, when it goes round | Leaves its first shot out |
| How much of the way from a wall is free | Is measured from west to east only |
| The camera that comes after the player's heading | Goes the other way around from a quarter turn on, and not from half a turn |
| The tries to look around a corner | Mix up which ray had which direction if one of them hit nothing, and their range of headings is not centered |
| Going from the first person to another view | Begins at a place that is measured from the player, as if it were one in the world |
| The camera of somebody who bleeds out, next to a wall | Adds 90 degrees as 90 radians |

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Camera paths that name each other in a circle as the one before | Never ends | Stops after as many steps as there are paths | Broken mods only | None |
| A dialogue without any path that fits, if the plugins have no path to fall back on | Crashes | Shows no shot | Broken mods only | None |
| A scene asks for a shot without a target before anybody has spoken | Crashes | The shot has no target | Scenes of mods | None |
| A dialogue of which no shot can be shown | Looks for one for ever | Tries each once | Broken mods only | None |

## Ledger

`cargo xtask mark -` with lists, as there were 440 rows. Where another task had closed a row in the meantime, its word stands. Of 514 rows in these files and 24 of `PlayerCharacter` that were open:

| Became | Rows | What |
|---|---:|---|
| `ported` | 241 | Each with its function and one of the tests above |
| `merged` | 55 | Mostly copies of Havok's functions for shapes that `CameraCaster.cpp` has of its own. Compared byte by byte, also in all that they call, with the copy whose address is in the note |
| `generated` | 59 | Constructors, destructors, global values, factories |
| `dropped` | 82 | Getters, names of controls, functions that only find nodes or that nothing calls |
| `todo` | 101 | See below |

## What should follow

| Slice | Functions that are open for it |
|---|---|
| Saves: the state of the camera and of its views | `SaveGame`, `LoadGame`, `Revert` of `PlayerCamera`, `FirstPersonState`, `ThirdPersonState`, `FreeCameraState`, `HorseCameraState`, `DialogueCameraState` |
| The player: who starts dialogue cameras, and from which side | `PlayerCharacter::TryDialogueCamera` 0x140ea3060, `UseLeftSideDialogueCameras` 0x140ea2a20, `StartDialogueCameraOrCenterOnTarget` 0x140ea3990, `UpdateCamera` 0x140e9e4d0, `PlayerCamera::StartPlayerDeathCamera`, `GetCameraPosition` |
| Controls: which buttons each view listens to | `ShouldHandleEvent` of the views, `PerformInputProcessing`, `ProcessEvent` |
| Physics: the camera's own body, and the casts themselves | `MovePhysicsBodyToWorld`, `UpdateCameraRigidBodyPos`, `CameraCaster::Pick`, `CastRay`, `KeepOutOfCharacter` |
| The map: the world far away while the map is open | 14 functions of `WorldCameraMode` |
| The frame: what the camera does for sound and for what is drawn | The rest of `PlayerCamera::UpdateCamera` 0x141249690 and `SetCameraRoot` 0x141248ee0 |
