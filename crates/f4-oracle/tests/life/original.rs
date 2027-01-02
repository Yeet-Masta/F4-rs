//! People of the game, with everything that their life and death touches elsewhere replaced by stand-ins.
//!
//! Each [`Deed`] is what one call of the game stands for. Where the game makes several calls for one, the others do
//! nothing here.

use std::{cell::RefCell, ffi::c_void, ptr, sync::OnceLock};

use f4_ai::life::{Animation, BodyTraits, Deed, Interaction, Knock, Life, LifeState, News, Push, Saved, Sources};
use f4_formats::plugin::Tag;
use f4_oracle::{game::Game, records::GameForm};
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::stage::{Note, PEOPLE, Stage, did, stage};

/// Places in an `Actor`.
pub mod place {
    pub const FORM_FLAGS: usize = 0x10;
    pub const COUNT: usize = 0x28;
    pub const GRAPH: usize = 0x48;
    pub const KEYWORDS: usize = 0x50;
    pub const VALUES: usize = 0x58;
    pub const CELL: usize = 0xb8;
    pub const BASE: usize = 0xe0;
    pub const LOADED: usize = 0xf0;
    pub const MAGIC: usize = 0x110;
    pub const STATE: usize = 0x128;
    pub const POSTURE: usize = 0x130;
    pub const MORE_POSTURE: usize = 0x134;
    pub const FLAGS: usize = 0x2d0;
    pub const LOCATION: usize = 0x2f8;
    pub const PROCESS: usize = 0x300;
    pub const COMBAT: usize = 0x328;
    pub const CRITICAL_STAGE: usize = 0x378;
    pub const KILLER: usize = 0x384;
    pub const PLACED_ANGLE: usize = 0x2e4;
    pub const SEEN: usize = 0x478;
    pub const RACE: usize = 0x418;
    pub const OTHER_FLAGS: usize = 0x43c;
    pub const MORE_FLAGS: usize = 0x440;
}

/// The player, as a reference and as `PlayerCharacter`.
const PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const MENU: usize = 0x1_458c_eb30;
const VATS: usize = 0x1_458e_2a30;
const IS_BUSY: usize = 0x1_45aa_4258;
const IS_IMMORTAL: usize = 0x1_45ac_7bb5;
const NO_HANDLE: usize = 0x1_438c_ce04;
/// Where the game counts the seconds of a frame.
pub const FRAME: usize = 0x1_45b5_b6d0;

/// What is always there, as far as the game only passes it on.
static NOTHING: [u64; 0x800] = [0; 0x800];

/// Numbers that stand for something, and are never followed.
const STAYS: usize = 0x5151;
const SCENE: usize = 0x5252;
const ALMOST_DIE: usize = 0x5353;
const PASS_OUT: usize = 0x5454;
const COME_TO: usize = 0x5555;

thread_local! {
    /// More people, whose handles follow those of the others.
    pub static CROWD: RefCell<Vec<(usize, BodyTraits)>> = const { RefCell::new(Vec::new()) };
    static ADDRESSES: RefCell<[usize; PEOPLE]> = const { RefCell::new([0; PEOPLE]) };
}

fn address_of(place: usize) -> usize {
    ADDRESSES.with_borrow(|addresses| addresses[place])
}

/// Who is at an address, if it is somebody from here.
pub fn key_at(address: usize) -> Option<ActorKey> {
    let place =
        ADDRESSES.with_borrow(|addresses| addresses.iter().position(|other| *other == address && address != 0))?;
    Some(stage(|stage| stage.keys[place]))
}

/// Handles are the places of people here, counted from 1.
fn handle_of(address: usize) -> u32 {
    ADDRESSES.with_borrow(|addresses| {
        addresses.iter().position(|other| *other == address && address != 0).map_or(0, |place| place as u32 + 1)
    })
}

pub fn handle(key: Option<ActorKey>) -> u32 {
    key.map_or(0, |key| stage(|stage| stage.place(key)) as u32 + 1)
}

fn key_of(handle: u32) -> Option<ActorKey> {
    (handle != 0).then(|| stage(|stage| stage.keys[handle as usize - 1]))
}

fn address_at(handle: u32) -> usize {
    match (handle as usize).checked_sub(1) {
        None => 0,
        Some(place) if place < PEOPLE => address_of(place),
        Some(place) => CROWD.with_borrow(|crowd| crowd[place - PEOPLE].0),
    }
}

/// Reads what an address in the game has.
///
/// # Safety
///
/// There has to be a `T`.
pub unsafe fn at<T: Copy>(address: usize) -> T {
    // SAFETY: as the caller says.
    unsafe { *(address as *const T) }
}

/// Somebody of the [crowd](CROWD).
pub fn crowd_member(actor: usize) -> Option<BodyTraits> {
    CROWD.with_borrow(|crowd| crowd.iter().find(|(address, _)| *address == actor).map(|(_, body)| *body))
}

