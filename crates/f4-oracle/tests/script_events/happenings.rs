//! Lets the game's own handler of basic events hear what happens, and compares what it tells scripts.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr,
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_oracle::game::game;
use f4_script::{
    Handle, Value,
    happening::{
        Happening::{self, *},
        Plain, Player, With, Workshop as Built,
    },
};

use super::{
    original::{self, Original, Variable, get, memory},
    owned,
    world::World,
};

thread_local! {
    /// What the game told scripts.
    static TOLD: RefCell<Vec<Told>> = RefCell::default();
    /// The machine of the original, which knows what its variables mean.
    static ORIGINAL: Cell<*const c_void> = const { Cell::new(ptr::null()) };
}

/// What somebody is told.
#[derive(Debug, PartialEq)]
enum Told {
    Event {
        target: Handle,
        /// Whether aliases and effects are told too.
        and_related: bool,
        name: String,
        arguments: Vec<Value>,
    },
    /// The thing gets its scripts.
    Attached(Handle),
    /// They begin anew.
    Reset(Handle),
    /// They go away.
    Forgotten(Handle),
}

extern "win64" fn zero() -> usize {
    0
}

extern "win64" fn one() -> usize {
    1
}

/// Stands in for `IObjectHandlePolicy::GetHandleForObject`.
extern "win64" fn handle_of(_: usize, _: u32, form: usize) -> u64 {
    Handle::Form(FormId(get(form, NUMBER))).bits()
}

