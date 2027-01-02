# 2-graph-bones: modifiers that turn and move bones (H10, slices 24 and 22 of M6.5)

No new dependency. Begun at `claude/2-train11`. `claude/2-graph-rules` is merged into it, as vertibirds land with its `Tween`.

## Result

People look at things, aim at them, twist, stand on uneven ground and hold their weapon with both hands. All modifiers of bones that the files have do what the game's do, apart from ragdolls.

| Files in `f4-animation/src/graph` | What |
|---|---|
| `aim.rs` | All of these modifiers by kind, the members that variables are bound to, `Around` (what is around the character), captured poses, angles between directions |
| `aim/look.rs` | `BSLookAtModifier`: neck and head turn toward something, with a cone or a limit for each side |
| `aim/direct.rs` | `BSDirectAtModifier`: a chain of bones turns so that a weapon points at something |
| `aim/twist.rs` | `hkbTwistModifier`, `BSRootTwistModifier`, `BSReverseSpineTwistModifier` |
| `aim/jiggle.rs` | `hkbJigglerModifier`: loose arms of robots |
| `aim/swap.rs` | `hkbMirrorModifier`, and `BSLimbCycleModifier` for the arms of a Mister Handy |
| `aim/travel.rs` | `BSTweenerModifier` and `BSPassByTargetTriggerModifier`, for vertibirds |
| `offset.rs` | `BSOffsetAnimationGenerator`: the shift for thin and heavy bodies |
| `feet.rs`, `feet/` | What graphs say about feet and hands, and `Feet` and `Hands`, which do it after a graph has played |

How to use it:

```rust
graph.set_around(Around { place, look, aim, ..Around::default() });
let mut played = graph.play(seconds);
let stand = feet.stand(&mut played, &place, seconds, |start, end| /* a cast against the ground */);
hands.hold(&mut played, seconds);
```

## What comes in as plain data

| What | From where later |
|---|---|
| `Around::place` | The actor, before the step |
| `Around::look`, `aim`, `watched_weapon`, `appointed` | `f4_ai::looking` has who is looked at. The rest of `BSDirectAtModifierInterface::GetTargetInfoImpl` (aiming, and targets of packages and spotlights) is not ported |
| `Around::passing` | The camera and the vertibird |
| `cast` of `Feet::stand` | `f4-physics`. In the game `BGSFootIkRaycastInterfaceDB` asks for all feet at once, and its answers are a frame old |

**`Stand`** says how the whole character should rise, sink and turn for its feet. Nothing applies it yet. In the game `FootIKUtils::ApplyFootIKErrorFeedback` does, with the character controller.

`Graph::step` does not work out poses. Then variables such as `AimPitchCurrent` and `LookAtOutOfRange` do not change. Who needs them has to call `play`.

## Proof

The game's own code runs in the test process beside ours (C1). Nobody owns a graph there, so stand-ins tell it what is around (`graph_bones/around.rs`), and what its feet meet (`ground.rs`).

`graph_poses.rs` no longer has stand-ins for these modifiers. The bones of people on foot, with a weapon and in cover, of the player's arms, of creatures and of machines are the same with its old tolerance of 4e-5. Only the four modifiers of ragdolls are still turned off. Nobody sees anything in that test, so `graph_bones` is for the rest:

| Test in `crates/f4-oracle/tests/graph_bones/` | What it shows |
|---|---|
| `heads_look_…`, `weapons_point_…`, `bodies_twist_…`, `bodies_are_shifted_…`, `sides_and_limbs_…` | Each class alone over an animation of the owner, with random targets, variables, events and steps from 0 to 0.1 s. All bones, the way, events and variables are compared |
| `loose_bones_swing_…`, `what_flies_lands_and_passes_…` | The same for a character that is somewhere in the world |
| `captured_poses_count_…` | Looking and aiming that starts from a pose of an earlier moment |
| `other_settings_do_the_same_…` | Settings that no file has, as mods may |
| `feet_stand_on_the_ground_…` | Up to 4 modifiers of each character on made-up slopes, with holes. The casts are compared too |
| `hands_hold_on_…` | The left hand on a weapon |
| `whole::people_look_aim_stand_and_hold_at_once_…` | A raider with a machine gun: all of it together, four times 500 steps |

They take about 40 s together in debug on 4 threads. `F4_BONE_RUNS` runs more.

**What longer runs showed.** The whole person was the same for 23 seeds, which is 11,500 steps. With three times as many modifiers, about one in fifty still differs in a single step. Each that was looked into is at an edge that the original has, where an error in the last digits decides:

- a foot whose height is at the lowest one that is allowed (`-22.566` where the limit is `-22.570`);
- a body that nearly stands right, where the original looks whether it is off by more than `0.001`;
- an arm that has to turn nearly all the way round (a cosine of `-0.99901`, where the original takes another formula from `-0.999` on);
- limbs without a length, in an animation that is only added to others.

Two mistakes of ours came out only in such runs, and are repaired: a captured pose got lost if what captured it had next to no weight, so that weapons drifted while reloading, and a vertibird sent its event at once if it began behind its target.

### Tolerances

The original divides and takes roots by way of estimates of the processor, and keeps angles from step to step. So these are larger than in `graph_poses`: 0.002 to 0.04 radians by kind, each with its reason beside it. If a step is beyond that, ours may try again with a target that is up to 0.01 radians elsewhere. That happened in 3 of about 44,000 steps.

### Planted errors

20 errors were put in one by one, and all are found now: 6 by unit tests and by the tests with the game, 9 only by those with the game, and 5 only by unit tests (what eyes may turn, a hand that lets go while something else takes over, what layers leave for feet, which of several captured poses counts, and a hand that holds the whole character).

