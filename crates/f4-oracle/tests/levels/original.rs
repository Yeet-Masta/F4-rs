//! The same crowd in the game's memory. The lists, the changes of attention and who gets a turn are the game's own
//! code; all that it calls for models, packages, magic, physics and so on only writes down that it was called.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr,
};

use f4_ai::{
    levels::{Deed, Interrupting, Levels, Mind, Now, Package, Parts},
    packages::rules::flags::Flags,
};
use f4_oracle::game::Game;
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::stage::{CROWD, Note, Stage, Target, mark};

/// Places in an `Actor`.
mod place {
    pub const HANDLED: usize = 0x20;
    pub const COUNT: usize = 0x28;
    pub const GRAPH: usize = 0x48;
    pub const VALUES: usize = 0x58;
    pub const MAGIC: usize = 0x110;
    pub const STATE: usize = 0x128;
    pub const FLAGS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const MORE_FLAGS: usize = 0x43c;
    pub const SEEN: usize = 0x478;
}

/// The arrays of `ProcessLists`, by attention, and that of who waits.
const MEMBERS: [usize; 4] = [0x40, 0x70, 0x88, 0x58];
const WAITING: usize = 0x168;

const PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const LISTS: usize = 0x1_458c_ee98;
const SAVES: usize = 0x1_45a7_3360;
const FORMS: usize = 0x1_458c_f080;
const CELLS: usize = 0x1_45aa_4288;
const NO_HANDLE: usize = 0x1_438c_ce04;
const SCENE: usize = 0x1_45aa_4358;
/// The seconds since the game began, which fights look at.
const FIGHT_CLOCK: usize = 0x1_45ac_7a08;
/// What one thread loads at the moment, among the variables of the thread.
const THREAD_LOADS: usize = 0x8bc;
/// The list of all handles, and the bit of one that is used.
const HANDLES: usize = 0x1_438c_d030;
const IS_USED: u32 = 1 << 26;
/// The handle of the player, and the first one of those who are targets or are fetched.
const PLAYER_NUMBER: u32 = 500;
const FIRST_OTHER: u32 = 600;

/// The table of functions of an `Actor`.
const ACTOR_TABLE: usize = 0x1_42d3_f3b8;

type Function = *const c_void;
type Functions = Vec<(usize, Function)>;

/// Somebody in the game's memory. What only belongs to them is beside them, so that one finds it by its address.
#[derive(Clone, Copy, Debug)]
struct Body {
    actor: usize,
    cell: usize,
    extra: usize,
    /// Their package, and what interrupts it.
    packages: [usize; 2],
    base: usize,
    race: usize,
    zone: usize,
    /// Somebody else who is the target of their package, and who fetches something for them.
    other: usize,
    other_process: usize,
    followers: [usize; 2],
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
    static BODIES: RefCell<Vec<Body>> = const { RefCell::new(Vec::new()) };
    static NOW: Cell<Now> = const { Cell::new(Now { hour: 0.0, day: 0, time_scale: 0.0, hours_passed: 0 }) };
    /// What the clock for a part of a frame says, which goes on with each look.
    static CLOCK: Cell<i64> = const { Cell::new(0) };
    static TABLES: [usize; 8] = std::array::from_fn(|_| zeros(0x1000));
    static PLAYER_CELL: usize = zeros(0x100);
}

/// Memory with zeros that is never freed.
pub fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

pub fn write<T>(address: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses to where the original has them.
    unsafe { (address as *mut T).write_unaligned(value) };
}

pub fn read<T: Copy>(address: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { (address as *const T).read_unaligned() }
}

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(|stage| action(stage.as_mut().expect("a stage was set")))
}

fn body(who: usize) -> Body {
    BODIES.with_borrow(|bodies| bodies[who])
}

/// Who it is that the game talks about, by something that only belongs to them.
fn who_has(address: usize, part: impl Fn(&Body) -> usize) -> usize {
    BODIES
        .with_borrow(|bodies| bodies.iter().position(|body| part(body) == address))
        .unwrap_or_else(|| stop(&format!("nobody here has {address:#x}")))
}

fn actor(address: usize) -> usize {
    who_has(address, |body| body.actor)
}

fn thinker(process: usize) -> usize {
    who_has(process, |body| read(body.actor + place::PROCESS))
}

/// A panic cannot pass through the game's code.
fn stop(reason: &str) -> ! {
    eprintln!("{reason}");
    std::process::abort();
}

/// Notes that the game does something, and gives its memory what follows from that.
fn did(who: usize, deed: Deed) {
    stage(|stage| stage.did(who, deed));
    write_changing(who);
}

/// As [`did`], for what the game does in several calls that follow each other.
fn did_once(who: usize, deed: Deed) {
    if stage(|stage| stage.notes.last() != Some(&Note::Did(who, deed))) {
        did(who, deed);
    }
}

fn asks<R>(who: usize, question: impl FnOnce(&super::stage::Somebody) -> R) -> R {
    stage(|stage| question(&stage.crowd[who]))
}

fn handle_of(address: usize) -> u32 {
    if address == read::<usize>(PLAYER[0]) {
        return PLAYER_NUMBER;
    }
    BODIES.with_borrow(|bodies| {
        let own = bodies.iter().position(|body| body.actor == address);
        own.map_or_else(
            || {
                let other = bodies.iter().position(|body| body.other == address);
                other.map_or(0, |who| FIRST_OTHER + who as u32)
            },
            |who| who as u32 + 1,
        )
    })
}

