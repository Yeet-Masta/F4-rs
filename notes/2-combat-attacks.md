# 2-combat-attacks: what people in a fight do with their hands (slice 46)

No new dependency. Two small functions are new in a shared file, `combat/tree.rs`; see "Shared files".

The code is `crates/f4-ai/src/combat/attacks.rs` with its folder. The test is `crates/f4-oracle/tests/combat_attacks/`, and runs with `--test combat_attacks`. 20 tests in the crate need no game files.

## What is there

The trees for guns, bows, grenades, throwing, blows, blocking, equipping and fights far from the player were there as shapes. Now their tasks do something.

| Type | What |
|---|---|
| `Task` | What a tree lets somebody do. It has what `tree::Mind` asks for: `enter`, `update`, `exit`, `hear`, `load`, and the same for contexts |
| `Question` | What a tree asks: `test`, `choice` or `amount` |
| `Memory` | What a task remembers. A `Mind` with tasks of several slices wraps it, and says with `Remembers` where it is |
| `Rules` | All settings of it. It is a group of settings itself |
| `Combatant` | The trait by which attacks ask about the fighter and the world, and let them do things |
| `Archive` | The trait by which saves name aims, ways, items and objects |

`Task::from_words` and `Question::from_words` find them by the words of `tree::outline`. What they do not know belongs to another slice. `crates/f4-oracle/tests/combat_attacks/ours.rs` has a whole `Mind` with them, in some 80 lines.

| Module | What |
|---|---|
| `hands` | What belongs into which hand, and taking it |
| `guns` | Single shots, bursts, charged shots, covering fire, sights, shooting at barrels, loading where one stands or out of sight |
| `bows` | Drawing, holding, letting go, lowering |
| `throws` | Grenades at the target, at its hiding place, at several targets and to cover others; thrown weapons |
| `strikes` | Which blow is chosen, and whether it would hit; charges, blows that go on, special ones, blows at somebody else |
| `blocks` | Blocking a blow, somebody near, or something dangerous; parrying; striking with the shield |
| `afar` | Fights that nobody sees |
| `save` | All of it in saves |

## What `Combatant` needs from others

Nothing makes a `Combatant` of an actor yet. Much of it is there already, and its documentation names the function.

| What | Who has it |
|---|---|
| Target, state, boards, aims, lines to say | `Fighter` of `combat::controller` and `Aims` of `combat::aim` |
| `item_for`, `can_equip`, `note_equipped`, `ranges`, `item` | `Weapons` of `combat::weapons` |
| `temper`, `attacker`, `guard`, `striker` and the other numbers for formulas | Whoever makes a fighter of an actor (45) |
| `take`, `lay_down`, `ready_spell`, `draw`, `held_in`, bullets, states of attacks and of guns | Equipment and actors |
| `act`, `strike`, `seconds_until`, `strike_clips`, `shuffle` | Animation |
| `will_be_struck`, `hurt_target`, `strikes_toward` and who reaches whom | Hits |
| Ways, `straight_goal`, `may_be_at`, `can_go_straight` | Movement in fights (48, 49) |
| `cover_call`, `cover_score`, `offer_cover`, `begin_cover` | Covering fire of the group (47) |

## Shared files

- `combat.rs`: one line for the module.
- `combat/tree.rs`: `Here::pause` and `Here::forget_failure`. Contexts can only say whether they hold, but that of blocking pauses its thread if somebody cannot block. And who blocks forgets that a blow with the shield failed.

## Proof

Two tests, C1. They need the profile `exe`; `built.rs` of `combat_tree`, which proves the shapes of the trees, needs nothing more.

| Test | What it compares |
|---|---|
| `both_do_the_same_in_the_same_fights` | 2,000 made-up fights of up to 60 frames, half of them with other settings than the game's. The game's own machine walks through the game's own trees, which it builds itself, and ours through ours. After each event and each frame both have done the same things in the same order, asked about the same places, drawn as many random numbers, kept the same moments in mind, and have the same aims with the same flags, ranks, ranges and targets. Their saves are the same byte for byte. Now and then both go on from a save, or start anew |
| `moments_have_the_names_of_the_game` | The names of the two moments that others can look up |

The game's functions run for everything in the slice. What is about the rest of the world comes from stand-ins for some 170 functions, which answer from a made-up scene, as our `Combatant` does. Formulas give the same numbers on both sides there, because they have tests of their own.

