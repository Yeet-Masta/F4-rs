# 2-explosions: hits, explosions and hazards (AI54 of 2-ai-map)

## What is there

Everything is in `crates/f4-gameplay/src/`. No new dependency.

| File | What |
|---|---|
| `hit.rs`, `hit/` | `Hit`, the record of one hit, and `Bout`, which fills it: `blow`, `shot`, `explosion`, `trap`, `harm`, `collision`, `command` (V.A.T.S.), and `predict`, `predict_command` for the AI and the menu |
| `explosion.rs`, `explosion/` | `Explosions`: all that go on. An explosion looks for what it reaches, leaves a mark, hurts whom no wall protects, and pushes one frame later. `Chain` goes from one person to the next. What is left behind can fade |
| `hazard.rs`, `hazard/` | `Hazards`: fire, gas and radiation that stay, whom they harm and how often, and how they begin and end |

Each gives a list of `Event`s: what one sees, hears and feels, whom it hurts, and what it pushes. Nothing here plays, draws or moves by itself.

Small changes outside the paths of the brief: `projectile::any_spin` and `magic::resistance::by_strength` are visible inside the crate now.

## What others have to give

| Trait or value | Asks | Who can answer |
|---|---|---|
| `hit::Fighters` | Values, perks, detection, immunity, armor over a limb, which limb is near | `2-ai-values`, `f4_ai::perks`, `2-ai-detection`, `2-wounds`, the skeleton |
| `hit::Aggressor`, `hit::Target` | How the two are: level, sneaking, bashing, blocking, shield | Whoever has actors |
| `explosion::Surroundings` | The model, sounds, water, bodies within a ball, lines, the skill of the owner | `f4-physics`, `f4-scene`, `f4-audio` |
| `hazard::Surroundings` | The model and the cell, the ground below, who is near, who is whose enemy | The same |

`projectile::Event::Hit` becomes a `hit::Shot` with `Meeting::new`. `projectile::Event::Exploded` becomes an `explosion::Spawn`. `Surroundings::hurt` is `Bout::explosion` with the weapon of the explosion, and then what `2-wounds` does.

## Proof (C1)

`crates/f4-oracle/tests/explosions/`, run as `--test explosions`: 12 tests, at most 12 s each in debug. Profiles: exe, plugins, saves. The game's own functions run. Stand-ins are physics, models, sounds, perks and what people are asked.

| Test | Compared |
|---|---|
| `hits::*` (7 tests) | The whole `HitData`, what perks were asked with which numbers, what was cast, and the next random number: for all weapons of the owner, with and without parts, all ammunition and all bodies, with other settings in three of four cases |
| `bursts::explosions_do_the_same` | The owner's explosions, and some with other flags, in made-up rooms over 300 frames each. In each frame: every event in its order, whom lines looked for, all that an explosion keeps, and the next random number |
| `bursts::chains_go_on_the_same` | The same with chains, whose beams arrive or not |
| `dangers::hazards_do_the_same` | The owner's hazards in the same way, and after each frame the bytes that the game saves of each |
| `dangers::placed_hazards_stay`, `hazards_come_back_from_saves` | All hazards as if put there by hand, and the 37 in the owner's saves |

Long runs in release, all without a difference at the end: 300,000 situations in each test of hits, and 1,500 rooms of 300 frames each for explosions, for chains and for hazards, which takes 5 to 10 s for each test. `F4_HITS` sets the number. The tests also pass together in one process in four shuffled orders, and each alone.

Everything is the same bit for bit, but for these: pushes and lines that physics has in its own units (5 in 10,000), turns and angles of what flies out (one or two thousandths), the limb distances and times of an explosion (2 in 100,000), the effect of a hazard at a distance (1 in 100,000), the sign of 0, and distances whose squares are too long for a number, as the original adds them up in another order.

28 tests in `f4-gameplay` need no game.

**75 planted errors**, one at a time, each only against its own group of tests (hits, explosions, hazards). 72 were found at once. Of the other three:

- One was no error: a condition that is always true. It is gone from the code.
- Two are found now, as the tests were sharpened: walls that are very near below a ceiling, and how fast things fade.

