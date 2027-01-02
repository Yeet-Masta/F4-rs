# 2-debris: debris that flies off walls

New lines in two manifests, both for crates that the workspace has: `f4-physics` now uses `rayon` (HANDOFF.md, section 4, names it) and `f4-gameplay` uses `half`, for the corners of models.

## Result

With `bNVFlexEnable` on, "weapon debris" works without Nvidia's library, on the processor, so on every system and graphics card.

- **`f4_gameplay::debris::Debris`** is the game's side: what makes debris, how much of it, of which model, how fast, what it can touch, and when it goes. `hit`, `explode` and `shoot` say what happened, `frame` lets a frame pass, and `instances` gives the models with the places, turns and sizes that are to be drawn.
- **`f4_physics::debris::Solver`** moves the pieces, by position based dynamics as published (Müller and others: "Position Based Dynamics", 2007; "A Robust Method to Extract the Rotational Part of Deformations", 2016). A piece is a group of balls that keep their places in it. Nothing of Nvidia's library was read or copied. The numbers that the game gives to it are used: gravity, radius, friction, bounce, damping, highest speed, and the speed below which pieces rest.
- **Off, it costs nothing.** No model is loaded, no world is asked, and each call returns at once (`nothing_happens_while_it_is_off`).

**The joining is not done.** Nothing in `f4-game` calls this yet, so one sees no debris in the program. See "What comes in from outside" and "Slices that should follow".

## The settings `[NVFlex]`

| Setting | Use |
|---|---|
| `bNVFlexEnable` | Whether there is debris |
| `bNVFlexDrawDebris` | Whether `instances` gives any. Without it, debris is there and not seen, as in the game |
| `iQuality` | Which of the three following limits count |
| `fKillRadius0` to `2` | How far from the player debris can be |
| `iMaxParticles0` to `2` | How many balls all pieces have together. From nine tenths of it on, the oldest go |
| `iMaxNeighbors0` to `2` | **No use**: how much memory the library sets aside for each ball |
| `bNVFlexInstanceDebris` | **No use**: all pieces of a model are always drawn at once |

The list of pieces is not in the INI files but in `nvdebris.txt`, in the folder of the game. `List::read` reads it.

## Speed

Pieces that **one millisecond** moves, in release on this machine (4 virtual processors), over uneven ground of 7,200 triangles. Pieces have 4 to 12 balls. `pieces_in_a_millisecond` measures it.

| What | 1 thread | 4 threads |
|---|---:|---:|
| 1,000 pieces over 800 units | 98 to 123 | 154 to 164 |
| 3,000 pieces over 1,000 units | 103 to 107 | 189 to 192 |
| 1,000 pieces in a heap of 120 units | 64 to 68 | 92 to 98 |

Pieces that rest cost next to nothing.

`frame` keeps to a limit, which is 2 ms unless `limit_time` says another. The caller measures and tells `took`. If balls cost more than that, the oldest pieces that lie on something are put to rest, then the oldest in the air go, and new ones have to wait. 200 balls may always move. This is the only thing that depends on the computer. A caller that never calls `took` gets the same result everywhere.

## What comes in from outside

| What | How | Who has it |
|---|---|---|
| Bodies near debris | The trait `Surroundings` with one function, `each_body`: gives each body whose box touches another box as a `Near` (key, shape, place, last place, filter, whether it is a trigger and whether questions find it) | The world of physics |
| What is between a surface and the place of a new piece | The function `look` in `Moment`. `debris::ray` makes the ray for it | `Physics::ray` |
| Models | A function from a path to a `Model`, which `Model::of` makes of a `Nif` | Whoever has the archives |
| The list | The text of `nvdebris.txt` | Whoever reads loose files |
| Hits, explosions, shots | `Hit::by_projectile`, `Hit::by_blow`, `Explosion`, `Shot` | Projectiles, blows and explosions |

What the callers in the game check, and what the joining has to do:

- Projectiles make none if a frame takes 0.043 s or longer and the player did not shoot.
- Those who are alive give none, unless a spell hit them.
- Blows give 6 pieces if they leave a mark, and 2 otherwise (`Hit::by_blow`). On people, `bDisableAllGore` stops them.
- `Debris::clear` is to be called when a game is loaded and when the player comes into another world.

## Proof

**The game's side is C1**, in `crates/f4-oracle/tests/debris.rs`. The functions of the game run with stand-ins for those of the library. What the game gives to these is compared with ours.

| Test | Compared |
|---|---|
| `kinds_match` | The kind of debris for 3,264 hits, of which 1,040 make some, and the names of the makers' pictures of them |
| `lists_are_read_as_in_the_game` | Lists with good and broken lines |
| `hits_make_the_same_pieces` | 3,958 pieces: model, place, turn, speed and spin. 1,381 had something in the way |
| `explosions_and_shots_make_the_same_pieces` | 79 explosions and their pushes, and 378 pieces of shots |
| `debris_goes_when_it_does_in_the_game` | 29,373 pieces that were too old (to the very frame), too far away or too many, and how long a frame counts |
| `steps_come_when_they_do_in_the_game` | When steps come for frames of all lengths, how long they are, and what is drawn between them |
| `numbers_of_the_solver_match` | The numbers for the library, for each quality |
| `models_have_the_same_triangles` | All 19 models of debris |
| `ground_has_the_same_triangles` | Ground |
| `debris_gets_the_same_solids` | The world: which bodies count, and their solids with form, place and box |

The last one takes a sample of the meshes, every 197th. With `F4_ALL_DEBRIS` from 0 to 47 it takes one of 48 parts of all, as the game never frees what it reads. **All 48 parts pass**, in release: 115,806 bodies with 96,870 solids, 71,240 meshes of 23,341,618 triangles, 1,019 capsules and 62 balls. 64 of the solids are others, all with sides like needles, and 90 are wafers, where ours is a sheet.

