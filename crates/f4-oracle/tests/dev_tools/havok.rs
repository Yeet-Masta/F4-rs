//! Times, messages and commands of Havok, compared with the functions that are still in the game.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString, c_char, c_void},
    time::Duration,
};

use f4_core::{
    debug::{Color, Line},
    profile::{Entry, FrameTime, Meter, Time},
    random::Random,
};
use f4_oracle::game::game;
use f4_physics::{
    Velocity,
    body::Pose,
    debug::{BufferKind, BufferProblem, Importance, Message, MessageFilter, MessageSettings, Source},
    describe::{Command, DrawnLine, EarlyContact, Note},
    engine::{Pivot, Waking},
    profile::{CheckTimes, CollisionTimes, FieldTimes, PartTimes, PartsTimes, SearchTimes, SolidTimes, cloth_time},
};
use glam::{Mat3, Quat, Vec3};

use super::{describe::write, original::get};

/// The numbers of a `hknpCollideTimers`, by their places.
struct Numbers([u32; Numbers::COUNT]);

impl Numbers {
    const COUNT: usize = 0x420 / 4;

    fn count(&self, place: usize) -> u32 {
        self.0[place / 4]
    }

    /// A time is the name of a command, what was spent and how often.
    fn time(&self, place: usize) -> Time {
        Time { spent: Duration::from_nanos(self.count(place + 8).into()), calls: self.count(place + 0x10) }
    }

    fn cache(&self, check: usize, reuse: usize) -> CheckTimes {
        CheckTimes {
            check: self.time(check),
            turned_too_far: self.count(check + 0x18),
            moved_too_far: self.count(check + 0x1c),
            reuse: self.time(reuse),
            reused: self.count(reuse + 0x18),
        }
    }

    fn search(&self, place: usize) -> SearchTimes {
        SearchTimes {
            pair: self.time(place),
            search: self.time(place + 0x18),
            repeated: self.count(place + 0x30),
            skipped: self.count(place + 0x34),
        }
    }

    fn each(&self, place: usize) -> PartTimes {
        PartTimes {
            data: self.time(place + 0x20),
            shapes: self.time(place + 0x38),
            new_cache: self.time(place + 0x50),
            search: self.search(place + 0x68),
            planes: self.time(place + 0xa0),
            smooth: self.time(place + 0xd0),
            change: self.time(place + 0xe8),
        }
    }

    fn times(&self) -> CollisionTimes {
        const FIELDS: usize = 0xa8;
        const MIXED: usize = 0xd8;
        const PARTS: usize = 0x268;
        CollisionTimes {
            solids: SolidTimes {
                all: self.time(0),
                cache: self.cache(0x18, 0x38),
                search: self.search(0x58),
                prepare: self.time(0x90),
            },
            fields: FieldTimes { all: self.time(FIELDS), prepare: self.time(FIELDS + 0x18) },
            mixed: PartsTimes {
                all: self.time(MIXED),
                look: Time::default(),
                query: self.time(MIXED + 0x18),
                sort: self.time(MIXED + 0x30),
                found: self.count(MIXED + 0x48),
                cache: self.cache(MIXED + 0x70, MIXED + 0x50),
                each: self.each(MIXED + 0x90),
            },
            parts: PartsTimes {
                all: self.time(PARTS),
                look: self.time(PARTS + 0x18),
                query: self.time(PARTS + 0x30),
                sort: self.time(PARTS + 0x48),
                found: self.count(PARTS + 0x60),
                cache: self.cache(PARTS + 0x68, PARTS + 0x188),
                each: self.each(PARTS + 0x88),
            },
        }
    }
}

/// An entry with its name as its own text, as names from the game are not for ever.
#[derive(Debug, PartialEq)]
enum Told {
    Begin(String),
    Count(String, f32),
    End(u64, u32),
}

impl From<Entry> for Told {
    fn from(entry: Entry) -> Self {
        match entry {
            Entry::Begin(name) => Self::Begin(name.into()),
            Entry::Count(name, count) => Self::Count(name.into(), count as f32),
            Entry::End(Time { spent, calls }) => Self::End(spent.as_nanos() as u64, calls),
        }
    }
}

