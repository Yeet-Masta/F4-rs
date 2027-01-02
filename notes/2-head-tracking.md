# 2-head-tracking: whom a head follows, frame by frame (AI7b)

Based on `claude/2-train5`, which has `2-ai-faces` and `2-ai-detection`. No new dependency.

## Result

`f4_ai::looking::tracking` has `Tracking`, which belongs to somebody who is near. It holds their `Attention`, `HeadDelay` and `Eyes`, and moves the lids of their `Face`. A frame has these steps, in the order of the original:

1. `notice_missing`, with the rest of their AI. It forgets targets that are gone, and lets the eyes of those whose head is off let go at the sides.
2. `track`, while they move. This is the whole of `ProcessTracking`: it chooses between the target of a scene and the default one, looks for a new default target, looks along the path without one, and turns the body if the head cannot. It gives a list of `Request`s.
3. `move_eyes` and `move_head`, once all have moved. The original moves the eyes first, but the two do not touch each other. Then `Face::update`.

`place()` is what the behavior graph gets. The game gives its graphs no angles but this place in the world, and the modifier of the graph makes angles of it. That modifier is no part of this slice.

`attend` changes targets, and sees to it that eyes and head follow. Nobody has to look at the truth values of `Attention` any more. `look_only_at`, `stop_looking_only` and `turn_off` are what scripts and animations call.

`tracking::path::PathSettings::place_on_path` is also what `CombatViewControllerPath::Update` needs, with its own least distance. That caller has its own greatest distance and time as well: it makes a `PathSettings` of them.

## What the caller has to bring

Nobody calls it yet. What is not there comes in as `Moment`, which is plain data, and through two small traits:

| What | From |
|---|---|
| `Surroundings::thing`, `best_target`, `can_look_at` | The references in the world, with `HeadTracking` and `best_target` of `2-ai-faces` |
| `Surroundings::has_noticed_player` | `Detection::request` with `Priority::Normal`, and whether `levels.highest()` is above 0 |
| `Path`, `Walker`, `Body::is_pathing`, `Body::faces_place` | Who moves people: slice 9 (`movement-control`) and N1b |
| `Body::head_is_at_end` | The variable `LookAtOutOfRange` of the behavior graph |
| `Body::should_turn` | A flag of the actor that scenes set (`2-scenes`) |
| `Request::Face`, `StopFacing`, `TurnTo` | Go to slice 9. `Face` and `TurnTo` want the smallest tolerance there is, and `Face` full speed |
| `Request::Meet` | The event `BGSHelloEvent` of the story manager, with the location of the first |

Also for the caller:

- People are only tracked if they are in the nearest level of processing, not dead, and not falling down. Otherwise the head lets go. The player in first person is tracked only with a target for a dialogue, a script or a procedure, and looks at whom they talk to as if a script wanted it. That is in `UpdateAnimationMovement` and `PlayerCharacter::Update`, which are not ported here.
- `ProcessTracking` also notes in each actor with a model whether the camera sees them, for the people whom scenes are filled with (`UpdateSceneFillers`). This is not done here, as it has nothing to do with heads: whoever ports that function can ask for it directly.
- The eyes get a new target even if it has no eyes: then they look straight ahead. `EyeView::target` is `None` for it.

## Proof

`crates/f4-oracle/tests/head_tracking.rs` (C1, 2 tests, PLACEHOLDER_TIME) lets somebody live in made-up worlds, for up to 400 frames each: PLACEHOLDER_COUNT. In each frame run the game's own

- functions that set and end targets, turn the head off, and set the target of the whole body,
- `UpdateHeadTrackTargets`, `ProcessTracking`, `UpdateEyeTracking`, `PendingHeadTrackQueue::Update` and `BSFaceGenAnimationData::Update`.

Then these are equal, bit for bit: all six targets, the one that is followed, what `BSLookAtModifierInterface` tells the behavior graph, the time until the next choice, the target of the body, the texture of the eyes, all 54 expressions, the blink, and what was asked of the body and the story manager, in its order. Half of the lives have the game's settings, the others random ones. A second test makes sure that each kind of request happens often enough.

Stand-ins answer for what other slices do: who is the best target and whether the head can turn there (compared in `faces_move`), detection, the path, the camera, menus, and whether somebody moves.

9 tests in `f4-ai` need nothing.

PLACEHOLDER_PLANTED

**Not tested**

- Nothing was seen in the running game.
- Players in first person whom somebody looks at: the eyes should go to the camera. It is the caller who gives that place.
- Settings that let eyes move backward or not at all, where the game divides 0 by 0.
- The signs and the order of `Request::Face` and `Request::StopFacing` in the mover: only that they are asked for.

## Found, and kept as it is

- **In the frame in which somebody chooses another target, they still look at the last one**, if that was an actor. The head waits for 0.4 seconds anyway, so it only shows if the body turns in this very frame.
- **While the player cannot save, people in scenes do not look away from where the scene wants.** The game asks for the third of the switches for character creation, which is the one for saving.
- **The target of a scene and the default one take turns**: 20 seconds for the scene, then until 3 seconds are over for the default one (`fAIStayonScriptHeadtrack`, `fAIRevertToScriptTracking`).
- People turn no heads to doors, but their eyes go there.

## For the eyes of somebody whose target is gone

The game keeps the model of the eyes for the rest of the frame in which somebody vanishes. Here they look ahead one frame earlier. No row for CHANGES.md, as the next frame is the same.

## Remarks on other files

- `candidates.rs`: `HeadTracking::is_too_far_from_player` is private, so `tracking.rs` has the two lines again. Whoever owns both can join them.
- `attention.rs`: `Attention::look_only_at` and `end(Reason::Script)` leave out what needs the whole person: nobody looks only at themselves, and afterwards another target may be chosen at once. `Tracking` does both, so use it and not `Attention`.

## Rows for CHANGES.md

None.

## Ledger

PLACEHOLDER_LEDGER

## Slices that should follow

1. **Calling it**: a stage of the frame that fills `Moment`, once people move (slice 9) and have graphs (16).
2. **The modifier of the behavior graph** that turns the head to `Tracking::place` and says `LookAtOutOfRange`: `BSLookAtModifier`, with `0x140834960` and `0x140834a10`, in the slices of behavior graphs.
