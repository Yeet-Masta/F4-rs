//! Controllers in saves: those of the game are read, written again and go on, and we write the same as the game.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    env,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    sync::Once,
};

use f4_ai::movement::{
    agents::{
        saved::{Stream, kind},
        warp::Arrival,
    },
    controller::{
        Errand, FOLLOWER, Papers,
        messages::{Delivery, Jump, Legs, Message, MessageKind, Play},
        modes::Mode,
        sets::Set,
    },
};
use f4_formats::{plugin::Tag, save::Save};
use f4_forms::{FormId, Link};
use f4_navigation::{controller::trip::News, follow::Course, walk::saved::Archive};
use f4_oracle::game::{Game, game};
use f4_save::{ChangedActor, FormNumbers, Reader, ReferenceChanges, Text, Writer, actor::OnlyActor};

use glam::Vec3;

use super::{
    original::{self, Address, Choices, call, get, memory, object, part, put, set_functions},
    people::StandIns,
    streams, theirs,
    town::{self, ME, Town, here},
    walks::{self, Both},
};

/// The requests and paths that were made for both programs. A save only has their place in these lists.
#[derive(Clone, Default)]
struct Things {
    requests: Vec<(usize, Errand)>,
    paths: Vec<(usize, Course)>,
}

thread_local! {
    static THINGS: RefCell<Things> = RefCell::default();
    static HAS_ANIMATIONS: Cell<bool> = const { Cell::new(false) };
    /// Where the game has written numbers with fractions.
    static FRACTIONS_AT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// Where the game has written the numbers of requests, paths and listeners, and which ones.
    static NUMBERS_AT: RefCell<Vec<(usize, usize, u32)>> = const { RefCell::new(Vec::new()) };
    /// The lists of what was written already.
    static WRITTEN: Cell<Address> = const { Cell::new(std::ptr::null_mut()) };
    /// The messages that an actor has got, and after how many they go away.
    static TOLD: RefCell<Vec<(u32, [f32; 3])>> = const { RefCell::new(Vec::new()) };
    static MOST_TOLD: Cell<u32> = const { Cell::new(0) };
}

/// Keeps what somebody asked for and got, as the game has them and as we do.
pub fn note(request: Address, path: Address, errand: &Errand, course: &Course) {
    THINGS.with_borrow_mut(|things| {
        things.requests.push((request.addr(), errand.clone()));
        things.paths.push((path.addr(), course.clone()));
    });
}

const REQUEST: &str = "MadeUpRequest";
const PATH: &str = "BSPathingSolution";

/// Shows the place of a thing in its list, where it is the one that is the same.
fn place<T: Clone>(
    list: &[(usize, T)],
    thing: &mut Option<T>,
    is_same: impl Fn(&T, &T) -> bool,
    stream: &mut impl Stream,
) {
    let found = thing.as_ref().and_then(|thing| list.iter().position(|(_, other)| is_same(other, thing)));
    let mut number = found.unwrap_or(0) as u32;
    stream.whole(&mut number);
    *thing = list.get(number as usize).map(|(_, thing)| thing.clone());
}

impl Papers<u32> for Things {
    fn errand_kind(&self, _: &Errand) -> u32 {
        kind(REQUEST)
    }

    fn errand(&mut self, number: u32, errand: &mut Option<Errand>, stream: &mut impl Stream) {
        assert_eq!(number, kind(REQUEST));
        // What the path has to go around changes with each search, but it is still the same request.
        place(&self.requests, errand, |one, other| one.task == other.task, stream);
    }

    fn course_kind(&self, _: &Course) -> u32 {
        kind(PATH)
    }

    fn course(&mut self, number: u32, course: &mut Option<Course>, stream: &mut impl Stream) {
        assert_eq!(number, kind(PATH));
        place(&self.paths, course, PartialEq::eq, stream);
    }

    fn animation(&self, _: u32) -> (Text, u32) {
        unreachable!("nobody has animations here")
    }

