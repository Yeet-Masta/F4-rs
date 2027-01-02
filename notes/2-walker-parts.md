# 2-walker-parts: the parts of somebody who walks (N4, slice 22 of 2-map-rest, slice 9 of 2-ai-map)

No new dependency, and no shared type is changed. **The branch contains `claude/2-train14`**, which was not in `main` when this began: it has the parts that are put together here.

## What is there

`f4-navigation` has what needs no game above it, and `f4-ai` the whole of somebody.

| File | What |
|---|---|
| `f4-navigation/src/controller/trip.rs` | `Trip`: the path that somebody is on, from asking for it until they arrive. `Party` is who searches, follows, looks after it and wants to know |
| `…/planning.rs` | `Planner`: one plan out of what several parts want (`Proposal`), and then around others |
| `…/gaze.rs` | `Gaze`: what somebody is told to look at |
| `…/drift.rs` | `Drift`: adds up what moves somebody beside their own steps |
| `…/last.rs` | `LastStep`: the next step goes on from the last one |
| `f4-ai/src/movement/controller.rs` | `Controller`, and `Parts` with a field for each part |
| `…/parts.rs` | The 5 stages of a frame and the 30 parts, with their names and numbers in saves, and 5 that only old saves have |
| `…/sets.rs` | `Set`: the 17 sets of parts that run together, in which order, and how each part sees somebody |
| `…/modes.rs` | `Modes`: who or what moves somebody, and so which set runs |
| `…/change.rs` | What begins and ends when another set runs |
| `…/frame.rs`, `company.rs`, `path.rs` | A frame: near (`next`) and far away (`travel`) |
| `…/messages.rs` | `Message`: one enum for the 15 messages. `Mailbox` keeps them until the frame is over |
| `…/errand.rs` | `Errand`: what somebody asks for. `Keeper`: a part with the path that it was told of |
| `…/scene.rs` | `Person` and `Scene`: who is moved and what surrounds them. `Outcome` and `Deed`: what comes out |
| `…/saved.rs` | `Controller::save` and `load` |

**A frame**, for who is near:

1. *Paths.* Each part that looks after the path gives a verdict, and the gravest counts: go on, stop, wait, search again, give up.
2. *Plans.* Each part that plans makes a proposal. Ways are added up. Of where to look and how quickly to change, what weighs most counts, and the first of those that weigh the same. Then `Evasion` gets them around others.
3. *Steps.* The parts that steer make a step out of it, each from what the one before made.
4. *Nudges.* Corrections are added up.
5. *Last.* The step is kept.

**Who has what.** Near: 29 parts, or 26 for who cannot fly. Far: the path that nobody sees, and for who can fly the flight. Who decides is asked in this order: flies, played by hand, a script step by step, a script by direction, a fixed path, they themselves. An animation goes before all of them. A change in the middle of a frame waits for its end.

**What others have to give:**

| Trait or value | Asks | Who can answer |
|---|---|---|
| `Person` | The body, size, legs, wings, animation and seconds of this frame | The actor |
| `Guides` | To search for a path, to bring a request up to date, and to hear first of a new path | `2-way-manager`, and "Go there" for what the request says |
| `Lifts` | To go on with a `Warp` | The meshes and the camera |
| `Crowd`, `Doors`, `Places`, `Surroundings`, `Around`, `PathAnimations`, `Player` | As their own notes say | The world, the physics, the animations, the keys |
| `Papers` | How requests, paths and animations are written in saves | "Requests and paths in saves" |
| `Deed` | Edges, a cube, a door, sprinting, and places that others are to avoid | `Bounds::answer`, `Clearance::answer` and the world |

**Changes in files that are not mine**, each as small as it could be:

