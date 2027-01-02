# 2-projectiles: everything that flies (slices 52 and 53)

No new dependency from outside. `f4-gameplay` now uses `slotmap`. That changes its `Cargo.toml` and `Cargo.lock`, which were not in the brief. Shared types are not changed.

The test is `crates/f4-oracle/tests/projectiles.rs`, with its parts in the folder `projectiles/` beside it. It runs with `--test projectiles`.

## What is there

`f4_gameplay::projectile`:

- **`Design`** is what a record says about how its projectiles behave. **`Shot`** is one of them as it leaves a weapon or a hand: where, in which direction, by whom, at whom, how strong.
- **`Projectile`** is what then flies. Its **`Kind`** is missile, arrow, grenade or mine, beam, flames, cone, or barrier, with what only that kind remembers.
- **`Projectiles`** holds all of them, in the order of the original. It launches them, lets flames and beams go on that are fed, and takes away the oldest arrow if more than 15 stick in things.
- **`Surroundings`** is a trait by which they ask what is around them: what is in the way of a ball or a line, where the weapon is, who stands near a mine, how high the water is.
- **`Event`** is what they did, for others to act on: a hit with everything that it does, an explosion, a push, a splash, a thing that sticks or falls off, a blinking lamp.

Nothing calls it yet. What a frame has to do: fill a `Moment`, call `Projectiles::update`, and deal with each event as it comes.

### What they need from others

| What | Who has it later |
|---|---|
| `Surroundings::sweep` and `line`: contacts with layer, material and owner. The shape and the layer of a projectile follow from its record | Physics, with the references that its bodies belong to |
| `Surroundings::muzzle`, `aim_point`, `heights` | Models of weapons and people |
| `Surroundings::passersby`: who is near, and whose friend they are | People and factions |
| `Shot::heading` and `pitch`, one shot for each pellet | The weapon (slices 18 and 40): aiming and how far shots spread. A `Shot` is for one projectile with its direction |
| `Shot::damage`, and the perks as plain numbers (`speed_factor`, `Person::shield_bounce`, `State::KEEPS_POWER`) | Hits (slice 54) and perks |
| `Event::Hit`, `Event::Exploded` | Hits and explosions (slice 54) |
| `Event::Cast` | Magic |
| `Event::Thrown`, `Damped`, `Pushed`, `Dropped`, `HitsThrower` | Physics, which moves grenades and what fell off. It gives back their place, and calls `Projectiles::touch` |
| `Event::Stuck` for people: the model goes on as a part of theirs, and `Flight::is_recovered` says whether the arrow is found with them | Models and equipment |
| `Wobble::angle` from the moment when an arrow sticks | Models |

## Proof

11 tests in `crates/f4-oracle/tests/projectiles*`. They need the profiles `exe` and `plugins`. The game's own objects fly through a table of walls, objects and people, with the records of all projectiles in the owner's plugins, and often with other numbers and flags than those have. After each frame, places, speeds, angles, timers, flags and everything that happened are the same.

| Test | What it compares |
|---|---|
| `missiles_fly_and_hit_the_same`, `arrows_…` | Gravity, targets, going through things, ricochet off shields, water, the end of the loaded area. Each up to 300 frames |
| `beams_hit_the_same`, `flames_burn_the_same` | Lines, a weapon that moves, shots that feed them |
| `cones_fly_and_push_the_same` | Width, pushes, dust and spray, cones that hit at once, cones that fade |
| `barriers_stand_as_long` | How long they stand |
| `grenades_and_mines_do_the_same` | Throw, bounce, first touch, timers, lamps, who sets off a mine, disarming, grenades in pockets |
| `they_stick_and_fall_off_the_same` | How things lie in what they hit, how they move with it, and how they fall off |
| `they_wobble_the_same` | The angle of an arrow after the hit |
| `shots_become_the_same_projectiles` | 4,000 launches of all kinds, with weapons, spells, bows, pellets, tracers, mines on walls |
| `many_move_in_the_same_order` | Lists of up to a hundred at once, with the limit for arrows |

There are 2,000 flights of each kind in debug and 20,000 in release. The tests pass in any order and each alone.

**How exact:** bit for bit for everything that flies or falls by itself. Where the original uses a fast sine or a table of square roots, there is a tolerance: 1e-3 for lines, 1e-4 for what turns towards a target, 2 % for a bounce, 2e-3 for how a model is turned. If a line meets or misses a wall by less than 2e-5 of its way, the last bits decide, and the test ends that flight; it fails if that happens to every fifth.

