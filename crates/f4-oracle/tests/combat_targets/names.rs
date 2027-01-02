//! Who is who on both sides, and what saves need to know of it.

use f4_ai::{
    combat::controller::{Class, Loaded, Saved, Thing, Things},
    packages::places::Space,
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use proptest::prelude::ProptestConfig;
use slotmap::{Key, KeyData};

/// The newest version of saves that the game writes.
pub const NEWEST: u8 = 24;
/// The number of the form of whoever has the handle 0.
pub const FORMS: u32 = 0x100;
/// The numbers of a world and a room.
pub const SPACES: [u32; 2] = [0x200, 0x201];

/// Runs as many cases, or as many as `PROPTEST_CASES` says.
pub fn cases(count: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

fn key(handle: u32) -> KeyData {
    KeyData::from_ffi((1 << 32) | u64::from(handle))
}

/// Somebody by the handle that the game has for them.
pub fn actor(handle: u32) -> ActorKey {
    key(handle).into()
}

pub fn reference(handle: u32) -> ReferenceKey {
    key(handle).into()
}

pub fn handle(key: impl Key) -> u32 {
    key.data().as_ffi() as u32
}

pub fn space(index: usize) -> Space {
    let id = FormId(SPACES[index]);
    if index == 0 { Space::World(Link::new(id)) } else { Space::Room(Link::new(id)) }
}

/// Knows everybody by their handles. There are no things here that several hold on to.
pub struct Names {
    /// The handles of those who are gone.
    pub gone: Vec<u32>,
}

impl Things for Names {
    fn id(&self, reference: ReferenceKey) -> FormId {
        let handle = handle(reference);
        FormId(if self.gone.contains(&handle) { 0 } else { FORMS + handle })
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        let handle = id.0.checked_sub(FORMS).filter(|handle| (1..0x40).contains(handle))?;
        (!self.gone.contains(&handle)).then(|| reference(handle))
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        self.reference(id).map(|reference| actor(handle(reference)))
    }
    fn space(&self, id: FormId) -> Option<Space> {
        SPACES.iter().position(|&space| space == id.0).map(space)
    }
    fn class(&self, _: Thing) -> Class {
        unreachable!("there are no things here")
    }
    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {
        unreachable!("there are no things here")
    }
    fn create(&mut self, _: Class) -> Option<Thing> {
        unreachable!("there are no things here")
    }
    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        unreachable!("there are no things here")
    }
}

/// What ours writes.
pub fn written(write: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    write(&mut writer);
    writer.finish()
}

/// Gives what the game wrote to ours, which has to read all of it.
pub fn read<T>(data: &[u8], load: impl FnOnce(&mut Reader<'_>) -> Result<T>) -> T {
    let forms = FormNumbers::default();
    let mut reader = Reader::new(data, &forms, NEWEST);
    let loaded = load(&mut reader).unwrap();
    assert_eq!(reader.left(), 0);
    loaded
}

pub fn bits(numbers: impl Into<Vec<f32>>) -> Vec<u32> {
    numbers.into().into_iter().map(f32::to_bits).collect()
}

/// A position. Often they are on a grid, so that distances are the same and lines are along the axes.
pub fn position(random: &mut Random, size: f32) -> Vec3 {
    let is_round = random.below(3) == 0;
    Vec3::from_array([1.0, 1.0, 0.25].map(|part| {
        let number = random.signed_unit();
        (if is_round { (number * 4.0).round() * 0.25 } else { number }) * size * part
    }))
}
