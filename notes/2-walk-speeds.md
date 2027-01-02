# 2-walk-speeds: from a direction to a speed (N1, slice 14 of 2-map-rest)

No new dependency, and no shared type is changed. `f4_navigation::walk` uses what the crate had: `f4_core` maths and settings, and `f4_forms::movement::Speeds`.

## What is there

Who plans a way says in each frame in which direction and how fast somebody is to go, and where they are to look (`Plan`). `Steering::next` makes a `Step` out of it: how fast they go and turn in this frame, seen from the body. Nothing here moves anybody: that is for `2-ground` and the physics.

| File | What |
|---|---|
| `walk.rs` | `Plan`, `Body`, `Step`, `Motion` |
| `walk/steering.rs` | `Steering`: everybody but the player. Gets faster and slower, turns before or while walking, goes sideways, slows down for a goal, and lets animations do it if one fits |
| `walk/player.rs` | `PlayerSteering`: what the hands want becomes a step. Waits whether a walk becomes a run, smooths, plays transitions, lets the legs blend |
| `walk/flight.rs` | What flies (`turn`), what does at once what is planned (`follow`), and `Planned`, for those who ask where somebody is going |
| `walk/animated.rs` | Steps of who is moved by an animation (`go_on`, `Animated`), and when that takes over (`Handover`) |
| `walk/choice.rs` | Which animation fits for a start, a stop or a turn, with and without a path |
| `walk/transitions.rs` | From which way of moving to which one (`Transition`), with the names and numbers that conditions of animations have |
| `walk/clips.rs` | What an animation does to somebody: way, turn, and when it can be corrected, from its events |
| `walk/correction.rs` | What an animation gets wrong, added evenly (`Glide`) or towards a place (`Approach`) |
| `walk/smoothing.rs`, `walk/speed.rs`, `walk/angles.rs` | The formulas below all that |
| `walk/saved.rs` | What saves keep of each |

**How a frame goes.** `Steering::next`, or `PlayerSteering::next`, or `flight::turn` with `flight::follow`. While an animation moves somebody, `animated::Animated::next` adds it to the step, or `go_on` takes its place. Then `Glide::next` or `Approach::next` say what has to be added to correct the animation. In the original these are agents that a controller calls in an order; the controller is the slice after this one.

**What others have to give:**

| Trait or type | Asks | Who can answer |
|---|---|---|
| `choice::Path` | Where the path leads, its places after a distance, the closest one, whether somebody turns at a place | Who follows a path, on top of `2-path-builder` |
| `choice::Animations` | Which animations are possible for a `Request`; play, forget and stop one; does one wait or play | `2-idles` for the conditions, `2-graph-clips` for playing |
| `clips::Clip` | Way, turn and events of one animation | `f4_animation::library::Clips` of `2-clips` |
| `player::Player` | What the hands want, and what the body allows | `2-input`, and the player |
| `saved::Archive` | Numbers and flags of a save | `f4-save` |
| `Surroundings`, `Body`, `Errand`, `Flight`, `Rest` | Plain values | Who runs the controller |

`Request::is_corrected` goes into `clips::candidate`: an animation that has to be corrected must be longer than 0.1 seconds.

## Proof (C1)

`crates/f4-oracle/tests/walk_speeds/`, run as `--test walk_speeds`. It is a folder beside the file of the brief, as it has six parts. 17 tests, 9 s in debug on 4 threads. Profiles `exe` and `plugins`; only the executable is read.

The game's own agents, filters and formulas run. Stand-ins are the body, the path (an arc), which animations there are and what they do, and the player's hands.

| Test | Compared |
|---|---|
| `walks_are_the_same` | 600 walks of 200 frames each: random bodies, speeds, goals, paths, lengths of frames, and a quarter with other settings. In each frame the step, the state, what animations were asked for and told, and blends. Now and then a save, and another mover in between |
| `players_are_steered_in_the_same_way` | The same for the player |
| `animations_are_corrected_in_the_same_way`, `paths_begin_with_the_same_animation`, `corrections_are_saved_in_the_same_way` | Courses, both ways to correct, the first animation of a path |
| `animations_move_in_the_same_way`, `animations_are_understood_in_the_same_way` | Steps with an animation; what its events mean, by their names |
| `what_flies_…`, `plans_are_followed_…`, `plans_are_remembered_…` | Flying, and who does at once what is planned |
| `transitions_have_the_same_numbers_and_names` | All of them |
| Six tests of formulas | 20,000 cases each |

Steps are the same **bit for bit**. Where a rotation is a matrix, the original uses another formula for sines than `glam`, so there is a tolerance, which stands beside its reason in each test.