Tests in the crate need nothing: 8.

**Planted errors:** 40 different ones, one at a time. 37 were found at once. The other three:

- Two were about cones that hit at once: how long before the end their hits count, and that those of a faded cone count at once. Nothing ever got in the way of such a cone after its launch. Now some walls in the test only come while something flies, and both errors are found.
- A check that only the first touch of a grenade counts was there twice. One of them is gone, and grenades in the test touch more than one thing.

The test itself found a mistake that the reading did not: cones fade with their age, which decides when their hits count.

### What the game has to do without in the test

Havok, models, sounds, decals, the lists of threats and the effects of hits are stand-ins, which answer from the table or write down what they are told. Lengths have the same scale on both sides of Havok.

## Decisions

- **One struct with an enum for the kind** and not a trait: the set is closed, and most of the state is the same for all.
- **Events and not calls.** The original deals damage, makes explosions and plays sounds while it moves something. Here each event says all that is needed for it, in the same order.
- **Angles of a model** (`Projectile::rotation`) are those of the way that it flies, as in the original. `heading` and `pitch` are what it was aimed with, and pitch down a little too much while it falls.
- **Perks are plain values** in a shot or in who was hit, as people and perks do not exist yet.
- **No limit for walls that stop a cone.** The original has none either: a cone goes through walls, and only looks whether something is between its start and somebody.
- **A line of contacts is a new `Vec` for each step.** That is simple. If it is ever measured to be slow, `Moment` can lend one.

### Small differences that nobody sees

- Directions of lines are always 1 long, square roots are exact, and headings come from `f4_core::maths`.
- Two hits in one frame make an arrow stick once. The original does it twice.
- A missile whose numbers are not numbers any more ends. In the original it stays forever.
- A line ends at the edge of the world of physics in the original. Here that is up to whoever implements `Surroundings::line`.
- An arrow that hits something between the body of its shooter and the bow, in its first frame, points along that way.

## Rows for CHANGES.md

Found, and not changed yet:

| What | Why it stays for now |
|---|---|
| What is aimed at a point and does not fall points too far up or down: the original divides by `1 - z²` and not by its root (`Projectile::point_at`) | It shows if the target is far above or below, and missiles that go after a target may miss for it |
| What falls pitches down by the same angle whether it flies up or down, so it points too low after going up (`Projectile::fall`). Its model is not turned by that | Only what explodes gets these angles |
| Cones push all that they meet with their whole force, as the angle that should make it less at the edge is converted the wrong way round (`Projectile::sweep_away`) | Shouts would get weaker |
| The size of a cone is in meters where dust and water need units, so that there is less of both (`Projectile::raise_dust`) | How it looks with the right size was not seen |
| The power of a spell that flies counts twice, so that half the power is a quarter of the damage (`Projectile::launch`) | Magic that is charged would get stronger |
| People whom a cone reaches in a straight line get its spell but no hit of the weapon, and those behind something get the hit (`Projectile::meet_with_cone`) | It may be meant for cones with spells only |
| A chance below 0 makes a mine always notice the player (`Projectile::notice_somebody`) | No perk of the owner gives one |

## Ledger

`cargo xtask mark -`: 108 `ported`, 18 `generated` and 26 `dropped`, all in `game-ai`.

The marks, with tabs between the columns:

```text
ported	f4_gameplay::projectile::launch::Projectile::launch crates/f4-oracle/tests/projectiles/crowd.rs::shots_become_the_same_projectiles	0x140fa20c0 0x140fc3220 0x140fa2e60 0x140fa4350 0x140fa77b0 0x140fb6e90 0x140fb8880 0x140fc9bc0 0x140fd33f0
ported	f4_gameplay::projectile::list::Projectiles::launch crates/f4-oracle/tests/projectiles/crowd.rs::shots_become_the_same_projectiles	0x140fca260
ported	f4_gameplay::projectile::launch::Projectile::prepare crates/f4-oracle/tests/projectiles/crowd.rs::shots_become_the_same_projectiles	0x140fa2340 0x140fa2360 0x140fa25c0 0x140fce820 0x140fce850 0x140fa4ef0 0x140fa89a0 0x140fb80c0 0x140fc46c0 0x140fceb10
ported	f4_gameplay::projectile::launch::Projectile::prepare untested: when the trail shows comes with the model, which the tests do not load	0x140fa23e0
ported	f4_gameplay::projectile::Projectile::gravity crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fa2300 0x140fceec0
ported	f4_gameplay::projectile::Projectile::speed crates/f4-oracle/tests/projectiles/crowd.rs::shots_become_the_same_projectiles	0x140fce7d0
ported	f4_gameplay::projectile::flight::Projectile::fly crates/f4-oracle/tests/projectiles.rs::arrows_fly_and_hit_the_same	0x140fa2460
ported	f4_gameplay::projectile::flight::Projectile::fly crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fc3510
ported	f4_gameplay::projectile::contact::Projectile::handle_impacts crates/f4-oracle/tests/projectiles.rs::arrows_fly_and_hit_the_same	0x140fa2290
ported	f4_gameplay::projectile::contact::Projectile::handle_impacts crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fcc660
ported	f4_gameplay::projectile::contact::Projectile::handle_impacts untested: nothing in the tests goes into a barrier	0x140fa33c0
ported	f4_gameplay::projectile::contact::Projectile::decide_for_arrow crates/f4-oracle/tests/projectiles.rs::arrows_fly_and_hit_the_same	0x140fa2620
ported	f4_gameplay::projectile::Projectile::stand crates/f4-oracle/tests/projectiles.rs::barriers_stand_as_long	0x140fa3400
ported	f4_gameplay::projectile::contact::Projectile::ends_at_once crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fc43b0 0x140fd0c70
ported	f4_gameplay::projectile::contact::Projectile::ends_at_once crates/f4-oracle/tests/projectiles.rs::beams_hit_the_same	0x140fa55a0
ported	f4_gameplay::projectile::contact::Projectile::ends_at_once crates/f4-oracle/tests/projectiles.rs::cones_fly_and_push_the_same	0x140fa7f70
ported	f4_gameplay::projectile::contact::Projectile::ends_at_once untested: nothing in the tests goes into a barrier	0x140fa36a0
ported	f4_gameplay::projectile::Projectile::forget_impacts crates/f4-oracle/tests/projectiles.rs::flames_burn_the_same	0x140fa4060
ported	f4_gameplay::projectile::line::Projectile::shine crates/f4-oracle/tests/projectiles.rs::beams_hit_the_same	0x140fa4490
ported	f4_gameplay::projectile::line::Projectile::place_beam crates/f4-oracle/tests/projectiles.rs::beams_hit_the_same	0x140fa4e60
ported	f4_gameplay::projectile::launch::Projectile::feed crates/f4-oracle/tests/projectiles.rs::beams_hit_the_same	0x140fa4f60
ported	f4_gameplay::projectile::launch::Projectile::feed crates/f4-oracle/tests/projectiles.rs::flames_burn_the_same	0x140fb6f20
ported	f4_gameplay::projectile::contact::Projectile::hit_by_beam crates/f4-oracle/tests/projectiles.rs::beams_hit_the_same	0x140fa55b0
ported	f4_gameplay::projectile::line::Projectile::strike crates/f4-oracle/tests/projectiles.rs::beams_hit_the_same	0x140fa5280 0x140fcfaf0 0x140fd5350
ported	f4_gameplay::projectile::line::Projectile::strike crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fcf860
ported	f4_gameplay::projectile::cone::Projectile::widen crates/f4-oracle/tests/projectiles.rs::cones_fly_and_push_the_same	0x140fa7a20
ported	f4_gameplay::projectile::cone::Projectile::cone_reaches_hits crates/f4-oracle/tests/projectiles.rs::cones_fly_and_push_the_same	0x140fa7c00
ported	f4_gameplay::projectile::contact::Projectile::hit crates/f4-oracle/tests/projectiles.rs::cones_fly_and_push_the_same	0x140fa8070
ported	f4_gameplay::projectile::cone::Projectile::meet_with_cone crates/f4-oracle/tests/projectiles.rs::cones_fly_and_push_the_same	0x140fa80f0
ported	f4_gameplay::projectile::cone::Projectile::reaches_person untested: the lines go through physics, for which the tests only have an answer for each place	0x140fa8b20
ported	f4_gameplay::projectile::cone::Projectile::raise_dust crates/f4-oracle/tests/projectiles.rs::cones_fly_and_push_the_same	0x140fa9170
ported	f4_gameplay::projectile::Flames::angle_of_model untested: the numbers come from a model, and the tests have none	0x140fb6f60
ported	f4_gameplay::projectile::line::Projectile::burn crates/f4-oracle/tests/projectiles.rs::flames_burn_the_same	0x140fb7330
ported	f4_gameplay::projectile::line::Projectile::reach_out crates/f4-oracle/tests/projectiles.rs::flames_burn_the_same	0x140fb7850
ported	f4_gameplay::projectile::contact::Projectile::hit_by_flames crates/f4-oracle/tests/projectiles.rs::flames_burn_the_same	0x140fb7f30
ported	f4_gameplay::projectile::line::cone_edges crates/f4-oracle/tests/projectiles.rs::flames_burn_the_same	0x140fcecf0
ported	f4_gameplay::projectile::thrown::Projectile::throw crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb9b10 0x140fba040
ported	f4_gameplay::projectile::thrown::Projectile::roll crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb9010 0x140fcd350
ported	f4_gameplay::projectile::thrown::Projectile::bounce crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb9600
ported	f4_gameplay::projectile::fuse::Projectile::disarm crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb98b0 0x140fcebc0
ported	f4_gameplay::projectile::thrown::Projectile::touch untested: the tests begin with what it calls	0x140fb92b0 0x140fb94a0
ported	f4_gameplay::projectile::Design::is_mine crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb9950 0x140fcd560
ported	f4_gameplay::projectile::fuse::Projectile::set_off crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb9d90
ported	f4_gameplay::projectile::thrown::Projectile::hit_by_grenade crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fb9e50
ported	f4_gameplay::projectile::flight::Projectile::finish_flight crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fc4110
ported	f4_gameplay::projectile::contact::Projectile::goes_on crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fc43e0 0x140fd0ca0
ported	f4_gameplay::projectile::contact::Projectile::hit_by_missile crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fc4410
ported	f4_gameplay::projectile::flight::Projectile::rotation crates/f4-oracle/tests/projectiles/hits.rs::they_stick_and_fall_off_the_same	0x140fa23b0 0x140fc4910 0x140fd53b0
ported	f4_gameplay::projectile::flight::Projectile::drop_off crates/f4-oracle/tests/projectiles/hits.rs::they_stick_and_fall_off_the_same	0x140fc4b80
ported	f4_gameplay::projectile::flight::Projectile::stick crates/f4-oracle/tests/projectiles/hits.rs::they_stick_and_fall_off_the_same	0x140fc5870
ported	f4_gameplay::projectile::flight::Projectile::turn_like crates/f4-oracle/tests/projectiles/hits.rs::they_stick_and_fall_off_the_same	0x140fce290
ported	f4_gameplay::projectile::flight::Wobble::angle crates/f4-oracle/tests/projectiles/hits.rs::they_wobble_the_same	0x140fc8ed0
ported	f4_gameplay::projectile::launch::Projectile::is_fed_by crates/f4-oracle/tests/projectiles/crowd.rs::shots_become_the_same_projectiles	0x140fc8aa0
ported	f4_gameplay::projectile::list::Projectiles::update crates/f4-oracle/tests/projectiles/crowd.rs::many_move_in_the_same_order	0x140fc9330 0x140fc92f0 0x140fa23c0 0x140fd0c80
ported	f4_gameplay::projectile::list::Projectiles::launch crates/f4-oracle/tests/projectiles/crowd.rs::many_move_in_the_same_order	0x140fc91f0
ported	f4_gameplay::projectile::list::Projectiles::clean_up untested: it only takes away everything	0x140fc9740
ported	f4_gameplay::projectile::list::Projectiles::get untested: a lookup by key	0x140fddd10
ported	f4_gameplay::projectile::Projectile::end untested: the tests note the calls, and set the same flags	0x140fcb600
ported	f4_gameplay::projectile::Projectile::update crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fcc3b0
ported	f4_gameplay::projectile::contact::Projectile::distance_of crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fce320
ported	f4_gameplay::projectile::fuse::Mines::notices crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fcf690
ported	f4_gameplay::projectile::fuse::Projectile::check_explosion crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fd64d0
ported	f4_gameplay::projectile::fuse::Projectile::notice_somebody crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fd6c90
ported	f4_gameplay::projectile::flight::Projectile::move_between crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd25a0 0x140fd2690 0x140fd08f0
ported	f4_gameplay::projectile::flight::Projectile::advance crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd24e0
ported	f4_gameplay::projectile::flight::Projectile::fall crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd0ac0
ported	f4_gameplay::projectile::Projectile::set_pitch crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd0a80
ported	f4_gameplay::projectile::Projectile::reset_velocity crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd0d40
ported	f4_gameplay::projectile::flight::Projectile::point_at crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd2d70
ported	f4_gameplay::projectile::contact::Projectile::counts crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd3be0
ported	f4_gameplay::projectile::contact::Projectile::add_impact crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd3e90
ported	f4_gameplay::projectile::contact::Projectile::meet crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd4370
ported	f4_gameplay::projectile::contact::trigger crates/f4-oracle/tests/projectiles.rs::missiles_fly_and_hit_the_same	0x140fd5070
ported	f4_gameplay::projectile::contact::Projectile::cast_at untested: nothing that flies in the tests carries a spell	0x140fd4ad0
generated		0x140fc8210 0x140fc8320 0x140fc8fa0 0x140fc9120 0x140fdb070 0x140fdb440 0x140fdb5a0 0x140fdb900 0x140fdbc70 0x140fdbd10 0x140fdbe40 0x140fdd0d0 0x140fddc50 0x140fdf0f0
generated		0x142be8d30 0x142be8d90 0x142be8df0 0x142be8e50
dropped	it does nothing	0x140fa3fa0 0x140fc43a0 0x140fcb6c0 0x140fcbe90 0x140fcc270 0x140fcebb0 0x140fd33e0 0x140fd3a10 0x140fd5200
dropped	the kinds are told apart by an enum	0x140fa3fb0 0x140fa4ee0 0x140fb70b0 0x140fb8fd0 0x140fc3490 0x140fca200 0x140fca210 0x140fca220 0x140fca230 0x140fca240 0x140fca250 0x140fcc100 0x140fcc110
dropped	only reads or writes a field	0x140fce280 0x140fce8e0 0x140fd0a70 0x140fd0d10
```