Comparing with the game, and reading its code again for the ledger, also found errors in the first version of ours, which are repaired: who is spared (the owner, and not what exploded), harmless magic that did damage, the size of decals that comes from their textures, chains after a beam has arrived, and the animation that says when a hazard has stopped.

## Not tested

- The traits above have no real answer yet, so nothing ran in a real cell.
- A decal is compared on one body. Which others near it with the same material get one too is up to whoever draws decals.
- Explosions that are in no cell.
- The original stops looking for a mark when its budget of time for decals in a frame is used up. Ours always finishes.

## Where the C++ is not what the machine code does, or misleads

- `Explosion::RunLOSPick`: the two last vectors are the place of the target and the normal of the surface.
- The names of the first two handles of an explosion are easy to mix up: the one that is spared is the **owner**, and not what exploded.
- `ChainExplosion::ProcessEvent` and `FindNextTarget` call `CreateHandle` with no actor, which empties the current target.

## Decisions

- **Explosions and hazards are values in a list**, with a key of their own. They are no references, so nothing else can find them by a form number.
- **The bits of `State` and `Marks` are those of the original**, as saves have those of hazards.
- **Explosions are not in saves.** They have no kind among the changed forms, so the functions of the original for that are never called. Only what fades is saved.
- **A hazard appears and stops at the end of the frame**, where the original queues both for its main thread.

## Rows for CHANGES.md

Nothing behaves differently on purpose. These were found in the original and kept:

| What | Where |
|---|---|
| Who blocks without a shield blocks with the damage of the attacker's weapon, and not with that of their own | `hit/reduce.rs` |
| Blocking and bashing ignore the parts of a weapon | `hit/reduce.rs`, `hit/make.rs` |
| What armor held off gets less by the wrong part when a hit is blocked | `hit/reduce.rs` |
| The bullets that a laser musket has loaded multiply the damage, but not its physical part | `hit/make.rs` |
| V.A.T.S. protects the player from all but the physical part | `hit/reduce.rs` |
| An explosion or hazard without a model does nothing and stays | `explosion/appear.rs`, `hazard/life.rs` |
| Pushes are as hard at the edge of an explosion as in its middle | `explosion/push.rs` |
| The angles of an explosion are taken in one order and used in another, so that its model and what flies out of it can be turned wrongly | `explosion/start.rs` |
| Without an owner, walls that belong to no object do not protect from an explosion | `explosion/sight.rs` |
| After a beam arrived, a chain looks for the next person near the explosion, and not near the last person | `explosion/chain.rs` |
| The light of an explosion is left out in slow frames | `explosion/appear.rs` |

## Ledger

156 rows of `game-ai.csv`, all of the slice that were open: 89 `ported`, 67 `dropped`, with `cargo xtask mark -`.

These are outside the slice and still `todo`, but are ported here. Whoever owns them can mark them:

| Row | What it became |
|---|---|
| `0x14065f030`, `0x14034d070`, `0x14034d040` | `hit::strength::Bout::damage_of` |
| `0x14065fcf0` | `hit::make::Bout::bash` |
| `0x140660010`, `0x140660220`, `0x1406601f0` | `hit::strength::Bout::stagger_of_attack`, `stagger` |
| `0x140660980` | `hit::strength::Bout::critical_chance` |
| `0x140660cf0`, `0x140662580` | `hit::limb::Bout::limb_damage` |
| `0x140661790`, `0x140663060` | `hit::strength::crippled_arms` |
| `0x140661ac0` | `hit::strength::Bout::part_at_distance` |
| `0x140dff8d0` | the rating in `hit::Shield` |
| `0x140fe0d30` | `hit::reduce::Bout::protect_by_vats` |
| `0x14063bb20` | `explosion::push::Impulses::of` |

## Slices that should follow

- Real answers for the four traits, once actors, physics and sound meet in `f4-game`.
- `hazard::spawn::facing` is the same as `f4_scene::decals::facing`. It should be one function in `f4_core::maths`.
- `f4_save::projectile::Danger::flags` says that its bits are not known. They are `hazard::State`.
