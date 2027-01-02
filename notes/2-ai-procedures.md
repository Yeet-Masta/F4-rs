# 2-ai-procedures: the steps of a package, and ranging around a leader

Slice 23 of `notes/2-ai-map.md`. No new dependency of the workspace: `f4-ai` uses `bitflags`, `f4-core`, `f4-formats` and `glam`, as its other two tasks do.
It contains `claude/2-ai-package-rules` and `claude/2-ai-package-places`, whose flags and areas it uses.

## What is done

**`f4_ai::packages::tree`** goes through the steps of a package.

- `go_on` does the steps of one frame. `Progress` is what is kept for each person, and is the same type for every kind of step. `steps` finds the steps, which most packages have from their template.
- The four kinds of groups (`tree/groups.rs`): one after the other, the first that fits, by chance, and all at once. What repeats, what ends a group, and when conditions are looked at again.
- Which inputs each of the 37 procedures needs (`tree/needs.rs`).
- How a step changes flags, and what it asks for besides: take the speed of the package, put the weapon away, follow the player (`tree/behavior.rs`).
- How far somebody is, in saves, and whether that still fits the package (`tree/saves.rs`).
- The procedures `Done`, `Wait` and `HoldPosition` (`tree/simple.rs`).

**`f4_ai::packages::range`** is the procedure `Range`: people who range around a leader, as companions do.

- `formations`: who walks in which row and on which side. It has a part of its own in saves (`Part::Formations`).
- `waypoints`: which waypoint of the navigation meshes is the best, when people leave it, and which ones they avoid.
- `course`: where they go without a waypoint, and what they do around a leader who stands. Near enough is the input `MaxRadius`, or 512 units; for waypoints it is 32 (`fRangingGoalRadiusSC`).
- `speed`: how fast they have to be.

### What others have to give

Nothing here knows actors, paths or physics. It comes in through these traits, or as plain values:

| What | For | From |
|---|---|---|
| `tree::Performer` | Conditions, whether an input stands for something, and all procedures | `conditions::Scope`, `places::Finder`, slices 25 to 28 |
| `tree::behavior::Person` | The flags of the package (`Manner`), fights, the weapon, who follows whom. Takes `Request`s | Slices 10, 18, 24, 33 |
| `tree::saves::Keeper` | Saving what procedures remember | The slices of the procedures |
| `range::waypoints::Surroundings` | Whether the leader can go and see straight somewhere, and what is on the screen | `f4-navigation`, `f4-physics`, the camera |
| `range::course::Leader`, `Follower`, `Scene` | Positions, directions, speeds, whether a way is there | Slices 9, 11, 12 |
| `is_there`, `find` and `id` of `Formations` | Who is in the world, and their numbers | `f4_world::References` |

Whoever writes the other procedures makes one enum of what they all remember, and implements `Performer` and `Keeper` for it. Conditions of steps are about the person, who is also their target, in the scope of the package.

## Proof

`crates/f4-oracle/tests/package_tree`, 16 tests, 2.5 s in debug, with `exe pdb plugins`.

- **Steps (C1).** The game loads a package and goes through it with its own `VisitProcedureTree`, for 40 frames. Procedures, conditions and inputs are answered by functions of the test, from a seed and what was asked before. Compared in each frame: everything that is asked and done, in its order; what is kept; the flags; whether the package is done. 202 different packages of the owner with four seeds each, and 1,499 made-up ones.
- **Every package of the owner (B).** 4,888 packages have steps, their own or those of a template, and one can begin with them and go on. One has none: 0304E76A is a record with nothing in it but its quest.
- **Saves (C1).** The game reads our bytes, has the same in memory, and writes the same bytes. Whether something fits a package is the same for 40 other packages each. The names are compared for all 37 procedures.
- **Ranging (C1).** Formations of up to eight people, 200,000 speeds (bit for bit), 24,000 choices of waypoints with the game's own search through meshes, 48,000 frames of courses, and when people lose patience.

53 errors were planted. 51 were found. The other two change nothing that one can see: a group by chance that says that it succeeded instead of failed, as both are the same for groups, and left and right exchanged for both waypoints and people.

## Procedures that are missing

The owner's packages use 29 of the 37. Of these, `Wait` and `HoldPosition` are there, and `Range` but for its ways. Missing, with how many steps of packages have them:
Travel 4,824, Sandbox 1,771, UseWeapon 1,633, Sit 1,379, Patrol 1,024, ForceGreet 954, Headtrack 902, Follow 831, UnlockDoors 758, Eat 602, Find 184, Escort 173, Guard 141, Sleep 132, LockDoors 98, Activate 72, UseIdleMarker 63, GuardArea 46, Hover 39, Flee 29, Orbit 28, KeepAnEyeOn 17, FollowTo 4, Acquire 3, Wander 2, UseMagic 1.
No package of the owner uses Dialogue, DialogueActivate, Done, FlightGrab, PlayIdle, Pursue, Say and StayAway. The game itself makes some of them.

