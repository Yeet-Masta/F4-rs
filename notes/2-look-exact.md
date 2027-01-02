# 2-look-exact: looking at somebody, without the game's estimates

No new dependency. Begun at `claude/2-train15`, with `main` merged in afterwards. Follows `2-bones-dlc`.

## Result

The estimates of roots were not the reason: with exact roots put into the game's code for looking (32 places with `rsqrtps`, by a trap that did the root instead), the same kinds of steps differ. The original takes the sign of numbers that are 0 but for rounding, and goes another way for each. Without that, both agree to about 1e-6 until such a sign comes up, and then jump apart in one step.

| Number that decides | Where in the original | What its sign changes | Seeds |
|---|---|---|---|
| `z` of the axis that should be up, such as `6e-8`. The necks of animals that lie on their side have it at 0 | `GetBoneLimitsFwd`, `GetBoneLimitsVert`, `GetBoneTargetRotation`, `GetBoneAngleOffsetFwd` and `…Vert` | Limits change sides, and the bone turns the other way round | 4278713290 (FEV hound) |
| The heading of a bone at rest against the one before it, `±0.000345` or 0. One last digit of a cosine near 1 is worth that | `GetBoneLimitsVert`, which asks the heading where it should ask the pitch | Whether the limit for looking down gets smaller: 0.262 or 0.090 in the mole rat | 1037487542 (mole rat) |

The other three seeds of the brief (719397091, 568181154, 2559406820) already agree if the game gets exact roots, and agree since both have the rules below. Which of the two signs it was in each was not looked at. They were reproduced as the brief says before the repair.

What changed:

- **Ours (`aim/look.rs`) has a rule for both.** A bone is upside down only if its axis points down by more than `1e-4`, and a heading of less than 0.001 radians is none. With none, the limit for looking down counts. That is what the original does for the necks of people. Before, ours went by the sign of a zero.
- **The game gets the same rule in the test** (`graph_bones/ties.rs`), by taking the place of `GetUpAxisMS` and `GetBoneAngleOffsetFwd`. Both still call the game's own functions for the axes and the angle, and differ only that near 0.
- **`ROUNDED` and `STRAIGHT_DOWN` are gone.** Neither the super mutants nor the lamp need an exception.
- **Smaller tolerances**: looking 0.003 (was 0.01, and 0.03 with other settings), aiming 0.001 (was 0.01).
- **`graph_poses.rs` uses `exact.rs`**, which also covers two kinds of packing that it left out. Its tolerance now depends on who moves: 1e-5 for the brahmin and the robot, 2.5e-5 for people, 3e-5 for the player's arms, 1e-6 for doors and weapons. It stays 4e-5 for the dog, the vertibird and the short runs of all projects.

## Proof

C1, release, `exe base plugins dlc`, `F4_BONE_RUNS=40`:

| Test | Class | Modifiers | Differ |
|---|---|---:|---:|
| `other_settings_…` | `hkbTwistModifier` | 2,560 | 0 |
| | `BSLookAtModifier` | 1,360 | 1 |
| | `BSDirectAtModifier` | 880 | 0 |
| `heads_look_…` | `BSLookAtModifier` | 1,520 | 2 |
| `captured_poses_…` | both | 1,920 | 0 |

25 of about 363,000 steps of looking needed a `Nudge`. Each test alone with its usual one run passes, and so do all 12 of `graph_bones` together. `graph_poses` ran with `F4_GRAPH_RUNS=12`.

In debug, `graph_bones` took 163 s with all files of the DLCs, as each of its passes read every file of behaviors again. It now reads them once, and takes 82 s on the cloud's machine. That is still more than the minute that a test should take: looking, aiming and captured poses take the most, and the game runs in one thread. In release it takes 24 s, and took 40.

### The three that still differ

They all have the same cause. The original takes it that a bone has arrived if it is less than 0.004363 radians from its goal, by the arc cosine of two directions. It then begins anew with its gain, or stops turning the bones if all have arrived. At that angle one last digit of the cosine is 0.000014 radians. Here they are two to seven of these apart, so that one side arrives a step sooner:

| Seed | Who | Bone | Ours | The game |
|---|---|---:|---:|---:|
| 4081653600, other settings | super mutant, `BSLookAtModifier_HeadTracking_OnFurniture` | 10 | 0.004271 | 0.004367 |
| 801790627 | raider, `BSLookAtModifierNonCombat` | 10 | 0.004299 | 0.004367 |
| 3035532694 | feral ghoul, `BSLookAtModifier_Root` | 16 | 0.004340 | 0.004395 |

The numbers are those of the step before they part, where all bones still agreed to 0.0005 of what is allowed or so. With exact roots in the game's code for looking, the second and third differ all the same, and the first does not.

### Two of the twists

With 40 runs, two runs of `hkbTwistModifier` differed too (2573183629 robot, 3597489287 feral ghoul), which has nothing to do with twisting. The animations `GetUpRight` and `DeathAnimA` move the whole character, and the last frame of the second jumps by 64 units. There, one last digit of where the time is between two frames is worth 0.0005 units. The way of a character may now be off by that (`WAY`), as it was in `graph_poses.rs` already.

### Planted errors

Eleven, in ours unless it says otherwise, with one run each or as given. Eight were found by the tests with the game:

- level counts from 0.02 on, and not from 0.0001
- upside down as soon as the axis is below 0 (5 runs: 42 of 230 differ)
- the limit for looking down asks the pitch
- a bone has arrived from 0.0050 on
- the pitch of a bone that is upside down is not turned round
- a cone that is 1 % wider, and a bone that takes 1 % more of a cone
- the game without the rules (11 of 84 differ)

Missed there: a cone that is 0.3 % wider and a heading that is 0.2 % too large, which are both below the tolerance, and a heading near 0 that is kept (5 runs). The last is found by a unit test. Three unit tests for the two rules are new.

## What was not tested

- Another processor than that of the cloud. The rules should make both sides depend less on it.
- `GetBoneAngleOffsetFwd` and `GetUpAxisMS` themselves are no longer compared within `1e-4` and 0.001 of 0. What they do elsewhere is, as their results come from the game's own functions.
- Axes that are not at right angles and that no file uses: some files have such vectors beside axes by number, and the test does not switch these bones over. The heading would then be large with a sign that only rounding gives (gorilla, 1.08 radians).
- Files of mods.

## Decisions

- **Level:** feel. A rule instead of a sign of rounding, as the original does not act the same on all processors there.
- **The mistake with the other angle stays**, as it counts for every bone that is clearly turned to a side.

## Rows for `CHANGES.md`

| What | Original | Here | Level |
|---|---|---|---|
| Necks that lie exactly on their side, and bones exactly in line with the one before | The last digit says which way they turn, and how far they can look down | On their side is not upside down, and in line counts as it does for people | Feel: a head could jump to the other side |

## Ledger

No row changed. The functions were `ported` already, and their rows name functions that are still there.

## Slices that should follow

1. **`Dogmeat_Spine2`** is mostly 0.0003 units off along the spine in `graph_poses.rs`, always the same way, while its rotation agrees to 1e-7. It is the largest error there for the dog, and more than rounding makes of the other bones. Nobody has looked into why.