fn tell(target: u64, and_related: bool, name: *const usize, arguments: usize) {
    /// Where a `std::function` has the address of what it calls, and the place of the call in its table.
    const TARGET: usize = 0x18;
    const CALL: usize = 2 * size_of::<usize>();

    let closure: usize = get(arguments, TARGET);
    // A `BSScrapArray`: its heap, its items, and how many there can be and are.
    let mut array = [0_usize; 8];
    let call: usize = get(get::<usize>(closure, 0), CALL);
    assert!(call!(call, closure, array.as_mut_ptr() => bool));
    // SAFETY: the test keeps the machine until the game has told all.
    let original = unsafe { &*ORIGINAL.get().cast::<Original<'static>>() };
    let value = |index| original.value(&get::<Variable>(array[1], index * size_of::<Variable>()));
    let arguments = (0..array[3] as u32 as usize).map(value).collect();
    let target = Handle::from_bits(target).unwrap();
    let event = Told::Event { target, and_related, name: original::text(name), arguments };
    TOLD.with_borrow_mut(|told| told.push(event));
}

/// Stands in for `GameVM::SendEventToObjectAndRelated`.
extern "win64" fn tell_related(_: usize, target: u64, name: *const usize, arguments: usize) {
    tell(target, true, name, arguments);
}

/// Stands in for `VirtualMachine::SendEvent`.
extern "win64" fn tell_one(_: usize, target: u64, name: *const usize, arguments: usize) {
    tell(target, false, name, arguments);
}

fn note(told: fn(Handle) -> Told, target: u64) {
    TOLD.with_borrow_mut(|all| all.push(told(Handle::from_bits(target).unwrap())));
}

/// Stands in for `ObjectBindPolicy::InitScripts`.
extern "win64" fn attach(_: usize, target: u64) {
    note(Told::Attached, target);
}

/// Stands in for `VirtualMachine::ResetAllBoundObjects`.
extern "win64" fn reset(_: usize, target: u64) {
    note(Told::Reset, target);
}

/// Stands in for `GameVM::ForceReleaseObject`.
extern "win64" fn forget(_: usize, target: u64) {
    note(Told::Forgotten, target);
}

/// The start of what this test changes in the game. It is put back at the end, as other tests need it.
struct Before(Vec<(usize, [u8; Self::SIZE])>);

impl Before {
    /// More than a jump to another function needs.
    const SIZE: usize = 0x10;

    fn new(places: &[usize]) -> Self {
        Self(places.iter().map(|&place| (place, get(place, 0))).collect())
    }
}

impl Drop for Before {
    fn drop(&mut self) {
        for &(place, bytes) in &self.0 {
            // SAFETY: the image is writable, and the test still has the game to itself.
            unsafe { *(place as *mut [u8; Self::SIZE]) = bytes };
        }
    }
}

/// Where a form has its number.
const NUMBER: usize = 0x14;

/// A person, as far as the handler looks at it. All of its virtual functions give 0.
fn person(number: u32) -> usize {
    /// Where a form has its type, and a reference the number of those who have it.
    const KIND: usize = 0x1a;
    const COUNT: usize = 0x28;
    const ACTOR: u8 = 0x41;

    let (form, table) = (memory(0x400), memory(0x2000));
    // SAFETY: memory of the test.
    unsafe {
        for place in 0..0x400 {
            *((table + place * size_of::<usize>()) as *mut *const c_void) = zero as _;
        }
        for base in [0, 0x20] {
            *((form + base) as *mut usize) = table;
        }
        *((form + NUMBER) as *mut u32) = number;
        *((form + KIND) as *mut u8) = ACTOR;
        *((form + COUNT) as *mut u32) = 100;
    }
    form
}

const A: Handle = Handle::Form(FormId(0x100));
const B: Handle = Handle::Form(FormId(0x101));
const C: Handle = Handle::Form(FormId(0x102));
const PLAYER: Handle = Handle::Form(FormId(0x14));

/// What the game sends, in words of 64 bits.
#[derive(Clone, Copy)]
enum Word {
    /// The form of a handle.
    Form(Handle),
    /// Two numbers.
    Pair(u32, u32),
}
use Word::{Form, Pair};

const NOTHING: Word = Pair(0, 0);

/// A function of the original, what it gets, and what that means.
type Case = (usize, Vec<Word>, Happening);

/// The cases that do not say what would have to be tried in several ways.
fn simple_cases() -> Vec<Case> {
    let plain = |thing, what| Happening::Plain { thing, what };
    let with = |what| Happening::With { thing: A, other: Some(B), what };
    let (a, b, c) = (Form(A), Form(B), Form(C));
    let item = Handle::Item { owner: FormId(0x800), item: 3 };
    let flag = |yes: bool| Pair(yes.into(), 0);
    let workshop = |what| Workshop { workshop: A, object: B, what };

    vec![
        (0x1_4145_8a60, vec![a], plain(A, Plain::LocationLoaded)),
        (0x1_4145_8b90, vec![a], plain(A, Plain::CompanionDismissed)),
        (0x1_4145_8cc0, vec![a], Player(Player::BuiltRobot(Some(A)))),
        (0x1_4145_8cc0, vec![NOTHING], Player(Player::BuiltRobot(None))),
        (0x1_4145_8e40, vec![a], Player(Player::EnteredVertibird(Some(A)))),
        (0x1_4145_8fb0, vec![Pair(42.5_f32.to_bits(), 0)], Player(Player::Fell(42.5))),
        (0x1_4145_9130, vec![a], Player(Player::Fired(Some(A)))),
        (0x1_4145_92b0, vec![a], Player(Player::HealedFollower(Some(A)))),
        (0x1_4145_9420, vec![a, b], Player(Player::ChangedItem(Some(A), Some(B)))),
        (0x1_4145_95a0, vec![a, b], Player(Player::ChangedRobot(Some(A), Some(B)))),
        (0x1_4145_9720, vec![], Player(Player::Swam)),
        (0x1_4145_9860, vec![a], Player(Player::UsedWorkbench(Some(A)))),
        (0x1_4145_99d0, vec![a], Player(Player::CouldConvince(Some(A)))),
        (0x1_4145_9b40, vec![Pair(1, 2)], Player(Player::ChangedDifficulty(1, 2))),
        (0x1_4145_9e50, vec![a, b], with(With::Activated)),
        (0x1_4145_9e50, vec![a, NOTHING], Happening::With { thing: A, other: None, what: With::Activated }),
        (0x1_4145_9fc0, vec![a, b, c], LocationChanged { person: A, from: Some(B), to: Some(C) }),
        (0x1_4145_a140, vec![a, Pair(0x800, 0)], plain(A, Plain::Read)),
        (0x1_4145_a140, vec![a, Pair(0x800, 3)], plain(item, Plain::Read)),
        (0x1_4145_a3e0, vec![a, flag(true)], plain(A, Plain::CellAttached)),
        (0x1_4145_a3e0, vec![a, flag(false)], plain(A, Plain::CellDetached)),
        (0x1_4145_a610, vec![a, b, Pair(2, 9)], CombatChanged { fighter: A, enemy: Some(B), state: 2 }),
        (0x1_4145_a910, vec![a], plain(A, Plain::CommandsBegan)),
        (0x1_4145_aa40, vec![a], plain(A, Plain::CommandsEnded)),
        (0x1_4145_acf0, vec![a, b, flag(false)], Died { victim: A, killer: Some(B), is_dead: false }),
        (0x1_4145_acf0, vec![a, b, flag(true)], Died { victim: A, killer: Some(B), is_dead: true }),
        (0x1_4145_acf0, vec![a, NOTHING, flag(true)], Died { victim: A, killer: None, is_dead: true }),
        (0x1_4145_b020, vec![a, b], Spared { victim: A, killer: Some(B) }),
        (0x1_4145_b190, vec![a, Pair(5, 6)], DestructionChanged { object: A, from: 5, to: 6 }),
        (0x1_4145_b310, vec![a], plain(A, Plain::BleedoutBegan)),
        (0x1_4145_b440, vec![a], plain(A, Plain::SneakingBegan)),
        (0x1_4145_b570, vec![a], plain(A, Plain::EscortWaitBegan)),
        (0x1_4145_b6a0, vec![a], plain(A, Plain::EscortWaitEnded)),
        (0x1_4145_b7d0, vec![a, b], with(With::FurnitureLeft)),
        (0x1_4145_b940, vec![a, b, Pair(0, 0)], with(With::SatDown)),
        (0x1_4145_b940, vec![a, b, Pair(1, 0)], with(With::GotUp)),
        (0x1_4145_bad0, vec![a, flag(true)], plain(A, Plain::Grabbed)),
        (0x1_4145_bad0, vec![a, flag(false)], plain(A, Plain::Released)),
        (0x1_4145_bc20, vec![a, flag(true)], ConsciousnessChanged { person: A, is_unconscious: true }),
        (0x1_4145_bc20, vec![a, flag(false)], ConsciousnessChanged { person: A, is_unconscious: false }),
        (0x1_4145_bf30, vec![], Player(Player::LoadedGame)),
        (0x1_4145_c1c0, vec![a], plain(A, Plain::LockChanged)),
        (0x1_4145_c2f0, vec![Pair(0x100, 1)], plain(A, Plain::Loaded)),
        (0x1_4145_c2f0, vec![Pair(0x100, 0)], plain(A, Plain::Unloaded)),
        (0x1_4145_c4c0, vec![a, Pair(0, 0)], plain(A, Plain::MoveFailed)),
        (0x1_4145_c4c0, vec![a, Pair(1, 0)], plain(A, Plain::MoveEnded)),
        (0x1_4145_c4c0, vec![a, Pair(2, 0)], plain(A, Plain::MoveAlmostEnded)),
        (0x1_4145_c750, vec![a], plain(A, Plain::DialogueTargeted)),
        (0x1_4145_c880, vec![a, b, flag(true)], with(With::Opened)),
        (0x1_4145_c880, vec![a, b, flag(false)], with(With::Closed)),
        (0x1_4145_ca00, vec![a], plain(A, Plain::PickpocketFailed)),
        (0x1_4145_ce60, vec![a], plain(A, Plain::Reset)),
        (0x1_4145_cfc0, vec![a, Pair(0x800, 3)], Sold { item, seller: Some(A) }),
        (0x1_4145_d2a0, vec![a], plain(A, Plain::RaceChanged)),
        (0x1_4145_d3d0, vec![a, b, Pair(1, 0)], with(With::TrapLeft)),
        (0x1_4145_d660, vec![a, b], with(With::Entered)),
        (0x1_4145_d7c0, vec![a, b], with(With::Left)),
        (0x1_4145_d920, vec![a, b], workshop(Built::Destroyed)),
        (0x1_4145_db70, vec![a, b], workshop(Built::Moved)),
        (0x1_4145_ddb0, vec![a, b], workshop(Built::Placed)),
        (0x1_4145_dff0, vec![a, b], workshop(Built::Repaired)),
        (0x1_4145_e230, vec![a, b], workshop(Built::Grabbed)),
        (0x1_4145_e470, vec![a], plain(A, Plain::PowerLost)),
        (0x1_4145_e5b0, vec![a, b], with(With::Powered)),
        (0x1_4145_e720, vec![a, b, c], SettlerSent { settler: A, to: Some(B), reason: Some(C) }),
    ]
}

/// All cases.
fn cases() -> Vec<Case> {
    let (a, b) = (Form(A), Form(B));
    let effect = Handle::Effect { target: FormId(0x101), effect: 5 };
    let flag = |yes: bool| Pair(yes.into(), 0);
    let number = |number: f32| number.to_bits();

    let mut cases = simple_cases();
    for yes in [true, false] {
        cases.extend([
            (0x1_4145_9cc0, vec![a, flag(yes)], RadioDetected { transmitter: A, is_detected: yes }),
            (0x1_4145_e8a0, vec![a, flag(yes)], WorkshopMode { workshop: A, is_beginning: yes }),
        ]);
        for is_partial in [true, false] {
            let flags = Pair(u32::from(yes) | u32::from(is_partial) << 8, 0);
            let limb = LimbChanged { person: A, limb: Some(B), is_crippled: yes, is_partial };
            cases.push((0x1_4145_bda0, vec![a, b, flags], limb));
        }
    }
    for (address, is_done) in [(0x1_4145_a790, true), (0x1_4145_ab70, false)] {
        let command = Command { follower: A, target: Some(B), command: 4, is_done };
        cases.push((address, vec![a, b, Pair(4, 9)], command));
    }
    for (begins, is_over) in [(0x1_0000, false), (0, true)] {
        // The one from whom it is comes first here.
        let what = Effect { effect, target: Some(B), caster: Some(A), is_over };
        cases.push((0x1_4145_87b0, vec![a, b, Pair(begins | 5, 0)], what));
    }
    for (is_first, motion) in [(true, 6), (false, 3)] {
        let hit = TrapHit {
            trap: A,
            victim: Some(B),
            velocity: [1.0, 2.0, 3.0],
            position: [4.0, 5.0, 6.0],
            material: 7,
            is_first,
            motion,
        };
        let words = vec![
            a,
            b,
            NOTHING,
            NOTHING,
            Pair(number(1.0), number(2.0)),
            Pair(number(3.0), 0),
            Pair(number(4.0), number(5.0)),
            Pair(number(6.0), 0),
            Pair(7, motion as u32),
            flag(is_first),
        ];
        cases.push((0x1_4145_d3d0, words, hit));
    }
    cases
}

/// What the port tells scripts, with what it says to do besides that.
fn ours(happening: Happening) -> Vec<Told> {
    let related = |_| vec![f4_script::Related { target: PLAYER, names_sender: false }];
    let events = happening.events(PLAYER, related).into_iter().map(|event| Told::Event {
        target: event.target,
        and_related: !event.also.is_empty(),
        name: event.name.to_string(),
        arguments: event.arguments,
    });
    let events = events.collect::<Vec<_>>();
    let (before, after) = match happening {
        Effect { effect, is_over: false, .. } => (Some(Told::Attached(effect)), None),
        Effect { effect, is_over: true, .. } => (None, Some(Told::Forgotten(effect))),
        Happening::Plain { thing, what: Plain::Reset } => (Some(Told::Reset(thing)), None),
        _ => (None, None),
    };
    before.into_iter().chain(events).chain(after).collect()
}

/// What is told without what does not matter: how names are spelled, and whether aliases and effects of an item are told,
/// as items have none.
fn plain(mut told: Vec<Told>) -> Vec<Told> {
    for told in &mut told {
        if let Told::Event { target, and_related, name, arguments } = told {
            *and_related &= !matches!(target, Handle::Item { .. });
            name.make_ascii_lowercase();
            for argument in arguments {
                if let Value::Object { class, .. } = argument {
                    *class = Name::new(&class.to_lowercase());
                }
            }
        }
    }
    told
}

#[test]
#[ignore = "needs the game's executable and scripts"]
fn what_happens_is_told_the_same() {
    /// `PlayerCharacter`, of whom there is one.
    const THE_PLAYER: usize = 0x1_45aa_4388;
    /// Where a `GameVM` has its policy for handles.
    const HANDLES: usize = 0x1e0;

    let replaced: [(usize, *const c_void); 5] = [
        (0x1_4137_4fb0, tell_related as _),
        (0x1_4273_5d50, tell_one as _),
        (0x1_4131_bee0, attach as _),
        (0x1_4273_4530, reset as _),
        (0x1_4137_3930, forget as _),
    ];
    let mut game = game();
    let places = replaced.iter().map(|(place, _)| *place).chain([THE_PLAYER]);
    let _before = Before::new(&places.collect::<Vec<_>>());
    for (place, function) in replaced {
        // SAFETY: all have the signatures of the original, as far as they use them.
        unsafe { game.replace(place, function) };
    }
    // SAFETY: a global variable of the game.
    unsafe { *game.global::<usize>(THE_PLAYER) = person(0x14) };
    let world = World::with_files(&mut game, owned::files());
    let original = &world.both.original;
    ORIGINAL.set((&raw const *original).cast());
    for (number, name) in [(0x6b, "Location"), (0x90, "ObjectMod"), (0x62, "ActorValue"), (0x4, "Keyword")] {
        original.register(number, name);
    }
    let handles: usize = get(get::<usize>(original.machine, 0x90), 0);
    // SAFETY: tables and fields of objects that the test has made.
    unsafe {
        for (place, function) in [(1, one as *const c_void), (7, handle_of as _), (8, zero as _)] {
            *((handles + place * size_of::<usize>()) as *mut *const c_void) = function;
        }
        *((original.keeper + HANDLES) as *mut usize) = handles;
    }

    // `BasicEventHandler`, which has one base class for each kind of event.
    let handler = memory(0x1000);
    call!(0x1_4145_73c0, handler, original.keeper => usize);
    let listens_with = |base: &usize, address: usize| {
        let table: usize = get(handler, *base);
        (0x1_4000_0000..0x1_5000_0000).contains(&table) && get::<usize>(table, size_of::<usize>()) == address
    };
    let forms = [(A, person(0x100)), (B, person(0x101)), (C, person(0x102))];
    let cases = cases();
    for (address, words, happening) in &cases {
        let base = (0..0x1000).step_by(size_of::<usize>()).find(|base| listens_with(base, *address)).unwrap();
        let event = memory(0x100);
        for (place, word) in words.iter().enumerate() {
            let word = match *word {
                Form(handle) => forms.iter().find(|(known, _)| *known == handle).unwrap().1,
                Pair(low, high) => low as usize | (high as usize) << 32,
            };
            // SAFETY: memory of the test.
            unsafe { *((event + place * size_of::<usize>()) as *mut usize) = word };
        }
        call!(*address, handler + base, event, 0 => usize);
        assert_eq!(plain(ours(*happening)), plain(TOLD.take()), "{happening:?}");
        // `RemoveAllBoundObjects`, which belongs to the second base class of the machine. Otherwise an argument would be
        // the script that the case before made, if that one extends the class that is wanted now.
        for (handle, _) in &forms {
            call!(0x1_4273_81f0, original.machine + 0x10, handle.bits() => usize);
        }
    }
    println!("{} cases", cases.len());
}
