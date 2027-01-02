# 2-projectile-kinds: what each kind of projectile does beyond its flight (slice 53)

It began at `claude/2-train14`. No new dependency. Shared types are not changed.

Changed outside of the files of the brief: `crates/f4-oracle/tests/projectiles/ours.rs`, because `Event`, `Material` and `Surroundings` have more parts now. Its tests are as strict as before.

## What is there

| Module of `f4_gameplay::projectile` | What it does |
|---|---|
| `saved` | `Projectile::saved` and `load`: between a projectile and `f4_save::projectile::{Flight, FlightKind}`. The trait `Known` answers what only the world knows: numbers of references, materials, and which body of a model one is |
| `stuck` | `resume` after a save was loaded, `come_to_rest`, limbs that are pinned (`Pins`, `Pinned`), how the model of an arrow wobbles (`Wobble::turn`), and what was shot and can be picked up (`cargo`) |
| `beam` | `Drawn`: where the model of a beam is and how far it is stretched. Beams that stay on turn with their shooter until the next answer comes. `passing_sound`: where the sound comes from of a line that goes by |
| `flash` | `Flash` and `Flashes`: when the flash of a weapon is seen, its particles, its light, and where it is |
| `barrier` | `Barriers::pieces`: the copies of one model that make a wall |

New events: `Started` (with light and flash), `Sounded`, `Silenced`, `Poisoned`, `Left`, `Fixed`. They come in the order of the original. `Projectiles::launch` leaves those of the launch in `moment.events`, and whoever calls it has to take them out before `update`.

`State` has 64 bits now. All bits of a save are known by name: the table is `BITS` in `saved.rs`.

### What they need from others

| What | Who has it |
|---|---|
| `Known` | The world, models and physics |
| `Surroundings::stance`: where a shooter stands and looks. Without an answer, beams that stay on do not turn with them | People |
| `Material::mark_widths` and `result`, from the impact of the weapon or spell for a material | `impact` |
| `FiredWith`: weapon, its stack, ammunition, place in the hands, spell, poison, and the number of whom to blame | The weapon |
| `Shot::cargo`: junk is taken from the weapon's own container and kept aside. `Event::Left` puts it down | Inventory |
| `Projectile::hold_model` and `Flames::angle`, once the model is there, also after loading | Models |
| `Flash::update` wants seconds that V.A.T.S. does not slow down | The frame |
| Where a spell starts: the original moves it to the hand of its caster as soon as the model is there. `Shot::origin` has to be that place | Casters |
| A dead or unconscious shooter has no flash, although `Started` says that the weapon flashes | People |

## Proof

`crates/f4-oracle/tests/projectile_kinds.rs`, 11 tests, with the profiles `exe`, `plugins` and `saves`. 13 seconds in debug, and 47 in release.

| Test | What it compares |
|---|---|
| `lives::they_live_and_are_saved_the_same` | Each of the owner's records, 15 times in debug and 150 in release, and some made into arrows, cones and walls, as the owner has no walls. The game's own `Do3DLoaded` starts them, and they fly up to 300 frames among walls, things and people. In each frame: the same requests to light, sound, flash, marks, explosions, poison and physics in the same order, and **the same bytes in a save**. Once in its life, each is saved, loaded by both sides, and goes on |
| `saves::what_flies_in_saves_stays_the_same` | What flew when the owner saved: one grenade |
| `flashes::*` | 300 flashes over 200 frames, and 10,000 places, also in the player's own view |
| `looks::*` | Stretched beams and their spheres, how models are held, when a model points at the target, wobbling, pieces of walls with the game's own nodes, and limbs on arrows |

**How exact:** saves are the same bit for bit for all that flies or falls without a target. Lines have a tolerance of 1e-3, and targets one of 1e-4, as the original uses fast sines and a table of square roots. Lines that meet or miss a wall by less than 2e-5 of their way end the comparison: 1 of 3,585.

The comparison of saves found six things that the reading did not: poison, `REACHED_TARGET`, the side of a surface that only lines note, the length of a line in its direction, that a shield's bounce is saved with the hit, and that the sound of a line that goes by comes from the nearest place.

**Planted errors:** 42, one at a time: bits and starting values in saves, rotations, what loading forgets, where flashes, beams, limbs and walls go, and each new event. 41 were found at once. The other one, that a bounce off a shield is saved with the hit, was missed because nobody in the test had a shield. Now they do, and it is found.

## Not tested

