# 2-ragdolls: a ragdoll goes along with an animation (M6.8, slice 25)

No new dependency. Based on `claude/2-train15`, which was not in `main` yet.

The ragdoll of an actor, poses into bodies and back, three ways to drive it, the nodes of graphs that ask for it, getting up, limits that give way at first. Each is compared with the game's own `hkbRagdollDriver`, `hkbnpRagdollInterface` and `hkbnpPhysicsInterface`, which run in the tests with the files of all 26 creatures of the base game that have a ragdoll.

## What there is

| File | What is in it |
|---|---|
| `f4-animation/src/ragdoll.rs` | `Ragdoll`: its bones, and the poses from the actor (`from_actor`) and back (`to_actor`) |
| `f4-animation/src/ragdoll/driver.rs` | `Driver`: `drive` turns what a graph says into `Orders` for bodies, `take_over` gives the pose and place of the actor after the step |
| `f4-animation/src/ragdoll/frame.rs` | Where somebody is who lies like a ragdoll (`Marks`), and which pose is most like it (`Candidates`) |
| `f4-animation/src/graph/ragdoll.rs` | `RagdollControls`, how they mix, and the five modifiers that say something about a ragdoll |
| `f4-animation/src/graph/ragdoll/find.rs`, `rise.rs` | `hkbPoseMatchingGenerator` and `hkbGetUpModifier` |
| `f4-physics/src/engine/drive.rs` | `Engine::hold` (only the game moves a body) and `Engine::pull` (joints with motors, each bone with its own numbers) |
| `f4-physics/src/engine/drive/follow.rs` | `Engine::follow`: bodies that are pushed towards a pose |
| `f4-physics/src/engine/drive/ease.rs` | `Engine::ease_joints`: limits that are as wide as needed at first |

**In each frame:** `Graph::set_bodies` (where the ragdoll is, how fast, and how the actor lay last), `Graph::play`, `Driver::drive` with `Played::ragdoll`, the engine does what the `Orders` say, `Engine::step`, `Driver::take_over`. `obey` in `tests/ragdolls/people.rs` shows how orders reach the engine. That function belongs where the game joins animation and physics, and nothing in the shipped crates does that yet.

**If `drive` gives nothing**, `Engine::pull` with `None` for all still has to be called, or motors go on pulling.

## What the files and the original do

- Bone `i` of the ragdoll of a mesh is body `i`, and the joint of a bone is the one that has its body first. Robots have more bodies than bones. Meshes can have their bones in another order than `skeleton.hkx`, so `Project::ragdoll` asks which body a bone of the mesh is tied to. In the mesh of the cat two bones are tied to one body, and nothing tells another where to go.
- A bone that a graph says nothing about is held by the animation. One that should be **pulled and followed at once hangs limp**, unless following counts for more than 1 and pulling does not: then they share it. Graphs of the game never asked for that in 52,000 steps.
- **A ragdoll whose first pulled frame has no torque stays limp** until the graph stops asking (`Motors`). Kept, with a test.
- Going from a state that pulls to one that follows, as in getting up, a fade does not begin with the animation but where the actor lay (`Graph::rise_in_fade`).
- While a graph looks for the pose that is most like the ragdoll, what it found stands still. It begins to play with the event.
- The game never fades a ragdoll out by itself (its time for that is always 0), never adds or removes one in the driver, and no file and no code uses `hkbKeyframeBonesModifier` to put bones at places of their own. None of this is here.
- All joints of a file share one motor in the original, so the numbers of the last bone that is pulled count for all. Here each bone has its own. All files give the same to all bones, so this does not show; tests use one power for a ragdoll.
- Joints that can break do not give way at first. Others are measured with the angle between the sides of a hinge, not with the one that its limit sees.
- Size: `Engine::add` with a scaled place does what `scalePhysicsData` does. Motors are as strong as before in both.

## How near it is to the game

All of `tests/ragdolls`, in meters and radians a second. "All" is with `F4_ALL_RAGDOLLS`, which was run.

