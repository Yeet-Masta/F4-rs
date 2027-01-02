//! States in saves: the game and we write the same, and read the same out of it.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::walk::saved::{Archive, Saved};
use f4_oracle::game::Game;
use proptest::prelude::*;

use super::{
    original::Choices,
    stage::{Address, object},
};

/// A value in a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// The bits of a number. 0 has no sign here.
    Number(u32),
    Whole(u32),
    Flag(bool),
}

/// A save that is read from its start, or written to its end.
#[derive(Clone, Debug, Default)]
pub struct Tape {
    pub values: Vec<Value>,
    place: usize,
    version: u32,
    is_read: bool,
    /// Whether something else was wanted than there is.
    is_broken: bool,
}

impl Tape {
    /// For writing. This is the version that the game writes.
    pub fn new() -> Self {
        Self { version: 33, ..Self::default() }
    }

    /// For reading something again, as if a version of the game had written it.
    pub fn of(values: Vec<Value>, version: u32) -> Self {
        Self { values, version, is_read: true, ..Self::default() }
    }

    fn next(&mut self) -> Option<Value> {
        let value = self.values.get(self.place).copied();
        self.place += 1;
        self.is_broken |= value.is_none();
        value
    }

    fn number(&mut self) -> f32 {
        match self.next() {
            Some(Value::Number(bits)) => f32::from_bits(bits),
            _ => self.broken(),
        }
    }

    fn whole(&mut self) -> u32 {
        match self.next() {
            Some(Value::Whole(value)) => value,
            _ => self.broken(),
        }
    }

    fn flag(&mut self) -> bool {
        match self.next() {
            Some(Value::Flag(value)) => value,
            _ => self.broken(),
        }
    }

    fn broken<T: Default>(&mut self) -> T {
        self.is_broken = true;
        T::default()
    }
}

fn bits(value: f32) -> u32 {
    (value + 0.0).to_bits()
}

impl Archive for Tape {
    fn version(&self) -> u32 {
        self.version
    }

    fn number(&mut self, value: &mut f32) {
        if self.is_read { *value = Self::number(self) } else { self.values.push(Value::Number(bits(*value))) }
    }

    fn whole(&mut self, value: &mut u32) {
        if self.is_read { *value = Self::whole(self) } else { self.values.push(Value::Whole(*value)) }
    }

    fn flag(&mut self, value: &mut bool) {
        if self.is_read { *value = Self::flag(self) } else { self.values.push(Value::Flag(*value)) }
    }
}

thread_local! {
    static TAPE: RefCell<Tape> = RefCell::default();
}

/// The game's streams for saves.
mod stream {
    use super::*;

    pub unsafe extern "win64" fn write_number(_: Address, value: f32) {
        TAPE.with_borrow_mut(|tape| tape.values.push(Value::Number(bits(value))));
    }

    pub unsafe extern "win64" fn write_whole(_: Address, value: u32) {
        TAPE.with_borrow_mut(|tape| tape.values.push(Value::Whole(value)));
    }

    pub unsafe extern "win64" fn write_flag(_: Address, value: u8) {
        TAPE.with_borrow_mut(|tape| tape.values.push(Value::Flag(value != 0)));
    }

    pub unsafe extern "win64" fn read_number(_: Address, place: *mut f32) -> bool {
        // SAFETY: the game passes a place for a number.
        unsafe { place.write(TAPE.with_borrow_mut(Tape::number)) };
        true
    }

    pub unsafe extern "win64" fn read_whole(_: Address, place: *mut u32) -> bool {
        // SAFETY: as above.
        unsafe { place.write(TAPE.with_borrow_mut(Tape::whole)) };
        true
    }

    pub unsafe extern "win64" fn read_flag(_: Address, place: *mut bool) -> bool {
        // SAFETY: as above.
        unsafe { place.write(TAPE.with_borrow_mut(Tape::flag)) };
        true
    }

    pub unsafe extern "win64" fn version(_: Address) -> u32 {
        TAPE.with_borrow(|tape| tape.version)
    }
}

/// How the game saves and loads something.
pub struct Original<'a> {
    game: &'a Game,
    /// The functions for writing and reading.
    functions: [usize; 2],
    object: Address,
    streams: [Address; 2],
}

impl<'a> Original<'a> {
    pub fn new(game: &'a Game, functions: [usize; 2], saved: Address) -> Self {
        let write = object(&[
            (1, stream::write_number as *const c_void),
            (4, stream::write_whole as *const c_void),
            (10, stream::write_flag as *const c_void),
        ]);
        let read = object(&[
            (1, stream::read_number as *const c_void),
            (4, stream::read_whole as *const c_void),
            (10, stream::read_flag as *const c_void),
            (19, stream::version as *const c_void),
        ]);
        Self { game, functions, object: saved, streams: [write, read] }
    }

    fn call(&self, which: usize, tape: Tape) -> Tape {
        type Visit = unsafe extern "win64" fn(Address, Address);
        TAPE.replace(tape);
        // SAFETY: both functions take the object and a stream.
        unsafe { self.game.function::<Visit>(self.functions[which])(self.object, self.streams[which]) };
        TAPE.take()
    }

    pub fn save(&self) -> Vec<Value> {
        self.call(0, Tape::new()).values
    }

    /// Loads something, and gives whether that was all that there is.
    pub fn load(&self, values: Vec<Value>, version: u32) -> bool {
        let tape = self.call(1, Tape::of(values, version));
        !tape.is_broken && tape.place == tape.values.len()
    }
}

pub fn save(ours: &mut impl Saved) -> Vec<Value> {
    let mut tape = Tape::new();
    ours.visit(&mut tape);
    tape.values
}

/// What the values of a save can be.
pub struct Shape<'a> {
    /// The highest whole numbers that can be there, in their order.
    pub highest: &'a [u32],
    /// How many flags each version has at its end, if that changed.
    pub flags: Option<fn(u32) -> usize>,
    /// Which values are always 0.
    pub zeros: std::ops::Range<usize>,
}

/// Saves the same state in both, and then loads other values in both, as an old or a new version of the game wrote them.
pub fn compare(
    ours: &mut impl Saved,
    original: &Original<'_>,
    choices: &mut Choices,
    shape: &Shape<'_>,
) -> Result<(), TestCaseError> {
    let mut values = save(ours);
    prop_assert_eq!(&values, &original.save());
    let version = [1, 2, 8, 9, 32, 33][choices.0.below(6) as usize];
    let mut highest = shape.highest.iter();
    for (place, value) in values.iter_mut().enumerate() {
        *value = match value {
            Value::Number(_) if shape.zeros.contains(&place) => Value::Number(0),
            Value::Number(_) => Value::Number(bits(choices.between(-10.0, 10.0))),
            Value::Whole(_) => Value::Whole(highest.next().map_or(0, |highest| choices.0.below(highest + 1))),
            Value::Flag(_) => Value::Flag(choices.one_in(2)),
        };
    }
    if let Some(flags) = shape.flags {
        values.retain(|value| !matches!(value, Value::Flag(_)));
        values.extend((0..flags(version)).map(|_| Value::Flag(choices.one_in(2))));
    }
    prop_assert!(original.load(values.clone(), version), "version {}: {:?}", version, values);
    let mut tape = Tape::of(values, version);
    ours.visit(&mut tape);
    prop_assert!(!tape.is_broken && tape.place == tape.values.len());
    prop_assert_eq!(save(ours), original.save());
    Ok(())
}
