# 2-body-speeds: speed, size and direction of an actor (AI11)

Slice 11 of `notes/2-ai-map.md`. Begun at `claude/2-train14`, which has to be merged first. No new dependency, and no shared type is changed.

Nobody calls it yet: the running game has no actors that walk.

## What is there

In `crates/f4-ai/src/movement/`:

| File | What |
|---|---|
| `speed.rs` | `Hindrances::change`: a race's movement type becomes that of a person. `Runner` (can they run, what do their legs do), `way` and `movement_type` (which type holds now), `Known` (the type is remembered), `Hold` and `Freedom` (who can go or turn at all) |
| `speed/pace.rs` | `Paces`, `Urge`: how fast somebody wants to go. `Trip`: walk or run, by distance and reason. `Quickness`: how fast they get faster |
| `speed/sprint.rs` | `Sprinter::cost`, `Breath::after`: what a frame of sprinting takes, and what follows when nothing is left |
| `speed/feedback.rs` | `Feedback`: what animations hear when a wall or a crowd is in the way |
| `body.rs` | `Nature`: what a race says about moving, out of its numbers. `is_sneaking`, `set_sneaking` |
| `body/height.rs` | `Heights`: body, eyes and looks in each pose. `KnownHeight` |
| `body/angles.rs` | `LookLimits`, `limit_roll`, `Steering` (can they get another heading), `Poise` (pitch with what the ground adds, angles of the model, ceilings) |
| `body/eyes.rs` | Where eyes are and point, for people and the player |
| `body/fall.rs` | `Support`, `Jumper`, `Jumps`, `Falls`: harm, legs and sound |
| `body/place.rs` | `Visitor::is_at`, `in_water`, `way_in_world`, `of_model` |
| `body/course.rs` | `advance`: one frame from steering to the way of the body. `Course`: how somebody moves, as others see it. `Place`: turn and go. `Influence`, and `Drive`: does the game or an animation move them |

**The order in which speeds change**, which matters as running is never slower than walking: limits of animations, drawn weapon (only running), scale, `SpeedMult`, legs, condition for turning. Then `Freedom::limit`.

## What others have to give

| What | For | Who |
|---|---|---|
| Limits of speeds and best speeds out of animations (`AnimationSpeedContour`) | The movement type before `Hindrances::change`, and `Urge::best` | `0x140daff70`, slice 16 |
| Answers of perks: entries 0x61 (weapon weight), 0x83 (run with too much), 0x60 (cost of a sprint), 0x3a (harm of a fall), 0x45 (spell of who begins to sneak) | `weapon_effect`, `runs_overloaded`, and a factor after `Sprinter::cost` and `Falls::harm` | Who calls it, with `f4_ai::perks` |
| Heights of poses | `PoseHeights` | Slice 16 |
| `Tilt`, `Support`, radius, height where a fall began, whether physics stops somebody | `Poise`, `Visitor`, `fall::distance`, `Influence` | Slice 18 of `2-map-havok`, after `2-walkers` |
| `course::Body`: steer, fit the speed to furniture, tell animations, influence | `advance` | `2-walker-parts` for steering |

**When to ask anew.** `Known` has to be set when `ActorValues` says `Consequence::Speeds`, when a sprint ends with `Breath::Out`, and when `by_graph` changes in `Drive::update`, before that call.

**A frame:** `Drive::update`, then `advance`. If it gives `Goes` or `Thrown`, `Place::turn`, then physics or `Place::go`, and `Feedback::next`. By default, feedback only comes from there if bodies are not solid (`bUseCharacterRB`).

## Proof (C1)

`crates/f4-oracle/tests/body_speeds/`, 28 tests, 6 s in debug. Profiles `exe` and `plugins`. The game's own functions run with a made-up actor, and ours get the same `World`.

| Test | Compared |
|---|---|
| `speeds::people_of_all_races_are_as_fast` | Every race of the owner's plugins and of a made-up one, 1,000 times with random values, legs, weapons, scale and perks, with its own movement types or one that an animation asks for, and with other settings: all 28 speeds before and after who is held, also while they are remembered; turning, walking, running, height of floating. |
| `speeds::speeds_change_by_the_same_factors` | 20,000 times the three changes of `Movement::MaxSpeeds` |
| `speeds::races_have_the_same_traits`, `paces::races_are_as_quick` | Every race |
| `paces::*` | 20,000 each: wanted speed, walk or run, sprints (cost, breath, pause, end), feedback over 2,000 ways of 50 frames |
| `heights::people_are_as_high` | 20,000 people: twelve questions about heights |
| `angles::*`, `eyes::*`, `going::*` | 20,000 each: angles and headings, eyes, and how bodies turn, go and take their models along |
| `falls::*` | 20,000 falls with all that follows, in order; jumps; who falls |
| `courses::*` | 20,000 frames: what was asked and done in which order, and how somebody moves after it; takeovers |