macro_rules! stand_ins {
    ($list:ident: $($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        fn $list() -> Vec<(usize, *const c_void)> {
            vec![$(($address, $name as *const c_void)),*]
        }
    };
}

fn holds(question: impl FnOnce(&Stage) -> bool) -> bool {
    stage(|stage| question(stage))
}

fn tell(news: News) {
    did(Deed::Tell(news));
}

/// The person behind a counted pointer to them.
unsafe fn behind(pointer: *const usize) -> Option<ActorKey> {
    // SAFETY: the game gives a pointer to one.
    key_at(unsafe { *pointer })
}

stand_ins! { functions:
    // Who is who.
    0x1_4041_1410 get_handle(actor: usize, to: &mut u32) -> *const u32 { *to = handle_of(actor); to }
    0x1_4002_29c0 create_handle(to: &mut u32, actor: usize) -> *const u32 { *to = handle_of(actor); to }
    0x1_4000_ac90 resolve(handle: &u32, to: &mut usize) -> bool { resolve_any(handle, to) }
    0x1_4000_ab60 resolve_reference(handle: &u32, to: &mut usize) -> bool { resolve_any(handle, to) }
    0x1_4002_3740 resolve_actor(handle: &u32, to: &mut usize) -> bool { resolve_any(handle, to) }
    0x1_4002_3870 resolve_other(handle: &u32, to: &mut usize) -> bool { resolve_any(handle, to) }

    // Animations. An action is named by where the game has it among its default objects.
    0x1_4006_b2a0 default_objects() -> *const usize { ACTIONS.as_ptr() }
    0x1_4016_a990 begin_action(to: usize, _priority: u32, actor: usize, action: usize, target: usize) -> usize {
        // SAFETY: `ActionInput` has the actor at its second place.
        unsafe { *((to + 0x8) as *mut usize) = actor };
        let target = key_at(target);
        let animation = match action {
            0x240 => Animation::FallDown,
            0x248 => Animation::GetUp,
            0x300 => Animation::Die(target),
            0x2f8 => Animation::DieSimply(target),
            ALMOST_DIE => Animation::AlmostDie,
            _ => panic_in_game("an action that nobody knows", action),
        };
        stage(|stage| stage.asked = Some(animation));
        to
    }
    0x1_4016_a880 end_action(_data: usize) {}
    0x1_40f1_e880 do_action(_data: usize) -> bool { play_asked() }
    0x1_40f9_2190 run_action(_actor: usize, _data: usize, _: bool) -> bool { play_asked() }
    0x1_40e0_4fb0 perform(_actor: usize, action: usize, _target: usize) -> bool {
        let animation = match action {
            PASS_OUT => Animation::PassOut,
            COME_TO => Animation::ComeTo,
            _ => panic_in_game("an action that nobody knows", action),
        };
        stage(|stage| stage.play(animation))
    }
    0x1_4080_2d10 almost_die() -> usize { ALMOST_DIE }
    0x1_4080_2d30 pass_out() -> usize { PASS_OUT }
    0x1_4080_2d50 come_to() -> usize { COME_TO }
    0x1_4080_02e0 length(_actor: usize) -> f32 { stage(|stage| stage.seconds()) }
    0x1_40f9_25f0 begin_anew(_actor: usize, _: bool) { stage(|stage| stage.play(Animation::BeginAnew)); }

    // What they think and do.
    0x1_40da_dfb0 mover(_actor: usize) -> usize { NOTHING.as_ptr().addr() }
    0x1_40f1_f820 stop_walking(_mover: usize) { did(Deed::StopWalking); }
    0x1_40da_eda0 halt(_actor: usize, _: f32) { did(Deed::Halt); }
    0x1_403f_7a80 finish_scene(_actor: usize) { did(Deed::FinishSceneActions); }
    0x1_4058_d890 leave_scene(_scene: usize, _actor: usize, _: u32, _: bool) { did(Deed::LeaveScene); }
    0x1_40ca_3110 in_dialogue(_menu: usize) -> usize {
        if holds(|stage| stage.subject.is_in_dialogue_menu) { address_of(0) } else { 0 }
    }
    0x1_40ca_3f50 close_dialogue(_menu: usize, _actor: usize, _scene: usize, _: bool) { did(Deed::CloseDialogueMenu); }
    0x1_40d8_92e0 end_interruption(_actor: usize, _: bool) { did(Deed::EndInterruption); }
    0x1_40d7_f980 choose_package(_actor: usize, _: bool, _: bool) { did(Deed::ChoosePackage); }
    0x1_40e7_2c50 clear_run_once(_process: usize, _actor: usize) {}
    0x1_40e2_a670 drop_packages(_process: usize, _actor: usize) { did(Deed::DropPackages); }
    0x1_40e3_aaf0 forget_greetings(_process: usize) { did(Deed::ForgetGreetings); }
    0x1_40e3_b320 skip_greeting(_process: usize, _: bool) { did(Deed::SkipGreeting); }
    0x1_40e4_7a70 forget_crime(_process: usize, _: usize) { did(Deed::ForgetCrime); }
    0x1_40e4_6a30 forget_detected(_process: usize) { did(Deed::ForgetDetected); }
    0x1_40f0_abf0 forget_crimes(_lists: usize, _actor: usize) { did(Deed::ForgetCrimesAgainst); }
    0x1_4009_4a60 forget_player_crimes(_extra: usize, _actor: usize) { did(Deed::ForgetPlayerCrimes); }
    0x1_40e4_57c0 forget_look(_process: usize, _actor: usize) { did(Deed::ForgetLookTargets); }
    0x1_40d8_a3b0 end_command(_actor: usize, _: bool, _: bool) { did(Deed::EndCommand); }
    0x1_40da_7170 leave_player(_actor: usize, _: bool, _: bool, _: bool) { did(Deed::LeavePlayer); }
    0x1_4009_4a10 forget_trespassing(_extra: usize) { did(Deed::ForgetTrespassing); }
    0x1_40e2_9120 note_time(_process: usize) { did(Deed::NoteTime); }
    0x1_40d7_f780 package(_actor: usize) -> *const u8 {
        // Where a package has its type: one that the player gave with an order, or another one.
        static PACKAGES: [[u8; 0x28]; 2] = { let mut both = [[1; 0x28]; 2]; both[0][0x24] = 15; both };
        PACKAGES[usize::from(holds(|stage| stage.scene.is_interrupted))].as_ptr()
    }

    // What they look and sound like.
    0x1_40e7_8c70 close_at_once(_process: usize, _actor: usize) { did(Deed::CloseEyesAtOnce); }
    0x1_40e7_8c30 close_eyes(_process: usize, _actor: usize) { did(Deed::CloseEyes); }
    0x1_40e4_9510 move_eyes(_process: usize, moves: bool, _actor: usize) { did(Deed::MoveEyes(moves)); }
    0x1_4008_7740 end_awake(_extra: usize) { did(Deed::EndAwakeSound); }
    0x1_40d6_e290 update_awake(_actor: usize) { did(Deed::UpdateAwakeSound); }
    0x1_40d6_e720 end_living(_actor: usize) { did(Deed::EndLivingSounds); }
    0x1_40dd_7e20 end_weapon(_process: usize, _kind: u8, _: usize) -> u32 { did(Deed::EndWeaponSounds); 1 }
    0x1_4047_d3b0 radio(_actor: usize, _data: usize) -> bool { true }
    0x1_40cc_1720 stop_radio(_actor: usize) { did(Deed::StopRadio); }
    0x1_412b_3220 hide_subtitle(_subtitles: usize, _actor: usize) { did(Deed::HideSubtitle); }
    0x1_40e3_a750 last_words(_process: usize, _actor: usize) { did(Deed::SayLastWords); }
    0x1_40e3_a7b0 forget_last_words(_process: usize) { did(Deed::ForgetLastWords); }
    0x1_40e4_4ad0 fading(process: usize) -> u32 {
        // SAFETY: the address of the actor is written behind the process.
        if let Some(body) = crowd_member(unsafe { at(process + PROCESS_SIZE) }) {
            return u32::from(body.is_fading);
        }
        if holds(|stage| stage.subject.is_at_door) { 3 } else { 1 }
    }
    0x1_40e4_4b20 appear(_process: usize, _actor: usize, at_once: bool) { did(Deed::Appear { at_once }); }
    0x1_40e7_8340 end_flashes(_process: usize) { did(Deed::EndMuzzleFlashes); }
    // The actor has one part of a body, so that the game removes its effects once.
    0x1_40d6_fdc0 body_parts(_actor: usize) -> *const usize { BODY.as_ptr() }
    0x1_4055_d170 remove_effects(_part: usize, _actor: usize) { did(Deed::RemoveCrippleEffects); }

    // What they have.
    0x1_40e7_0e40 forget_items(_process: usize) { did(Deed::ForgetQueuedItems); }
    0x1_40e1_3670 stop_casting(_actor: usize, _: bool) { did(Deed::StopCasting); }
    0x1_40e1_3c90 choose_spell(_actor: usize, _: u32, _: usize) {}
    0x1_40e1_3e10 choose_power(_actor: usize, _: usize) { did(Deed::ForgetChosenMagic); }
    0x1_40e1_1710 magic_slot(_actor: usize, hand: u32) -> usize { hand as usize }
    0x1_40e1_c270 unequip_spell(_manager: usize, _actor: usize, _spell: usize, slot: usize) {
        if slot == 1 { did(Deed::UnequipSpells); }
    }
    0x1_40d7_0af0 death_items(_actor: usize) { did(Deed::AddDeathItems); }
    0x1_40d8_fc20 can_be_disarmed(_actor: usize) -> bool { holds(|stage| stage.scene.can_be_disarmed) }
    0x1_40d7_8810 drop_weapons(_actor: usize) { did(Deed::DropWeapons); }
    0x1_41b1_2c80 random(_max: u32) -> u32 { stage(|stage| stage.random) }
    0x1_40c6_b910 dispel_all(_target: usize, _: bool) { did(Deed::DispelAll); }
    0x1_40d7_5280 hide_dropped(_actor: usize) { did(Deed::HideDroppedItems); }
    0x1_409c_c980 in_power_armor(_actor: usize) -> bool { holds(|stage| stage.scene.is_in_power_armor) }
    0x1_409c_c6a0 leave_power_armor(_actor: usize) { did(Deed::LeavePowerArmor); }
    0x1_401e_2990 frame_keyword() -> usize { 0 }
    0x1_4048_1020 link(_actor: usize, _to: usize, _keyword: usize) { did(Deed::UnlinkPowerArmor); }
    0x1_40e2_5d20 forget_base(_values: usize, _info: usize) { did(Deed::ForgetArmorRating); }

    // Furniture.
    0x1_4002_3f90 has_interaction(_actor: usize) -> bool { holds(|stage| stage.scene.interaction.is_some()) }
    0x1_4008_0710 has_extra(_list: usize, _kind: u8) -> bool { holds(|stage| stage.scene.interaction.is_some()) }
    0x1_403f_74a0 interaction(_actor: usize, to: &mut *const u32) -> bool {
        let Some(interaction) = stage(|stage| stage.scene.interaction) else { return false };
        // `RefrInteraction` has the one who uses at its fifth number, and then what is used.
        let mut made = [0u32; 8];
        made[2] = 1_000;
        let own = handle_of(address_of(0));
        (made[4], made[5]) = match interaction {
            Interaction::Uses(what) => (own, handle(what)),
            Interaction::IsUsed(by) => (handle(by), own),
        };
        *to = Box::leak(Box::new(made)).as_ptr();
        true
    }
    0x1_40f1_c740 is_used(_interaction: usize, _actor: usize) -> bool {
        holds(|stage| matches!(stage.scene.interaction, Some(Interaction::IsUsed(_))))
    }
    0x1_41b1_3830 make_arena(_arena: usize) {}
    0x1_40dd_8ee0 find_users(_actor: usize, _arena: usize) {}
    0x1_40dd_2510 kill_users(_arena: usize, _: usize) -> u32 { did(Deed::KillUsers); 1 }
    0x1_40de_4240 free_arena(_arena: usize) {}
    0x1_4019_bf60 stay_keyword() -> usize { STAYS }
    0x1_4040_f290 worldspace(_actor: usize) -> usize {
        if holds(|stage| stage.scene.is_in_sky) { NOTHING.as_ptr().addr() } else { 0 }
    }
    0x1_4049_3df0 cell_at(_world: usize, _position: usize) -> usize {
        // One that is attached, where people are knocked out of furniture.
        static CELL: [u8; 0x48] = [8; 0x48];
        CELL.as_ptr().addr()
    }
    0x1_40e7_3f40 knock_out(_process: usize, _actor: usize, _position: usize, _force: f32) { did(Deed::LeaveFurniture); }
    0x1_40e0_eaa0 stop_interacting(_actor: usize, at_once: bool, _: bool, _: bool) {
        did(if at_once { Deed::LeaveFurniture } else { Deed::GetUpFromFurniture });
    }
    0x1_40e7_5370 furniture(_process: usize, to: &mut u32) -> *const u32 { *to = PEOPLE as u32; to }
    0x1_40e7_5750 furniture_marker(_process: usize) -> u32 { 0 }
    0x1_4047_bec0 free_furniture(_furniture: usize, _marker: u32, _actor: usize, _: bool, _: bool) {
        did(Deed::FreeFurniture);
    }
    0x1_40d7_9c90 forget_reservation(_actor: usize) { did(Deed::ForgetReservation); }
    0x1_40e7_49c0 count_as_standing(_process: usize, _actor: usize, _: u32) { did(Deed::CountAsStanding); }
    0x1_4081_1b00 share_animation(_manager: usize, _one: usize, _other: usize) -> bool {
        holds(|stage| stage.scene.shares_animation)
    }
    0x1_4081_1bc0 leave_animations(_manager: usize, _handle: usize) { did(Deed::LeaveSharedAnimations); }

    // Their body.
    0x1_4040_5e50 get_model(actor: usize) -> usize { model(actor) }
    0x1_40e7_43e0 forget_knock(_process: usize, _actor: usize, _: bool) { did(Deed::ForgetKnock); }
    0x1_40dd_57d0 enable_constraints(_graphs: usize, _: usize) { did(Deed::EndParalysis); }
    0x1_41d8_e160 detach(_model: usize, _: bool) {}
    0x1_40e7_2e30 penetration(_process: usize, to: &mut usize) -> bool {
        *to = counted();
        true
    }
    0x1_41db_5490 prepare_ragdoll(_util: usize, _model: usize, _group: u32) { did(Deed::PrepareRagdoll); }
    0x1_41d8_0640 filter(_body: usize, to: &mut u32) -> *const u32 { *to = 0; to }
    0x1_40e7_8eb0 bumper(_process: usize) -> *const usize { BUMPER.as_ptr().cast() }
    0x1_40e7_2d50 walker(_process: usize) -> usize { walker_address() }
    0x1_403b_49a0 physics(_cell: usize) -> usize { NOTHING.as_ptr().addr() }
    0x1_40d6_43b0 enter_physics(_graphs: usize, _: usize) { did(Deed::EnterPhysics); }
    0x1_41d8_da30 set_layer(_model: usize, _layer: u32) { did(Deed::TouchAsDead); }
    0x1_401e_4420 has_ragdoll(_graphs: usize, to: &mut bool) { *to = holds(|stage| stage.subject.has_ragdoll); }
    0x1_40d6_4280 begin_ragdoll(_graphs: usize, _: usize) { did(Deed::BeginRagdoll); }
    0x1_40dd_4f80 change_motion(_graphs: usize, _: usize) {}
    0x1_4041_d9a0 unlock_bones(_graphs: usize, _: usize) {}
    0x1_40d7_0010 fall_limp(_actor: usize, data: *const usize) {
        // SAFETY: the data begins with the other person.
        did(Deed::FallLimp(unsafe { behind(data) }));
    }
    0x1_4063_bbe0 note_motion(_actor: usize, _: bool) { did(Deed::NoteMotion); }
    0x1_41ba_3be0 update_model(_model: usize, _: usize) {}
    0x1_41d7_0e90 set_motion(_model: usize, _: u32, _: bool, _: bool, _: bool) { did(Deed::MoveByPhysics); }
    0x1_40e4_5ff0 can_be_pushed(_process: usize) -> bool { holds(|stage| stage.scene.can_be_pushed) }
    0x1_40e4_5f60 forget_force(_process: usize) {}
    0x1_40e4_5f10 force(_process: usize) -> f32 {
        ASKED_FORCE.set(true);
        stage(|stage| stage.scene.force)
    }
    0x1_40e4_5f90 force_direction(_process: usize) -> usize { NOTHING.as_ptr().addr() }
    0x1_41d8_ceb0 push_at_least(_model: usize, _speed: usize, _: bool) { did(Deed::Push(Push::AtLeast)); }
    0x1_40e0_74f0 push_by_blow(_actor: usize, attacker: usize, force: f32, magic_factor: f32) {
        ASKED_FORCE.set(false);
        did(Deed::Push(Push::Blow { attacker: key_at(attacker), force, magic_factor }));
    }
    0x1_41d8_cee0 push_onward(_model: usize, velocity: &[f32; 3], _: bool) {
        // The actor looks along y and stands still, so that is the speed, whichever way it goes.
        let speed = velocity[1];
        did(Deed::Push(if ASKED_FORCE.replace(false) { Push::Onward { speed } } else { Push::Forward { speed } }));
    }
    0x1_40d7_59b0 remove_walker(_actor: usize) -> bool { did(Deed::RemoveWalker); true }
    0x1_40d6_4490 leave_graph_physics(_holder: usize, _: usize) { did(Deed::KeepWalker); }
    0x1_4015_3b50 mark_placed(_form: usize, _: bool) { did(Deed::MarkBodyPlaced); }
    0x1_4008_86f0 keep_ragdoll(_extra: usize, _actor: usize) { did(Deed::KeepRagdoll); }
    0x1_40da_d3c0 crash(_actor: usize) { did(Deed::CrashLand); }
    0x1_4049_67c0 leave_sky(_world: usize, _actor: usize) { did(Deed::LeaveSky); }
    0x1_40d9_89c0 restore_body(_actor: usize) { did(Deed::RestoreBody); }
    0x1_41d9_8640 place_walker(_walker: usize, _position: usize) { did(Deed::PlaceWalker); }
    0x1_40d9_e8f0 restore_limbs(_actor: usize) { did(Deed::RestoreLimbs); }
    0x1_4009_71d0 remove_limbs_extra(_extra: usize) {}
    0x1_40d5_be80 restore_look(_queue: usize, _actor: usize) {}
    0x1_400e_3d80 load_model(_loader: usize, _actor: usize, _: u32, _: bool) { did(Deed::LoadModel); }
    0x1_40d5_a260 follow_animations(_queue: usize, _model: usize, _: u32, _: bool) { did(Deed::FollowAnimations); }
    0x1_4043_0ae0 reset_graph(_actor: usize) { did(Deed::ResetGraph); }

    // Being reset.
    0x1_40d7_4e00 enable(_actor: usize) { did(Deed::EnableAfterFading); }
    0x1_4040_ec60 respawns(_actor: usize) -> bool { holds(|stage| stage.reset.respawns) }
    0x1_40d7_9250 choose(_actor: usize, _now: u32) -> bool {
        let is_leveled = holds(|stage| stage.reset.is_leveled);
        if is_leveled {
            did(Deed::ChooseLeveled);
        }
        is_leveled
    }
    0x1_40cd_e490 forget_state(_save: usize, _actor: usize) { did(Deed::ForgetSavedState); }
    0x1_4009_5c80 forget_saved_animation(_extra: usize) {}
    0x1_40f0_3850 add_to_list(_lists: usize, _handle: usize, _kind: u32) {}
    0x1_40df_7510 forget_values(_actor: usize, _: bool) { did(Deed::ForgetValues); }
    0x1_4008_db30 ashes(_extra: usize) -> *const u32 {
        // The last one of the people here.
        static ASHES: u32 = PEOPLE as u32;
        &raw const ASHES
    }
    0x1_4040_ee00 delete(what: usize) {
        let is_final = false;
        did(if what == address_of(0) { Deed::Delete { is_final } } else { Deed::DeleteAshes { is_final } });
    }
    0x1_4041_15c0 delete_for_good(_what: usize, _: bool) {
        stage(|stage| match stage.notes.last_mut() {
            Some(Note::Did(Deed::Delete { is_final } | Deed::DeleteAshes { is_final })) => *is_final = true,
            _ => panic_in_game("deleted for good, but not deleted", 0),
        });
    }
    0x1_403b_ce30 is_in_cell(_cell: usize, _position: usize) -> bool { holds(|stage| stage.reset.starts_here) }
    0x1_4040_c060 set_place(_actor: usize, _place: usize) {}
    0x1_4040_bd70 set_angle(actor: usize, angle: usize) {
        did(Deed::Return { as_placed: angle == actor + place::PLACED_ANGLE });
    }
    0x1_4009_8a70 has_alias(_extra: usize) -> bool { holds(|stage| stage.reset.body.is_for_quest) }
    0x1_403f_5de0 has_quest_item(_actor: usize) -> bool { false }
    0x1_4015_3cc0 is_made(_form: usize) -> bool { holds(|stage| stage.reset.body.is_made) }

    // Their values.
    0x1_40d7_a370 recover(_actor: usize) { did(Deed::Recover); }
    0x1_40df_7140 damage_value(_actor: usize, _layer: u32, _info: usize, by: f32, cause: usize) {
        did(Deed::ChangeHealth { by, cause: key_at(cause) });
    }
    0x1_4065_d800 bleedout_health(_owner: usize, _base: usize, _class: usize) -> f32 {
        stage(|stage| stage.subject.bleedout_health)
    }

    // What others know and do.
    0x1_40dd_6240 note_body(_manager: usize, _: usize) -> u32 { did(Deed::NoteBody); 1 }
    0x1_4102_9300 tell_group(_group: usize, _actor: usize, killer: usize) {
        did(Deed::TellGroup { killer: key_at(killer) });
    }
    0x1_4089_dd90 tell_fighter(_controller: usize, attacker: usize, damage: f32) {
        did(Deed::TellFighter { attacker: key_at(attacker), damage });
    }
    0x1_4089_df50 is_target(_controller: usize, other: usize) -> bool { asks(other, |person| person.is_known_enemy) }
    0x1_40d9_0bd0 attacks_anyway(_actor: usize, other: usize) -> bool { asks(other, |person| person.is_attacked_on_sight) }
    0x1_40d7_ed10 law(_actor: usize) -> usize { usize::from(holds(|stage| stage.scene.has_law)) }
    0x1_40da_2fb0 reaction(_actor: usize, _player: usize) -> u32 { if holds(|stage| stage.scene.is_friend) { 3 } else { 1 } }
    0x1_40e2_a4d0 is_aggressor(_process: usize) -> bool { holds(|stage| stage.scene.is_aggressor) }
    0x1_4002_43e0 sneaks(actor: usize) -> bool { asks(actor, |person| person.is_sneaking) }
    0x1_40e7_7d60 commander(process: usize, to: &mut u32) -> *const u32 {
        // SAFETY: this is the process of somebody from here, who is written behind it.
        let who = key_at(unsafe { at(process + PROCESS_SIZE) }).expect("somebody from here");
        *to = handle(stage(|stage| stage.persons[stage.place(who)].commander));
        to
    }
    0x1_4065_cb60 sound_level(level: u32, _factor: f32) -> u32 {
        // SAFETY: the setting for how long others can hear it.
        did(Deed::MakeNoise { is_quiet: level == 2, seconds: unsafe { at(0x1_4371_9a10) } });
        0
    }
    0x1_40d8_4330 call_murder(_actor: usize, murderer: usize) {
        did(Deed::CallMurder { murderer: key_at(murderer).expect("a murderer") });
    }
    0x1_40f0_6310 leave_living(_lists: usize, _: usize) { did(Deed::LeaveLiving); }
    0x1_400f_9750 count_dead(_world: usize, _base: usize, _: u32) { did(Deed::CountDead); }
    0x1_400f_9630 forget_dead(_world: usize, _base: usize) { did(Deed::ForgetDeadCount); }
    0x1_4048_0d10 matters(_actor: usize, _: usize) -> bool { holds(|stage| stage.scene.matters_in_location) }
    0x1_4038_0cd0 mark(_id: u32, _: u32, is_dead: bool) { did(Deed::MarkInLocation { is_dead }); }
    0x1_4037_f2a0 is_boss(_actor: usize) -> bool { holds(|stage| stage.scene.is_boss || stage.back.is_boss) }
    0x1_4037_ffc0 check_cleared(_location: usize, _: bool, _: bool) { did(Deed::CheckLocationCleared); }
    0x1_405b_3d00 become_enemy(_base: usize) { did(Deed::BecomeEnemy); }
    0x1_4014_a0d0 mark_factions(_base: usize, _: u32) { did(Deed::MarkFactions); }
    0x1_4058_8c20 relationship(_one: usize, _other: usize) -> u32 { 0 }

    // The player.
    0x1_402f_7b50 instance(to: &mut [usize; 2], form: usize, _data: usize) -> usize {
        *to = [form, 0];
        to.as_ptr().addr()
    }
    0x1_4056_0d00 ask_perks(which: u32, _owner: usize, _: usize, _: usize) {
        match which {
            9 => did(Deed::TellPerksOfKill),
            0x52 => ASKED_PERKS.set(true),
            _ => {}
        }
    }
    0x1_40ea_6b50 murderer(_player: usize) { did(Deed::MarkMurderer); }
    0x1_4008_a430 instance_data(_extra: usize) -> usize { 0 }
    0x1_405b_3240 worth(_base: usize, _data: usize) -> u16 { 7 }
    0x1_40eb_06b0 difficulty(_player: usize) -> u32 { 2 }
    0x1_4066_4b80 reward(_kind: u32, _difficulty: u32, points: f32) -> f32 { points }
    0x1_40df_fd00 weapon(_actor: usize, to: &mut [usize; 2], _: u32) -> usize {
        *to = [0; 2];
        to.as_ptr().addr()
    }
    0x1_40db_90f0 experience(_player: usize, _points: f32) {
        did(Deed::GiveExperience { asks_perks: ASKED_PERKS.replace(false) });
    }
    0x1_40da_35a0 forget_reactions(_player: usize, _: bool) { did(Deed::ForgetReactions); }
    0x1_4204_3f30 close_menus(_ui: usize) { did(Deed::CloseMenus); }
    0x1_40fe_1e30 show_death(_vats: usize) { did(Deed::ShowDeath); }
    0x1_40fe_2290 current_action(_vats: usize, to: &mut *const u32) -> bool {
        static DEATH: [u32; 4] = [1_000, 9, 0, 0];
        *to = DEATH.as_ptr();
        true
    }
    0x1_402b_fcd0 release_action(_action: usize) {}
    0x1_41d8_1150 forget_motion(_model: usize, _: bool) { did(Deed::ForgetBodyMotion); }
    0x1_40dd_e420 rest_body(_model: usize, _: usize) { did(Deed::RestBody); }
    0x1_4124_bad0 watch_down(_camera: usize) { did(Deed::WatchDown(true)); }
    0x1_4124_bb50 watch_up(_camera: usize, _: bool) { did(Deed::WatchDown(false)); }
    0x1_40ae_1e90 message(_text: usize, _sound: usize, _: bool, _: bool) {}
    0x1_403f_7520 block(_actor: usize, _reason: usize, _: u32) { did(Deed::BlockControls(true)); }
    0x1_403f_7650 unblock(_actor: usize) { did(Deed::BlockControls(false)); }
    0x1_40fe_20e0 end_vats(_vats: usize, _: bool, _: bool, _: bool) { did(Deed::EndVats); }
    0x1_401e_f270 in_workshop() -> bool { true }
    0x1_40be_fe30 close_workshop(_: bool) { did(Deed::CloseWorkshop); }

    // News.
    0x1_4043_59b0 fell_down(_who: usize) { tell(News::FellDown); }
    0x1_40df_ca20 bleedout(_who: usize) { tell(News::Bleedout); }
    0x1_4043_57e0 dying(_who: usize, killer: *const usize) {
        // SAFETY: the game gives counted pointers.
        tell(News::Dying { killer: unsafe { behind(killer) } });
    }
    0x1_4043_5740 dead(_who: usize, killer: *const usize) {
        // SAFETY: as above.
        tell(News::Dead { killer: unsafe { behind(killer) } });
    }
    0x1_4043_5640 deferred(_who: usize, killer: *const usize) {
        // SAFETY: as above.
        tell(News::DeathDeferred { killer: unsafe { behind(killer) } });
    }
    0x1_40dc_6010 kill_source() -> usize { 0 }
    0x1_40de_cb80 killed(_source: usize, event: *const usize) {
        // SAFETY: the event begins with the killer.
        tell(News::Killed { killer: unsafe { behind(event) } });
    }
    0x1_4040_eff0 location(_actor: usize) -> usize { 0 }
    0x1_407e_62e0 make_story(_event: usize, _who: usize, killer: usize) { STORY_KILLER.set(killer); }
    0x1_4038_ad70 stories() -> usize { 0 }
    0x1_407e_d840 story(_manager: usize, _: u32, _event: usize) {
        tell(News::Story { killer: key_at(STORY_KILLER.get()) });
    }
    0x1_4043_81a0 consciousness(is_lost: bool, _who: usize) { tell(News::Consciousness { is_lost }); }
    0x1_40ee_49f0 player_killed(_source: usize, event: *const [u32; 3]) {
        // SAFETY: the event has the player, the killer and the damage.
        let [_, killer, damage] = unsafe { *event };
        tell(News::PlayerKilled { killer: key_of(killer), damage: f32::from_bits(damage) });
    }

    // The rest.
    0x1_40d5_9480 queue_kill(_queue: usize, _who: usize, damage: f32, _limb: usize, is_told: bool, is_limp: bool) {
        did(Deed::QueueKill { damage, is_told, is_limp });
    }
    0x1_40d5_83f0 run_script(_queue: usize, _which: u32, _who: usize, number: f64) {
        did(Deed::TellScriptsOfDamage(number as f32));
    }
    0x1_4009_b900 essential_by_script(_extra: usize, to: &mut bool) -> bool {
        by_script(stage(|stage| stage.scene.essential), to)
    }
    0x1_4009_b940 protected_by_script(_extra: usize, to: &mut bool) -> bool {
        by_script(stage(|stage| stage.scene.protected), to)
    }
    0x1_4008_f820 leveled_base(_extra: usize) -> usize { 0 }
    0x1_4009_8b40 essential_by_quest(_extra: usize) -> bool { holds(|stage| stage.scene.essential.by_quest) }
    0x1_4009_8b70 protected_by_quest(_extra: usize) -> bool { holds(|stage| stage.scene.protected.by_quest) }
    0x1_403f_3ae0 placed_dead(who: usize) -> bool {
        crowd_member(who).map_or_else(|| holds(|stage| stage.back.is_placed_dead), |body| body.is_placed_dead)
    }
    0x1_403f_3b30 placed_unconscious(_who: usize) -> bool { holds(|stage| stage.back.is_placed_unconscious) }
    0x1_4009_5e90 forget_saved_body(_extra: usize) { did(Deed::ForgetSavedBody); }
    0x1_400f_73a0 is_loaded(_world: usize, _cell: usize, _: bool) -> bool { holds(|stage| stage.back.is_cell_loaded) }
    0x1_400f_8b00 priority(_world: usize, _cell: usize, _: u32) -> u32 { 0 }
    0x1_40e2_8120 begin_thinking(process: usize) -> usize {
        if holds(|stage| stage.subject.is_player()) {
            did(Deed::ThinkAnew);
            return OWN_PROCESS.get();
        }
        did(Deed::BeginThinking);
        // What the constructor writes, as far as it matters: nobody looks at them closely.
        // SAFETY: the game has made room for a process.
        unsafe {
            write(process, [0u8; PROCESS_SIZE]);
            write(process + 0xdf, Attention::Low as u8);
        }
        process
    }
    0x1_40e3_4b00 end_thinking(_process: usize) {}
    0x1_40d7_3dd0 process_kind(_actor: usize) -> u32 { 0 }
    0x1_40f0_3950 leave_list(_lists: usize, _handle: usize, _kind: u32) {}
    0x1_40e3_4d00 think_closely(process: usize, _actor: usize) {
        // What the constructors of the three parts of a process write.
        // SAFETY: the process of somebody close has both parts.
        unsafe {
            write(process + 0x98, [0.0f32; 3]);
            let (middle_high, high): (usize, usize) = (at(process + 0x8), at(process + 0x10));
            write(middle_high + 0x434, [0.0f32; 2]);
            write(middle_high + 0x454, 0.0f32);
            write(middle_high + 0x488, 0u32);
            for flag in [0x4ae, 0x4b3, 0x4b5] {
                write(middle_high + flag, false);
            }
            write(high + 0x3dc, 0.0f32);
            write(high + 0x3ec, 20.0f32);
            write(high + 0x3f4, 0.0f32);
        }
    }
    0x1_40d1_dba0 hour(_calendar: usize) -> f32 { stage(|stage| stage.scene.hour) }
    0x1_4040_f6f0 distance(_one: usize, _other: usize) -> f32 { stage(|stage| stage.scene.distance_squared) }
    0x1_40df_f960 fights(_actor: usize, _other: usize) -> bool { holds(|stage| stage.subject.fights_player) }
    0x1_40d9_06e0 would_fight(_actor: usize, _other: usize) -> bool { false }
}

thread_local! {
    /// The process of the one that it is about.
    static OWN_PROCESS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static ASKED_PERKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STORY_KILLER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Whether the game asked how strong the deadly blow was, and has not pushed the body yet.
    static ASKED_FORCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WALKER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn panic_in_game(what: &str, number: usize) -> ! {
    // A panic cannot pass through the game's code.
    eprintln!("{what}: {number:#x}");
    std::process::abort();
}

fn resolve_any(handle: &u32, to: &mut usize) -> bool {
    *to = address_at(*handle);
    if *to != 0 {
        // SAFETY: an actor has its count there. The game takes one off again.
        unsafe { *((*to + place::COUNT) as *mut u32) += 1 };
    }
    *to != 0
}

fn play_asked() -> bool {
    stage(|stage| {
        let animation = stage.asked.expect("an animation was asked for");
        stage.play(animation)
    })
}

fn asks(address: usize, question: impl FnOnce(&f4_ai::life::Person) -> bool) -> bool {
    let key = key_at(address).expect("somebody from here");
    stage(|stage| question(&stage.persons[stage.place(key)]))
}

fn by_script(sources: Sources, to: &mut bool) -> bool {
    if let Some(answer) = sources.by_script {
        *to = answer;
    }
    sources.by_script.is_some()
}

/// What the game gets as its default objects: each place has its own distance from the start.
static ACTIONS: [usize; 0x200] = {
    let mut actions = [0; 0x200];
    let mut place = 0;
    while place < actions.len() {
        actions[place] = place * 8;
        place += 1;
    }
    actions
};

/// `BGSBodyPartData` with one part.
static BODY: [usize; 0x40] = {
    let mut body = [0; 0x40];
    body[0x58 / 8] = 1;
    body
};

/// Functions of a table that is mostly empty.
struct Table<const SIZE: usize>([*const c_void; SIZE]);

// SAFETY: the pointers are functions.
unsafe impl<const SIZE: usize> Sync for Table<SIZE> {}

extern "win64" fn restore_bumper(_: usize, _: usize) {
    did(Deed::RestoreBumper);
}

extern "win64" fn remove_bumper(_: usize) {
    did(Deed::RemoveBumper);
}

static BUMPER_TABLE: Table<0x30> = {
    let mut table = [ptr::null(); 0x30];
    table[0x170 / 8] = restore_bumper as *const c_void;
    table[0x178 / 8] = remove_bumper as *const c_void;
    Table(table)
};

/// `bhkNPCollisionObject`, which begins with its table.
static BUMPER: [&Table<0x30>; 1] = [&BUMPER_TABLE];

extern "win64" fn velocity(_: usize, to: &mut [f32; 4]) {
    *to = [0.0; 4];
}

extern "win64" fn nothing() -> usize {
    0
}

static WALKER_TABLE: Table<0x60> = {
    let mut table = [nothing as *const c_void; 0x60];
    table[0x1c8 / 8] = velocity as *const c_void;
    Table(table)
};

/// How many bytes at the start of a function a stand-in writes over.
const START: usize = 12;

/// Starts of functions as they are again when this is gone.
pub struct Patch(Vec<(usize, [u8; START])>);

impl Patch {
    fn new(addresses: impl Iterator<Item = usize>) -> Self {
        // SAFETY: each is the start of a function, which has this many bytes with the gap behind it.
        Self(addresses.map(|address| (address, unsafe { at(address) })).collect())
    }

    /// Lets the game call these functions instead of its own.
    pub fn stand_ins(game: &mut Game, functions: &[(usize, *const c_void)]) -> Self {
        let patch = Self::new(functions.iter().map(|(address, _)| *address));
        for (address, function) in functions {
            // SAFETY: the stand-ins have the signatures of the originals.
            unsafe { game.replace(*address, *function) };
        }
        patch
    }

    /// Lets the game have these functions of its own again that [`prepare`] replaced.
    pub fn originals(addresses: &[usize]) -> Self {
        let patch = Self::new(addresses.iter().copied());
        let starts = STARTS.get().expect("the game was prepared");
        for (address, start) in starts.iter().filter(|(address, _)| addresses.contains(address)) {
            // SAFETY: these bytes come from there.
            unsafe { write(*address, *start) };
        }
        patch
    }
}

impl Drop for Patch {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: as in `new`.
            unsafe { write(*address, *start) };
        }
    }
}