/// Reads the commands between two addresses of a `hkMonitorStream`. Each begins with the address of its text, whose first
/// letters say what it is.
fn read_stream(mut at: usize, end: usize) -> Vec<Told> {
    let mut entries = Vec::new();
    while at < end {
        // SAFETY: a command begins with the address of a text in the image.
        let text = unsafe { CStr::from_ptr(get::<*const c_char>(at, 0)) }.to_str().unwrap();
        let (kind, name) = text.split_at(2);
        let (entry, size) = match kind {
            "Yt" => (Told::Begin(name.into()), 8),
            "Mi" => (Told::Count(name.into(), get(at, 8)), 0x10),
            "Wt" => (Told::End(get::<u32>(at, 8).into(), get(at, 0x10)), 0x18),
            other => panic!("the game does not write {other}"),
        };
        entries.push(entry);
        at += size;
    }
    entries
}

#[test]
#[ignore = "needs the game"]
fn times_are_reported_the_same() {
    const REPORT: usize = 0x1_419d_24c0;
    const IS_MEASURED: usize = 0x410;
    let _game = game();
    let mut random = Random::new(1);
    let mut longest = 0;
    for _ in 0..2000 {
        // What is not done is left out, so that many are 0.
        let zeros = random.unit();
        let number = |random: &mut Random| if random.unit() < zeros { 0 } else { random.below(100_000) };
        let mut numbers = Numbers([(); Numbers::COUNT].map(|()| number(&mut random)));
        let ours = numbers.times();
        numbers.0[IS_MEASURED / 4] = 1;
        let mut room = vec![0_u64; 1000];
        let start = room.as_mut_ptr() as usize;
        let end = start + size_of_val(&room[..]);
        let mut stream = [start, start, end, end - 0x18];
        call!(REPORT, numbers.0.as_ptr(), stream.as_mut_ptr() => ());
        let theirs = read_stream(start, stream[1]);
        let mut meter = Meter::on();
        ours.report(&mut meter);
        let ours: Vec<_> = meter.take().into_iter().map(Told::from).collect();
        assert_eq!(ours, theirs);
        longest = longest.max(ours.len());

        numbers.0[IS_MEASURED / 4] = 0;
        let mut stream = [start, start, end, end - 0x18];
        call!(REPORT, numbers.0.as_ptr(), stream.as_mut_ptr() => ());
        assert_eq!(stream[1], start);
    }
    assert!(longest > 80, "{longest}");
}

thread_local! {
    static NOW: Cell<i64> = const { Cell::new(0) };
    static REPORTS: RefCell<Vec<String>> = RefCell::default();
}

/// Takes the place of `BSPrecisionTimer::GetTimer`.
extern "win64" fn now() -> i64 {
    NOW.get()
}

