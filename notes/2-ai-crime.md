# 2-ai-crime: factions, property and crime (AI29)

No new dependency from outside. `f4-gameplay` now uses `f4-core`, `f4-formats` and `slotmap`, and `f4-oracle` has `f4-gameplay` for tests. This needs `2-extra-data`, which is in main.

## What is there

`f4_gameplay::factions`:

- **`Factions` and `Member`**: who is in which faction with which rank, what joining, leaving and a new rank do, and which faction hears of crimes against somebody.
- **`Attitude`**: who is an enemy, an ally or a friend of whom, by factions and relationships. `Member::liking` is how much two people like each other.
- **`relationships`**: what single people are to each other. **`friends`**: which factions let the player use their things.
- **`vendors`**: when members of a faction sell, and what they trade.
- `is_too_close` and `attacks_for_nothing`: two questions that the AI asks before it warns or attacks.

`f4_gameplay::crime`:

- **`Law`** has all that the game remembers about crimes: the crimes, bounties, grudges of factions, and what people suffered. It is one thing per topic, by `ActorKey`, `CrimeKey` or faction.
- **`alarm`**: what follows at once from an attack, a murder, a theft, a hand in a pocket and a trespass. **`reaction`**: what each witness does a moment later.
- **`law`**: who is angry, whom guards arrest, when crimes and anger are forgotten, giving up, resisting, pretending to be somebody.
- **`ownership`**: who may use a thing. **`fines`**: what it costs. **`persuasion`**: bribes and threats.

Nothing calls it yet. `Law` needs a place in `Engine`.

**How others use it.** `Law` changes only its own memory. What others have to do comes out as a list of `Consequence`s in order: fights, alarms, lines to say, messages, things that quests hear of. What it has to know about people comes in through the trait `People`:

| Asked | Who has it later |
|---|---|
| `detection`, `best_detection_of_player`, `has_looked_for` | detection |
| `would_attack`, `would_help` | the AI's checks whom to fight |
| `near`, `loaded`, `only_one`, `numbered`, `as_actor` | the lists of who is moved |
| `condition`: dead, guard, in combat, alarmed, may talk ... | states of actors, combat, AI |
| `owner` | `f4_world::ownership` |
| `is_close_to_player`, `faction_of_place`, `favor_cost` | the world |

Plain numbers come in for levels, morality, confidence, aggression and what perks make of prices and levels.

## Proof

28 tests in `crates/f4-oracle/tests/factions.rs` and its folder. They need the profiles `exe`, `pdb` and `plugins`. The game itself answers, with the owner's factions, people and relationships.

Most play random scenes: 4 to 7 people of the owner, mostly of the same factions, with changed ranks, factions and relationships, some dead, guards, unconscious, followers and so on. Then up to five things happen one after the other, in the game and here. Compared is **everything that either side remembers** (each crime with its witnesses in order, fine, value and flags; each person's anger, crimes and flags; each faction's bounties, counts and times) and **everything that happened, in order**.

| Test | What it compares |
|---|---|
| `people_are_in_the_same_factions` | Ranks, factions and crime factions after joining, leaving and new ranks |
| `people_think_the_same_of_each_other` | Attitude and liking of pairs |
| `pairs_of_people_have_every_attitude` | That 2,000 pairs have all four attitudes |
| `levels_are_worth_the_same` | Values of relationships |
| `the_player_owes_the_same` | Bounties and stolen things, and what others are told |
| `attacks_`, `murders_have_the_same_consequences`, `pickpockets_`, `thieves_`, `trespassers_are_treated_alike` | One kind of crime each |
| `witnesses_react_alike`, `crimes_are_forgotten_alike`, `factions_make_peace_alike`, `players_who_give_up_`, `players_who_resist_are_treated_alike`, `people_who_leave_are_forgotten_alike` | What comes after crimes |
| `people_have_the_same_opinion_of_the_player` | Anger, attitude, arrests, bribes that still hold |
| `the_player_pretends_alike` | Pretending to be somebody |
| `crimes_are_found_alike`, `crimes_cost_the_same`, `bribes_and_threats_work_alike` | Searches, fines, prices |
| `possessions::*` | Who may use what, friends of owners, trade, distances, aggression |
| `everything_happens_in_these_scenes` | That each of the 30 kinds of outcome occurs in 5,000 scenes |
| `the_game_forgets_to_take_some_crimes_out` | The error of the original below |

The usual run plays 2,000 random cases of each random test and takes 30 s in debug and 8 s in release. The final version of the crime tests (those ending in `_alike`, 12) also ran with 192,000 cases, without a difference. The game never frees what a case makes, so very long runs need much memory.

