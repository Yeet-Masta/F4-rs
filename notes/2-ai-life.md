# 2-ai-life: life and death (AI10)

Slice 10 of `notes/2-ai-map.md`. Begun at `claude/2-train9`, which is in `main` now. No new dependency, and no shared type is changed.

## What is there

All of it is in `f4_ai::life`. Nobody calls it yet: the running game has no actors with processes.

| Type | What |
|---|---|
| `Life` | What is kept for one actor: `LifeState`, `Protection`, killer, murder, how long they stay down, when they died. `Near` and `Close` are there only while the game looks at them closely enough, as in the original |
| `ActorLife` | That together with what one has to know for a moment (`Subject`, `Rules`), and all that changes it: `set_state`, `fall_down`, `get_up`, `set_unconscious`, `set_restrained`, `set_reanimated`, `ask_to_kill`, `kill`, `finish_death`, `end_dying`, `harm`, `resurrect`, `reset`, `clear_body`, and the waiting: `wait_to_die`, `wait_to_get_up`, `wait_for_death`, `age_body` |
| `Deed`, `News`, `Animation` | What others have to do, in the order of the original. 131 deeds |
| `Others` | The trait through which they hear of it. Four functions: do this, play that, how is this person, a random number |
| `Deferral` | Deaths that a script or an animation holds back |
| `Commands` | Who commands whom, how many one can command, and who has to go |
| `Wetness`, `Depths`, `Swimmer`, `SwimTraits` | How deep somebody is in water, for how long they hold their breath, drowning, and who may swim |
| `BodyRemover`, `BodyTraits`, `Living` | Which dead bodies go when there are too many, and the list of who lives |
| `Posture` | How somebody moves, flies, lies and stands, and what is with weapon and gun: `ActorState` of the original, and what saves have of it |
| `Immunity`, `PlayerImmunity` | Whom nothing harms, such as ghosts |
| `Visibility`, `Fading` | Appearing and vanishing, at doors and for good |

**How long it takes.** Dying: 3 seconds (`fDyingTimer`), or as long as the animation for those without a ragdoll, or none for those who go limp. Down: 30 seconds if the player fights them, otherwise 10. Death held back by an animation: 15 seconds. Dead bodies: one goes every 10 seconds if 15 lie around, or as many as necessary every 2.5 seconds if the scene is busy and 25 people are near.

**What surprised:**

- Only the player drowns. Others swim up in time, and if they cannot, nothing happens.
- Somebody down who can be killed after all counts as standing with the first damage, without getting up: the state is written directly, and nobody hears of it.
- Reanimated bodies have no protection, and no second set of death items.
- `UpdateWhenAIControlledOrDead` also is what loads the last save 5 seconds after the player died (`fPlayerDeathReloadTime`).

## Proof

`crates/f4-oracle/tests/life/`, all with the game's own functions (C1), 16 tests. Profiles `exe`, and `saves` for one of them; `pdb` was for reading, and `plugins` was not needed. All of it takes 2 s in release.

| Test | Compared |
|---|---|
| `deaths::the_same_follows_from_lives_and_deaths` | Random people go through 1 to 5 of 19 kinds of acts each (kill, harm, fall down, pass out, come back, be reset and others), with random settings. After each: every call to others in the same order with the same arguments, the answer, and every field of `Life`. 60,000 people; 2,500,000 were run once in release. It requires that all 188 kinds of acts, deeds, news and animations occur, with their variants counted one by one |
| `commands::the_same_people_obey` | 120,000 random commands among 6 people: who obeys whom, in which order the lists are, and which effects are dispelled |
| `fading::people_fade_the_same` | 40,000 people with 8 steps each |
| `bodies::the_same_bodies_go`, `the_same_people_live` | Crowds of up to 45 people over several looks; the list of the living after each change |
| `water::people_drown_the_same` | **The whole of `Actor::Update`** runs, with what is not about water replaced: 12 frames for each of about 10,000 people |
| `water::the_same_may_swim`, `depth_is_a_part_of_the_height` | All combinations; random numbers |
| `posture::*` | What the game writes for 20,000 random postures and reads again; what guns, weapons and speeds do; all ways to be immune. And without the game: the 5,203 actors in the owner's saves who do not think keep their numbers |
| `states::*` | All states; how long ago a death was; who may be reset; how much is restored |

