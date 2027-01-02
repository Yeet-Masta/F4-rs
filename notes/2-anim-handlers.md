# 2-anim-handlers: what an animation triggers (AI17)

Slice 17 of `notes/2-ai-map.md`. Begun at `claude/2-train15`, which has to be merged first. No new dependency, and no shared type is changed. The only line in a file of others is `pub mod triggers;` in `f4-gameplay`.

## What is there

All of it is in `f4_gameplay::triggers`. Nothing calls it yet.

| Where | What |
|---|---|
| `Answers` | Which event triggers what: `Meshes\Responses\ActorResponse.txt` for everybody, and `PlayerCharacterResponse.txt` for the player, who falls back to the first one |
| `Trigger` | The 144 handlers by the names that the files use |
| `Animated::trigger` | Does one of them: one `match` with a line for each. The functions behind it are by subject in `attacks`, `magic`, `furniture`, `flight`, `falls` and `things` |
| `Body`, `Player` | What one has to know about who is animated, and about the player, as plain data |
| `Others` | The trait for the rest: does `Deed`s in the order of the original, begins animations, and answers what can change between two deeds (weapons, attacks, spells, furniture) |
| `props::Props` | Cups, pipes and tools: loaded, shown, attached, taken away, saved. Its trait is `Stage` |

**How to join it.** `Actor::ProcessEvent` (0x140dbd4a0, slice 16) does this with each event of a graph:

1. What every reference does with it: sounds, `CullBone` and the like (`TESObjectREFR::ProcessEvent` 0x1404305e0).
2. `Answers::find(event, is_player)`, and `Animated::trigger` with the payload. Only who thinks gets an answer.
3. If there is none, **or `trigger` returns false**: a step of a foot if the event is one (the player in the air only some, if they are seen from outside), and then `Props::hear`.
4. In a fight, its AI hears of the event in any case.

**What surprised:**

- A blow that no longer is on its way when it hits, a spell that fails, or a bone that is not there leave the event without an answer. It can take away a cup then.
- `PlayerTerminalEnter` shows the terminal, and never counts as an answer.
- `NoteGun` does not come for reloading: nobody hears of that change.
- Who gets up in the animation for beds is only noted if they were in a bed. The decompiled text has the numbers wrong (1 to 8 and not 5 to 8).
- Bows count when an attack ends, but not when it is asked whether another weapon goes on shooting.
- Who is grabbed by somebody who flies dies at once. They then weigh a ten thousandth.
- `KillMoveStart` and `IdleDialogueLock` do nothing.

## Who answers each deed

| Deed | Function that is there |
|---|---|
| `Die`, `KillPrey` | `f4_ai::life::ActorLife::ask_to_kill`; limp at once as the deed says |
| `HoldDeath`, `ReleasePrey` | `ActorLife::hold_death`, `release_death`, not by a script |
| `ForgetHeldDeath` | `f4_ai::life::Deferral::forget` |
| `Throw`, `AllowDeathPush` | `f4_gameplay::wounds::Hurt::ask_to_throw`; the field `is_allowed` of `wounds::push::DeathPush` |
| `ForgetLookTarget` | `f4_ai::looking::tracking::Tracking::turn_off` |
| `ShowFeeling` | `f4_ai::faces::Face::feel` |
| `Charge`, `Others::release` | `f4_gameplay::magic::cast::steps::AtWork::charge`, `release` |
| `Activate`, `Fetch` | `f4_gameplay::activate::Activation::activate` |
| `OverrideCamera`, `OverridePitch`, `LevelCamera` | `f4_gameplay::camera::Camera::lead_first_person`, `lead_arms`, `look_level` |
| `EndFurnitureCamera`, `ReturnCamera`, `EndCameraAnimation` | `camera::changes::Camera::get_up`, `change_to`, `stop_animation` |
| `ShakeCamera`, `ShowWeaponDrawn` | `camera::shake::Shake::begin`; `camera::third_person::ThirdPerson::hold` |
| `ShowDebris` | `f4_gameplay::debris::Debris::shoot` |
| `SayPairedAttack`, `StartVoice` | `f4_gameplay::talking::speaker::Speaker::say_waiting`, `start_voice` |
| `PlayHolotape` | `f4_gameplay::player::holotape::TapePlayer::play` |
| `TellAimedAt` | `f4_gameplay::quests::running::Quests::tell` with the event for iron sights |
| `TellSwims`, `TellPicksIdle` | `f4_world::events::Events::send` |
| `EaseControls`, `Stage::lock_view` | `f4_platform::input::layers::Layers::set_actions` |
| `InterruptLine` | `f4_ui::menus::dialogue::conversation::Conversation::interrupt` |
| `ShowPipboyBoot`, `OfferWait`, `CloseWorkbench` | `f4_ui::menus::generic::Program::boot_sequence`, `menus::wait::sit::sit_down`, `names::Workbench::when_used` |
| `LoadObject`, `DrawObject` | `triggers::props::Props::load`, `draw` |
| `UseCrashMarker` | `f4_forms::form::flags::GameFlags::switch` |
| `Jump` | has its height from `f4_ai::movement::body::fall::Jumps` already |
| `EnterPhysics`, `BeginRagdoll`, `FreeAttachments`, `LeaveFurniture`, `FollowAnimations`, `StopTalking`, `PickNewIdle` | The same as the deeds of these or like names in `wounds::Deed`, and for those that run the same function |

