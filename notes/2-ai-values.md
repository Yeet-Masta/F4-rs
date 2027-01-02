# 2-ai-values: the values of an actor, perks, and the clock of the AI (AI2)

No new dependency from outside. `f4-ai` now uses `bitflags`, which the workspace has. Beside the files of the brief, only the lines for crates in `Cargo.toml` and `Cargo.lock` changed, and three counts in `notes/2-ai-map.md`.

## Result

| Where | What |
|---|---|
| `f4_ai::values::Values` | What is kept for one actor: bases, three changes for each value (permanent, temporary, damage), what recovers, and the delays |
| `values::Rules`, `ActorValues` | All that is asked and changed: `now`, `permanent`, `base`, `part_left`, `change`, `restore`, `set_base`, `recover` and others. `Owner` is what they have to know about the actor |
| `values::Consequence` | Who is told. 31 kinds of things that others do because a value changed, in the order of the original |
| `values::Recovery`, `Delays` | How fast health, action points, stamina, radiation and limbs come back, and when that begins |
| `values::Records` | What person, race and class say about a value |
| `values::ActionCosts` | What attacks, reloading and the rest cost in action points |
| `values::Body`, `Sizes` | Radius, width and lengths of a body, and how `CachedValues` is saved |
| `f4_ai::perks::Perks` | Ranks of perks, those given for a time, their entries in the order in which they are asked, and `change_number`: what an entry makes of a number |
| `f4_world::{Clock, Timer, TimeStamp}` | `AITimer`, `AITimeStamp`, and the clock that both look at |

## Answers to the questions of the brief

**Can one see from outside that health, action points, stamina and rads are stored apart?** Not by asking for values, and not in the running game. Two things show it:

- Saves. The changes of the four are in the record of the actor, always, also if they are 0. Those of all others are in a list, only if something changed them. `Values::apart` and `Values::stored` keep that.
- A change of 0 to one of the four forgets the bases that follow from it, and for others only if something had changed them before. A base that is forgotten is worked out again, from what is true then.

**Who can tell that a base is worked out once and then kept?** Players can: a base does not follow when its source changes without telling, and saves have it. So `now` and the others take `&mut self`.

**What do the timers do while the game is paused, or hours are skipped?** The clock is one number. Only `Main::OnIdle` adds to it, and only if no menu pauses the game and time is not frozen: the seconds of the frame, which are fewer in slow motion. So timers wait and stamps do not age. Sleeping, waiting and traveling only move the calendar: a timer with ten seconds left has ten seconds left after eight hours of sleep. Saves have how far each is from now. This was read in the code, and the clock itself is for the frame to advance (`f4_game`).

**Sizes and speeds in `CachedValues`:** the four speeds are in saves, but nothing sets or reads them. Here they are written as 0.

## Proof

`crates/f4-oracle/tests/actor_values/`, all against the game's own code (C1), bit for bit. All need `exe`; `perks` and `people` also need `plugins`.

- **`changes::the_same_changes_give_the_same_values`:** an actor that the game makes and one of ours go through the same 1 to 24 random acts (changes, recovery, delays, new bases), with random settings, state and perks. After each act the same are: what others are told and in which order, eleven getters, what is kept, the delays, and the bytes of the save. It requires that all 31 kinds of consequences occur, and compares 24 of them. 6,000 cases; 60,000 were run in release.
- **`changes::switches`, `reload_speed_and_confidence`:** five more kinds, by what the game writes into the actor or gives to animations.
- **`people::people_have_their_values`:** every value of people of the owner's plugins with their race and class, as the player and as others. It samples about 430 people; `F4_ALL_PEOPLE=1` takes all 4,363, and was run.
- **`perks::people_have_their_perks`:** for all 2,278 people with perks, which entries wait at each of the 158 places, in which order, and what they give at once.
- **`perks::ranks_come_and_go`, `entries_change_numbers`:** random giving and taking of perks of the plugins, with saves; and the arithmetic of their entries.
- **`costs`, `sizes`, `time`:** the functions of the game with random numbers.
- 12 tests without the game are beside the code and run in CI.

What is replaced in the game, in `actor.rs`: who listens, animations, menus, the weight of what is carried, the level, the rating of armor, and the conditions of perks. They answer from one `World`, and ours gets the same.

### Planted errors

63, one at a time, over all files. 56 were found, 7 were not.

- **21 were missed at first, and 14 of those are found since.** One of them needed the unit tests of `time.rs`, as the game has no function of its own for whether a timer is over. The others led to better tests: whole numbers that meet limits exactly, reload speed and confidence, what new perks make the actor forget, a change of sign, the sums of values that the game saves with the sizes, and the operations of perk entries.
  The last was a real gap: the test seemed to compare all ten operations, but perks of the plugins only look at values of plugins, so four were never compared.