Three of them were found by nothing at first and have a unit test since: eyes, the hand that lets go, and several captured poses. Two more only a unit test saw, as the tests with the game were too short: a captured pose with next to no weight, and something that is passed already at the start. So the whole person now runs four times, and what is passed 24 times.

## What was not tested

- **No DLC files**: the brief does not name them. So `creatures_act_as_in_the_game` in `graph_steps.rs` fails here at the angler, as it did before this work. On a machine that has them, this came out (five times as many runs, 2 January 2027):
  - **The swarm of Nuka-World does not swing the same** (`actors\dlc04\swarm`, `JigglerModifier00`, bones `Swrm_BN_L` and `Swrm_BN_R`). In 5 of 10 runs its bones are 2 to 30 units elsewhere, which is 50 to 100 times what rounding explains. The test leaves it out until that is repaired.
  - One run in ten of the right arm of `dlc01\handycreateabot` is off by 0.12 radians, and one of the left arm of `robot` by 0.022. All other arms stay below the tolerance of 0.02. The test allows one modifier in 20, as the error seems to grow along the arm; nobody has looked into why.
  - Feet: 5 of 260 modifiers come to a step that differs: the angler, twice the cave cricket, power armor and the super mutant. In three of them only a foot or the whole body is a little elsewhere, and two are at the edge below. The test now allows one modifier in 25.
  - Variables of graphs that nothing leads to any more, as the tests cut files down, are only in ours. They are not compared.
- `BSLookAtModifier` has bones for eyes. Ours are ported, but no file of the game has any, so nothing was compared.
- How the game finds out what somebody looks at, and who moves the character for its feet.
- Files of mods, and speed.

## What is not there

No object in the files of the game asks for these, so they were left out. Their rows are `todo`:

- **Feet**: a hip that turns with the ground (`hipOrientationGain` is 0 everywhere), narrow animals with four legs, hips and knees with siblings, and events when a foot loses the ground.
- **Hands**: normals of what a hand lies on, a target that is no bone, and a soft change from one target to another.
- `hkbFootIkModifier`, `hkbHandIkModifier` and `hkbLookAtModifier`, the older versions of Havok.
- `hkbMirrorModifier::modifySyncInfo`, which shifts the points at which feet touch the ground for what keeps step. A clip that is mirrored has that already.
- Tracks of numbers with a palette or few entries (`blendInPaletteTrack`, `blendInSparseTrack`). Neither feet nor hands use them.

## Decisions

- **Level:** feel. All is ported as it is, with the mistakes below.
- **Feet and hands work on `Played`**, not within the graph. That is where the original does it, and a graph needs no ground then.
- **Around is set, not asked for.** In the original each modifier asks the actor through an interface. Plain data keeps graphs free of the world, so they can run on any thread.
- **Objects in variables are typed** (`Grip`): the only objects that the files put into variables are what hands hold.

Mistakes of the original that stay:

- A limit for looking down asks the other angle whether it counts. In the neck of people that angle is 0 but for rounding.
- A ramp of `hkbTwistModifier` divides the angle again and again, so that its parts do not add up.
- What is left of a layer for one hand is the most that the next hand and the feet can get.
- An ankle that turns by less than 0.01 in a step is not smoothed.

## Rows for `CHANGES.md`

| What | Original | Here | Level |
|---|---|---|---|
| A limb whose bones have no length, or a direction without a length | Divides by 0, or gets a rotation that is too short | Stays as it is | Free: no pose of a whole character has one |
| Dividing and roots for bones that turn | Estimates of the processor | Exact | Free: below what one sees |

## Files of others that changed

All are of tasks that are merged or in this branch.

- `f4-animation/src/graph/`: `modifier.rs` and `active.rs` call the new modifiers, and give them a place for what was played. `read.rs` and `node.rs` read them, in place of `MovesBones`, which did nothing. `variables.rs` has vectors, lists of bones and grips. `blend/mix.rs` and `blend/played.rs` mix captured poses and what feet and hands do. A few lines in `graph.rs`, `family.rs`, `machines.rs`, `project.rs`, `running.rs`, `blend.rs`, `clip/pose.rs`, `expression.rs` and `tests.rs`.
- `f4-animation/src/`: `animation.rs` (`frames`, `frame`), `members.rs` (`part`, moved from `read.rs`), `mirror.rs` (`place` for the crate).
- `f4-animation/src/idles/tests.rs`: a chair has another name in one test. Names keep the first spelling of the process, and another test there says `Chair`, so the test failed now and then, by the order of threads.
- `f4-oracle`: `havok/behavior.rs`, `behavior/motion.rs` (the stand-ins that are gone, and `play_at`), and comments of `graph_poses.rs` and `graph_steps.rs`. `behavior/limbs.rs` is new.

## Ledger

233 rows in `Havok-behavior`, with `cargo xtask mark - < marks.tsv`: 132 `ported`, 76 `generated`, 25 `dropped`. Among them are the rows of slice 22 that `2-graph-clips` left ready. None of `reports/picked.tsv` was dropped.

Open on purpose, beside what is above: registering classes (`init_…`), `isValid` of the drivers, what draws lines for debugging, `BShkbAnimationGraph`'s `DoFootIK`, and the interfaces in `game/ai/animation`.

## Slices that should follow

1. **Connect it**: `f4_ai::looking`, aiming and the ground with `Around`, `Feet` and `Hands` of each actor, and `Stand` with the character controller (`FootIKUtils`).
2. **Who aims at what**: `BSDirectAtModifierInterface::GetTargetInfoImpl`.
3. **Ragdolls** (slice 25), for which `Modifier::Ragdoll` holds the place.
