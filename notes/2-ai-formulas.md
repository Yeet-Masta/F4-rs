# 2-ai-formulas: numbers of combat

Slice 6 of `notes/2-ai-map.md`. No crate from outside is new. **`f4-ai` now uses `f4-core` and `f4-forms`, and `f4-oracle` uses `f4-ai`**: three lines in `Cargo.toml` files that are not in the brief, as this is the first code in the crate. Other slices of the AI need the same lines, so a conflict there is solved by keeping one of them.

## What is there

`f4_ai::combat::formulas`: how long fighters wait, how far they go, and how likely they do something. 119 functions of the original, in ten modules by topic:

| Module | Answers |
|---|---|
| `temper` | How boldly and how carefully somebody fights, and how much those hold back who attack the player together |
| `close` | Advance, fall back, circle, flank, distract, charge |
| `cover` | Where cover may be, how long to hide and to attack, blind fire, moving on |
| `flight` | Orbit, dive, hover, attack from the ground or a perch |
| `casting` | Spells that work at once or for as long as they are cast, healing |
| `melee` | Attack, choose an attack, block, parry, bash |
| `ranged` | Boldness near the enemy, bows, throwing, strafing, crouching |
| `ranges` | At which distance to shoot, how far away a target will be, how far to go for another weapon |
| `guns` | Recoil, accuracy, time between shots, bursts, pauses between them, time until a gun has to be loaded |
| `threats` | Avoid, dodge, evade, begin to search, look again where the target is |

All formulas are methods of the settings that they use (333 `GMST` settings). They get the part of the `CombatStyle` that they need, a `Temper`, and plain numbers or a small struct with names.

## Proof

`crates/f4-oracle/tests/ai_formulas/` (profiles `exe` and `plugins`; `pdb` was only used for reading). It is a folder with `main.rs` and not one file, as the made-up fighters alone are 850 lines. All results agree with the game **bit for bit**, and each test also checks that as many random numbers were used.

- Ten tests, one for each module, with 10,000 cases each: made-up styles, fighters, weapons and settings. Once with 100,000 cases each in release.
- `every_style_of_the_owner`: all 143 combat styles, each in 60 scenes with all formulas, 20 of them with the game's own settings.
- 24 tests in `f4-ai` have values worked out by hand and need no game.

The game's formulas run as they are. What they ask about an actor (width, reach, whether somebody blocks, and so on: 42 functions) is answered by the scene. So **these 42 functions are not ported and not tested here**; whoever calls the formulas has to fill in the values. The fields of `Answers` in `scene.rs` and the calls in the tests show which value comes from which function.

**Planted errors:** 181, each on its own: 180 in two batches, chosen at random among 497 changes of an operator, a number, a setting or a value, and one by hand. At first 7 were missed, all at the exact limit of a comparison. The scenes now also have such limits, and find three of them (speed, rate of fire, loss of health).
Three others change nothing: a factor of 1 to any power is 1, a mix of two equal numbers is that number, and a distance of 0 is less than any range. **One is still missed**: `>=` for `>` where `Advance::range` compares the two reaches. There the machine code was read: it is `>`.

## Decisions

- **`Temper` is worked out once** (`Restraint::temper`) and given to the others. The original works it out again in each formula.
- **Shots to hit and to suppress are one function** with a `Purpose`. The original has two copies with other settings.
- **`Gunfire` holds four groups of settings**, as the time until loading needs all of them, and they share which recoil counts as much.
- **Nothing stands for "not in a fight"** (`Option`) where the original then has another result. The functions for optimal ranges and for cover need a fight: without one, the original leaves the range as the caller had it, and here there is no such call. Two others give 0 without a fight (`NeededRange`, `CoverUse::attack_stop_chance`); for the first that is up to the caller.
- **If both limits of a range are the same and the value too**, the part between them is 0 / 0. The original takes 0 then, and so does `stretch`.
- **One factor is the original's own**: 57.295776 degrees for a radian in `Circling::angle`, where Rust has the next greater number.
- Seven rows are numbers of the style that nothing works out (such as `CalcSideswipeProbability`). Their path is the struct with the field, as there is no function.

What may surprise, and is kept:

- `CalcMinimumRange` takes the *greatest* distance that the target will have soon for somebody who cannot move.
- `fCombatBlockChanceMin` and `Max` are both 0, so `Blocking::chance` is 0 unless a mod changes them.
- For some settings `Min` belongs to the bold, for others to the careful. The fields are named by whom they are for.

## Not tested

- Undefined and infinite numbers as input.
- `powf` comes from Rust in the test process, also for the game: the last bit of `Restraint::part_left` may differ from Microsoft's.
- Nothing uses the formulas yet, so nobody has seen anybody fight with them.

## Rows for CHANGES.md

None.

## Ledger

121 rows: 119 `ported`, and 2 `dropped` (0x141240f30 and 0x141240f90: no call, jump or address in the program leads to them, and their code is inlined in 0x141241030). Marked with `cargo xtask mark -`, in lines like these:

```text
ported	f4_ai::combat::formulas::close::Advance::range crates/f4-oracle/tests/ai_formulas/main.rs::moving_close_to_the_enemy	0x14123c080
dropped	nothing calls it: its code is inlined in 0x141241030	0x141240f30 0x141240f90
```

The map counts 119 rows for the original files of this slice; there were 121 in all variants of them. No row of another slice was touched, and none is missing.

## Slices that should follow

- 33, 35 and 37 (the frame of a fight, groups, and who takes which place around a target) give the times, distances and visibility that the formulas take.
- 39 (choose a weapon) fills `Gun`, `Reach` and `Recoil`. `TESObjectWEAP::GetShotsPerSecond` (0x14034d0b0) is a formula of its own and belongs there.
- 46 to 51 (the behavior tree) call the formulas.