**Planted errors:** 51 different ones in all modules, one at a time. 40 were found at once. The other 11 showed something:

- 8 were only found after the tests got more: small thefts from friends, witnesses who die before they react, thefts of exactly 100 caps, earlier warnings, witnesses who are not near, fines of owners who are not there, the keyword that all things of a kind have, and shops at the full hour. They are found now.
- 3 changed nothing that can be noticed, as they were in code without an effect. It is gone.

One of them led to a real mistake, which is repaired and tested: if the player pretended to be somebody, that one's own things were theirs too, and not only what belongs to their factions. Reading the code once more brought another: resisting arrest began again with the next fight against a guard, though it was over.

## Not tested, or not against the game

- **The answers of `People` are random in the tests**, the same on both sides. Whether the game gives the right ones is for the tests of those who port them.
- `Law::settle`, `Relationships::from_records` with two records for the same people, and the limits for numbers that no record has.
- `Theft::is_never_ignored` for an owner with that keyword.
- What the consequences do: packages, lines, messages and events are only compared as "this happens now".
- Nobody is taken out of `Offenses` yet when they leave the world: `Offenses::remove` is for whoever does that.
- `Crime::is_reported`, `guards_respond` and `is_taken_over` are set by the alarm that spreads, which is not here.
- `Warnings::seconds_left` is counted down by the player's own update, which is not here.
- Plugins of mods.
- The owner's factions are changed a little for the tests: half of those with fines share crimes, and a third want a fine for trespassing. No faction of the owner that wants fines shares any, so much would never happen otherwise.

## Decisions

- **The comparisons are by state and not by function.** A crime calls dozens of functions; what counts is what everybody knows, wants and does afterwards.
- **Consequences are a list and not calls.** So crimes need no AI, no dialogue and no combat, and their order can be tested.
- **Errors of the original that one can notice are kept**: owners ask whether the *thief* would attack the player before they only warn; the victim's faction is forgotten for a hand in a pocket; a crime that comes back after the player gave up is put with the crimes against the criminal; "all that was ever owed" adds the old bounty again with each crime; a bribe ends with the month; the worst and not the best friend in a faction decides what one may take.
- **Ranks say nothing for the player**: the original lets the player use whatever belongs to a faction that they are in, whatever rank the thing asks for.
- **A faction with only a rank and no owner** counts as no owner of its own (`Ownership { owner: None }`).

### A shared type that says too little

`f4_world::actor::CrimeFaction` cannot say everything that the original can: if somebody was told to have no crime faction, then got another one and left that, the original remembers "none", and ours goes back to what the base says. The test leaves that order out. It would need both facts as two fields. Not changed here.

## Rows for CHANGES.md

| What | Original | Here |
|---|---|---|
| A theft from an owner who neither saw it nor is its target is forgotten | The crime is freed, but stays in the owner's list, which is read later | It is taken out of all lists (`the_game_forgets_to_take_some_crimes_out`) |
| A faction's anger ends while the list of crimes is gone through | The crime that it works on can be freed, and it goes on with that | Anger ends first, and then the list is gone through |
| Theft of a horse | Its weight is whatever was in memory, which decides if an owner hears it | 0 |
| Friends of an owner with a level below friend | Counted in memory of something else | Not counted |

## Ledger

106 of the 211 rows of slice 29, with `cargo xtask mark -`:

```text
ported	f4_gameplay::factions::Member::rank crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da3a30
ported	f4_gameplay::factions::Member::is_in crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da46c0
ported	f4_gameplay::factions::Member::crime_faction crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140d7ed10
ported	f4_gameplay::factions::Member::cares_about_crimes crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da42e0
ported	f4_gameplay::factions::Member::attitude_of crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da3040
ported	f4_gameplay::factions::Factions::join crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da4600
ported	f4_gameplay::factions::Factions::set_rank crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da3ac0
ported	f4_gameplay::factions::Factions::change_rank crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da3d60
ported	f4_gameplay::factions::Factions::leave crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140da4780
ported	f4_gameplay::factions::Member::factions crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140dc3e90
ported	f4_gameplay::factions::Member::attitude crates/f4-oracle/tests/factions.rs::people_think_the_same_of_each_other	0x140da3190
ported	f4_gameplay::factions::Member::liking crates/f4-oracle/tests/factions.rs::people_think_the_same_of_each_other	0x140da2800
ported	f4_gameplay::crime::bounties::Bounties::set crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb3e00
ported	f4_gameplay::crime::bounties::Bounties::add crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb3fd0
ported	f4_gameplay::crime::bounties::Bounties::take_back crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb4060
ported	f4_gameplay::crime::bounties::Bounty::total crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb4250
ported	f4_gameplay::crime::bounties::Bounties::bounty crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb4350 0x140eb4410 0x140eb45e0 0x140eb46c0
ported	f4_gameplay::crime::bounties::Bounty::ever crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb44f0
ported	f4_gameplay::crime::bounties::Bounties::stolen crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb4780 0x140eb4830
ported	f4_gameplay::crime::bounties::Bounties::stolen_mut crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb48f0 0x140eb4a10 0x140eb4a60 0x140eb4b80
ported	f4_gameplay::crime::bounties::Bounties::clear crates/f4-oracle/tests/factions.rs::the_player_owes_the_same	0x140eb4bd0
ported	f4_gameplay::crime::alarm::Law::attack crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140d83c20
ported	f4_gameplay::crime::alarm::Law::witnesses crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140dda220
ported	f4_gameplay::crime::alarm::Law::say crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140d7e5f0
ported	f4_gameplay::crime::law::Law::is_ignored crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140d75700
ported	f4_gameplay::crime::law::Law::is_forgiven_by_friend crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140d7e7a0 0x140eb3d10
ported	f4_gameplay::crime::law::Law::charge crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140da3dd0
ported	f4_gameplay::crime::law::Law::count_against crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140da2d50 0x140da2e80
ported	f4_gameplay::crime::law::Law::resist crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140f0f090
ported	f4_gameplay::crime::offenses::Offenses::change crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140d87870 0x140e47a70
ported	f4_gameplay::crime::offenses::Offenses::change crates/f4-oracle/tests/factions.rs::pickpockets_are_treated_alike	0x140e2cc70 0x140e447d0 0x140e701c0
ported	f4_gameplay::crime::offenses::Offenses::change crates/f4-oracle/tests/factions.rs::witnesses_react_alike	0x140da7450
ported	f4_gameplay::crime::offenses::Offenses::get crates/f4-oracle/tests/factions.rs::witnesses_react_alike	0x140e47a90
ported	f4_gameplay::crime::law::Law crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140e99c40
ported	f4_gameplay::crime::fines::fine crates/f4-oracle/tests/factions.rs::crimes_cost_the_same	0x140da4150
ported	f4_gameplay::crime::alarm::Law::murder crates/f4-oracle/tests/factions.rs::murders_have_the_same_consequences	0x140d84330
ported	f4_gameplay::crime::alarm::has_alarmed_guard crates/f4-oracle/tests/factions.rs::murders_have_the_same_consequences	0x140f09680
ported	f4_gameplay::crime::alarm::Law::pickpocket crates/f4-oracle/tests/factions.rs::pickpockets_are_treated_alike	0x140d83530
ported	f4_gameplay::crime::alarm::Law::steal crates/f4-oracle/tests/factions.rs::thieves_are_treated_alike	0x140d828f0
ported	f4_gameplay::crime::alarm::Law::find_owner crates/f4-oracle/tests/factions.rs::thieves_are_treated_alike	0x140f08340 0x140d702b0
ported	f4_gameplay::crime::law::Warnings::add crates/f4-oracle/tests/factions.rs::thieves_are_treated_alike	0x140eb1cd0
ported	f4_gameplay::crime::alarm::Law::trespass crates/f4-oracle/tests/factions.rs::trespassers_are_treated_alike	0x140d84a60
ported	f4_gameplay::crime::reaction::Law::react crates/f4-oracle/tests/factions.rs::witnesses_react_alike	0x140e4a620
ported	f4_gameplay::crime::law::Law::update crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f0b2a0
ported	f4_gameplay::crime::law::Law::calm_down crates/f4-oracle/tests/factions.rs::factions_make_peace_alike	0x140f0b670
ported	f4_gameplay::crime::list::Crimes::list crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f0a2d0
ported	f4_gameplay::crime::list::Crimes::unlist crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f0abb0
ported	f4_gameplay::crime::law::Law::forget_reference crates/f4-oracle/tests/factions.rs::people_who_leave_are_forgotten_alike	0x140f07bb0
ported	f4_gameplay::crime::law::Law::acquit crates/f4-oracle/tests/factions.rs::people_who_leave_are_forgotten_alike	0x140f0abf0
ported	f4_gameplay::crime::law::Law::take_recent crates/f4-oracle/tests/factions.rs::players_who_give_up_are_treated_alike	0x140f0a3e0
ported	f4_gameplay::crime::law::Law::remember_again crates/f4-oracle/tests/factions.rs::players_who_give_up_are_treated_alike	0x140da4260
ported	f4_gameplay::crime::law::Law::set_resisting crates/f4-oracle/tests/factions.rs::players_who_resist_are_treated_alike	0x140d85010
ported	f4_gameplay::crime::law::Law::pretend crates/f4-oracle/tests/factions.rs::the_player_pretends_alike	0x140eb7a80 0x140eb7bf0
ported	f4_gameplay::crime::law::Law::stop_pretending crates/f4-oracle/tests/factions.rs::the_player_pretends_alike	0x140eb7b40
ported	f4_gameplay::crime::law::Law::crimes_against crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140da2b30 0x140da2c40
ported	f4_gameplay::crime::law::Law::anger crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140d96510
ported	f4_gameplay::crime::law::Law::does_favor crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140d73610 0x140d736b0
ported	f4_gameplay::crime::law::Law::set_favor crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140d73660 0x140d73710
ported	f4_gameplay::crime::law::Law::arrests crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140e649b0
ported	f4_gameplay::crime::law::Law::player_is_in crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140eb7c50
ported	f4_gameplay::crime::law::Law::liking_of_player crates/f4-oracle/tests/factions.rs::people_have_the_same_opinion_of_the_player	0x140eb3c80
ported	f4_gameplay::crime::list::Crimes::is_known_to crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f0a9b0
ported	f4_gameplay::crime::list::Crimes::has_other_violence crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f0af10
ported	f4_gameplay::crime::list::Crimes::details crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f0afb0
ported	f4_gameplay::crime::list::Crimes::numbered crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f0b080
ported	f4_gameplay::crime::list::Crimes::against crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f0b0d0
ported	f4_gameplay::crime::list::Crimes::of_kind crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f0b210 0x140f0b260
ported	f4_gameplay::crime::persuasion::Bribes::price crates/f4-oracle/tests/factions.rs::bribes_and_threats_work_alike	0x140d8bdc0
ported	f4_gameplay::crime::persuasion::Threats::work crates/f4-oracle/tests/factions.rs::bribes_and_threats_work_alike	0x140d8bee0
ported	f4_gameplay::factions::vendors::trades crates/f4-oracle/tests/factions/possessions.rs::vendors_trade_the_same	0x140d7ee00 0x140dd9570 0x140dd9880
ported	f4_gameplay::factions::vendors::is_open crates/f4-oracle/tests/factions/possessions.rs::vendors_trade_the_same	0x140dcd290
ported	f4_gameplay::factions::friends::OwnerFriends::change crates/f4-oracle/tests/factions/possessions.rs::friends_allow_the_same	0x140eb72d0 0x140eb7400
ported	f4_gameplay::factions::friends::OwnerFriends::favor crates/f4-oracle/tests/factions/possessions.rs::friends_allow_the_same	0x140eb7540
ported	f4_gameplay::crime::ownership::Ties::allow crates/f4-oracle/tests/factions/possessions.rs::friends_allow_the_same	0x140eb7620
ported	f4_gameplay::factions::is_too_close crates/f4-oracle/tests/factions/possessions.rs::the_same_people_are_too_close	0x140dac410
ported	f4_gameplay::factions::attacks_for_nothing crates/f4-oracle/tests/factions/possessions.rs::the_same_people_attack_for_nothing	0x140d90bd0
dropped	a write into a hash table of the original, which a HashMap takes over	0x140ed42a0 0x140ed4470 0x140ed4630
dropped	empty in the game for everybody but the player	0x140deb8d0 0x140deece0 0x140df2a70
dropped	whether a flag is set, which is a field of Offense	0x140e2cc60 0x140e447f0 0x140e701a0
```