**Open**, by slices of `notes/2-ai-map.md` that have their functions:

| Deeds | Slice |
|---|---|
| `SetAttack`, `Strike`, `AnnounceStrike`, `Swing`, `ForgetAttack`, `EndKillMove` | 45, a fighter of an actor, and hits |
| `FinishWeapon`, `NoteGun`, `ShowReloading`, `Reload`, `AttachWeapon`, `DetachWeapon`, `AttachArrow`, `DetachArrow`, `EndShout`, `hide_weapons` | 18, the weapon that is out |
| `Fire`, `EjectShell` | `TESObjectWEAP::Fire` 0x14034d490, `EjectShellCasing` 0x14034a9d0 |
| `Rest`, `EndMounting`, `FinishEntering`, `FinishLeaving`, `LeaveInteraction` | 20, furniture |
| `EnterPowerArmor`, `LeavePowerArmor` | `PowerArmor` 0x1409ccfd0, 0x1409cdec0 |
| `RepeatIdle`, `SwitchInterruptible`, `AwakeSound`, `StopGraph`, `EndForcedGraph`, `EndJump`, `Others::animate` | 16, a person and their graph |
| `LeaveScenes`, `Desynchronize`, `AllowEarlyExit` | `BGSSynchronizedAnimationManager`, slice 32 of `notes/2-map-engine.md` |
| `Fly`, `BeginFlightAction`, `TouchAsGrabber`, `Tie`, `Land` | 12, and physics |
| `MoveBy`, `AnnounceMover`, `SetCollision`, `Float`, `PlaceWalker`, `SetWalker`, `AddWalker`, `SetBumper`, `AllowPitch` | 11, and `f4_physics::character` |
| `FreePlayer`, `ForgetFetched` | 24 |
| `UseStimpak`, `UseStealthBoy` | `ActorEquipManager::EquipObject` 0x140e1bcd0 |
| `NoteSights`, `GoOnActivating`, `ForgetHelper`, `heal_target` | 55, controls of the player |
| `AnimateCamera`, `PloughGround`, `SetTimeFactor`, `RumbleShout` | Camera, effects, the frame |

## The events of the owner's graphs

`census.rs` counts them: 321 graphs of the game name 2,893 different events. 97 of them are answered for everybody, and 107 for the player. That is 110 of the 144 triggers.

- **No graph leads to** 34 triggers. Most are left from Skyrim: bows, dragons, horses, shouts. `KnockdownTarget` is in neither text file.
- **The most common without an answer** are answered elsewhere: `SoundPlay`, `SoundStop`, `SoundPlayAt`, `FootLeft`, `FootRight`, `CullBone`, `CharFX...`, `AnimObjUnequip` (takes away what somebody holds). The rest are states and requests that only graphs send each other, such as `moveStart`.