10 tests in `f4-ai` have numbers worked out by hand, and run in CI.

101 errors were planted, in all files of the module that have rules. 97 were found at once, among them two deeds in the wrong order, `<` for `<=`, a wrong setting and a missing condition. 4 were missed:

- One changed nothing: half of a condition in `set_state` was not needed, and is gone.
- Who is dead already has the largest number of seconds left. A test with numbers by hand has it now.
- Limits of followers that end in exactly one half, and a protection of the player that ends at exactly 0 seconds. The random numbers never were that. Both are tested now.

These three are found now.

**What the comparison cannot show:**

- Some deeds are only a bit that the original writes, and no call: `EndKillMove`, `StandNormally`, `ForgetPosture`, `MarkDown`, `MarkPlayerDead`, `UseFurnitureAtOnce`, `RestoreLook`. That they happen is compared, but not when.
- Where the original calls several functions for one deed, the test looks at one of them. What the functions do that are replaced is not compared: that is for their own slices.
- `wait_to_die` and `wait_to_get_up` are in the middle of `AIProcess::UpdateHigh` and `Actor::Process`, which need far more of a person than there is here. They were read, and are tested with numbers by hand.
- Nothing was seen in a running game, as nothing calls it.

## What `Actor::Update` does, in its order

For the frame of an actor with a model in an attached cell (`0x140d7b020`). Nothing happens for others. Read from the C++, and the list of calls from the machine code. **Here** says what exists for it in this branch.

| | What | Here |
|---:|---|---|
| 1 | A frame of 900 seconds or more is skipped, and the next one is forced | |
| 2 | After loading, somebody who is down begins that animation at once (`ActionInstantInitializeToBaseState`) | |
| 3 | Trespassing (`SetTrespassing`) | |
| 4 | Who has no scene any more is in no dialogue with the player | |
| 5 | Sprinting (`UpdateSprinting`) | |
| 6 | The walking capsule: how far the camera is, for all but the player; whom a blow in an animation sticks to | |
| 7 | A scene hears of an action, if one waits | |
| 8 | Copies of projectiles are kept ready | |
| 9 | Eyes open, or closed for those who sleep or are unconscious | `Deed::CloseEyes` |
| 10 | Limbs that came off are hidden, slower in V.A.T.S. | `f4_scene::limbs` |
| 11 | Who is not the player and does not fight sneaks or stands, as the package, a script, or the player whom they follow wants it | |
| 12 | **Water**, only if no menu is open, they live, and the player's camera is not at furniture: | |
| 12a | How deep the lowest point is, which is that of the ragdoll if there is one | `Depths::depth` |
| 12b | Nothing more for passengers of a mount, unless they leave the water | |
| 12c | The player swims: scripts hear of it. Notes about feet and neck | `Wetness::update`, `Splash` |
| 12d | Whether the navigation mesh is one of water, for those near | `SwimTraits::is_in_water` takes it |
| 12e | The water's magic begins or ends | `Splash::Enters`, `Leaves` |
| 12f | Gasping, holding the breath, drowning, going up | `Wetness::update`, `Splash` |
| 12g | What the capsule does: float, walk on water (`WaterWalking`), swim, stand, fall. `SetSwimming`, armor that is taken off or put on again | `Depths::has_to_swim` |
| 12h | The splash after a fall, louder for a faster one | |
| 13 | **Dying**: no way to go any more, eyes closed if they do not speak, and the body keeps its place once 9 seconds of play have passed since the last look, or the face is still | `Deed::StopWalking`, `CloseEyes`, `MarkBodyPlaced` |
| 14 | **Dead**: counts the seconds since then | `ActorLife::age_body` |
| 15 | The current enemy, and whether they search (`UpdateCombatData`) | |
| 16 | The weapon (`UpdateWeaponState`), then the gun (`UpdateGunState`), then what each weapon does | |
| 17 | The first pose, if it waits for animations that are loaded now | |
| 18 | A change of animations (`ActionChangeAnimFlavor`, `ActionChangeAnimArchetype`), if they stand, have no weapon out, are no ragdoll, and share no animation | |
| 19 | What they want to put on or take off (`PollItemEquip`) | |