- `f4-navigation/src/avoid/others.rs`: `Others::set_hazards_only`, as the same part changes between both. `Going::is_searching` is `is_on_way` now: the game asks there whether the stage is 2, which is "on the path" and not "searching". The comment of `current_speed` was wrong too: it is the speed that somebody was *to* have in the last frame. Both tests in `tests/avoid/` use the new name.
- `f4-navigation/src/avoid/progress.rs`: who has not gone anywhere yet remembers 2 seconds and has unknown sums, as saves show.
- `f4-navigation/src/follow/walker.rs`: who has no path yet is nowhere (the largest number), and not at 0.
- `f4-navigation/src/follow/saved.rs`: the same for nothing to look at. Real saves show that. The test `path_follow/saves.rs` had put 0 there itself.
- `f4-navigation/src/follow/traveler.rs`: `stops_around`, for `ahead::look`, as the note of `2-avoid` asks.
- `f4-navigation/src/walk/speed.rs`: `can_go_back` and `walking_and_running`, the last two questions about speeds.
- `f4-ai/src/movement/agents/saved.rs`: `Input::is_good` and `Input::refuse`, and explicit lifetimes in `Shared::read_number`.
- `f4-oracle/tests/movement_agents/saves.rs`: two things are public, for the tests here.
- `mod controller` in `f4-navigation/src/lib.rs` and `f4-ai/src/movement.rs`.

## Proof (C1)

`crates/f4-oracle/tests/walker_parts.rs` with the folder beside it, run as `--test walker_parts`: 18 tests, 15 s in debug. Profiles `exe`, `plugins` and `saves`. The game's own controller runs, with all of its parts and sets, made by its own functions. Stand-ins are the questions about the actor and the world.

| Test | Compared |
|---|---|
| `parts_have_the_same_names_and_numbers`, `the_same_parts_run` | All parts and stages; which parts run in which order for each set, and as whom each of them sees somebody, after any changes of who moves them |
| `trips_are_the_same` | Trips of a made-up party: what is asked and told, in its order |
| `plans_are_made_in_the_same_way` | Plans out of up to several proposals, with others in the way |
| `people_look_at_their_targets_in_the_same_way`, `nudges_add_up_…`, `the_last_step_is_remembered_…`, `bodies_have_the_same_angles_and_speeds` | The parts by themselves; 20,000 bodies |
| `people_walk_in_the_same_way` | 150 walks of 400 frames along made-up paths with curves, among others, with something to look at. In each frame the step, the push, the stage and all messages |
| `others_move_people_in_the_same_way` | 200 times 300 frames in which animations, scripts and paths move somebody among others by turns: 9 sets |
| `people_fly_and_travel_in_the_same_way` | 300 times 200 frames in which somebody flies, goes away and comes back |
| `controllers_are_saved_in_the_same_way` | 300 times after up to 150 such frames: the game's save and ours, all bytes, with a tolerance only where a number has a fraction. Then both read the same save, write the same bytes, and go on for 60 frames |
| `messages_are_saved_in_the_same_way` | Each kind of message |
| `controllers_of_real_saves_stay_the_same` | All 5,039 controllers in the real saves are read and written: the same bytes |

**Full run** with `F4_ALL_WALKS=1`: 5,000 walks of each kind, about 5 million frames, and 5,000 saves. All the same.

**Not bit for bit.** The original has sines of its own, so walks are compared with a tolerance of 0.001, and 0.002 for speeds. Who stands at a limit, such as the slowest speed, can then go one way in the game and another one here. Such a walk ends there and is counted, if the same as in the game happens here with a body that is a last bit different. That may be 5 of 100 walks at most; it was 92, 13 and 4 of 5,000. In one set (`AnimatedTurning`) corrections may differ by 20 units per second, see the rows for CHANGES.md, and saves are compared only after both have read one.

30 tests in both crates need no game.

**120 planted errors.** Of the first 101, 66 were found at once and 35 were not. Three of these only took too long, as the program was still being built. The tests are sharper since:

- The save test compared only the length of the two saves before one of them was read. It compares all bytes now.
- Nobody else was around while animations and scripts moved somebody, nor in the save test.
- Nothing compared as whom a part sees somebody. Now each part of the game is asked for whom it looks at.
- 17 tests without the game are new: stairs, sprinting, hands, old versions of saves, and who does not get through.

That found six mistakes of mine, which are repaired:

- An animation that begins to move somebody is corrected at once. Only a second one right after it has to be told.
- All parts share one errand. Ours had copies, which did not know of what had changed for the next search, and saves then had two.
- The hands of the player had 0 as the factor for getting faster, and not 1.
- Who already is on their way does not look around again for a new path. It was the other way round.
- Who creeps (up to 5 units per second) is not expected anywhere else in the next frame.
- What somebody looks at only counts for a correction that runs.

With these and 19 more errors, all are found but one: that the follower looks its animation up again after loading. `path_follow` tests what that does, and nobody has such an animation here.

## Decisions