## Not done, and why

163 rows of the slice stay `todo`:

- **`Travel`** (23 rows). It is nearly all about ways, and the brief gives no file for it. Slice 12 comes first.
- **The ways of `Range`**: `DoDynamicRanging` stays `todo` as a whole, although where it goes and what it does in between is `Course`. Left are the check of a way from the leader, joining an old way with a new one, curves, and being sent after a leader who is far ahead. Also `ProcessLow`, `UpdateLeader`, `UpdateSpeed`, `GetFollowTarget`, the event for new ways, and saving the state, which begins with paths. The inputs for curves are 4 to 8 (whether they go in curves, 16 to 96 units wide and 384 to 768 long if nothing is said), and 11 is the leader.
- **Where somebody is put who is loaded in the middle of a package** (`BGSVisitProceduresInitActorLocation` and the like, 8 rows). `go_on` with another `Performer` does it, once procedures can say where they would be.
- `BGSDeferredPathHelper` (21) and `BGSAIOpsMeter` (9), which are about paths and how many searches there are in a frame.
- What tells a fight that a held position is given up: `HoldPosition` has no function for that. Whoever stops the procedure has to do it.
- `AllocateLocation`, `MountOrDismountHorse`, names of inputs, `GetMentalOnly`, `GetCanSucceed`: used by procedures that are missing, or by nothing that was found.
- About 50 helpers of Havok, paths and references that the linker kept in `BGSProcedureRange.cpp`.

`AIProcess::VisitProcedureTree` (0x140e28af0) is a row of slice 24, but it is the function around the tree, so it is marked here.

## Not tested

- Nothing was compared with the running game.
- `Formations::load` reads what the game wrote, but the game did not read ours. The bytes of entries are the same. The order of entries is not: the game's is that of its hash table.
- Somebody who changes their leader. In the original it can depend on the order of the same table whether they lose their place for a moment.
- People who are disabled or deleted. The test only has people who are not there.
- When the leader has stood for how long before anybody looks at them for the first time. Here that counts as long enough.
- The limits for empty groups and broken saves, where the original would crash, are only tested here.

## Decisions

- **Groups have no state for "failed".** To the original it is the same as "succeeded", but for the flag that ends a package, which only procedures have.
- **`Outcome::Left`** stands for what the original finds out by comparing the package of the person before and after each step.
- **The shuffle is the original's:** no step keeps its place, so two steps by chance always come in the other order first. It looks like a mistake by one in a limit. It is kept, as it only matters for the choices of people.
- **Formations are sorted with the original's own way of sorting**, as it decides who of two in a row walks on the right.
- **Unknown procedures** (`name` is nothing) can never be begun, where the original would crash.

## Rows for `CHANGES.md`

| What | Original | Here |
|---|---|---|
| A package is replaced by another one during its last step | If both are in the same place of the process, the new one can count as done | It does not |
| Saves with a step that the package does not have, or a group with a broken name | Can read beyond the end of a list, or crash | Left out, or an error |
| Packages that are based on each other | Endless loop | They have no steps |

Found, and kept as they are:

- After loading, packages begin again if somebody was guarding an area, pursuing, or locking or unlocking doors. The original compares what it remembers of them with the wrong name.
- A step that no longer fits while others go on at the same time is dropped without being ended. So somebody may hold a position forever.
- `Wait` with 0 seconds or less never ends.
- In a formation, who walks on the right does not depend on where people are: the original takes the position of a follower for that of the leader.
- If a way fails that leads to no waypoint, the last waypoint is avoided for 15 seconds nevertheless.

## Ledger

207 rows: 107 `ported`, 70 `dropped`, 19 `crate`, 11 `generated`. They were marked with one `cargo xtask mark -`, from a list of 56 lines. The reasons for `dropped`:

- "steps of a package are read once and shared; nobody copies them"
- "links are numbers of forms, so nothing has to be looked up after loading"
- "procedures keep the numbers of their inputs, and there is no list with pointers to them"
- "steps are plain data: who makes them sets their fields"
- "registers the class or its names for a factory; enums take their place", and "there are no factories and pools of objects; enums and Drop take their place"
- "groups of settings hold their values; there is no collection to open, search or write", as for the same functions elsewhere

## Slices that should follow

1. **Travel, and the ways of `Range`**, after pathing-actor (12).
2. **Choose a package (24)**: `go_on` and `Progress` are what it needs from here.
3. **The procedures of slices 25 to 28**, each with what it remembers and its part of a save.