- **The 7 that nothing finds change no result:**
  - the later one of two equal stamps
  - whether the largest number is a moment, as adding seconds to it gives the same number
  - whether values are only worked out for the player, as all that can be worked out have a flag that says so too
  - damage that ends exactly at the limit for people who cannot die
  - a body without size, where both ways give 16
  - adding 0 times a number
  - the order in which person, race and class are added, as their numbers are whole
- Two tests turned out to depend on others or on luck while this ran: one used settings that another had changed, and one wanted rare consequences to happen by chance. Both are repaired.

## What was not tested

- **Two consequences:** `Limb` (a limb's condition changed, for what is attached to it) and `WardHit`. The functions that the original calls there look at models and effects, which the made-up actor does not have. When they occur is from the C++ only.
- **Conditions of perk entries.** `Perks::ask` takes a closure that says whether they hold. `CheckConditionFilters` and `HandleEntryPoint` are `shared-tesforms` and stay `todo`.
- **Real saves of the owner.** What saves have for values, perks, sizes and timers is compared with what the game writes, but no actor of a real save was brought to life. That is for the slice that loads actors.
- **Threads.** The original locks each list. Here `&mut` does that.
- **Legs in power armor:** `crippled_legs` is for people without it. `PowerArmor::GetMobilityCrippled` is not ported.
- **The clock:** that the game does not advance it in menus was read, not run.

## Decisions

- **Consequences are a list, not functions that are called.** The original calls a function that each value points to, and events after that. Nearly all of it is for others (animations, menus, movement, death), above this crate. The list has the same order, and whoever owns the actor works through it. What matters to values themselves happens inside, such as that radiation takes health.
- **`Owner` is a trait** with six questions, so that neither the map of actors nor inventories are needed here.
- **Sums of values are not remembered.** The original keeps them in `CachedValues` with a mark when they are out of date. They are four numbers to add. The random test runs with the original's memory on, and both agree. Saves have empty lists there, which the original reads as "work it out".
- **Perks change in two steps**, as in the original: giving one only changes the rank and gives a `RankChange`, and `apply` starts and ends entries. The original queues that step for the end of the frame.
- **Ranks are always known.** The original finds the rank of a perk only for somebody near enough to have a middle-high process, and says 0 for others. Ours always answers.
- **Equal entries of perks** go where a search by halving first meets one of them. This is the original's order, and as some add and others multiply, one can see it in numbers.
- **Kept as it is, though odd:** who gets a perk again at the same rank has its entries twice; damage to a value that must stay at least 1 is off by up to 1 in one case; a capacity below 0 counts as a very large one.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A value changes, and because of that another one that nothing had changed before, for example perception when the head is crippled | Goes on with the address that the first change had before the list moved: it reads memory that is free, and can remove the wrong change | Removes the right one | Whoever has many changed values, by chance | `the_same_changes_give_the_same_values` in `crates/f4-oracle/tests/actor_values/changes.rs`, which gives the game's list enough room |
| Perks in a save whose plugin is gone | Keeps an empty place for each | Leaves them out | Nobody | None: no perk of the owner's files is gone |
| Ranks of perks of somebody far away | 0 for the record's perks | The rank | Scripts that ask for it | None: only the near case was compared |

## For others

- **Reading actors from a save** is a few lines now: `StoredValues::from_saved`, `Changes::from` and `Perks::from_saved` take what `f4_save::ChangedActor` has read. `Sizes` still reads bytes itself, as `f4_save` does not know that part of an actor yet.
- **The clock loses precision** as it is a `f32` of seconds: after 36 hours of play in one go its steps are 1/64 s. Kept, as saves do not have it.
- **Who gives somebody perks** also has to tell about it: the original sends `PerkValueChangedEvent` in `Actor::AddPerk`, `RemovePerk` and the two for a time. These stay `todo` until there is somebody who listens.

## The ledger

238 rows: 163 `ported`, 29 `dropped`, 46 `generated`. Of the 261 open rows of slice 2, 204 are closed and 57 stay `todo`. None of these 57 is about values or perks themselves:

| Rows | What they are, and where they belong |
|---:|---|
| 16 | Ask the record or the level of an actor, one line each: sex, class, level, aggression and the like (slices that need them, mostly 10 and 13): `0x140d74610`, `0x140d74630`, `0x140d746a0`, `0x140d79e90`, `0x140d7a520`, `0x140d7a580`, `0x140d7a670`, `0x140d888a0`, `0x140d89690`, `0x140da37c0`, `0x140da37f0`, `0x140da3820`, `0x140dea8f0`, `0x140db9040`, `0x140db6120`, `0x140db6d20` |
| 2 | Keywords (equipment, 19): `0x140d6fef0`, `0x140dba8b0` |
| 8 | Give and take perks and tell about it; what a changed perk does to inventory and effects. `Perks` and `forget_for_perks` have the part about values: `0x140da6200`, `0x140da6310`, `0x140da6400`, `0x140da6510`, `0x140da6850`, `0x140da66d0`, `0x140dcd0d0`, `0x140dd2100` |
| 7 | Who hears of a change: animations, keywords for injured limbs, dropped weapons, damage for everybody near, wards (actor-graph, 16). They begin from `Consequence`: `0x140df98e0`, `0x140df9920`, `0x140df9ae0`, `0x140dfb4f0`, `0x140df7560`, `0x140dfaf30`, `0x140dfb070` |
| 14 | Magic of actors and the player (equipment, 19, and the player): `0x140e47ba0`, `0x140e47bc0`, `0x140e73950`, `0x140eb02c0`, `0x140eb7ec0`, `0x140ec0ac0`, `0x140ec0ba0`, `0x140ec0c00`, `0x140ec57e0`, `0x140f0dc80`, `0x14105cdd0`, `0x14070eba0`, `0x140deb820`, `0x140dec030` |
| 2 | Experience, and the weight of an inventory: `0x140db90f0`, `0x140df6bc0` |
| 1 | Only for the player's followers of level: a check, then `forget_skills`: `0x140df76a0` |
| 1 | Legs in power armor; `crippled_legs` has the rest: `0x140df76c0` |
| 1 | Stamina of whoever controls a mount: `0x140d7a1c0` |
| 5 | Not about values at all, though in these files: loading models, grass, an array of navigation, the count and the shown name of values: `0x140699110`, `0x140ec71a0`, `0x142bb8090`, `0x14069b440`, `0x14069f620` |

**Rows of others that are ported here:**

- `movement-actor` (11): the radius, width and two lengths of a body, `0x140db0a90` to `0x140db0d00`. 4 rows.
- `weapon-in-hand` (18): the delays until values recover, `0x140e46f80`, `0x140e47050`, `0x140e47140`. 3 rows.
- `AITimer.cpp` and two functions of combat that find the sooner timer and the later stamp: 6 rows.
- `shared-tesforms`: what entries of perks do when they begin and end, the arithmetic of ten entry functions, and what person, race and class say about a value. 21 rows.

The counts in the map are corrected for slices 2, 11 and 18.

All were marked with one `cargo xtask mark -` from a list with these lines (proofs are in the ledger):

```text
ported  f4_ai::values::actor::ActorValues::now  1
ported  f4_ai::values::actor::ActorValues::permanent  2
ported  f4_ai::values::actor::ActorValues::base  1
ported  f4_ai::values::actor::ActorValues::work_out_base  2
ported  f4_ai::values::actor::ActorValues::set_base  2
ported  f4_ai::values::actor::ActorValues::change_base  3
ported  f4_ai::values::actor::ActorValues::change  3
ported  f4_ai::values::actor::ActorValues::allowed_damage  2
ported  f4_ai::values::actor::ActorValues::restore  1
ported  f4_ai::values::actor::ActorValues::part_left  2
ported  f4_ai::values::actor::ActorValues::part_of_health  1
ported  f4_ai::values::Values::change  1
ported  f4_ai::values::Values::changes  2
ported  f4_ai::values::reactions::ActorValues::react  2
ported  f4_ai::values::reactions::ActorValues::known_changed  8
ported  f4_ai::values::reactions::ActorValues::known_changed  2
ported  f4_ai::values::reactions::ActorValues::known_changed  1
ported  f4_ai::values::reactions::ActorValues::switched  2
ported  f4_ai::values::reactions::ActorValues::health_changed  1
ported  f4_ai::values::reactions::ActorValues::rads_changed  1
ported  f4_ai::values::reactions::ActorValues::fatigue_changed  1
ported  f4_ai::values::reactions::ActorValues::attribute_changed  1
ported  f4_ai::values::reactions::ActorValues::carry_weight_changed  1
ported  f4_ai::values::reactions::ActorValues::ward_changed  1
ported  f4_ai::values::reactions::ActorValues::tell  1
ported  f4_ai::values::reactions::ActorValues::condition_changed  1
ported  f4_ai::values::reactions::ActorValues::head_changed  1
ported  f4_ai::values::reactions::ActorValues::brain_changed  1
ported  f4_ai::values::reactions::ActorValues::note_damage  2
ported  f4_ai::values::reactions::ActorValues::check_damage  1
ported  f4_ai::values::actor::ActorValues::is_damaged  1
ported  f4_ai::values::actor::ActorValues::is_crippled  1
ported  f4_ai::values::recovery::ActorValues::recover  1
ported  f4_ai::values::recovery::ActorValues::recover_health  1
ported  f4_ai::values::recovery::ActorValues::recover_conditions  4
ported  f4_ai::values::recovery::ActorValues::recover_kept  3
ported  f4_ai::values::recovery::ActorValues::recovery_rate  1
ported  f4_ai::values::recovery::ActorValues::delay  1
ported  f4_ai::values::recovery::ActorValues::is_delayed  3
ported  f4_ai::values::recovery::ActorValues::delay_recovery  1
ported  f4_ai::values::actor::ActorValues::forget_derived  3
ported  f4_ai::values::actor::ActorValues::forget_skills  4
ported  f4_ai::values::actor::ActorValues::is_any_crippled  1
ported  f4_ai::values::actor::ActorValues::forget_bases  1
ported  f4_ai::values::stored::StoredValues::forget_bases  1
ported  f4_ai::values::stored::StoredValues::is_empty  1
ported  f4_ai::values::actor::ActorValues::limited  1
ported  f4_ai::values::known::Traits::limit  1
ported  f4_ai::values::stored::StoredValues::base  2
ported  f4_ai::values::stored::StoredValues::set_base  1
ported  f4_ai::values::stored::StoredValues::forget_base  1
ported  f4_ai::values::stored::StoredValues::changes  1
ported  f4_ai::values::stored::StoredValues::set_changes  1
ported  f4_ai::values::stored::StoredValues::forget_changes  2
ported  f4_ai::values::stored::StoredValues::saved  1
ported  f4_ai::values::stored::StoredValues::from_saved  3
ported  f4_ai::values::stored::Changes::sum  1
ported  f4_ai::values::stored::Changes::is_nothing  1
ported  f4_save::actor::Modifiers  3
ported  f4_ai::values::sizes::Sizes::save  1
ported  f4_ai::values::sizes::Sizes::load  2
ported  f4_ai::values::sizes::Body::radius  1
ported  f4_ai::values::sizes::Body::width  1
ported  f4_ai::values::sizes::Body::length  1
ported  f4_ai::values::sizes::Body::length_ahead  1
ported  f4_ai::values::costs::ActionCosts::of  1
ported  f4_ai::values::costs::ActionCosts::of_attack  1
ported  f4_ai::values::costs::ActionCosts::adjust  1
ported  f4_ai::values::costs::Action::is_attack  1
ported  f4_ai::values::costs::Action::is_blow  1
ported  f4_ai::values::costs::Action::attack  1
ported  f4_ai::values::records::Records::value  2
ported  f4_ai::perks::Perks::add  1
ported  f4_ai::perks::Perks::add_temporary  1
ported  f4_ai::perks::Perks::remove  2
ported  f4_ai::perks::Perks::remove_temporary  1
ported  f4_ai::perks::Perks::raise  1
ported  f4_ai::perks::Perks::take  2
ported  f4_ai::perks::Perks::rank  5
ported  f4_ai::perks::Perks::at  4
ported  f4_ai::perks::Perks::saved  1
ported  f4_ai::perks::Perks::from_saved  1
ported  f4_ai::perks::Perks::apply_all_again  3
ported  f4_ai::perks::Perks::apply  1
ported  f4_ai::perks::Perks::begin  5
ported  f4_ai::perks::Perks::end  5
ported  f4_ai::perks::asked_by  1
ported  f4_ai::perks::change_number  10
ported  f4_world::time::Timer::saved  1
ported  f4_world::time::Timer::from_saved  1
ported  f4_world::time::Timer::sooner  1
ported  f4_world::time::TimeStamp::saved  1
ported  f4_world::time::TimeStamp::from_saved  1
ported  f4_world::time::TimeStamp::later  1
dropped  sums of values are not remembered, they are added up each time  10
dropped  sums of values are not remembered, and saves have empty lists of them, as from an actor without any  1
dropped  what follows from a value is found by its number and kind, not by a function that it points to  3
dropped  does nothing in the original  2
dropped  the event about dragon souls comes from an older game, and nobody listens to it  2
dropped  f4_forms::Forms has the editor ids  3
dropped  links between forms are numbers, which need no second step  1
dropped  f4_ai::values::Rules::new collects the conditions of limbs  2
dropped  f4_forms::Forms::default has the values of the game  2
dropped  f4_ai::values::State::is_player says it  1
dropped  f4_ai::values::Known has the numbers of the values  2
generated  46
```

## Slices that should follow

- Whoever keeps actors by `ActorKey` implements `Owner` and works through the `Consequence`s: `life` and `movement-actor` first, as they wait for values.
- Conditions of perk entries (`BGSEntryPoint::HandleEntryPoint`), so that `Perks::ask` gets its closure.
- `actor-graph`: limbs that are crippled or look damaged.

