//! Saves of the helpers: the game and we write the same, and read the same out of it.

use std::{cell::RefCell, ffi::c_void};

use f4_forms::{Any, Link, form::FormId};
use f4_navigation::{
    avoid::{others::Errand, saved::AvoidArchive},
    walk::saved::Archive,
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::original::{Address, answer, bits, get, object, put};

/// A value in a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// The bits of a number. 0 has no sign here.
    Number(u32),
    Whole(u32),
    Flag(bool),
    Person(u32),
    Place([u32; 3]),
    Door(u32),
    Locks,
    Request,
    Path,
}

/// What a save says of doors and locks before they write themselves.
pub const KIND: u32 = 77;

/// A save that is read from its start, or written to its end.
#[derive(Clone, Debug, Default)]
pub struct Tape {
    values: Vec<Value>,
    place: usize,
    is_read: bool,
    /// Whether something else was wanted than there is.
    is_broken: bool,
    /// What is there beside the numbers when it is read.
    world: World,
}

/// What belongs to somebody who is loaded, and is no part of what the helpers write.
#[derive(Clone, Debug, Default)]
pub struct World {
    pub errand: Option<Errand<u32>>,
    pub radius: Option<f32>,
    /// Where the game has the request and the path.
    pub request: usize,
    pub path: usize,
}

macro_rules! next {
    ($tape:expr, $kind:ident) => {{
        let value = $tape.values.get($tape.place).copied();
        $tape.place += 1;
        match value {
            Some(Value::$kind(value)) => value,
            _ => {
                $tape.is_broken = true;
                Default::default()
            }
        }
    }};
    ($tape:expr, =$value:expr) => {{
        let value = $tape.values.get($tape.place).copied();
        $tape.place += 1;
        $tape.is_broken |= value != Some($value);
    }};
}

fn number_bits(value: f32) -> u32 {
    (value + 0.0).to_bits()
}

impl Archive for Tape {
    fn version(&self) -> u32 {
        33
    }

    fn number(&mut self, value: &mut f32) {
        if self.is_read {
            *value = f32::from_bits(next!(self, Number));
        } else {
            self.values.push(Value::Number(number_bits(*value)));
        }
    }

    fn whole(&mut self, value: &mut u32) {
        if self.is_read { *value = next!(self, Whole) } else { self.values.push(Value::Whole(*value)) }
    }

    fn flag(&mut self, value: &mut bool) {
        if self.is_read { *value = next!(self, Flag) } else { self.values.push(Value::Flag(*value)) }
    }
}

impl Tape {
    fn mark(&mut self, value: Value) {
        if self.is_read { next!(self, =value) } else { self.values.push(value) }
    }
}

impl AvoidArchive<u32> for Tape {
    fn errand(&mut self, errand: &mut Option<Errand<u32>>) {
        self.mark(Value::Request);
        if self.is_read {
            errand.clone_from(&self.world.errand);
        }
    }

    fn radius(&mut self, radius: &mut Option<f32>) {
        self.mark(Value::Request);
        if self.is_read {
            *radius = self.world.radius;
        }
    }

    fn path(&mut self) {
        self.mark(Value::Path);
    }

    fn person(&mut self, who: &mut u32) {
        if self.is_read { *who = next!(self, Person) } else { self.values.push(Value::Person(*who)) }
    }

    fn place(&mut self, position: &mut Vec3) {
        if self.is_read {
            *position = Vec3::from(next!(self, Place).map(f32::from_bits));
        } else {
            self.values.push(Value::Place(bits(*position)));
        }
    }

    fn door(&mut self, door: &mut Option<Link<Any>>) {
        let mut kind = if door.is_some() { KIND } else { 0 };
        self.whole(&mut kind);
        if kind == 0 {
            *door = None;
        } else if self.is_read {
            *door = Some(Link::new(FormId(next!(self, Door))));
        } else {
            self.values.extend(door.map(|door| Value::Door(door.id.0)));
        }
    }

    fn locks(&mut self, has_locks: &mut bool) {
        let mut kind = if *has_locks { KIND } else { 0 };
        self.whole(&mut kind);
        *has_locks = kind != 0;
        if *has_locks {
            self.mark(Value::Locks);
        }
    }
}

thread_local! {
    static TAPE: RefCell<Tape> = RefCell::default();
}

fn push(value: Value) {
    TAPE.with_borrow_mut(|tape| tape.values.push(value));
}

/// The game's streams for saves. They get places for values from the game.
mod stream {
    use super::*;

    pub unsafe extern "win64" fn write_number(_: Address, value: f32) {
        push(Value::Number(number_bits(value)));
    }

    pub unsafe extern "win64" fn write_whole(_: Address, value: u32) {
        push(Value::Whole(value));
    }

    pub unsafe extern "win64" fn write_flag(_: Address, value: u8) {
        push(Value::Flag(value != 0));
    }

    pub unsafe extern "win64" fn write_person(_: Address, value: u32) {
        push(Value::Person(value));
    }

    pub unsafe extern "win64" fn write_request(_: Address, _: Address) {
        push(Value::Request);
    }

    pub unsafe extern "win64" fn write_path(_: Address, _: Address) {
        push(Value::Path);
    }

    pub unsafe extern "win64" fn read_number(_: Address, place: Address) -> bool {
        put(place, 0, TAPE.with_borrow_mut(|tape| f32::from_bits(next!(tape, Number))));
        true
    }

