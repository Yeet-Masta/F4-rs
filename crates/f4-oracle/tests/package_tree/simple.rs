//! `f4_ai`'s simplest procedures against the game's.

use std::{
    cell::{Cell as Flag, RefCell},
    ffi::c_void,
};

use f4_ai::packages::{
    places::{Area, Fixed, Presence, Space, Spot, Surroundings},
    rules::flags::Manner,
    tree::{
        Outcome, Turn,
        behavior::{Person, Request},
        simple::{HoldPosition, Wait, be_done},
    },
};
use f4_core::random::Random;
use f4_forms::{FormId, Link, cell::Cell, keyword::Keyword, quest::Quest, world::World};
use f4_oracle::{game::Game, records::GameForm};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{PROCESS, function, made_up_world, room, write};

/// Where a context says that a procedure is finished, and that it succeeded, and where the shared part says that the
/// package is done.
const IS_FINISHED: usize = 0x10;
const HAS_SUCCEEDED: usize = 0x11;
const IS_DONE: usize = 0x30;

/// A procedure of the game, with everything that it gets.
struct Theirs {
    procedure: usize,
    state: usize,
    context: usize,
    shared: usize,
    actor: usize,
}

impl Theirs {
    fn new() -> Self {
        let (procedure, state, context, shared, actor) = (room(7), room(4), room(3), room(7), room(0x92));
        // SAFETY: there is so much room, and these are the places of the original's classes.
        unsafe {
            write(actor, PROCESS, room(0x20));
            write(shared, 0, actor);
            write(shared, 0x18, room(6));
            write(context, 0, [shared, state]);
            write(procedure, 8, room(4));
            // The inputs are there and not their numbers.
            write(procedure, 0x20, true);
        }
        Self { procedure, state, context, shared, actor }
    }

    /// Gives an input to the procedure, or 0 for none.
    fn set_input(&self, place: usize, input: usize) {
        // SAFETY: the list has room for four.
        unsafe { write(GameForm { address: self.procedure }.get(8), place * 8, input) };
    }

    /// Calls `Process`, and gives how it went and whether the package is done.
    fn go_on(&self, game: &Game, process: usize) -> (Outcome, bool) {
        let context = GameForm { address: self.context };
        // SAFETY: the signature is that of the original, and the flags are there.
        unsafe {
            write(self.context, IS_FINISHED, [false, false]);
            game.function::<unsafe extern "win64" fn(usize, usize)>(process)(self.procedure, self.context);
            let outcome = match (context.get(IS_FINISHED), context.get(HAS_SUCCEEDED)) {
                (false, _) => Outcome::Continues,
                (true, true) => Outcome::Succeeded,
                (true, false) => Outcome::Failed,
            };
            (outcome, GameForm { address: self.shared }.get(IS_DONE))
        }
    }
}

thread_local! {
    static IS_MOVING: Flag<bool> = const { Flag::new(false) };
    /// What the fight was told: the places to hold.
    static HELD: RefCell<Vec<[usize; 3]>> = const { RefCell::new(Vec::new()) };
}

/// Somebody who only counts how often they were told to stop.
#[derive(Default)]
struct Walker {
    stops: u32,
}

impl Person for Walker {
    fn manner(&mut self) -> &mut Manner {
        unimplemented!()
    }

    fn reconsider_combat(&mut self) {}

    fn is_fighting(&mut self) -> bool {
        false
    }

    fn has_weapon_drawn(&self) -> bool {
        false
    }

    fn follows_player(&mut self) -> bool {
        false
    }