    fn find_animation(&self, _: &Text, _: u32) -> Option<u32> {
        None
    }

    fn idle(&self, _: u32) -> FormId {
        unreachable!("nobody has animations here")
    }

    fn find_idle(&self, _: FormId) -> Option<u32> {
        None
    }
}

mod answers {
    use super::*;

    /// The functions of a stream for whole numbers. Those that read and those that write have the same place.
    const WHOLE: usize = 4;

    /// Where a stream has its buffer, and that how much is in there.
    const BUFFER: usize = 8;
    const LENGTH: usize = 0x14;

    unsafe fn write(stream: Address, values: [u32; 2]) -> bool {
        let write: unsafe extern "win64" fn(Address, u32) = get(get(stream, 0), 8 * WHOLE);
        // SAFETY: the signature is that of the original.
        values.into_iter().for_each(|value| unsafe { write(stream, value) });
        true
    }

    unsafe fn read(stream: Address) -> [u32; 2] {
        let read: unsafe extern "win64" fn(Address, *mut u32) = get(get(stream, 0), 8 * WHOLE);
        let mut values = [0; 2];
        // SAFETY: as above.
        values.iter_mut().for_each(|value| unsafe { read(stream, value) });
        values
    }

    fn place<T>(list: &[(usize, T)], address: Address) -> u32 {
        list.iter().position(|&(other, _)| other == address.addr()).expect("nobody made that") as u32
    }

    /// Writes the kind of a request, and which one it is.
    pub unsafe extern "win64" fn write_request(stream: Address, pointer: *const Address) -> bool {
        // SAFETY: the game passes a smart pointer.
        let number = THINGS.with_borrow(|things| place(&things.requests, unsafe { *pointer }));
        // SAFETY: a stream that writes.
        unsafe { write(stream, [kind(REQUEST), number]) }
    }

    pub unsafe extern "win64" fn write_path(stream: Address, pointer: *const Address) -> bool {
        // SAFETY: as above.
        let number = THINGS.with_borrow(|things| place(&things.paths, unsafe { *pointer }));
        // SAFETY: as above.
        unsafe { write(stream, [kind(PATH), number]) }
    }

    pub unsafe extern "win64" fn read_request(stream: Address, pointer: *mut Address) -> bool {
        // SAFETY: a stream that reads.
        let [found, number] = unsafe { read(stream) };
        let address = THINGS.with_borrow(|things| things.requests[number as usize].0);
        // SAFETY: a smart pointer. Nothing here is ever freed.
        unsafe { pointer.write(std::ptr::with_exposed_provenance_mut(address)) };
        found == kind(REQUEST)
    }

    pub unsafe extern "win64" fn read_path(stream: Address, pointer: *mut Address) -> bool {
        // SAFETY: as above.
        let [found, number] = unsafe { read(stream) };
        let address = THINGS.with_borrow(|things| things.paths[number as usize].0);
        // SAFETY: as above.
        unsafe { pointer.write(std::ptr::with_exposed_provenance_mut(address)) };
        found == kind(PATH)
    }

    /// Does what the original does, which hands this on to the list for requests, paths or listeners. Notes where the
    /// number of it is.
    pub unsafe extern "win64" fn write_shared<const LIST: usize>(stream: Address, pointer: *const Address) -> bool {
        type Write = unsafe extern "win64" fn(Address, Address, *const Address) -> bool;
        /// How large a list is, and the functions that write something of each.
        const SIZE: usize = 0x20;
        const WRITE: [usize; 3] = [0x1_40f4_1e20, 0x1_40f4_1f00, 0x1_40f4_2080];
        let at = get::<u32>(get(stream, BUFFER), LENGTH) as usize;
        // SAFETY: the game passes a smart pointer.
        let number = unsafe { *pointer }.addr() as u32;
        NUMBERS_AT.with_borrow_mut(|all| all.push((LIST, at, number)));
        // SAFETY: the game is where it wants to be, and these are its functions.
        let write: Write = unsafe { std::mem::transmute(std::ptr::with_exposed_provenance::<c_void>(WRITE[LIST])) };
        // SAFETY: as above.
        unsafe { write(part(WRITTEN.get(), SIZE * LIST), stream, pointer) }
    }

