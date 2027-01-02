//! The same street in the game's memory. Who may talk, when and with whom, and what is said is the game's own code. What
//! it asks of bodies, fights, packages and menus is answered by the street, and what it does to them is written down.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::c_void,
};

use f4_ai::{
    conversation::{
        Chat, Deed, Intent, Near, Rest, Subject, Talk,
        meeting::{Invitation, Meeting, Step},
        parts::Ties,
        remarks::PlayerAction,
    },
    packages::rules::{
        flags::{Behavior, Flags, Manner, Speed},
        kind::Kind,
    },
};
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, answer::Answer, dialogue::Topic, scene::Scene};
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};

use crate::{
    parts::{self, Case},
    stage::Stage,
    street::{CROWD, Note, Street},
    with_player::{LOOKS_AHEAD, LOST, Moment},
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
/// The name of the step in which somebody talks, and a mark for the end of a list.
const NAME_OF_TALK: usize = 0x1_45a0_30c0;
const NO_MORE: usize = 1;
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
    /// How near they come to the target of their package.
    reach: usize,
    seat: usize,
    model: usize,
}

thread_local! {
    static STREET: RefCell<Option<Street<'static>>> = const { RefCell::new(None) };
    static BODIES: RefCell<Vec<Body>> = const { RefCell::new(Vec::new()) };
    /// The starts of the two functions that look for what somebody says, and those of our stand-ins.
    static STARTS: Cell<[[[u8; START]; 2]; 2]> = const { Cell::new([[[0; START]; 2]; 2]) };
    static AIMED_AT: Cell<Option<usize>> = const { Cell::new(None) };
    static OPEN_MENUS: Cell<[bool; 5]> = const { Cell::new([false; 5]) };
    /// Where somebody is about to be sent, and how near.
    static SENDING: Cell<(u32, f32)> = const { Cell::new((0, 0.0)) };
    /// What came of a turn in a package of an older kind.
    static STEP: Cell<Step> = const { Cell::new(Step::GoesOn) };
    /// Two places, and what a step is told.
    static PLACES: Cell<[usize; 2]> = const { Cell::new([0; 2]) };
    /// Where the topics are, by their numbers.
    static TOPICS: RefCell<BTreeMap<u32, usize>> = const { RefCell::new(BTreeMap::new()) };
    /// The step that sends somebody to the player, and the topic of their package.
    static SENT: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    /// The numbers of forms in the save that is written or read.
    pub static NUMBERS: RefCell<FormNumbers> = RefCell::new(FormNumbers::default());
    /// What a script has said of whether somebody talks with the player, if it has.
    static OWN_SPEECH: Cell<usize> = const { Cell::new(0) };
    /// How deep the player is in water, as a part of their height.
    static DEPTH: Cell<f32> = const { Cell::new(0.0) };
    /// What is lent for a turn, and how much of it is in use.
    static LENT: (usize, Cell<usize>) = (zeros((1 << 20) + 0x1000), Cell::new(0));
    static AUDIO: usize = zeros(0x300);
    /// What holds for somebody who joins or leaves a scene, the one that they join, and where the game put them.
    static CASE: Cell<Case> = Cell::new(Case::default());
    static NEW_SCENE: usize = zeros(0x100);
    static PARTING: Cell<usize> = const { Cell::new(0) };
    static JOINED: Cell<Option<Option<Link<Scene>>>> = const { Cell::new(None) };
    static ORDERS: Cell<Orders> = const { Cell::new(Orders { inputs: [0; 5], listener: None }) };
    /// What makes the steps of packages by their names. It only knows how somebody talks.
    static MAKERS: usize = makers();
    static TABLES: [usize; 8] = std::array::from_fn(|_| zeros(0x1000));
}

/// What the step `Say` is told: the addresses of its inputs, and who the second one means.
#[derive(Clone, Copy, Debug)]
pub struct Orders {
    inputs: [usize; 5],
    listener: Option<usize>,
}

/// Writes the number of a form into a save.
fn save_id(buffer: usize, id: u32) {
    let bytes = NUMBERS.with_borrow_mut(|numbers| {
        let mut writer = Writer::new(numbers);
        writer.form(FormId(id));
        writer.finish()
    });
    let (data, length): (usize, u32) = (read(buffer + 0x8), read(buffer + 0x14));
    write(data + length as usize, <[u8; 3]>::try_from(bytes).unwrap());
    write(buffer + 0x14, length + 3);
}

/// Reads the number of a form from a save.
fn load_id(buffer: usize) -> u32 {
    let (data, place): (usize, u32) = (read(buffer + 0x8), read(buffer + 0x24));
    let bytes: [u8; 3] = read(data + place as usize);
    write(buffer + 0x24, place + 3);
    NUMBERS.with_borrow(|numbers| Reader::new(&bytes, numbers, 68).form().unwrap().0)
}

fn handle_of_id(id: u32) -> u32 {
    handle(id.checked_sub(FIRST).map(|who| who as usize))
}