`F4_ALL_WALKS=1` takes 20,000 walks of both kinds, 4 million frames each. All of it was the same, in 17 s in release. Before that, two of these walks differed, both because of the test: angles that grew to 14 turns, where the original's sines are off by 5e-6, and made-up animations that changed with the sign of a 0.

32 tests in `f4-navigation` need no game.

**83 planted errors**, one at a time. 74 were found at once. Nine were missed:

- Eight are found now, as the tests were sharpened: animations that end at the same place, goals at exactly the distance where somebody has to brake or to stop (two), no acceleration at all, people who cannot go sideways and walk backward, a path that ends where the animation does (two), and the length of what is infinite, which has a test without the game.
- One made no difference, in the original neither: it sets a direction that is overwritten right after. That code is gone.

The sharper tests also found a mistake of mine, see below.

## Where the C++ is not what the machine code does, or misleads

- The setting for going on with a correction is misspelt in the game: `bContinueTweeingAfterTweenerEnd`.
- `MovementHandlerAgentAngleGain` takes `fAngleGainRotationSpeedMinScale` where the C++ says "name unknown".
- A place on the way where somebody does something (`action`) is always soft: to get close to it is enough, whatever the goal says. I had that wrong first, and 600 random walks did not show it. Goals at exactly the distance where somebody has to brake did.
- The update of `MovementHandlerAgentStandard` for corrections adds a turn that nothing ever sets. It is left out.
- The player's two times `TimeUntilRun` and `TimeSinceRun` are set and never read.

## Decisions

- **Walkers are structs, not agents.** There is no list in which parts find each other by name: what somebody needs is an argument.
- **Sines and lengths as in the original** in `angles.rs`. The slowest speed is exactly 5, and a last bit decides whether somebody who is as slow as that still walks.
- **The same function writes and reads a save** (`Saved::visit`), so the two cannot differ.
- A number in a save that stands for no state leaves the state as it is. The original takes it over.

## Rows for CHANGES.md

None: nothing behaves differently on purpose. Found and kept, as walks are *feel* and nobody has compared them on a screen yet:

- Whether somebody can reach a goal by turning (`can_reach_by_turning`): takes the root of a circle's width for its radius, so the circle is much too small, and the answer too often yes.
- How fast somebody can go through a curve (`through_curve`): forgets the time that it takes to stop a turn to the other side.
- After an animation that turned somebody to the left, they keep the direction of walking that they had at its end. After one to the right or around, they go ahead.
- `Approach` counts the time for the way from the beginning of the *turn*, and that of the turn until the end of the *way*.
- For the first animation of a path, the *square* of a speed is compared with 5, the slowest speed.
- `Planned::direction` and `turn` take the angles of the body off twice.

## Not done

- **Two rows stay `todo`**: 0x1424f4530 and 0x1424f4570 write and read which animation was chosen, by name and number. Only `PathIdleData` calls them, the state of somebody who follows a path and plays an idle. They belong to that slice.
- Which kind of walker steers whom, in which order, and the numbers that kinds have in saves: that is the controller's.
- `f4_gameplay::controls` has formulas of its own for the pace and the fastest turn. They are the same by the look of them, and could use `walk::speed`. That file is not this task's.

## Not tested

- Anything in the running game, and how it looks.
- With real animations and paths: the tests make up both.
- The function of the original that clears an `Approach` and reads `keeps_facing` was read in the C++, and not run.
- In frames without any time, somebody whose animation lets them turn freely: the original divides by 0 there, and so does this. The test leaves that out.
- A half turn exactly, for what flies and for animations: rounding decides to which side it goes.

## Slices that should follow

1. **Walking along a path** (`MovementAgentPathFollower*`): gives `Plan`, answers `Path`, and plays the first animation with `choice::path_start`.
2. **The controller**: which walkers somebody has, in which order they run, arbitration, and saves.
3. `Animations` on top of `2-idles` and `2-graph-clips`, and `Clip` on top of `2-clips`.

## Ledger

234 of the 236 open rows: 123 ported, 76 dropped, 35 generated. Of the ported ones, three say `untested:` with the reason.

- **Rule for the 35 generated ones**: constructors that only set zeros, copies, destructors, members of hash tables and factories, and the start of constants. They were found by name; the constructors, copies and constants were read.
- **Dropped** are functions that name a kind of walker, sign it up, or do nothing.

The marks, where `w::` is `f4_navigation::walk::` and `T/` is `crates/f4-oracle/tests/walk_speeds/`:

```text
ported | w::animated::Handover::begin T/animated.rs::animations_move_in_the_same_way | 0x140280c00 0x140282b80
ported | w::animated::Handover::end T/animated.rs::animations_move_in_the_same_way | 0x140280cb0 0x140282c30
ported | w::animated::Animated::next T/animated.rs::animations_move_in_the_same_way | 0x140280e20
ported | w::saved::Saved::visit T/animated.rs::animations_move_in_the_same_way | 0x140281230 0x1402812c0 0x140282eb0 0x140282ed0
ported | w::animated::go_on T/animated.rs::animations_move_in_the_same_way | 0x140282d90
ported | w::player::PlayerSteering::new T/player.rs::players_are_steered_in_the_same_way | 0x140283720
ported | w::player::PlayerSteering::resume T/player.rs::players_are_steered_in_the_same_way | 0x1402839c0
ported | w::player::PlayerSteering::next T/player.rs::players_are_steered_in_the_same_way | 0x140283b00
ported | w::saved::Saved::visit T/player.rs::players_are_steered_in_the_same_way | 0x1402845c0 0x140284600
ported | w::player::PlayerSteering::change T/player.rs::players_are_steered_in_the_same_way | 0x140284790
ported | w::player::PlayerSteering::follow_animation T/player.rs::players_are_steered_in_the_same_way | 0x140284cb0
ported | w::player::PlayerSteering::turn_further T/player.rs::players_are_steered_in_the_same_way | 0x140284dc0
ported | w::clips::candidate T/animated.rs::animations_are_understood_in_the_same_way | 0x140285af0
ported | w::clips::average_turn T/animated.rs::animations_are_understood_in_the_same_way | 0x140285c90
ported | w::clips::windows T/animated.rs::animations_are_understood_in_the_same_way | 0x140286020
ported | w::angles::turn_speed T/formulas.rs::angles_are_the_same | 0x1424e9a20
ported | w::angles::direction T/formulas.rs::angles_are_the_same | 0x1424e9b50
ported | w::angles::angles_to T/formulas.rs::directions_from_rotations_are_the_same | 0x1424e9ba0
ported | w::angles::facing T/formulas.rs::directions_from_rotations_are_the_same | 0x1424e9be0
ported | w::angles::heading T/formulas.rs::angles_are_the_same | 0x1424e9fa0
ported | w::angles::elevation T/formulas.rs::angles_are_the_same | 0x1424e9fc0
ported | w::angles::heading_between T/formulas.rs::angles_are_the_same | 0x1424e9ff0
ported | w::angles::elevation_between T/formulas.rs::angles_are_the_same | 0x1424ea060
ported | w::angles::between T/formulas.rs::angles_are_the_same | 0x1424ea110
ported | w::angles::direction_from_body T/formulas.rs::directions_from_rotations_are_the_same | 0x1424ea800
ported | f4_core::maths::rotation::from_angles T/formulas.rs::directions_from_rotations_are_the_same | 0x1424e9d80
ported | w::speed::at_pace_in_direction T/formulas.rs::speeds_are_the_same | 0x1424ea160 0x1424ea180
ported | w::speed::in_direction T/formulas.rs::speeds_are_the_same | 0x1424ea320 0x1424ea3d0
ported | w::speed::can_strafe T/formulas.rs::speeds_are_the_same | 0x1424ea5a0
ported | w::speed::can_reach_by_turning T/formulas.rs::speeds_are_the_same | 0x1424ea5d0
ported | w::speed::Change::of_speed T/formulas.rs::changes_of_speed_are_the_same | 0x1424eaa70
ported | w::speed::after T/formulas.rs::changes_of_speed_are_the_same | 0x1424eaae0
ported | w::speed::before T/formulas.rs::changes_of_speed_are_the_same | 0x1424eab50
ported | w::speed::braked_turn T/formulas.rs::changes_of_speed_are_the_same | 0x1424eabd0
ported | w::speed::pace T/formulas.rs::speeds_are_the_same | 0x1424eb0e0
ported | w::speed::at_pace T/formulas.rs::speeds_are_the_same | 0x1424eb130
ported | w::speed::acceleration T/formulas.rs::speeds_are_the_same | 0x1424eb320
ported | w::speed::part_of_fastest_turn T/formulas.rs::speeds_are_the_same | 0x1424eb330
ported | w::speed::turn_acceleration T/formulas.rs::speeds_are_the_same | 0x1424eb3e0
ported | w::smoothing::steer T/formulas.rs::values_are_smoothed_in_the_same_way | 0x1424eb490
ported | w::smoothing::steer_and_turn T/formulas.rs::values_are_smoothed_in_the_same_way | 0x1424eb720
ported | w::speed::Change::to_stop T/formulas.rs::changes_of_speed_are_the_same | 0x1424ebe50
ported | w::speed::through_curve T/formulas.rs::changes_of_speed_are_the_same | 0x1424ebeb0
ported | w::smoothing::Following::next T/formulas.rs::values_follow_others_in_the_same_way | 0x1424ebff0
ported | w::smoothing::part_in_frame T/formulas.rs::values_are_smoothed_in_the_same_way | 0x1424ec270
ported | w::smoothing::part_way T/formulas.rs::values_are_smoothed_in_the_same_way | 0x1424ec2a0 0x1424ec2c0
ported | w::saved::Saved::visit T/steering.rs::walks_are_the_same | 0x1424f33a0 0x1424f33f0 0x142552710 0x1425527e0
ported | w::transitions::From::from_number T/transitions.rs::transitions_have_the_same_numbers_and_names | 0x1424f3490
ported | w::transitions::To::from_number T/transitions.rs::transitions_have_the_same_numbers_and_names | 0x1424f34c0
ported | w::transitions::Transition::of T/steering.rs::walks_are_the_same | 0x1424f34f0
ported | w::transitions::From::name T/transitions.rs::transitions_have_the_same_numbers_and_names | 0x1424f3830
ported | w::transitions::To::name T/transitions.rs::transitions_have_the_same_numbers_and_names | 0x1424f38b0
ported | w::transitions::From::all T/transitions.rs::transitions_have_the_same_numbers_and_names | 0x1424f3970
ported | w::transitions::To::all T/transitions.rs::transitions_have_the_same_numbers_and_names | 0x1424f39f0
ported | w::choice::path_start T/corrections.rs::paths_begin_with_the_same_animation | 0x1424f3bd0
ported | w::choice::play_transition_on_path T/steering.rs::walks_are_the_same | 0x1424f3d30 0x1424f3eb0
ported | w::choice::play_transition T/steering.rs::walks_are_the_same | 0x1424f4290
ported | w::choice::Judge::score T/steering.rs::walks_are_the_same | 0x1424f47c0
ported | w::choice::best_for_start T/corrections.rs::paths_begin_with_the_same_animation | 0x1424f5380
ported | w::choice::start_correction T/corrections.rs::paths_begin_with_the_same_animation | 0x1424f5aa0
ported | w::choice::start_request T/corrections.rs::paths_begin_with_the_same_animation | 0x1424f5c60 0x1424f5e40
ported | w::correction::Glide::new T/corrections.rs::animations_are_corrected_in_the_same_way | 0x1424f89c0 0x1424f8ab0 0x1424f8150
ported | w::correction::Glide::next T/corrections.rs::animations_are_corrected_in_the_same_way | 0x1424f83e0
ported | w::saved::Saved::visit T/corrections.rs::animations_are_corrected_in_the_same_way | 0x1424f86c0 0x1424f8840 0x14254ffb0 0x142550140
ported | w::correction::Glide::is_active T/corrections.rs::animations_are_corrected_in_the_same_way | 0x1424f8a40
ported | w::correction::Glide::seconds_left T/corrections.rs::animations_are_corrected_in_the_same_way | 0x1424f8a80
ported | w::correction::Correction::course T/corrections.rs::animations_are_corrected_in_the_same_way | 0x142537140 0x142537360 0x142537aa0
ported | w::correction::Correction T/corrections.rs::corrections_are_saved_in_the_same_way | 0x142536e30
ported | w::choice::Leftover::as_goal T/corrections.rs::corrections_are_saved_in_the_same_way | 0x142537000
ported | w::choice::Leftover::as_way T/corrections.rs::corrections_are_saved_in_the_same_way | 0x142536f60
ported | w::saved::Saved::visit T/corrections.rs::corrections_are_saved_in_the_same_way | 0x142537170 0x142537250
ported | w::correction::Correction::set_goal T/corrections.rs::corrections_are_saved_in_the_same_way | 0x142537330
ported | w::flight::turn T/flight.rs::what_flies_turns_in_the_same_way | 0x142547090
ported | w::flight::straight_blend T/flight.rs::what_flies_turns_in_the_same_way | 0x1425473c0
ported | w::flight::short_way T/flight.rs::what_flies_turns_in_the_same_way | 0x142547560
ported | w::flight::follow T/flight.rs::plans_are_followed_in_the_same_way | 0x142547b50 0x142548050
ported | w::flight::seen_from T/flight.rs::plans_are_followed_in_the_same_way | 0x1425485b0
ported | w::correction::Approach::new T/corrections.rs::animations_are_corrected_in_the_same_way | 0x1425502d0 0x142550370
ported | w::correction::Approach::next T/corrections.rs::animations_are_corrected_in_the_same_way | 0x14254f960 0x142550440
ported | w::correction::Approach::is_active T/corrections.rs::animations_are_corrected_in_the_same_way | 0x142550330
ported | w::correction::Approach::seconds_left T/corrections.rs::animations_are_corrected_in_the_same_way | 0x142550350
ported | w::flight::Planned::new T/flight.rs::plans_are_remembered_in_the_same_way | 0x142550ba0
ported | w::flight::Planned::speed T/flight.rs::plans_are_remembered_in_the_same_way | 0x142550c70
ported | w::flight::Planned::direction T/flight.rs::plans_are_remembered_in_the_same_way | 0x142550c80
ported | w::flight::Planned::turn T/flight.rs::plans_are_remembered_in_the_same_way | 0x142550cd0
ported | w::saved::Saved::visit T/flight.rs::plans_are_remembered_in_the_same_way | 0x142550d40 0x142550dd0
ported | w::steering::Steering::resume T/steering.rs::walks_are_the_same | 0x142551560
ported | w::steering::Steering::next T/steering.rs::walks_are_the_same | 0x142551650
ported | w::steering::Steering::ask T/steering.rs::walks_are_the_same | 0x1425528f0 0x1424f5e30
ported | w::steering::Steering::update T/steering.rs::walks_are_the_same | 0x142552c30
ported | w::steering::Steering::turn_and_go T/steering.rs::walks_are_the_same | 0x142552fc0
ported | w::steering::has_to_adjust T/steering.rs::walks_are_the_same | 0x1425539c0
ported | w::smoothing::turn_by T/steering.rs::walks_are_the_same | 0x142553f60
ported | w::correction::Approach::new untested: read in the machine code; it sets the fields that the test sets itself | 0x14254f6c0
ported | w::player::PlayerSteering untested: sets the field smoothing, as the test does itself | 0x1402846a0
ported | w::clips::candidate untested: only adds the name and number of the animation, which is an argument here | 0x140285c30
generated |  | 0x140281cb0 0x140285250 0x1424f32f0 0x1424f3390 0x1424f7f00 0x14254f480 0x1425509b0 0x1425512a0 0x142536d20 0x142536d50 0x142536dc0 0x140281de0 0x1402822b0 0x140282470 0x140282630 0x1429be800 0x1429bea20 0x1429bed50 0x142b3a380 0x142b3df60 0x142b3e200 0x142b3e3c0 0x142b3e580 0x142b3e700 0x142b3f280 0x142b3f4c0 0x142b3f6c0 0x1402837e0 0x1424f8060 0x14254f5e0 0x142b39a80 0x142b39b60 0x142b39b80 0x142b39d80 0x142b3f420
dropped | counts the references to what is a value here | 0x1424f3b60 0x1424f3b70
dropped | to correct nothing is a None | 0x142537130
dropped | keeps the number of who is moved, which nothing reads | 0x1424f8120 0x14254f690
dropped | sets two times that nothing reads | 0x140283940
dropped | gives back the speed or direction of the body, or no angle; who asks has the Body | 0x140284700 0x140284720 0x140284760
dropped | only names the kind of walker; each is a type or an enum of its own here | 0x1425514f0 0x140280d40 0x140280da0 0x140280e00 0x140282cb0 0x140282d10 0x140282d70 0x140283a20 0x140283a80 0x140283ae0 0x140284da0 0x1424f8300 0x1424f8360 0x1424f83c0 0x142546fb0 0x142547010 0x142547070 0x142547a70 0x142547ad0 0x142547b30 0x142547f70 0x142547fd0 0x142548030 0x1425484d0 0x142548530 0x142548590 0x142548b10 0x142548b70 0x142548bd0 0x14254f880 0x14254f8e0 0x14254f940 0x142550a50 0x142550ac0 0x142550b20 0x142551410 0x142551470 0x1425514d0 0x142551510
dropped | adds a turn that is always 0 | 0x1425526c0
dropped | a walker gets its surroundings as arguments; there is no list in which parts are found by name | 0x140280d10 0x140280d20 0x140282c90 0x140282ca0 0x1402838a0 0x1402838f0 0x140284d60 0x1424f8260 0x1424f82b0 0x14254f7e0 0x14254f830 0x142550b30 0x142550b60 0x1425513d0 0x142551530 0x142551540
dropped | does nothing | 0x140281220 0x140282ea0 0x1402845b0 0x1425473b0 0x142547b70 0x1425480d0 0x142548710 0x142548bf0 0x142548c00 0x142550c60 0x1425526b0
```