- **`stay_in_hit` with a model in physics**: after loading, arrows stick or lie there again. Only a unit test does that, without a body.
- **Bodies in `Known`**: nothing in the test has a model to count them in. That they are counted from 0, and parents before children, was read from the machine code.
- **Spells that fly**, as before: no flight carries one. So `spell`, `casting_source`, `DUAL_CAST` and the explosion of a spell were not compared in saves, and neither were the bits for V.A.T.S., pockets, disarming and a fight.
- Beams that stay on were not loaded: see below.
- Nothing was seen or heard, as nothing is drawn or played.

## Decisions

- **Loading has two steps**, as in the original: `load` gives one that waits (`State::WAITS_FOR_MODEL`), and `resume` lets it go on once its model is there.
- **Kept, as saves are locked:** after loading, a hit counts a second time, a shot flies on with its full speed in the direction that it points in, and the time until it explodes begins anew unless it waits for somebody.
- **How long a flash lasts** comes from the first shot of a weapon, also if it fires something else later. That is the original's behavior.
- Who is in a wall made by a spell is not noted. The original has a list for it and code for who leaves, but nothing ever adds to the list.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A beam that stays on, after a save was loaded | Does not look for what is in its way any more until it ends | Goes on | Who saves while such a beam shines | None: the game does not do it |
| The side of a surface that was hit, in saves | Random for the ground, as it is never set | "Front" | Nobody: nothing was found that reads it | `they_live_and_are_saved_the_same` |
| Walls with the setting `fMagicBarrierSpacing` at 0 | The game hangs | One piece | Mods with that setting | `walls_grow_to_both_sides` |

## Ledger

`cargo xtask mark -` with these lines, tabs between the columns:

```text
ported	f4_gameplay::projectile::saved::Projectile::saved crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fcd580 0x140fc46f0
ported	f4_gameplay::projectile::saved::Impact::saved crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fc8380
ported	f4_gameplay::projectile::saved::Projectile::load crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fcdaa0 0x140fc47c0 0x140fcdf70 0x140fb9a60 0x140fa34e0 0x140fa57f0 0x140fa7ec0 0x140fb8280
ported	f4_gameplay::projectile::saved::Known::body_at untested: whoever knows the models answers it, and nothing in the test has one	0x140fc8800 0x140fdc670 0x140fda970
ported	f4_gameplay::projectile::saved::Known::place_of_body untested: whoever knows the models answers it, and nothing in the test has one	0x140fdc830
ported	f4_gameplay::projectile::stuck::Projectile::resume crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fc4840
ported	f4_gameplay::projectile::stuck::Projectile::stay_in_hit untested: only a unit test, as it needs a model in physics that the game has nowhere here	0x140fc4a80
ported	f4_gameplay::projectile::launch::Projectile::launch crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fd2ff0 0x140fce9a0 0x140fd60b0 0x140fc7b50
ported	f4_gameplay::projectile::launch::Projectile::prepare untested: it only sets what the test of grenades in pockets begins with	0x140fcab40
ported	f4_gameplay::projectile::launch::Projectile::makes_sound crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fd99c0
ported	f4_gameplay::projectile::Projectile::update crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fa24d0 0x140fce990
ported	f4_gameplay::projectile::thrown::Projectile::enter_physics crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fb8d80 0x140fba2f0
ported	f4_gameplay::projectile::thrown::Projectile::throw crates/f4-oracle/tests/projectiles/thrown.rs::grenades_and_mines_do_the_same	0x140fd5210
ported	f4_gameplay::projectile::stuck::Projectile::come_to_rest crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fb9580
ported	f4_gameplay::projectile::stuck::Projectile::leave_cargo crates/f4-oracle/tests/projectile_kinds/lives.rs::they_live_and_are_saved_the_same	0x140fd3a20
ported	f4_gameplay::projectile::stuck::Pins::pin crates/f4-oracle/tests/projectile_kinds/looks.rs::limbs_are_pinned_the_same	0x140fc5160
ported	f4_gameplay::projectile::stuck::Wobble::turn crates/f4-oracle/tests/projectile_kinds/looks.rs::arrows_wobble_the_same	0x140fc8c20
ported	f4_gameplay::projectile::barrier::Barriers::pieces crates/f4-oracle/tests/projectile_kinds/looks.rs::walls_have_the_same_pieces	0x140fa3000
ported	f4_gameplay::projectile::beam::stretched crates/f4-oracle/tests/projectile_kinds/looks.rs::beams_are_stretched_the_same	0x140fa5a80
ported	f4_gameplay::projectile::beam::stretched_bound crates/f4-oracle/tests/projectile_kinds/looks.rs::bounds_of_beams_are_the_same	0x140fa5c00 0x140fa6110
ported	f4_gameplay::projectile::beam::Projectile::hold_model crates/f4-oracle/tests/projectile_kinds/looks.rs::beams_hold_their_models_the_same	0x140fa4fe0
ported	f4_gameplay::projectile::beam::Projectile::points_at_target crates/f4-oracle/tests/projectile_kinds/looks.rs::cameras_turn_the_same_models	0x140fa5700 0x140fb80e0 0x140fd7840
ported	f4_gameplay::projectile::beam::Drawn::transform untested: it divides two lengths, and what it does with the result is compared	0x140fa4e80 0x140fa5810 0x140fa5860
ported	f4_gameplay::projectile::Flames::angle_of_model untested: the numbers come from a model, and the tests have none	0x140fb70c0
ported	f4_gameplay::projectile::flash::Flash::new crates/f4-oracle/tests/projectile_kinds/flashes.rs::flashes_go_on_and_off_the_same	0x140fc6ef0 0x140fc7270
ported	f4_gameplay::projectile::flash::Flash::fire crates/f4-oracle/tests/projectile_kinds/flashes.rs::flashes_go_on_and_off_the_same	0x140fc7920
ported	f4_gameplay::projectile::flash::Flash::update crates/f4-oracle/tests/projectile_kinds/flashes.rs::flashes_go_on_and_off_the_same	0x140fc7320 0x140fc7a30
ported	f4_gameplay::projectile::flash::place crates/f4-oracle/tests/projectile_kinds/flashes.rs::flashes_are_in_the_same_place	0x140fc7460
generated		0x140fa2030 0x140fa2db0 0x140fa4220 0x140fa7700 0x140fb6e00 0x140fb8760 0x140fc3130 0x140fc99a0 0x140fa7890 0x140fa64e0 0x140fce8b0 0x140fce860
dropped	nothing in the original ever notes who is in a wall, so that its list is always empty	0x140fa2f20 0x140fa3560
dropped	it only goes on to what all references do	0x140fa34d0 0x140fa57e0 0x140fa7eb0 0x140fb8270 0x140fb9a50 0x140fc4830 0x140fb9b00 0x140fcd570
dropped	it does nothing but say no	0x140fcc120 0x140fcc130
dropped	loading makes a new projectile, so nothing has to be set back	0x140fa34f0 0x140fa5800 0x140fa7ed0 0x140fb8290 0x140fb9aa0 0x140fce030 0x140fc4880
dropped	it looks up the effect of a spell, which is looked up here whenever it is needed	0x140fcdf10
```