/// How the functions begin that [`prepare`] replaces.
static STARTS: OnceLock<Vec<(usize, [u8; START])>> = OnceLock::new();

/// Memory with zeros that is never freed.
pub fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

fn walker_address() -> usize {
    if WALKER.get() == 0 {
        let walker = zeros(0x800);
        // SAFETY: it begins with its table.
        unsafe { *(walker as *mut *const Table<0x60>) = &WALKER_TABLE };
        WALKER.set(walker);
    }
    WALKER.get()
}

/// Something counted that the game never frees.
fn counted() -> usize {
    thread_local!(static COUNTED: usize = zeros(0x40));
    COUNTED.with(|counted| {
        // SAFETY: what is counted has its number there.
        unsafe { *((counted + 0x8) as *mut u32) = 1_000 };
        *counted
    })
}

// Functions of an actor's own tables.

extern "win64" fn add_change(_: usize, change: u32) {
    did(Deed::Save(saved(change)));
}

extern "win64" fn remove_change(_: usize, change: u32) {
    did(Deed::SaveNoMore(saved(change)));
}

fn saved(change: u32) -> Saved {
    match change {
        0x400 => Saved::Life,
        0x4 => Saved::Body,
        0x2_0000 => Saved::Limbs,
        _ => panic_in_game("a change that nobody knows", change as usize),
    }
}