    fn request(&mut self, request: Request) {
        assert_eq!(request, Request::StopMoving);
        self.stops += 1;
    }
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_wait_as_long() {
    const WAIT: usize = 0x1_4071_4000;
    const LEVEL: usize = 0x1_40db_8920;
    const MOVES: usize = 0x1_40db_86e0;
    unsafe extern "win64" fn level(_: usize) -> i32 {
        0
    }
    unsafe extern "win64" fn is_moving(_: usize) -> bool {
        IS_MOVING.get()
    }

    let mut game = made_up_world();
    // SAFETY: both functions only take the actor, and nothing else here calls them.
    unsafe {
        game.replace(LEVEL, level as *const c_void);
        game.replace(MOVES, is_moving as *const c_void);
    }
    // SAFETY: the signature is that of the original, and what it makes has the time there.
    let begins: f32 = unsafe {
        const NEW: usize = 0x1_406b_e200;
        GameForm { address: game.function::<unsafe extern "win64" fn() -> usize>(NEW)() }.get(8)
    };
    assert_eq!(Wait::default().seconds_left, begins);

    let mut finished = 0;
    for seed in 1..2000 {
        let mut random = Random::new(seed);
        let theirs = Theirs::new();
        let mut ours = Wait::default();
        let seconds = match random.below(6) {
            0 => None,
            1 => Some(0.0),
            2 => Some(-1.0),
            3 => Some(0.5),
            _ => Some(random.between(0.0, 3.0)),
        };
        let stands = [None, Some(false), Some(true)][random.below(3) as usize];
        // SAFETY: there is so much room, and inputs have their values at these places.
        unsafe {
            write(theirs.state, 8, ours.seconds_left);
            if let Some(seconds) = seconds {
                let input = room(3);
                write(input, 0x10, seconds);
                theirs.set_input(0, input);
            }
            if let Some(stands) = stands {
                let input = room(3);
                write(input, 8, u8::from(stands) << 1);
                theirs.set_input(1, input);
            }
        }
        for _ in 0..30 {
            let passed = [0.25, random.between(0.0, 1.0)][random.below(2) as usize];
            let is_moving = random.below(2) == 0;
            let mut walker = Walker::default();
            let outcome = ours.go_on(seconds, stands, is_moving, passed, &mut walker);

            IS_MOVING.set(is_moving);
            super::range::take_stops();
            // SAFETY: the time that has passed is there.
            unsafe { write(theirs.shared, 0x28, passed) };
            assert_eq!((outcome, false), theirs.go_on(&game, WAIT), "seed {seed}");
            assert_eq!(walker.stops, super::range::take_stops(), "seed {seed}");
            // SAFETY: how long is left is there.
            let left: f32 = unsafe { GameForm { address: theirs.state }.get(8) };
            assert_eq!(ours.seconds_left.to_bits(), left.to_bits(), "seed {seed}");
            finished += u32::from(outcome == Outcome::Succeeded);
        }
    }
    assert!(finished > 1000);
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn to_be_done_ends_the_package() {
    const DONE: usize = 0x1_406c_0d60;
    let game = made_up_world();
    let theirs = Theirs::new().go_on(&game, DONE);
    let mut turn = Turn::default();
    assert_eq!((be_done(&mut turn), turn.is_done), theirs);
    assert_eq!(turn, Turn { is_done: true, ..Turn::default() });
}

/// A world with nothing in it.
struct Nothing;

impl Surroundings for Nothing {
    fn reference(&self, _: FormId) -> Option<ReferenceKey> {
        None
    }

    fn id(&self, _: ReferenceKey) -> Option<FormId> {
        None
    }

    fn presence(&self, _: ReferenceKey) -> Option<Presence> {
        None
    }

    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }

    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }

    fn package_start(&self, _: ReferenceKey) -> Spot {
        Spot { position: Vec3::ZERO, heading: 0.0, space: None }
    }

    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn space(&self, _: Link<Cell>) -> Option<Space> {
        None
    }

    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ZERO
    }

    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }

    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }

    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