The fights reach every branch of the code but those that only broken saves, or trees that do not exist, would take, and one: a new danger that comes in the moment in which somebody would stop to block. A test in the crate has that.

### Planted errors

62 mistakes, one at a time, in every module. `both_do_the_same_in_the_same_fights` finds all of them, most within 50 fights. Some examples:

| Mistake | First found in fight |
|---|---|
| A bow is lowered in the states that the decompiled text names | 15 |
| Charging a gun plays animation 17 | 6 |
| Somebody with a gun before their eyes looks at it again only after the interval, and not when the target changes | 0 |
| The two aims of a gun go in the other order | 0 |
| A grenade does not note when it was thrown | 8 |
| The group's pause between grenades is not the shorter one | 130 |
| A blow that would come after that of the target can be chosen | 10 |
| What is left after a choice keeps its order | 23 |
| The player is foreseen as far as anybody else | 11 |
| Who blocks looks for attacks at the start | 2 |
| Somebody who strikes with the shield counts as somebody who can stop to block | 115 |
| The speed below which a target goes away has the wrong sign | 607 |
| The legs are not given back after hiding | 14 |
| The rest of each blow is not read from a save | 4 |

Four were missed at first: that the target changes in the middle of a fight, that a gun is exactly full, and both about the legs. So targets now change by themselves, guns are often full, and in some fights something else uses the legs.

## Decisions

- **The trees of other slices only wait in the test.** So it shows what these tasks do, and not how they share a fighter with those for movement. In some fights a made-up tree uses the legs, as loading a gun out of sight takes them away from others.
- **`Combatant` is one large trait.** Each method is one question of the original. Several small traits would only have cut the same list into pieces, as most tasks need something of everything.
- **Who charges at a target strikes at the end with the attack that they began.** The original asks the actor which attack they make, which is the same one.
- **Saves name the attack that goes on by its event**, and so does `Striking`.

## Found in the original, and kept

- **Who blocks never strikes with the shield or gun before a save is loaded.** The context for blows finds out at its start which attacks somebody has. That for blocking is built on it, but has a start of its own that does not. Only loading looks for the attacks there. So in the original people bash only if the game was loaded while they held what they block with. With attacks found at the start, everybody with a shield would strike with it, and fights would become harder. That is for the owner to decide: it is one line in `StrikeContext::new`.
- **A bow that is about to let go is not lowered** by somebody who stops to shoot, but one for which an arrow is only being taken is.
- **The factor for the player counts for anybody who strikes at them**, also if they fight somebody else.

## What the decompiled text gets wrong

- States of attacks with a bow have names there that are one too high: `LowerBow` asks for 8 to 10.
- `GunFireCharge` plays animation 18 and not 17.
- `CheckTargetEngaged` asks how the fighter wants to stand, and not how their body does.
- `StartAttack` and `CheckAttack` test the number at 0x14 of the data of an attack for blows to the side. The text calls it the strike angle, but it is that of the attack.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| The greatest random number is drawn for which attack somebody chooses | Takes an attack from before the start of the list, which may be anything | Takes the last one | Nobody: once in some billion attacks | none |
| A mod has a slot that is made of itself, and an attack needs it | Never comes to an end | Looks at 16 levels | Nobody who can play the original with it | none |

## For those who own the types

**What a `Mind` saves cannot name things.** `Mind::save` gets the mind as `&self`, and `Machine::save_sized` writes each thread twice, once for its length. But `Saved` gives a thing its number when it is written first. So neither works with it as it is. `Archive` leaves open how it is solved: either `&mut Saved` goes through `Machine::save`, and the length is put in afterwards, or a copy of it is made for the first time, as in `board/save.rs`. Somebody who joins the trees with a fighter has to do it.

`save_object` and `load_object` of `combat::weapons` are private. `Archive` needs them.

## Not done or not tested

- Nobody is a `Combatant` in the game yet, so nobody shoots.
- `0x14088d520`, whether the body of somebody is in cover, stays `todo`. It only reads the state of an actor, which `Combatant::is_in_cover` asks for.
- If the setting for a grenade at a group says that no other target is needed, the original still looks whether it reaches the first one, and does nothing with the answer. We do not look.
- Numbers of places that are asked about may differ by a thousandth in the test, as the original adds in another order here and there. What follows from them is the same.
- Broken data in saves: it gives errors, but no test has such data.

## Slices that should follow

- The one that makes a fighter of an actor (45) has to implement `Combatant`, and join the `Mind`s of the slices.
- Covering fire (47) makes the calls that grenades answer.

