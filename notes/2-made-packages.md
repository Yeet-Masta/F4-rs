# 2-made-packages: packages that the game makes, and what people do without a tree (AI31, AI32)

Slices 31 and 32 of `notes/2-ai-map.md`. No new dependency. It begins at `claude/2-train14`.

**Not complete.** 157 of the 231 rows that were open are done, and 74 are still `todo`. 16 of those belong to patrols, which the running task `2-procedures-walk` has ported. What else is missing, and what it is worth, is under "What is not done".

## What is there

All packages of files have steps in a tree. The game still makes some of the older kinds itself, for example if somebody flees. These remember things of their own, and people do them with functions that know no tree.

`f4_ai::packages::made`, what they remember:

- **`Memory`** belongs to a package: `Alarm` (which crimes), `Escape` (from whom, through which door, to whom), `Eviction` (how often a trespasser was warned), `Spectacle` (which fights somebody watches, where their middle is, and what somebody says about them).
- **`Duty`** belongs to the person who does it: `GuardDuty` and `EscortDuty`. Patrols are in `2-procedures-walk`.
- Both are written into saves and read from them with the bytes of the game (`saves.rs`).
- **How they begin**: `Flight::begin`, `Bystander::interest`, `MadePackage::follow_escort`, `MadePackage::come_to_player` with `Occupation`, and `Escape::find_door`.

`f4_ai::packages::old`, what people do:

- **`steps`**: the 56 steps, which of them each action has, and `chore`: what somebody does for a step by how closely the game looks at them. This is the choice by type.
- **What each step does**: `watch_fight`, `guard`, `warn`, `flee`, `keep_away`, `follow`, `pursue`, `aside` (stepping aside, waiting, coming up for air, getting out of power armor), and `custom`, which runs the packages with a tree.
- **`followers`**: who follows or escorts whom, who waits, who comes along, and where they appear behind a door.

Each gives back what the person does as a list of `Deed`s in the order of the original, or hands them one by one to a small trait if one of them has an answer that matters. Nothing calls them yet.

## Does the game still reach it?

Found by reading everybody who makes a package: all those of files are of the kind with steps, and the game makes only the kinds that lead to the actions in `Action::is_made`.

| Step | In sight | Near | Far | Reached by |
|---|---|---|---|---|
| Custom | ported | the same | the same | every package of a file |
| Guard | ported | does nothing | the same as in sight, without the watching | a guard who sees somebody in an area of a procedure |
| Warn | ported | nothing | nothing | trespassing, a theft, a hand in a pocket |
| TakeBackItem | ported | goes on | goes on | an alarm, a theft |
| Pursue | as near | ported | ported | an alarm, trespassing |
| Alarm | other slice | other slice | other slice | an alarm |
| ObserveCombat | ported | nothing | nothing | a fight. Hardly ever, see below |
| Flee | ported | ported | ported | a fight, and guards who are too timid to attack |
| FleeWithoutCombat | ported | ported | ported | one of the steps of an alarm |
| Follow | **todo** | ported | ported | an escort, somebody who comes to the player to talk |
| AvoidReference, MovementBlocked, Surface, ClearPowerArmorExit | ported | goes on or the same | goes on or nothing | something in the way, water, armor. `MovementBlocked` only if `bUseMovementBlockedPackage` is on, which it is not |
| Land | **todo** | goes on | goes on | flying creatures |
| Travel | **todo** | **todo** | `AIProcess::ProcessTravel` only | dialogue, talking to the dead, mounting, the player at a door |
| Acquire, and with it Activate, BuyObject, Steal | **todo** | **todo** | **todo** | only `UseWeapon`, which only a command of the console or a script asks for |
| UseWeapon | nothing | ported | ported | the same |
| Wander, Eat, Escort, CreateFollow, Accompany, WaitInAmbush, UseItemAt, UseIdleMarker, Notify | never | never | never | nobody: these are left from games before this one, and dropped |

Also never called: the two functions that lock and unlock the doors of a place, and `AddAvoidPathingArea`, which stays `todo`.

**Spectators hardly exist.** `InitiateSpectator` asks whether somebody is near the fight before the package knows any fight. Its middle is still the origin then, so only people within 2,000 units of the middle of the world or the room begin to watch. In rooms this is often so, and outdoors almost never. `Bystander::interest` does the same.

## Proof

