# 2-combat-threats: what fighters keep away from, and the questions of combat (AI36)

**Changes outside of `crates/f4-ai/src/combat/{threat,questions}*`:**

- `f4-ai` depends on `f4-navigation` now, for the types of its meshes (`Cargo.toml`, `Cargo.lock`). `2-ai-agents` has the same line. Nothing from outside the repository is new.
- In `f4-navigation`, some functions are public that were not: `Meshes::{surface, ends, edge_kind, other_side}` and `Moves::can_be_on`. Three are new, each a line around what was there: `TriangleAt::edges`, `Meshes::height_at` and `Meshes::go_straight`, with the type `Crossing`. What they do has not changed.

## What is there

All of it is in `f4_ai::combat`.

| Module | What |
|---|---|
| `threat` | `Threats`: lines of fire, explosions, blows and projectiles that somebody knows of. They come by `add_shot`, `add_explosion` and `add_blow`, move with what makes them, end, and are saved |
| `threat::near` | Who is in danger where and when, how bad that is, what a way has to avoid, and the `DangerReport` of `2-combat-frame`, with who just missed the fighter |
| `questions::directions` | Between, beside, to the right, in which eighth, and how headings, vectors and aims go together |
| `questions::distances` | For those who walk, for blows, and between boxes |
| `questions::motion` | Who comes and who goes, and where somebody will be and aim some seconds from now |
| `questions::flight` | How to aim so that a shot hits, how far it gets, and where it comes by |
| `questions::reach` | How far somebody gets with a weapon, magic or bare hands, and what they fight with |
| `questions::strikes` | Whom a blow hits, and whether one will |
| `questions::ground` | Whether there is room somewhere on a mesh, where there would be, and how far a line goes |
| `questions::straight` | How far somebody can go straight ahead, on the ground and past others |
| `questions::sight` | What is in the way of a look, a walk or a shot |
| `questions::people` | Who fights whom, who cannot do anything, areas that people stay in, and how much room somebody takes |
| `questions::covering` | Covering fire: what is asked for, who is best at it, what is said, and when the other one goes |
| `questions::partners` | Who of a group could do something together with somebody |
| `questions::alternatives` | What one could shoot at instead: a barrel beside the target, or a thing that draws attention |

## What others have to bring

Nothing here knows an actor, a physics engine or an animation. These come in:

| Trait or type | What | Who has it |
|---|---|---|
| `threat::Sources` | Where the source of a threat is, how fast, whether it still strikes | References, weapons (39), bodies |
| `motion::Movers` | Place, speed and turning, the way that somebody follows, what they look at | Movement (41, 43), aims and views (38) |
| `ground::Floor` | The meshes that are loaded, the triangle that somebody stands on, and the height of water | `f4-navigation`, cells |
| `sight::View` | The first thing on a line or in the way of a ball, which layers meet, and how hard something is pushed | `f4-physics` |
| `alternatives::Alternative` | A thing that could explode, with its explosions | `f4_gameplay::furnishings::destruction` |
| Plain data: `reach::Hands`, `strikes::Opponent`, `partners::Comrade`, `covering::{Requester, Supporter}`, `people::{Fighter, Trouble, Front}` | What is known of somebody at the moment | Who has the actor |

- **Walking in a straight line** asks a closure which edges can be crossed. That is the policy of slice 41, `CombatPathingSearchPolicyStandard::CanCrossEdge`. Ledges never can.
- **Covering fire** is a thing that several hold on to, so the arena behind `board::SuppressionKey` has to say how many do. `CoveringFire::class` is its class in saves.
- **Who offers to help** comes as a list. In the original, an event goes through the group twice, first for the scores and then to begin. `Event::SuppressiveFireRequested` of `2-combat-frame` has a key where the original has the whole request; slice 50 will see what it needs.

## Proof

`crates/f4-oracle/tests/combat_threats/`: 28 tests against the game's own code (C1), and one without it. They need `exe`, and those of `ground` also `plugins`. All together take about 9 s in debug.