- **Sets are constants, and not lists that grow.** The original builds 20 descriptions at the start and finds parts by name. Three pairs differ only in whether an animation graph drives the actor, and have the same parts, so 17 are left.
- **The order of the parts that look after a path and that plan is fixed here.** In the original it depends on which sets somebody had before. Nothing that comes out depends on it: the test compares the sets there, and the order where it matters.
- **A message is a value.** Who gets it matches the enum. In the original, listeners sign up by number.
- **A part without a state has no field**, but it has its place in `Part` and in saves.
- **Who wins** is a number beside each wish (`Weighted`), as in the original. Only three weights exist: 1, 0.5 for where a path looks, and 0.1 for a target that does not fit.
- `Steering` has a place among the nudges, but never moves anybody. `PlayerActions` has a place among the steps, and belongs to who reads the keys.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Who follows a path while an animation moves them | Searches for the closest place of the path each time a part asks, a little further each time | Searches once in a frame | Nobody: up to 20 units per second in a correction | `others_move_people_in_the_same_way` |
| To look ahead without going anywhere | Angles without an end | Looks where the body looks | Nobody | None with the game |
| Somebody who only ever followed a fixed path is saved, loaded and saved again | Crashes, as a list is missing | Goes on | Who has such a save | None with the game, as it crashes |
| "Close to a door" waits in a save | Cannot be read again | Is read | Nobody: it lasts for a part of a frame | `messages_are_saved_in_the_same_way` leaves it out |

Found and kept:

- A cancelled path tells that it has failed, with the name of that message.
- Who turns by themselves while an animation moves them does not do so any more once the hands of the player, or the AI, take over.
- While a script steps, an animation that lets somebody turn has no mode of its own. The last one stays.
- A script that moved somebody does not go on after loading.
- Who turns where they stand for about 2 seconds can give up their path only because of rounding.
- "Ran into somebody" and "jump" have the length of their name as their number, 29 and 19, where the others have a checksum. Saves have that.
- Who wants to hear when an animation is over is forgotten if the message waits in a save.

## Not tested

- Anything in the running game, and how it looks.
- Whole walks beside the game with the hands of the player, with somebody who is carried along, over stairs, with a sprint, and with an animation that still does something by itself. Each of these parts has its own test against the game in `movement_agents` and `walk_speeds`, the sets are compared, and tests without the game cover hands, stairs and sprints.
- Doors and the physics in whole walks: nothing is in the way there. `avoid` has that.
- `OldPart` beside the game: read in the C++, and tested by hand. No save at hand has one.
- Whether a door that somebody uses seldom counts as locked, in saves: always written as such. The original gets it from the request.
- The place of `Clearance` of somebody who is not in a loaded cell keeps its position only.

## Slices that should follow

1. **Requests and paths in saves** (`MovementParametersFixed`, 9 rows, and the paths): implements `Papers`. The test has one that is made up, and one that skips over real ones.
2. **Go there** (slice 12 of `2-ai-map`): makes an `Errand` and implements `Guides::renew`.
3. **An actor and their graph** (slice 16): `Person::animation`, `plays_idle`, and what becomes of `Message::Play` and `Legs`.
4. `controller/company.rs` has `AmongOthers` for what walkers ask about others. Once the world answers `Around`, that question can go from the trait.

## Ledger

Of both slices: 254 ported (8 of them say `untested:` with the reason), 244 dropped, 85 generated, 42 `std`. These stay `todo`, as they belong to the slices above:

- `ActorMover` where it builds requests: to go to, follow, stop, turn and look at something, and how far it is. Slice 12.
- `ActorMediator`, what `NPC` does with an idle animation that moves them, and how long a correction still takes. Slice 16.
- `MovementParametersFixed`. Requests in saves.
- `PlayerControls` is slice 55 of the map.

The marks, where `c::` is `f4_ai::movement::controller::`, `n::` is `f4_navigation::controller::`, `a::` is `f4_navigation::avoid::`, `w::` is `f4_navigation::walk::` and `T/` is `crates/f4-oracle/tests/`:

```text
ported	w::angles::direction_from_body T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cb200 0x1424cb2c0 0x1424cb530
ported	f4_core::maths::rotation::from_angles T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cb5b0 0x1424cb650
dropped	puts a rotation and a position into one; who asks has both in `Body`	0x1424cb5f0 0x1424cb6d0
ported	w::speed::walking T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cb710
ported	w::speed::running T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cb760
ported	w::speed::walking_and_running T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cb880
ported	w::speed::can_strafe T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cba60
ported	w::speed::SLOWEST T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbac0
ported	w::speed::can_go_back T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbb00
dropped	compares a number of the state; `Medium` is an enum with these as names	0x1424cbb70 0x1424cbb90
ported	w::speed::pace T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbbc0
ported	w::Body::at_pace T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbc30
ported	w::speed::acceleration T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbd50
ported	w::speed::part_of_fastest_turn T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbdc0
ported	w::speed::turn_acceleration T/walker_parts/bodies.rs::bodies_have_the_same_angles_and_speeds	0x1424cbe40
dropped	somebody who stands nowhere and has no speed; a walker always has a body here	0x1424cbec0 0x1424cbed0 0x1424cbee0 0x1424cbf10 0x1424cbf40 0x1424cbf50 0x1424cbf60 0x1424cbf70 0x1424cbfa0 0x1424cbfb0 0x1424cbfc0 0x1424cbfd0 0x1424cbfe0 0x1424cbff0 0x1424cc000 0x1424cc010 0x1424cc020 0x1424cc030 0x1424cc040 0x1424cc0e0 0x1424cc0f0 0x1424cc100 0x1424cc110 0x1424cc120 0x1424cc130 0x1424cc140 0x1424cc150 0x1424cc160 0x1424cc170 0x1424cc180 0x1424cc190 0x1424cc1a0
dropped	passes the question on to the walker; how a part sees somebody is a `Body` of its own here, made by `company::Company::seen_by`	0x1424cc1b0 0x1424cc1e0 0x1424cc210 0x1424cc240 0x1424cc270 0x1424cc2a0 0x1424cc2d0 0x1424cc300 0x1424cc330 0x1424cc360 0x1424cc390 0x1424cc3c0 0x1424cc3f0 0x1424cc420 0x1424cc450 0x1424cc4b0 0x1424cc4e0 0x1424cc510 0x1424cc540 0x1424cc580 0x1424cc5b0 0x1424cc5f0 0x1424cc620 0x1424cc650 0x1424cc680
generated		0x1424e6cc0 0x1424e7950 0x142502680 0x142b3ab10 0x14253a2b0 0x14256a2e0 0x1424ec480 0x1424ec510 0x1424f0b20 0x1424f0cc0 0x1424f1d00 0x1424f2bd0 0x1424e7d30 0x1424e7da0 0x1424e8480 0x1424e93a0 0x1424e9450 0x142b39620 0x142518550 0x1425187d0 0x142534c70 0x142534da0 0x1425354c0 0x142535560 0x1425355e0 0x142b3c400 0x1424f5f30 0x1424f63f0 0x142b3a010 0x142536860 0x142b3c550 0x142538a20 0x142538a50 0x142b3c790 0x142554100 0x1425541c0 0x1425542a0 0x1425542f0 0x1425543d0 0x142554420 0x142554500 0x142554550 0x142554fa0 0x142b3faf0 0x142b3fb40 0x142b3fb90 0x142537e30 0x142537e80 0x1425383a0 0x142b3c6b0 0x142538520 0x142b3c700 0x142535720 0x142535780 0x142535cb0 0x142b3c4b0 0x142b3c500 0x1424fee40 0x1424fef00 0x1424ff000 0x142501090 0x142501860 0x142502320 0x142b3a8f0 0x14253afe0 0x14253b060 0x14253ccd0 0x14253ed80 0x142b3cc10 0x142539210 0x1425392a0 0x142539d90 0x142b3c960 0x1424f6470 0x1424f6580 0x1424f7330 0x1424f7da0 0x142b3a100 0x140f27500 0x140f27610 0x140f2ce80 0x140f2d3c0 0x140f2f870 0x140f2f950
dropped	does nothing in the original	0x1424e6d20 0x1424e6d30 0x1424e6d40 0x1424e6d50 0x1424e6d60 0x1424e6d70 0x1424e6d80 0x1424e6d90 0x1424e6da0 0x1424e6db0 0x142502b60 0x14253a310 0x14253a320 0x14253a330 0x14253a340 0x14253a350 0x14253a360 0x14253a370 0x14253a380 0x14253a390 0x14253a3a0 0x14253a3b0 0x14253a3c0 0x1424ec590 0x1424ee970 0x1424ee980 0x1424ef150 0x1424e82e0 0x1424e82f0 0x1424e9a00 0x142519340 0x1424fee20 0x1424fee30 0x142501060 0x142501070 0x142501080 0x1424f68c0
dropped	signs the kind of a part up with its number in saves; the numbers are a table here	0x1424e6dc0 0x14253a3d0
ported	c::parts::Part::from_number T/walker_parts/modes.rs::parts_have_the_same_names_and_numbers	0x1424e6e30 0x14253a440
crate	std	0x1424e7080 0x1424e7440 0x1424e76c0 0x1424e77a0 0x1424e7a50 0x1424e7b10 0x1424e7c70 0x14253a950 0x14253ab80 0x14253ad20 0x14253af40 0x1424ef7e0 0x1424f2170 0x1424f2190 0x1424f2d10 0x1424f2f50 0x1424f3200 0x1424f2cb0 0x14256b840 0x14256baa0 0x1424e95b0 0x1424e98b0 0x142536530 0x142536620 0x1425366f0 0x14253dc10 0x14253eaa0 0x14253eb10 0x14253eb50 0x14253eb90 0x14253ec00 0x14253ec40 0x140f2be90 0x140f2bf40 0x140f2ebd0 0x140f2ec60 0x140f301e0 0x140f302d0 0x140f303c0 0x140f30510 0x140f37570 0x140f37840
ported	n::gaze::Gaze::enter T/walker_parts/gazes.rs::people_look_at_their_targets_in_the_same_way	0x142502540 0x1425027f0 0x142502820
dropped	a part gets what it needs as arguments; there is no list in which parts are found by name	0x142502750 0x1425027a0 0x1424ec860 0x1424ec8d0 0x1424ec990 0x1424eca50 0x1424e7f10 0x1424e7f20 0x1424ff2a0 0x1424ff2f0 0x14253b350 0x14253b380 0x142539490 0x1425394e0 0x1424f6770 0x1424f67c0 0x140f2c570
dropped	only names the kind of a part, a stage or a message; the kinds are enums here	0x142502880 0x1425028e0 0x142502940 0x1425306c0 0x1425306d0 0x1425306e0 0x1425306f0 0x142530750 0x1425307b0 0x142530810 0x142530820 0x142530830 0x1424e7e20 0x1424e7e30 0x1424e7e90 0x1424e7ef0 0x1424e8500 0x1424e8520 0x1424e8540 0x1424feec0 0x1424feee0 0x1424ff180 0x1424ff190 0x1424ff1f0 0x1424ff250 0x14253b150 0x14253b160 0x14253b1c0 0x14253b220 0x14253cd50 0x14253cd70 0x142539350 0x1425393b0 0x142539410 0x142539470 0x1424f6680 0x1424f6690 0x1424f66f0 0x1424f6750 0x1424f73b0 0x1424f73d0 0x1409c38c0 0x1409c38d0 0x1409c38e0 0x1409c3940 0x1409c39a0 0x1409c39b0
ported	n::gaze::Gaze::next T/walker_parts/gazes.rs::people_look_at_their_targets_in_the_same_way	0x142502960 0x142502fa0
ported	n::gaze::Gaze::look_at T/walker_parts/gazes.rs::people_look_at_their_targets_in_the_same_way	0x142502b70 0x142502b90
dropped	gives back what somebody looks at, a field of `Gaze` here	0x142502c60
ported	n::gaze::Gaze::can_be_ignored T/walker_parts/gazes.rs::people_look_at_their_targets_in_the_same_way	0x142502ca0
ported	n::gaze::Gaze::visit T/walker_parts/gazes.rs::people_look_at_their_targets_in_the_same_way	0x142502e00 0x142502e90
dropped	signs up parts of early versions; they are `OldPart` here	0x14252f780 0x1409c2e90
ported	c::saved::Ledger::old_part untested: read in the C++; no save of this game has such a part any more	0x142530840 0x142530850 0x142530870 0x1409c39c0 0x1409c39d0
ported	n::planning::joined T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14256a320
ported	n::planning::weightiest T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14256a5c0 0x142519110 0x142519130 0x142519260
dropped	gives back the body; who asks has it	0x1424ec560
ported	c::frame::Controller::next T/walker_parts/walks.rs::people_walk_in_the_same_way	0x1424ec5a0
ported	c::frame::Controller::travel T/walker_parts/walks.rs::people_fly_and_travel_in_the_same_way	0x1424ec720 0x14253b3e0
ported	c::sets::Detail::parts T/walker_parts/modes.rs::the_same_parts_run	0x1424ecb00
ported	c::change::Controller::enter T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x1424ed550 0x1424ef290 0x1424f0290 0x1424f1860 0x1424f29d0
dropped	finds a part by its name; each is a field here	0x1424ee570 0x1424ee660 0x1424ef1a0 0x1424ef220
dropped	ends all parts; they end with their controller here	0x1424ee750
dropped	finds out which parts are new and which end; `Set::has` says that here	0x1424ee990
ported	a::progress::History::new T/avoid/progress.rs::people_give_up_in_the_same_way	0x14256a6c0 0x14256a760
ported	a::progress::History::add T/avoid/progress.rs::people_give_up_in_the_same_way	0x14256a860 0x14256acb0
ported	a::progress::History::goes_nowhere T/avoid/progress.rs::people_give_up_in_the_same_way	0x14256aa60
ported	a::progress::History::visit T/avoid/progress.rs::people_give_up_in_the_same_way	0x14256ab30 0x14256abb0 0x14256ae50 0x14256af60 0x14256b040
ported	c::frame::Controller::step T/walker_parts/walks.rs::people_walk_in_the_same_way	0x1424e7f40 0x1424e7f70 0x1424e80e0 0x1424e8320 0x1424e8400
dropped	nobody who is far away has this stage	0x1424e8100
ported	c::sets::Set::parts T/walker_parts/modes.rs::the_same_parts_run	0x1424e8120 0x1424e81e0 0x1424e82c0 0x1424ff380 0x1424ff490 0x1424ff580 0x14253b450 0x14253b510 0x14253b5e0 0x1424f6b30 0x1424f6bf0 0x1424f6cd0 0x140f30bb0 0x140f30e30 0x140f310e0 0x140f31180 0x140f31230 0x140f31840 0x140f31c30 0x140f32110 0x140f325f0 0x140f32aa0 0x140f32e70 0x140f33090 0x140f33300 0x140f33750 0x140f33a60 0x140f33d90 0x140f343c0 0x140f349f0 0x140f34da0 0x140f35150 0x140f35460 0x140f35770 0x140f35830 0x140f358f0
dropped	the average of several numbers; nothing that somebody wants is joined in this way	0x142519010
ported	c::saved::Ledger::message T/walker_parts/saves.rs::messages_are_saved_in_the_same_way	0x142534b00 0x142534b90 0x1424f6000 0x1424f6040 0x142536920 0x142536930 0x142538b60 0x142538ba0 0x142554150 0x142554170 0x1425541f0 0x142554230 0x142537ff0 0x142538050 0x1425385e0 0x142538600 0x142535880 0x1425358e0 0x142535e70 0x142535ee0 0x142536660 0x140f2fae0
dropped	changes the numbers of forms in a save that is still read; `Input::form` gives the right ones at once	0x142534be0 0x142536940 0x1425540e0 0x142554190 0x142535940 0x142535f00
ported	c::messages::MessageKind::number T/walker_parts/saves.rs::messages_are_saved_in_the_same_way	0x142534cf0 0x142534d30 0x142534e50 0x142534e90 0x1424f5f80 0x1424f5fc0 0x1425368a0 0x1425368e0 0x142538ac0 0x142538b10 0x142555230 0x142555270 0x1425552b0 0x142537f70 0x142537fb0 0x142538560 0x1425385a0 0x142535800 0x142535840 0x142535de0 0x142535e20 0x142502160 0x1425021a0
dropped	says whether a message is also an action on a path; that is `f4_navigation::Action` here	0x142534ed0 0x142538bf0 0x1425540f0
ported	f4_navigation::follow::walker::Follower::act T/path_follow/walker.rs::walks_along_paths_are_the_same	0x142534ef0 0x142534fd0 0x142535140 0x142538c10 0x142538c60
ported	n::trip::Trip T/walker_parts/trips.rs::trips_are_the_same	0x1424ff270
ported	n::trip::Trip::heed T/walker_parts/trips.rs::trips_are_the_same	0x1424ff360 0x1424ff370 0x142500330 0x1425004f0 0x142500bb0
ported	n::trip::Trip::ask T/walker_parts/trips.rs::trips_are_the_same	0x1424ff5d0
ported	n::trip::Trip::request T/walker_parts/trips.rs::trips_are_the_same	0x1424ff7d0 0x1424ffcc0
ported	n::trip::Trip::cancel T/walker_parts/trips.rs::trips_are_the_same	0x1424ff830
ported	n::trip::Trip::ask_again T/walker_parts/trips.rs::trips_are_the_same	0x1424ff960
ported	n::trip::Trip::fail T/walker_parts/trips.rs::trips_are_the_same	0x1424ffb30 0x142500ce0
ported	n::trip::Trip::take T/walker_parts/trips.rs::trips_are_the_same	0x1424ffb50
ported	n::trip::Trip::path T/walker_parts/trips.rs::trips_are_the_same	0x1424ffd50
dropped	compares the stage of a trip; who asks has `Trip::stage` or `Trip::stage_of`	0x1424ffdb0 0x1424ffe30 0x1424ffeb0 0x1424fff30 0x1424fffa0 0x1424fffb0 0x142500190 0x1425001e0 0x142500230 0x142500290 0x1425002e0
ported	n::trip::Trip::visit T/walker_parts/saves.rs::controllers_are_saved_in_the_same_way	0x1424fffd0 0x142500020
ported	n::trip::Trip::answer T/walker_parts/trips.rs::trips_are_the_same	0x142500400
ported	n::trip::Trip::begin T/walker_parts/trips.rs::trips_are_the_same	0x142500700 0x142500ac0
ported	n::trip::Trip::judge T/walker_parts/trips.rs::trips_are_the_same	0x1425008f0
ported	n::planning::Planner T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14253b240 0x14253b340
ported	n::planning::Planner::next T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14253b3c0 0x14253b9f0
dropped	exchanges how wishes are joined; nobody ever does, and `planning` has the usual way	0x14253b600 0x14253b640 0x14253b680
ported	n::planning::Planner::pauses T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14253b6c0 0x14253b6d0
ported	a::choice::Evasion::blocked T/avoid/choice.rs::people_choose_the_same_speed	0x14253b6e0
ported	n::planning::Planner::visit T/walker_parts/saves.rs::controllers_are_saved_in_the_same_way	0x14253b6f0 0x14253b730
ported	a::choice::Evasion::next T/avoid/choice.rs::people_choose_the_same_speed	0x14253b780 0x14253c3a0 0x14253d020
ported	n::planning::Vigor::limits T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14253ce20 0x14253cf60
ported	n::last::LastStep T/walker_parts/walks.rs::people_fly_and_travel_in_the_same_way	0x142539530 0x1425395f0
ported	n::last::LastStep::new T/walker_parts/ends.rs::the_last_step_is_remembered_in_the_same_way	0x142539570 0x142539c30
ported	n::last::LastStep::visit T/walker_parts/saves.rs::controllers_are_saved_in_the_same_way	0x1425396a0 0x1425397e0
dropped	gives one field of `LastStep`	0x142539950 0x142539960 0x142539970
ported	n::last::LastStep::destination T/walker_parts/ends.rs::the_last_step_is_remembered_in_the_same_way	0x142539980
ported	n::drift::Drift::restart T/walker_parts/ends.rs::nudges_add_up_in_the_same_way	0x1424f6810 0x1424f6840
ported	n::drift::Drift::next T/walker_parts/ends.rs::nudges_add_up_in_the_same_way	0x1424f68a0 0x1424f6e80
ported	c::Controller::set_correction T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x1424f68d0 0x1424f68f0 0x1424f6a70
ported	c::Controller::correct T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x1424f6900
ported	c::company::Company::seen_by T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x1424f6970 0x1424f69c0 0x1424f6a50
ported	n::drift::Drift::visit T/walker_parts/saves.rs::controllers_are_saved_in_the_same_way	0x1424f6cf0 0x1424f6db0
dropped	hands the question or the order on to the controller; who has that asks `Controller` and its `trip` or `gaze` themselves	0x140f1f3c0 0x140f1f820 0x140f1fb40 0x140f1fbc0 0x140f20970 0x140f209f0 0x140f20cf0 0x140f20d70 0x140f20ee0 0x140f20f60 0x140f21050 0x140f21660
dropped	gives the parts names by which they are found; each is a field here	0x140f27850
ported	c::Controller::play untested: keeps what is to play, and posts it as a message; the message is compared in messages_are_saved_in_the_same_way	0x140f28070
ported	c::Controller::forget_idle untested: takes back a file that is still loaded, which is for whoever loads it, and forgets two fields	0x140f28260
dropped	gives back whether an animation waits: `Controller::waits_for`	0x140f28300
dropped	asks the actor; that comes in as `plays_idle`	0x140f28340
dropped	hands on to the part that sprints, which is a field here	0x140f285a0 0x140f28620 0x140f28690
ported	c::Controller::come_near T/walker_parts/walks.rs::people_fly_and_travel_in_the_same_way	0x140f28710
ported	c::Controller::go_away T/walker_parts/walks.rs::people_fly_and_travel_in_the_same_way	0x140f287d0
ported	c::modes::Modes::drive T/walker_parts/modes.rs::the_same_parts_run	0x140f28870 0x140f28aa0 0x140f2a5d0 0x140f2a600 0x140f2a630 0x140f2a700 0x140f2a760 0x140f2a830 0x140f2a880 0x140f2a8d0 0x140f2a900 0x140f2a930 0x140f2a960 0x140f2a9a0 0x140f2a9d0 0x140f2aa00 0x140f28a30 0x140f28db0
dropped	gives back who moves somebody; that is `Controller::modes` here	0x140f28b50 0x140f28b70 0x140f28b90 0x140f28bb0 0x140f28d80 0x140f28da0
ported	c::modes::Modes::set_played T/walker_parts/modes.rs::the_same_parts_run	0x140f28c40 0x140f28ce0
ported	c::Controller::set_flying T/walker_parts/walks.rs::people_fly_and_travel_in_the_same_way	0x140f28e20
ported	c::saved::Controller::save T/walker_parts/saves.rs::controllers_are_saved_in_the_same_way	0x140f28eb0
ported	c::saved::Controller::load T/walker_parts/saves.rs::controllers_are_saved_in_the_same_way	0x140f29510 0x140f29870 0x140f2aa30 0x140f2c080 0x140f2c250
ported	c::messages::Mailbox::deliver T/walker_parts/saves.rs::messages_are_saved_in_the_same_way	0x140f298f0
ported	c::Controller::set_forced T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x140f29e10 0x140f29e90 0x140f29f10 0x140f29f90 0x140f2a010 0x140f2a0a0 0x140f2a130 0x140f2a1c0
ported	c::Controller::set_ordered T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x140f2a280 0x140f2a300 0x140f2a380 0x140f2a400 0x140f2a480
ported	c::Controller::set_fixed_path T/walker_parts/walks.rs::others_move_people_in_the_same_way	0x140f2a540
ported	c::modes::Modes::begin_frame T/walker_parts/modes.rs::the_same_parts_run	0x140f2ad30
ported	c::modes::Modes::end_frame T/walker_parts/modes.rs::the_same_parts_run	0x140f2ad40
ported	c::messages::Mailbox::post_warp T/walker_parts/walks.rs::people_fly_and_travel_in_the_same_way	0x140f2add0
ported	c::messages::Mailbox::post T/walker_parts/walks.rs::people_walk_in_the_same_way	0x140f2ae50
ported	c::company::Company::begin untested: gives a message about a new path to the actor at once; `Guides::accept` does that here	0x140f2af10
dropped	adds a part to a list; the lists are constants here	0x140f35dd0 0x140f35ec0 0x140f35fb0 0x140f360a0
dropped	a table of what an actor does with each kind of message; whoever gets a `Message` matches the enum here	0x140ddc310 0x140ddc470 0x140ddcb90 0x140ddcce0 0x140ddce30 0x140ddd1e0 0x140ddea40 0x140ddeb90 0x140ddf250 0x140ddf390 0x140ddf4d0 0x140ddf850 0x140de5890 0x140def220
generated		0x140de1700
ported	a::saved::History::visit T/avoid/progress.rs::people_give_up_in_the_same_way	0x14256ab30 0x14256abb0 0x14256ae50 0x14256af60 0x14256b040
ported	n::trip::Trip::take T/walker_parts/trips.rs::trips_are_the_same	0x142500700 0x142500ac0
ported	n::planning::Planner T/walker_parts/plans.rs::plans_are_made_in_the_same_way	0x14253b6c0 0x14253b6d0
ported	a::choice::Evasion T/avoid/choice.rs::people_choose_the_same_speed	0x14253b6e0
```