192 rows of the two slices are still `todo`:

| What | Functions | Needs |
|---|---|---|
| Saving and loading, with the empty ones that are made for it. `f4_save::projectile` has the format of most, but nothing makes a `Projectile` of it yet | 41, such as 0x140fcd580, 0x140fcdaa0, 0x140fc8380 | Saved games with references |
| The flash of a weapon | 11, such as 0x140fc7460, 0x140fc6ef0, 0x140fc7320 | Models and light |
| Aim, and where the weapon is | 12, such as 0x140fcada0, 0x140fd55f0, 0x140fd2b20 | The weapon (slices 18 and 40), V.A.T.S. |
| Bodies, shapes, layers and materials of physics | 39, such as 0x140fda430, 0x140fcba30, 0x140fcf230 | Physics |
| Damage, spells, and who is to blame | 20, such as 0x140fd7090, 0x140fd4e00, 0x140fd7af0 | Hits (slice 54), magic |
| What lies around afterwards or lies in a pocket | 4, such as 0x140fd3680, 0x140fcab40, 0x140fdbeb0, 0x140fd3a20 | Items in the world |
| Marks and sounds | 9, such as 0x140fd1030, 0x140fd58a0, 0x140fda240 | Decals, sound |
| Models: loading, light, parts of beams, limbs on arrows, wobbling, and the jobs for all that | 56, such as 0x140fc5160, 0x140fc9df0, 0x140fd2ff0 | Scene and models |

