//! References that the game makes itself, beside the same ones here.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::plugin::Tag;
use f4_forms::{Any, FormId, FormType, Forms, Link, placed::PlacedObject};
use f4_oracle::game::{Game, game};
use f4_save::ReferenceChanges;
use f4_world::{Reference, ReferenceKey, References, door::Door};
use glam::Vec3;

use crate::{get, load, put, record};

/// The flag in memory of a form that is ready for use.
const IS_INITIALIZED: u32 = 1 << 3;
/// Where forms have their flags, and references their cell, base and list.
const FLAGS: usize = 0x10;
pub const CELL: usize = 0xb8;
const BASE: usize = 0xe0;
pub const LIST: usize = 0x100;

/// What the game notes that has to be saved: the number of a form, and the bits for it.
static NOTED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
/// The forms that the game finds by number.
static KNOWN: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn id_of(form: usize) -> u32 {
    if form == 0 { 0 } else { get(form, 0x14) }
}

/// Stands in for what notes that a reference has to be saved.
extern "win64" fn add_change(reference: usize, changes: u32) -> bool {
    lock(&NOTED).push((id_of(reference), changes));
    true
}

/// Stands in for what finds a form by its number: the newest one, as each stage has the same numbers.
extern "win64" fn find_form(id: u32) -> usize {
    lock(&KNOWN).iter().rev().find(|&&(known, _)| known == id).map_or(0, |&(_, form)| form)
}

/// Lets the game find a form by this number.
pub fn know(id: u32, form: usize) {
    lock(&KNOWN).push((id, form));
}

/// The game, which has no saves and no forms but those of one test.
pub fn alone() -> MutexGuard<'static, Game> {
    let mut game = game();
    lock(&KNOWN).clear();
    lock(&NOTED).clear();
    // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
    unsafe {
        game.replace(0x1_4015_2950, add_change as *const c_void);
        game.replace(0x1_4015_2c90, find_form as *const c_void);
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    static HAS_PLACES: OnceLock<()> = OnceLock::new();
    HAS_PLACES.get_or_init(|| call!(game, 0x1_40d4_d320, fn()));
    game
}

/// The same bases and references here and in the game.
pub struct Stage<'g> {
    pub game: &'g Game,
    pub forms: Forms,
    pub bases: Vec<usize>,
    pub ours: References,
    pub keys: Vec<ReferenceKey>,
    pub theirs: Vec<usize>,
}

const FIRST_BASE: u32 = 0x800;
const FIRST_REFERENCE: u32 = 0x9000;

impl<'g> Stage<'g> {
    /// With bases of these types, whose records have these fields.
    pub fn new(game: &'g Game, bases: &[(Tag, Vec<u8>)]) -> Self {
        let records: Vec<_> = (FIRST_BASE..).zip(bases).map(|(id, (tag, fields))| record(*tag, id, fields)).collect();
        let make = |(id, (tag, fields)): (u32, &(Tag, Vec<u8>))| {
            let form = game.load_form(*tag, 131, fields);
            put(form.address, 0x14, id);
            lock(&KNOWN).push((id, form.address));
            form.address
        };
        let theirs = (FIRST_BASE..).zip(bases).map(make).collect();
        let (ours, keys) = (References::default(), Vec::new());
        Self { game, forms: load(&records), bases: theirs, ours, keys, theirs: Vec::new() }
    }

    /// Puts a thing of one of the bases into the world, and gives its place.
    pub fn add(&mut self, base: Option<usize>) -> usize {
        /// The game never moves it between those that are there for now and for good.
        const IS_PERSISTENT: u16 = 1 << 6;
        let place = self.theirs.len();
        let id = FIRST_REFERENCE + place as u32;
        let theirs = self.game.create_form(PlacedObject::TAG).unwrap().address;
        put(theirs, 0x14, id);
        put(theirs, FLAGS, IS_INITIALIZED);
        put(theirs, 0x18, get::<u16>(theirs, 0x18) | IS_PERSISTENT);
        put(theirs, BASE, base.map_or(0, |base| self.bases[base]));
        lock(&KNOWN).push((id, theirs));
        self.theirs.push(theirs);
        let mut ours = Reference::object(FormId(id));
        ours.base = base.and_then(|base| FormId(FIRST_BASE + base as u32).link());
        self.keys.push(self.ours.add(ours).unwrap());
        place
    }

    pub fn link(&self, place: usize) -> Link<Any> {
        Link::new(self.ours.get(self.keys[place]).unwrap().id())
    }

    /// The number by which the game holds on to a reference.
    pub fn handle(&self, place: usize) -> u32 {
        let mut handle = 0_u32;
        call!(self.game, 0x1_4041_1410, fn(usize, *mut u32) -> usize, self.theirs[place], &raw mut handle);
        assert_ne!(handle, 0);
        handle
    }

    /// The number of the reference that the game holds on to with a handle, or 0.
    pub fn held(&self, handle: u32) -> u32 {
        let place = (0..self.theirs.len()).find(|&place| handle != 0 && self.handle(place) == handle);
        place.map_or(0, |place| self.link(place).id.0)
    }

    pub fn list(&self, place: usize) -> usize {
        get(self.theirs[place], LIST)
    }

    /// The extra data of this kind that the game has about a reference.
    pub fn extra(&self, place: usize, kind: u8) -> Option<usize> {
        let extra = call!(self.game, 0x1_4004_36a0, fn(usize, u8) -> usize, self.list(place), kind);
        (extra != 0).then_some(extra)
    }

    /// Lets a door lead to another.
    pub fn lead(&mut self, from: usize, to: usize) {
        let teleport = Box::leak(Box::new([0_u64; 5])).as_mut_ptr().expose_provenance();
        call!(self.game, 0x1_400d_fe90, fn(usize) -> usize, teleport);
        put(teleport, 8, self.handle(to));
        call!(self.game, 0x1_4008_63c0, fn(usize, usize) -> usize, self.list(from), teleport);
        let door = Door { other: Some(self.link(to)), position: Vec3::ZERO, ..Door::default() };
        self.ours.set_door(self.keys[from], Some(door));
    }

    /// Forgets what both noted until now.
    pub fn forget_changes(&mut self) {
        lock(&NOTED).clear();
        for &key in &self.keys {
            self.ours.get_mut(key).unwrap().changes = ReferenceChanges::empty();
        }
    }

    /// Checks that the same references have to be saved, for the same reasons.
    pub fn same_changes(&self) {
        for &key in &self.keys {
            let ours = self.ours.get(key).unwrap();
            let noted = lock(&NOTED);
            let changes = noted.iter().filter(|(id, _)| *id == ours.id().0).fold(0, |all, (_, changes)| all | changes);
            assert_eq!(ours.changes.bits(), changes);
        }
    }
}