- **`dangers`:** shots, explosions and blows come, move and go in made-up fights. After each step a save has the same in it, and so have the shape of each threat, who is in danger, and how much. Both programs read what the other one wrote.
- **`places`, `motion`, `flying`, `hands`:** each question with places, people and things that chance makes up. Most answers are the same to the last bit; where the game has a sine from a table, the test says how far off they can be.
- **`ground`:** on meshes of `Fallout4.esm`, several that lead to each other at a time: who has room, where they would, where lines end, and how far somebody can go straight. Once with 20 times as many meshes.
- **`sight`:** the engine is the test's own and says what a line meets. Compared are the lines that are asked about, which layers count, whose body does not, and what follows from a hit. Thick and curved shots are among them.
- **`people`, `tactics`:** who fights whom; who is asked to help, in which order, and what is said aloud; the saves of covering fire; partners; and things to shoot at.
- **44 tests without the game** are in the modules and run in CI.

### Planted errors

78 were planted in the shipped code, one at a time and chosen by chance: another comparison, sign, constant or answer. One did not compile. The tests with the game found 70 of the other 77, one of them only after things very near to somebody came into `flying`. The seven that are left:

- **Four are exact limits** that random numbers do not hit: a turn of exactly half a circle, the slowest speed that goes in a circle, the longest way away from a wall, and being exactly as far from the next one as needed.
- **Three change nothing:** whether flags that nobody knows are kept, what a number is limited to that is exactly the limit, and the heading away from a wall without a length.

## What was not tested

- **Rays in a real world.** That a line finds the right wall is for `f4-physics`. Here, only the question is the same.
- **The look at other places close to one that is known** (`BSPathingLocation::SetupData`). Both sides of the tests find triangles with `Meshes::triangle_below`, which `paths.rs` compares.
- **The second road to an alternative target**, over all loaded things, is a loop with a test by hand.
- **Settings that no one would choose:** with less than no parts of a way, or a distance or angle of 0 for covering fire, the original divides by 0 or counts nearly for ever.
- **The owner's saves.** Threats are in the save of each fighter, behind parts of slices that are not there yet.

## Decisions

- **Threats stand in the order in which they came.** The original has a table whose order depends on memory, and with it which of two that are equally bad counts first.
- **Questions are functions on places and plain data**, and methods only where settings or a state belong to them. The original asks a whole actor each time.
- **A way that is not open is an `Err`** with what is in the way, or where it ends, as nobody should overlook it.
- **Kept though odd:** the angle of a blow is in degrees where radians are meant; the turn for an animation has the wrong sign over north; the shape of a threat compares a length of time with a moment; the middle of a box does not turn with its thing; a shot straight up is taken to stay where it is; the heading in which somebody leaves a wall is forgotten if it is a little west of north; whoever stands exactly on a threat covers nobody.
- **Where the decompiled C++ was wrong,** the machine code was followed: covering fire makes one wait without an end until the first shot; somebody whose tree never moves them can come along; and who was pushed away from a wall is put on the ground.
- **Whether a projectile stops at small glass** is here a second time in a few lines, as `f4-gameplay` has it in a private function above this crate. Both could ask a method of the record in `f4-forms`. The flag of areas without a border (`1 << 2`) belongs there, too.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| How fast somebody comes nearer to the place where they are | Not a number | 0 | Nobody, as every comparison with it is false either way | `who_comes_and_who_goes` in `crates/f4-ai/src/combat/questions/motion.rs` |
| A save has a kind of threat, or of maneuver under covering fire, that there is not | Crashes, or reads beside a list | Loading gives an error | Who loads a broken save | None: there is nothing to compare |
| Two threats are equally bad | Their place in memory decides which counts first | The older one does | Nobody | `threats_come_and_go` in `crates/f4-oracle/tests/combat_threats/dangers.rs` |

## The ledger

All 220 rows are closed with `cargo xtask mark -`: 194 `ported`, 19 `generated`, 7 `dropped`. Two of the ported ones have only a test by hand, and one is `untested:` with its reason. The list for the command was made by a script from the table of rows, one line for each Rust function with its test.

## For others

- **`2-combat-aim` (38)** has private copies of `angle_to_hit`, `flight_time`, `aim_along`, `with_body` and `forward`, and its `Surroundings` asks for `anticipate_stand`, `spot`, `can_walk`, `obstacle`, `is_clear` and `extents`. `questions::{flight, directions, motion, straight, sight, people}` answer all of them.
- **`controller::PlaceJudge::cut_at_obstacle` (33)** is `WaySettings::past_others`, and its `ground` is `Floor::triangle_at` with `Meshes::height_at`.

## What should follow

41 and 43 (paths), which bring `Movers` and the policy of edges. Then 42 and 50 (cover), which ask for covering fire and hold on to it, and 39 and 46 to 48, which use the ranges, blows and shots.