    /// Does what the original does, and notes where the number is.
    pub unsafe extern "win64" fn write_fraction(stream: Address, value: f32) -> bool {
        let buffer: Address = get(stream, BUFFER);
        let at = get::<u32>(buffer, LENGTH) as usize;
        FRACTIONS_AT.with_borrow_mut(|all| all.push(at));
        put(get(buffer, 8), at, value);
        put(buffer, LENGTH, (at + size_of::<f32>()) as u32);
        true
    }

    pub unsafe extern "win64" fn nobody(_: Address) -> usize {
        0
    }

    /// Who is saved, if a save is to have their animations.
    pub unsafe extern "win64" fn somebody(_: Address) -> Address {
        if HAS_ANIMATIONS.get() { object(&[]) } else { std::ptr::null_mut() }
    }

    /// Notes a message that an actor gets: its kind, and the place if it is a warp.
    pub unsafe extern "win64" fn tell(_: Address, message: Address) -> u32 {
        const GOES_ON: u32 = 1;
        /// Where a warp has its place.
        const PLACE: usize = 0x10;
        // SAFETY: the third function of a message gives its kind.
        let number = unsafe { get::<unsafe extern "win64" fn(Address) -> u32>(get(message, 0), 16)(message) };
        let place = if number == MessageKind::Warp.number() { get(message, PLACE) } else { [0.0; 3] };
        TOLD.with_borrow_mut(|told| told.push((number, place)));
        GOES_ON
    }

    /// How close an actor is to the player. They go away once they have been told enough.
    pub unsafe extern "win64" fn level(_: Address) -> u32 {
        u32::from(TOLD.with_borrow(Vec::len) as u32 > MOST_TOLD.get())
    }

    pub unsafe extern "win64" fn has_animations(_: Address) -> bool {
        HAS_ANIMATIONS.get()
    }
}

const REPLACED: [(usize, *const c_void); 5] = [
    (0x1_40f4_1d60, answers::write_request as *const c_void),
    (0x1_40f4_14f0, answers::read_request as *const c_void),
    (0x1_40f4_1dc0, answers::write_path as *const c_void),
    (0x1_40f4_1610, answers::read_path as *const c_void),
    // Whether a behavior graph moves an actor. The parts for that do the same as the others.
    (0x1_40d7_d780, answers::nobody as *const c_void),
];

/// The functions of a stream that write fractions, and what is in a save only once.
const SHARED: [(usize, *const c_void); 4] = [
    (0x1_40f4_01e0, answers::write_fraction as *const c_void),
    (0x1_40f4_0290, answers::write_shared::<0> as *const c_void),
    (0x1_40f4_02c0, answers::write_shared::<1> as *const c_void),
    (0x1_40f4_0300, answers::write_shared::<2> as *const c_void),
];

/// What an actor does with messages, how close they are to the player, and whether a save has their animations.
const ACTOR: [(usize, *const c_void); 4] = [
    (0x1_40db_2460, answers::tell as *const c_void),
    (0x1_40d8_c710, answers::level as *const c_void),
    (0x1_40db_8920, answers::level as *const c_void),
    (0x1_40d7_dd80, answers::has_animations as *const c_void),
];

/// Where a thread has the lists of what is in a save only once.
const LISTS: usize = 0x8d8;

/// Lets the game begin to count forms and shared things anew.
fn begin_save(game: &Game) {
    const SAVE: usize = 0x1_45a7_3360;
    const NUMBERS: usize = 0x2b8;
    // SAFETY: the game has a pointer there, and `streams::prepare` has made what it points to.
    let save = unsafe { *game.global::<Address>(SAVE) };
    call!(game, 0x1_40cd_af60, (Address) -> Address, part(save, NUMBERS));
}