These functions of other slices are ported and tested here too. Their rows are not ours, so they still have to be marked:

```text
ported	f4_gameplay::crime::Crime::new crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140f4fff0
ported	f4_gameplay::crime::law::Law::forget crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f501a0 0x140f505c0
ported	f4_gameplay::crime::list::Crimes::is_known_to crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f50380
ported	f4_gameplay::crime::Crime::tell crates/f4-oracle/tests/factions.rs::witnesses_react_alike	0x140f50410
ported	f4_gameplay::crime::list::Crimes::forget_witness crates/f4-oracle/tests/factions.rs::people_who_leave_are_forgotten_alike	0x140f504f0
ported	f4_gameplay::crime::law::Law::is_over crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f507b0
ported	f4_gameplay::crime::CrimeKind::is_violent crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140f50a50
ported	f4_gameplay::crime::grudges::Grudges::is_enemy crates/f4-oracle/tests/factions.rs::factions_make_peace_alike	0x1405a5510
ported	f4_gameplay::crime::law::Law::make_enemy crates/f4-oracle/tests/factions.rs::factions_make_peace_alike	0x1405a55c0
ported	f4_gameplay::crime::fines::ignores crates/f4-oracle/tests/factions.rs::crimes_cost_the_same	0x1405a5690
ported	f4_gameplay::factions::shares_crimes crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x1405a56e0
ported	f4_gameplay::crime::grudges::Grudges::count crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x1405a5710 0x1405a5750
ported	f4_gameplay::crime::law::Law::resist crates/f4-oracle/tests/factions.rs::players_who_resist_are_treated_alike	0x1405a6080
ported	f4_gameplay::crime::law::Law::set_resisting crates/f4-oracle/tests/factions.rs::players_who_resist_are_treated_alike	0x1405a60d0
ported	f4_gameplay::crime::grudges::Grudges::is_resisted crates/f4-oracle/tests/factions.rs::players_who_resist_are_treated_alike	0x1405a60f0
ported	f4_gameplay::factions::Member::factions crates/f4-oracle/tests/factions.rs::people_are_in_the_same_factions	0x140147ea0
ported	f4_gameplay::crime::ownership::Trifles::may_use crates/f4-oracle/tests/factions/possessions.rs::the_same_people_may_use_things	0x14047f770
ported	f4_gameplay::factions::relationships::Level::from_rank crates/f4-oracle/tests/factions.rs::levels_are_worth_the_same	0x1405888d0
ported	f4_gameplay::factions::relationships::Relationships::set_level crates/f4-oracle/tests/factions.rs::people_think_the_same_of_each_other	0x140588910
ported	f4_gameplay::factions::relationships::Values::value crates/f4-oracle/tests/factions.rs::levels_are_worth_the_same	0x140588d10
ported	f4_gameplay::factions::relationships::Favors::value crates/f4-oracle/tests/factions.rs::levels_are_worth_the_same	0x140588d30
```