`crates/f4-oracle/tests/made_packages/`, 40 tests that need the game's executable (profile `exe`; `pdb` was only read). In all of them the functions of the game run on people, packages and processes made up by the test, next to ours, over random worlds. What they ask others to do is replaced by stand-ins that write it down; then **everything that they did, in order, and everything that they remember afterwards** is compared, bit for bit.

| File | What it compares | Cases in the usual run |
|---|---|---|
| `spectacle.rs` | The fights that somebody watches, their middle and radius, over 40 steps each; when they speak | 300 to 1,500 |
| `escape.rs` | From whom somebody flees over many steps: who is added, forgotten, closest, and what ways avoid | 1,500 |
| `duties.rs` | Who follows an escort, over 40 steps | 1,500 |
| `saving.rs` | The bytes of saves, in both directions, for the four packages and two duties; the crimes of an alarm | 1,500 |
| `steps.rs` | The steps of all actions, and what a whole frame of the game does for each step at each level of attention | all |
| `beginnings.rs`, `joining.rs` | Who begins to watch or to flee, through which door, and who follows | 8,000 to 20,000 |
| `doings.rs`, `guards.rs`, `shy.rs`, `pursuits.rs`, `flights.rs`, `terror.rs`, `customs.rs` | One step each | 500 to 40,000 |
| `followers.rs` | Who follows whom, the whole company, and the places behind a door | 5,000 to 20,000 |

With `F4_ALL_PACKAGES=1` there are 30 times as many: up to 1.2 million for each. The final version passed all of them in release. Each test ran in a process of its own, as the tests never free what stands for the game's objects. The long run found what the usual one had not: that a test had replaced the game's question whether somebody lies, and the row about a package about nobody for CHANGES.md below.

14 more tests in `f4-ai` have numbers worked out by hand, and run without the game.

**Planted errors:** 40 different ones in all modules, one at a time. All were found, each by a test of the function that it was in. Two things came up besides, and are repaired:

- Run in one process, a test could fail because of what another one had left behind in a person, and the player had too little room for what belongs only to players. Each test begins with the same people now, and all 40 pass with threads, one by one, and in a random order.
- `GuardDuty::since_warning` was named as if it counted down, and `Escape::safe_seconds` as if it were about speaking. Both only came out when the function that uses them was compared.

## Not tested, or not against the game

- **What the deeds do.** That somebody fights, speaks, sets out or plays an animation is compared as "this happens now".
- **The answers of others are random**, the same for both sides: whether somebody is seen, has arrived, resists arrest. Whether the game gives the right ones is for those who port them.
- **How the game finds somebody new for a guard to warn** is given to ours. `Search` of `2-procedures-guard` is compared there.
- `Following::comes_along` does not let people choose another package first, as the game does. Its documentation says so.
- In `surface`, the direction of the leader is compared up to 0.01 units, as the one who gives it turns it.
- People who are visible are not left behind in the test of `line_up`: `Companion::comes` says it.
- `Flight::begin` for a cell, with the flag for "in no fight", compares flags but not the style of combat.
- A turn in which the game lets an hour pass at once (`UpdateHigh` and `UpdateMiddleHigh` for resting) is not here.

## Decisions

- **Deeds are a list and not calls**, as crimes do it. So no step needs combat, dialogue or animation, and the order can be tested.
- **A trait only where an answer matters within the same frame**: whether a fight begins, whether there is a way.
- **Who is gone is nobody.** The original keeps a handle until somebody looks.
- **`Attention` is that of saves** (`f4_save::actor`), so that there is no second enum for it.
- **Errors of the original that one can notice are kept**: people near the player who avoid something flee when they are far enough away already, and that from themselves (`keep_away_near`); guards compare angles without bringing them to the same turn, so that they may not warn who stands just beside north; waiting for room ends at midnight; who flees with a refuge can ask for a way without saying where to.

### Shared files that changed

The brief has one slice own `made*` and `old*`. These needed a line outside:

- `choose/chosen.rs`: `MadePackage::memory`, and `Chosen::made_mut` to change it.
- `choose/errand.rs`: `Errand::duty`.
- `choose/saves.rs`: made packages and errands are saved with both, through `made::Archive`. A package about a trespasser is saved by its number only, as its body belongs to the trespasser.
- `tree/guard.rs`: `distance_squared` and `there` can be used in all of `packages`.
- `crates/f4-oracle/tests/package_choice.rs`: gives `Archive`, and compares the new kinds too.