pub extern "win64" fn undelete(_: usize, _: bool) {
    did(Deed::Undelete);
}

extern "win64" fn scene(_: usize) -> usize {
    if holds(|stage| stage.scene.is_in_scene) { SCENE } else { 0 }
}

extern "win64" fn stop_talking(_: usize, _: bool) {
    did(Deed::StopTalking);
}

extern "win64" fn is_child(_: usize) -> bool {
    holds(|stage| stage.subject.is_child)
}

extern "win64" fn leave_physics(_: usize, _: bool) {
    did(Deed::RemoveFromPhysics);
}

extern "win64" fn starting_angle(_: usize, to: &mut [f32; 3]) -> *const [f32; 3] {
    *to = [0.0; 3];
    to
}

extern "win64" fn enter_world(_: usize) {
    did(Deed::EnterWorld);
}

extern "win64" fn model(_: usize) -> usize {
    if holds(|stage| stage.subject.has_model) { NOTHING.as_ptr().addr() } else { 0 }
}

extern "win64" fn is_body_visible(_: usize) -> bool {
    holds(|stage| !stage.scene.is_body_hidden)
}

extern "win64" fn reset_inventory(_: usize, _: bool) {
    did(Deed::ResetInventory);
}

extern "win64" fn heading(_: usize) -> f32 {
    0.0
}