Archives: `Fallout4 - Meshes.ba2`, `Fallout4 - MeshesExtra.ba2`, `Fallout4 - Nvflex.ba2`, and the executable.

**Tolerances, and why:** places are off by up to 0.05, and by 0.00075 of the distance from the center of a body. The game makes its rotations from matrices with a root that is only known to 12 bits. Measured, that turns things by up to 0.0007. Solids may differ on few lines through them where a side is as sharp as a needle, and at most one of 200 may be another one.

**The solver is proven by hand**, in `crates/f4-physics/src/debris/tests.rs`: pieces come to rest on four kinds of ground; nothing gets through thin walls at up to 3,490 units a second, which is the highest speed; 120 pieces in a room of six sheets stay in it; piles of 80 come to rest, no more than 0.6 of a radius deep in each other; the energy never grows; and 1, 3 and 8 threads give the same to the last bit. Falling, bouncing, damping, friction, lifts, swinging doors and explosions have their own.

## Planted errors

20 in the solver, one at a time. 10 were found at once. For 9 a test was added that finds them: the guard at walls, bounce, damping, how far pieces push each other, friction between them, lifts, resting in the air, the highest speed, and the box of things that turn. One is not found, as it changes nothing: on which side of a triangle a ball counts that touches it exactly.

24 on the game's side, one at a time: numbers and limits, borders such as `>` for `>=`, the order of random numbers, which layers and things count, and shapes. 18 were found at once. The other six were ages (pieces always went for other reasons first), the longest frame, how many frames the clock remembers, the pieces of a blow, limbs that questions do not find, and where a thing was before. Each is found now, the first three by comparing with the game.

**Mistakes that this found:**

- Pieces that landed flat bounced 2.5 times as fast as they should, as one look at each contact is not enough if there are nine.
- A force out of range asked for four billion pieces. In the game it is one.
- A list without a piece for a kind made each of them look for it again.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Debris of bullets where another wall is near | Forgets where the hit was, so that pieces begin near the middle of the world | Pieces begin before that wall | Debris in corners is seen | `pieces_begin_before_a_wall_that_is_near` |
| Weapon debris | Needs a graphics card of Nvidia and its library | Runs on the processor, with a solver of our own | Pieces fly in other ways in detail. Slow processors move fewer of them | `crates/f4-physics/src/debris/tests.rs` |
| Debris on parts of bodies with a size of their own | Turns these parts wrongly | Turns them as they are | Debris does not hang in the air or sink in there | `debris_gets_the_same_solids` |
| Debris on stretched solids | Hands over only one side of them, several times, and the box instead of a capsule | The whole solid | The same | The same |
| Stretched panes that one can see through | Stop debris, and others do not | Do not stop it either | Nobody, as far as known | The same |
| Debris on balls that are off the center of their body | Takes them to be at the center | Where they are | The same as for parts | The same |
| Solids 42 times as long as thick, without sides in the file | Become triangles and capsules along the edges | Stay solid, unless they are quite flat | Nobody, as far as known | The same |
| Capsules in meshes | 1 % thinner for debris | As thick as the file says | Nobody | The same |
| Models of debris with moved shapes (2 of 19) | Forgets how the shapes lie in them. Draws models off the middle of their balls | Both fit | Pieces lie on the floor, not in it | `models_have_the_same_triangles` |
| Debris with more than 100 frames a second | Jumps back a little at times | Moves evenly | Smoother | `short_frames_look_as_smooth_as_long_ones` |
| Two solid shapes at certain places of the world | Are left out, by numbers that the makers forgot in the code | Are there | Debris does not fall through them | None: no data was found |

## The rows

242, all of the group `flex`: 74 `ported`, 155 `generated`, 13 `crate`, none dropped.

`generated` has no meaning in Rust, or is written by it:

- hash tables, trees and arrays of the original, and its allocators with memory for the graphics card: `HashMap`, `Vec` and the global allocator;
- constructors, destructors and what runs at the start and the end of the program: lists that begin empty, locks, and seven copies of the numbers that `RULES` has once;
- functions that are empty or only call another one, and what registers, copies and names the kind of node that held debris in the scene. Here, pieces are no nodes.

`crate`:

- `rayon`: the thread of the library;
- `std::time`: timers with names, which told Nvidia's tools what took how long;
- `glam` and the sorting of `std`;
- `f4_physics::debris`: printing errors of the library, as ours has none, and recordings. The console's `record` and `snapshot` write files that only Nvidia's viewer reads. Ours gives the same result for the same input, so a clone of the `Solver` and its input are a recording.

Recorded with `cargo xtask mark -`, from a list with one line for each function of ours.

## Not tested

- **The owner's `nvdebris.txt`.** It is not among the files here, so the tests use a made-up list with the models of `Fallout4 - Nvflex.ba2`.
- How it looks in the game. The library itself never ran, so how its pieces fly was compared with nothing.
- Windows, and processors other than that of this machine.
- The callers in the game, which are for the joining.

## For the main session

- The stand-in of `f4-oracle` for the C runtime's formatted text reads `%lu` with 64 bits. On Windows it has 32, so the upper half can be anything, which shows in release only. That file is not mine; `picture_of_hit` in the test cuts the number instead.

## Slices that should follow

1. Joining in `f4-game`: an implementation of `Surroundings` by the world of physics, the calls by projectiles, blows, explosions and creatures, and `frame` with a measured time.
2. Drawing: `instances` to the renderer, and shadows if wanted.
3. The command `UpdateFlexSettings` of the console: `on`, `off` and `reset` fit `Debris::new` and `clear`.
