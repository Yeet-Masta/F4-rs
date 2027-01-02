//! The same street in the game's memory. Who may talk, when and with whom, and what is said is the game's own code. What
//! it asks of bodies, fights, packages and menus is answered by the street, and what it does to them is written down.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    conversation::{Chat, Deed, Intent, Near, Rest, Subject, Talk, remarks::PlayerAction},
    life::LifeState,
    packages::rules::{flags::Behavior, kind::Kind},
};
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, answer::Answer};
use f4_oracle::game::Game;

use crate::{
    stage::Stage,
    street::{CROWD, Note, Street},
};

pub type Function = *const c_void;
type Functions = Vec<(usize, Function)>;

const PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const NO_HANDLE: usize = 0x1_438c_ce04;
const LISTS: usize = 0x1_458c_ee98;
const MENU: usize = 0x1_458c_eb30;
const MENUS: usize = 0x1_458d_0898;
const TELLER: usize = 0x1_458d_0778;
const VIEW_CASTER: usize = 0x1_458e_2b30;
const VATS: usize = 0x1_458e_2a30;
const IS_CROWDED: usize = 0x1_45aa_4258;
const SECONDS: usize = 0x1_45b5_b6d0;
/// Whether somebody had their turn for a greeting in this frame, whether somebody was refused, and whether all can have it.
const TICKETS: [(usize, u32); 2] = [(0x1_45ac_7510, 0), (0x1_45ac_7448, 0)];
const HANDLES: usize = 0x1_438c_d030;
const IS_USED: u32 = 1 << 26;
/// The two lists of who is near the player, of which one is used, and how many each has.
const NEARBY: [usize; 3] = [0x1_45ac_8e80, 0x1_45ac_8e88, 0x1_45ac_8ef0];

/// What a race that greets has, and one that speaks in fights.
const RACE_SPEAKS: u32 = 1 << 21;
const SPEAKS_IN_COMBAT: u32 = 1 << 8;

/// Somebody in the game's memory.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub actor: usize,
    pub process: usize,
    pub near: usize,
    cell: usize,
    base: usize,
    race: usize,
    extra: usize,
    packages: [usize; 2],
    scene: usize,
    opening: usize,
    area: usize,
    fight: usize,
    mover: usize,
    seat: usize,
}