extern "win64" fn group(_: usize) -> usize {
    1
}

extern "win64" fn is_in_combat(_: usize) -> bool {
    true
}

extern "win64" fn stop_fighting(_: usize) {
    did(Deed::StopFighting);
}

extern "win64" fn player_state(_: usize, state: &u32) {
    tell(News::PlayerState(LifeState::from_number(*state as u8).expect("a state")));
}

extern "win64" fn graphs(_: usize, to: &mut usize) -> bool {
    *to = counted();
    true
}

extern "win64" fn graph_flag(_: usize, _which: u32, to: &mut bool) -> bool {
    *to = holds(|stage| stage.scene.keeps_walker);
    true
}

extern "win64" fn has_keyword(_: usize, keyword: usize, _: usize) -> bool {
    keyword == STAYS && holds(|stage| stage.subject.stays_in_furniture)
}

extern "win64" fn health(_: usize, _: usize) -> f32 {
    stage(|stage| stage.scene.health)
}

extern "win64" fn full_health(_: usize, _: usize) -> f32 {
    stage(|stage| stage.scene.full_health)
}

extern "win64" fn change_value(_: usize, layer: u32, _: usize, by: f32) {
    if layer != 2 {
        panic_in_game("a change that is no damage", layer as usize);
    }
    // The same call gives back all health when somebody is resurrected.
    did(if IS_RETURNING.get() { Deed::RestoreHealth } else { Deed::ChangeHealth { by, cause: None } });
}