| What | Steps, and with all | Half | 95 of 100 |
|---|---|---|---|
| All bones pulled, or all followed | 208 / 2,080 | 0.005 | 0.05 / 0.06 |
| Random orders for each bone, for some frames each | 481 / 4,674 | 0.006 | 0.05 / 0.06 |
| The same for ragdolls of 0.6 to 1.6 times the size | 156 / 1,560 | 0.006 / 0.008 | 0.14 / 0.15 |
| Limits that give way for a quarter of a second | 650 | 0.004 | 0.04 |

- Poses become bodies and come back within 0.04 units of the game, for all but the vertibird. That one is 843 units long, and up to 0.15 apart: it passed the same limit in the cloud and not on another computer, probably as the original estimates some roots, which differs by processor.
- Whole graphs with random events, one run of 400 steps for each creature (five with all): every step says the same about the ragdoll in all its parts, plays the same pose, and gets up at the same place. Of 10,400 steps of bodies, 10 were more than 0.2 apart, and with all 315 of 52,000. In none of them was a bone pulled and followed at once.
- Somebody limp who hangs from the hips is within 5 millimeters after 300 steps for half of all creatures, and within 5 centimeters for 22 of 26. Pulled by motors, it is 0.4 millimeters after 100 steps, and 24 of 26. The rest swing: the tail of a deathclaw, or limbs too heavy for the motors.

A few steps in a hundred differ by more, mostly for the eyebot and insects. Their parts weigh little, and where all turns at top speed, the last digit decides.

**What the tests can not tell:** the axes of something as hard to turn around one as around another can be others after it was held and let go of (body 8 of the mirelurk king). That changes nothing that one could see, and the tests turn them back.

## What was not tested beside the game

- A ragdoll that lies on the floor: the world of the game in these tests knows no bodies that touch some things and not others. Ours alone falls on a floor from four sides and lies still (`somebody_limp_falls_on_the_floor_and_lies_there`).
- Being hit while walking: the parts are there (some bones held, some pulled, and how much of the animation there is), and random orders try all of them. No whole scene was run.
- Poses that are some time behind physics (`m_useAsynchronousStepping`): the game predicts where the actor will be. `Driver` takes the time of the step as it is.
- Parts that are switched off: `take_over` asks for them (`is_off`) and has a small test without the game.
- `BSRagdollContactListenerModifier` sends its event when `Graph::touch` is called, with a small test. Nothing calls it yet.
- `graph_steps::creatures_act_as_in_the_game` and four tests of `pose_tools` fail on this machine, and the latter fail in the same way without this work: they need the archives of Far Harbor and others, and only those of the base game are here.

## What is not there, as slices

1. **Limbs stuck in a wall** (`bhkRagdollPenetrationUtil`, `hkaNpRagdollPenetrationDetector`, 24 rows). Read, not ported. For some seconds after the ragdoll begins, rays go from each bone to the one that it hangs on and back. What they hit, but for triggers and other bodies of people, marks the bone as stuck. Bodies of bones that hang on a stuck one collide with nothing, and the stuck one gets a push out along the face, up to the speed and the impulse of two settings. Once all is out, it stops for good.
2. **The glue:** `obey` of the tests and the order of calls in the game, ragdolls that are added when somebody dies or falls (`RagdollSystemUtils`, `BSRagdollUtils`, `hkbnpPhysicsInterface`, `hkbnpRagdollInterface`), contacts for `Graph::touch`, and poses that are behind physics.
3. **`hknpRagdollUtils::optimizeInertias`:** makes bodies harder to turn so that chains are calmer. Only `createRagdollInterface` calls it.
4. `hkbnpCharacterProxyController` and `hkbnpCharacterRigidBodyController`: they are in this slice of the map, but move characters and not ragdolls.

## Decisions