/// Clears what the game has of a correction, but does not use: all without one, and the goal if it only says how much
/// further to go.
fn clear_correction(correction: Address) {
    /// How many vectors and numbers it has after its kind.
    const NUMBERS: usize = 35;
    let is_used = |vector: usize| match get::<u32>(correction, 0) {
        0 => false,
        2 => matches!(vector, 0 | 1 | 3 | 4 | 10..),
        _ => true,
    };
    let unused = (0..NUMBERS).filter(|number| !is_used(number / 3));
    unused.for_each(|number| put(correction, 4 + 4 * number, 0_u32));
}

/// Clears what the game has, but does not use: of something to look at, either the heading or the point counts, or nothing.
fn clear_unused(controller: Address) {
    /// Where the stage for nudges has what is to come of an animation.
    const CORRECTION: usize = 0x50;
    let stages = theirs::things(controller, theirs::STAGES, 2);
    let stage = stages.iter().find(|(_, name, _)| name == "Tweener Stage");
    stage.into_iter().for_each(|(stage, ..)| clear_correction(part(*stage, CORRECTION)));
    /// Where parts have something to look at.
    const TARGETS: [(&str, usize); 3] =
        [("Path Follower", 0x70), ("Path Follower Flight", 0xc0), ("Actor State", 0x30)];
    const HEADING: usize = 0x10;
    for (thing, name, _) in theirs::things(controller, theirs::PARTS, 1) {
        if name == "Static Avoider" {
            /// How many frames it remembers, and whether its list is full.
            const COUNT: usize = 0x50;
            const IS_FULL: usize = 0x74;
            // Whoever has not walked yet remembers none. After loading, that counts as full, and then the original breaks
            // off when it saves them again.
            if get::<u32>(thing, COUNT) == 0 {
                put(thing, IS_FULL, false);
            }
        }
        let Some(&(_, place)) = TARGETS.iter().find(|(other, _)| *other == name) else { continue };
        let target = part(thing, place);
        match get::<u32>(target, 0) {
            0 => {
                put(target, 4, [f32::MAX; 3]);
                put(target, HEADING, [0.0, f32::MAX, f32::MAX]);
            }
            1 => put(target, 4, [0_u32; 3]),
            _ => put(target, HEADING, 0_u32),
        }
    }
}

/// What the game writes.
struct Theirs {
    written: Vec<u8>,
    /// The same with our numbers for requests, paths and listeners. The game takes their addresses.
    numbered: Vec<u8>,
    /// Where it has numbers with fractions.
    fractions: Vec<usize>,
}

/// Lets the game write a controller.
fn save_theirs(game: &Game, controller: Address) -> Theirs {
    const ROOM: u32 = 0x8000;
    clear_unused(controller);
    NUMBERS_AT.take();
    FRACTIONS_AT.take();
    begin_save(game);
    let lists = memory(0x80);
    call!(game, 0x1_40de_2910, (Address) -> Address, lists);
    WRITTEN.set(lists);
    let (buffer, room) = (memory(0x40), memory(ROOM as usize));
    set_functions(buffer, 0, &[(3, answers::somebody as *const c_void)]);
    put(buffer, 8, room);
    put(buffer, 0x10, [ROOM, 0]);
    let warp = theirs::things(controller, theirs::PARTS, 1).into_iter().find(|(_, name, _)| name == "FailSafe Warp");
    if let Some((warp, ..)) = warp {
        /// Where the part that warps has its actor, and a form its number.
        const ACTOR: usize = 0x90;
        const NUMBER: usize = 0x14;
        let actor = memory(0x100);
        put(actor, NUMBER, ME);
        put(warp, ACTOR, actor);
        call!(game, 0x1_40f2_8eb0, (Address, Address), controller, buffer);
        put(warp, ACTOR, 0_usize);
    } else {
        call!(game, 0x1_40f2_8eb0, (Address, Address), controller, buffer);
    }
    // SAFETY: a pointer of the game. Its destructor would free what is not its own.
    unsafe { *game.thread_local::<Address>(LISTS) = std::ptr::null_mut() };
    let length = get::<u32>(buffer, 0x14) as usize;
    assert!(length < ROOM as usize);
    let written: Vec<u8> = (0..length).map(|place| get(room, place)).collect();
    // We number what is there only once from 1 on, by where it comes first.
    let mut numbered = written.clone();
    let mut known = [const { Vec::new() }; 3];
    for (list, at, number) in NUMBERS_AT.take().into_iter().filter(|(.., number)| *number != 0) {
        let known: &mut Vec<u32> = &mut known[list];
        let place = known.iter().position(|&other| other == number).unwrap_or_else(|| {
            known.push(number);
            known.len() - 1
        });
        numbered[at..at + 4].copy_from_slice(&(place as u32 + 1).to_le_bytes());
    }
    Theirs { written, numbered, fractions: FRACTIONS_AT.take() }
}