All is the same **bit for bit**, except where sines or angles of a direction come in: the original has other formulas there, and the tolerance with its reason stands in the test.

9 and 8 tests in `f4-ai` have numbers worked out by hand, and run in CI.

**77 planted errors**, one at a time, in all files. 75 were found at once. Two were missed, and are found since the tests were sharpened: how strongly somebody turns in the air, which nobody compared, and the speed of an animation, which only who steers them sees. An error in the order of the changes is found by the rounding of the speeds.

## Where the C++ misleads

- `uiLifeState` in `GetActorRotation`, `Actor_GetCurrentMovementType`, `ApplyMovementDelta` and others is whether somebody **flies**. `uiStage` in `SetHeading` is how much they live.
- The third argument of `GetMoveModeSpeed`'s pace (`bSneaking`) is whether they **block**, and bit 14 of an actor's flags is that they search in a fight.
- The fourth function of `IMovementMotionDrivenControl` is `GetMotionDriven`: true if the **game** moves somebody. So who is thrown keeps their heading until an animation moves them.
- `IsPointSubmergedMoreThan` and the like take the height of the whole body, which is that of its box: the heights of poses do not count.

## Decisions

- **What is asked elsewhere comes in as plain values**, as most functions ask five to ten others. Only a frame has a trait, as there the order counts.
- **`Nature` is read out of `RaceNumbers::flags` here**, as these have no names in `f4-forms`. Whoever gives them names there can take the places of the bits from it.
- **Fields have no functions**: 21 getters and setters of an actor are `Course`.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Somebody without a race who lies on the ground | Crashes | They cannot move | Nobody | None: the original cannot be asked |
| Found, not fixed: who is as fast as their remembered type says | A change that does not make the game forget it, such as another weapon weight by a perk, counts only later | The same | Hardly anybody | `people_of_all_races_are_as_fast` |
| Found, not fixed: `fJumpFallHeightMult` below 0 | The harm is not a number, and nobody is hurt | The same | Mods with such a setting | `falls_cost_the_same` |
| Found, not fixed: the harm of a fall into water | Counts the depth where somebody lands, in parts of their height | The same: a child is safe in less water than a giant | Who jumps into a pond | `falls_cost_the_same` |

## Not tested

- Anything in the running game, and how it looks.
- Speeds at which animations look best, in `Paces::animated`: only without the game. Nobody has such speeds yet.
- `SetRotation`, `UpdateActor3DPosition` and the end of a movement also turn the body in physics, sort the model into rooms and put the feet on the ground. Here are the angles, the model and the harm.
- Whether nothing but the player and whom they ride pays for sprinting was compared with a made-up mark for the mount.

## The ledger

188 rows: 106 `ported`, 75 `dropped`, 7 `generated`. 8 of the ported ones are those that `2-ai-levels` left to this slice. `0x141d99310` is of `bshavok`. **90 rows of the slice stay `todo`** (`0x140`...):

| Rows | What they wait for |
|---|---|
| `d71c30` `d73a00` `d73a20` `d73ab0` `d759b0` `d759f0` `d75da0` `d76000` `d76e30` `d77690` `d77810` `d78200` `d7d550` `d7d980` `d8cd80` `d94650` `d961b0` `d96270` `db9840` `dc31d0` `dc33d0` `dc38c0` `dc5780` `dc8410` `dc95b0` `dcaea0` `dcb0a0` `dcb110` `dcb190` `dcb200` `dcb530` `dcb760` `dcd370` `df36e0` `e72d50` `e72d70` `e8da20` `e9f440` | **The body in the world of physics**: making, moving and removing it. Slice 18 of `2-map-havok`, which no branch has yet |
| `d7c740` `d7c920` `dbd260` `ec0a90` `f05030` `f09430` `f0d000` `f1ac90` `dae940` `daea10` `dc3890` `d98de0` `db9930` | Who calls a frame for whom, and turning on request: `2-walker-parts` and `2-head-tracking` have their parts |
| `d71a60` `dc6a50` `dc3b10` `d72510` `d72540` `db84a0` | Animations: movement types and speeds of a graph, and actions |
| `da7720` `dca9d0` `dcac70` `db0240` `efc210` `ebe600` `ea3cd0` `ea3d10` | The cameras of V.A.T.S. and the player, and the model of the first person |
| `e9e910` `eb3240` `eb32c0` `ebb820` `d71940` `ec4d50` `ec5230` `ec5440` `ec5d30` | The player: recoil and help with aiming, who leads them, water, doors nearby |
| `d6e9a0` `d6ed80` `dba280` `d73d80` `d746c0` `d74cb0` `d96340` `db7d90` `e73400` `f06090` `f14d50` `f09e60` `f0f5b0` | Making and disabling actors, and people who follow the player through doors: not about movement by their own code |
| `dbd1f0` `dc3ef0` `deb7b0` | Of the list of 6,166 that the owner wants for plugins. `Hindrances::change` and `Urge::speed` do what the first two do |