#[test]
#[ignore = "needs the game"]
fn frames_take_the_same_time() {
    const START: usize = 0x1_4292_6d80;
    const STOP: usize = 0x1_4292_6de0;
    const CLOCK: usize = 0x1_41b1_58f0;
    const MILLISECONDS: usize = 0x1_4384_5854;
    const TIMERS: usize = 0x1_4673_3860;
    /// One that nobody listens to.
    const TIMER: usize = 1;
    let mut game = game();
    // SAFETY: the function has no arguments and gives a number.
    unsafe { game.replace(CLOCK, now as *const c_void) };
    write(MILLISECONDS, 0, 1e-4_f32);
    let mut random = Random::new(2);
    let mut ours = FrameTime::default();
    let mut ticks = 1_000_000;
    let at = |ticks: i64| Duration::from_nanos(ticks as u64 * 100);
    for _ in 0..200 {
        NOW.set(ticks);
        call!(START, TIMER => ());
        ours.begin_frame(at(ticks));
        ticks += i64::from(random.below(1_000_000));
        NOW.set(ticks);
        if random.below(5) != 0 {
            call!(STOP, TIMER => ());
            ours.end(at(ticks));
        }
        let theirs = [0x10, 0x14].map(|place| get::<f32>(TIMERS + TIMER * 0x18, place));
        for (ours, theirs) in [ours.spent, ours.before].into_iter().zip(theirs) {
            let ours = ours.as_secs_f32() * 1e3;
            assert!((ours - theirs).abs() <= theirs * 1e-6, "{ours} {theirs}");
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn cloth_takes_the_same_time() {
    const CLOTH_TIME: usize = 0x1_41da_7980;
    const STEPS: usize = 0x1_4654_2c38;
    let game = game();
    let before: u32 = get(STEPS, 0);
    let mut random = Random::new(3);
    for _ in 0..500 {
        let times: Vec<_> = (0..random.below(6)).map(|_| random.between(-1.0, 3.0)).collect();
        let steps = random.below(5);
        write(STEPS, 0, steps);
        let pieces: Vec<[f32; 8]> = times.iter().map(|&time| [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, time]).collect();
        let pieces: Vec<_> = pieces.iter().map(|piece| piece.as_ptr() as usize).collect();
        let mut cloth = [0_usize; 0x10];
        cloth[0x60 / 8] = pieces.as_ptr() as usize;
        cloth[0x70 / 8] = pieces.len();
        // SAFETY: the signature of `GetTimingData`, which reads the two fields.
        let theirs =
            unsafe { game.function::<unsafe extern "win64" fn(*const usize) -> f32>(CLOTH_TIME)(cloth.as_ptr()) };
        assert_eq!(cloth_time(steps, times), theirs);
    }
    write(STEPS, 0, before);
}

/// Lets the game write a text into a `hkOstream`.
fn written(write_into: impl FnOnce(usize)) -> String {
    const NEW: usize = 0x1_416d_e070;
    const END: usize = 0x1_416d_e130;
    let mut buffer = vec![0_u8; 0x1000];
    let mut stream = [0_usize; 4];
    let address = stream.as_mut_ptr() as usize;
    call!(NEW, address, buffer.as_mut_ptr(), buffer.len() => usize);
    write_into(address);
    call!(END, address => ());
    // SAFETY: the stream writes text with a zero after it, and there were zeros before.
    unsafe { CStr::from_ptr(buffer.as_ptr().cast()) }.to_str().unwrap().into()
}

/// A command of Havok, by the places of its fields.
#[repr(C, align(16))]
struct Memory([u8; 0x60]);

impl Memory {
    fn new(kind: u16, body: u32) -> Self {
        let mut memory = Self([0; 0x60]);
        memory.set(4, kind.to_le_bytes());
        memory.set(8, body.to_le_bytes());
        memory
    }

    fn set<const N: usize>(&mut self, place: usize, bytes: [u8; N]) {
        self.0[place..][..N].copy_from_slice(&bytes);
    }

    fn numbers(&mut self, place: usize, numbers: &[f32]) {
        for (number, value) in numbers.iter().enumerate() {
            self.set(place + number * 4, value.to_le_bytes());
        }
    }

    fn vector(&mut self, place: usize, vector: Vec3) {
        self.numbers(place, &vector.to_array());
    }
}

/// A number of any size, as what is written depends on that.
fn any_number(random: &mut Random) -> f32 {
    match random.below(8) {
        0 => 0.0,
        1 => random.between(-9.0, 9.0).round(),
        2 => 999_999.5 * 10_f32.powi(random.below(8) as i32 - 4),
        _ => random.between(-10.0, 10.0) * 10_f32.powi(random.below(16) as i32 - 8),
    }
}

/// A command of ours and the same one for the game.
#[expect(clippy::too_many_lines, reason = "it is a list of all commands")]
fn any_command(kind: u16, random: &mut Random) -> Option<(Command, Memory)> {
    let body = random.below(100_000);
    let mut memory = Memory::new(kind, body);
    let (number, is_on) = (random.below(50), random.below(2) == 1);
    let [one, two] = [(); 2].map(|()| Vec3::from_array([(); 3].map(|()| any_number(random))));
    let part = any_number(random);
    let rotation = Quat::from_array([(); 4].map(|()| random.between(-1.0, 1.0))).normalize();
    let waking = [Waking::Nobody, Waking::All, Waking::Changed][number as usize % 3];
    let pivot = [Pivot::Origin, Pivot::Center][usize::from(is_on)];
    let short = number as u16;
    memory.set(0xc, number.to_le_bytes());
    let command = match kind {
        0 => Command::Create { body, motion: number },
        1 => {
            memory.set(0x10, [b'0' + short as u8 % 10, is_on.into()]);
            Command::Add { body, mode: number as i32, flags: short as u8 % 10, is_last: is_on }
        }
        2 => Command::Destroy(body),
        3 => {
            memory.set(0xc, [is_on.into()]);
            Command::Remove { body, is_last: is_on }
        }
        4 => {
            memory.set(0x10, 3_u32.to_le_bytes());
            Command::Attach { body, to: number, weighing: 3 }
        }
        5 => Command::Detach { body, weighing: number as i32 },
        6 => {
            memory.set(0xc, (number % 3).to_le_bytes());
            let axes = Mat3::from_quat(rotation);
            for (column, axis) in [axes.x_axis, axes.y_axis, axes.z_axis, one].into_iter().enumerate() {
                memory.vector(0x10 + column * 0x10, axis);
            }
            Command::Place { body, pose: Pose { position: one, rotation }, waking }
        }
        7 => {
            memory.set(0xc, (number % 3).to_le_bytes());
            memory.vector(0x10, one);
            Command::Move { body, position: one, waking }
        }
        8 => {
            memory.set(0xc, u32::from(is_on).to_le_bytes());
            memory.set(0x10, (number % 3).to_le_bytes());
            memory.numbers(0x20, &rotation.to_array());
            Command::Turn { body, rotation, pivot, waking }
        }
        9 | 14 | 15 => {
            memory.vector(0x10, one);
            memory.vector(0x20, two);
            match kind {
                9 => Command::SetVelocity(body, Velocity { linear: one, angular: two }),
                14 => Command::PushAt { body, impulse: one, point: two },
                _ => Command::SetVelocityAt { body, velocity: one, point: two },
            }
        }
        10..=13 | 19 | 40 => {
            memory.vector(0x10, one);
            match kind {
                10 => Command::SetLinearVelocity(body, one),
                11 => Command::SetAngularVelocity(body, one),
                12 => Command::Push(body, one),
                13 => Command::Twist(body, one),
                19 => Command::SetCenter(body, one),
                _ => Command::SetGravity(one),
            }
        }
        16 | 18 => {
            memory.numbers(0xc, &[part]);
            if kind == 16 { Command::TakeBack(body, part) } else { Command::SetMass(body, part) }
        }
        17 => Command::SetMotion { body, motion: number },
        20 => {
            memory.set(0x10, number.to_le_bytes());
            Command::SetShape(body, number as i32)
        }
        21 => Command::SetProperties(body, short),
        22 => {
            memory.set(0xe, *b"4");
            Command::SetMaterial { body, material: short, contacts: 4 }
        }
        23 => {
            memory.set(0xc, *b"72");
            Command::SetQuality { body, quality: 7, contacts: 2 }
        }
        24 => {
            memory.set(0xc, [is_on.into()]);
            if is_on { Command::Wake(body) } else { Command::Sleep(body) }
        }
        25 => Command::SetFilter(body, number),
        26 => {
            memory.set(0xc, [is_on.into()]);
            memory.set(0x10, number.to_le_bytes());
            Command::SetFlags { body, is_on, flags: number }
        }
        27 => Command::FindContacts(body),
        28 => Command::CheckContacts(body),
        29 => {
            memory.set(0xc, [is_on.into()]);
            Command::AllowRest(body, is_on)
        }
        30 => {
            memory.numbers(0xc, &[part]);
            memory.vector(0x10, one);
            Command::LookAhead { body, distance: part, velocity: one }
        }
        41 | 42 => {
            // Half of the bits of a number.
            let part = f32::from_bits(random.between(0.0, 2.0).to_bits() & 0xffff_0000);
            memory.set(0xe, ((part.to_bits() >> 16) as u16).to_le_bytes());
            if kind == 41 { Command::SetFriction(short, part) } else { Command::SetBounce(short, part) }
        }
        _ => return None,
    };
    Some((command, memory))
}

#[test]
#[ignore = "needs the game"]
fn commands_have_the_same_text() {
    const PRINT: usize = 0x1_4176_fd80;
    let mut game = game();
    // This also lets Havok write numbers as text.
    game.behaviors();
    let mut random = Random::new(4);
    let mut kinds = 0;
    for kind in 0..51 {
        for round in 0..300 {
            let Some((command, memory)) = any_command(kind, &mut random) else { continue };
            kinds += usize::from(round == 0);
            let theirs = written(|stream| call!(PRINT, 0, &raw const memory, stream => ()));
            // The game has a letter too few, and no space here.
            let theirs = theirs.replace("atachBody", "attachBody").replace("value=", " value=");
            let theirs = theirs.replace("enable flags", " enable flags").replace("disable flags", " disable flags");
            assert_eq!(command.to_string(), theirs);
        }
    }
    assert_eq!(kinds, 34);
}

thread_local! {
    static CONTACT: Cell<[[f32; 4]; 5]> = const { Cell::new([[0.0; 4]; 5]) };
}

/// Takes the place of what finds the points of a contact: gives a direction and four points.
extern "win64" fn find_points(_event: usize, _world: usize, contact: usize) {
    const NORMAL: usize = 0x10;
    const POINTS: usize = 0x40;
    let [normal, points @ ..] = CONTACT.get();
    write(contact, NORMAL, normal);
    write(contact, POINTS, points);
}

#[test]
#[ignore = "needs the game"]
fn early_contacts_have_the_same_text() {
    const PRINT: usize = 0x1_4177_2910;
    const PRINT_NOTE: usize = 0x1_4177_3040;
    const FIND_POINTS: usize = 0x1_416d_bd90;
    let mut game = game();
    // This also lets Havok write numbers as text.
    game.behaviors();
    // SAFETY: what takes its place has the same arguments.
    unsafe { game.replace(FIND_POINTS, find_points as *const c_void) };
    let mut random = Random::new(7);
    for _ in 0..200 {
        let bodies = [(); 2].map(|()| random.below(1000));
        let [normal, points @ ..] = [(); 5].map(|()| Vec3::from_array([(); 3].map(|()| any_number(&mut random))));
        let [a, b, c, d] = points;
        CONTACT.set([normal, a, b, c, d].map(|vector| vector.extend(0.0).to_array()));
        let command = [0, 0, bodies[0], bodies[1]];
        let theirs = written(|stream| call!(PRINT, command.as_ptr(), 0, stream => ()));
        let contact = EarlyContact { bodies, normal, points };
        assert_eq!(contact.to_string(), theirs);

        let (from, to) = (random.below(255) as u8, random.below(255) as u8);
        let (factor, [one, other]) = (any_number(&mut random), bodies);
        let notes = [
            (0, u32::from_le_bytes([from, to, 0, 0]), Note::CellChanged { body: one, from, to }),
            (1, factor.to_bits(), Note::ForcesClipped(factor)),
            (2, other, Note::CheckTrigger(bodies)),
            (3, other, Note::Early(contact)),
            (4, 0, Note::NewContacts(one)),
        ];
        for (kind, second, note) in notes {
            let command = [0, kind, one, second];
            let processor = [0_usize; 4];
            let theirs = written(|stream| call!(PRINT_NOTE, processor.as_ptr(), command.as_ptr(), stream => ()));
            assert_eq!(note.to_string(), theirs);
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn lines_have_the_same_text() {
    const PRINT: usize = 0x1_4176_9c40;
    let mut game = game();
    game.behaviors();
    let mut random = Random::new(8);
    for _ in 0..200 {
        let [start, end] = [(); 2].map(|()| Vec3::from_array([(); 3].map(|()| any_number(&mut random))));
        let color = Color::opaque([(); 3].map(|()| random.below(256) as u8));
        let mut memory = Memory::new(0, color.to_bits());
        memory.vector(0x10, start);
        memory.vector(0x20, end);
        let theirs = written(|stream| call!(PRINT, 0, &raw const memory, stream => ()));
        assert_eq!(DrawnLine(Line { ends: [start, end], color }).to_string(), theirs);
    }
}

/// Takes the place of `BSCoreMessage::Assert`.
///
/// # Safety
///
/// It needs two texts.
unsafe extern "win64" fn take_assert(file: *const c_char, line: i32, text: *const c_char) {
    // SAFETY: the game gives two texts.
    let [file, text] = unsafe { [CStr::from_ptr(file), CStr::from_ptr(text)] }.map(|text| text.to_str().unwrap());
    REPORTS.with_borrow_mut(|reports| reports.push(format!("{file}|{line}|{text}")));
}

/// What `hkDefaultError` calls with each of its texts.
///
/// # Safety
///
/// It needs a text.
unsafe extern "win64" fn take_report(text: *const c_char, _: usize) {
    // SAFETY: the game gives a text.
    let text = unsafe { CStr::from_ptr(text) }.to_str().unwrap();
    REPORTS.with_borrow_mut(|reports| reports.push(text.into()));
}

/// Takes the place of `hkStackTracer::getStackTrace`: there is nothing to trace.
extern "win64" fn no_trace() -> i32 {
    0
}

/// `_splitpath_s`, of which only the name of the file and its ending are wanted.
///
/// # Safety
///
/// As for the function of the C runtime.
unsafe extern "win64" fn split_path(
    path: *const c_char,
    _drive: usize,
    _drive_size: usize,
    _folder: usize,
    _folder_size: usize,
    name: *mut c_char,
    name_size: usize,
    ending: *mut c_char,
    ending_size: usize,
) -> i32 {
    // SAFETY: the caller gives a text.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    let file = path.rsplit('\\').next().unwrap();
    let dot = file.rfind('.').unwrap_or(file.len());
    for (text, to, size) in [(&file[..dot], name, name_size), (&file[dot..], ending, ending_size)] {
        let text = CString::new(text).unwrap();
        let bytes = text.as_bytes_with_nul();
        assert!(bytes.len() <= size, "{path} is too long");
        // SAFETY: the caller has room for that many letters.
        unsafe { to.copy_from_nonoverlapping(bytes.as_ptr().cast(), bytes.len()) };
    }
    0
}

const IMPORTANCES: [Importance; 4] = [Importance::Report, Importance::Warning, Importance::Assert, Importance::Error];

#[test]
#[ignore = "needs the game"]
fn the_game_hides_the_same_messages() {
    const NEW: usize = 0x1_4063_3bd0;
    const MESSAGE: usize = 0x1_4063_59b0;
    const HIDE: usize = 0x1_4063_5530;
    const SHOW: usize = 0x1_4063_5620;
    const SET_HIDDEN: usize = 0x1_4063_5d40;
    const ASSERT: usize = 0x1_41b1_5de0;
    /// Where the game has the address of a function of the C runtime.
    const SPLIT_PATH: usize = 0x1_42c1_7938;
    const HIDES_ASSERTS: usize = 0x1_4371_82c8;
    let mut game = game();
    game.havok();
    // SAFETY: what takes its place has the arguments of `BSCoreMessage::Assert`.
    unsafe { game.replace(ASSERT, take_assert as *const c_void) };
    write(SPLIT_PATH, 0, split_path as *const () as usize);
    let mut random = Random::new(5);
    let files = ["hkVisualDebugger.cpp", "hkaSkeletonMapperUtils.cpp", "C:\\Havok\\HKVISUALDEBUGGER.cpp", "Solver.cpp"];
    let lines = [38, 86, 93, 106, 110, 115, 126, 133, 191, 246, 277, 561, 5];
    let mut ids: Vec<u32> = MessageFilter::of_game(&MessageSettings::default()).hidden.into_iter().collect();
    // Two are only hidden once animations can be loaded, which is so long before anybody can play.
    ids.retain(|id| ![0xa781_b89f, 0x490a_d614].contains(id));
    ids.extend([1, 0xabba_16fa, 0xffff]);
    ids.sort_unstable();
    for hides_asserts in [false, true] {
        write(HIDES_ASSERTS, 0, hides_asserts);
        let mut memory = vec![0_u64; 0x40];
        let error = memory.as_mut_ptr() as usize;
        call!(NEW, error => usize);
        let mut filter = MessageFilter::of_game(&MessageSettings { hides_asserts });
        let mut shown = [0; 2];
        for _ in 0..3000 {
            let importance = IMPORTANCES[random.below(4) as usize];
            let id = (random.below(2) == 0).then(|| ids[random.below(ids.len() as u32) as usize]);
            let file = files[random.below(files.len() as u32) as usize];
            let line = lines[random.below(lines.len() as u32) as usize];
            let source = Source { file: file.into(), line };
            let c_file = CString::new(file).unwrap();
            match random.below(20) {
                0 => {
                    filter.hide(&source);
                    // Twice would have to be taken back twice.
                    call!(SHOW, error, c_file.as_ptr(), line => ());
                    call!(HIDE, error, c_file.as_ptr(), line => ());
                }
                1 => {
                    filter.show(&source);
                    call!(SHOW, error, c_file.as_ptr(), line => ());
                }
                2 => {
                    if let Some(id) = id {
                        let is_shown = random.below(2) == 0;
                        if is_shown {
                            filter.hidden.remove(&id)
                        } else {
                            filter.hidden.insert(id)
                        };
                        call!(SET_HIDDEN, error, id, is_shown => ());
                    }
                }
                _ => {}
            }
            let kind = importance as usize;
            let theirs =
                call!(MESSAGE, error, kind, id.unwrap_or(u32::MAX), c"It broke".as_ptr(), c_file.as_ptr(), line => i32);
            let ours = filter.pass(Message { importance, id, text: "It broke".into(), source });
            assert_eq!(ours.is_some(), theirs != 0, "{importance:?} {id:?} {file} {line}");
            let text = REPORTS.take();
            shown[usize::from(theirs != 0)] += 1;
            // The game itself only tells asserts, and errors as such.
            let is_told = ours.is_some() && importance >= Importance::Assert;
            let name = file.rsplit('\\').next().unwrap();
            let id = id.unwrap_or(u32::MAX);
            let expected = is_told.then(|| format!("{name}|{line}|Assert ID: 0x{id:X} Message: It broke"));
            assert_eq!(text, Vec::from_iter(expected));
        }
        assert!(shown.iter().all(|&count| count > 300), "{shown:?}");
    }
    write(HIDES_ASSERTS, 0, false);
}

#[test]
#[ignore = "needs the game"]
fn messages_have_the_same_text() {
    const NEW: usize = 0x1_4199_71f0;
    const MESSAGE: usize = 0x1_4199_72f0;
    const SET_LEAST: usize = 0x1_4199_72d0;
    const LEAST: usize = 0x1_4199_72e0;
    const BEGIN: usize = 0x1_4199_73e0;
    const END: usize = 0x1_4199_7430;
    const SET_HIDDEN: usize = 0x1_4199_7240;
    const SHOW_ALL: usize = 0x1_4199_72b0;
    const TRACE: usize = 0x1_418e_4d50;
    let mut game = game();
    // This also lets Havok write numbers as text.
    game.behaviors();
    // SAFETY: the function gives a number, and what takes its place reads no arguments.
    unsafe { game.replace(TRACE, no_trace as *const c_void) };
    let mut memory = vec![0_u64; 0x40];
    let error = memory.as_mut_ptr() as usize;
    call!(NEW, error, take_report as *const () as usize, 0 => usize);
    let mut filter = MessageFilter::default();
    let mut topics = 0;
    let mut random = Random::new(6);
    let mut told = 0;
    for _ in 0..3000 {
        let [id, line] = [(); 2].map(|()| 1 + random.below(6));
        match random.below(12) {
            0 => {
                filter.begin_topic(id);
                topics += 1;
                call!(BEGIN, error, id => ());
            }
            1 if topics > 0 => {
                filter.end_topic();
                topics -= 1;
                call!(END, error => ());
            }
            2 => {
                let least = random.below(4) as usize;
                filter.least = IMPORTANCES[least];
                call!(SET_LEAST, error, least => ());
                assert_eq!(call!(LEAST, error => i32), least as i32);
            }
            3 => {
                filter.hidden.insert(id);
                call!(SET_HIDDEN, error, id, 0 => ());
            }
            4 => {
                filter.hidden.remove(&id);
                call!(SET_HIDDEN, error, id, 1 => ());
            }
            5 if random.below(4) == 0 => {
                filter.show_all();
                call!(SHOW_ALL, error => ());
            }
            _ => {}
        }
        let number = random.below(4) as usize;
        let id = (random.below(3) != 0).then_some(id);
        let (importance, text) = (IMPORTANCES[number], "It broke");
        call!(MESSAGE, error, number, id.unwrap_or(u32::MAX), c"It broke".as_ptr(), c"Solver.cpp".as_ptr(), line => i32);
        let source = Source { file: "Solver.cpp".into(), line };
        let ours = filter.pass(Message { importance, id, text: text.into(), source });
        let ours = Vec::from_iter(ours.map(|message| message.to_string()));
        assert_eq!(ours, REPORTS.take());
        told += ours.len();
    }
    assert!(told > 500, "{told}");
}

/// Takes the place of `hkError::messageWarning`.
///
/// # Safety
///
/// It needs a text.
unsafe extern "win64" fn take_warning(id: u32, text: *const c_char) {
    // SAFETY: the game gives a text.
    let text = unsafe { CStr::from_ptr(text) }.to_str().unwrap();
    REPORTS.with_borrow_mut(|reports| reports.push(format!("{id:08x} {text}")));
}

#[test]
#[ignore = "needs the game"]
fn problems_of_cloth_have_the_same_text() {
    const DIFFERENT: usize = 0x1_41e1_9110;
    const MISSING: usize = 0x1_41e1_9400;
    const WARNING: usize = 0x1_416d_dfb0;
    const KINDS: [(usize, BufferKind); 7] = [
        (1, BufferKind::Particles),
        (2, BufferKind::OwnParticles),
        (4, BufferKind::Display),
        (5, BufferKind::Static),
        (6, BufferKind::Scratch),
        (7, BufferKind::Shadow),
        (8, BufferKind::StaticShadow),
    ];
    let mut game = game();
    game.havok();
    // SAFETY: what takes its place has the first arguments of `messageWarning`.
    unsafe { game.replace(WARNING, take_warning as *const c_void) };
    // Havok keeps a flag in the lowest bit of the address of a text, so that it has to be even.
    let name = u64::from_le_bytes(*b"Skirt\0\0\0");
    for (number, kind) in KINDS {
        // Each object, with the address of the next one where the game looks for it.
        let definition = [0, 0, (&raw const name) as usize, number];
        let definitions = [0, 0, definition.as_ptr() as usize];
        let data = [0, 0, 0, 0, 0, definitions.as_ptr() as usize];
        let cloth = [0, 0, data.as_ptr() as usize];
        let input = [cloth.as_ptr() as usize];
        let has_failed = Cell::new(0_usize);
        let work = [0, 0, input.as_ptr() as usize, has_failed.as_ptr() as usize];
        for (address, problem) in [(DIFFERENT, BufferProblem::Different), (MISSING, BufferProblem::Missing)] {
            call!(address, work.as_ptr(), 2 => ());
            let Message { id, text, importance, .. } = problem.message(kind, "Skirt");
            assert_eq!(importance, Importance::Warning);
            assert_eq!(REPORTS.take(), [format!("{:08x} {text}", id.unwrap())]);
        }
    }
}