/// Lets the game read a controller, all of it.
fn load_theirs(game: &Game, controller: Address, data: &[u8], can_fly: bool) {
    let lists = memory(0x80);
    call!(game, 0x1_40de_28f0, (Address) -> Address, lists);
    let loading = streams::Loading::new(game, data, 68);
    theirs::with_actor(controller, can_fly, || {
        call!(game, 0x1_40f2_9510, (Address, Address), controller, loading.buffer);
    });
    assert_eq!(loading.place(), data.len());
    call!(game, 0x1_40f2_9870, (Address), controller);
}

/// Writes one of ours.
fn save_ours(both: &Both<'_>, has_animations: bool) -> (Vec<u8>, FormNumbers) {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    let mut things = THINGS.with_borrow(Clone::clone);
    both.ours.save(Some(here()), has_animations, &mut things, &mut writer);
    (writer.finish(), forms)
}

/// Checks that ours differs from what the game has written in nothing but the last digits of numbers.
fn compare_nearly(ours: &[u8], theirs: &Theirs, when: &str) {
    /// Positions, angles and speeds add up small differences of many frames.
    const TOLERANCE: f32 = 0.05;
    let mut same = theirs.numbered.clone();
    for &at in &theirs.fractions {
        let [one, other] = [ours, &theirs.numbered].map(|data| data.get(at..at + 4).and_then(<[u8]>::as_array));
        let (Some(one), Some(other)) = (one, other) else { break };
        let [number, expected] = [one, other].map(|bytes| f32::from_le_bytes(*bytes));
        if (number - expected).abs() <= TOLERANCE * expected.abs().max(1.0) {
            same[at..at + 4].copy_from_slice(one);
        }
    }
    compare(ours, &same, when);
}

/// Where two saves differ first, and what is around it.
fn compare(ours: &[u8], theirs: &[u8], when: &str) {
    let Some(at) = (0..ours.len().max(theirs.len())).find(|&at| ours.get(at) != theirs.get(at)) else { return };
    let around = |data: &[u8]| data[at.saturating_sub(24).min(data.len())..(at + 24).min(data.len())].to_vec();
    panic!(
        "{when}, byte {at}, {} and {} bytes:\n{:02x?}\n{:02x?}",
        ours.len(),
        theirs.len(),
        around(ours),
        around(theirs)
    );
}