/// An area with a number. It is valid if it is in some space.
fn area(number: u32, is_valid: bool) -> Area {
    let space = is_valid.then(|| Space::Room(Link::new(FormId(0x800))));
    Area::Fixed(Fixed {
        position: Vec3::X * number as f32,
        space,
        radius: 64.0,
        heading: None,
        prefers_soft_path: false,
    })
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_hold_the_same_positions() {
    const HOLD: usize = 0x1_406e_3ef0;
    const TELL: usize = 0x1_408a_0c10;
    const FIGHT: usize = 0x328;
    /// What the game has for an area here: its table of functions, whether it is valid, and its number.
    type Place = [usize; 3];
    unsafe extern "win64" fn is_valid(place: *const Place) -> bool {
        // SAFETY: the game passes one of these.
        unsafe { (*place)[1] != 0 }
    }
    unsafe extern "win64" fn no_name(_: usize) -> *const usize {
        &0
    }
    unsafe extern "win64" fn place_of(input: *const [usize; 2], _: usize) -> usize {
        // SAFETY: the game passes the input of the test, which has its place there.
        unsafe { (*input)[1] }
    }
    unsafe extern "win64" fn tell(_: usize, _: usize, hold: usize, preferred: usize, until: usize) {
        HELD.with_borrow_mut(|held| held.push([hold, preferred, until]));
    }

    let mut game = made_up_world();
    // SAFETY: the signature is that of the original.
    unsafe { game.replace(TELL, tell as *const c_void) };
    let (place_class, input_class) = (room(24), room(2));
    // SAFETY: there is so much room.
    unsafe {
        write(place_class, 0x98, function(is_valid as *const c_void));
        write(place_class, 0xb8, function(no_name as *const c_void));
        write(input_class, 8, function(place_of as *const c_void));
    }
    // SAFETY: only for a place from below, which has its number there.
    let number = |place: usize| unsafe { GameForm { address: place }.get::<usize>(0x10) as u32 };
    let number_of = |place: usize| (place != 0).then(|| number(place));
    let mut told_often = 0;
    for seed in 1..1000 {
        let mut random = Random::new(seed);
        let theirs = Theirs::new();
        let mut ours = HoldPosition::default();
        for frame in 0..12 {
            // What the three inputs stand for now: nothing, or an area that is valid or not.
            let choices: [Option<bool>; 3] =
                std::array::from_fn(|_| [None, Some(false), Some(random.below(2) == 0)][random.below(3) as usize]);
            let number = |place: usize| frame * 3 + place as u32;
            for (place, choice) in choices.into_iter().enumerate() {
                let found = choice.map_or(0, |is_valid| {
                    let found = room(3);
                    // SAFETY: there is so much room.
                    unsafe { write(found, 0, [place_class, usize::from(is_valid), number(place) as usize]) };
                    found
                });
                let input = room(3);
                // SAFETY: as above. Lists of inputs have a pointer to a later part of them.
                unsafe { write(input, 0, [input_class, found]) };
                theirs.set_input(place, if choice.is_none() && seed % 2 == 0 { 0 } else { input + 8 });
            }
            let is_fighting = random.below(3) != 0;
            // SAFETY: an actor has its fight there.
            unsafe { write(theirs.actor, FIGHT, usize::from(is_fighting)) };
            // A place can also become invalid later.
            if random.below(3) == 0 {
                for (offset, area) in
                    [(8, &mut ours.hold), (0x10, &mut ours.preferred), (0x18, &mut ours.until_engaged)]
                {
                    // SAFETY: what is remembered has its places there, which are those from above.
                    unsafe {
                        let place = GameForm { address: theirs.state }.get::<usize>(offset);
                        if place != 0 {
                            write(place, 8, 0_usize);
                        }
                    }
                    if let Some(Area::Fixed(fixed)) = area {
                        fixed.space = None;
                    }
                }
            }

            let mut told = Vec::new();
            let numbers = |held: &HoldPosition| {
                [&held.hold, &held.preferred, &held.until_engaged].map(|area| match area {
                    Some(Area::Fixed(fixed)) => Some(fixed.position.x as u32),
                    _ => None,
                })
            };
            let outcome = ours.go_on(
                &Nothing,
                |place| choices[place].map(|is_valid| area(number(place), is_valid)),
                |held| told.extend(is_fighting.then(|| numbers(held))),
            );
            HELD.take();
            assert_eq!((outcome, false), theirs.go_on(&game, HOLD), "seed {seed}, frame {frame}");
            let their_told: Vec<_> = HELD.take().into_iter().map(|held| held.map(number_of)).collect();
            assert_eq!(told, their_told, "seed {seed}, frame {frame}");
            // SAFETY: what is remembered has its places there.
            let remembered: [usize; 3] = unsafe { GameForm { address: theirs.state }.get(8) };
            assert_eq!(numbers(&ours), remembered.map(number_of), "seed {seed}, frame {frame}");
            told_often += told.len();
        }
    }
    assert!(told_often > 1000);
}

/// What the game reads from our data, it writes again as the same bytes.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn saves_have_the_same_positions_and_waits() {
    const LOAD_POSITIONS: usize = 0x1_406e_4430;
    const SAVE_POSITIONS: usize = 0x1_406e_42c0;
    const LOAD_WAIT: usize = 0x1_4071_42e0;
    const SAVE_WAIT: usize = 0x1_4071_4280;
    type Function = unsafe extern "win64" fn(usize, usize, usize);

    /// Stands for the list of numbers in a save. No area here is in a cell, so it is only asked for 0.
    unsafe extern "win64" fn no_number(_: usize, number: u32) -> u32 {
        assert_eq!(number, 0);
        0
    }

    let mut game = made_up_world();
    for address in [0x1_40cd_b160, 0x1_40cd_b310] {
        // SAFETY: both have this signature, and nothing else here calls them.
        unsafe { game.replace(address, no_number as *const c_void) };
    }
    let again = |ours: &[u8], load: usize, save: usize| {
        let (state, loaded, saved, bytes) = (room(4), room(0x20), room(0x20), vec![0_u8; 0x400]);
        // SAFETY: the signatures are those of the original. The buffers have their data, how much there is or may be,
        // and the position at these places.
        unsafe {
            write(loaded, 8, ours.as_ptr().expose_provenance());
            write(loaded, 0x20, ours.len() as u32);
            game.function::<Function>(load)(state, loaded, 0);
            assert_eq!(GameForm { address: loaded }.get::<u32>(0x24) as usize, ours.len());
            write(saved, 8, bytes.as_ptr().expose_provenance());
            write(saved, 0x10, bytes.len() as u32);
            game.function::<Function>(save)(state, saved, 0);
            let saved = GameForm { address: saved };
            std::slice::from_raw_parts(saved.get::<*const u8>(8), saved.get::<u32>(0x14) as usize).to_vec()
        }
    };
    let mut random = Random::new(5);
    for case in 0..64 {
        let mut area = |bit: u32| {
            (case & bit != 0).then(|| {
                Area::Fixed(Fixed {
                    position: Vec3::from_array([(); 3].map(|()| random.between(-500.0, 500.0))),
                    space: None,
                    radius: random.between(0.0, 500.0),
                    heading: (case & 8 != 0).then(|| random.angle()),
                    prefers_soft_path: case & 16 != 0,
                })
            })
        };
        let ours = HoldPosition { hold: area(1), preferred: area(2), until_engaged: area(4) };
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        ours.save(&Nothing, &mut writer);
        let data = writer.finish();
        assert_eq!(again(&data, LOAD_POSITIONS, SAVE_POSITIONS), data);
        let mut reader = Reader::new(&data, &numbers, 68);
        assert_eq!(HoldPosition::load(&Nothing, &mut reader).unwrap(), ours);
        reader.finish().unwrap();

        let ours = Wait { seconds_left: random.between(-1.0, 100.0) };
        let mut writer = Writer::new(&mut numbers);
        ours.save(&mut writer);
        let data = writer.finish();
        assert_eq!(again(&data, LOAD_WAIT, SAVE_WAIT), data);
        assert_eq!(Wait::load(&mut Reader::new(&data, &numbers, 68)).unwrap(), ours);
    }
}