The player runs it inside of `PlayerCharacter::UpdateWhenAIControlledOrDead` (`0x140ebd5d0`) when a package controls them or they are dead: control by packages and furniture first, then `Process`, then the time until the last save is loaded, then `Actor::Update`, the camera, and doors that they went through.

Where the other times pass: `AIProcess::UpdateHigh` lets those who die die (`wait_to_die`), and `AIProcess::UpdateTimers` ends deaths that are held back (`wait_for_death`). `Actor::Process` works the protection out anew in each frame for those who are close, lets those who are down get up (`wait_to_get_up`), and puts those who may be reset on a list. Who goes from one level of closeness to another gets `end_dying` first.

## What others have to give

| What | From |
|---|---|
| All fields of `Subject`, `Scene`, `Return` and `Reset`. Each has a comment that says what it is | Whoever owns actors |
| `Others`: 131 deeds, 10 kinds of news, 8 animations | All of them. Most are one function of another slice |
| What perks make of `CommandLimit::before_perks` and of the longest breath | `f4_ai::perks` |
| `Effects`: how long an effect has lasted | `2-casters`, which has effects |
| The difficulty for `Harm::player_factor` | `f4_core::formulas::difficulty` |
| `Consequence::FallsDown`, `BleedingOut` and `LostHealth` of `f4_ai::values` lead here: to `fall_down`, `recover` and `ask_to_kill` | Whoever works through them |
| To take `Near` and `Close` away when somebody goes away, and to call `Commands::forget` | `2-ai-levels` |

## Decisions

- **Deeds go through a trait and are not returned as a list.** What comes next depends on whether an animation began and how long it takes. Who wants a list pushes them into one: the trait has one function for that.
- **`Scene` is plain data, asked before.** In the original, some of it is asked while others already do their part. No function that is called in between changes an answer as far as was read, but what animations and physics do at once was not looked at.
- **`Near` and `Close` are options**, and not fields that are always there. The original does nothing where a part is missing, and some of that matters: nobody far away has a death that is held back.
- **`Life` and `Posture` are two types**, though the original has both in one `ActorState`. Nearly everybody who asks wants only one of them, and deaths change only `Life`. `Posture::saved` puts them together. The model proposed `Posture` for slices 10 and 11, and nobody had made it yet.
- **`Commands` is one map for all**, and not part of `Life`, as a bond belongs to two people. `E` is the key of an active effect, so that magic is not needed here.
- **Bodies and the living are lists of keys**, in the order of the original: it decides who goes.
- `LifeState::Recycled` is set by nobody, but saves can have it.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| `iMaxSummonedCreatures` or perks that make the number of followers hugely negative | Counts down to it, which takes seconds for each new follower | Everybody goes, at once | Nobody | None: the test leaves such numbers out, as the game is so slow |
| Found, not fixed: whether somebody was looked at a moment ago, over midnight | Subtracts the wrong way around: from 23 to 1 o'clock are 45 hours | The same | Somebody who dies at midnight while the player walks away: the body stops in its fall | `midnight_is_counted_wrong` |
| Found, not fixed: a fading time of 0 in a frame of 0 seconds | There is no such number (0 divided by 0), and they never finish fading | The same | Mods that set the time to 0 | None |

## The ledger

122 rows: 83 `ported`, 35 `dropped`, 3 `generated`, 1 `merged`. Of the 187 open rows of slice 10, 102 are closed. The other 20 belong to slices beside it: fading (10 rows of `AIProcess_High` and 2 of `Actor`), and the small functions of `Actor` and `Actor_Combat` that hand over to these here.