/// A table with one name, and what makes the step with it.
fn makers() -> usize {
    extern "win64" fn new_talk(_: usize) -> usize {
        let step = zeros(0x20);
        // SAFETY: the signature is that of the constructor of `BGSProcedureDialogueExecState`, and the memory is as large.
        unsafe {
            let begin: extern "win64" fn(usize) -> usize = std::mem::transmute(0x1_406b_8510_usize);
            begin(step)
        }
    }

    let [table, entry, maker, functions] = [0x1828, 0x18, 0x8, 0x10].map(zeros);
    // There is room for one, and this is behind the last one.
    write(table + 0xc, 1);
    write(table + 0x18, NO_MORE);
    write(table + 0x1820, entry);
    write(entry, read::<usize>(NAME_OF_TALK));
    write(entry + 0x8, maker);
    write(entry + 0x10, NO_MORE);
    write(maker, functions);
    write(functions + 0x8, new_talk as Function);
    table
}

/// Sets or clears bits.
pub fn set_bits<T: Copy + std::ops::Not<Output = T> + std::ops::BitAnd<Output = T> + std::ops::BitOr<Output = T>>(
    at: usize,
    bits: T,
    is_on: bool,
) {
    let before: T = read(at);
    write(at, if is_on { before | bits } else { before & !bits });
}