    pub unsafe extern "win64" fn read_whole(_: Address, place: Address) -> bool {
        put::<u32>(place, 0, TAPE.with_borrow_mut(|tape| next!(tape, Whole)));
        true
    }

    pub unsafe extern "win64" fn read_flag(_: Address, place: Address) -> bool {
        put::<bool>(place, 0, TAPE.with_borrow_mut(|tape| next!(tape, Flag)));
        true
    }

    pub unsafe extern "win64" fn read_person(_: Address, place: Address) -> bool {
        put::<u32>(place, 0, TAPE.with_borrow_mut(|tape| next!(tape, Person)));
        true
    }

    pub unsafe extern "win64" fn read_request(_: Address, place: Address) -> bool {
        TAPE.with_borrow_mut(|tape| {
            next!(tape, =Value::Request);
            put(place, 0, tape.world.request);
        });
        true
    }

    pub unsafe extern "win64" fn read_path(_: Address, place: Address) -> bool {
        TAPE.with_borrow_mut(|tape| {
            next!(tape, =Value::Path);
            put(place, 0, tape.world.path);
        });
        true
    }

    /// `BSPathingLocation::Write` and `Read`, which others have compared.
    pub unsafe extern "win64" fn write_place(location: Address, _: Address) {
        push(Value::Place(bits(get::<[f32; 3]>(location, 0))));
    }

    pub unsafe extern "win64" fn read_place(location: Address, _: Address) {
        let position: [u32; 3] = TAPE.with_borrow_mut(|tape| next!(tape, Place));
        // SAFETY: a location begins with its position.
        unsafe { answer(location, position) };
    }

    pub unsafe extern "win64" fn read_door(_: Address, place: Address) -> bool {
        let number = TAPE.with_borrow_mut(|tape| if next!(tape, Whole) == 0 { 0 } else { next!(tape, Door) });
        put(place, 0, super::super::doors::object_of(number));
        true
    }

    pub unsafe extern "win64" fn read_locks(_: Address, place: Address) -> bool {
        let has_locks = TAPE.with_borrow_mut(|tape| {
            let has_locks = next!(tape, Whole) != 0;
            if has_locks {
                next!(tape, =Value::Locks);
            }
            has_locks
        });
        put(place, 0, if has_locks { super::super::doors::locks() as usize } else { 0 });
        true
    }
}

/// A door writes itself.
pub fn write_door(number: u32) {
    push(Value::Door(number));
}

/// What opens doors writes itself.
pub fn write_locks() {
    push(Value::Locks);
}

/// The game's own functions that the streams of a test replace: for places, and for doors and locks, which know how to
/// make themselves.
pub const REPLACED: [(usize, *const c_void); 4] = [
    (0x1_4248_b260, stream::write_place as *const c_void),
    (0x1_4248_b130, stream::read_place as *const c_void),
    (0x1_4250_f7f0, stream::read_door as *const c_void),
    (0x1_4254_d320, stream::read_locks as *const c_void),
];

/// What the game writes with a function for that.
pub fn save(game: &Game, function: usize, helper: Address) -> Vec<Value> {
    let stream = object(&[
        (1, stream::write_number as *const c_void),
        (4, stream::write_whole as *const c_void),
        (10, stream::write_flag as *const c_void),
        (11, stream::write_person as *const c_void),
        (12, stream::write_request as *const c_void),
        (13, stream::write_path as *const c_void),
    ]);
    TAPE.take();
    // SAFETY: the function takes the helper and a stream.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(function)(helper, stream) };
    TAPE.take().values
}

/// Lets the game read something again. Says whether that was all that there is.
pub fn load(game: &Game, function: usize, helper: Address, values: &[Value], world: &World) -> bool {
    let stream = object(&[
        (1, stream::read_number as *const c_void),
        (4, stream::read_whole as *const c_void),
        (10, stream::read_flag as *const c_void),
        (12, stream::read_person as *const c_void),
        (13, stream::read_request as *const c_void),
        (14, stream::read_path as *const c_void),
    ]);
    TAPE.replace(Tape { values: values.to_vec(), is_read: true, world: world.clone(), ..Tape::default() });
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(function)(helper, stream) };
    let tape = TAPE.take();
    !tape.is_broken && tape.place == tape.values.len()
}

/// What we write.
pub fn saved(visit: impl FnOnce(&mut Tape)) -> Vec<Value> {
    let mut tape = Tape::default();
    visit(&mut tape);
    tape.values
}

/// Reads the same here.
pub fn loaded(values: &[Value], world: &World, visit: impl FnOnce(&mut Tape)) {
    let mut tape = Tape { values: values.to_vec(), is_read: true, world: world.clone(), ..Tape::default() };
    visit(&mut tape);
    assert!(!tape.is_broken && tape.place == tape.values.len(), "{values:?}");
}

/// Two saves have to be the same. Otherwise, this says where they begin to differ.
pub fn compare(ours: &[Value], theirs: &[Value], when: &str) {
    let different = ours.iter().zip(theirs).position(|(ours, theirs)| ours != theirs);
    assert_eq!(different.map(|place| (place, ours[place], theirs[place])), None, "{when}: of {}", ours.len());
    assert_eq!(ours.len(), theirs.len(), "{when}");
}
