# 2-casters: cast, and be hit by magic (G1b)

No new dependency. The branch began at `claude/2-train7`, and the newest `main` is merged into it.

Outside the files of the brief, two things changed. `crates/f4-oracle/tests/magic/made_up.rs`, the made-up plugin that this test shares with `2-magic`, got labels, conditions, addictions and a working effect that counts uses, as the test found nothing to compare without them. And `crates/f4-gameplay/src/magic.rs` has the three `mod` lines.

## What is there

`f4_gameplay::magic`:

- **`active`**: what works on somebody. `ActiveEffects` is the list of one person or object. `Rules` joins all magic with the settings. `Rules::on` gives both together with the world around them, and then:
  - `Affected::hit` lets one effect hit: ghosts, immunity, absorbing, resistances, conditions, renewing, perks, difficulty. `give` is for what is always with somebody, such as abilities and what is worn.
  - `Affected::update` lets time go by: effects start, work, get weaker, are turned on and off by their conditions, end, and give back what they changed.
  - `dispel` and its relatives end effects by magic, object, caster, kind, archetype, base effect or label.
  - `risk_addiction` finds out whether a drug makes addicted. The drug then keeps the addiction from working as long as it lasts.
  - Effects of which only the strongest counts stand in rows (`active/peaks.rs`).
  - `saved` and `from_saved` are what a save has of it, byte by byte as the game writes it.
- **`cast`**: who casts. A `Channel` is a hand, the voice, what is cast at once, or an object such as a trap. It goes from the wish to the hit, pays with the charge of the weapon, and finds whom it hits: oneself, who is touched, who is aimed at, a place, and everybody in an area. `AtWork::land` is for magic that flew. `Powers` are those that have to rest.
- **`made`**: potions, poisons and enchantments that were made while the game ran, from a save and back.

What effects do to actor values is here as well, although the map puts it into slice 27. Without it, "the same changes of values" could not be compared. What all other archetypes do is still to come: `World::start`, `go_on` and `finish` get those effects.

Nothing calls it yet.

## What has to come from outside

Two traits say it, with a line for each method:

- **`World`** (`active/world.rs`), for effects: who somebody is and how they are (dead, a ghost, near, level, what they wear), their actor values, perks, conditions, a random number in percent, and who listens to events. `f4_ai::values` of `2-ai-values` has the values and the perks.
- **`Scene`** (`cast/scene.rs`), for casting: places and heights, whom somebody reaches or aims at, who is near, room on the ground, things that fly and explode (`2-projectiles`), animations, and everybody's lists of effects.

Who joins them has to know:

- In the original, an effect waits until the main thread puts it into the list. Here it is there at once.
- `Affected::update` belongs into each frame for everybody who is near. Objects get a second of time with each hit, by themselves.
- `Channel::update` belongs into each frame for whoever casts. For objects, the original has a list of those at work (`NonActorMagicCaster::Manager`), which is not here.
- After loading, `finish_loading` has to follow once everybody is there.
- `Event`s of hits, effects and spells go to `World::tell`.

## Proof

Five tests in `crates/f4-oracle/tests/casting.rs`, with the profiles `exe` and `plugins`. The game and ours play the same scenes: three people with random values, and magic from the owner's plugins or the made-up one. After every event, everything has to be equal **to the last bit**: each effect with its time, strength, marks, number and place in the list, all changes of values in their order, each question to conditions and perks, each event, each sound or sight, and the state of each caster.

| Test | What it compares |
|---|---|
| `people_under_magic_feel_the_same` | 200 events for each scene: hits, time, dispelling in ten ways, addiction, resistances that change, questions, and saving and loading |
| `people_cast_the_same` | 200 events for each scene with five casters for each person, one of them as an object: wanting, charging, releasing, breaking off, paying, aiming, areas, and magic that lands |
| `the_same_effects_decide` | For all magic, which effect is the main one, which explodes, and which put something on a place |
| `powers_rest_as_long` | Powers that were used |
| `made_magic_is_loaded_and_saved_the_same` | Saves with made magic, read and written by both |