## Proof

`cargo test --workspace --test anim_handlers -- --include-ignored`: 10 tests, 2 s each in debug. Profiles `exe meshes`; `pdb` was for reading, as it has the names of flags.

| Test | Compared with the game (C1) |
|---|---|
| `handlers::the_game_has_the_same_triggers` | The game's own factory, filled by its own `InitSDM`: 144 names, each with a handler of its own |
| `handlers::people_do_the_same_1` to `_4` | **Each handler, as the factory makes it, for 3,000 made-up people**: the same answer, the same posture, and the same calls into the rest of the game in the same order with the same arguments. 100,000 each with `F4_ALL_TRIGGERS=1` |
| `files::the_same_events_trigger_the_same` | The owner's two files, read by both of the game's readers; also if one is missing |
| `files::made_up_files_are_read_the_same` | 4,000 pairs of files with strange lines |
| `props::people_hold_the_same` | 60,000 acts with 4 people and 5 things: what is loaded, attached, shown and taken, the ban on changing the view, and what is saved after each |
| `props::others_keep_what_loads` | The fix below |

7 tests in `f4-gameplay` have steps worked out by hand, and run in CI.

### Planted errors

57, one at a time, in all modules and in the `match` itself. 56 were found. The one that was missed was in a line that has no effect, which is gone now: a line that begins with a carriage return never names an event.

The long run with `F4_ALL_TRIGGERS=1`, 14.4 million events, was made in debug: 42 s, and all agree.

## Not tested

- Nothing was seen in a running game. What handlers ask of others are stand-ins, and so are the people.
- Stopping a graph and letting it no longer be forced have no call in the original, only a flag. That they happen is compared, but not at which place among the others.
- A shout with a fourth variation reads behind its data in the original. There is none.
- Lines of more than 1,023 letters in the two files, which the original cuts.

## Decisions

- **The result of `trigger` is kept as it is**, as steps and things in the hand depend on it.
- **One `match` with 144 lines** is longer than clippy likes. It is the table.
- **Two files and no dictionary that loads more.** The game has one, but asks it for these two names only.
- **`Deed` is an enum of its own** and not that of `wounds`: only a few are the same.
- **Slots and states of attacks** are those of `f4_ai::combat::attacks`, and sitting is `use_object::activation::Rest`.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Somebody without a model goes away | All things vanish that others are about to hold and whose models still load | Only their own do | Rarely: a cup that is missing in an animation | `props::others_keep_what_loads`, which shows both |
| An event `FadeAwakeSound` with one number | Reads behind the end of the text | Fades at once | Mods with such animations | `payload.rs::payloads_are_read` |
| A line of an answer file without a handler | Reads a bad address | It is left out | Mods with broken files | `answers.rs::strange_lines_are_read_as_in_the_original` |

The first one is fixed in the same commit that ports it: its test shows the original's result beside ours.

## Left `todo`

| Rows | Why |
|---|---|
| 0x140f8e370, 0x140f8e510 | Poses of things in the hand in saves (part 1002): they need graphs in saves |
| 0x140f8e750, 0x140f8cb00 | Their graphs go on with that of who holds them: whoever keeps the graphs (slice 16) |
| 0x140f8c8f0, 0x140f8f000, 0x140f8e8c0, 0x140f8f0c0, 0x140f8f190 | What `Stage::take` and `Stage::attach` do in the scene: take lamps and the model out, and keep those lamps dark that an animation switches (lamps below a `BSValueNode` with a `NiVisController`) |
| 0x140d6d820 | An action that names no event needs an idle from `IdleTrees::next`, and fails without one: belongs to `ActorMediator` |

## Slices that should follow

1. `Actor::ProcessEvent`, which joins `Answers`, `trigger`, steps and `Props::hear`.
2. An `Others` for real people, together with that of `wounds`.
3. A `Stage` for things in the hand in `f4-scene`.

## Checked against the rules

`own`, `err`, `api`, `type`, `trait`, `name`, `num`, `pat`, `closure`, `coll`, `doc`, `test`, `unsafe`, `lint` and `anti`, and the house style, over the whole diff.