Rows of the slice that stay `todo`:

- **Models and their files**: 0x140fcbf00, 0x140fcc010, 0x140fcb850, 0x140fcb6d0, 0x140fcc280, 0x140fd7850, 0x140fd75f0, 0x140fd76b0, 0x140fd7790, 0x140fd7ad0, 0x140fa5210, 0x140fa4f90, 0x140fa4fb0, 0x140fa61e0, 0x140fa62b0, 0x140fcf5a0, 0x140fceb40, 0x140fb8fe0, 0x140fa79b0, 0x140fc34a0, 0x140fcd4a0 and what belongs to them. Also 0x140fd3b20, the power of a shot as a number for the model's animation.
- **Physics**: shapes, layers, groups, 0x140fc4930, 0x140fcba30, 0x140fc4320, 0x140fa3310, 0x140fa7f80, 0x140fa8f40.
- **Aim and where the weapon is**: 0x140fcada0, 0x140fd55f0, 0x140fd2b20, 0x140fd0e20, 0x140fd0f10, 0x140fd7090.
- **Hits, marks, blame**: 0x140fd1030, 0x140fd58a0, 0x140fd6170, 0x140fce5e0, 0x140fd2f30, 0x140fd4e00. They belong to slice 54.
- **Endings that let go of something**: 0x140fa21d0 (brewed poison), 0x140fb8cb0 and 0x140fb9270 (marks of a grenade), 0x140fc33a0 (the pinned limb), 0x140fc9df0, 0x140fc7180 (the flash).
- 0x140fd3680: junk out of the weapon's container. 0x140fb9db0: the player's list of mines that are spells.

## Slices that should follow

1. **Joining**: `Surroundings` and `Known` with the real world, physics and models. Then a shot in a real room, and a save with arrows in a wall that the original loads.
2. **Drawing**: `Drawn`, `Flashes`, `Pinned`, `Wobble::turn` and `Barriers::pieces` in the scene, with lights.
3. **Spells that fly**, with casters: the place where they start, and their explosions.