Four more are open again since the owner took back what only plugins of F4SE may call: `e79480`, `e794a0` and `e79520`, which read and write numbers of people who are down, and `f05580` (`InitPackageLocations`). Nobody has looked at them for this note.

85 stay `todo`. Most of them are in the slice because of a word in their name:

| Rows (`0x140`...) | What they are, and where they belong |
|---|---|
| `d7b020`, `ebd5d0` | `Actor::Update` and the player's own: the table above. The parts about water, dying and dead are here |
| `e23a90` `e24290` `e24460` `e246e0` `e24b80` `e25570` `e25680` | `ActorStateManager`: whether an animation may begin, and what it changes in the graph (actor-graph, 16) |
| `d87a00` `d87ca0` `e36910` `e374c0` `e37560` `e99d10` `e99d50` `e99ed0` `e9a180` `e60280` `d878e0` `d87950` | Eat bodies, and feed on people who sleep: packages with their procedures (old-procedures, 32) |
| `d80290` `d81ce0` `e78dd0` `e78e40` | Packages for who follows a summoner or finds a body, and which bodies somebody has seen (32, and 30 for what they say) |
| `e47c70` `e47ca0` `e47d10` `e47d30` | Who reanimates somebody, and with which spell: belongs to `PostReanimate` (`2-casters`) |
| `e78890` `e788b0` `e78970` `e76820` `e76840` `ea6b70` `ea6b90` `e79360` `e79380` `e793a0` `e793c0` `e793e0` `e79400` | The last hit, and five notes about hits and fights (hits, 22, and combat) |
| `e78140` `e78160` `e78180` `e79b20` `e79610` `e79630` `e79650` `e79680` | Summoned, pickpocketed, soul trapped, and wards: notes for magic (21) |
| `d703b0` `d718d0` `d72700` `d94090` `d9c410` `db80d0` `e9a370` | Water for physics and sound: the lowest point of a ragdoll, swimming at the surface, gasping, the capsule (movement-actor, 11) |
| `d70af0` `de5e60` `d79120` `ea2000` `d75280` `dc7e70` | Inventory: death items, new things, dropped things and weapons (equipment, 19) |
| `d989c0` `dc79c0` `dd2510` `dd8ee0` | What `Deed::RestoreBody` and `Deed::KillUsers` stand for. They are mostly physics and interactions |
| `d79250` `da4330` | Another one from a leveled list, and whether somebody is unique (levels, 13) |
| `db6020` `db6060` `db60a0` `e78b00` `d71d40` `d71d80` | Remembered answers: undead, a person, hurt, a ghost (values, 2) |
| `e2a330` `e2a340` `e2a350` `e2a360` `e8b800` | Models of bodies that the plugin placed dead (actor-graph, 16) |
| `eb7de0` `ed38a0` `ed39b0` `ef4320` `f0dfa0` | Help for the player, V.A.T.S., fast travel, effects of menus (the player, 55 to 61) |

All were marked with one `cargo xtask mark -` from a list with these lines (proofs are in the ledger):