200 scenes run by default, in about ten seconds in debug. `F4_CASES` and `F4_FIRST` choose others. **The full run was 25,000 scenes with each of the two sets of plugins in release, which are about ten million events for each of the two large tests. All are equal.**

In `f4-gameplay`, 8 tests need no game.

### What the game has to do without in the test

Everything around magic is a stand-in that writes down what it is asked and gives the same answer to both: actor values (they are added up, without limits), perks, conditions, animations, sounds, what flies and explodes, who is near, who is in reach, and the main thread, whose work is done at once. People are made by hand, and the vtables are the game's. Effects of archetypes that change no value only write down that they started, worked and ended.

### Planted errors

34, one at a time. 32 were found, 8 of them only after the test was made better or ran for longer:

- Rows of effects had never been there, as no effect of the owner has a label, and no made-up one had one. That hid the order of equal ones.
- No drug counted its uses, no made-up drug made addicted, and nobody had just enough charge to pay.
- Ties for the main effect, which `the_same_effects_decide` looks at now.

These better tests then found four real errors in the code, which are repaired: addictions that are none, healing that is no number, rows that lead back to where they began, and in which order effects leave when somebody eats in a menu.

Not found:

- The order in which dispelling is made up for that had to wait for the end of an update. It would take two in the same update that touch the same effect.
- That `TAKES_OVER` is taken out of a save. It was taken out in two places. One of them is gone.

## Decisions, with reasons

- **The list of effects gets no handles and no counting of who looks at it.** Keys do that. What is dispelled during an update waits until it is done, as in the original.
- **`World` and `Scene` are traits and not data**, since what magic asks depends on what it did a moment ago: perks and conditions see the value that the effect before it changed.
- **Effects are sorted as the original sorts them**, by a text in which 10 comes before 9. Scripts and the Pip-Boy can see that order. It is locked.
- **`Channel` has no class for people and one for objects.** `Who` tells them apart, and the steps of both are in one place.
- **Effects that a save has of an archetype that saves more than all do are kept as bytes** (`SavedState::Unread`) if something was seen of them, as nothing says where that part begins. `from_saved` leaves those out. Slice 27 has to read them.
- **What a fix of the original would be stays as it is**, apart from the table below.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Powers that somebody used, in a save | Writes the first one as often as there are powers, so all others can be used again after loading | Writes each | Who loads after using two powers | `a_save_keeps_every_power` |
| The strength of an effect in a row is worked out again while it is in the row, as when a resistance changes | The row can lead back to where it began, and then the game goes round for good and hangs | The row ends | Mods with labels on such effects. The owner has none | `a_row_that_leads_back_ends`, and the large tests end a scene before the game gets there |
| Magic without a caster that teaches even if it hits nobody, as a light from a trap does | Crashes | Nobody learns | Mods | The test leaves it out |
| A caster is told to start without magic, or an effect changes a value and has none | Crashes | Nothing happens | Nobody | The test leaves it out |
| The cost of an effect of made magic is below 0 | Is saved like this | Is saved as 0 | Nobody | None |
| Something that works on its caster, and is kept from working by other magic | Looks for that magic at the caster | Always works | Nobody: no addiction of the owner works on its caster | The test leaves it out |
| The magnitude that a script gives a drug | Is that of the addiction too, if the drug makes addicted | Only that of the drug | Scripts that do so | The test leaves it out |
| Somebody takes a drug with a hand and gets addicted | Breaks off what they cast at once at that moment, and that with both hands | Goes on | Nobody | The test leaves it out |

Found and not changed:

- **How often somebody takes a drug is never counted.** What another use adds is always 0 (`CalcEffectiveMagnitude`), so the number stays at that of the first. It is a clear bug, but no drug of the owner counts its uses, so nobody notices.
- **The original asks perks twice how long magic lasts** (entry points 12 and 13) and throws the answers away. Ours does not ask.
- **Effects that end because their magic is dispelled later** (`end_all` with `is_gone`) give nothing back, unless only the strongest counts. What they changed stays for good.
- **Somebody whom magic kills in an explosion is never pushed**: the question whether it will kill them adds up numbers below 0 (`will_die_of`), and so nearly always says no.
- **Effects with conditions can take more of a value than there is.**
- **Two people with the same record hit each other without anybody being told.** So raiders of one kind do not get angry at each other through magic.

## Not tested

- The running game, saves of the owner, and plugins of mods.
- Objects that are hit (`NonActorMagicTarget`), as the test has only people as targets. The object that casts stands where a person does.
- What explodes and flies, how somebody aims, and who stands in the way: the test gives answers in place of the game's. So `push`, explosions that find their targets themselves, and room on the ground (`find_room`) are only as the C++ has them.
- What only some archetypes check before one casts (`Scene::obstacle`).
- The second weight of an effect that makes a weapon stronger, and what that archetype and the one that adds up its magnitude save. Their own functions are not in the test.
- The names of made magic against the game. They have a plain test.
- What a save has of a caster, against the game. `f4_save` reads and writes it the same (`save_people`), and `a_save_keeps_what_is_cast` tests that nothing of it gets lost.

## Ledger

`cargo xtask mark -` with the rows in `ledger/`: 289 functions, 216 of them of the 310 in the files of slice 26, and 73 of the functions for values and powers that are in slice 27 and in `game-ai`. 220 are `ported` and 69 `dropped`, each with its reason.

<details><summary>The lines that it got</summary>

The test files are short here: `U` is `crates/f4-oracle/tests/casting.rs::people_under_magic_feel_the_same`, `C` is `people_cast_the_same` in the same file, and `magic::` is `f4_gameplay::magic::`.