## Still `todo`, and slices that should follow

- **What people do when alarmed** (with the packages that the game makes itself, slice 31): `InitiateAlarm`, the warnings (`InitiateStealWarning`, `InitiatePickPocketWarning`, `InitiateWarnToLeavePackage`), `InitiateTresPassPackage`, `InitiateAggroRadiusGuardPackage`, `SetTrespassing`, `ProcessAlarm` of all levels.
- **How an alarm spreads**: `CallforHelpQueued`, `FindActorsToRespondCrimeAlarmVisitor`, `FindDoorsToSendYellAlarm`. It sets `Crime::is_reported`, `guards_respond` and `is_taken_over`, and how many guards come.
- **Whom the AI fights, helps, avoids, watches or listens to**: `CheckShould*`, `ComputeIsAggroRadiusViolated`. These give `People::would_attack` and `would_help`. `is_too_close` and `attacks_for_nothing` are for them.
- **Attitudes that are remembered** for a while (`ClearCachedFactionFightReaction`, `UpdateCachedFactionData`), if measuring shows that they are needed.
- **Giving up**: `AttemptYield`, `YieldRequest`, `CheckGetAwayFromGuards`, `IsInCombatWithGuard`. `Law::take_recent` and `remember_again` are for them.
- **Prison and fines**: `GoToPrison`, `ServePrisonTime`, `PayFine`, `SetEscaping`, with items and travel. `Law::settle` is the part of crimes.
- **Player**: `AttemptPickpocket`, its warnings and their time, `ModWarnToLeave`, and when a friendship begins (`AddRemoveRelationsonOwnershipFactionsToPlayer`).
- **Is it a crime to use this?** `TESObjectREFR::IsCrimeToActivate` puts `ownership`, extra data and values together. It is the next small step.
- **Which faction somebody sells for** (`CalculateCurrentVendorFaction`, `FindOwnerSellsObject`): `vendors::is_open` with conditions and the vendor's place.
- **Bounties of others than the player** (`TESFaction::SetCrimeGoldValue` and the `Actor_*CrimeGoldValue` that call them).
- **Not about crime, though the list has them**: rumors (slice 30), sources of events, `RPickEndClosure`, `NotifyActorLoaded`, `InitTweeningCorrection`, `NotifyGuardAboutActivation`, `GetAllowPickpocket`, and the setup of two lists for prisons and doors.