#[test]
#[ignore = "needs the game's executable"]
fn controllers_are_saved_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&town::REPLACED, &REPLACED, &SHARED]);
    theirs::make_sets(&game);
    let mut seen = BTreeMap::new();
    HAS_ANIMATIONS.set(false);
    // Each of the last ones has found an error once.
    for seed in (0..walks::walks(300)).chain([867, 3104]) {
        original::begin();
        streams::prepare(&mut game);
        THINGS.take();
        let choices = &mut Choices::new(seed);
        let can_fly = choices.one_in(2);
        let mut both = Both::new(&game, walks::any_town(choices), walks::settings(&game, 0));
        if choices.one_in(3) {
            both.go_away(can_fly);
        } else {
            both.come_near(can_fly);
        }
        let frames = choices.0.below(150);
        let is_over = (0..frames).any(|frame| both.live_on(choices, can_fly, &format!("{seed} {frame}")).is_none());
        if is_over {
            continue;
        }
        let set = both.ours.set().unwrap();
        *seen.entry(set).or_insert(0) += 1;
        let theirs = save_theirs(&game, both.original.controller);
        let (ours, forms) = save_ours(&both, false);
        if set == Set::AnimatedTurning {
            // The one who follows the path can see them at a place a little farther on, and turn back at another time.
            assert_eq!(ours.len(), theirs.written.len(), "{seed} {set:?}");
        } else {
            compare_nearly(&ours, &theirs, &format!("{seed} {set:?}"));
        }

        // Both read what one of them has written, and then write the same.
        let is_ours = choices.one_in(2);
        let (same, data) = if is_ours { (ours.clone(), ours) } else { (theirs.numbered, theirs.written) };
        let mut again = both;
        again.original = theirs::Original::new(&game, town::state());
        load_theirs(&game, again.original.controller, &data, can_fly);
        again.load(
            can_fly,
            &mut THINGS.with_borrow(Clone::clone),
            &mut Reader::new(&same, &forms, 68),
            &format!("{seed} {set:?} {is_ours}"),
        );
        let (ours, _) = save_ours(&again, false);
        let theirs = save_theirs(&game, again.original.controller);
        compare(&ours, &theirs.numbered, &format!("{seed} {set:?}"));
        // And they go on in the same way, unless a script moved them: that has to begin anew, and nothing runs before.
        let has_script = matches!(again.ours.modes().mode(), Mode::Forced | Mode::Ordered);
        assert_eq!(again.ours.set().is_none(), has_script, "{seed} {set:?}");
        if again.ours.set().is_none() {
            continue;
        }
        for frame in 0..60 {
            if again.live_on(choices, can_fly, &format!("{seed} {frame} after loading {set:?}")).is_none() {
                break;
            }
        }
    }
    println!("{seen:?}");
}

/// Lets the game know all messages that can be in a save, and doors, as it does when it starts.
fn register(game: &Game) {
    const ALL: [usize; 14] = [
        0x1_42aa_f660,
        0x1_42ac_0c30,
        0x1_42b3_a010,
        0x1_42b3_c400,
        0x1_42b3_c4b0,
        0x1_42b3_c500,
        0x1_42b3_c550,
        0x1_42b3_c6b0,
        0x1_42b3_c700,
        0x1_42b3_c790,
        0x1_42b3_faf0,
        0x1_42b3_fb40,
        0x1_42b3_fb90,
        0x1_42a6_56f0,
    ];
    static DONE: Once = Once::new();
    // SAFETY: these take and give nothing.
    DONE.call_once(|| ALL.into_iter().for_each(|one| unsafe { game.function::<unsafe extern "win64" fn()>(one)() }));
}

/// The functions that give the numbers of all kinds.
const NUMBERS: [(MessageKind, usize); 15] = [
    (MessageKind::FightWarp, 0x1_40de_ae50),
    (MessageKind::NewPath, 0x1_40de_ae90),
    (MessageKind::PathComplete, 0x1_40de_aed0),
    (MessageKind::PathFailed, 0x1_40de_af10),
    (MessageKind::Renew, 0x1_40de_af50),
    (MessageKind::RanInto, 0x1_40f3_b1f0),
    (MessageKind::Legs, 0x1_424f_5fc0),
    (MessageKind::ApproachesDoor, 0x1_4253_4d30),
    (MessageKind::UsesDoor, 0x1_4253_4e90),
    (MessageKind::Warp, 0x1_4253_5840),
    (MessageKind::WarpAlong, 0x1_4253_5e20),
    (MessageKind::Blocked, 0x1_4253_68e0),
    (MessageKind::Play, 0x1_4253_7fb0),
    (MessageKind::FixedPath, 0x1_4253_85a0),
    (MessageKind::Jump, 0x1_4253_8b10),
];