## Ledger

215 rows: 212 of the 213 of slice 46, and three that the note of `2-ai-tree` left for it. `W` stands for `crates/f4-oracle/tests/combat_attacks/walk.rs::both_do_the_same_in_the_same_fights`, `K` for `moments_have_the_names_of_the_game` beside it, and `B` for `crates/f4-oracle/tests/combat_tree/built.rs::trees_are_those_that_the_game_builds`. Each line is one for `cargo xtask mark -`, with tabs for ` | `.

```text
ported | f4_ai::combat::attacks::guns::GunContext::new W | 0x14088e450 0x140894210
ported | f4_ai::combat::attacks::guns::GunContext::update W | 0x14088e990
ported | f4_ai::combat::attacks::guns::GunContext::exit W | 0x14088eee0 0x140895e80
ported | f4_ai::combat::attacks::guns::GunContext::fire W | 0x14088efe0
ported | f4_ai::combat::attacks::guns::GunContext::wanted_hold W | 0x14088f050
ported | f4_ai::combat::attacks::guns::GunContext::start_firing W | 0x14088f360
ported | f4_ai::combat::attacks::guns::GunContext::stop_firing W | 0x14088f500
ported | f4_ai::combat::attacks::guns::ChargedShot::enter W | 0x14088f600 0x1408911b0
ported | f4_ai::combat::attacks::guns::GunContext::has_bullets W | 0x14088f6e0
ported | f4_ai::combat::attacks::guns::GunContext::sees_enough W | 0x14088f7e0
ported | f4_ai::combat::attacks::guns::GunContext::is_aimed W | 0x14088f9d0 0x1408986d0
ported | f4_ai::combat::attacks::guns::GunContext::should_reload W | 0x14088fb00
ported | f4_ai::combat::attacks::guns::GunContext::should_start_covering W | 0x14088fd90
ported | f4_ai::combat::attacks::guns::GunContext::should_stop_covering W | 0x14088fe30
ported | f4_ai::combat::attacks::guns::GunContext::burst_time W | 0x14088feb0
ported | f4_ai::combat::attacks::guns::GunContext::pause W | 0x1408900d0
ported | f4_ai::combat::attacks::guns::GunContext::wait W | 0x1408901b0
ported | f4_ai::combat::attacks::guns::GunContext::charge_time W | 0x1408902a0
ported | f4_ai::combat::attacks::guns::GunContext::covering_time W | 0x140890320
ported | f4_ai::combat::attacks::save::Memory::save W | 0x140890470 0x1408926b0 0x140899150 0x1408991c0 0x14118ae60 0x14089c370 0x140887b70 0x1411661c0 0x1411675c0 0x141106210
ported | f4_ai::combat::attacks::save::Task::load W | 0x1408904f0 0x140898720 0x1408988d0 0x140898970 0x1408989d0 0x140898a50 0x140898a90 0x14118aab0 0x14118abc0 0x140887c10 0x14088d560 0x140899f80 0x14089c030 0x141167660 0x14116c540 0x1410f6c00 0x1411062a0 0x1410df830
ported | f4_ai::combat::attacks::guns::Burst::enter W | 0x1408905c0 0x1408972d0
ported | f4_ai::combat::attacks::guns::Burst::update W | 0x140890760
ported | f4_ai::combat::attacks::guns::Burst::exit W | 0x1408977a0
ported | f4_ai::combat::attacks::guns::GunContext::begin_covering W | 0x140890aa0 0x140891030 0x140891510
ported | f4_ai::combat::attacks::guns::GunContext::end_covering W | 0x140890b60 0x1408910f0 0x1408915d0
ported | f4_ai::combat::attacks::guns::Shots::enter W | 0x140890c40 0x140897340
ported | f4_ai::combat::attacks::guns::Shots::update W | 0x140890da0
ported | f4_ai::combat::attacks::guns::Shots::exit W | 0x140897830 0x140897890
ported | f4_ai::combat::attacks::guns::ChargedShot::update W | 0x140891360
ported | f4_ai::combat::attacks::guns::begin_reload W | 0x140891690 0x1408973f0
ported | f4_ai::combat::attacks::guns::update_reload W | 0x140891790
ported | f4_ai::combat::attacks::guns::reload_on W | 0x140891880
ported | f4_ai::combat::attacks::guns::HidingPlace::find W | 0x140891990
ported | f4_ai::combat::attacks::guns::HiddenReload::update W | 0x140892070
ported | f4_ai::combat::attacks::guns::HiddenReload::exit W | 0x140892630 0x140895f80
ported | f4_ai::combat::attacks::Task::enter W | 0x140897390 0x140897440 0x14118a600 0x14089bad0 0x14116bcc0 0x14115e1f0
ported | f4_ai::combat::attacks::Task::enter_context W | 0x140897030 0x14088c7a0 0x14116bb20 0x1410f5fb0 0x1410f4a00 0x1410f1860 0x1410de930
ported | f4_ai::combat::attacks::bows::BowContext::new W | 0x141188490 0x141189ae0
ported | f4_ai::combat::attacks::bows::BowShot::enter W | 0x141188770 0x141188c90
ported | f4_ai::combat::attacks::bows::BowContext::note_drawn W | 0x141188850
ported | f4_ai::combat::attacks::bows::BowContext::release W | 0x1411889b0
ported | f4_ai::combat::attacks::bows::BowContext::lower W | 0x141188ab0
ported | f4_ai::combat::attacks::bows::BowShot::update W | 0x141188e60
ported | f4_ai::combat::attacks::bows::BowShot::exit W | 0x14118a770
ported | f4_ai::combat::attacks::bows::BowContext::exit W | 0x14118a170
ported | f4_ai::combat::attacks::throws::ThrowContext::new W | 0x140886f80 0x140889870 0x140899840 0x14089ac80
ported | f4_ai::combat::attacks::throws::ThrowContext::throw W | 0x140887340 0x140899ba0
ported | f4_ai::combat::attacks::throws::ThrowContext::is_due W | 0x1408874f0 0x140899cc0
ported | f4_ai::combat::attacks::throws::ThrowContext::chance W | 0x140887680 0x140899dc0
ported | f4_ai::combat::attacks::throws::ThrowContext::hear_cover_call W | 0x140887850
ported | f4_ai::combat::attacks::throws::ThrowContext::throw_at_target W | 0x140887ca0 0x14089a000
ported | f4_ai::combat::attacks::throws::ThrowContext::update W | 0x140887e30 0x14089a190
ported | f4_ai::combat::attacks::throws::ThrowContext::finish W | 0x14088cb30 0x14089bc20
ported | f4_ai::combat::attacks::throws::ThrowContext::flush_target W | 0x140887fb0
ported | f4_ai::combat::attacks::throws::ThrowContext::throw_at_group W | 0x1408881d0
ported | f4_ai::combat::attacks::throws::ThrowContext::others_near W | 0x140888e40 0x140889ff0
ported | f4_ai::combat::attacks::throws::ThrowContext::exit W | 0x14088b9a0 0x14089b500
ported | f4_ai::combat::attacks::throws::is_advancing W | 0x140888720
ported | f4_ai::combat::attacks::strikes::StrikeContext::new W | 0x1411649e0
ported | f4_ai::combat::attacks::strikes::StrikeContext::empty W | 0x141164950 0x14116a660 0x142abe5f0
ported | f4_ai::combat::attacks::strikes::StrikeContext::exit W | 0x141164d70
ported | f4_ai::combat::attacks::strikes::StrikeContext::start W | 0x141164e50
ported | f4_ai::combat::attacks::strikes::StrikeContext::finish_charge W | 0x1411654d0
ported | f4_ai::combat::attacks::strikes::StrikeContext::will_hit W | 0x1411656b0
ported | f4_ai::combat::attacks::strikes::StrikeContext::try_strike W | 0x141165d70
ported | f4_ai::combat::attacks::strikes::StrikeContext::is_in_reach W | 0x141165e70
ported | f4_ai::combat::attacks::strikes::StrikeContext::finish W | 0x141166010
ported | f4_ai::combat::attacks::save::StrikeContext::load W | 0x1411662e0
ported | f4_ai::combat::attacks::strikes::StrikeContext::gather W | 0x141166410
ported | f4_ai::combat::attacks::strikes::StrikeContext::measure W | 0x1411665f0 0x141168b30
ported | f4_ai::combat::attacks::strikes::Striking::enter W | 0x141166da0
ported | f4_ai::combat::attacks::strikes::Striking::update W | 0x141167020
ported | f4_ai::combat::attacks::strikes::Striking::exit W | 0x1411673d0
ported | f4_ai::combat::attacks::Task::hear W | 0x1411674e0
ported | f4_ai::combat::attacks::strikes::begin_special W | 0x141167760
ported | f4_ai::combat::attacks::strikes::update_special W | 0x1411679c0
ported | f4_ai::combat::attacks::strikes::Striking::enter_at_other W | 0x141167b10 0x141168bf0 0x141169e30
ported | f4_ai::combat::attacks::blocks::can_stop W | 0x1410f1940
ported | f4_ai::combat::attacks::strikes::StrikeContext::should_parry W | 0x1410f1ae0
ported | f4_ai::combat::attacks::blocks::is_endangered W | 0x1410f1b00 0x1410f4f60
ported | f4_ai::combat::attacks::blocks::Blocking::enter_for_blow W | 0x1410f1c40
ported | f4_ai::combat::attacks::blocks::Blocking::update W | 0x1410f1ea0 0x1410f2840
ported | f4_ai::combat::attacks::blocks::Blocking::exit W | 0x1410f2020 0x1410f2ae0
ported | f4_ai::combat::attacks::blocks::BlockingDanger::enter W | 0x1410f2180
ported | f4_ai::combat::attacks::blocks::BlockingDanger::update W | 0x1410f22e0
ported | f4_ai::combat::attacks::blocks::BlockingDanger::exit W | 0x1410f2430
ported | f4_ai::combat::attacks::blocks::Blocking::enter W | 0x1410f2590
ported | f4_ai::combat::attacks::blocks::begin_bash W | 0x1410f2c40
ported | f4_ai::combat::attacks::blocks::update_bash W | 0x1410f2e50
ported | f4_ai::combat::attacks::blocks::begin_parry W | 0x1410f2f30
ported | f4_ai::combat::attacks::blocks::update_parry W | 0x1410f3110
ported | f4_ai::combat::attacks::hands::HandContext::new W | 0x141105f50
ported | f4_ai::combat::attacks::hands::HandContext::has_changed W | 0x141105ff0
ported | f4_ai::combat::attacks::hands::HandContext::can_take W | 0x1411060e0
ported | f4_ai::combat::attacks::hands::HandContext::note W | 0x141106120
ported | f4_ai::combat::attacks::hands::HandContext::role W | 0x141106180
ported | f4_ai::combat::attacks::hands::HandContext::take W | 0x141106320 0x1411067c0
ported | f4_ai::combat::attacks::hands::update_taking W | 0x1411066b0
ported | f4_ai::combat::attacks::hands::HandContext::ready_spell W | 0x1411067d0
ported | f4_ai::combat::attacks::hands::update_spell W | 0x1411069a0
ported | f4_ai::combat::attacks::afar::attack W | 0x14115bcc0
ported | f4_ai::combat::attacks::Task::begin W | 0x14115beb0
ported | f4_ai::combat::tree::outline::attack::gun B | 0x140892930
ported | f4_ai::combat::tree::outline::attack::bow B | 0x141189250
ported | f4_ai::combat::tree::outline::attack::grenade B | 0x140888760
ported | f4_ai::combat::tree::outline::attack::throw B | 0x14089a310
ported | f4_ai::combat::tree::outline::attack::melee B | 0x1411680f0
ported | f4_ai::combat::tree::outline::attack::block B | 0x1410f31f0
ported | f4_ai::combat::tree::outline::search::low_combat B | 0x14115c290
ported | f4_ai::combat::attacks::strikes::needs_hurt_limb W | 0x1411689a0
ported | f4_ai::combat::attacks::Task::enter_context W | 0x14088d8b0 0x1411617c0
ported | f4_ai::combat::tree::outline::all B | 0x142a71950 0x142abeef0 0x142a71690 0x142a71b30 0x142abe5b0 0x142abcd60 0x142abe120
generated | | 0x140896b00 0x14116b440 0x14116b550 0x141169560
dropped | containers are those of the standard library | 0x14088a880 0x14088b4b0 0x14088b570
dropped | memory for what a behavior keeps by name, of which this one has nothing | 0x1408957e0 0x14088b260 0x14089b270
dropped | the list of what a behavior keeps by name, which are fields here | 0x140898ec0 0x14118ad70 0x14088d920 0x14089c270 0x1410f6ed0
dropped | makes the list of all names that fighters keep something by, which are constants here | 0x14088d9d0
dropped | a way says itself whether an animation takes it: `Combatant::path_state` | 0x140897fe0
dropped | only for a debugger: which attacks somebody thought of | 0x141167cb0 0x141167f60 0x14116c2d0 0x14116ca90
ported | f4_ai::combat::board::keys K | 0x142a716d0 0x142abe4c0
```