- **Repaired:** where somebody gets up from was a bare number (`type-no-stringly`), functions over 100 lines in the test, a check without an effect, names of deeds that did not fit those of the camera.
- **Left aside:** `test-proptest-properties`, as the facts about a person depend on each other: the tests use `Random` with fixed seeds. The slots in `Body` are numbers and not `EquipIndex`, as that has no default. One `#[expect(clippy::too_many_lines)]`, for the `match`.

## Ledger

190 rows closed: 169 `ported`, 8 `crate`, 4 `generated`, 9 `dropped`. In the lines for `cargo xtask mark -`, `~` stands for `f4_gameplay::triggers::`, `@` for `crates/f4-oracle/tests/anim_handlers/`, and ` | ` for a tab:

```text
ported | ~attacks::Animated::swing @handlers.rs::people_do_the_same_1 | 0x140f6b1d0
ported | ~attacks::Animated::allow_next_attack @handlers.rs::people_do_the_same_2 | 0x140f6b2b0
ported | ~attacks::Animated::follow_through @handlers.rs::people_do_the_same_3 | 0x140f6b300
ported | ~attacks::Animated::stop_attack @handlers.rs::people_do_the_same_4 | 0x140f6b350
ported | ~Animated::trigger @handlers.rs::people_do_the_same_1 | 0x140f6b3b0 0x140f6c530 0x140f6d360 0x140f6d390 0x140f6dec0 0x140f6df40 0x140f6de80 0x140f6c460 0x140f6f5b0
ported | ~magic::Animated::release @handlers.rs::people_do_the_same_2 | 0x140f6b3d0
ported | ~magic::Animated::release @handlers.rs::people_do_the_same_3 | 0x140f6b420
ported | ~magic::Animated::release_shout @handlers.rs::people_do_the_same_4 | 0x140f6b470
ported | ~magic::Animated::charge @handlers.rs::people_do_the_same_1 | 0x140f6b590
ported | ~magic::Animated::charge @handlers.rs::people_do_the_same_2 | 0x140f6b5e0
ported | ~magic::Animated::charge_shout @handlers.rs::people_do_the_same_3 | 0x140f6b630
ported | ~attacks::Animated::begin_draw @handlers.rs::people_do_the_same_4 | 0x140f6b6c0 0x140f718f0
ported | ~attacks::Animated::begin_sheathe @handlers.rs::people_do_the_same_1 | 0x140f6b7b0 0x140f71790
ported | ~Animated::trigger @handlers.rs::people_do_the_same_2 | 0x140f6b860 0x140f6c4a0 0x140f6c560 0x140f6c610 0x140f6d010 0x140f6d370 0x140f6dee0 0x140f6c480 0x140f6f0d0 0x140f6f5d0
ported | ~Animated::trigger @handlers.rs::people_do_the_same_3 | 0x140f6b880 0x140f6c4d0 0x140f6c590 0x140f6c630 0x140f6c420 0x140f6cdd0 0x140f6df00 0x140f6e180 0x140f6e2b0 0x140f6eaf0 0x140f6f430 0x140f6ff00
ported | ~things::Animated::override_camera @handlers.rs::people_do_the_same_4 | 0x140f6b8a0
ported | ~things::Animated::override_camera @handlers.rs::people_do_the_same_1 | 0x140f6b8e0
ported | ~attacks::Animated::hit @handlers.rs::people_do_the_same_2 | 0x140f6b920
ported | ~attacks::Animated::announce_strike @handlers.rs::people_do_the_same_3 | 0x140f6b9a0
ported | ~Animated::trigger @handlers.rs::people_do_the_same_4 | 0x140f6b9d0 0x140f6c500 0x140f6c5b0 0x140f6c440 0x140f6ce00 0x140f6dea0 0x140f6df20 0x140f6e350 0x140f6ebd0 0x140f6ef10 0x140f6f590 0x140f6fb70 0x140f6fe40
ported | ~furniture::Animated::sit @handlers.rs::people_do_the_same_1 | 0x140f6b9f0
ported | ~furniture::Animated::sleep @handlers.rs::people_do_the_same_2 | 0x140f6bfc0
ported | ~furniture::Animated::leave_seat @handlers.rs::people_do_the_same_3 | 0x140f6c0c0
ported | ~furniture::Animated::leave_bed @handlers.rs::people_do_the_same_4 | 0x140f6c190
ported | ~furniture::Animated::sit_as_player @handlers.rs::people_do_the_same_1 | 0x140f6bbc0
ported | ~furniture::Animated::use_terminal @handlers.rs::people_do_the_same_2 | 0x140f6be60
ported | ~furniture::Animated::sleep_as_player @handlers.rs::people_do_the_same_3 | 0x140f6c060
ported | ~furniture::Animated::leave_as_player @handlers.rs::people_do_the_same_4 | 0x140f6c250
ported | ~falls::Animated::be_killed @handlers.rs::people_do_the_same_1 | 0x140f6c3b0
ported | ~flight::Animated::begin_flight_action @handlers.rs::people_do_the_same_1 | 0x140f6c5d0
ported | ~flight::Animated::grab @handlers.rs::people_do_the_same_4 | 0x140f6c650 0x140f704b0
ported | ~flight::Animated::grab @handlers.rs::people_do_the_same_1 | 0x140f6c670
ported | ~flight::Animated::crash @handlers.rs::people_do_the_same_2 | 0x140f6c690
ported | ~attacks::Animated::set_bow @handlers.rs::people_do_the_same_1 | 0x140f6c8e0
ported | ~attacks::Animated::set_bow @handlers.rs::people_do_the_same_2 | 0x140f6c9a0
ported | ~attacks::Animated::attach_arrow @handlers.rs::people_do_the_same_3 | 0x140f6ca60
ported | ~attacks::Animated::detach_arrow @handlers.rs::people_do_the_same_4 | 0x140f6cb30
ported | ~attacks::Animated::zoom_bow @handlers.rs::people_do_the_same_1 | 0x140f6cc10
ported | ~attacks::Animated::end_bow_zoom @handlers.rs::people_do_the_same_2 | 0x140f6cd40
ported | ~furniture::Animated::pick_idle @handlers.rs::people_do_the_same_1 | 0x140f6ce20
ported | ~things::Animated::open_door @handlers.rs::people_do_the_same_3 | 0x140f6d030
ported | ~furniture::Animated::stop_riding @handlers.rs::people_do_the_same_4 | 0x140f6d110
ported | ~furniture::Animated::stop_pairing @handlers.rs::people_do_the_same_3 | 0x140f6d1a0
ported | ~things::Animated::shake_camera @handlers.rs::people_do_the_same_4 | 0x140f6d250
ported | ~falls::Animated::move_by @handlers.rs::people_do_the_same_2 | 0x140f6d5e0
ported | ~falls::Animated::move_by @handlers.rs::people_do_the_same_3 | 0x140f6d6f0
ported | ~falls::Animated::move_by @handlers.rs::people_do_the_same_4 | 0x140f6d800
ported | ~falls::Animated::add_ragdoll @handlers.rs::people_do_the_same_1 | 0x140f6d3c0
ported | ~falls::Animated::remove_ragdoll @handlers.rs::people_do_the_same_2 | 0x140f6d910
ported | ~falls::Animated::turn_limp @handlers.rs::people_do_the_same_3 | 0x140f6d970
ported | ~falls::Animated::begin_to_get_up @handlers.rs::people_do_the_same_4 | 0x140f6dce0 0x140f70850
ported | ~falls::Animated::finish_getting_up @handlers.rs::people_do_the_same_1 | 0x140f6dcf0 0x140f70ad0
ported | ~falls::Animated::get_up_after_ragdoll @handlers.rs::people_do_the_same_2 | 0x140f6dd00
ported | ~furniture::Animated::end_mounting @handlers.rs::people_do_the_same_3 | 0x140f6dd50
ported | ~things::Animated::act_on_object @handlers.rs::people_do_the_same_2 | 0x140f6df60
ported | ~things::Animated::act_on_object @handlers.rs::people_do_the_same_3 | 0x140f6dfe0
ported | ~falls::Animated::allow_pitch @handlers.rs::people_do_the_same_4 | 0x140f6e060
ported | ~falls::Animated::allow_pitch @handlers.rs::people_do_the_same_1 | 0x140f6e090
ported | ~falls::Animated::jump @handlers.rs::people_do_the_same_2 | 0x140f6e0d0
ported | ~things::Animated::repeat_idle @handlers.rs::people_do_the_same_4 | 0x140f6e190
ported | ~things::Animated::animate_camera @handlers.rs::people_do_the_same_1 | 0x140f6e250
ported | ~things::Animated::animate_camera @handlers.rs::people_do_the_same_2 | 0x140f6e280
ported | ~furniture::Animated::attach_to_furniture @handlers.rs::people_do_the_same_4 | 0x140f6ddc0
ported | ~things::Animated::override_pitch @handlers.rs::people_do_the_same_2 | 0x140f6e2d0
ported | ~things::Animated::override_pitch @handlers.rs::people_do_the_same_3 | 0x140f6e310
ported | ~attacks::Animated::fire @handlers.rs::people_do_the_same_1 | 0x140f6e370
ported | ~attacks::Animated::change_reload @handlers.rs::people_do_the_same_2 | 0x140f6e4e0
ported | ~attacks::Animated::reload @handlers.rs::people_do_the_same_3 | 0x140f6e560
ported | ~attacks::Animated::change_sights @handlers.rs::people_do_the_same_4 | 0x140f6e640 0x140f70c00
ported | ~attacks::Animated::change_players_sights @handlers.rs::people_do_the_same_1 | 0x140f6e660
ported | ~attacks::Animated::change_attack @handlers.rs::people_do_the_same_2 | 0x140f6e760 0x140f6e850 0x140f6e6c0
ported | ~attacks::Animated::change_attack @handlers.rs::people_do_the_same_3 | 0x140f6e7f0 0x140f6e870
ported | ~attacks::Animated::change_attack @handlers.rs::people_do_the_same_4 | 0x140f6e810
ported | ~attacks::Animated::change_attack @handlers.rs::people_do_the_same_1 | 0x140f6e830
ported | ~attacks::Animated::change_gun @handlers.rs::people_do_the_same_4 | 0x140f6e890
ported | ~attacks::Animated::change_gun @handlers.rs::people_do_the_same_1 | 0x140f6e8f0
ported | ~attacks::Animated::change_gun @handlers.rs::people_do_the_same_2 | 0x140f6e950
ported | ~attacks::Animated::change_gun @handlers.rs::people_do_the_same_3 | 0x140f6e9b0
ported | ~attacks::Animated::change_sneaking @handlers.rs::people_do_the_same_4 | 0x140f6ea10
ported | ~attacks::Animated::change_players_sneaking @handlers.rs::people_do_the_same_1 | 0x140f6ea60
ported | ~things::Animated::go_on_activating @handlers.rs::people_do_the_same_2 | 0x140f6eac0
ported | ~furniture::Animated::hide_furniture_bone @handlers.rs::people_do_the_same_1 | 0x140f6ebf0
ported | ~furniture::Animated::hide_furniture_bone @handlers.rs::people_do_the_same_2 | 0x140f6ecb0
ported | ~things::Animated::hide_weapons @handlers.rs::people_do_the_same_3 | 0x140f6ed70
ported | ~things::Animated::hide_weapons @handlers.rs::people_do_the_same_4 | 0x140f6edb0
ported | ~things::Animated::make_gesture @handlers.rs::people_do_the_same_3 | 0x140f6edf0
ported | ~things::Animated::take_fetched @handlers.rs::people_do_the_same_1 | 0x140f6ef40
ported | ~things::Animated::show_feeling @handlers.rs::people_do_the_same_4 | 0x140f6f120
ported | ~things::Animated::use_stimpak @handlers.rs::people_do_the_same_1 | 0x140f6f150
ported | ~things::Animated::use_stealth_boy @handlers.rs::people_do_the_same_2 | 0x140f6f270
ported | ~things::Animated::fade_awake_sound @handlers.rs::people_do_the_same_3 | 0x140f6f450
ported | ~things::Animated::say_paired_attack @handlers.rs::people_do_the_same_3 | 0x140f6f5f0
ported | ~attacks::Animated::attach_weapon @handlers.rs::people_do_the_same_4 | 0x140f6f770
ported | ~attacks::Animated::detach_weapon @handlers.rs::people_do_the_same_1 | 0x140f6f870
ported | ~attacks::Animated::eject_shell @handlers.rs::people_do_the_same_3 | 0x140f6fa70
ported | ~falls::Animated::be_knocked_down @handlers.rs::people_do_the_same_1 | 0x140f6fba0
ported | ~falls::Animated::knock_down_opponent @handlers.rs::people_do_the_same_2 | 0x140f6fd00
ported | ~falls::Animated::hold_death @handlers.rs::people_do_the_same_3 | 0x140f6fde0
ported | ~things::Animated::switch_interruptible @handlers.rs::people_do_the_same_1 | 0x140f6cfb0
ported | ~attacks::Animated::play_fast_equip @handlers.rs::people_do_the_same_2 | 0x140f6fe60
ported | ~attacks::Animated::update_sights @handlers.rs::people_do_the_same_4 | 0x140f6ff20
ported | ~trigger::Trigger::named @handlers.rs::the_game_has_the_same_triggers | 0x140f67500
ported | ~attacks::Animated::slot @handlers.rs::people_do_the_same_1 | 0x140f6ffa0
ported | ~attacks::Animated::striking_slot @handlers.rs::people_do_the_same_1 | 0x140f70050
ported | ~furniture::Animated::finish_leaving @handlers.rs::people_do_the_same_4 | 0x140f70350
ported | ~attacks::Animated::is_any_weapon @handlers.rs::people_do_the_same_2 | 0x140f71c30 0x140f71da0
ported | ~answers::Answers::read @files.rs::the_same_events_trigger_the_same | 0x140f64710 0x140f646f0
ported | ~answers::Table::read @files.rs::made_up_files_are_read_the_same | 0x140f65360 0x140f64c80
ported | ~props::Props::load @props.rs::people_hold_the_same | 0x140f8cce0
ported | ~props::Props::draw @props.rs::people_hold_the_same | 0x140f8cfb0
ported | ~props::Props::release @props.rs::people_hold_the_same | 0x140f8d1c0
ported | ~props::Props::release_all @props.rs::people_hold_the_same | 0x140f8d410
ported | ~props::Props::arrive @props.rs::people_hold_the_same | 0x140f8d5d0
ported | ~props::Props::hear @props.rs::people_hold_the_same | 0x140f8dc70
ported | ~props::Props::save @props.rs::people_hold_the_same | 0x140f8df20
ported | ~props::Props::restore @props.rs::people_hold_the_same | 0x140f8e0f0
ported | ~props::Props::finish_loading @props.rs::people_hold_the_same | 0x140f8e2f0
crate | std::collections::HashMap | 0x140f64960 0x140f64b90 0x140f65fa0 0x140f66ea0 0x140f8bfc0 0x140f8c1d0 0x140ddd7f0 0x140dea210
generated |  | 0x140f666a0 0x140f1e760 0x140f8cc10 0x140f8cc60
dropped | Makes the table of names when it is first needed; the names are a constant here | 0x140f66d10
dropped | Loads answers when somebody asks for them first; there are two files, which Answers::read reads together | 0x140df5bf0
dropped | Gives a part of an action that whoever has the action knows, or always 0 | 0x140f1e820 0x140f1e850 0x140f1e860
dropped | Only hands the action to ActorMediator::DoAction, which has a row of its own | 0x140f1e880
dropped | Notes that the one object of a class without any fields is there, or gone | 0x140f8c370 0x140f8c390
dropped | Only hands the event of an action to the graph, as f4_animation::graph::Graph::send does | 0x140f8c3b0
```