/// Memory with zeros, which only the game can free.
pub fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// The same for one turn. Later turns use it again, so that a long run does not need more and more.
pub fn lend(size: usize) -> usize {
    const ALL: usize = 1 << 20;

    LENT.with(|(all, used)| {
        let begin = if used.get() + size > ALL { 0 } else { used.get() };
        used.set(begin + size.next_multiple_of(16));
        // SAFETY: this is within what `all` has, and nothing looks at it any more.
        unsafe { ((all + begin) as *mut u8).write_bytes(0, size) };
        all + begin
    })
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
pub fn occasion(number: u32) -> Tag {
    const TABLE: usize = 0x1_4371_6438;
    Tag(read(TABLE + 40 * number as usize + 4))
}

stand_ins! { functions:
    // Who is who.
    0x1_4002_29c0 create_handle(to: &mut u32, whose: usize) -> *const u32 { *to = handle((whose != 0).then(|| actor(whose))); to }
    0x1_4041_1410 handle_of(whose: usize, to: &mut u32) -> *const u32 { *to = handle((whose != 0).then(|| actor(whose))); to }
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
        running_of(who)
    }
    0x1_40d9_c270 is_interrupted(who: usize) -> bool { asks(actor(who), |it| it.person.interruption.is_some()) }
    0x1_40da_8e60 package(who: usize) -> usize {
        running_of(actor(who))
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
        let listening = (listener != 0).then(|| actor(listener));
        street(|street| street.notes.push(Note::Asks(subject, actor(speaker), listening)));
        find(|search, _| search(teller, kind, number, speaker, listener, a, b, c))
    }
    0x1_4015_2c90 topic_of(number: u32) -> usize { TOPICS.with_borrow(|topics| topics.get(&number).copied().unwrap_or(0)) }
    0x1_4061_a820 choose(
        topic: usize, refuses: usize, speaker: usize, listener: usize, a: bool, b: usize, c: usize, d: usize
    ) -> usize {
        let subject = Subject::Topic(link_of(topic).unwrap_or_else(|| stop("no topic")));
        let listening = (listener != 0).then(|| actor(listener));
        street(|street| street.notes.push(Note::Asks(subject, actor(speaker), listening)));
        find(|_, choose| choose(topic, refuses, speaker, listener, a, b, c, d))
    }
    0x1_40db_9040 is_activated(who: usize) -> bool { read(body(actor(who)).near + 0x593) }
    0x1_40e2_aaa0 say(
        _: usize, who: usize, _: usize, answer: usize, shows_subtitle: bool, _: bool, _: bool, is_order: bool
    ) -> bool {
        let who = actor(who);
        if answer == 0 {
            did(who, Deed::GoOnSpeaking);
            return true;
        }
        let link = link_of(answer).unwrap_or_else(|| stop("no answer"));
        if is_order {
            did(who, Deed::SayByOrder { answer: link, shows_subtitle });
            return speaks(who, answer);
        }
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

    // Talks with the player.
    0x1_40ca_41c0 find_middle(_: usize) { street(|street| street.notes.push(Note::FindsMiddle)); }
    0x1_41ac_9a70 audio() -> usize { AUDIO.with(|audio| *audio) }
    0x1_40ca_3110 speaker(_: usize) -> usize {
        street(|street| street.speaker).map_or(0, |who| body(who).actor)
    }
    0x1_4058_f6f0 offer_choice(scene: usize) -> bool {
        let looks_ahead = read::<u32>(scene + 0xb8) & LOOKS_AHEAD != 0;
        street(|street| {
            street.notes.push(Note::Offers(link_of(scene).unwrap_or_else(|| stop("no scene")), looks_ahead));
            street.moment.has_choice
        })
    }
    0x1_40ca_2d00 allow_skipping(_: usize, is_on: bool) {
        if !is_on { stop("the player can no longer go on"); }
        street(|street| street.notes.push(Note::AllowsSkipping));
    }
    0x1_402c_9910 distance_of(_: usize) -> f32 { street(|street| street.moment.distance) }
    0x1_4040_f5b0 distance_to_point(who: usize, point: &[f32; 3]) -> f32 {
        if actor(who) != 0 || *point != MIDDLE { stop("another distance"); }
        street(|street| street.moment.to_middle)
    }
    0x1_4124_e7f0 is_camera(_: usize, state: u32) -> bool {
        if state != 0xc { stop("another camera"); }
        street(|street| street.moment.listening.is_in_camera)
    }
    0x1_4058_ed90 walk_away(scene: usize, is_on: bool) {
        if !is_on { stop("the player comes back"); }
        let link = link_of(scene).unwrap_or_else(|| stop("no scene"));
        let is_lost = street(|street| {
            street.walks_away(link);
            street.lost.contains(&link)
        });
        for who in 0..CROWD {
            if asks(who, |it| it.person.scene.is_some_and(|scene| scene.scene == link)) {
                let at = body(who).scene + 0x28;
                let flags: u32 = read(at);
                write(at, if is_lost { flags | LOST } else { flags & !LOST });
            }
        }
    }
    0x1_40ca_3f50 end_talk(_: usize, who: usize, scene: usize, _: bool) {
        let who = actor(who);
        street(|street| street.notes.push(Note::EndsTalk(who, link_of(scene))));
    }
    0x1_40e3_a9c0 say_waiting(_: usize, who: usize) { did(actor(who), Deed::SayWaitingLine); }
    0x1_40d9_3bf0 listen(who: usize, _: usize) { did(actor(who), Deed::Listen); }
    // Joining scenes and leaving them.
    0x1_4058_c9e0 says_of(_: usize, _: usize, flag: u32) -> bool {
        let part = CASE.get().part;
        match flag {
            1 => part.is_optional,
            2 => part.follows_only_scene,
            3 => part.cannot_be_commanded,
            _ => stop("another flag of a part"),
        }
    }
    0x1_4043_8460 tell_scripts(who: &usize) { did(actor(*who), Deed::TellTalkWithPlayer); }
    0x1_40df_f300 ignores_combat(_: usize) -> bool { CASE.get().ignores_combat }
    0x1_4058_d890 disturb_new(scene: usize, who: usize, number: u32, is_over: bool) {
        let who = actor(who);
        if scene == new_scene() {
            let scene = link_of(scene).unwrap_or_else(|| stop("no scene"));
            let by = parts::outside(number).unwrap_or_else(|| stop("another disturbance"));
            did(who, Deed::DisturbNewScene { scene, by });
        } else {
            if number != 2 { stop("another disturbance"); }
            did(who, Deed::DisturbScene { is_over });
        }
    }
    0x1_4008_faa0 note_scene(_: usize, scene: usize) { JOINED.set(Some(link_of(scene))); }
    0x1_40e4_5440 forget_usual(_: usize, who: usize) { did(actor(who), Deed::ForgetUsualTarget); }
    0x1_40e3_b0f0 is_held_by_command(_: usize, _: usize) -> bool { CASE.get().is_commanded }
    0x1_40ea_d9f0 is_moved_by_game(_: usize) -> bool { CASE.get().is_moved_by_game }
    0x1_40d1_dae0 hour(_: usize) -> f32 { 12.0 }
    0x1_40e2_91d0 hurry(process: usize, hour: f32, _: bool) {
        if hour != 11.0 { stop("another hour"); }
        // The flags say that it is wanted, but not at once.
        if read::<u32>(body(thinker(process)).actor + 0x2d0) >> 16 & 3 != 1 { stop("no package is wanted"); }
        did(thinker(process), Deed::LookForPackageSoon);
    }
    0x1_40e3_bfe0 recheck(process: usize, seconds: f32) {
        if seconds != 0.0 { stop("another time"); }
        did(thinker(process), Deed::RecheckPackage);
    }
    0x1_4071_7db0 set_from_scene(package: usize, is_on: bool) {
        if is_on { stop("a package from a scene"); }
        let who = PARTING.get();
        if package != body(street(|street| street.shared[who])).packages[0] { stop("another package"); }
        did(who, Deed::ReleasePackage);
    }
    // Saves.
    0x1_4071_d990 save_package(_: usize, _: usize) {}
    0x1_4071_dab0 load_package(_: usize, _: usize) {}
    0x1_40d0_9aa0 save_form(buffer: usize, form: usize, _: u32) {
        save_id(buffer, if form == 0 { 0 } else { read(form + 0x14) });
    }
    0x1_40d0_9a20 save_form_id(buffer: usize, id: u32, _: u32) { save_id(buffer, id); }
    0x1_40d0_6bc0 load_form(buffer: usize, to: &mut u32) -> bool { *to = load_id(buffer); true }
    0x1_4001_de60 load_actor(buffer: usize, to: &mut u32) -> bool { *to = handle_of_id(load_id(buffer)); true }
    0x1_4000_9f10 load_reference(buffer: usize, to: &mut u32) -> bool { *to = handle_of_id(load_id(buffer)); true }
    // The package that sends somebody to the player.
    0x1_40e7_2d30 running_step(_: usize) -> usize { 0 }
    0x1_4009_5f60 own_speech(_: usize) -> usize { OWN_SPEECH.get() }
    0x1_40d8_6f30 depth(who: usize, _: usize, _: usize, _: usize) -> f32 {
        if actor(who) != 0 { stop("the depth of another one"); }
        DEPTH.get()
    }
    0x1_4009_3c70 step_of(_: usize) -> usize { SENT.get().0 }
    0x1_40d7_f780 package_for_every_day(_: usize) -> usize { 1 }
    0x1_4071_8000 topic_of_package(_: usize) -> usize { SENT.get().1 }

    // Meetings.
    0x1_40e7_2c50 drop_interruption(_: usize, who: usize) { did(actor(who), Deed::DropInterruption); }
    0x1_4047_c180 release_marker(_: usize, _: u32, who: usize, _: bool, _: bool) {
        did(actor(who), Deed::ReleaseMarker);
    }
    0x1_40e4_51f0 glance(_: usize, who: usize, target: usize) {
        let target = (target != 0).then(|| actor(target));
        let deed = Deed::Glance(target.map(|target| street(|street| street.keys[target])));
        did(actor(who), deed);
    }
    0x1_40e2_bcb0 resume(_: usize, who: usize) { did(actor(who), Deed::ResumePackage); }
    0x1_40e3_58c0 end_gesture(_: usize, who: usize, _: bool, _: bool) { did(actor(who), Deed::EndGesture); }
    0x1_40e3_c2b0 rest_lips(_: usize, who: usize) { did(actor(who), Deed::RestLips); }
    0x1_40d7_f840 routine(who: usize) -> usize {
        let who = actor(who);
        asks(who, |it| if it.has_routine { body(who).packages[0] } else { 0 })
    }
    0x1_4071_7de0 give_up_on(package: usize, target: usize, _: bool) {
        let who = who_has(package, |body| body.packages[0]);
        street(|street| street.notes.push(Note::GivesUp(who, actor(target))));
    }
    0x1_40e2_a800 next_part(_: usize, _: usize, _: u32) { STEP.set(Step::IsDone); }
    0x1_40e2_ad80 travel(_: usize, _: usize) { STEP.set(Step::Travels); }
    0x1_40d8_9cd0 can_turn(who: usize) -> bool { asks(actor(who), |it| it.person.can_turn) }
    0x1_4040_99d0 is_headless(who: usize, _: u32) -> bool { !asks(actor(who), |it| it.person.has_head) }
    0x1_4071_e7e0 radius(_: usize, _: usize, _: bool) -> f32 { RADIUS }
    0x1_40d8_92e0 end_interruption(who: usize, _: bool) { did(actor(who), Deed::EndInterruption); }
    0x1_40d8_16d0 wait_to_talk(who: usize) { did(actor(who), Deed::WaitToTalk); }

    // Ways.
    0x1_40da_dfb0 mover(who: usize) -> usize { body(actor(who)).mover }
    0x1_40da_e8e0 current_way(_: usize, request: usize) -> usize { request }
    0x1_40f2_0d70 is_mover_busy(mover: usize) -> bool { asks(who_has(mover, |body| body.mover), |it| it.way.is_walking) }
    0x1_40f1_f820 forget_way(mover: usize) { did(who_has(mover, |body| body.mover), Deed::ForgetWay); }
    0x1_40da_f800 is_walking(who: usize) -> bool { asks(actor(who), |it| it.way.is_walking) }
    0x1_40da_f7c0 has_arrived(who: usize) -> bool { asks(actor(who), |it| it.way.has_arrived) }
    0x1_40da_f860 has_failed(who: usize) -> bool { asks(actor(who), |it| it.way.has_failed) }
    0x1_40db_03e0 goal(who: usize, to: &mut [f32; 3]) -> bool {
        *to = asks(actor(who), |it| it.way.goal.to_array());
        true
    }
    0x1_40d7_04e0 position(who: usize) -> usize { who + 0xd0 }
    0x1_40e4_6390 knowledge(_: usize, who: usize, other: usize) -> usize {
        if looks(who, other, 3, true) { 2 } else { 1 }
    }
    0x1_40f5_d620 what_is_known(knowledge: usize, _: u32) -> usize {
        // Whether they see each other is one of its flags.
        let known = zeros(0x60);
        write(known + 0x50, if knowledge == 2 { 8u32 } else { 0 });
        known
    }
    0x1_4000_30d0 allocate(size: usize) -> usize {
        let request = zeros(size);
        write(request, TABLES.with(|tables| tables[4]));
        request
    }
    0x1_4077_b570 make_request(request: usize) -> usize { request }
    0x1_424c_1f50 make_other_request(request: usize) -> usize { request }
    0x1_4076_8570 goal_at_somebody(_: usize, to: &mut u32, who: usize) -> usize { *to = actor(who) as u32; 0 }
    0x1_4076_8860 goal_at_place(_: usize, to: &mut u32, place: &u32, _: usize, _: usize) -> usize { *to = *place; 0 }
    0x1_40da_ef70 build_request(_: usize, _: usize, goal: &u32, radius: f32) { SENDING.set((*goal, radius)); }
    0x1_40da_e310 set_out(who: usize, _: usize) -> bool {
        let (goal, distance) = SENDING.get();
        let who = actor(who);
        let note = match goal.checked_sub(SEATS) {
            Some(place) => Note::GoesInto(who, place as usize),
            None => Note::Goes(who, goal as usize, distance),
        };
        street(|street| street.notes.push(note));
        true
    }
    0x1_40da_e490 go_straight(who: usize, other: usize, distance: f32, _: usize) -> bool {
        street(|street| street.notes.push(Note::Goes(actor(who), actor(other), distance)));
        true
    }
    0x1_406a_2e00 can_search(_: usize) -> bool { street(|street| street.can_search) }
    0x1_40da_e940 turn(who: usize, position: &[f32; 3], _: f32) -> bool {
        let target = (position[0] / 1000.0) as usize;
        let deed = Deed::TurnTo(street(|street| street.keys[target]));
        did(actor(who), deed);
        true
    }
    0x1_40db_9930 turns_to_target(who: usize) -> bool { asks(actor(who), |it| it.person.turns_to_target) }

    // Steps.
    0x1_40d7_3f50 is_ghost(who: usize) -> bool { asks(actor(who), |it| it.person.is_ghost) }
    0x1_406c_9360 is_visible(model: usize) -> bool { asks(who_has(model, |body| body.model), |it| it.person.is_visible) }
    0x1_40d5_9b70 greet(_: usize, who: usize, answer: usize) {
        // The game does it at once if it is on its main thread.
        // SAFETY: the signature is that of `Actor::StartGreetingPlayer`.
        unsafe {
            let greet: extern "win64" fn(usize, usize, bool) -> bool = std::mem::transmute(0x1_40d7_e0e0_usize);
            greet(who, answer, false);
        }
    }
    0x1_4009_4050 topic_to_say(extra: usize) -> usize {
        asks(who_has(extra, |body| body.extra), |it| usize::from(it.person.has_order_to_speak))
    }
    0x1_406b_f130 makers_of_steps() -> usize { MAKERS.with(|makers| *makers) }
    0x1_406c_09e0 input(_: usize, number: u32, _: usize) -> usize { ORDERS.get().inputs[number as usize] }
    0x1_40e3_9fa0 forget_line(process: usize) { did(thinker(process), Deed::ForgetLine); }
    0x1_40e4_5500 forget_scripted(_: usize, who: usize) { did(actor(who), Deed::ForgetScriptedTarget); }
    0x1_40e4_5250 look_at(_: usize, who: usize, target: usize) {
        let target = actor(target);
        let deed = Deed::LookAt(street(|street| street.keys[target]));
        did(actor(who), deed);
    }
    0x1_40e9_9520 is_player_resting(_: usize) -> bool { OPEN_MENUS.get()[3] }
    0x1_40d7_1fa0 is_essential(who: usize, _: bool) -> bool { asks(actor(who), |it| it.person.is_essential) }
    0x1_4061_a310 say_silently(_: usize, _: usize, who: usize, _: usize, answer: usize, _: usize, _: usize) -> bool {
        did(actor(who), Deed::SaySilently(link_of(answer).unwrap_or_else(|| stop("nothing to say"))));
        true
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
const IGNORED: [usize; 17] = [
    0x1_4040_eff0,
    0x1_4043_47b0,
    0x1_4038_ad70,
    0x1_40e3_5d50,
    0x1_40e3_5510,
    0x1_40e2_9120,
    0x1_40e2_bb90,
    0x1_40e9_a510,
    0x1_40e6_fe70,
    0x1_424c_28f0,
    0x1_4248_91c0,
    0x1_4009_4080,
    0x1_40ca_07d0,
    0x1_40ca_0ba0,
    0x1_40ca_0c40,
    0x1_40ca_0a90,
    0x1_40db_b370,
];

/// Where a package says how fast people are.
const SPEED: usize = 0x26;

/// The number of the player's reference here. The others come after it.
pub const FIRST: u32 = 0xff00_0000;

/// The middle of those who talk, which only has to be the same everywhere.
pub const MIDDLE: [f32; 3] = [11.0, 12.0, 13.0];

/// How near the first one of a meeting has to stay to the second.
pub const RADIUS: f32 = 170.0;

/// The handles of seats, and of whoever commands others.
const SEATS: u32 = 1000;

/// The package that somebody does now.
fn running_of(who: usize) -> usize {
    street(|street| {
        let person = &street.crowd[who].person;
        let own = person.package.map(|_| body(street.shared[who]).packages[0]);
        person.interruption.map(|_| body(who).packages[1]).or(own).unwrap_or(0)
    })
}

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
    extern "win64" fn be_with_player(who: usize, is_on: bool) {
        set_bits(who + 0x440, 8u32, is_on);
    }
    extern "win64" fn join(who: usize, scene: usize) {
        let who = actor(who);
        street(|street| street.joins(who, link_of(scene).unwrap_or_else(|| stop("no scene"))));
        // Each person has their own copy of the scene.
        write(body(who).scene, read::<[u8; 0x100]>(scene));
    }
    extern "win64" fn opening(who: usize) -> usize {
        let who = actor(who);
        asks(who, |it| it.person.opening.map_or(0, |_| body(who).opening))
    }
    extern "win64" fn stop_talking(who: usize, _: bool) {
        did(actor(who), Deed::StopTalking);
    }
    extern "win64" fn model(who: usize) -> usize {
        let who = actor(who);
        asks(who, |it| if it.person.has_model { body(who).model } else { 0 })
    }
    extern "win64" fn itself(model: usize) -> usize {
        model
    }
    extern "win64" fn is_dead(who: usize, for_good: bool) -> bool {
        asks(actor(who), |it| if for_good { it.person.life.is_dead_for_good() } else { it.person.life.is_dead() })
    }
    /// `Actor::PutCreatedPackage`.
    extern "win64" fn take_package(who: usize, package: usize, _: bool, _: bool, _: bool) {
        let who = actor(who);
        let key = |place: usize| {
            let who = whose(read(package + place)).unwrap_or_else(|| stop("a meeting of nobody"));
            street(|street| street.keys[who])
        };
        let meeting = Meeting { first: key(0xd0), second: key(0xd4), has_scene: read(package + 0xe4) };
        let is_known = BODIES.with_borrow(|bodies| bodies.iter().any(|body| body.packages.contains(&package)));
        let note = if is_known {
            Note::Joins(meeting)
        } else {
            // SAFETY: the signatures are those of `PackageLocation::GetRadius` and `PackageTarget::GetTargValue`.
            let (radii, distance) = unsafe {
                let radius: extern "win64" fn(usize) -> u32 = std::mem::transmute(0x1_4072_89b0_usize);
                let distance: extern "win64" fn(usize) -> i32 = std::mem::transmute(0x1_4072_95d0_usize);
                // The second place is in what only such packages have.
                let second = read::<usize>(package + 0x30) + 0x18;
                let radii = [package + 0x38, second].map(|place| radius(read(place)));
                (radii, distance(read(package + 0x40)))
            };
            let manner = Manner {
                flags: Flags::from_bits_retain(read(package + 0x20)),
                speed: Speed::from_number(read(package + SPEED)),
                behavior: Behavior::from_bits_retain(read(package + 0x28)),
            };
            Note::Invites(who, Invitation { meeting, manner, radii, distance })
        };
        street(|street| street.notes.push(note));
    }
    /// `TESPackage::IsActorAtLocation`.
    extern "win64" fn is_there(_: usize, who: usize, _: bool, _: f32, _: bool) -> bool {
        asks(actor(who), |it| it.places[2])
    }
    extern "win64" fn is_in_place(place: usize, who: usize) -> bool {
        let number = read::<u32>(place + 0x8) - SEATS;
        asks(actor(who), |it| it.places[number as usize])
    }
    extern "win64" fn place_position(place: usize) -> usize {
        place + 0x8
    }
    extern "win64" fn place_radius(_: usize) -> f32 {
        1.0
    }
    extern "win64" fn listener(_: usize, to: &mut u32, _: usize) -> *const u32 {
        *to = handle(ORDERS.get().listener);
        to
    }
    extern "win64" fn is_in_combat(who: usize) -> bool {
        asks(actor(who), |it| it.person.is_in_combat)
    }
    extern "win64" fn get_up(who: usize) {
        did(actor(who), Deed::GetUp);
    }
    extern "win64" fn is_feeding(_: usize) -> bool {
        OPEN_MENUS.get()[4]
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
        if which == read::<usize>(values() + 0x278) {
            return f32::from(u8::from(CASE.get().is_forbidden));
        }
        let number = usize::from(which == read::<usize>(values() + 0xf0));
        asks(actor(owner - 0x58), |it| it.person.own_chatter[number])
    }
    extern "win64" fn contains(area: usize, who: usize) -> bool {
        let who = actor(who);
        asks(who_has(area, |body| body.area), |it| it.area.is_some_and(|area| area >> who & 1 != 0))
    }
    extern "win64" fn unexpected() -> ! {
        eprintln!("a function of a table that no stand-in replaces");
        // The oracle says where the game was if it uses a bad address.
        read::<u8>(8);
        stop("")
    }

    /// The object with the records of all actor values.
    pub fn values() -> usize {
        // SAFETY: the signature is that of the function that gives it.
        unsafe { std::mem::transmute::<usize, extern "win64" fn() -> usize>(0x1_4006_b1f0)() }
    }

    pub fn fill([actor, state, owner, area, object, package, place, target]: [usize; 8]) {
        for table in [actor, state, owner, area, package, place, target] {
            for place in (0..0x1000).step_by(8) {
                write(table + place, unexpected as Function);
            }
        }
        let functions: [(usize, Function); 21] = [
            // A new package has not been done yet, which the one for a meeting says when it is made.
            (0x570, nothing as Function),
            (0x270, is_talking as Function),
            (0x2e0, scene as Function),
            (0x2e8, join as Function),
            (0x68, nothing as Function),
            (0x6f0, be_with_player as Function),
            (0x2f8, opening as Function),
            (0x308, stop_talking as Function),
            (0x460, model as Function),
            (0x600, is_dead as Function),
            (0x6f8, is_feeding as Function),
            (0x708, is_feeding as Function),
            (0x7c8, get_up as Function),
            (0x7f0, is_in_combat as Function),
            (0x290, 0x1_40d7_0ba0 as Function),
            (0x7a8, 0x1_40d9_4180 as Function),
            (0x7b0, 0x1_40d9_46a0 as Function),
            (0x7d0, take_package as Function),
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
        write(object, nothing as Function);
        write(object + 0x8, nothing as Function);
        write(object + 0x30, itself as Function);
        write(package + 0x250, is_there as Function);
        for (at, function) in [
            (0x28, is_in_place as Function),
            (0x38, place_position as Function),
            (0x40, nothing as Function),
            (0x48, nothing as Function),
            (0x58, place_radius as Function),
        ] {
            write(place + at, function);
        }
        write(target + 0x20, listener as Function);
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
    pub menu: usize,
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
    pub has_player_begun: bool,
    pub is_crowded: bool,
    pub is_resting: bool,
    pub is_feeding: bool,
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
            let opening = asks(who, |it| it.person.opening);
            let it = body(who);
            show_scene(stage, who);
            write(it.actor + 0x2d4, 0.0f32);
            write(it.opening + 0x30, stage.game_forms.address(&stage.game, opening));
            show(who);
        }
        write(SECONDS, frame.seconds);
        write(IS_CROWDED, u32::from(frame.is_crowded));
        write(self.menu + 0x4c, frame.is_menu_open);
        write(self.menu + 0x14, handle(street(|street| street.speaker)));
        let player = body(0).actor;
        write(player + 0xe00, if frame.has_player_begun { 0x40u8 } else { 0 });
        write(read::<usize>(VATS) + 0x40, u32::from(frame.is_targeting));
        OPEN_MENUS.set([frame.is_targeting, frame.is_building, frame.is_crafting, frame.is_resting, frame.is_feeding]);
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

    /// What the game has written about the scene of somebody: whether it waits and whether it ends, and whether they look
    /// around.
    pub fn scene(&self, who: usize, is_there: bool) -> (bool, bool, bool) {
        const ENDS: u32 = 1 << 20;

        let it = body(who);
        let flags: u32 = if is_there { read(it.scene + 0x28) } else { 0 };
        (flags & 4 != 0, flags & ENDS != 0, read::<f32>(it.actor + 0x2d4) == 1.0)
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
            ties: Ties {
                is_with_player: more & 8 != 0,
                follows_only_scene: more & 0x200 != 0,
                cannot_be_commanded: more & 0x2000 != 0,
            },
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

fn make_body(game: &Game, who: usize, actor: usize, tables: [usize; 8]) -> Body {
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
        reach: zeros(0x40),
        seat: zeros(0x200),
        model: zeros(0x200),
    };
    // SAFETY: the signature is that of the constructor of `HighProcessData`.
    unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_40e6_90c0)(it.near) };
    // The player stays the same from street to street.
    for place in [0x2d0, 0x37c, 0x43c, 0x440, 0xb94, 0xdfc, 0xe00] {
        write(actor + place, 0u32);
    }
    write(actor, tables[0]);
    write(actor + 0x1a, 0x41u8);
    write(actor + 0x14, FIRST + who as u32);
    write(actor + 0x20, tables[4]);
    write(it.model, tables[4]);
    write(it.model + 0x108, 1u64 << 14);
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
    write(HANDLES + 0x10 * (who + 1), (who as u32 + 1) | IS_USED);
    write(HANDLES + 0x10 * (who + 1) + 0x8, actor + 0x20);
    it
}

/// Shows the game the scene that somebody is in.
pub fn show_scene(stage: &mut Stage, who: usize) {
    let (it, scene) = (body(who), asks(who, |it| it.person.scene));
    let is_lost = scene.is_some_and(|scene| street(|street| street.lost.contains(&scene.scene)));
    let bits = scene.map_or(0, |scene| {
        u32::from(scene.is_paused) << 2 | u32::from(scene.is_chat) << 5 | if is_lost { LOST } else { 0 }
    });
    put_scene(stage, scene.map(|scene| scene.scene), it.scene);
    write(it.scene + 0xd8, street(|street| street.moment.width));
    write(it.scene + 0x28, bits);
}

/// Writes what a record says of a scene, and of those that it is made from.
fn put_scene(stage: &mut Stage, scene: Option<Link<Scene>>, place: usize) {
    let forms = street(|street| street.words.forms);
    let record = scene.and_then(|scene| forms.get(scene));
    write(place + 0x14, scene.map_or(0, |scene| scene.id.0));
    write(place + 0xb8, record.map_or(0, |record| record.data.flags));
    let (mut record, mut at) = (record, place);
    while let Some(scene) = record {
        let template = stage.game_forms.address(&stage.game, scene.data.template);
        write(at + 0xb0, template);
        record = scene.data.template.and_then(|template| forms.get(template));
        if let Some(other) = record {
            write(template + 0xb8, other.data.flags);
        }
        at = template;
    }
}

/// Writes what the street says of somebody to where the game looks without asking.
pub fn show(who: usize) {
    let it = body(who);
    street(|street| {
        let person = &street.crowd[who].person;
        write(it.actor + 0x10, if person.is_gone { 0x800u32 } else { 0 });
        write(it.actor + 0xb8, if person.is_indoors.is_some() { it.cell } else { 0 });
        write(it.cell + 0x40, u16::from(person.is_indoors == Some(true)));
        write(it.actor + 0xd0, person.position.to_array());
        write(it.actor + 0x130, u32::from(person.life.number()) << 17);
        let is_changing = person.seat.is_some_and(|seat| seat.is_changing);
        write(it.actor + 0x134, u32::from(is_changing) << 18 | if person.has_weapon_out { 3 << 1 } else { 0 });
        write(it.actor + 0x404, 0u32);
        let flags: u32 = read::<u32>(it.actor + 0x2d0) & 0x1000 | u32::from(person.scene.is_some()) << 3;
        let own = u32::from(person.is_companion) << 26 | u32::from(person.is_guard) << 30;
        write(it.actor + 0x2d0, flags | own);
        write(it.actor + 0x310, 1usize);
        write(it.actor + 0x318, it.mover);
        let more: u32 = read::<u32>(it.actor + 0x43c) & 0x11;
        let own = u32::from(person.can_speak) << 13 | u32::from(person.is_trespassing) << 12;
        write(it.actor + 0x43c, more | own);
        write(it.actor + 0x489, if person.has_subtitle { 3u8 } else { 0 });
        write(it.base + 0x70, u32::from(person.is_taciturn) << 23);
        write(it.race + 0x1a0, if person.race_speaks { RACE_SPEAKS } else { 0 });
        write(it.race + 0x1d8, if person.speaks_in_combat { SPEAKS_IN_COMBAT } else { 0 });
        write(it.reach + 0x10, street.crowd[who].reach.unwrap_or(0));
        let shared = body(street.shared[who]).packages[0];
        for (place, kind, number) in
            [(shared, person.package, street.shared[who]), (it.packages[1], person.interruption, who)]
        {
            let meeting = street.meetings[number];
            write(place, TABLES.with(|tables| tables[5]));
            let manner = street.crowd[who].manner();
            write(place + 0x20, manner.flags.bits());
            write(place + SPEED, manner.speed.map_or(0, |speed| speed as u8));
            write(place + 0x28, manner.behavior.bits());
            write(place + 0x24, kind.map_or(0, Kind::number));
            write(place + 0x40, if street.crowd[who].reach.is_some() { it.reach } else { 0 });
            write(place + 0xd0, handle(Some(street.who(meeting.first))));
            write(place + 0xd4, handle(Some(street.who(meeting.second))));
            write(place + 0xe4, meeting.has_scene);
        }
        write(it.process + 0x20, person.package.map_or(0, |_| shared));
        write(it.process + 0xbc, handle(street.crowd[who].target));
        write(it.process + 0xdf, person.attention as u8);
        write(it.near + 0x240, handle(person.faces.map(|key| street.who(key))));
        write(it.near + 0x70, street.crowd[who].area.map_or(0, |_| it.area));
        write(it.near + 0x570, person.has_line);
        write(it.near + 0x575, person.is_in_command_mode);
    });
}

/// What came of a turn since the last time.
pub fn take_step() -> Step {
    STEP.replace(Step::GoesOn)
}

/// Two places, as the game has areas.
pub fn places() -> [usize; 2] {
    if PLACES.get()[0] == 0 {
        PLACES.set([0, 1].map(|number| {
            let place = zeros(0x40);
            write(place, TABLES.with(|tables| tables[6]));
            write(place + 0x8, SEATS + number);
            place
        }));
    }
    PLACES.get()
}

/// Says what the step `Say` is told: what to say, to whom, and three things that can be left open.
pub fn set_orders(wanted: Option<[u32; 2]>, listener: Option<Option<usize>>, switches: [Option<bool>; 3]) {
    let input = |is_there: bool| if is_there { lend(0x40) } else { 0 };
    let topic = input(wanted.is_some());
    if let Some(wanted) = wanted {
        write(topic + 0x10, wanted);
    }
    // The second one is found by its second table.
    let target = input(listener.is_some());
    if listener.is_some() {
        write(target, TABLES.with(|tables| tables[7]));
    }
    let [waits, looks, shows] = switches.map(|switch| {
        let value = input(switch.is_some());
        if let Some(is_on) = switch {
            write(value + 0x8, u8::from(is_on) << 1);
        }
        value
    });
    let second = if target == 0 { 0 } else { target + 0x8 };
    ORDERS.set(Orders { inputs: [topic, second, waits, looks, shows], listener: listener.flatten() });
}

/// What was written down since the last time.
pub fn take_notes() -> Vec<Note> {
    street(|street| std::mem::take(&mut street.notes))
}

/// What the game is told of somebody who talks with the player. `wanted` is what the steps of their package have.
pub fn set_moment(moment: &Moment, wanted: Option<[u32; 2]>) {
    extern "win64" fn itself(step: usize) -> usize {
        step
    }
    extern "win64" fn choice(step: usize) -> usize {
        step + 0x10
    }

    AIMED_AT.set(moment.aims_at);
    AUDIO.with(|audio| write(audio + 0x20c, u32::from(moment.listening.hears_nothing) << 5));
    let step = wanted.map_or(0, |wanted| {
        let [step, table] = [lend(0x20), lend(0x20)];
        write(step, table);
        write(step + 0x10, wanted);
        write(table + 0x10, itself as Function);
        write(table + 0x18, choice as Function);
        step
    });
    let topic = moment.topic_of_package().map_or(0, |topic| TOPICS.with_borrow(|topics| topics[&topic.id.0]));
    SENT.set((step, topic));
}

pub fn set_own_speech(speaks: Option<bool>) {
    let data = lend(0x20);
    write(data + 0x18, speaks == Some(true));
    OWN_SPEECH.set(if speaks.is_some() { data } else { 0 });
}

pub fn set_depth(depth: f32) {
    DEPTH.set(depth);
}

/// What the game is told of somebody who joins a scene, or leaves theirs.
pub fn set_part(stage: &mut Stage, who: usize, case: &Case, scene: Option<Link<Scene>>) {
    CASE.set(*case);
    PARTING.set(who);
    JOINED.set(None);
    let place = new_scene();
    put_scene(stage, scene, place);
    write(place + 0x28, parts::running(case));
}

/// Where the scene is that somebody joins.
pub fn new_scene() -> usize {
    NEW_SCENE.with(|scene| *scene)
}

/// In which scene somebody was put, if they were.
pub fn take_joined() -> Option<Option<Link<Scene>>> {
    JOINED.take()
}

/// Lets the game find the topics by their numbers.
pub fn number_topics(stage: &mut Stage, topics: &[Link<Topic>]) {
    let found = topics.iter().map(|&topic| (topic.id.0, stage.game_forms.address(&stage.game, Some(topic))));
    TOPICS.set(found.collect());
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