fn any_play(choices: &mut Choices, town: &Town) -> Play {
    Play {
        idle: FormId(choices.0.below(0x1000) + 0x800),
        correction: walks::any_correction(choices, town),
        name: Text(choices.one_of(&[&b""[..], b"Jump", b"Leap Over \xe9"]).into()),
        listener: choices.one_in(2).then_some(FOLLOWER),
    }
}

/// Any message that the game can read. Somebody who comes close to a door is missing: the game can write that, but not
/// read it again. `which` is below [`KINDS`].
fn any_message(which: u32, choices: &mut Choices, town: &Town) -> Message {
    let arrival = |choices: &mut Choices| {
        let spot = streams::any_spot(choices);
        Arrival { spot, angles: choices.vector(3.0) }
    };
    let news = |choices: &mut Choices| {
        let course = walks::any_course(choices, town.body.position);
        let errand = walks::any_errand(choices, &course);
        note(town::request(&errand), town::solution(&course), &errand, &course);
        (errand, course)
    };
    match which {
        0 => Message::Blocked,
        1 => Message::RanInto(None),
        2 => {
            let (request, path) = news(choices);
            Message::Path(News::New { request, path })
        }
        3 => {
            let (request, path) = news(choices);
            Message::Path(News::Arrived { request, path: (!choices.one_in(4)).then_some(path) })
        }
        4 => {
            let (request, path) = news(choices);
            Message::Path(News::Failed { request, path: (!choices.one_in(4)).then_some(path) })
        }
        5 => Message::Path(News::Fixed(choices.one_in(2))),
        6 => Message::UsesDoor(choices.one_in(2).then(|| Link::new(FormId(choices.0.below(0x1000) + 0x800)))),
        7 => Message::Jump(Jump { height: choices.between(0.0, 90.0), is_limited: choices.one_in(2) }),
        8 => Message::Warp(arrival(choices)),
        9 => Message::WarpAlong((0..choices.0.below(4)).map(|_| arrival(choices)).collect()),
        10 => Message::FightWarp,
        11 => Message::Play(Box::new(any_play(choices, town))),
        _ => Message::Legs(choices.one_of(&[Legs::Keep(1.5), Legs::BlendInto(-2.0), Legs::Release, Legs::Turn])),
    }
}

const KINDS: u32 = 13;