## Rows for CHANGES.md

| What | Original | Here |
|---|---|---|
| A fight of which no position was ever known | Ways avoid whatever was in memory | They avoid nothing |
| A crime in an alarm that is in no list any more, in a save | Written as the first crime of its kind | Left out |
| The refuge of somebody who flees | Is compared with the person themself when the closest danger is looked for | Is not |
| Somebody who flees from one who is gone, with a package about nobody | It turns to the next danger only if something looked for the gone one before | It stays about nobody |
| Disabled and deleted people | Some functions count the one as there and some the other | Both are not there |

Kept, and worth a fix later: spectators only near the origin (above); a second fighter joins with the opponent of the *onlooker* and not of the fighter; the crimes of an alarm come back from a save in the opposite order.

## What is not done

| Rows | What | Why it matters |
|---|---|---|
| `ProcessTravel_High`, `_MiddleHigh` and the choice between them (12 KB) | Going somewhere without a tree: stairs of doors, horses, groups | Mounting, talking to the dead |
| `ProcessFollow_High` (5.7 KB) | Following in sight | People who come to the player to talk |
| `ProcessLand_High` (2.4 KB) | Landing | Flying creatures. Needs ways through the air |
| `ProcessActivate_*`, `ProcessAcquire_*`, `ProcessBuyObject_*`, `ProcessSteal_High` (15 KB) | Fetching and using things | Nobody but a command reaches them. They could be dropped, if `UseWeapon` by command is given up |
| `SetPlayerTeammate`, `AddFollower`, `HasFollower`, and seven functions of the player and of `ProcessLists` that go through the lists of followers | Who is in these lists | The lists have no home here yet |
| `AdjustTeleportLocationForFollowers`, `GetObjectBeingEscorted`, `ShouldEscortPlayerToRef`, `WaitforPlayerAtJailMarker`, `InitiateNewFlee`, `ActivatedReference`, `CanUseIdle` | Single questions | |
| `Crime::SaveGame`, `LoadGame` and the constructor for it; the event for a trespass | | For whoever wires `f4_gameplay::crime` into saves |

### Slices that should follow

1. **Following and travelling in sight** (`ProcessFollow_High`, `ProcessTravel_*`, 18 KB). `2-procedures-walk` has the pace and the waypoints, so it should be merged first.
2. **The lists of followers**, with teammates and teleporting: 20 rows, about 6 KB.
3. **Crimes in saves**, 1.6 KB.
4. **Landing**, together with flying.
5. Wiring: whoever moves people calls `chore`, then the function for the step, and does the deeds.

## Ledger

157 rows, with `cargo xtask mark -`:

```text
ported	f4_gameplay::crime::Crime::new crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140f4fff0
ported	f4_gameplay::crime::law::Law::forget crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f501a0 0x140f505c0
ported	f4_gameplay::crime::list::Crimes::is_known_to crates/f4-oracle/tests/factions.rs::crimes_are_found_alike	0x140f50380
ported	f4_gameplay::crime::Crime::tell crates/f4-oracle/tests/factions.rs::witnesses_react_alike	0x140f50410
ported	f4_gameplay::crime::list::Crimes::forget_witness crates/f4-oracle/tests/factions.rs::people_who_leave_are_forgotten_alike	0x140f504f0
ported	f4_gameplay::crime::law::Law::is_over crates/f4-oracle/tests/factions.rs::crimes_are_forgotten_alike	0x140f507b0
ported	f4_gameplay::crime::CrimeKind::is_violent crates/f4-oracle/tests/factions.rs::attacks_have_the_same_consequences	0x140f50a50
ported	f4_ai::packages::made::Memory::new crates/f4-oracle/tests/made_packages/saving.rs::packages_have_the_same_bytes_in_saves	0x140f51030 0x140f51070 0x140f591c0 0x140f5bc80
ported	f4_ai::packages::made::alarm::Alarm::add crates/f4-oracle/tests/made_packages/saving.rs::alarms_are_about_the_same_crimes	0x140f51320
ported	f4_ai::packages::made::alarm::Alarm::is_about crates/f4-oracle/tests/made_packages/saving.rs::alarms_are_about_the_same_crimes	0x140f51430
ported	f4_ai::packages::made::saves::Memory::save crates/f4-oracle/tests/made_packages/saving.rs::packages_have_the_same_bytes_in_saves	0x140f51460 0x140f55540 0x140f5be50 0x140f5a5b0 0x140f58d80
ported	f4_ai::packages::made::saves::Memory::load crates/f4-oracle/tests/made_packages/saving.rs::packages_have_the_same_bytes_in_saves	0x140f51580 0x140f55820 0x140f5bf70 0x140f5a770 0x140f58ff0
ported	f4_ai::packages::made::duties::EscortDuty::add crates/f4-oracle/tests/made_packages/duties.rs::escorts_count_the_same_people	0x140f534b0
ported	f4_ai::packages::made::duties::EscortDuty::count crates/f4-oracle/tests/made_packages/duties.rs::escorts_count_the_same_people	0x140f53660
ported	f4_ai::packages::made::duties::Duty::new crates/f4-oracle/tests/made_packages/saving.rs::duties_have_the_same_bytes_in_saves	0x140f53380 0x140f56900
ported	f4_ai::packages::made::saves::Duty::save crates/f4-oracle/tests/made_packages/saving.rs::duties_have_the_same_bytes_in_saves	0x140f53580 0x140f56a10
ported	f4_ai::packages::made::saves::Duty::load crates/f4-oracle/tests/made_packages/saving.rs::duties_have_the_same_bytes_in_saves	0x140f56bc0
ported	f4_ai::packages::made::begin::Flight::package crates/f4-oracle/tests/made_packages/beginnings.rs::people_begin_to_flee_the_same	0x140f53c40
ported	f4_ai::packages::made::begin::Flight::begin crates/f4-oracle/tests/made_packages/beginnings.rs::people_begin_to_flee_the_same	0x140d956f0 0x140f54ec0
ported	f4_ai::packages::made::begin::Escape::find_door crates/f4-oracle/tests/made_packages/beginnings.rs::people_flee_through_the_same_doors	0x140f545f0 0x140f54f10
ported	f4_ai::packages::made::escape::Escape::add crates/f4-oracle/tests/made_packages/escape.rs::people_flee_from_the_same	0x140f54d30
ported	f4_ai::packages::made::escape::Escape::remove crates/f4-oracle/tests/made_packages/escape.rs::people_flee_from_the_same	0x140f54d50
ported	f4_ai::packages::made::escape::Escape::forget_harmless crates/f4-oracle/tests/made_packages/escape.rs::people_flee_from_the_same	0x140f54700
ported	f4_ai::packages::made::escape::Escape::is_pointless crates/f4-oracle/tests/made_packages/escape.rs::people_flee_from_the_same	0x140f54900
ported	f4_ai::packages::made::escape::Escape::hazards crates/f4-oracle/tests/made_packages/escape.rs::people_flee_from_the_same	0x140f55350 0x140f55b40
ported	f4_ai::packages::made::escape::Escape::closest crates/f4-oracle/tests/made_packages/escape.rs::people_flee_from_the_same	0x140f54a20
ported	f4_ai::packages::made::spectacle::Spectacle::watch crates/f4-oracle/tests/made_packages/spectacle.rs::people_watch_the_same_fights	0x140f59dd0 0x140f58a60
ported	f4_ai::packages::made::spectacle::Spectacle::update crates/f4-oracle/tests/made_packages/spectacle.rs::people_watch_the_same_fights	0x140f59490 0x140f58b60
ported	f4_ai::packages::made::spectacle::Spectacle::forget crates/f4-oracle/tests/made_packages/spectacle.rs::people_watch_the_same_fights	0x140f5a0b0
ported	f4_ai::packages::made::spectacle::Spectacle::is_complete crates/f4-oracle/tests/made_packages/spectacle.rs::people_watch_the_same_fights	0x140f59470
ported	f4_ai::packages::made::spectacle::Spectacle::reaches crates/f4-oracle/tests/made_packages/spectacle.rs::people_watch_the_same_fights	0x140f59d60
ported	f4_ai::packages::made::spectacle::Spectacle::hazards crates/f4-oracle/tests/made_packages/spectacle.rs::people_watch_the_same_fights	0x140f5a2d0 0x140f590e0
ported	f4_ai::packages::made::spectacle::Spectacle::find_center crates/f4-oracle/tests/made_packages/spectacle.rs::fights_have_the_same_center	0x140f5a890
ported	f4_ai::packages::made::spectacle::Spectacle::comment crates/f4-oracle/tests/made_packages/spectacle.rs::people_speak_about_fights_at_the_same_time	0x140f59a90
ported	f4_ai::packages::made::spectacle::Spectacle::attraction crates/f4-oracle/tests/made_packages/spectacle.rs::people_speak_about_fights_at_the_same_time	0x140f59c70
ported	f4_ai::packages::old::warn::warn crates/f4-oracle/tests/made_packages/doings.rs::people_warn_the_same	0x140f5be40 0x140e5e6f0
dropped	fills, copies or frees a list of the game, which is a Vec here	0x140e6d710 0x140f187e0 0x140f56600 0x140f5b3d0 0x140f5b550 0x140f5b600 0x140f5b9a0 0x140f5b6a0
dropped	frees what a package or the one who does it remembers, which Rust does itself	0x140f510d0 0x140f533c0 0x140f592b0 0x140f5c810 0x140f52380 0x140f52790
dropped	copies what a package remembers, which is Clone here	0x140f511a0 0x140f59360
dropped	sets or reads single fields of f4_ai::packages::made	0x140f5a570 0x140f5a5a0 0x140f55300 0x140f56df0 0x140f56ee0 0x140f56d80 0x140f56e10
dropped	says of which kind it is, which is an enum here	0x140f52800 0x140f53b20 0x140f57370
dropped	does nothing, or always says no	0x140f516d0 0x140f5c970 0x140ee3be0
dropped	reads the value of a stolen thing, which is a field here	0x140f51020
dropped	visits everybody of whom the game keeps lists, which f4_gameplay::crime::law does by key	0x140f51a80
ported	f4_ai::packages::made::begin::Bystander::interest crates/f4-oracle/tests/made_packages/beginnings.rs::people_begin_to_watch_fights_the_same	0x140d95240
ported	f4_ai::packages::made::join::MadePackage::follow_escort crates/f4-oracle/tests/made_packages/joining.rs::people_follow_an_escort_the_same	0x140e29f90
ported	f4_ai::packages::made::join::MadePackage::come_to_player crates/f4-oracle/tests/made_packages/joining.rs::people_come_to_the_player_the_same	0x140e39650
ported	f4_ai::packages::old::watch_fight::watch_fight crates/f4-oracle/tests/made_packages/doings.rs::people_watch_fights_the_same	0x140e3abd0
ported	f4_ai::packages::old::aside::surface crates/f4-oracle/tests/made_packages/doings.rs::people_come_up_the_same	0x140e5aa80
ported	f4_ai::packages::old::aside::clear_power_armor_exit crates/f4-oracle/tests/made_packages/doings.rs::people_leave_their_armor_the_same	0x140e5b540
ported	f4_ai::packages::old::warn::TakeBack::go_on crates/f4-oracle/tests/made_packages/doings.rs::people_take_things_back_the_same	0x140e5e190
ported	f4_ai::packages::old::guard::GuardDuty::guard crates/f4-oracle/tests/made_packages/guards.rs::guards_go_on_the_same	0x140e47d80
ported	f4_ai::packages::old::guard::GuardDuty::watch crates/f4-oracle/tests/made_packages/guards.rs::guards_warn_and_attack_the_same	0x140e5ca40 0x140e43f90
ported	f4_ai::packages::old::keep_away::Shy::keep_away crates/f4-oracle/tests/made_packages/shy.rs::people_keep_away_the_same_in_sight	0x140e54a30
ported	f4_ai::packages::old::keep_away::Shy::keep_away_near crates/f4-oracle/tests/made_packages/shy.rs::people_keep_away_the_same_nearby	0x140e80940
ported	f4_ai::packages::old::keep_away::Shy::keep_away_far crates/f4-oracle/tests/made_packages/shy.rs::people_keep_away_the_same_far_away	0x140e2fa20
ported	f4_ai::packages::old::keep_away::flee_far crates/f4-oracle/tests/made_packages/shy.rs::people_stop_to_flee_the_same_far_away	0x140e2aa30
ported	f4_ai::packages::old::steps::use_unseen crates/f4-oracle/tests/made_packages/shy.rs::people_use_things_the_same_far_away	0x140e30010
ported	f4_ai::packages::old::steps::chore crates/f4-oracle/tests/made_packages/steps.rs::people_do_the_same_for_each_step	0x140e2fb20 0x140e310b0
dropped	chooses by the level of attention, as f4_ai::packages::old::steps::chore does	0x140e2a9e0 0x140e2aa10
ported	f4_ai::packages::old::follow::Follower::follow_far crates/f4-oracle/tests/made_packages/pursuits.rs::people_follow_the_same_far_away	0x140e2ee10
ported	f4_ai::packages::old::follow::Follower::follow_near crates/f4-oracle/tests/made_packages/pursuits.rs::people_follow_the_same_nearby	0x140e7e530
ported	f4_ai::packages::old::pursue::pursue_far crates/f4-oracle/tests/made_packages/pursuits.rs::people_pursue_the_same_far_away	0x140e2f020
ported	f4_ai::packages::old::pursue::pursue_near crates/f4-oracle/tests/made_packages/pursuits.rs::people_pursue_and_arrest_the_same_nearby	0x140e7ec20
ported	f4_ai::packages::old::flee::Escape::flee_near crates/f4-oracle/tests/made_packages/flights.rs::people_flee_the_same_nearby	0x140e7f1b0
ported	f4_ai::packages::old::followers::is_waiting crates/f4-oracle/tests/made_packages/followers.rs::people_follow_the_same_people	0x140d72820
ported	f4_ai::packages::old::followers::Following::follows_anybody crates/f4-oracle/tests/made_packages/followers.rs::people_follow_the_same_people	0x140d97480
ported	f4_ai::packages::old::followers::Following::follows crates/f4-oracle/tests/made_packages/followers.rs::people_follow_the_same_people	0x140da6f10
ported	f4_ai::packages::old::followers::Following::is_escorting crates/f4-oracle/tests/made_packages/followers.rs::people_follow_the_same_people	0x140da7080
ported	f4_ai::packages::old::followers::Following::comes_along crates/f4-oracle/tests/made_packages/followers.rs::people_follow_the_same_people	0x140ea2040
ported	f4_ai::packages::old::followers::Following::follows_closely crates/f4-oracle/tests/made_packages/followers.rs::people_follow_the_same_people	0x140ea2270
ported	f4_ai::packages::old::followers::company crates/f4-oracle/tests/made_packages/followers.rs::the_same_people_come_along	0x140d85b20
ported	f4_ai::packages::old::followers::line_length crates/f4-oracle/tests/made_packages/followers.rs::the_same_people_come_along	0x140d85e50
ported	f4_ai::packages::old::followers::line_up crates/f4-oracle/tests/made_packages/followers.rs::followers_appear_at_the_same_places	0x140d852d0
dropped	is the line_length of the whole company, with Spacing::behind (f4_ai::packages::old::followers)	0x140d85d90
dropped	sets or reads one field of AIProcess	0x140e2a270 0x140e2a290 0x140e2a2f0 0x140e2a300 0x140e2a380 0x140e2a510 0x140e2afd0 0x140e2aff0 0x140e2b830 0x140e34ac0 0x140e37850 0x140e37870 0x140e3a380 0x140e3cc90 0x140e3ccc0 0x140e72a10 0x140e72a30
dropped	no function of the game calls it	0x140e27f60 0x140e28030
dropped	is never reached: no file has a package of this older kind, and the game makes none (f4_ai::packages::rules::kind::Action::is_made)	0x140e5dcd0 0x140e58310 0x140e30650 0x140e5ebc0 0x140e590c0 0x140e82780 0x140e30a70 0x140e81880 0x140e5d180 0x140e57110 0x140e5ef50 0x140e7c950
ported	f4_ai::packages::old::aside::StepAside::go_on crates/f4-oracle/tests/made_packages/doings.rs::people_step_aside_the_same	0x140e5b800
ported	f4_ai::packages::old::aside::wait_for_room crates/f4-oracle/tests/made_packages/doings.rs::people_wait_as_long	0x140e817d0
ported	f4_ai::packages::old::custom::do_steps crates/f4-oracle/tests/made_packages/customs.rs::people_do_steps_the_same	0x140e307b0
ported	f4_ai::packages::old::flee::Escape::flee_in_sight crates/f4-oracle/tests/made_packages/terror.rs::people_flee_the_same_in_sight	0x140e503b0
```