## Not tested

- **Spells that fly.** The launch with one is compared, but no flight carries one: that `Event::Cast` comes in the right places was only read. The same goes for explosions that come from a spell with an area.
- **The ricochet off somebody with the perk for it**, and its chance.
- **What goes into a barrier.** Only how long it stands is compared.
- **Who found an arrow** (`Flight::is_recovered`), and what belongs to V.A.T.S.: the slower time, and the camera that follows a shot.
- **Real walls and models.** The layer, the shape and the material of what is hit come from the table.
- `Projectiles::clean_up`, and what `Surroundings::is_outside` does to mines.
- The flag that marks a limb as taken along: `Event::Impales` comes at the right time, but putting the limb on the arrow is not done.

## Slices that should follow

1. **Shots of a weapon**: aim and spread (`Projectile::SetOriginAndDirection`, `AimProjectile`, `GetFireNodePos`, `GetRotation`), one `Shot` for each pellet. With slices 18 and 40.
2. **`Surroundings` with the real physics**, and the references that bodies belong to. Then a whole flight in a real room.
3. **Hits and explosions** (slice 54), which take `Event::Hit` and `Event::Exploded`.
4. **Models**: loading, what sticks in people, the limb on an arrow, wobbling, trails, beams of the right length, the flash of a weapon.
5. **Saving and loading** of what flies: between `Projectile` and `f4_save::projectile::ChangedProjectile`.