- **`Orders` and poses are plain data, one item for each bone.** So `f4-animation` does not know `f4-physics`.
- **Bugs of the original that one can see are kept**, each with a test: the limp bone, the ragdoll that stays limp, held bones that go by two different numbers, and bones of a pose that are others each time (`find_marks`). The last two only show in meshes whose bones have another order, such as that of people.
- **`Bodies::actor`** has how the actor lay last, since the fade of getting up begins there. Whoever plays a graph has to give it.
- The pose that each child of a pose finder begins with comes from a copy of the graph that plays only that child, as in the original.

## Changes to files of others

- `f4-physics`: `engine.rs` (the group of a system has `followed` and `easing` in place of `drive`; limits narrow as a step begins), `engine/joint.rs` (`Held` has its own `Pull`; `set_pull` in place of `switch_motors`; `widen_limits`), `engine/joint/motor.rs` (`Pull::towards`), `engine/joint/angle.rs` (`twist`, `between_sides`), `engine/joint/parts.rs` (`Angles`; **motors of hinges go by `twist`**, which is right where the axis leans), `engine/change.rs` and `engine/member.rs` (one line each).
- `f4-animation`: `graph.rs`, `graph/blend.rs`, `graph/blend/played.rs`, `graph/transition.rs`, `graph/modifier.rs`, `graph/node.rs`, `graph/read.rs`, `graph/running.rs`, `graph/project.rs`, `graph/feet/controls.rs` (carries what is said about ragdolls), `mapping.rs`, `skeleton.rs`, `members.rs`, `lib.rs`.
- `f4-oracle`: `havok/behavior.rs` (the world of a ragdoll, seen only during steps and events), new `havok/behavior/ragdoll.rs`, `tests/joints/twins.rs` (two functions are public).

## Rows for `CHANGES.md`

| What | Original | Here |
|---|---|---|
| A ragdoll that is pulled without torque at first (found, not changed) | It stays limp as long as the graph goes on asking, whatever torque it asks for later | The same (`Motors` in `ragdoll/driver.rs`) |
| A bone that is pulled and followed at once (found, not changed) | It hangs limp, unless following counts for more than 1 | The same (`Driver::drive`) |
| Bones that say how somebody lies (found, not changed) | Each time, their numbers are taken for those of the graph again. In a mesh with another order of bones, people who fall a second time can get up with the wrong animation | The same (`find_marks`) |
| Bones that the animation holds (found, not changed) | The number of the graph says which body is held, and that of the mesh which one is moved | The same (`Driver::drive`) |
| Somebody who gets up upside down (found, not changed) | Loses their heading | The same (`rise::upright`) |
| Limits that give way a second time before they are back (changed) | The wider limits are taken for the real ones, and stay | The real ones come back first (`Engine::ease_joints`) |
| Mixing what graphs say about bones (changed) | A bone with no weight shifts the numbers of all after it | Each keeps its own. No file has one |
| Motors of a ragdoll (changed) | All joints share one, so the last bone decides for all | Each bone has its own. All files give the same to all |

## Errors that were planted

Each alone. The first number is of tests of the crates, the second of those beside the game.

| Error | Crates | Beside the game |
|---|---|---|
| A bone wanted both ways is pulled | 1 | 2 |
| Motors are there from the start | 1 | 1 |
| Held bones are let go of by the numbers of the ragdoll | 1 | 4 |
| Following begins with the animation | 1 | 3 |
| A ragdoll that is left is not faded | 0 | 2 |
| What is found goes on while it looks | 0 | 1 |
| A fade that gets up begins with the animation | 0 | 1 |
| Bones that were found stay the same | 1 | 0 |
| The pose that differs most is found | 1 | 1 |
| Who gets up is upright at once | 1 | 1 |
| A mean does not divide by who takes part | 1 | 1 |
| Hinges give way as the solver measures them | 0 | 1 |
| What can break gives way too | 1 | 0 |
| What is let go of is as hard to turn as its shape | 1 | 2 |
| Following goes by the exact pose only | 1 | 4 |
| Motors remember how far they were behind | 0 | 4 |