#[test]
#[ignore = "needs the game's executable"]
fn messages_are_saved_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&town::REPLACED, &REPLACED, &SHARED, &ACTOR]);
    theirs::make_sets(&game);
    register(&game);
    assert_eq!(MessageKind::FightWarp.saved_number(), call!(game, 0x1_409b_ba50, () -> u32,));
    for (kind, number) in NUMBERS {
        // SAFETY: these give the number of a class.
        let theirs = unsafe { game.function::<unsafe extern "win64" fn() -> u32>(number)() };
        assert_eq!(kind.number(), theirs, "{kind:?}");
    }
    let mut told = BTreeMap::new();
    for seed in 0..3_000 {
        original::begin();
        streams::prepare(&mut game);
        THINGS.take();
        let choices = &mut Choices::new(seed);
        let mut both = Both::new(&game, walks::any_town(choices), walks::settings(&game, 0));
        both.come_near(false);
        // First one of each kind alone.
        for _ in 0..if seed < KINDS { 1 } else { choices.0.below(8) } {
            if seed >= KINDS && choices.one_in(4) {
                both.ours.mail.post_warp(Arrival { spot: streams::any_spot(choices), angles: choices.vector(3.0) });
            } else {
                let which = if seed < KINDS { seed } else { choices.0.below(KINDS) };
                let message = any_message(which, choices, &both.town);
                *told.entry(message.kind().name()).or_insert(0) += 1;
                both.ours.mail.post(message);
            }
        }
        if choices.one_in(2) {
            let play = any_play(choices, &both.town);
            both.ours.play(play);
        }

        // Who has animations in a save is loaded and saved with them, and the other way round. They are left out of the
        // second save of some.
        let (data, forms) = save_ours(&both, true);
        let controller = theirs::Original::new(&game, town::state()).controller;

        load_theirs(&game, controller, &data, false);
        both.load(
            false,
            &mut THINGS.with_borrow(Clone::clone),
            &mut Reader::new(&data, &forms, 68),
            &format!("{seed}"),
        );
        let has_animations = choices.one_in(2);
        HAS_ANIMATIONS.set(has_animations);
        let theirs = save_theirs(&game, controller);
        let (ours, _) = save_ours(&both, has_animations);
        compare(&ours, &theirs.numbered, &format!("{seed}: {:?}", both.ours.mail));

        // Both forget all messages of a kind, and tell the others in the same order, until somebody has gone.
        let kind = choices.one_of(&MessageKind::ALL);
        let forgets = call!(game, 0x1_40f2_9d80, (Address, u32) -> bool, controller, kind.saved_number());
        assert_eq!(both.ours.mail.forget(kind), forgets, "{seed}: {kind:?}");
        let most = choices.0.below(12);
        TOLD.take();
        MOST_TOLD.set(most);
        theirs::with_actor(controller, false, || call!(game, 0x1_40f2_98f0, (Address), controller));
        let mut ours = Vec::new();
        both.ours.mail.deliver(|_, message| {
            let place = if let Message::Warp(arrival) = &message { arrival.spot.position } else { Vec3::ZERO };
            ours.push((message.kind().saved_number(), place.to_array()));
            if ours.len() as u32 > most { Delivery::Ends } else { Delivery::GoesOn }
        });
        let theirs = TOLD.take();
        assert_eq!(ours, theirs, "{seed}");
        assert!(both.ours.mail.is_empty());
    }
    println!("{told:?}");
    assert!(told.len() == KINDS as usize && told.values().all(|&count| count > 100), "{told:?}");
}

fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// Controllers of everybody in real saves, with what comes behind them. All are far away and go nowhere.
#[test]
#[ignore = "needs saves of the game"]
fn controllers_of_real_saves_stay_the_same() {
    /// Where the save of somebody who goes nowhere says how many parts they have. Who can fly has one for that.
    const PARTS: usize = 42;
    let mut count = 0;
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        for form in save.changed_forms.iter().filter(|form| form.kind.tag() == Tag(*b"ACHR")) {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let changes = ReferenceChanges::from_bits_retain(form.changes);
            let actor = ChangedActor::read(id, changes, Reader::new(&contents, &numbers, form.layout)).unwrap();
            let Some(OnlyActor::Moving { unread, .. }) = actor.actor else { continue };
            let mut reader = Reader::new(&unread, &numbers, form.layout);
            let controller = walks::of_save(id, unread[PARTS] == 2, &mut Things::default(), &mut reader);
            let rest = reader.left();
            let mut numbers = numbers.clone();
            let mut writer = Writer::new(&mut numbers);
            controller.save(None, false, &mut Things::default(), &mut writer);
            compare(&writer.finish(), &unread[..unread.len() - rest], &format!("{id:?}"));
            count += 1;
        }
    }
    println!("{count} controllers");
    assert!(count > 0);
}

/// Notes what would be saved.
#[derive(Clone, Debug, Default)]
pub struct Tape {
    flags: Vec<u8>,
}

impl Tape {
    /// All flags, in their order.
    pub fn flags(&self) -> &[u8] {
        &self.flags
    }
}

impl Archive for Tape {
    fn version(&self) -> u32 {
        68
    }

    fn number(&mut self, _: &mut f32) {}

    fn whole(&mut self, _: &mut u32) {}

    fn flag(&mut self, value: &mut bool) {
        self.flags.push((*value).into());
    }
}