```text
ported  f4_ai::life::state::LifeState::is_dead  1
ported  f4_ai::life::state::LifeState::silences  1
ported  f4_ai::life::protection::Protection::new  1
ported  f4_ai::life::protection::Protection::holds  1
ported  f4_ai::life::protection::Protection::allows_killing  1
ported  f4_ai::life::actor::ActorLife::set_state  6
ported  f4_ai::life::actor::ActorLife::fall_down  1
ported  f4_ai::life::actor::ActorLife::recover  2
ported  f4_ai::life::actor::ActorLife::set_unconscious  1
ported  f4_ai::life::actor::ActorLife::set_restrained  1
ported  f4_ai::life::actor::ActorLife::set_reanimated  1
ported  f4_ai::life::actor::ActorLife::ask_to_kill  3
ported  f4_ai::life::actor::ActorLife::release_death  2
ported  f4_ai::life::actor::ActorLife::hold_death  2
ported  f4_ai::life::killing::ActorLife::kill  4
ported  f4_ai::life::deferral::Deferral::strike  2
ported  f4_ai::life::deferral::Deferral::is_held  2
ported  f4_ai::life::deferral::Deferral::forget  1
ported  f4_ai::life::dying::ActorLife::finish_death  2
ported  f4_ai::life::dying::ActorLife::end_dying  1
ported  f4_ai::life::dying::BodyRemover::update  1
ported  f4_ai::life::dying::Living::new  1
ported  f4_ai::life::dying::Living::add  1
ported  f4_ai::life::dying::Living::remove  1
ported  f4_ai::life::dying::Living::actors  1
ported  f4_ai::life::returning::ActorLife::resurrect  2
ported  f4_ai::life::returning::ActorLife::reset  1
ported  f4_ai::life::returning::ActorLife::clear_body  1
ported  f4_ai::life::returning::ResetGuard::allows  1
ported  f4_ai::life::harm::ActorLife::harm  2
ported  f4_ai::life::harm::full_recovery  1
ported  f4_ai::life::Life::seconds_since_death  1
ported  f4_ai::life::command::Commands::set_commander  2
ported  f4_ai::life::command::Commands::remove  1
ported  f4_ai::life::command::oldest  1
ported  f4_ai::life::command::Commands::forget_effect  1
ported  f4_ai::life::command::Commands::commander  2
ported  f4_ai::life::water::Depths::depth  1
ported  f4_ai::life::water::SwimTraits::may_swim  1
ported  f4_ai::life::water::SwimTraits::fights_in_water  1
ported  f4_ai::life::water::SwimTraits::only_swims  2
ported  f4_ai::life::fading::Fading::prevents_actions  1
ported  f4_ai::life::fading::Visibility::appear  2
ported  f4_ai::life::fading::Visibility::vanish  2
ported  f4_ai::life::fading::Visibility::vanish_and_disable  1
ported  f4_ai::life::fading::Visibility::vanish_and_delete  1
ported  f4_ai::life::fading::Visibility::update  1
ported  f4_ai::life::fading::Visibility::skip_appearing  1
ported  f4_ai::life::fading::Visibility::show  1
ported  f4_ai::life::posture::Posture::saved  1
ported  f4_ai::life::posture::Posture::from_saved  1
ported  f4_ai::life::posture::Posture::default  2
ported  f4_ai::life::posture::Gun::begin  1
ported  f4_ai::life::posture::Weapon::finish  1
ported  f4_ai::life::posture::Movement::with_speed  1
ported  f4_ai::life::protection::Immunity::holds  1
ported  f4_ai::life::protection::PlayerImmunity::holds  1
ported  f4_ai::life::protection::note_ghost  2
dropped  f4_ai::life::Posture has it as a field  7
dropped  f4_ai::life::Deed::Tell with News::Killed goes to whoever implements f4_ai::life::Others  3
dropped  f4_core::formulas::difficulty::DifficultyFactors::damage is the number that it multiplies with  1
dropped  f4_ai::life::water::Swimmer::breathes_water says it: whether the value WaterBreathing is not 0  1
dropped  f4_ai::life::Life has it as a field, and Near or Close if only those near have it  10
dropped  f4_ai::life::fading::Visibility has it as a field  2
dropped  f4_ai::life::water::SwimTraits has it as a field  1
dropped  f4_ai::life::Deferral::hold starts the seconds, and wait_again after loading  1
dropped  f4_ai::life::command::Commands has lists that free themselves  1
dropped  does nothing in the original  7
dropped  f4_world::references::Reference::base is it  1
merged  0x140da8700  1
generated  3
```

## Slices that should follow

- `2-ai-levels` can use `Life`, `Living`, `BodyRemover` and `ResetGuard` now.
- `movement-actor` (11) can use `Posture` and `SwimTraits`.
- Somebody has to implement `Others` once actors run: that is where life, animations, physics and quests meet.
- The rest of `Actor::Update`, in the order of the table.