thread_local! {
    static IS_RETURNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

extern "win64" fn is_invulnerable(_: usize) -> bool {
    IS_INVULNERABLE.get()
}

thread_local! {
    pub static IS_INVULNERABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

extern "win64" fn forget_movement(_: usize, _: u32) -> bool {
    did(Deed::ForgetMovement);
    true
}

extern "win64" fn sitting(_: usize) -> u32 {
    // Sleeping, sitting, or nothing.
    stage(|stage| {
        if stage.subject.is_asleep {
            7
        } else if stage.scene.is_seated {
            3
        } else {
            0
        }
    })
}

/// The size of an `AIProcess`. Here, the address of the actor is written behind it.
pub const PROCESS_SIZE: usize = 0xe8;

/// The people of the game.
pub struct Cast {
    actors: [usize; PEOPLE],
    processes: [usize; PEOPLE],
    middle_high: usize,
    high: usize,
    vats: usize,
    menu: usize,
    location: usize,
}

/// Cuts the game off from everything that is not about life and death.
pub fn prepare(game: &mut Game) -> Cast {
    // These need functions that are replaced below.
    let cast = Cast::new(game);
    const SINGLETONS: [usize; 12] = [
        // What is read from plugins.
        0x1_458c_f080,
        0x1_458d_0ae0,
        0x1_458c_eb28,
        0x1_45ac_64f0,
        0x1_458c_ee98,
        0x1_459d_9dc8,
        0x1_459d_7608,
        0x1_459d_75c8,
        0x1_458d_0ac0,
        0x1_45aa_4288,
        0x1_458d_0898,
        0x1_45a7_3360,
    ];
    STARTS.get_or_init(|| {
        // SAFETY: these are functions, which are not replaced yet.
        functions().iter().map(|(address, _)| (*address, unsafe { at(*address) })).collect()
    });
    for (address, function) in functions() {
        // SAFETY: the stand-ins take the arguments of the originals that they look at.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: as above. The event of the player goes to whoever listens.
    unsafe { game.replace(PLAYER_STATE_EVENT, player_state as *const c_void) };
    // SAFETY: the game has pointers there.
    unsafe {
        for place in SINGLETONS {
            *game.global::<*const u64>(place) = NOTHING.as_ptr();
        }
        *game.global::<u32>(NO_HANDLE) = 0;
    }
    cast
}

const PLAYER_STATE_EVENT: usize = 0x1_40ee_a3f0;

impl Cast {
    fn new(game: &Game) -> Self {
        static ACTORS: OnceLock<[usize; PEOPLE]> = OnceLock::new();
        let actors = *ACTORS.get_or_init(|| {
            std::array::from_fn(|_| {
                let GameForm { address } = game.create_form(Tag(*b"ACHR")).expect("an actor");
                copy_tables(address);
                address
            })
        });
        let processes = std::array::from_fn(|_| zeros(PROCESS_SIZE + 8));
        for (actor, process) in actors.iter().zip(processes) {
            // SAFETY: the memory has this size.
            unsafe { *((process + PROCESS_SIZE) as *mut usize) = *actor };
        }
        ADDRESSES.set(actors);
        OWN_PROCESS.set(processes[0]);
        Self {
            actors,
            processes,
            middle_high: zeros(0x4c0),
            high: zeros(0x5a0),
            vats: zeros(0x200),
            menu: zeros(0x100),
            location: zeros(0x200),
        }
    }

    /// The one that it is about.
    pub fn actor(&self) -> usize {
        self.actors[0]
    }

    pub fn addresses(&self) -> [usize; PEOPLE] {
        self.actors
    }

    pub fn process(&self) -> usize {
        self.processes[0]
    }

    /// Lets the people of the game be as in `stage`, and the one that it is about as in `life`.
    pub fn set(&self, game: &Game, stage: &Stage, life: &Life) {
        let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
        for (place, actor) in self.actors.iter().enumerate() {
            let person = &stage.persons[place];
            // SAFETY: the places are those of the original's fields, and the game does not run meanwhile.
            unsafe {
                write(*actor + place::COUNT, 100u32);
                write(*actor + place::FLAGS, bit(person.is_companion, 26));
                write(*actor + place::PROCESS, self.processes[place]);
                write(*actor + place::BASE, self.base(*actor));
            }
        }
        let actor = self.actor();
        let handle_of_key = |key: Option<ActorKey>| key.map_or(0, |key| stage.place(key) as u32 + 1);
        let (subject, scene) = (&stage.subject, &stage.scene);
        let knock = match scene.knock {
            Knock::None => [0, 7][stage.random as usize % 2],
            Knock::Changing => [5, 6][stage.random as usize % 2],
            Knock::Falling => [1, 2, 3, 4, 8][stage.random as usize % 5],
        };
        let interacting = match (scene.is_interacting, subject.is_using_furniture) {
            (false, _) => 0,
            (true, true) => 2,
            (true, false) => [1, 3][stage.random as usize % 2],
        };
        // SAFETY: as above.
        unsafe {
            let flies = if scene.falls_from_sky { 2 } else { [0, 5][stage.random as usize % 2] };
            write(
                actor + place::POSTURE,
                u32::from(life.state.number()) << 17 | knock << 21 | flies << 14 | bit(scene.is_swimming, 10),
            );
            write(actor + place::MORE_POSTURE, interacting << 18 | bit(scene.is_in_paired_animation, 21) | 0x3a00);
            let flags = [(scene.ignores_friendly_hits, 20), (stage.back.is_disabled, 11)];
            write(actor + place::FORM_FLAGS, flags.iter().fold(0, |all, (is_set, place)| all | bit(*is_set, *place)));
            write(actor + place::SEEN, u32::from(stage.reset.was_seen));
            let flags = [
                (life.is_murder, 2),
                (life.died_unseen, 11),
                (life.is_settled, 23),
                (subject.is_companion, 26),
                (scene.is_paralyzed, 31),
            ];
            write(actor + place::FLAGS, flags.iter().fold(0, |all, (is_set, place)| all | bit(*is_set, *place)));
            let flags = [
                (life.needs_help, 5),
                (life.is_in_bleedout_animation, 6),
                (true, 14),
                (scene.is_angry_with_player, 11),
                (scene.is_trespassing, 12),
                (life.protection.is_essential, 18),
                (life.protection.is_protected, 19),
                (life.dies_in_animation, 29),
            ];
            write(actor + place::OTHER_FLAGS, flags.iter().fold(0, |all, (is_set, place)| all | bit(*is_set, *place)));
            write(actor + place::MORE_FLAGS, bit(scene.is_not_spared, 8));
            write(actor + place::KILLER, handle_of_key(life.killer));
            write(actor + place::COMBAT, if subject.is_fighting { NOTHING.as_ptr().addr() } else { 0 });
            write(actor + place::CRITICAL_STAGE, u32::from(stage.back.has_lost_look));
            write(actor + place::LOCATION, self.location);
            write(self.location + 0x134, stage.location_is_cleared);

            let cell = self.part(0);
            write(cell + 0x10, bit(scene.is_in_sky, 13));
            write(actor + place::CELL, cell);
            let loaded = self.part(1);
            write(loaded + 0x20, u16::from(scene.is_body_ready));
            write(actor + place::LOADED, loaded);
            let race = self.part(2);
            write(race + 0x1a0, bit(subject.is_immobile, 9));
            write(race + 0x1d8, bit(scene.falls_from_sky, 15));
            write(actor + place::RACE, race);

            let base = self.base(actor);
            let (essential, protected) = (scene.essential.by_record, scene.protected.by_record);
            let flags = [(essential, 1), (protected, 11), (stage.back.is_unique, 5), (scene.is_death_untold, 20)];
            write(base + 0x70, flags.iter().fold(0, |all, (is_set, place)| all | bit(*is_set, *place)));
        }
        self.set_process(stage, life);
        self.set_world(game, stage);
    }

    fn set_process(&self, stage: &Stage, life: &Life) {
        let process = self.process();
        // SAFETY: the places are those of the original's fields.
        unsafe {
            let attention = stage.subject.attention;
            write(self.actor() + place::PROCESS, if attention.is_some() { process } else { 0 });
            write(process + 0xdf, attention.map_or(0, |attention| attention as u8));
            write(process + 0x8, if life.near.is_some() { self.middle_high } else { 0 });
            write(process + 0x10, if life.close.is_some() { self.high } else { 0 });
            write(process + 0x98, [life.down_seconds, life.death_hour, life.damage_by_player]);
            if let Some(near) = &life.near {
                let middle_high = self.middle_high;
                write(middle_high + 0x434, [near.bleedout_rate, near.health_to_get_up]);
                write(middle_high + 0x454, near.deferral.seconds);
                write(middle_high + 0x488, near.deferral.blows);
                write(middle_high + 0x4ae, near.dies_from_bleedout);
                write(middle_high + 0x4b3, near.is_kill_queued);
                write(middle_high + 0x4b5, near.deferral.by_script);
            }
            if let Some(close) = &life.close {
                write(self.high + 0x3dc, -close.dead_seconds);
                write(self.high + 0x3ec, close.breath);
                write(self.high + 0x3f4, close.dying_seconds);
            }
        }
    }

    fn set_world(&self, game: &Game, stage: &Stage) {
        let actor = self.actor();
        let player = self.actors[stage.player];
        let is_player = stage.subject.is_player();
        // SAFETY: the game has these numbers there, and the actor's table is a copy.
        unsafe {
            for place in PLAYER {
                *game.global::<usize>(place) = player;
            }
            *game.global::<u32>(PLAYER_HANDLE) = stage.player as u32 + 1;
            *game.global::<u32>(IS_BUSY) = u32::from(stage.scene.is_busy);
            *game.global::<bool>(IS_IMMORTAL) = stage.scene.is_immortal;
            // `MenuTopicManager` has whom it is about.
            write(self.menu + 0x14, u32::from(stage.subject.is_in_dialogue_menu));
            *game.global::<usize>(MENU) = self.menu;
            let proxy = stage.persons.iter().position(|person| person.stands_for_player);
            write(walker_address() + 0x300, 0u32);
            write(self.vats + 0x40, u32::from(stage.scene.is_death_shown));
            write(self.vats + 0xa0, proxy.map_or(0, |place| self.actors[place]));
            *game.global::<usize>(VATS) = self.vats;
            let table: *mut usize = at(actor);
            *table.byte_add(0x828) = if is_player { 0x1_40e9_c0c0 } else { 0x1_40d9_8580 };
        }
    }

    /// A `TESNPC` for somebody, as far as the game looks at it.
    fn base(&self, actor: usize) -> usize {
        thread_local!(static BASES: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) });
        BASES.with_borrow_mut(|bases| {
            if let Some((_, base)) = bases.iter().find(|(other, _)| *other == actor) {
                return *base;
            }
            let base = zeros(0x400);
            // SAFETY: it has its class there.
            unsafe { write(base + 0x240, zeros(0x100)) };
            bases.push((actor, base));
            base
        })
    }

    /// Other objects that the actor points to.
    fn part(&self, which: usize) -> usize {
        thread_local!(static PARTS: [usize; 3] = std::array::from_fn(|_| zeros(0x800)));
        PARTS.with(|parts| parts[which])
    }

    /// What the game has for the life of the actor now.
    pub fn life(&self, before: &Life) -> Life {
        let actor = self.actor();
        let bit = |number: u32, place: u32| number >> place & 1 == 1;
        // SAFETY: the places are those of the original's fields.
        unsafe {
            let posture: u32 = at(actor + place::POSTURE);
            let flags: u32 = at(actor + place::FLAGS);
            let others: u32 = at(actor + place::OTHER_FLAGS);
            let mut life = Life {
                state: LifeState::from_number((posture >> 17 & 0xf) as u8).expect("a state"),
                killer: key_of(at(actor + place::KILLER)),
                is_murder: bit(flags, 2),
                died_unseen: bit(flags, 11),
                is_settled: bit(flags, 23),
                needs_help: bit(others, 5),
                is_in_bleedout_animation: bit(others, 6),
                dies_in_animation: bit(others, 29),
                ..before.clone()
            };
            life.protection.is_essential = bit(others, 18);
            life.protection.is_protected = bit(others, 19);
            let process = self.process();
            if at::<usize>(actor + place::PROCESS) == process {
                [life.down_seconds, life.death_hour, life.damage_by_player] = at(process + 0x98);
            }
            if let Some(near) = &mut life.near {
                let middle_high = self.middle_high;
                [near.bleedout_rate, near.health_to_get_up] = at(middle_high + 0x434);
                near.deferral.seconds = at(middle_high + 0x454);
                near.deferral.blows = at(middle_high + 0x488);
                near.dies_from_bleedout = at::<u8>(middle_high + 0x4ae) != 0;
                near.is_kill_queued = at::<u8>(middle_high + 0x4b3) != 0;
                near.deferral.by_script = at::<u8>(middle_high + 0x4b5) != 0;
            }
            if let Some(close) = &mut life.close {
                let greeting: f32 = at(self.high + 0x3dc);
                // The largest number stands for somebody who just died.
                close.dead_seconds = if greeting == f32::MAX { 0.0 } else { -greeting };
                close.breath = at(self.high + 0x3ec);
                close.dying_seconds = at(self.high + 0x3f4);
            }
            life
        }
    }

    /// What the game only writes down, and lets nobody else do: whether each of `deeds` left its mark.
    pub fn has_marks(&self, deeds: &[Deed]) -> bool {
        // SAFETY: the places are those of the original's fields.
        let (posture, more, others, walker): (u32, u32, u32, u32) = unsafe {
            let actor = self.actor();
            (
                at(actor + place::POSTURE),
                at(actor + place::MORE_POSTURE),
                at(actor + place::OTHER_FLAGS),
                at(walker_address() + 0x300),
            )
        };
        deeds.iter().all(|deed| match deed {
            // SAFETY: as above.
            Deed::RestoreLook => unsafe { at::<u32>(self.actor() + place::CRITICAL_STAGE) == 0 },
            Deed::UseFurnitureAtOnce => others & 1 << 28 != 0,
            Deed::EndKillMove => others & 1 << 14 == 0,
            Deed::StandNormally => more & 0x3a00 == 0,
            Deed::ForgetPosture => posture & !(0xf << 17) == 1 << 31 && more & 0x2f_feff == 0,
            Deed::MarkDown(is_down) => (walker & 0x800_0000 != 0) == *is_down,
            Deed::MarkPlayerDead => walker & 0x800 != 0,
            _ => true,
        })
    }

    /// Runs something while a change of health is the recovery of somebody who comes back.
    pub fn returning<R>(action: impl FnOnce() -> R) -> R {
        IS_RETURNING.set(true);
        let result = action();
        IS_RETURNING.set(false);
        result
    }
}

/// Writes to where the game has something.
///
/// # Safety
///
/// There has to be a `T`.
pub unsafe fn write<T>(address: usize, value: T) {
    // SAFETY: as the caller says.
    unsafe { (address as *mut T).write(value) };
}

/// Gives an actor tables of its own, with stand-ins in them.
fn copy_tables(actor: usize) {
    let own: [(usize, *const c_void); 24] = [
        (0x68, add_change as *const c_void),
        (0x70, remove_change as *const c_void),
        (0x140, undelete as *const c_void),
        (0x2e0, scene as *const c_void),
        (0x308, stop_talking as *const c_void),
        (0x3f0, is_child as *const c_void),
        (0x420, leave_physics as *const c_void),
        (0x348, starting_angle as *const c_void),
        (0x350, starting_angle as *const c_void),
        (0x660, 0x1_40d7_8d50 as *const c_void),
        (0x428, enter_world as *const c_void),
        (0x460, model as *const c_void),
        (0x470, is_body_visible as *const c_void),
        (0x510, nothing as *const c_void),
        (0x588, reset_inventory as *const c_void),
        (0x600, 0x1_40d8_9d40 as *const c_void),
        (0x638, heading as *const c_void),
        (0x658, 0x1_40d7_8420 as *const c_void),
        (0x790, group as *const c_void),
        (0x7d8, nothing as *const c_void),
        (0x7f0, is_in_combat as *const c_void),
        (0x800, stop_fighting as *const c_void),
        (0x828, 0x1_40d9_8580 as *const c_void),
        (0x458, model as *const c_void),
    ];
    let tables: [(usize, &[(usize, *const c_void)]); 6] = [
        (0, &own),
        (place::GRAPH, &[(0x20, graphs as *const c_void), (0x88, graph_flag as *const c_void)]),
        (place::KEYWORDS, &[(0x8, has_keyword as *const c_void)]),
        (
            place::VALUES,
            &[
                (0x8, health as *const c_void),
                (0x18, full_health as *const c_void),
                (0x30, change_value as *const c_void),
            ],
        ),
        (place::MAGIC, &[(0x20, is_invulnerable as *const c_void)]),
        (place::STATE, &[(0x108, forget_movement as *const c_void), (0x120, sitting as *const c_void)]),
    ];
    for (place, functions) in tables {
        // SAFETY: the actor has a pointer to a table there, and the executable goes on for long enough behind it.
        unsafe {
            let original: *const [*const c_void; 0x150] = at(actor + place);
            let table = Box::leak(Box::new(*original));
            for (function, stand_in) in functions {
                table[function / 8] = *stand_in;
            }
            write(actor + place, table.as_ptr());
        }
    }
}
