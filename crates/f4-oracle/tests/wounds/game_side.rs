//! Somebody of the game, with everything that their wounds touch elsewhere replaced by stand-ins.
//!
//! Each [`Deed`] is what one call of the game stands for. Where the game makes several calls for one, the others do
//! nothing here.

use std::{cell::Cell, ffi::c_void, io::Write, sync::OnceLock};

use f4_ai::life::{Interacting, KnockedDown, LifeState, Recoil, Weapon};
use f4_formats::plugin::Tag;
use f4_gameplay::wounds::{Animation, Cry, Deed, Remains, Stumble, limbs::Arm};
use f4_oracle::{game::Game, records::GameForm};
use f4_world::ActorKey;
use glam::Vec3;

use super::stage::{Stage, did, stage};

/// Places in an `Actor`.
pub mod place {
    pub const COUNT: usize = 0x28;
    pub const GRAPH: usize = 0x48;
    pub const VALUES: usize = 0x58;
    pub const CELL: usize = 0xb8;
    pub const HEADING: usize = 0xc8;
    pub const POSITION: usize = 0xd0;
    pub const LOADED: usize = 0xf0;
    pub const STATE: usize = 0x128;
    pub const POSTURE: usize = 0x130;
    pub const MORE_POSTURE: usize = 0x134;
    pub const FLAGS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const MOVEMENT: usize = 0x318;
    pub const CHANGE: usize = 0x378;
    pub const RACE: usize = 0x418;
    pub const OTHER_FLAGS: usize = 0x43c;
    pub const CLOCK: usize = 0x474;
}

/// Places in the two parts of a process that only some have.
pub mod near {
    pub const BONES: usize = 0x120;
    pub const WALKER: usize = 0x3e0;
    pub const KEEPER: usize = 0x3e8;
    pub const DOWN: usize = 0x430;
    pub const KILL_MOVE: usize = 0x458;
    pub const STAGGER: usize = 0x45c;
    pub const AIMS: usize = 0x49b;
    pub const FLEES: usize = 0x4af;
    pub const FALLS_LIMP: usize = 0x4b4;
}
pub mod close {
    pub const BUMP_DIRECTION: usize = 0x174;
    pub const PUSHED_SINCE: usize = 0x2c0;
    pub const WAITS_SINCE: usize = 0x2c4;
    pub const BUMP: usize = 0x2c8;
    pub const PUSH: usize = 0x348;
    pub const FORCE: usize = 0x354;
    pub const STAGGER_DIRECTION: usize = 0x358;
    pub const STAGGER_STRENGTH: usize = 0x35c;
    pub const VOICE: usize = 0x3f0;
    pub const WAY: usize = 0x4d0;
    pub const REACTION: usize = 0x540;
    pub const CHOOSES_IDLE: usize = 0x571;
    pub const IS_PUSHED: usize = 0x580;
}

/// The player, as a reference and as `PlayerCharacter`.
const PLAYER: usize = 0x1_459d_6fd0;
pub const PLAYER_CHARACTER: usize = 0x1_45aa_4388;
const VATS: usize = 0x1_458e_2a30;
const MENUS: usize = 0x1_458d_0898;
const PLAYER_PARTS: usize = 0x1_459d_a308;
/// The parts of races that name none.
const USUAL_PARTS: usize = 0x1_459d_a300;
/// The seconds of a frame, and the clock of the AI.
pub const FRAME: usize = 0x1_45b5_b6d0;
pub const CLOCK: usize = 0x1_45ac_7a08;
/// The action of who stumbles over their own feet.
const STUMBLE: usize = 0x1_459d_bf48;

thread_local! {
    static CAST: Cell<Option<Cast>> = const { Cell::new(None) };
    static ASKED: Cell<Option<Animation>> = const { Cell::new(None) };
}

/// The direction that the graph has somebody walk in.
const WALKS: f32 = 1.25;

/// Reads what an address in the game has.
///
/// # Safety
///
/// There has to be a `T`.
pub unsafe fn at<T: Copy>(address: usize) -> T {
    // SAFETY: as the caller says.
    unsafe { (address as *const T).read_unaligned() }
}

/// Writes to where the game has something.
///
/// # Safety
///
/// There has to be a `T`.
pub unsafe fn write<T>(address: usize, value: T) {
    // SAFETY: as the caller says.
    unsafe { (address as *mut T).write_unaligned(value) };
}

/// Memory with zeros that is never freed.
pub fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// The same, but it begins with how many know it, which is so many that nobody frees it.
pub fn counted(size: usize) -> usize {
    let address = zeros(size);
    // SAFETY: the memory has just been made.
    unsafe { write(address, 1_000_000u32) };
    address
}