The `mark` lines are at the end.

## Slices that should follow

1. **The body of an actor in physics** (38 rows above, 14 KB): `InitHavok`, `MoveHavok`, `Move`, `FillCharacterControllerCInfo`. It gives `Tilt`, `Support` and the height where a fall began.
2. **The frame of an actor**: joins `2-walker-parts`, `course::advance` and that body.
3. **Speeds of animations** (`AnimationSpeedContour`, `0x140daff70`): limits and best speeds.
4. **The model of the first person** (`PlayerCharacter::UpdateActor3DPosition`), with the camera.

## Marks

`M` is `f4_ai::movement::`, and `T` is `crates/f4-oracle/tests/body_speeds/`.

```text
ported	Mspeed::Hindrances::change Tspeeds.rs::people_of_all_races_are_as_fast	0x140dc3cd0 0x140db8000
ported	Mspeed::change_running Tspeeds.rs::speeds_change_by_the_same_factors	0x140dec130
ported	Mspeed::change_walking Tspeeds.rs::speeds_change_by_the_same_factors	0x140dec1b0
ported	Mspeed::change_turning Tspeeds.rs::speeds_change_by_the_same_factors	0x140dec080
ported	Mspeed::factor Tspeeds.rs::people_of_all_races_are_as_fast	0x140d7a5d0
ported	Mspeed::Runner::can_run Tspeeds.rs::people_of_all_races_are_as_fast	0x140d72380
ported	Mspeed::way Tspeeds.rs::people_of_all_races_are_as_fast	0x140db01c0
ported	Mspeed::movement_type Tspeeds.rs::people_of_all_races_are_as_fast	0x140db7eb0
ported	Mspeed::Known::set Tspeeds.rs::people_of_all_races_are_as_fast	0x140db7dd0 0x140e485a0
ported	Mspeed::Known::get Tspeeds.rs::people_of_all_races_are_as_fast	0x140e479e0 0x140e47980
ported	Mspeed::Known::float_height Tspeeds.rs::people_of_all_races_are_as_fast	0x140d86820
ported	Mspeed::Freedom::limit Tspeeds.rs::people_of_all_races_are_as_fast	0x140dc32c0
ported	Mspeed::Hold::freedom Tspeeds.rs::people_of_all_races_are_as_fast	0x140d89ba0 0x140d89c60
ported	Mspeed::Freedom::can_turn Tangles.rs::people_stand_in_the_same_way	0x140d89cd0
ported	Mspeed::SpeedSettings::turning Tspeeds.rs::people_of_all_races_are_as_fast	0x140d86fd0
ported	f4_navigation::walk::speed::running Tspeeds.rs::people_of_all_races_are_as_fast	0x140d97ad0
ported	f4_navigation::walk::speed::walking Tspeeds.rs::people_of_all_races_are_as_fast	0x140d97b30
ported	Mbody::Nature::from Tspeeds.rs::races_have_the_same_traits	0x140d71a00 0x140d71a20 0x140d71b30 0x140da75a0
ported	Mbody::Nature::crosses_water Tspeeds.rs::races_have_the_same_traits	0x140d71b00
ported	Mbody::Nature::is_avoided Tfalls.rs::people_fall_at_the_same_time	0x140db9270
ported	Mspeed::pace::Urge::speed Tpaces.rs::people_want_to_be_as_fast	0x140d87060
ported	Mspeed::pace::Paces::animated Tpaces.rs::people_want_to_be_as_fast	0x140d872f0
ported	Mspeed::pace::Quickness::of Tpaces.rs::races_are_as_quick	0x140d87570 0x140d875a0 0x140d875d0 0x140daf470 0x140daf5f0 0x140dc3590
ported	Mspeed::pace::Paces::is_running Tcourses.rs::people_run_from_the_same_speed_on	0x140d72290
ported	Mspeed::pace::Trip::movement Tpaces.rs::somebody_goes_on_in_the_same_way	0x140e3bae0
ported	Mspeed::pace::is_turning Tpaces.rs::turning_begins_at_the_same_speed	0x140db8730
ported	Mspeed::sprint::Sprinter::cost Tsprints.rs::sprints_take_the_same	0x140dc2c40
ported	Mspeed::feedback::Feedback::next Tpaces.rs::animations_hear_the_same	0x140e47570
ported	Mbody::height::KnownHeight::get Theights.rs::people_are_as_high	0x140d866a0
ported	Mbody::height::Heights::eyes_in_pose Theights.rs::people_are_as_high	0x140d86930 0x140d86b20 0x140d86da0
ported	Mbody::height::Heights::in_pose Theights.rs::people_are_as_high	0x140d86c30 0x140e72980
ported	Mbody::height::Heights::now Theights.rs::people_are_as_high	0x140d86a10
ported	Mbody::height::Heights::in_all_stances Theights.rs::people_are_as_high	0x140d86c70
ported	Mbody::height::Heights::looked_at Theights.rs::people_are_as_high	0x140d86e40 0x140dc3450
ported	Mbody::height::Heights::can_sneak Theights.rs::people_are_as_high	0x140d86eb0
ported	Mbody::height::eye_level Theights.rs::people_are_as_high	0x140db0da0 0x140d896e0
ported	Mbody::height::Pose::of Theights.rs::people_are_as_high	0x140db8e40
ported	Mbody::angles::LookLimits::limit Tangles.rs::people_look_and_lean_as_far	0x140d982c0 0x140d984a0
ported	Mbody::angles::limit_roll Tangles.rs::people_look_and_lean_as_far	0x140d98520
ported	Mbody::angles::Steering::can_face Tangles.rs::people_turn_to_the_same_headings	0x140d720c0 0x140d72190 0x140d72200
ported	Mbody::angles::Steering::is_fixed Tangles.rs::people_stand_in_the_same_way	0x140d72050 0x140dc3910
ported	Mbody::angles::Poise::pitch Tangles.rs::people_stand_in_the_same_way	0x140d98240
ported	Mbody::angles::Poise::of_model Tangles.rs::people_stand_in_the_same_way	0x140d70650
ported	Mbody::angles::Poise::is_on_ceiling Tangles.rs::people_stand_in_the_same_way	0x140da75d0
ported	Mbody::angles::Poise::allowed Tangles.rs::people_look_and_lean_as_far	0x140da8ba0
ported	Mbody::angles::quarter Tangles.rs::directions_are_in_the_same_quarter	0x140dccf70
ported	Mbody::angles::full_turn Teyes.rs::eyes_point_in_the_same_direction	0x140ea6af0
ported	Mbody::place::orientation Tgoing.rs::bodies_get_to_the_same_places	0x140d707c0 0x140d70800
ported	Mbody::place::of_model Tgoing.rs::bodies_get_to_the_same_places	0x140d705e0 0x140dbd2f0
ported	Mbody::place::in_water Tplaces.rs::people_are_at_the_same_places	0x140d704e0 0x140d70540 0x140e3c500
ported	Mbody::place::Visitor::is_at Tplaces.rs::people_are_at_the_same_places	0x140da2650
ported	Mbody::place::way_in_world Tplaces.rs::ways_lead_in_the_same_direction	0x140dc82d0
ported	Mbody::course::advance Tcourses.rs::frames_pass_in_the_same_way	0x140d7ceb0
ported	Mbody::course::Course::follow_way Tcourses.rs::courses_follow_from_the_same_ways	0x140dc6c20
ported	Mbody::course::Course::own_speed Tcourses.rs::courses_follow_from_the_same_ways	0x140db8820 0x140dc3160
ported	Mbody::course::Place::go Tgoing.rs::bodies_get_to_the_same_places	0x140dbcb30
ported	Mbody::course::Influence::apply Tcourses.rs::ways_are_changed_the_same	0x140dbcfc0
ported	Mbody::course::Drive::update Tcourses.rs::animations_take_over_at_the_same_time	0x140d7cc70
ported	Mbody::fall::Falls::harm Tfalls.rs::falls_cost_the_same	0x140dccfe0 0x140d7a080
ported	Mbody::fall::Falls::landing Tfalls.rs::falls_cost_the_same	0x140dbe170
ported	Mbody::fall::distance Tfalls.rs::falls_cost_the_same	0x141d99310
ported	Mbody::fall::Support::is_falling Tfalls.rs::people_fall_at_the_same_time	0x140d729f0
ported	Mbody::fall::Support::is_jumping Tfalls.rs::people_fall_at_the_same_time	0x140d72930
ported	Mbody::fall::Support::wanted Tfalls.rs::people_fall_at_the_same_time	0x140dc5e80
ported	Mbody::fall::Jumps::height Tfalls.rs::jumps_are_as_high	0x140d73770
ported	Mbody::is_sneaking Tfalls.rs::people_fall_at_the_same_time	0x1400243e0
ported	Mbody::set_sneaking Teyes.rs::people_begin_to_sneak_in_the_same_way	0x140db85b0
ported	Mbody::eyes::head_heading Teyes.rs::eyes_point_in_the_same_direction	0x140d89730
ported	Mbody::eyes::head_direction Teyes.rs::eyes_point_in_the_same_direction	0x140d898a0
ported	Mbody::eyes::Look::of_person Teyes.rs::eyes_point_in_the_same_direction	0x140d89a70
ported	Mbody::eyes::Look::of_player Teyes.rs::eyes_point_in_the_same_direction	0x140ea3d90
dropped	f4_ai::movement::body::course::Course has it as a field	0x140db8860 0x140db8880 0x140db88a0 0x140db88c0 0x140dc2bc0 0x140dc3110 0x140e73970 0x140e73990 0x140e739f0 0x140e73a10 0x140e73a30 0x140e73a50 0x140e73a70 0x140e73a90 0x140e73ab0 0x140e73ad0 0x140e73af0 0x140e73b10 0x140e73b30 0x140e73b50 0x140e73b70
dropped	f4_ai::values::Sizes has it as a field, and f4_ai::values::Body works it out	0x140d864d0 0x140d86590 0x140d865d0 0x140d86620 0x140d86660 0x140dc36b0 0x140dc36f0 0x140dc3730
dropped	only passes the call on	0x140d86610 0x140dc33b0 0x140d98230 0x140ea2320 0x140ea2340 0x140f1aed0
dropped	f4_ai::movement::body::height::KnownHeight keeps it	0x140e48350 0x140e48380
dropped	gives or sets a field	0x140d702a0 0x140d71530 0x140dc3060 0x140dc30c0 0x140dc30e0 0x140dc36a0 0x140ebc6a0 0x140db8e20 0x140e3a470 0x140e3a490 0x140e3cc50 0x140e3cc70 0x140e45ec0 0x140e47550 0x140e47960 0x140e729b0 0x140e73b90 0x140e73bb0 0x140e73bf0 0x140f07110 0x140eb3220 0x140eb32b0
dropped	reads or sets one variable of the animations	0x140db8440 0x140db8460 0x140db86a0
dropped	does nothing, or always says no	0x140db02a0 0x140e9c0b0 0x140ef9f00
dropped	compares f4_ai::life::Depths::depth with a number	0x140d86f00
dropped	adds f4_ai::movement::body::height::Heights::looked_at to the place of the feet	0x140dc3410
dropped	asks for what f4_ai::movement::body::fall::Support has as a value	0x140da8ad0 0x140dc3850
dropped	what was steered is given to animations by f4_ai::movement::body::course::Passed	0x140e49310 0x140e49390
dropped	calls a function for each animation graph, which is a loop here	0x140dd4b90 0x140dd4c70 0x140dd4d70
dropped	goes through what somebody uses and does nothing with it	0x140dd8fb0
generated		0x140de1b00 0x140de4df0 0x140de4e40 0x140e6a160 0x140e6a930 0x140f199f0 0x140f19b30
ported	f4_ai::levels::change::Levels::raise crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9a170
ported	f4_ai::levels::change::Levels::move_to_middle_high crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9b9b0
ported	f4_ai::levels::change::Levels::lower_to_middle_low crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9b2c0
ported	f4_ai::levels::change::Levels::lower_to_low crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140d9a9f0
ported	f4_ai::levels::change::Levels::keep_parts crates/f4-oracle/tests/levels/crowd.rs::the_same_crowd_walks_through_cells	0x140e34d00 0x140e34e60 0x140e34fd0 0x140e35130
```