thread_local! {
    static STREET: RefCell<Option<Street<'static>>> = const { RefCell::new(None) };
    static BODIES: RefCell<Vec<Body>> = const { RefCell::new(Vec::new()) };
    /// The starts of the two functions that look for what somebody says, and those of our stand-ins.
    static STARTS: Cell<[[[u8; START]; 2]; 2]> = const { Cell::new([[[0; START]; 2]; 2]) };
    static AIMED_AT: Cell<Option<usize>> = const { Cell::new(None) };
    static OPEN_MENUS: Cell<[bool; 3]> = const { Cell::new([false; 3]) };
    static TABLES: [usize; 6] = std::array::from_fn(|_| zeros(0x1000));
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

pub fn street<R>(action: impl FnOnce(&mut Street<'static>) -> R) -> R {
    STREET.with_borrow_mut(|street| action(street.as_mut().expect("there is a street")))
}

pub fn body(who: usize) -> Body {
    BODIES.with_borrow(|bodies| bodies[who])
}

/// A panic cannot pass through the game's code.
fn stop(reason: &str) -> ! {
    eprintln!("{reason}");
    std::process::abort();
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
    who_has(process, |body| body.process)
}

fn handle(who: Option<usize>) -> u32 {
    who.map_or(0, |who| who as u32 + 1)
}

fn whose(handle: u32) -> Option<usize> {
    (handle as usize).checked_sub(1)
}

fn did(who: usize, deed: Deed) {
    street(|street| street.did(who, deed));
    show(who);
}

fn asks<R>(who: usize, question: impl FnOnce(&crate::street::Somebody) -> R) -> R {
    street(|street| question(&street.crowd[who]))
}

pub fn link_of<T>(form: usize) -> Option<Link<T>> {
    (form != 0).then(|| Link::new(FormId(read(form + 0x14))))
}

/// What happens in the game if somebody says an answer: what it remembers of answers is its own.
fn speaks(who: usize, answer: usize) -> bool {
    let has_voice = street(|street| street.speaks(who, link_of(answer).unwrap_or_else(|| stop("nothing to say"))));
    // SAFETY: the signature is that of `TESTopicInfo::SetAllSaidTrackingData`.
    unsafe {
        let finish: extern "win64" fn(usize) = std::mem::transmute(0x1_4062_3580_usize);
        finish(answer);
    }
    show(who);
    has_voice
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

/// The occasion with a number in the game's table.
fn occasion(number: u32) -> Tag {
    const TABLE: usize = 0x1_4371_6438;
    Tag(read(TABLE + 40 * number as usize + 4))
}

stand_ins! { functions:
    // Who is who.
    0x1_4002_29c0 create_handle(to: &mut u32, whose: usize) -> *const u32 { *to = handle(Some(actor(whose))); to }
    0x1_4041_1410 handle_of(whose: usize, to: &mut u32) -> *const u32 { *to = handle(Some(actor(whose))); to }
    0x1_4002_3740 actor_of(handle: &u32, to: &mut usize) -> bool { resolve(*handle, to) }
    0x1_4002_3870 actor_of_copy(handle: &u32, to: &mut usize) -> bool { resolve(*handle, to) }
    0x1_4000_ab60 reference_of(handle: &u32, to: &mut usize) -> bool { resolve(*handle, to) }
    0x1_4000_ac90 reference_of_copy(handle: &u32, to: &mut usize) -> bool { resolve(*handle, to) }
    0x1_40e7_7d60 commander(process: usize, to: &mut u32) -> *const u32 {
        *to = u32::from(asks(thinker(process), |it| it.person.has_commander));
        to
    }

    // What they are like.
    0x1_40df_f2b0 is_fighting(who: usize) -> bool { asks(actor(who), |it| it.person.is_fighting) }
    0x1_40d9_7220 is_fleeing(who: usize) -> bool { asks(actor(who), |it| it.person.is_fleeing) }
    0x1_40d8_9d90 is_knocked_out(who: usize) -> bool { asks(actor(who), |it| it.person.is_knocked_out) }
    0x1_40db_4e50 is_invisible(who: usize) -> bool { asks(actor(who), |it| it.person.is_invisible) }
    0x1_40d8_a610 is_commanded(who: usize) -> bool { asks(actor(who), |it| it.person.is_in_command_mode) }
    0x1_40e2_3070 moves_like(state: usize, mode: u32) -> bool {
        if mode != 0x400 { stop("another way to move"); }
        asks(actor(state - 0x128), |it| it.person.swims)
    }
    0x1_40db_86e0 is_moving(who: usize) -> bool { asks(actor(who), |it| it.person.is_moving) }
    0x1_40d8_9c60 can_move(who: usize) -> bool { asks(actor(who), |it| it.person.can_move) }
    0x1_4002_4370 is_mounted(who: usize) -> bool { asks(actor(who), |it| it.person.is_mounted) }
    0x1_40d7_2c90 leaves_out(who: usize, what: u32) -> bool {
        asks(actor(who), |it| it.person.leaves_out.contains(Behavior::from_bits_retain(1 << what)))
    }
    0x1_41ac_81f0 has_sound(sound: usize) -> bool {
        asks(who_has(sound - 0x3cc, |body| body.near), |it| it.person.has_sound)
    }
    0x1_40e4_5d00 can_look(process: usize) -> bool { !asks(thinker(process), |it| it.person.is_attentive) }
    0x1_40e7_5370 seat(process: usize, to: &mut u32) -> *const u32 {
        let who = thinker(process);
        *to = asks(who, |it| it.person.seat.map_or(0, |_| SEATS + who as u32));
        to
    }
    0x1_4031_5130 must_be_left(seat: usize) -> bool {
        asks(seat - 1, |it| it.person.seat.is_some_and(|seat| seat.must_be_left))
    }
    0x1_4031_51f0 is_workbench(seat: usize, _: usize) -> bool {
        asks(seat - 1, |it| it.person.seat.is_some_and(|seat| seat.is_workbench))
    }
    0x1_40e6_c7d0 least_chatter(race: usize) -> f32 { asks(who_has(race, |body| body.race), |it| it.person.race_chatter[0]) }
    0x1_40e6_c740 most_chatter(race: usize) -> f32 { asks(who_has(race, |body| body.race), |it| it.person.race_chatter[1]) }

    // Their packages.
    0x1_40e7_2bb0 interruption(process: usize) -> usize {
        let who = thinker(process);
        asks(who, |it| it.person.interruption.map_or(0, |_| body(who).packages[1]))
    }
    0x1_40e2_a710 running(process: usize) -> usize {
        let who = thinker(process);
        let which = asks(who, |it| it.person.interruption.map(|_| 1).or(it.person.package.map(|_| 0)));
        which.map_or(0, |which: usize| body(who).packages[which])
    }
    0x1_40d9_c270 is_interrupted(who: usize) -> bool { asks(actor(who), |it| it.person.interruption.is_some()) }
    0x1_40da_8e60 package(who: usize) -> usize {
        let who = actor(who);
        asks(who, |it| it.person.package.map_or(0, |_| body(who).packages[0]))
    }
    0x1_40e2_8f80 look_for_package(_: usize, who: usize, _: bool) { did(actor(who), Deed::LookForPackage); }

    // How they stand to each other.
    0x1_4040_f6f0 distance(who: usize, other: usize, _: bool, _: bool, _: bool) -> f32 {
        street(|street| street.distances[actor(who)][actor(other)])
    }
    0x1_40da_a580 detection(who: usize, other: usize, priority: u32) -> i32 {
        if priority != 3 { stop("another priority"); }
        let (who, other) = (actor(who), actor(other));
        street(|street| street.notes.push(Note::Notices(who, other)));
        if asks(who, |it| it.notices >> other & 1 != 0) { 20 } else { -40 }
    }
    0x1_40da_a4c0 sees_around(who: usize, other: usize, priority: u32) -> bool { looks(who, other, priority, true) }
    0x1_40da_a460 sees(who: usize, other: usize, priority: u32) -> bool { looks(who, other, priority, false) }
    0x1_4047_f770 is_owner(object: usize, who: usize, _: bool, _: bool) -> bool {
        let object = actor(object);
        asks(actor(who), |it| it.owns >> object & 1 != 0)
    }
    0x1_409d_ddf0 aimed_at(_: usize, to: &mut u32) -> *const u32 { *to = handle(AIMED_AT.get()); to }

    // Menus.
    0x1_4204_c870 name_of_vats() -> usize { 1 }
    0x1_4204_ca50 name_of_workshop() -> usize { 2 }
    0x1_4204_2160 is_menu_open(_: usize, name: usize) -> bool { OPEN_MENUS.get()[name - 1] }
    0x1_40ca_2c40 is_crafting(_: usize) -> bool { OPEN_MENUS.get()[2] }
    0x1_40ca_29a0 open(_: usize, who: usize, is_forced: bool, greeting: usize, is_greeted: bool) -> bool {
        street(|street| street.opens(actor(who), is_forced, link_of(greeting), is_greeted))
    }
    0x1_412b_9d30 close() { street(|street| street.notes.push(Note::Closes)); }

    // What is said.
    0x1_407f_a8e0 search(
        teller: usize, kind: u32, number: u32, speaker: usize, listener: usize, a: usize, b: usize, c: usize
    ) -> usize {
        let subject = Subject::Occasion(occasion(number));
        street(|street| street.notes.push(Note::Asks(subject, actor(speaker), actor(listener))));
        find(|search, _| search(teller, kind, number, speaker, listener, a, b, c))
    }
    0x1_4061_a820 choose(
        topic: usize, refuses: usize, speaker: usize, listener: usize, a: bool, b: usize, c: usize, d: usize
    ) -> usize {
        let subject = Subject::Topic(link_of(topic).unwrap_or_else(|| stop("no topic")));
        street(|street| street.notes.push(Note::Asks(subject, actor(speaker), actor(listener))));
        find(|_, choose| choose(topic, refuses, speaker, listener, a, b, c, d))
    }
    0x1_40db_9040 is_activated(who: usize) -> bool { read(body(actor(who)).near + 0x593) }
    0x1_40e2_aaa0 say(_: usize, who: usize, _: usize, answer: usize, _: bool, _: bool, _: bool, _: bool) -> bool {
        let who = actor(who);
        let link = link_of(answer).unwrap_or_else(|| stop("no answer"));
        street(|street| street.notes.push(Note::Says(who, link)));
        speaks(who, answer)
    }
    0x1_40e3_a4d0 say_on(
        _: usize, who: usize, kind: u32, number: u32, listener: usize, _: usize, _: bool, _: bool, _: bool, _: bool
    ) -> bool { says_on(who, kind, number, listener) }
    0x1_40e3_a7d0 say_soon(_: usize, who: usize, _: u32, number: u32, _: usize, listener: usize) {
        let listener = actor(listener);
        let listener = street(|street| street.keys[listener]);
        did(actor(who), Deed::SaySoon { occasion: occasion(number), listener });
    }
    0x1_40e3_b340 sound_delay(_: usize) -> f32 { 0.0 }
    0x1_40e3_aaf0 forget_waiting(process: usize) { did(thinker(process), Deed::ForgetWaitingLines); }

    // What they do.
    0x1_40e4_5380 face(_: usize, who: usize, target: usize) {
        let target = actor(target);
        let deed = Deed::Face(street(|street| street.keys[target]));
        did(actor(who), deed);
    }
    0x1_40e4_55d0 look_away(_: usize, who: usize, slowly: bool) { did(actor(who), Deed::LookAway { slowly }); }
    0x1_4015_3b00 have_spoken(who: usize, _: bool) { did(actor(who), Deed::HaveSpoken); }
    0x1_4058_d890 disturb(_: usize, who: usize, what: u32, is_over: bool) {
        if what != 2 { stop("another disturbance"); }
        did(actor(who), Deed::DisturbScene { is_over });
    }
    0x1_40da_eda0 stand_still(who: usize, _: f32) { did(actor(who), Deed::StandStill); }
    0x1_40e3_9650 turn_after(_: usize, who: usize, _: bool, _: bool) { did(actor(who), Deed::TurnAfterPlayer); }
    0x1_4089_ffd0 leave_combat(fight: usize) { did(who_has(fight, |body| body.fight), Deed::LeaveCombat); }
    0x1_40e1_55b0 end_altered(who: usize, _: i32) { did(actor(who), Deed::EndAlteredStates); }
    0x1_40e0_f130 mount(who: usize, to: &mut u32) -> *const u32 { *to = handle(Some(actor(who))); to }
    0x1_40da_eec0 halt_mount(who: usize) { did(actor(who), Deed::HaltMount); }
    0x1_40e1_3670 interrupt_casting(who: usize, _: bool) { did(actor(who), Deed::InterruptCasting); }
    0x1_40eb_2070 give_up(who: usize, _: bool) { did(actor(who), Deed::Yield); }
    0x1_40f2_85a0 sprint(mover: usize, _: bool) { did(who_has(mover, |body| body.mover), Deed::StopSprinting); }
    0x1_40db_94f0 rest_face(who: usize) { did(actor(who), Deed::RestFace); }
    0x1_40d8_0c20 step_aside(who: usize, _: usize, _: f32) -> bool {
        let who = actor(who);
        street(|street| street.notes.push(Note::StepsAside(who)));
        asks(who, |it| it.steps_aside)
    }
    0x1_40e4_7550 react(process: usize, action: u32) {
        if let Some(action) = (action as usize).checked_sub(1) {
            did(thinker(process), Deed::Flinch(PlayerAction::ALL[action]));
        }
    }
    0x1_40eb_3540 forget_action(_: usize, action: u32, _: usize) {
        street(|street| street.notes.push(Note::Forgets(PlayerAction::ALL[action as usize - 1])));
    }

    // Chats.
    0x1_407e_72e0 chat_event(event: &mut [u32; 2], _: usize, first: usize, second: usize) -> usize {
        *event = [actor(first) as u32, actor(second) as u32];
        0
    }
    0x1_407e_d840 add_event(_: usize, _: u32, event: &[u32; 2]) -> u32 {
        street(|street| {
            street.notes.push(Note::Requests(event[0] as usize, event[1] as usize));
            street.chats += 1;
            street.chats
        })
    }
}

/// Functions that are of no interest here.
const IGNORED: [usize; 5] = [0x1_4040_eff0, 0x1_4043_47b0, 0x1_4038_ad70, 0x1_40e3_5d50, 0x1_40e3_5510];

/// The handles of seats, and of whoever commands others.
const SEATS: u32 = 1000;

fn resolve(handle: u32, to: &mut usize) -> bool {
    *to = match handle.checked_sub(SEATS) {
        Some(who) => body(who as usize).seat,
        None => whose(handle).map_or(0, |who| body(who).actor),
    };
    if *to != 0 {
        write(*to + 0x28, read::<u32>(*to + 0x28) + 1);
    }
    *to != 0
}

fn looks(who: usize, other: usize, priority: u32, looks_around: bool) -> bool {
    if priority != 3 {
        stop("another priority");
    }
    let (who, other) = (actor(who), actor(other));
    street(|street| street.notes.push(Note::Sees(who, other, looks_around)));
    asks(who, |it| if looks_around { it.sees } else { it.sees_ahead } >> other & 1 != 0)
}

type Search = extern "win64" fn(usize, u32, u32, usize, usize, usize, usize, usize) -> usize;
type Choose = extern "win64" fn(usize, usize, usize, usize, bool, usize, usize, usize) -> usize;

/// `BGSStoryTeller::GetRunningQuestTopicInfo` and `TESTopic::GetMatchingInfo`.
const SEARCHES: [usize; 2] = [0x1_407f_a8e0, 0x1_4061_a820];

/// Lets the game search for an answer with its own functions. Stand-ins replace them to write down that they are called.
fn find(action: impl FnOnce(Search, Choose) -> usize) -> usize {
    let [original, stand_in] = STARTS.get();
    let put = |starts: [[u8; START]; 2]| SEARCHES.into_iter().zip(starts).for_each(|(at, start)| write(at, start));
    put(original);
    // SAFETY: the signatures are those of these functions.
    let found = unsafe {
        action(std::mem::transmute::<usize, Search>(SEARCHES[0]), std::mem::transmute::<usize, Choose>(SEARCHES[1]))
    };
    put(stand_in);
    found
}

fn says_on(who: usize, kind: u32, number: u32, listener: usize) -> bool {
    let place = actor(who);
    let to = (listener != 0).then(|| actor(listener));
    street(|street| street.notes.push(Note::SaysOn(place, occasion(number), to)));
    let listener = if listener == 0 { who } else { listener };
    let answer = find(|search, _| search(read(TELLER), kind, number, who, listener, 0, 0, 0));
    answer != 0 && speaks(place, answer)
}

mod table {
    //! What the tables of an actor and of their parts say.

    use super::*;

    extern "win64" fn is_talking(who: usize) -> bool {
        asks(actor(who), |it| it.person.is_talking)
    }
    extern "win64" fn scene(who: usize) -> usize {
        let who = actor(who);
        asks(who, |it| it.person.scene.map_or(0, |_| body(who).scene))
    }
    extern "win64" fn opening(who: usize) -> usize {
        let who = actor(who);
        asks(who, |it| it.person.opening.map_or(0, |_| body(who).opening))
    }
    extern "win64" fn stop_talking(who: usize, _: bool) {
        did(actor(who), Deed::StopTalking);
    }
    extern "win64" fn model(who: usize) -> usize {
        asks(actor(who), |it| usize::from(it.person.has_model))
    }
    extern "win64" fn is_dead(who: usize, _: bool) -> bool {
        asks(actor(who), |it| it.person.is_dead)
    }
    extern "win64" fn is_in_combat(who: usize) -> bool {
        asks(actor(who), |it| it.person.is_in_combat)
    }
    extern "win64" fn get_up(who: usize) {
        did(actor(who), Deed::GetUp);
    }
    extern "win64" fn is_feeding(_: usize) -> bool {
        false
    }
    extern "win64" fn rest(state: usize) -> u32 {
        asks(actor(state - 0x128), |it| match it.person.rest {
            Rest::Stands => 0,
            Rest::Sits => 3,
            Rest::Sleeps => 7,
            Rest::Changes => 4,
        })
    }
    /// An actor value: the two about chatter, by the places of their records among the game's.
    extern "win64" fn value(owner: usize, which: usize) -> f32 {
        let number = usize::from(which == read::<usize>(values() + 0xf0));
        asks(actor(owner - 0x58), |it| it.person.own_chatter[number])
    }
    extern "win64" fn contains(area: usize, who: usize) -> bool {
        let who = actor(who);
        asks(who_has(area, |body| body.area), |it| it.area.is_some_and(|area| area >> who & 1 != 0))
    }
    extern "win64" fn unexpected() -> ! {
        stop("a function of a table that no stand-in replaces")
    }

    /// The object with the records of all actor values.
    pub fn values() -> usize {
        // SAFETY: the signature is that of the function that gives it.
        unsafe { std::mem::transmute::<usize, extern "win64" fn() -> usize>(0x1_4006_b1f0)() }
    }

    pub fn fill([actor, state, owner, area, ..]: [usize; 6]) {
        for table in [actor, state, owner, area] {
            for place in (0..0x1000).step_by(8) {
                write(table + place, unexpected as Function);
            }
        }
        let functions: [(usize, Function); 13] = [
            (0x270, is_talking as Function),
            (0x2e0, scene as Function),
            (0x2f8, opening as Function),
            (0x308, stop_talking as Function),
            (0x460, model as Function),
            (0x600, is_dead as Function),
            (0x6f8, is_feeding as Function),
            (0x708, is_feeding as Function),
            (0x7c8, get_up as Function),
            (0x7f0, is_in_combat as Function),
            (0x10, nothing as Function),
            (0x18, nothing as Function),
            (0x20, nothing as Function),
        ];
        for (place, function) in functions {
            write(actor + place, function);
        }
        write(state + 0x120, rest as Function);
        write(owner + 0x8, value as Function);
        write(area + 0x28, contains as Function);
    }
}

/// How many bytes at the start of a function a stand-in writes over.
const START: usize = 12;

/// Functions of the game that stand-ins replace, and pointers that are others. The game is as before once this is gone.
struct Replaced {
    starts: Vec<(usize, [u8; START])>,
    globals: Vec<(usize, usize)>,
}

impl Replaced {
    fn new(game: &mut Game, functions: &[(usize, Function)], globals: &[(usize, usize)]) -> Self {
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

/// The street in the game.
pub struct Original {
    pub lists: usize,
    menu: usize,
    _replaced: Replaced,
}

impl Drop for Original {
    fn drop(&mut self) {
        for number in 1..=CROWD {
            write(HANDLES + 0x10 * number, [0u64; 2]);
        }
        STREET.take();
        BODIES.take();
    }
}

/// What the frame is like, for the functions that look at the whole game.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub seconds: f32,
    pub is_targeting: bool,
    pub is_building: bool,
    pub is_crafting: bool,
    pub is_menu_open: bool,
    pub has_talk_camera: bool,
    pub is_crowded: bool,
}

impl Original {
    /// Puts the people of a street into the game.
    pub fn new(stage: &mut Stage, people: Street<'static>, teller: usize) -> Self {
        let tables = TABLES.with(|tables| *tables);
        table::fill(tables);
        let [lists, menu, menus, caster, vats] = [0x400, 0x100, 0x400, 0x100, 0x100].map(zeros);
        let player = stage.player.address;
        let singletons = [
            (PLAYER[0], player),
            (PLAYER[1], player),
            (LISTS, lists),
            (MENU, menu),
            (MENUS, menus),
            (TELLER, teller),
            (VIEW_CASTER, caster),
            (VATS, vats),
            (IS_CROWDED, 0),
        ];
        let originals = SEARCHES.map(read);
        let functions: Functions =
            functions().into_iter().chain(IGNORED.iter().map(|address| (*address, nothing as Function))).collect();
        let replaced = Replaced::new(&mut stage.game, &functions, &singletons);
        STARTS.set([originals, SEARCHES.map(read)]);
        write(NO_HANDLE, 0u32);
        write(PLAYER_HANDLE, 1u32);
        for (address, value) in TICKETS {
            write(address, value);
        }
        // Whoever looks for a chat would ask to be told of its end.
        write(0x1_4379_4e30, true);
        let usual = table::values();
        for (place, value) in [0xe8, 0xf0].into_iter().zip([2.0f32, 9.0]) {
            write(read::<usize>(usual + place) + 0x184, value);
        }
        let bodies =
            (0..CROWD).map(|who| make_body(&stage.game, who, if who == 0 { player } else { zeros(0x1000) }, tables));
        let bodies = bodies.collect();
        BODIES.set(bodies);
        STREET.set(Some(people));
        Self { lists, menu, _replaced: replaced }
    }

    /// Shows the game what has changed about the people, and what this frame is like.
    pub fn show(&self, stage: &mut Stage, frame: &Frame) {
        for who in 0..CROWD {
            let (scene, opening) = asks(who, |it| (it.person.scene, it.person.opening));
            let it = body(who);
            write(it.scene + 0x28, u32::from(scene.is_some_and(|scene| scene.is_paused)) << 2);
            write(it.opening + 0x30, stage.game_forms.address(&stage.game, opening));
            show(who);
        }
        write(SECONDS, frame.seconds);
        write(IS_CROWDED, u32::from(frame.is_crowded));
        write(self.menu + 0x4c, frame.is_menu_open);
        write(self.menu + 0x14, handle(street(|street| street.speaker)));
        let player = body(0).actor;
        write(player + 0xe00, if frame.has_talk_camera { 0x40u8 } else { 0 });
        write(read::<usize>(VATS) + 0x40, u32::from(frame.is_targeting));
        OPEN_MENUS.set([frame.is_targeting, frame.is_building, frame.is_crafting]);
    }

    /// Says at what the player looks, and who is near them.
    pub fn show_surroundings(&self, aimed_at: Option<usize>, near: &[(usize, f32)]) {
        AIMED_AT.set(aimed_at);
        write(NEARBY[0], 0u32);
        write(NEARBY[1], near.len() as u32);
        for (place, (who, distance_squared)) in near.iter().enumerate() {
            write(NEARBY[2] + 8 * place, handle(Some(*who)));
            write(NEARBY[2] + 8 * place + 4, *distance_squared);
        }
    }

    /// Who is in one of the lists of `ProcessLists`, which begins at this place.
    fn list(&self, place: usize) -> Vec<usize> {
        let mut node = self.lists + place;
        let mut members = Vec::new();
        while node != 0 {
            members.extend(whose(read(node)));
            node = read(node + 8);
        }
        members
    }

    /// Who waits to say something, and who waits to look for a partner, the next one first.
    pub fn waiting(&self) -> [Vec<usize>; 2] {
        [self.list(0x190), self.list(0x1a0)]
    }

    /// Everybody whom the game looks at most closely.
    pub fn set_crowd(&self, crowd: &[usize]) {
        let handles: Vec<u32> = crowd.iter().map(|&who| handle(Some(who))).collect();
        write(self.lists + 0x50, handles.len() as u32);
        write(self.lists + 0x40, handles.leak().as_ptr());
    }

    /// Since when somebody has said something to nobody in particular, and whether and since when one greets the player.
    pub fn moods(&self) -> [Option<f32>; 2] {
        let it = body(0);
        let chatter = read::<u8>(it.actor + 0xe02) & 1 != 0;
        let greeting = read::<u8>(it.actor + 0xdfd) & 0x10 != 0;
        [chatter.then(|| read(it.near + 0x36c)), greeting.then(|| read(it.actor + 0xb94))]
    }

    /// Seconds until something is said about the player again.
    pub fn pause(&self) -> f32 {
        read(self.lists + 0x200)
    }

    /// What the game remembers of somebody, as we have it.
    pub fn talk(&self, who: usize) -> Talk {
        let it = body(who);
        let near = it.near;
        let key = |handle: u32| whose(handle).map(|who| street(|street| street.keys[who]));
        let answer = |place: usize| link_of::<Answer>(read(near + place));
        let chatter: f32 = read(near + 0x36c);
        let spoken: usize = read(near + 0x78);
        let count: u32 = read(near + 0x88);
        let topic: u32 = read(near + 0x340);
        let chat: u32 = read(near + 0x388);
        let more: u32 = read(it.actor + 0x440);
        Talk {
            with: key(read(it.actor + 0x37c)),
            chats: read::<u32>(it.actor + 0x43c) & 0x10 != 0,
            greets_player: more & 1 != 0,
            is_sent_to_player: read::<u32>(it.actor + 0x2d0) & 0x1000 != 0,
            near: Some(Near {
                // The player has the time since somebody said something there.
                until_chatter: Some(chatter).filter(|&seconds| seconds != f32::MAX && who != 0),
                until_search: read(near + 0x384),
                until_forgotten: read(near + 0x370),
                spoken_to: (0..count as usize).filter_map(|place| key(read(spoken + 4 * place))).collect(),
                chat: (chat != u32::MAX).then_some(Chat(chat)),
                partner: key(read(near + 0x440)),
                has_begun: read(near + 0x591),
                sent_to: key(read(near + 0x568)),
                until_greeting: read(near + 0x3dc),
                last_greeting: answer(0x400),
                next_greeting: answer(0x408),
                has_ticket: read(near + 0x598),
                is_with_player: read(near + 0x574),
                minds_player: read(near + 0x3f8),
                intent: read::<bool>(near + 0x583).then(|| Intent {
                    is_forced: read(near + 0x582),
                    greeting: (topic != 0).then(|| Link::new(FormId(topic))),
                }),
                has_cried_out: read(near + 0x58a),
            }),
        }
    }
}

fn make_body(game: &Game, who: usize, actor: usize, tables: [usize; 6]) -> Body {
    let it = Body {
        actor,
        process: zeros(0x100),
        near: zeros(0x600),
        cell: zeros(0x100),
        base: zeros(0x200),
        race: zeros(0x800),
        extra: zeros(0x100),
        packages: [zeros(0x100), zeros(0x100)],
        scene: zeros(0x100),
        opening: zeros(0x100),
        area: zeros(0x100),
        fight: zeros(0x200),
        mover: zeros(0x200),
        seat: zeros(0x200),
    };
    // SAFETY: the signature is that of the constructor of `HighProcessData`.
    unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_40e6_90c0)(it.near) };
    // The player stays the same from street to street.
    for place in [0x2d0, 0x37c, 0x43c, 0x440, 0xb94, 0xdfc, 0xe00] {
        write(actor + place, 0u32);
    }
    write(actor, tables[0]);
    write(actor + 0x1a, 0x41u8);
    write(actor + 0x14, 0xff00_0000 + who as u32);
    write(actor + 0x20, tables[4]);
    write(actor + 0x28, (who as u32 + 1) << 11 | 0x200);
    write(actor + 0x58, tables[2]);
    write(actor + 0xe0, it.base);
    write(actor + 0x100, it.extra);
    write(actor + 0x128, tables[1]);
    write(actor + 0x300, it.process);
    write(actor + 0x328, it.fight);
    write(actor + 0x418, it.race);
    write(it.process + 0x10, it.near);
    write(it.area, tables[3]);
    write(it.seat + 0x28, 0x200u32);
    write(it.seat + 0xe0, who + 1);
    write(it.mover + 0x8, 0x100u32);
    write(HANDLES + 0x10 * (who + 1), who as u32 + 1 | IS_USED);
    write(HANDLES + 0x10 * (who + 1) + 0x8, actor + 0x20);
    it
}

/// Writes what the street says of somebody to where the game looks without asking.
fn show(who: usize) {
    let it = body(who);
    street(|street| {
        let person = &street.crowd[who].person;
        write(it.actor + 0x10, if person.is_gone { 0x800u32 } else { 0 });
        write(it.actor + 0xb8, if person.is_indoors.is_some() { it.cell } else { 0 });
        write(it.cell + 0x40, u16::from(person.is_indoors == Some(true)));
        write(it.actor + 0xd0, person.position.to_array());
        let life = if person.life == LifeState::Unconscious { 3u32 } else { 0 };
        write(it.actor + 0x130, life << 17);
        let is_changing = person.seat.is_some_and(|seat| seat.is_changing);
        write(it.actor + 0x134, if is_changing { 1u32 << 18 } else { 0 });
        let flags: u32 = read::<u32>(it.actor + 0x2d0) & 0x1000;
        let own = u32::from(person.is_companion) << 26 | u32::from(person.is_guard) << 30;
        write(it.actor + 0x2d0, flags | own);
        write(it.actor + 0x310, 1usize);
        write(it.actor + 0x318, it.mover);
        let more: u32 = read::<u32>(it.actor + 0x43c) & 0x10;
        let own = u32::from(person.can_speak) << 13 | u32::from(person.is_trespassing) << 12;
        write(it.actor + 0x43c, more | own);
        write(it.actor + 0x489, if person.has_subtitle { 3u8 } else { 0 });
        write(it.base + 0x70, u32::from(person.is_taciturn) << 23);
        write(it.race + 0x1a0, if person.race_speaks { RACE_SPEAKS } else { 0 });
        write(it.race + 0x1d8, if person.speaks_in_combat { SPEAKS_IN_COMBAT } else { 0 });
        for (place, kind) in it.packages.iter().zip([person.package, person.interruption]) {
            write(place + 0x24, kind.map_or(0, Kind::number));
        }
        write(it.process + 0x20, person.package.map_or(0, |_| it.packages[0]));
        write(it.process + 0xbc, u32::from(person.is_after_player));
        write(it.near + 0x70, street.crowd[who].area.map_or(0, |_| it.area));
        write(it.near + 0x570, person.has_line);
        write(it.near + 0x575, person.is_in_command_mode);
    });
}

/// What was written down since the last time.
pub fn take_notes() -> Vec<Note> {
    street(|street| std::mem::take(&mut street.notes))
}

/// The answers that a scene of the owner follows, which the game has to know by their addresses.
pub fn link_scenes(stage: &mut Stage, forms: &f4_forms::Forms) {
    type Get = unsafe extern "win64" fn(usize) -> usize;
    type Set = unsafe extern "win64" fn(usize, usize);

    for answer in &forms.answers {
        let Some(form) = stage.game_forms.get(Some(Link::<Answer>::new(answer.id))) else { continue };
        // SAFETY: the signatures are those of `TESTopicInfo::GetScene` and `SetScene`, and the places those of a scene.
        unsafe {
            if stage.game.function::<Get>(0x1_4062_2620)(form.address) == 0 {
                continue;
            }
            let scene = answer.data.scene.and_then(|scene| forms.get(scene));
            let address = stage.game_forms.address(&stage.game, answer.data.scene);
            stage.game.function::<Set>(0x1_4062_2780)(form.address, address);
            let Some(scene) = scene else { continue };
            let template = stage.game_forms.address(&stage.game, scene.data.template);
            write(address + 0xb0, template);
            write(address + 0xb8, scene.data.flags);
            if let Some(other) = scene.data.template.and_then(|template| forms.get(template)) {
                write(template + 0xb8, other.data.flags);
            }
        }
    }
}