| Status | Function and proof, or reason | Addresses |
|---|---|---|
| ported | magic::active::target::Affected::does_not_suit U | 0x140c4e230 0x140c4e750 0x140c6ac00 0x140c8aa70 0x140c880d0 |
| ported | magic::active::target::ActiveEffect::new U | 0x140c4e360 |
| ported | magic::active::target::Affected::adjust U | 0x140c4e780 |
| ported | magic::active::target::Affected::ask_perks_about U | 0x140c4e860 0x140c59c40 0x140c5cac0 |
| ported | magic::active::updating::Affected::join U | 0x140c4ea50 0x140c8ab70 0x140c79a80 |
| ported | magic::active::ActiveEffect::strength U | 0x140c4eb90 |
| ported | magic::active::target::Affected::begin_anew U | 0x140c4ec30 |
| ported | magic::active::target::Affected::make U | 0x140c4ed30 0x140c6b110 |
| ported | magic::active::updating::Affected::is_displaced U | 0x140c4ed60 0x140c51200 |
| ported | magic::active::dispel::Affected::end U | 0x140c4ede0 |
| ported | magic::active::updating::Affected::ask_conditions U | 0x140c4ee40 |
| ported | magic::active::updating::Affected::turn_by_conditions U | 0x140c4f010 |
| ported | magic::active::updating::Affected::needs_update U | 0x140c4f0f0 |
| ported | magic::active::updating::Affected::has_expired U | 0x140c4f2c0 |
| ported | magic::active::target::ActiveEffect::take_cast U | 0x140c4f380 |
| ported | magic::active::target::ActiveEffect::take_cast C | 0x140c68b00 |
| ported | magic::active::values::Affected::harms U | 0x140c4f3b0 0x140c4f3c0 0x140c5cdc0 0x140c5ce90 0x140c8aab0 0x140c8ab10 |
| ported | magic::active::saved::ActiveEffects::saved U | 0x140c4f3d0 0x140c4d240 0x140c5cba0 0x140c84f10 |
| ported | magic::active::saved::ActiveEffects::from_saved U | 0x140c4f660 0x140c4fb60 0x140c4d300 0x140c5cc00 0x140c84dd0 |
| ported | magic::active::saved::SavedEffect::write_all U | 0x140c4faa0 0x140c6add0 |
| ported | magic::active::saved::SavedEffect::read_all U | 0x140c6ae50 |
| ported | magic::active::saved::Affected::finish_loading U | 0x140c4fa00 0x140c6aef0 0x140c79be0 |
| ported | magic::active::order::ActiveEffects::compare U | 0x140c4fd20 0x140c79c10 |
| ported | magic::active::updating::Affected::is_in_range U | 0x140c4fee0 |
| ported | magic::active::target::keeps_sources_apart U | 0x140c4fff0 0x140c8ac40 0x140c88150 |
| ported | magic::active::updating::Affected::step U | 0x140c50150 0x140c50190 |
| ported | magic::active::updating::Affected::teach U | 0x140c50a00 0x140c50b30 0x140c50c30 0x140c8b680 |
| ported | magic::active::updating::Affected::is_of_use U | 0x140c50c20 0x140c8b5e0 |
| ported | magic::active::ActiveEffects::free_number U | 0x140c50c40 0x140c512f0 |
| ported | magic::active::target::Affected::work_out_again U | 0x140c50da0 |
| ported | magic::active::order::ActiveEffects::sort_in U | 0x140c6ac60 |
| ported | magic::active::updating::Affected::remove U | 0x140c6ad80 0x140c6c230 |
| ported | magic::active::dispel::Affected::dispel_object U | 0x140c6b2c0 |
| ported | magic::active::dispel::Affected::dispel U | 0x140c6b370 0x140c6b4c0 0x140c6e7e0 |
| ported | magic::active::dispel::Affected::dispel_place U | 0x140c6b580 |
| ported | magic::active::dispel::Affected::dispel_kind U | 0x140c6b5f0 |
| ported | magic::active::dispel::Affected::dispel_effect U | 0x140c6b6f0 |
| ported | magic::active::dispel::Affected::dispel_archetype U | 0x140c6b820 |
| ported | magic::active::dispel::Affected::end_all U | 0x140c6b880 |
| ported | magic::active::dispel::Affected::dispel_spells U | 0x140c6b910 0x140c6ed20 |
| ported | magic::active::questions::ActiveEffects::has_magic U | 0x140c6b9b0 |
| ported | magic::active::questions::ActiveEffects::has_kind U | 0x140c6ba60 |
| ported | magic::active::questions::Affected::is_last_of_magic U | 0x140c6bab0 |
| ported | magic::active::questions::ActiveEffects::has_effect U | 0x140c6bd20 |
| ported | magic::active::questions::ActiveEffects::magic_with_keyword U | 0x140c6bdd0 |
| ported | magic::active::values::Affected::is_losing_health U | 0x140c6bec0 |
| ported | magic::active::values::Affected::is_getting_radiation U | 0x140c6bf70 |
| ported | magic::active::questions::ActiveEffects::uses_of U | 0x140c6c0c0 |
| ported | magic::active::updating::Affected::insert U | 0x140c6c1a0 |
| ported | magic::active::target::Affected::find_refusal U | 0x140c6c470 |
| ported | magic::active::target::Affected::receive U | 0x140c6c5e0 |
| ported | magic::active::target::Affected::hit U | 0x140c6d4f0 |
| ported | magic::active::updating::Affected::update U | 0x140c6c7d0 0x140c6de60 0x140c6e5e0 |
| ported | magic::active::updating::Affected::start_now U | 0x140c6c9c0 |
| ported | magic::active::updating::Affected::ask_all_conditions U | 0x140c6cc90 |
| ported | magic::active::addiction::Affected::risk_addiction U | 0x140c6cd10 |
| ported | magic::active::addiction::Affected::displace U | 0x140c6cff0 |
| ported | magic::active::questions::Affected::is_addicted_to U | 0x140c6d090 |
| ported | magic::active::questions::ActiveEffects::of_archetype U | 0x140c6d150 0x140c6d1f0 |
| ported | magic::active::values::Affected::resist_anew U | 0x140c6d380 |
| ported | magic::active::target::Affected::count_use U | 0x140c6e4f0 |
| ported | magic::active::target::Affected::absorbs U | 0x140e11d30 |
| ported | magic::active::target::Affected::part_that_hits U | 0x140e11940 0x140c73c50 |
| ported | magic::active::target::Affected::give C | 0x140c632f0 |
| ported | magic::active::questions::Affected::will_die_of C | 0x140c65f00 |
| ported | magic::active::values::ValueWork::of U | 0x140c4d0d0 0x140c4d180 0x140c59e60 0x140c5ca40 0x140c5cc80 0x140c799b0 0x140c84cf0 0x140c8a820 0x140c8a890 0x140c8a960 |
| ported | magic::active::values::Affected::start_values U | 0x140c4d390 0x140c84f70 0x140c8ac70 0x140c8ade0 0x140c4d6d0 |
| ported | magic::active::values::Affected::change_at_once U | 0x140c4c980 |
| ported | magic::active::values::Affected::goes_on_with_values U | 0x140c4d710 0x140c8ae20 |
| ported | magic::active::values::Affected::go_on_with_values U | 0x140c4ca20 0x140c4d750 0x140c8ae70 0x140c8aee0 |
| ported | magic::active::values::Affected::finish_values U | 0x140c4cad0 0x140c4d4b0 0x140c4d870 0x140c84cc0 0x140c8af30 0x140c8b0d0 |
| ported | magic::active::values::Affected::give_back U | 0x140c8af50 |
| ported | magic::active::values::Affected::change_all U | 0x140c5cf60 0x140c84e20 0x140c5cd40 |
| ported | magic::active::values::Affected::change_one U | 0x140c8b180 |
| ported | magic::active::values::Affected::not_below_nothing U | 0x140c8b740 |
| ported | magic::active::values::needs_no_duration U | 0x140c8abe0 |
| ported | magic::active::peaks::Affected::leave_row U | 0x140c79890 0x140c79ab0 |
| ported | magic::active::peaks::Affected::turn_in_row U | 0x140c79c90 |
| ported | magic::active::peaks::ActiveEffects::compete U | 0x140c79e10 |
| ported | magic::active::peaks::Affected::join_row U | 0x140c79ea0 |
| ported | magic::cast::Channel::new C | 0x140c62d90 0x140c52420 |
| ported | magic::cast::steps::AtWork::update C | 0x140c62ef0 0x140c52c60 |
| ported | magic::cast::steps::AtWork::cast C | 0x140c63050 0x140c66310 |
| ported | magic::cast::steps::AtWork::cast_at_once C | 0x140c63390 0x140c773a0 |
| ported | magic::cast::steps::AtWork::cast_worn C | 0x140c63450 |
| ported | magic::cast::reach::AtWork::find_goal C | 0x140c634e0 |
| ported | magic::cast::steps::AtWork::release C | 0x140c63700 |
| ported | magic::cast::steps::AtWork::interrupt C | 0x140c63910 |
| ported | magic::cast::steps::AtWork::quick_release C | 0x140c63980 |
| ported | magic::cast::reach::AtWork::hit_targets C | 0x140c63ac0 0x140c67670 |
| ported | magic::cast::reach::AtWork::land C | 0x140c64a80 |
| ported | magic::cast::reach::AtWork::hit_near C | 0x140c68790 |
| ported | magic::cast::reach::AtWork::push untested: magic never says in advance that it kills, so the game does not get here | 0x140c65870 |
| ported | magic::cast::resource::AtWork::check C | 0x140c66130 0x140c53360 0x140c736e0 |
| ported | magic::cast::steps::AtWork::choose C | 0x140c66260 0x140c53f30 |
| ported | magic::cast::resource::AtWork::cost_of C | 0x140c662d0 |
| ported | magic::cast::steps::AtWork::charge C | 0x140c66440 0x140c66b90 |
| ported | magic::cast::steps::AtWork::hold C | 0x140c664b0 |
| ported | magic::cast::Who::hand C | 0x140c664f0 0x140c53840 |
| ported | magic::cast::Who::person C | 0x140c774c0 |
| ported | magic::cast::Channel::saved crates/f4-gameplay/src/magic/cast.rs::a_save_keeps_what_is_cast | 0x140c66500 |
| ported | magic::cast::Channel::from_saved crates/f4-gameplay/src/magic/cast.rs::a_save_keeps_what_is_cast | 0x140c66630 0x140c66700 0x140c54210 |
| ported | magic::cast::Channel::saved_flags crates/f4-gameplay/src/magic/cast.rs::a_save_keeps_what_is_cast | 0x140c540e0 |
| ported | magic::cast::steps::AtWork::finish C | 0x140c66750 0x140c52b10 |
| ported | magic::cast::steps::AtWork::be_ready C | 0x140c66bd0 |
| ported | magic::cast::steps::AtWork::start C | 0x140c66c10 0x140c528f0 |
| ported | magic::cast::reach::AtWork::launch C | 0x140c66f60 |
| ported | magic::cast::steps::AtWork::request C | 0x140c526a0 |
| ported | magic::cast::steps::AtWork::charge_with_body C | 0x140c52780 |
| ported | magic::cast::steps::AtWork::get_ready C | 0x140c52850 |
| ported | magic::cast::steps::AtWork::break_off C | 0x140c52a00 |
| ported | magic::cast::steps::AtWork::was_cast C | 0x140c53110 |
| ported | magic::cast::Channel::is_with_both_hands C | 0x140c53850 |
| ported | magic::cast::Channel::use_both_hands C | 0x140c53860 |
| ported | magic::cast::Channel::skip_checks C | 0x140c54010 |
| ported | magic::cast::reach::AtWork::both_hands_strength C | 0x140c54690 |
| ported | magic::cast::resource::resource C | 0x140c73650 |
| ported | magic::cast::resource::Payment::of C | 0x140c73730 0x140c737e0 0x140c73880 |
| ported | magic::cast::choice::Choice::of C | 0x140c73c90 0x140c73d10 |
| ported | magic::cast::powers::Powers::rest_of crates/f4-oracle/tests/casting/made.rs::powers_rest_as_long | 0x140c73be0 |
| ported | magic::cast::powers::Powers::add crates/f4-oracle/tests/casting/made.rs::powers_rest_as_long | 0x140e11ac0 |
| ported | magic::cast::powers::Powers::remove crates/f4-oracle/tests/casting/made.rs::powers_rest_as_long | 0x140e11810 |
| ported | magic::cast::powers::Powers::contains crates/f4-oracle/tests/casting/made.rs::powers_rest_as_long | 0x140e11e80 |
| ported | magic::cast::powers::Powers::update crates/f4-oracle/tests/casting/made.rs::powers_rest_as_long | 0x140e15ad0 |
| ported | magic::cast::powers::Powers::saved crates/f4-gameplay/src/magic/cast/powers.rs::a_save_keeps_every_power | 0x140e11eb0 0x140e1b370 |
| ported | magic::cast::powers::Powers::from_saved crates/f4-gameplay/src/magic/cast/powers.rs::a_save_keeps_every_power | 0x140e11f70 |
| ported | magic::made::MadeMagic::saved crates/f4-oracle/tests/casting/made.rs::made_magic_is_loaded_and_saved_the_same | 0x140d13d30 |
| ported | magic::made::MadeMagic::from_saved crates/f4-oracle/tests/casting/made.rs::made_magic_is_loaded_and_saved_the_same | 0x140d14030 |
| ported | magic::made::MadeMagic::use_brewed crates/f4-gameplay/src/magic/made.rs::what_was_brewed_is_there_as_long_as_it_is_used | 0x140d14a80 |
| ported | magic::made::MadeMagic::release_brewed crates/f4-gameplay/src/magic/made.rs::what_was_brewed_is_there_as_long_as_it_is_used | 0x140d14c30 |
| ported | magic::made::enchantment crates/f4-oracle/tests/casting/made.rs::made_magic_is_loaded_and_saved_the_same | 0x140d14ea0 0x140d150b0 |
| ported | magic::made::effects crates/f4-oracle/tests/casting/made.rs::made_magic_is_loaded_and_saved_the_same | 0x140d14fa0 |
| ported | magic::made::brewed crates/f4-oracle/tests/casting/made.rs::made_magic_is_loaded_and_saved_the_same | 0x140d15450 0x140d15b00 |
| dropped | frees memory, which Rust does by itself | 0x140c4e550 0x140c6b230 0x140c62e60 0x140c52520 0x140c77350 0x140c78750 0x140c7a9e0 0x140d13a60 0x140d16710 0x140d167c0 0x140d16c00 0x140e15bd0 0x140d17f60 0x140c72d60 |
| dropped | only reads or writes a field | 0x140c4eb80 0x140c4fa80 0x140c66170 0x140c52b60 0x140c54720 0x140c77510 0x140c77ad0 0x140c783d0 0x140c78440 |
| dropped | does nothing in the original | 0x140c50070 0x140c52070 0x140c522f0 0x140c52300 0x140c66160 0x140c662c0 0x140c663a0 0x140c66430 |
| dropped | a container of the original | 0x140c733a0 0x140c73040 0x140c69ed0 0x140d16cc0 0x140d17e20 0x140d18e60 |
| dropped | goes through a list; what it does with each effect is in the function that asks for it | 0x140c6fa90 0x140c6fca0 0x140c70010 0x140c70220 0x140c70720 0x140c70b70 0x140c70d30 0x140c70eb0 0x140c71090 0x140c71230 0x140c71300 0x140c71df0 0x140c72860 |
| dropped | fills a table of functions, for which there is a match | 0x140c6b080 |
| dropped | the same for everything that is no person, which `World` answers | 0x140c6cc60 0x140c6d2e0 0x140c6d3c0 0x140c6d3d0 0x140c6d3e0 0x140c6d3f0 0x140c72dc0 0x140c72f50 0x140c72f60 |
| dropped | only calls one function | 0x140c67cd0 |
| dropped | compares two keys | 0x140c4fcb0 |
| dropped | a loaded game gets new people and new MadeMagic, so nothing has to be emptied | 0x140c6afb0 0x140d13b00 |
| dropped | made magic goes away as soon as nobody uses it, so nothing waits to be deleted | 0x140d139b0 0x140d14740 |
| dropped | effects are taken away and dispelled in `Affected::update`, so the main thread gets no task | 0x140c6daa0 0x140c6dd50 |
| dropped | fills a constant when the program starts | 0x142a946e0 |

</details>

Of slice 26, 94 stay `todo`, as they belong to what is not here:

- How casting looks and sounds: light, art, sounds, the crosshair, and the channels of animations. They are for slice 28.
- What the trait `Scene` asks for: `FireProjectile`, `DoExplosion`, `FindPickTarget`, `CheckPotentialTouchTarget`, `RunExplosionLOSPick`, and the events of animations that call `charge`, `start` and `release`.
- `NonActorMagicCaster` in a save, its `Manager`, and `NonActorMagicTarget`.
- Effects that move from one person to another (`TransferEffect`).

## Slices that should follow

1. **What each kind of effect does** (27): `World::start`, `go_on` and `finish` wait for it, and so does what those effects save.
2. **Join it with the world**: `World` and `Scene` on top of `f4_ai::values`, conditions, perks, projectiles and explosions. It needs who is in reach, who is aimed at, and who sees whom.
3. **Objects that cast and are hit**: their list, and what a save has of it.
4. **How magic looks and sounds** (28): `World::notice` and `Scene::sign` say when.
5. **Crafting**: `MadeMagic::use_brewed` and `release_brewed` are there. Making a new potion out of ingredients is not.