/// The place in a table of functions that are not there.
extern "win64" fn missing(this: usize) {
    // The test runner would keep what `eprintln!` says to itself. Nothing is left to do if even this fails.
    let _ = writeln!(std::io::stderr(), "something that nobody expected: {this:#x}");
    std::process::abort();
}

/// What frees an object, which the test keeps.
extern "win64" fn free(_: usize) {}

/// An object of a class with these virtual functions, which nobody frees.
pub fn object(size: usize, functions: &[(usize, *const c_void)]) -> usize {
    let table = zeros(0x1000);
    for slot in 0..0x200 {
        // SAFETY: the table has this size.
        unsafe { write(table + slot * 8, missing as *const c_void) };
    }
    for (slot, function) in [(0x0, free as *const c_void), (0x8, free as _)].iter().chain(functions) {
        // SAFETY: as above.
        unsafe { write(table + slot, *function) };
    }
    let object = zeros(size.max(0x20));
    // SAFETY: the memory is that large.
    unsafe {
        write(object, table);
        write(object + 8, 1_000_000u32);
    }
    object
}

/// Functions that take the place of some of the game, and a list of them with their addresses.
#[macro_export]
macro_rules! stand_ins {
    ($list:ident: $($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        pub fn $list() -> Vec<(usize, *const std::ffi::c_void)> {
            vec![$(($address, $name as *const std::ffi::c_void)),*]
        }
    };
}

/// How many bytes of a function a stand-in replaces.
const START: usize = 16;

/// Functions of the game that are replaced for as long as this lives.
pub struct Patch(Vec<(usize, [u8; START])>);

impl Patch {
    pub fn new(game: &mut Game, functions: &[(usize, *const c_void)]) -> Self {
        // SAFETY: each is the start of a function, which has this many bytes with the gap behind it.
        let patch = Self(functions.iter().map(|(address, _)| (*address, unsafe { at(*address) })).collect());
        for (address, function) in functions {
            // SAFETY: the stand-ins take the arguments of the originals that they look at.
            unsafe { game.replace(*address, *function) };
        }
        patch
    }
}

impl Drop for Patch {
    fn drop(&mut self) {
        for (address, start) in self.0.iter().rev() {
            // SAFETY: as in `new`.
            unsafe { write(*address, *start) };
        }
    }
}

/// The people and things of the game.
#[derive(Clone, Copy, Debug)]
pub struct Cast {
    pub actor: usize,
    pub other: usize,
    pub process: usize,
    pub near: usize,
    pub close: usize,
    pub race: usize,
    pub cell: usize,
    pub loaded: usize,
    pub model: usize,
    pub graphs: usize,
    pub walker: usize,
    pub keeper: usize,
    pub vats: usize,
    pub menus: usize,
    pub face: usize,
    pub movement: usize,
    /// The player as `PlayerCharacter`, as far as others ask for more than who it is.
    pub player: usize,
    /// Bones, by the kind of their part.
    pub bones: [usize; 26],
}

pub fn cast() -> Cast {
    CAST.get().expect("a cast")
}

/// Who is at an address.
pub fn key_at(address: usize) -> Option<ActorKey> {
    let Cast { actor, other, .. } = cast();
    let place = [actor, other].iter().position(|who| *who == address)?;
    Some(stage(|stage| stage.keys[place]))
}

fn play_asked() -> bool {
    let animation = ASKED.take().expect("an animation");
    stage(|stage| stage.play(animation))
}

fn holds(question: impl FnOnce(&Stage) -> bool) -> bool {
    stage(|stage| question(stage))
}

extern "win64" fn graphs(_: usize, to: &mut usize) -> bool {
    *to = cast().graphs;
    true
}

extern "win64" fn graph_flag(_: usize, which: u32, to: &mut bool) -> bool {
    const WANTS_RAGDOLL: u32 = 10;
    const HOLDS_DEATH: u32 = 0x21;
    *to = match which {
        WANTS_RAGDOLL => holds(|stage| stage.body.graph_wants_ragdoll),
        HOLDS_DEATH => holds(|stage| stage.is_ragdoll),
        _ => return false,
    };
    true
}

extern "win64" fn graph_number(_: usize, _name: usize, to: &mut f32) -> bool {
    *to = WALKS;
    true
}

extern "win64" fn model(_: usize) -> usize {
    if holds(|stage| stage.body.has_model) { cast().model } else { 0 }
}

extern "win64" fn model_of_view(_: usize, _: bool) -> usize {
    model(0)
}

extern "win64" fn floats(_: usize) -> bool {
    holds(|stage| stage.body.floats)
}

extern "win64" fn stop_talking(_: usize, _: bool) {
    did(Deed::StopTalking);
}

extern "win64" fn save(_: usize, what: u32) -> bool {
    if what == 4 {
        did(Deed::SaveBody);
    }
    true
}

extern "win64" fn save_no_more(_: usize, what: u32) {
    if what == 4 {
        did(Deed::SaveBodyNoMore);
    }
}

extern "win64" fn leave_physics(_: usize, _: usize) -> bool {
    did(Deed::LeavePhysics);
    true
}

extern "win64" fn give_up_model(_: usize, model: usize, _: bool) {
    assert_eq!(model, 0);
    did(Deed::Hide(Remains::Body));
}

extern "win64" fn hide_node(node: usize, hides: bool) {
    if !hides {
        return;
    }
    let Cast { bones, model, .. } = cast();
    if let Some(kind) = bones.iter().position(|bone| *bone == node) {
        did(Deed::Hide(Remains::Limb(kind as u8)));
    } else if node == model {
        // The player has two models, which are the same here.
        let hidden = Deed::Hide(Remains::Body);
        stage(|stage| {
            if stage.notes.last() != Some(&super::stage::Note::Did(hidden)) {
                stage.notes.push(super::stage::Note::Did(hidden));
            }
        });
    }
}

extern "win64" fn as_node(node: usize) -> usize {
    node
}

extern "win64" fn worn(_: usize, _: bool) -> *const usize {
    thread_local!(static WORN: usize = counted(0x40));
    WORN.with(std::ptr::from_ref)
}

extern "win64" fn begin_life(_: usize, state: u32) {
    assert_eq!(state, u32::from(LifeState::Dying.number()));
    did(Deed::BeginDying);
}

extern "win64" fn hold_voice(_: usize) {
    did(Deed::HoldVoice);
}

extern "win64" fn resume_voice(_: usize) {
    did(Deed::ResumeVoice);
}

extern "win64" fn set_speed(_: usize, speed: &[f32; 4]) {
    assert_eq!(*speed, [0.0; 4]);
}

extern "win64" fn sits(_: usize) -> u32 {
    u32::from(holds(|stage| stage.body.uses_furniture))
}

extern "win64" fn race_of(_: usize) -> usize {
    cast().race
}

extern "win64" fn paralysis(_: usize, _info: usize) -> f32 {
    stage(|stage| f32::from(stage.strength) / 2.0)
}

extern "win64" fn change_value(_: usize, layer: u32, _info: usize, by: f32) {
    match layer {
        1 => did(Deed::ChangeParalysis(by)),
        // Both legs, one after the other.
        2 => {
            assert_eq!(by, -paralysis(0, 0));
            LEGS.set(LEGS.get() + 1);
            if LEGS.get() % 2 == 0 {
                did(Deed::CrippleLegs);
            }
        }
        _ => missing(layer as usize),
    }
}

thread_local!(static LEGS: Cell<u32> = const { Cell::new(0) });

stand_ins! { functions:
    // Animations. An action is named by where the game has it among its default objects.
    0x1_4006_b2a0 default_objects() -> *const usize {
        static ACTIONS: [usize; 0x200] = { let mut all = [0; 0x200]; let mut at = 0; while at < 0x200 { all[at] = at * 8; at += 1; } all };
        ACTIONS.as_ptr()
    }
    0x1_4016_a990 begin_action(to: usize, _priority: u32, actor: usize, action: usize, target: usize) -> usize {
        assert_eq!(actor, cast().actor);
        ASKED.set(Some(match action {
            0x218 => Animation::Stagger(Stumble::Blow),
            STUMBLE => Animation::Stagger(Stumble::Feet),
            0x220 => Animation::Block,
            0x358 => Animation::KnockOver,
            0x370 => Animation::FallLimp(key_at(target)),
            _ => { missing(action); unreachable!() }
        }));
        LAST_ASKED.set(ASKED.get());
        to
    }
    0x1_4016_a880 end_action(_data: usize) {}
    0x1_40f1_e880 do_action(_data: usize) -> bool {
        // The same can be asked for twice.
        ASKED.set(LAST_ASKED.get());
        play_asked()
    }
    0x1_40e2_0fb0 mediate(_mediator: usize, _data: usize) -> bool { play_asked() }
    0x1_40e0_4f60 perform_default(_actor: usize, which: u32, _target: usize) -> bool {
        assert!(which == 0x42 || which == 0x43);
        stage(|stage| stage.play(Animation::Recoil { is_large: which == 0x43 }))
    }
    0x1_40e0_4fb0 perform(_actor: usize, _action: usize, _target: usize) -> bool {
        stage(|stage| stage.play(Animation::LegsGiveWay))
    }

    // The behavior graph.
    0x1_4081_d410 set_number(_holder: usize, name: usize, value: f32) {
        match name {
            0x1_458d_5180 => did(Deed::SetStaggerStrength(value)),
            0x1_458d_52f8 => { assert_eq!(value, WALKS); did(Deed::KeepStumbleDirection); }
            _ => missing(name),
        }
    }
    0x1_4081_d3f0 set_integer(_holder: usize, name: usize, value: i32) {
        match name {
            0x1_458d_5300 => did(Deed::SetHitPart(value as u8)),
            0x1_458d_5248 => { assert_eq!(value, 1); did(Deed::SetGetUpType); }
            _ => missing(name),
        }
    }
    0x1_40d8_9f00 is_moved(_actor: usize) -> bool { holds(|stage| stage.body.is_moved_by_animation) }
    0x1_401e_4420 has_ragdoll(_graphs: usize, to: &mut bool) { *to = holds(|stage| stage.body.has_ragdoll); }
    0x1_40d6_43b0 enter_physics(_graphs: usize, _: usize) { did(Deed::EnterPhysics); }
    0x1_40d6_4280 begin_ragdoll(_graphs: usize, _: usize) { did(Deed::BeginRagdoll); }
    0x1_40dd_57d0 update_joints(_graphs: usize, _: usize) { did(Deed::UpdateJoints); }
    0x1_40dd_51e0 remove_attachments(_graphs: usize, _: usize) { did(Deed::RemoveAttachments); }
    0x1_40e8_a010 restore_mass(_graphs: usize, _: usize) { did(Deed::RestoreMass); }
    0x1_40dd_5310 end_ragdoll(_graphs: usize, to: &mut bool) {
        *to = holds(|stage| stage.is_ragdoll);
        if *to { did(Deed::EndRagdoll); }
    }
    0x1_40dd_4f80 free_attachments(_graphs: usize, _: usize) { did(Deed::FreeAttachments); }
    0x1_4041_d9a0 unlock_bones(_graphs: usize, _: usize) { did(Deed::UnlockBones); }
    0x1_4043_1a60 update_graph(_actor: usize, seconds: f32) { did(Deed::UpdateGraph(seconds)); }

    // The body.
    0x1_4040_5e50 get_model(_actor: usize) -> usize { model(0) }
    0x1_40d6_fd00 get_root(_actor: usize) -> usize { model(0) }
    0x1_403b_49a0 physics(_cell: usize) -> usize {
        thread_local!(static WORLD: usize = zeros(0x100));
        WORLD.with(|world| *world)
    }
    0x1_40d9_61b0 filter_of(_actor: usize, to: &mut u32) -> *const u32 { *to = 0; to }
    0x1_41d8_0640 filter(_body: usize, to: &mut u32) -> *const u32 { *to = 0; to }
    0x1_41d8_da50 set_layer_and_group(_model: usize, _layer: u32, _group: u32) { did(Deed::TouchAsDead); }
    0x1_41d8_da30 set_layer(_model: usize, _layer: u32) { did(Deed::TouchAsDead); }
    0x1_41d8_dca0 join(_model: usize, _: u32) { did(Deed::JoinParts); }
    0x1_41d8_e160 separate(_model: usize, _: u32) { did(Deed::SeparateParts); }
    0x1_40e8_b240 follow_animations(_model: usize, _: usize) -> u32 { did(Deed::FollowAnimations); 1 }
    0x1_41db_5490 prepare_ragdoll(_keeper: usize, _model: usize, _group: u32) { did(Deed::PrepareRagdoll); }
    0x1_41ba_3be0 update_model(_model: usize, _: usize) { did(Deed::UpdateModel); }
    0x1_4063_bf40 push_away(_model: usize, from: &[f32; 3], force: f32, _hit: usize) {
        // SAFETY: the game's number of meters in a game unit.
        let scale: f32 = unsafe { at(0x1_45ac_7990) };
        let from = Vec3::from_array(*from) / scale;
        did(Deed::PushAway { from, force });
    }
    0x1_41d9_a6c0 push_walker(_walker: usize, velocity: &[f32; 3], seconds: f32) {
        did(Deed::PushWalker { velocity: Vec3::from_array(*velocity), seconds });
    }
    0x1_4081_a1c0 walks_at(_walker: usize, to: &mut [f32; 3]) -> bool {
        *to = stage(|stage| stage.walks_at).to_array();
        true
    }
    0x1_40df_76c0 crippled_legs(_actor: usize) -> u8 { stage(|stage| stage.body.crippled_legs) }
    0x1_4066_0220 strength(_attacker: usize, _target: usize, _force: i32) -> i32 { stage(|stage| stage.strength.into()) }
    0x1_40da_75a0 is_immobile(_actor: usize) -> bool { holds(|stage| stage.body.is_immobile) }
    0x1_40d7_20c0 set_heading(_actor: usize, heading: f32) { did(Deed::SetHeading(heading)); }
    0x1_40e8_6740 lower_walker(_actor: usize) { did(Deed::LowerWalker); }
    0x1_41d9_8ca0 remove_walker(_walker: usize, _world: usize) { did(Deed::RemoveWalker); }
    0x1_4008_86f0 forget_ragdoll(_extra: usize, _: usize) { did(Deed::ForgetRagdoll); }
    0x1_40e7_03c0 face(_process: usize, _actor: usize) -> usize {
        let Cast { face, .. } = cast();
        let (lives, is_still) = stage(|stage| (stage.scene.has_living_face, stage.has_still_face));
        // SAFETY: whether the face is that of a dead one.
        unsafe { write(face + 0x2db, if IS_STANDING.get() { is_still } else { !lives }) };
        face
    }
    0x1_4066_8840 still_face(_face: usize, is_dead: bool, _: bool) {
        did(if is_dead { Deed::StillFace } else { Deed::WakeFace });
    }

    // How somebody lies.
    0x1_40ca_5ac0 bone_of_part(_actor: usize, kind: &u32, _: bool, _: bool) -> usize {
        if holds(|stage| stage.scene.lying.is_some()) { cast().bones[*kind as usize] } else { 0 }
    }
    0x1_403f_6c70 body_of_bone(_actor: usize, _model: usize, _name: usize) -> usize { 1 }
    0x1_41d8_f4a0 is_face_up(_body: usize, _: usize) -> bool {
        holds(|stage| stage.scene.lying.is_some_and(|lying| lying.is_on_back))
    }
    0x1_40d6_fdc0 parts(_actor: usize) -> usize { 1 }
    0x1_4055_f600 part(_parts: usize, _kind: u32) -> usize { cast().model }
    0x1_41b4_1fe0 letters(_name: usize) -> *const u8 { c"Bone".as_ptr().cast() }
    0x1_41c9_3980 find(_model: usize, _name: usize, _: bool, _: bool) -> usize {
        usize::from(holds(|stage| stage.scene.has_trunk))
    }
    0x1_40da_4880 is_at_rest(_actor: usize) -> bool { holds(|stage| stage.scene.is_at_rest) }
    0x1_4041_1410 handle(_actor: usize, to: &mut u32) -> *const u32 { *to = 77; to }

    // What they do.
    0x1_40e0_eaa0 leave_furniture(_actor: usize, one: bool, other: bool, always: bool) {
        assert!(one && other);
        did(Deed::LeaveFurniture { always });
    }
    0x1_40e1_3670 stop_casting(_actor: usize, _: bool) { did(Deed::StopCasting); }
    0x1_40e8_a790 each_weapon(_process: usize, _kind: u8, _: usize) -> u32 { did(Deed::EndMuzzleFlashes); 1 }
    0x1_40e2_9120 note_time(_process: usize) { did(Deed::NoteTime); }
    0x1_40d5_9f00 queue_stand_up(_queue: usize, _actor: usize) { did(Deed::QueueStandUp); }
    0x1_40d5_98b0 queue_throw(_queue: usize, _actor: usize, x: f32, y: f32, z: f32, force: f32) {
        did(Deed::QueueThrow { from: Vec3::new(x, y, z), force });
    }
    0x1_40d5_97d0 queue_paralyze(_queue: usize, _actor: usize, _: bool) { did(Deed::QueueParalyze); }
    0x1_40d5_be80 queue_change(_queue: usize, _actor: usize) { did(Deed::QueueChange); }
    0x1_40d5_bd90 queue_pain(_queue: usize, _actor: usize, is_heard: bool, blurs: bool) {
        did(Deed::QueuePain(Cry { is_heard, blurs }));
    }
    0x1_41d9_93f0 hold_walker(_walker: usize, holds: bool) { did(Deed::StopWalker { holds }); }
    0x1_41d7_f860 world_of(_body: usize) -> usize { 0 }
    0x1_41d7_fa50 set_spin(_body: usize, spin: &[f32; 4]) { assert_eq!(*spin, [0.0; 4]); }
    0x1_40e4_9510 move_eyes(_process: usize, moves: bool, _actor: usize) { did(Deed::MoveEyes(moves)); }
    0x1_4204_bc10 pause_menu() -> usize { 1 }
    0x1_4204_ab90 container_menu() -> usize { 2 }
    0x1_4204_2160 is_open(_menus: usize, which: usize) -> bool { OPEN_MENU.get() == which }
    0x1_401c_0640 forget_dropped(_worn: usize) { did(Deed::ForgetDroppedWeapons); }
    0x1_40d7_44b0 update_weapon(_actor: usize) { did(Deed::UpdateWeapon); }
    0x1_40da_fed0 forget_look(_actor: usize) { did(Deed::ForgetLookTarget); }
    0x1_40e3_cf90 wait_for_death(_process: usize, seconds: f32) { did(Deed::WaitForDeath(seconds)); }

    // The player.
    0x1_4124_bad0 watch_down(_camera: usize) { did(Deed::WatchDown(true)); }
    0x1_4124_bb50 watch_up(_camera: usize, _: bool) { did(Deed::WatchDown(false)); }
    0x1_4051_6cc0 picture_of_hits() -> usize { 1 }
    0x1_4039_6840 blur(_picture: usize, strength: f32, _: usize) { did(Deed::BlurPicture(strength)); }
    0x1_41b2_6070 shake(_motor: u32, strength: f32, seconds: f32) { did(Deed::Shake { strength, seconds }); }
    0x1_4102_2e80 cry_out(_manager: usize, _actor: usize, _: usize, _: u32) { did(Deed::CryOut); }

    // Turning to something else.
    0x1_40e7_8a30 forget_face(_process: usize, _: usize) { did(Deed::ForgetModel); }
    0x1_40e7_9ed0 forget_nodes(_process: usize) {}
    0x1_40e6_fb60 forget_face_animation(_process: usize) {}
    0x1_40da_8870 finish_death(_actor: usize) { did(Deed::FinishDeath); }
    0x1_40e3_c000 finish_dying(_process: usize, _actor: usize) {}
    0x1_4009_71c0 lost_limbs(_extra: usize) -> usize { LOST.get() }
    0x1_40d7_8810 drop_extras(_actor: usize) { did(Deed::DropExtras); }
    0x1_40ca_6590 unequip(_actor: usize, value: usize) {
        // SAFETY: the game's list of values, as the test fills it.
        let right: usize = unsafe { at(values() + 0x1f8) };
        did(Deed::FreeArm(if value == right { Arm::Right } else { Arm::Left }));
    }
    0x1_4006_b1f0 values_list() -> usize { values() }
}

thread_local! {
    static LAST_ASKED: Cell<Option<Animation>> = const { Cell::new(None) };
    /// Whether the face that the game asks for is that of somebody who stands up.
    pub static IS_STANDING: Cell<bool> = const { Cell::new(false) };
    /// Which menu is open: 1 for the one that pauses the game, 2 for that of a container.
    pub static OPEN_MENU: Cell<usize> = const { Cell::new(0) };
    /// The game's list of lost limbs, if there is one.
    pub static LOST: Cell<usize> = const { Cell::new(0) };
}

/// Actor values by where the game has them, each another number.
pub fn values() -> usize {
    static VALUES: OnceLock<usize> = OnceLock::new();
    *VALUES.get_or_init(|| {
        let list = zeros(0x800);
        for place in (0..0x800).step_by(8) {
            // SAFETY: the list is that large. Nobody looks at the values.
            unsafe { write(list + place, 0x7000 + place) };
        }
        list
    })
}

/// Where an actor has the tables of its parts.
const TABLES: [usize; 4] = [0, place::GRAPH, place::VALUES, place::STATE];

/// Gives the actor tables of their own, with stand-ins in them. `originals` are those that the game gave them.
fn copy_tables(actor: usize, originals: [usize; 4]) {
    let own: [(usize, *const c_void); 17] = [
        (0x318, hold_voice as *const c_void),
        (0x320, resume_voice as *const c_void),
        (0x68, save as *const c_void),
        (0x70, save_no_more as *const c_void),
        (0x2d0, floats as *const c_void),
        (0x308, stop_talking as *const c_void),
        (0x420, leave_physics as *const c_void),
        (0x440, give_up_model as *const c_void),
        (0x458, model_of_view as *const c_void),
        (0x460, model as *const c_void),
        (0x488, race_of as *const c_void),
        (0x508, worn as *const c_void),
        (0x600, 0x1_40d8_9d40 as *const c_void),
        (0x638, 0x1_40d7_1530 as *const c_void),
        (0x7d0, super::bumps::begin_package as *const c_void),
        (0x828, begin_life as *const c_void),
        (0x3f0, floats as *const c_void),
    ];
    let tables: [&[(usize, *const c_void)]; 4] = [
        &own,
        &[(0x20, graphs as *const c_void), (0x88, graph_flag as *const c_void), (0x98, graph_number as *const c_void)],
        &[(0x8, paralysis as *const c_void), (0x30, change_value as *const c_void)],
        &[(0x58, super::bumps::room as *const c_void), (0x120, sits as *const c_void)],
    ];
    for ((place, original), functions) in TABLES.into_iter().zip(originals).zip(tables) {
        // SAFETY: the original is such a table, and the executable goes on for long enough behind it.
        let table = Box::leak(Box::new(unsafe { at::<[*const c_void; 0x150]>(original) }));
        for (function, stand_in) in functions {
            table[function / 8] = *stand_in;
        }
        // SAFETY: the actor has a pointer to a table there.
        unsafe { write(actor + place, table.as_ptr()) };
    }
}

/// Makes the people and things. The stand-ins stay for as long as the second one lives.
pub fn prepare(game: &mut Game) -> (Cast, Patch) {
    prepare_with(game, &[])
}

/// The same, but these functions of the game stay as they are.
pub fn prepare_with(game: &mut Game, own: &[usize]) -> (Cast, Patch) {
    /// Two people, and the tables that the game gave them.
    static ACTORS: OnceLock<[(usize, [usize; 4]); 2]> = OnceLock::new();
    let actors = ACTORS.get_or_init(|| {
        std::array::from_fn(|_| {
            let GameForm { address } = game.create_form(Tag(*b"ACHR")).expect("an actor");
            // SAFETY: an actor has its tables there.
            (address, TABLES.map(|place| unsafe { at(address + place) }))
        })
    });
    // Another test may have changed the tables.
    let [actor, other] = actors.map(|(actor, originals)| {
        copy_tables(actor, originals);
        actor
    });
    let node = || object(0x200, &[(0x20, as_node as *const c_void), (0x168, hide_node as *const c_void)]);
    let cast = Cast {
        actor,
        other,
        process: zeros(0x100),
        near: zeros(0x4c0),
        close: zeros(0x5a0),
        race: zeros(0x800),
        cell: zeros(0x100),
        loaded: zeros(0x100),
        model: node(),
        graphs: object(0x20, &[]),
        walker: object(0x400, &[(0x1d0, set_speed as *const c_void)]),
        keeper: object(0x20, &[]),
        vats: zeros(0x200),
        menus: zeros(0x200),
        face: zeros(0x300),
        movement: super::bumps::movement(),
        player: object(0x1200, &[(0x458, model_of_view as *const c_void)]),
        bones: std::array::from_fn(|_| node()),
    };
    // SAFETY: the player has room for the table of their state.
    unsafe { write(cast.player + place::STATE, at::<usize>(actor + place::STATE)) };
    // SAFETY: the root has a list of what hangs on it: a bone without a part of its own, which is made here.
    unsafe {
        let children = zeros(0x10);
        write(children, node());
        write(cast.bones[18] + 0x128, children);
        write(cast.bones[18] + 0x132, 1u16);
    }
    CAST.set(Some(cast));
    let mut functions = functions();
    functions.retain(|(address, _)| !own.contains(address));
    (cast, Patch::new(game, &functions))
}

impl Cast {
    /// Lets the one of the game be as in `stage`.
    pub fn set(&self, game: &Game, stage: &Stage) {
        let Self { actor, process, near, close, .. } = *self;
        let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
        let Stage { body, posture, wounds, scene, .. } = stage;
        ASKED.set(None);
        // SAFETY: the places are those of the original's fields, and the game does not run meanwhile.
        unsafe {
            write(actor + place::COUNT, 1_000u32);
            write(self.other + place::COUNT, 1_000u32);
            write(actor + place::POSTURE, u32::from(body.life.number()) << 17 | (posture.knocked as u32) << 21);
            write(
                actor + place::MORE_POSTURE,
                bit(posture.is_reanimating, 0)
                    | (posture.weapon as u32) << 1
                    | (posture.recoil as u32) << 6
                    | bit(posture.is_staggered, 9)
                    | (posture.interacting as u32) << 18,
            );
            write(actor + place::FLAGS, bit(body.is_paralyzed, 31));
            write(actor + place::OTHER_FLAGS, 0u32);
            write(actor + place::CELL, self.cell);
            write(actor + place::LOADED, self.loaded);
            write(self.loaded + 0x20, u8::from(body.is_in_physics));
            write(actor + place::RACE, self.race);
            write(self.race + 0x1a0, bit(body.is_immobile, 9) | bit(body.is_never_knocked_down, 22));
            write(actor + place::CHANGE, u32::from(wounds.change.number()));
            write(actor + place::MOVEMENT, self.movement);

            write(actor + place::PROCESS, if body.thinks { process } else { 0 });
            write(process + 0x8, if wounds.near.is_some() { near } else { 0 });
            write(process + 0x10, if wounds.close.is_some() { close } else { 0 });
            write(process + 0xdf, u8::from(wounds.close.is_none()));
            write(near + near::WALKER, if body.has_walker { self.walker } else { 0 });
            write(near + near::KEEPER, if stage.keeps_out_of_walls { self.keeper } else { 0 });
            if let Some(known) = &wounds.near {
                write(near + near::DOWN, known.down_seconds);
                write(near + near::STAGGER, known.stagger_seconds);
                write(near + near::KILL_MOVE, known.kill_move_seconds);
                write(near + near::FALLS_LIMP, known.falls_limp);
                write(near + near::AIMS, known.is_aiming);
                write(near + near::FLEES, known.is_fleeing);
            }
            if let Some(known) = &wounds.close {
                const NEVER: f32 = -f32::MAX;
                write(close + close::STAGGER_STRENGTH, known.stagger_strength);
                write(close + close::STAGGER_DIRECTION, known.stagger_direction);
                write(close + close::REACTION, known.reaction_seconds);
                write(close + close::VOICE, known.voice_until);
                write(close + close::BUMP, known.bump.map_or(-1, |bump| bump as i32));
                write(close + close::BUMP_DIRECTION, known.bump_direction);
                write(close + close::PUSHED_SINCE, known.pushed_since.unwrap_or(NEVER));
                write(close + close::WAITS_SINCE, known.waits_since.unwrap_or(NEVER));
                write(close + close::PUSH, known.push.direction.to_array());
                write(close + close::FORCE, known.push.force);
                write(close + close::IS_PUSHED, known.push.is_allowed);
            }

            let player = if body.is_player { actor } else { self.other };
            *game.global::<usize>(PLAYER) = player;
            *game.global::<usize>(PLAYER_CHARACTER) = self.player;
            *game.global::<usize>(STUMBLE) = STUMBLE;
            *game.global::<usize>(PLAYER_PARTS) = 0;
            *game.global::<usize>(USUAL_PARTS) = 1;
            write(self.player + 0xb5c, if scene.is_held_by_player { 77u32 } else { 0 });
            write(self.vats + 0x40, u32::from(body.is_in_vats));
            *game.global::<usize>(VATS) = self.vats;
            *game.global::<usize>(MENUS) = self.menus;
            *game.global::<f32>(FRAME) = scene.seconds;
        }
    }

    /// Lets the one of the game have what ours had before, as far as the game has changed it: compares all that is kept.
    pub fn compare(&self, ours: &Stage, about: impl Fn() -> String) {
        let Self { actor, near, close, .. } = *self;
        // SAFETY: the places are those of the original's fields.
        unsafe {
            let posture: u32 = at(actor + place::POSTURE);
            let more: u32 = at(actor + place::MORE_POSTURE);
            let theirs = (
                KnockedDown::from_number((posture >> 21 & 0xf) as u8),
                more & 1 != 0,
                Weapon::from_number((more >> 1 & 7) as u8),
                Recoil::from_number((more >> 6 & 3) as u8),
                more >> 9 & 1 != 0,
                Interacting::from_number((more >> 18 & 3) as u8),
                at::<u32>(actor + place::CHANGE),
            );
            let p = &ours.posture;
            let mine = (
                p.knocked,
                p.is_reanimating,
                p.weapon,
                p.recoil,
                p.is_staggered,
                p.interacting,
                u32::from(ours.wounds.change.number()),
            );
            assert_eq!(theirs, mine, "{}", about());
            if let Some(known) = &ours.wounds.near {
                let theirs: [f32; 3] = [near::DOWN, near::STAGGER, near::KILL_MOVE].map(|place| at(near + place));
                let mine = [known.down_seconds, known.stagger_seconds, known.kill_move_seconds];
                assert_eq!(theirs, mine, "{}", about());
                let theirs: [u8; 3] = [near::FALLS_LIMP, near::AIMS, near::FLEES].map(|place| at(near + place));
                assert_eq!(theirs, [known.falls_limp, known.is_aiming, known.is_fleeing].map(u8::from), "{}", about());
            }
            if let Some(known) = &ours.wounds.close {
                let theirs: [f32; 8] = [
                    close::STAGGER_STRENGTH,
                    close::STAGGER_DIRECTION,
                    close::REACTION,
                    close::VOICE,
                    close::PUSHED_SINCE,
                    close::WAITS_SINCE,
                    close::FORCE,
                    close::BUMP_DIRECTION,
                ]
                .map(|place| at(close + place));
                let mine = [
                    known.stagger_strength,
                    known.stagger_direction,
                    known.reaction_seconds,
                    known.voice_until,
                    known.pushed_since.unwrap_or(-f32::MAX),
                    known.waits_since.unwrap_or(-f32::MAX),
                    known.push.force,
                    known.bump_direction,
                ];
                assert_eq!(theirs, mine, "{}", about());
                assert_eq!(at::<i32>(close + close::BUMP), known.bump.map_or(-1, |bump| bump as i32), "{}", about());
                let direction: [f32; 3] = at(close + close::PUSH);
                assert_eq!(direction, known.push.direction.to_array(), "{}", about());
                assert_eq!(at::<u8>(close + close::IS_PUSHED) != 0, known.push.is_allowed, "{}", about());
            }
        }
    }
}