All were found by some test. That bones are others each time was first seen in whole graphs of people, but the events that the test sends now do not lead there.

## Ledger

Run with `cargo xtask mark -`:

```
ported	f4_animation::ragdoll::driver::Driver::drive crates/f4-oracle/tests/ragdolls/drive.rs::each_bone_is_driven_as_the_graph_says	0x1416fde80
ported	f4_animation::ragdoll::driver::Motors::step crates/f4-oracle/tests/ragdolls/drive.rs::each_bone_is_driven_as_the_graph_says	0x1418a83f0
ported	f4_animation::ragdoll::driver::Driver::take_over crates/f4-oracle/tests/ragdolls/drive.rs::each_bone_is_driven_as_the_graph_says	0x1416ff3a0 0x141700e70 0x141700a30 0x141700da0
ported	f4_animation::ragdoll::Ragdoll::from_actor crates/f4-oracle/tests/ragdolls/drive.rs::poses_become_bodies_and_come_back	0x1416ff870
ported	f4_animation::ragdoll::Pose::stretch crates/f4-oracle/tests/ragdolls/drive.rs::ragdolls_of_other_sizes_move_as_in_the_game	0x1416ff7a0 0x1416ff820
ported	f4_animation::ragdoll::Pose::seen_from crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1419bd780
ported	f4_animation::ragdoll::frame::Marks::new crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1418a53b0
ported	f4_animation::ragdoll::frame::Marks::place crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1418a5980
ported	f4_animation::ragdoll::frame::Marks::tilt crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1418a5b60
ported	f4_animation::ragdoll::frame::Candidates::new crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1418a5700
ported	f4_animation::ragdoll::frame::Candidates::find crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1418a53f0
ported	f4_animation::graph::ragdoll::find::Finder::begin crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1419bc330
ported	f4_animation::graph::ragdoll::find::Finder::look crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1419bcfc0
ported	f4_animation::graph::ragdoll::find::Finder::end crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1419bcb30
ported	f4_animation::graph::blend::Graph::update_blend crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1419bcab0
ported	f4_animation::graph::blend::Graph::wait_in_blend crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x1419bcdd0
ported	f4_animation::graph::ragdoll::rise::Rise::place crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x141ede530
ported	f4_animation::graph::ragdoll::rise::Rise::activate crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x141ede2d0
ported	f4_animation::graph::ragdoll::rise::Rise::update crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x141ede2f0
ported	f4_animation::graph::ragdoll::RagdollModifier::say crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x141ef1fe0 0x141ef24c0 0x141ee93f0
ported	f4_animation::graph::ragdoll::RagdollModifier::update crates/f4-animation/src/graph/ragdoll.rs::whoever_waits_for_a_touch_is_told_once	0x141f72310
ported	f4_animation::graph::ragdoll::Shares::overlay crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x14188a960
ported	f4_animation::graph::ragdoll::RagdollMix::add crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x14188d1b0
ported	f4_animation::graph::read::Reader::bindings crates/f4-oracle/tests/ragdolls/graphs.rs::graphs_drive_ragdolls_as_in_the_game	0x141ef1d60 0x141ef2420 0x141ee8e70
ported	f4_physics::engine::drive::Engine::hold crates/f4-oracle/tests/ragdolls/drive.rs::each_bone_is_driven_as_the_graph_says	0x1418d67f0 0x141737460
ported	f4_physics::engine::drive::Engine::pull crates/f4-oracle/tests/ragdolls/drive.rs::a_driven_ragdoll_moves_as_in_the_game	0x1419c0b50 0x1419c0c20 0x1419c0e80 0x141a74660 0x141a748f0
ported	f4_physics::engine::drive::follow::Engine::follow crates/f4-oracle/tests/ragdolls/drive.rs::a_driven_ragdoll_moves_as_in_the_game	0x1419c1380 0x141a75530 0x141a76a80 0x141a75410 0x141a75490 0x141a76b90 0x141a76a20
ported	f4_physics::engine::drive::follow::Engine::goals crates/f4-oracle/tests/ragdolls/drive.rs::a_driven_ragdoll_moves_as_in_the_game	0x141a75e70
ported	f4_physics::engine::change::Engine::make crates/f4-oracle/tests/ragdolls/drive.rs::poses_become_bodies_and_come_back	0x1418a91e0
ported	f4_physics::engine::drive::ease::Engine::ease_joints crates/f4-oracle/tests/ragdolls/ease.rs::joints_that_are_bent_too_far_give_way_as_in_the_game	0x141884450 0x141884710 0x141884740 0x141884950 0x141884bc0
ported	f4_physics::engine::joint::Held::widen_limits crates/f4-oracle/tests/ragdolls/ease.rs::joints_that_are_bent_too_far_give_way_as_in_the_game	0x1417bfe30
ported	f4_physics::engine::drive::ease::Engine::narrow_limits crates/f4-oracle/tests/ragdolls/ease.rs::joints_that_are_bent_too_far_give_way_as_in_the_game	0x141884780
ported	f4_physics::engine::drive::ease::Held::restore_limits crates/f4-oracle/tests/ragdolls/ease.rs::joints_that_are_bent_too_far_give_way_as_in_the_game	0x141884a70 0x141884cc0
ported	f4_physics::engine::member::Engine::add_as crates/f4-oracle/tests/ragdolls/drive.rs::ragdolls_of_other_sizes_move_as_in_the_game	0x141736660 0x1417374f0
ported	f4_physics::engine::joint::Held::set_pull crates/f4-oracle/tests/joints/made.rs::hinges_turn_by_themselves_as_in_the_game	0x14192ad30
ported	f4_physics::engine::joint::Held::set_pull crates/f4-oracle/tests/joints/made.rs::limbs_move_by_themselves_as_in_the_game	0x141930310
dropped	checks the settings of a modifier, which graphs only ask for with m_checkNodeValidity, and nothing turns that on	0x1419bcbd0 0x141ede320 0x141ee8ee0 0x141ef1dc0 0x141f71f80
dropped	lists the events or variables that are in use for hkbBehaviorQueryUtils, which nothing reaches	0x1419bcda0
dropped	keeps or gives back the state of a modifier, which only hkbBehaviorGraph::getInternalStateOfGraph and activateWithInternalState ask for, and nothing reaches these	0x1419bd960 0x1419bd9b0 0x1419bd9f0 0x141fcbe60 0x141fcbeb0 0x141fcbee0
dropped	crate std	0x1416fd9c0 0x1419bc280 0x1419bcd50 0x141ede260 0x141ede4e0 0x141ee93a0 0x141ef1f90 0x141ef2470 0x141f71ef0 0x1419c1960 0x1419c1030 0x141a74620 0x141a74ba0 0x141a75160 0x141884f10 0x1418ddb90
dropped	a driver begins empty, and the files that were read are all that a modifier needs	0x1416fd900 0x1419bc210 0x141ee8b50 0x141ef19b0 0x141ef21e0 0x141f723a0 0x141eded50 0x141ee9520 0x141ef1ff0 0x141ef24d0 0x141f71da0
dropped	what drives a ragdoll is a function of the engine and not an object, so there is none to make	0x1419c0a90 0x1419c1230 0x141a745f0 0x141a76ad0 0x141a74e20
dropped	it forgets that the bones of a list are held at places of their own, which no file and no code of the game ever asks for (graph/ragdoll.rs)	0x141ee8eb0
dropped	the pose of a ragdoll is only kept for fading it out, for a time that is always 0	0x141700650
dropped	whether following and pulling are on is worked out anew in each step	0x1416fde60
dropped	scales between the animation and physics are one number here (f4_animation::ragdoll::METER)	0x1416ff770 0x142ae1010
dropped	joints have their limits in the group of their system, so no list of bodies has to follow what is removed	0x141885260 0x141885270
```