macro_rules! stand_ins {
    ($list:ident: $($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        fn $list() -> Functions {
            vec![$(($address, $name as Function)),*]
        }
    };
}

extern "win64" fn nothing() -> usize {
    0
}

/// Functions that are of no interest here.
const IGNORED: [usize; 24] = [
    0x1_40e6_a160,
    0x1_40e8_4950,
    0x1_40e4_4cd0,
    0x1_40e4_51d0,
    0x1_40d9_7220,
    0x1_40e7_2d50,
    0x1_403b_49a0,
    0x1_40d7_a370,
    0x1_40e3_c000,
    0x1_40f0_69a0,
    0x1_40df_7560,
    0x1_40e7_2c50,
    0x1_4014_9720,
    0x1_403b_6420,
    0x1_40df_6370,
    0x1_40df_6450,
    0x1_40df_6500,
    0x1_40df_65a0,
    0x1_400b_7ce0,
    0x1_4008_91c0,
    0x1_406a_2d60,
    0x1_40f1_18b0,
    0x1_40e3_4ac0,
    0x1_40e3_4ad0,
];

stand_ins! { functions:
    // Who is who.
    0x1_4002_29c0 create_handle(to: &mut u32, whose: usize) -> *const u32 { *to = handle_of(whose); to }
    0x1_4000_a8a0 create_reference_handle(to: &mut u32, whose: usize) -> *const u32 { *to = handle_of(whose); to }

    // The time.
    0x1_40d1_dae0 hour(_: usize) -> f32 { NOW.get().hour }
    0x1_40d1_dc90 time_scale(_: usize) -> f32 { NOW.get().time_scale }
    0x1_40d1_db40 hours_passed(_: usize) -> u32 { NOW.get().hours_passed }
    0x1_41b1_58f0 clock() -> i64 { let now = CLOCK.get(); CLOCK.set(now + 1); now }

    // Where they are.
    0x1_403f_3ae0 is_placed_dead(who: usize) -> bool { asks(actor(who), |it| it.is_placed_dead) }
    0x1_400e_4680 is_model_read(_: usize, who: usize) -> bool { asks(actor(who), |it| it.is_model_read) }
    0x1_4040_5e50 model(who: usize) -> usize { if asks(actor(who), |it| it.has_model) { model_of(actor(who)) } else { 0 } }
    0x1_40d7_4700 is_far_in_sky(who: usize) -> bool { asks(actor(who), |it| it.is_far_in_sky) }
    0x1_403a_f760 keeps_attention(cell: usize) -> bool { asks(who_has(cell, |body| body.cell), |it| it.keeps_attention) }
    0x1_403a_f7b0 owns_cell(_: usize, who: usize) -> bool { asks(actor(who), |it| it.owns_cell) }

    // Whether they come back.
    0x1_40d7_1fa0 is_essential(who: usize, _: bool) -> bool { asks(actor(who), |it| it.rest.is_essential) }
    0x1_4040_ec60 respawns(who: usize) -> bool { asks(actor(who), |it| it.rest.respawns) }
    0x1_40da_8700 is_rest_over(who: usize, _: u32, _: bool) -> bool { asks(actor(who), |it| it.rest.is_over) }
    0x1_4047_f420 zone(who: usize) -> usize { body(actor(who)).zone }
    0x1_4008_cc40 dropped(_: usize) -> usize { TABLES.with(|tables| tables[7]) }
    0x1_4008_cc70 forget_dropped(extra: usize) { did(who_has(extra, |body| body.extra), Deed::DeleteDroppedItems); }
    0x1_4015_3690 file(who: usize, _: i32) -> bool { asks(actor(who), |it| it.is_from_plugin) }
    0x1_403f_4da0 is_persistent(who: usize) -> bool { asks(actor(who), |it| it.is_persistent) }
    0x1_40d2_41c0 delete(handle: &u32) { did(*handle as usize - 1, Deed::Delete); }
    // What is kept of those who are close. Nobody here looks into it.
    0x1_40e8_3fb0 make_much(it: usize) -> usize { it }
    0x1_40e6_90c0 make_all(it: usize) -> usize { it }
    0x1_40e3_4b00 stop_thinking(process: usize) { did(thinker(process), Deed::StopThinking); }

    // What changes before the attention does.
    0x1_40e3_b150 fetched(process: usize) -> usize {
        let who = thinker(process);
        if asks(who, |it| it.fetches) { body(who).other } else { 0 }
    }
    0x1_4009_83b0 mark_extra(extra: usize, _flag: u32, _: bool) { did(extra - 1, Deed::ReleaseFetched); }
    0x1_40e4_4ad0 fading(process: usize) -> u32 { asks(thinker(process), |it| u32::from(it.fading)) }
    0x1_4041_15c0 want_delete(who: usize, _: bool) { did(actor(who), Deed::WantDelete); }
    0x1_4040_e0b0 disable_at_once(who: usize) { did(actor(who), Deed::Disable { at_once: true }); }
    0x1_40d8_a3b0 end_command(who: usize, _: bool, _: bool) { did(actor(who), Deed::EndCommand); }
    0x1_40da_eda0 halt(who: usize, _: f32) { did(actor(who), Deed::Halt); }
    0x1_40e1_5360 is_summoned(who: usize, _: bool) -> bool { asks(actor(who), |it| it.is_summoned) }
    0x1_40cd_c9d0 unload(_: usize, who: usize, _: bool) { did(actor(who), Deed::Unload); }

    // What they do.
    0x1_40e7_2bb0 interruption(process: usize) -> usize {
        let who = thinker(process);
        if asks(who, |it| it.interruption.is_some()) { body(who).packages[1] } else { 0 }
    }
    0x1_40e2_8f80 choose_package(process: usize, _who: usize, is_forced: bool) -> bool {
        did(thinker(process), Deed::ChoosePackage { is_forced });
        true
    }
    0x1_40e4_8660 note_skipped(process: usize, _: bool) {
        // The game has one function for both, and calls this behind it if somebody gets no turn.
        let who = thinker(process);
        stage(|stage| {
            let last = stage.notes.last_mut().expect("the choice of a package");
            assert_eq!(*last, Note::Did(who, Deed::ChoosePackage { is_forced: false }));
            *last = Note::Did(who, Deed::CheckPackage);
        });
    }
    0x1_40d8_92e0 end_interruption(who: usize, _: bool) { did(actor(who), Deed::EndInterruption); }
    0x1_40e2_a770 set_step(process: usize, _: u32) { did(thinker(process), Deed::RestartPackage); }
    0x1_40e2_a740 step(process: usize) -> u32 { asks(thinker(process), |it| u32::from(it.is_past_first_step)) }
    0x1_40e2_a230 target(process: usize, to: &mut u32) -> *const u32 {
        let who = thinker(process);
        *to = match asks(who, |it| it.target) {
            Target::Nobody => 0,
            Target::Player => PLAYER_NUMBER,
            Target::Other { .. } => FIRST_OTHER + who as u32,
        };
        to
    }
    0x1_40d9_6030 is_alarmed(who: usize) -> bool { asks(actor(who), |it| it.is_alarmed) }
    0x1_4011_25e0 lock_doors(_forms: usize, cell: usize) {
        // Without a cell, the last one who did something is meant.
        let who = if cell == 0 { last() } else { who_has(cell, |body| body.cell) };
        did(who, Deed::LockDoors);
    }
    0x1_40da_a230 note_start(who: usize) { did(actor(who), Deed::NotePackageStart); }
    0x1_40d7_f8b0 finish_doors(who: usize) { did(actor(who), Deed::FinishDoors); }
    0x1_40df_f890 tell_fighter(who: usize, from: u32, _to: u32) {
        did(actor(who), Deed::TellFighter { from: attention(from as u8).expect("somebody who thinks") });
    }
    0x1_40e3_b270 talks_to_player(process: usize) -> bool { asks(thinker(process), |it| it.talks_to_player) }
    0x1_40e3_d0a0 goes_on(process: usize) -> bool { asks(thinker(process), |it| it.goes_on_for_player) }
    0x1_40e4_47f0 is_arrested(process: usize) -> bool { asks(thinker(process), |it| it.is_arrested) }
    0x1_40e2_adb0 is_alert(process: usize) -> bool { asks(thinker(process), |it| it.is_alert) }
    0x1_40da_6f10 follows(who: usize, _player: usize) -> bool { asks(actor(who), |it| it.follows_player) }
    0x1_40da_7080 escorts(who: usize) -> bool { asks(actor(who), |it| it.escorts_player) }
    0x1_40ea_2040 keeps_up(_player: usize, who: usize) -> bool { asks(actor(who), |it| it.keeps_up_with_player) }
    0x1_40ea_2270 follows_now(_player: usize, who: usize) -> bool { asks(actor(who), |it| it.follows_player_now) }
    0x1_403f_5d50 is_for_quest(who: usize) -> bool { asks(actor(who), |it| it.is_for_quest) }
    0x1_40e3_cd00 use_door(process: usize, _who: usize) { did(thinker(process), Deed::UseDoor); }
    0x1_40e2_cd70 reset_target(process: usize, _who: usize) { did(thinker(process), Deed::FindTargetAnew); }

    // How they look and what they say.
    0x1_40db_94f0 usual_face(who: usize) { did(actor(who), Deed::ShowUsualFace); }
    0x1_40e6_fb60 forget_face(process: usize) { did(thinker(process), Deed::ForgetFace); }
    0x1_40e7_8c30 close_eyes(process: usize, _who: usize) { did(thinker(process), Deed::CloseEyes); }
    0x1_40e4_4b20 appear(process: usize, _who: usize, _: bool) { did(thinker(process), Deed::Appear); }
    0x1_40e4_4b80 fade_out(process: usize, _who: usize) { did(thinker(process), Deed::HideInElevator); }
    0x1_40e3_5ff0 note_target(process: usize, _who: usize) { did(thinker(process), Deed::NoteTargetPlace); }
    0x1_40d7_4b70 remove_far(who: usize) { did(actor(who), Deed::RemoveFarModel); }
    0x1_40f0_94e0 stop_alarm(_lists: usize, who: usize, _: bool) { did(actor(who), Deed::StopAlarm); }
    0x1_4009_4c80 forget_say(extra: usize) { did(who_has(extra, |body| body.extra), Deed::ForgetWhatToSay); }
    0x1_4008_0710 has_extra(list: usize, _kind: u8) -> bool {
        asks(who_has(list - 0x8, |body| body.extra), |it| it.is_in_power_armor)
    }
    0x1_4002_3f30 has_extra_too(extra: usize, _kind: u8) -> bool {
        asks(who_has(extra, |body| body.extra), |it| it.is_in_power_armor)
    }
    0x1_409c_c7d0 simplify_armor(who: usize, to: u32) {
        did(actor(who), Deed::SimplifyPowerArmor { to: attention(to as u8).expect("one of the four") });
    }
    0x1_40da_9af0 end_voice(who: usize, _: bool) { did(actor(who), Deed::EndVoiceTimer); }
    0x1_40da_35a0 forget_anger(_player: usize, _: bool) { did(last(), Deed::ForgetAnger); }

    // Their body.
    0x1_4048_0d10 matters(who: usize, _: usize) -> bool { asks(actor(who), |it| it.matters_in_location) }
    0x1_4038_0de0 seen_in_location(id: u32, hour: u32) { did(id as usize, Deed::NoteSeenInLocation { hour }); }
    0x1_40e6_fbc0 clear_furniture(process: usize, _who: usize, _: u32) { did(thinker(process), Deed::LeaveFurniture); }
    0x1_40e7_49c0 stand(process: usize, _who: usize, _: u32) { did(thinker(process), Deed::CountAsStanding); }
    0x1_40e7_5370 furniture(process: usize, to: &mut u32) -> *const u32 {
        *to = u32::from(asks(thinker(process), |it| it.has_furniture) && read::<usize>(process + 0x8) != 0);
        to
    }
    0x1_40e7_2ea0 get_up_from(process: usize, _who: usize) { did(thinker(process), Deed::FinishGettingUp); }
    0x1_4008_fc90 is_place_bad(extra: usize) -> bool { asks(who_has(extra, |body| body.extra), |it| it.is_place_bad) }
    0x1_4008_fc80 forget_bad(extra: usize) { did(who_has(extra, |body| body.extra), Deed::ForgetBadPlace); }
    0x1_4006_b1f0 values() -> usize { TABLES.with(|tables| tables[6]) }
    0x1_40da_dfb0 mover(who: usize) -> usize { who }
    0x1_40f2_0d70 is_walking(mover: usize) -> bool { asks(actor(mover), |it| it.is_walking) }
    0x1_40d9_9110 to_safe_place(who: usize, at_once: bool) { did(actor(who), Deed::MoveToSafePlace { at_once }); }
    0x1_4008_b860 ragdoll(extra: usize) -> usize {
        usize::from(asks(who_has(extra, |body| body.extra), |it| it.has_kept_ragdoll))
    }
    0x1_4009_5d90 kept_physics(extra: usize) -> *const usize {
        static KEPT: [usize; 2] = [0, 1];
        &raw const KEPT[usize::from(asks(who_has(extra, |body| body.extra), |it| it.has_kept_physics))]
    }
    0x1_40e7_8b00 check_known(_process: usize, who: usize) { did(actor(who), Deed::UpdateKnown); }
    0x1_40f2_8710 begin_moving(controller: usize) { did(controlled(controller), Deed::BeginMoving); }
    0x1_40f2_87d0 end_moving(controller: usize) { did(controlled(controller), Deed::EndMoving); }
    0x1_40dc_5130 repath(who: usize, _: bool) { did(actor(who), Deed::FindPathAnew); }
    0x1_4081_cdb0 has_graph(holder: usize) -> bool { asks(actor(holder - place::GRAPH), |it| it.has_graph) }
    0x1_416a_6890 cancel_idles(_files: usize, _graphs: usize) { did(last(), Deed::ForgetAwaitedAnimations); }
    0x1_40e0_3e40 hold_death(who: usize, _: bool) { did(actor(who), Deed::HoldDeath); }
    0x1_40db_67f0 work_out_values(who: usize) { did(actor(who), Deed::WorkOutValues); }
    0x1_40df_9490 check_damaged(who: usize, _info: usize) { did_once(actor(who), Deed::CheckDamagedValues); }
    0x1_40f0_6210 join_living(_lists: usize, handle: &u32) { did(*handle as usize - 1, Deed::JoinLiving); }
    0x1_40f0_6310 leave_living(_lists: usize, handle: &u32) { did(*handle as usize - 1, Deed::LeaveLiving); }
    0x1_40f0_6760 leave_chatter(_lists: usize, handle: &u32) { did(*handle as usize - 1, Deed::LeaveChatter); }
    0x1_40da_8870 die(who: usize) { did(actor(who), Deed::FinishDying); }
    0x1_4015_3b50 moved_by_physics(who: usize, _: bool) { did(actor(who), Deed::NoteBodyMoved); }
    0x1_40d9_8c60 get_up(who: usize, _: bool) { did(actor(who), Deed::GetUp); }
    0x1_40e1_5620 after_reanimation(who: usize) { did(actor(who), Deed::WakeReanimated); }
    0x1_40e7_43e0 forget_knock(process: usize, _who: usize, _: bool) { did(thinker(process), Deed::ForgetKnock); }
    0x1_40e7_9df0 forget_mounting(process: usize) { did(thinker(process), Deed::ForgetMounting); }
    0x1_40f1_d2d0 desync(who: usize, _: bool) { did(actor(who), Deed::LeaveSharedAnimation); }
    0x1_40d7_dfe0 forget_moves(who: usize) { did(actor(who), Deed::ForgetMoves); }
    0x1_4009_be60 forget_bones(extra: usize, _: usize) { did(who_has(extra, |body| body.extra), Deed::ForgetBoneSizes); }

    // Magic and what they wear.
    0x1_40e1_3670 stop_casting(who: usize, _: bool) { did(actor(who), Deed::StopCasting); }
    0x1_40e1_2c50 dispel_permanent(who: usize, _: bool, _: bool, _: bool, _: bool, for_good: bool) {
        did(actor(who), Deed::DispelPermanent { for_good });
    }
    0x1_40e1_3370 unload_magic(who: usize) { did(actor(who), Deed::UnloadPermanentMagic); }
    0x1_40c6_b880 dispel(target: usize, _: bool) { did(actor(target - place::MAGIC), Deed::DispelAll); }
    0x1_40e7_3950 effects(process: usize) -> usize { process }
    0x1_40c6_afb0 revert(process: usize, _: bool) { did(thinker(process), Deed::RevertEffects); }
    0x1_40e7_0a60 wear_queued(process: usize, _who: usize) { did(thinker(process), Deed::WearQueued); }
    0x1_40e1_1750 forget_casters(who: usize) { did(actor(who), Deed::ForgetCasters); }

    // Their turn.
    0x1_40d7_a6c0 process(who: usize, seconds: f32) {
        let who = actor(who);
        stage(|stage| stage.notes.push(Note::Thought(who, seconds)));
        if asks(who, |it| it.thinks) {
            // SAFETY: the game's own function, which writes the time into what is kept of their thinking.
            unsafe {
                let note: unsafe extern "win64" fn(usize) = std::mem::transmute(0x1_40e2_9120_usize);
                note(read(body(who).actor + place::PROCESS));
            }
        }
    }
    0x1_40f1_1090 begins_animation(_lists: usize, _handle: usize) -> bool { false }
    0x1_40e7_8140 has_to_think(process: usize) -> bool { asks(thinker(process), |it| it.has_to_think) }
    0x1_40e7_8120 forget_has_to_think(process: usize, _: bool) {
        stage(|stage| stage.crowd[thinker(process)].has_to_think = false);
    }
    0x1_40d3_c6b0 camera() -> usize { 0 }
    0x1_427d_1c20 is_seen(node: usize, _camera: usize, _: f32) -> bool { !asks(modelled(node), |it| it.is_hidden) }
    0x1_40df_6270 recover(who: usize, by: f32) { did(actor(who), Deed::Recover(by)); }
    0x1_4008_91b0 followers(extra: usize) -> usize {
        let who = who_has(extra, |body| body.extra);
        if asks(who, |it| it.followers.is_empty()) { 0 } else { body(who).followers[0] }
    }
    0x1_40f0_58c0 remove_bodies(_lists: usize, _: f32) {}
    0x1_40ca_32e0 update_speaker(_menus: usize) {}
    0x1_40f0_4810 send_movement(_lists: usize) {}
    0x1_40da_87d0 never_seen(_who: usize, _: u32) {}
}

thread_local! {
    static MODELS: [usize; CROWD] = std::array::from_fn(|_| zeros(0x200));
    static CONTROLLERS: [usize; CROWD] = std::array::from_fn(|_| zeros(0x200));
}

/// Who something happened to last.
fn last() -> usize {
    stage(|stage| match stage.notes.last() {
        Some(Note::Did(who, _) | Note::Thought(who, _)) => *who,
        None => stop("nothing has happened yet"),
    })
}

fn model_of(who: usize) -> usize {
    MODELS.with(|models| models[who])
}

fn modelled(model: usize) -> usize {
    MODELS.with(|models| models.iter().position(|other| *other == model)).expect("a model from here")
}

fn controlled(controller: usize) -> usize {
    CONTROLLERS.with(|all| all.iter().position(|other| *other == controller)).expect("a controller from here")
}

fn attention(number: u8) -> Option<Attention> {
    [Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low].get(usize::from(number)).copied()
}

mod table {
    //! What the game reaches through tables.

    use super::*;

    extern "win64" fn itself(it: usize) -> usize {
        it
    }
    extern "win64" fn add_change(who: usize, flags: u32) -> bool {
        if flags == 1 << 28 {
            did(actor(who), Deed::SaveAnimations);
        }
        true
    }
    extern "win64" fn remove_change(who: usize, flags: u32) {
        if flags == 1 << 20 {
            did(actor(who), Deed::ForgetTemporaryValues);
        }
    }
    extern "win64" fn set_delete(who: usize, _: bool) {
        did(actor(who), Deed::MarkDeleted);
    }
    extern "win64" fn stop_talking(who: usize, _: bool) {
        did(actor(who), Deed::StopTalking);
    }
    extern "win64" fn remove_model(who: usize, _: usize, _: bool) {
        did(actor(who), Deed::RemoveModel);
    }
    extern "win64" fn place_in_physics(who: usize, _: bool) {
        did(actor(who), Deed::PlaceInPhysics);
    }
    extern "win64" fn disable(who: usize) {
        did(actor(who), Deed::Disable { at_once: false });
    }
    extern "win64" fn draw_weapon(who: usize, _: bool) {
        did(actor(who), Deed::DrawWeapon);
    }
    extern "win64" fn resurrect(who: usize, _: bool, _: bool) {
        did(actor(who), Deed::Resurrect);
    }
    extern "win64" fn live(who: usize, _: f32) {
        did(actor(who), Deed::Live);
    }
    extern "win64" fn live_without_ai(who: usize, _: f32) {
        did(actor(who), Deed::LiveWithoutAi);
    }
    extern "win64" fn repair(who: usize) {
        did(actor(who), Deed::RepairRagdoll);
    }
    extern "win64" fn update_alpha(who: usize) {
        did(actor(who), Deed::UpdateTransparency);
    }
    extern "win64" fn is_fighting(who: usize) -> bool {
        asks(actor(who), |it| it.is_fighting)
    }
    extern "win64" fn set_life(who: usize, _state: u32) {
        did(actor(who), Deed::GetUpHealthy);
    }
    extern "win64" fn stop_sneaking(who: usize, _: bool) -> bool {
        did(actor(who), Deed::StopSneaking);
        true
    }
    extern "win64" fn set_seat(state: usize, _: u32) {
        did_once(actor(state - place::STATE), Deed::CountAsStanding);
    }
    extern "win64" fn seat(state: usize) -> u32 {
        asks(actor(state - place::STATE), |it| u32::from(it.seat))
    }
    extern "win64" fn graphs(holder: usize, to: &mut usize) -> bool {
        // Counted so often that the game never frees it.
        thread_local!(static GRAPHS: usize = zeros(0x40));
        let graphs = GRAPHS.with(|graphs| *graphs);
        write(graphs + 0x8, 1_000_000u32);
        let has_graph = asks(actor(holder - place::GRAPH), |it| it.has_graph);
        *to = if has_graph { graphs } else { 0 };
        has_graph
    }
    extern "win64" fn value(values: usize, _info: usize) -> f32 {
        asks(actor(values - place::VALUES), |it| it.health)
    }
    extern "win64" fn set_value(values: usize, info: usize, value: f32) {
        // The place of `Suspicious` among all values.
        if info == 0x250 && value == 0.0 {
            did(actor(values - place::VALUES), Deed::ForgetSuspicion);
        }
    }

    const ACTOR: [(usize, Function); 18] = [
        (0x68, add_change as Function),
        (0x70, remove_change as Function),
        (0x140, set_delete as Function),
        (0x198, itself as Function),
        (0x308, stop_talking as Function),
        (0x408, nothing as Function),
        (0x440, remove_model as Function),
        (0x558, place_in_physics as Function),
        (0x580, disable as Function),
        (0x648, draw_weapon as Function),
        (0x660, resurrect as Function),
        (0x678, live as Function),
        (0x680, live_without_ai as Function),
        (0x698, repair as Function),
        (0x7d8, update_alpha as Function),
        (0x7f0, is_fighting as Function),
        (0x828, set_life as Function),
        (0x900, stop_sneaking as Function),
    ];

    /// Fills the tables: that of an actor, of their state, of who holds graphs, of values, and two others.
    pub fn fill(tables: [usize; 8]) {
        let [actor, state, holder, values, model, controller, infos, _] = tables;
        // SAFETY: the original's table has this many entries.
        unsafe { ptr::copy_nonoverlapping(ACTOR_TABLE as *const u8, actor as *mut u8, 0x950) };
        for (at, function) in ACTOR {
            write(actor + at, function);
        }
        write(state + 0x118, set_seat as Function);
        write(state + 0x120, seat as Function);
        write(holder + 0x20, graphs as Function);
        write(values + 0x18, value as Function);
        write(values + 0x48, set_value as Function);
        write(model + 0x30, itself as Function);
        write(controller + 0x10, nothing as Function);
        for at in (0..0x800).step_by(8) {
            write(infos + at, at);
        }
    }
}

/// How many bytes at the start of a function a stand-in writes over.
const START: usize = 12;

/// Functions of the game that stand-ins replace, and pointers that are others. The game is as before once this is gone.
pub struct Replaced {
    starts: Vec<(usize, [u8; START])>,
    globals: Vec<(usize, usize)>,
}

impl Replaced {
    pub fn new(game: &mut Game, functions: &[(usize, Function)], globals: &[(usize, usize)]) -> Self {
        let before = Self {
            starts: functions.iter().map(|(address, _)| (*address, read(*address))).collect(),
            globals: globals.iter().map(|(address, _)| (*address, read(*address))).collect(),
        };
        for (address, function) in functions {
            // SAFETY: the stand-ins take the arguments of the originals that they look at.
            unsafe { game.replace(*address, *function) };
        }
        for (address, value) in globals {
            write(*address, *value);
        }
        before
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for (address, start) in &self.starts {
            write(*address, *start);
        }
        for (address, value) in &self.globals {
            write(*address, *value);
        }
    }
}

/// The crowd in the game.
pub struct Original {
    lists: usize,
    _replaced: Replaced,
}

impl Drop for Original {
    fn drop(&mut self) {
        let crowd = CROWD as u32;
        forget_handles((1..=crowd).chain([PLAYER_NUMBER]).chain(FIRST_OTHER..FIRST_OTHER + crowd));
    }
}

/// Lets nobody have these handles any more.
pub fn forget_handles(numbers: impl IntoIterator<Item = u32>) {
    for number in numbers {
        write(HANDLES + 0x10 * number as usize, [0u64; 2]);
    }
}

impl Original {
    /// Puts a crowd into the game, in which nobody thinks yet.
    pub fn new(game: &mut Game, crowd: Stage) -> Self {
        let tables = TABLES.with(|tables| *tables);
        table::fill(tables);
        let replaced: Functions =
            functions().into_iter().chain(IGNORED.iter().map(|address| (*address, nothing as Function))).collect();
        let player = zeros(0x1000);
        let lists = zeros(0x400);
        let [saves, forms, cells] = [zeros(0x400), zeros(0x1100), zeros(0x200)];
        let singletons = [
            (PLAYER[0], player),
            (PLAYER[1], player),
            (LISTS, lists),
            (SAVES, saves),
            (FORMS, forms),
            (CELLS, cells),
            (SCENE, 0),
            (PLAYER_HANDLE, PLAYER_NUMBER as usize),
        ];
        let replaced = Replaced::new(game, &replaced, &singletons);
        write(NO_HANDLE, 0u32);
        // Who of the low ones is next: the first one.
        write(0x1_45ac_930c, 0u32);
        write(0x1_45ac_8e9d, false);
        write(player, tables[0]);
        write(player + 0x1a, 0x41u8);
        write(player + 0xb8, PLAYER_CELL.with(|cell| *cell));
        let player_process = zeros(0x100);
        write(player + place::PROCESS, player_process);
        add_handle(PLAYER_NUMBER, player);
        for (index, place) in MEMBERS.iter().enumerate() {
            write(lists + 0xa0 + 8 * index, lists + place);
        }
        // Everything is switched on.
        write(lists + 0x214, [1u8; 3]);

        BODIES.set((0..CROWD).map(|who| make_body(who, tables)).collect());
        STAGE.set(Some(crowd));
        let original = Self { lists, _replaced: replaced };
        original.sync(game);
        original
    }

    /// Gives the game's memory what changed on the stage.
    fn sync(&self, game: &Game) {
        let world = stage(|stage| stage.world);
        write(read::<usize>(SAVES) + 0x360, u32::from(world.is_loading_save) << 1);
        write(read::<usize>(FORMS) + 0x100d, world.is_ending);
        write(PLAYER_CELL.with(|cell| *cell) + 0x40, u16::from(world.is_player_inside));
        write(read::<usize>(PLAYER[1]) + 0xb6c, u32::from(world.is_resting));
        // SAFETY: a number of the game.
        unsafe { *game.thread_local::<u32>(THREAD_LOADS) = u32::from(world.wakes_placed_dead) << 3 };
        for who in 0..CROWD {
            write_changing(who);
            write_rest(who);
        }
    }

    /// Changes something for everybody, and gives the game that.
    pub fn change(&self, game: &Game, change: impl FnOnce(&mut Stage)) {
        stage(change);
        self.sync(game);
    }

    /// What happened since this was asked last, and how everybody is now.
    pub fn stage(&self) -> Stage {
        stage(|stage| {
            for (who, somebody) in stage.crowd.iter_mut().enumerate() {
                let it = body(who);
                let flags: u32 = read(it.actor + place::FLAGS);
                somebody.flags = flags & (mark::DEAD | mark::UPDATES_QUEST_TARGETS);
                somebody.more_flags = read::<u32>(it.actor + place::MORE_FLAGS) & ALL_MORE_FLAGS;
                somebody.seen = read(it.actor + place::SEEN);
                let process: usize = read(it.actor + place::PROCESS);
                let places = [Parts::LITTLE, Parts::MUCH, Parts::ALL, Parts::REMEMBERED_VALUES];
                somebody.parts = places
                    .into_iter()
                    .zip([0x0, 0x8, 0x10, 0x58])
                    .filter(|(_, place)| process != 0 && read::<usize>(process + place) != 0)
                    .map(|(part, _)| part)
                    .collect();
                somebody.has_furniture &= somebody.parts.contains(Parts::MUCH);
            }
            let now = stage.clone();
            stage.notes.clear();
            now
        })
    }

    pub fn lists(&self) -> usize {
        self.lists
    }

    pub fn actor(&self, who: usize) -> usize {
        body(who).actor
    }

    /// Who is in a list, by their places. Nothing for somebody who is gone.
    pub fn members(&self, attention: Option<Attention>) -> Vec<Option<usize>> {
        let array = self.lists + attention.map_or(WAITING, |attention| MEMBERS[attention as usize]);
        let (data, count): (usize, u32) = (read(array), read(array + 0x10));
        (0..count as usize)
            .map(|index| (read::<u32>(data + 4 * index) as usize).checked_sub(1))
            // For somebody who is gone, the game writes another number into the list as soon as it notices.
            .map(|who| who.filter(|who| *who < CROWD && asks(*who, |it| it.exists)))
            .collect()
    }

    /// What is kept of somebody who thinks: as in [`Mind`], and whether they wait and are in a wrong list.
    pub fn mind(&self, who: usize) -> Option<(Attention, [u32; 3], bool)> {
        let process: usize = read(body(who).actor + place::PROCESS);
        (process != 0).then(|| {
            let is_led = read::<u8>(process + 0xde) & 0x10 != 0;
            (attention(read(process + 0xdf)).expect("one of the four"), read(process + 0x48), is_led)
        })
    }

    /// Lets somebody be led, or not any more.
    pub fn lead(&self, who: usize, is_led: bool) {
        let process: usize = read(body(who).actor + place::PROCESS);
        write(process + 0xde, read::<u8>(process + 0xde) & !0x10 | u8::from(is_led) << 4);
    }

    /// Whether the game counts somebody among those who wait.
    pub fn is_waiting(&self, who: usize) -> bool {
        read::<u32>(body(who).actor + place::FLAGS) & 1 << 9 != 0
    }

    /// Sets the time, also that which is kept for thinking.
    pub fn set_time(&self, now: &Now) {
        NOW.set(*now);
        write(0x1_45ac_73e4, now.hour);
        write(0x1_45ac_73ec, now.day >> 13);
        write(0x1_45ac_73e8, now.day >> 9 & 0xf);
        write(0x1_45ac_73e1, (now.day & 0x1f) as u8);
        write(FIGHT_CLOCK, 100.0f32);
    }

    /// Sets the clock that the game looks at for how long a frame takes. It goes on by 1 with each look.
    pub fn set_clock(&self, clock: i64) {
        CLOCK.set(clock);
    }
}

/// What [`mark`] has of `uiFlags`.
const ALL_MORE_FLAGS: u32 = mark::IN_RANDOM_SCENE | mark::IS_DOWN | mark::UPDATES_ANIMATIONS | mark::IS_ANGRY;

/// What is kept of somebody here, in the form that [`Original::mind`] has.
pub fn mind_of(mind: &Mind) -> (Attention, [u32; 3], bool) {
    (mind.attention, [mind.last.hour.to_bits(), mind.made_up_hours.to_bits(), mind.last.day], mind.is_led)
}

/// The same for our lists as [`Original::members`].
pub fn members_of(levels: &Levels, attention: Option<Attention>, stage: &Stage) -> Vec<Option<usize>> {
    let lists = levels.lists();
    let members: &[ActorKey] = attention.map_or(lists.waiting(), |attention| lists.members(attention));
    members.iter().map(|key| Some(stage.place_of(*key)).filter(|who| stage.crowd[*who].exists)).collect()
}

/// Gives somebody a handle.
pub fn add_handle(number: u32, address: usize) {
    // To look somebody up, the game also compares the upper bits of their count with the handle.
    write(address + place::COUNT, number << 11 | 100);
    write(HANDLES + 0x10 * number as usize, number | IS_USED);
    write(HANDLES + 0x10 * number as usize + 0x8, address + place::HANDLED);
}

fn make_body(who: usize, tables: [usize; 8]) -> Body {
    let it = Body {
        actor: zeros(0x500),
        cell: zeros(0x100),
        extra: zeros(0x40),
        packages: [zeros(0x100), zeros(0x100)],
        base: zeros(0x100),
        race: zeros(0x400),
        zone: zeros(0x80),
        other: zeros(0x500),
        other_process: zeros(0x100),
        followers: [zeros(0x40), zeros(0x40)],
    };
    for person in [it.actor, it.other] {
        write(person, tables[0]);
        write(person + 0x1a, 0x41u8);
    }
    write(it.actor + 0x14, who as u32);
    write(it.actor + place::GRAPH, tables[2]);
    write(it.actor + place::VALUES, tables[3]);
    write(it.actor + place::STATE, tables[1]);
    write(it.actor + 0xe0, it.base);
    write(it.actor + 0x100, it.extra);
    write(it.actor + 0x418, it.race);
    // Where others have their extra data is who fetches them.
    write(it.other + 0x100, who + 1);
    write(model_of(who), tables[4]);
    write(CONTROLLERS.with(|all| all[who]) + 0x128, tables[5]);
    write(it.followers[0] + 0x18, it.followers[1]);
    add_handle(who as u32 + 1, it.actor);
    add_handle(FIRST_OTHER + who as u32, it.other);
    it
}

/// Writes what follows from deeds.
fn write_changing(who: usize) {
    let it = body(who);
    stage(|stage| {
        let somebody = &stage.crowd[who];
        let process: usize = read(it.actor + place::PROCESS);
        write(it.actor + 0x38c, f32::from(u8::from(somebody.has_voice_timer)));
        let state = u32::from(somebody.flight) << 14 | u32::from(somebody.state.number()) << 17;
        write(it.actor + 0x130, state);
        let bits = [
            (somebody.is_deleted, 5),
            (somebody.is_disabled, 11),
            (somebody.is_temporary, 14),
            // The game sets it itself for who waits, and clears it while it looks after them.
            (read::<u32>(it.actor + 0x10) & 1 << 17 != 0, 17),
            (somebody.is_being_read, 21),
        ];
        write(it.actor + 0x10, bits.iter().fold(0u32, |all, (is_set, bit)| all | u32::from(*is_set) << bit));
        write(it.base + 0x70, u32::from(somebody.grows_with_player) << 7 | u32::from(somebody.has_values) << 22);
        for (place, package) in it.packages.iter().zip([
            somebody.package,
            somebody.interruption.map(|Interrupting { kind, is_made }| Package {
                kind,
                flags: if is_made { Flags::IS_CREATED } else { Flags::empty() },
            }),
        ]) {
            let Some(package) = package else { continue };
            write(place + 0x20, package.flags.bits());
            write(place + 0x24, package.kind.number() as u8);
            write(place + 0xc0, if somebody.is_escort { 8u32 } else { 0 });
        }
        if process != 0 {
            write(process + 0x20, somebody.package.map_or(0, |_| it.packages[0]));
            write(process + 0x3c, somebody.package.map_or(0, |package| package.flags.bits()));
            write(process + 0xb0, [0.0f32, if somebody.is_held_back { 1e9 } else { 0.0 }]);
        }
        let more: u32 = read(it.actor + place::MORE_FLAGS);
        write(it.actor + place::MORE_FLAGS, more & !mark::IS_ANGRY | somebody.more_flags & mark::IS_ANGRY);
    });
}

/// Writes what only changes between two steps.
fn write_rest(who: usize) {
    let it = body(who);
    stage(|stage| {
        let somebody = &stage.crowd[who];
        write(it.actor + 0xb8, somebody.cell.map_or(0, |_| it.cell));
        write(it.cell + 0x44, somebody.cell.unwrap_or(0));
        write(it.cell + 0x10, u32::from(somebody.is_in_elevator) << 4 | u32::from(somebody.is_in_sky) << 13);
        write(it.actor + 0x10a, if somebody.is_model_leaving { 4u8 } else { 0 });
        write(it.zone + 0x32, u8::from(somebody.rest.is_forbidden));
        write(it.race + 0x1d8, u32::from(somebody.crashes) << 13);
        write(it.actor + 0xd0, somebody.position.to_array());
        write(it.actor + 0x318, if somebody.has_mover { CONTROLLERS.with(|all| all[who]) } else { 0 });
        write(model_of(who) + 0x108, 1u32 << 14);
        let (attention, trespasses) = match somebody.target {
            Target::Other { attention, trespasses } => (attention, trespasses),
            _ => (None, false),
        };
        write(it.other + place::PROCESS, attention.map_or(0, |_| it.other_process));
        write(it.other_process + 0xdf, attention.map_or(0, |attention| attention as u8));
        write(it.other + place::MORE_FLAGS, u32::from(trespasses) << 12);
        let flags: u32 = read(it.actor + place::FLAGS);
        let kept = flags & 1 << 9;
        let own = u32::from(somebody.has_ai) << 1 | u32::from(somebody.is_guard) << 30;
        write(it.actor + place::FLAGS, kept | own | somebody.flags);
        write(it.actor + place::MORE_FLAGS, somebody.more_flags);
        write(it.actor + place::SEEN, somebody.seen);
        for (index, follower) in somebody.followers.iter().enumerate() {
            write(it.followers[1] + 8 * index, *follower as u32 + 1);
        }
        write(it.followers[0] + 0x28, somebody.followers.len() as u32);
        let number = who as u32 + 1;
        write(HANDLES + 0x10 * number as usize, if somebody.exists { number | IS_USED } else { number });
    });
}
