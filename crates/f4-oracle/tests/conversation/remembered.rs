//! What saves have of steps in which people talk, and of meetings: both write the same bytes, and read them again.

use f4_ai::{
    conversation::{
        meeting::Meeting,
        steps::{SayStep, SeekTalk, TalkStep},
    },
    packages::places::{Presence, Space, Spot, Surroundings},
};
use f4_core::random::Random;
use f4_forms::{FormId, Link, cell::Cell, keyword::Keyword, quest::Quest, world::World};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    original::{self, NUMBERS, read, write, zeros},
    passing::Both,
    steps::{self, Seek, Talk},
    street::{CROWD, once_in},
};

/// The version of saves that the game writes.
const VERSION: u8 = 68;

/// The people of a street by the numbers of their references.
struct Names([ReferenceKey; CROWD]);

impl Surroundings for Names {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.0.get(id.0.checked_sub(original::FIRST)? as usize).copied()
    }

    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        let who = self.0.iter().position(|key| *key == reference)?;
        Some(FormId(original::FIRST + who as u32))
    }

    fn presence(&self, _: ReferenceKey) -> Option<Presence> {
        unreachable!("no place is in these saves")
    }

    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        unreachable!("no place is in these saves")
    }

    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        unreachable!("no place is in these saves")
    }

    fn package_start(&self, _: ReferenceKey) -> Spot {
        unreachable!("no place is in these saves")
    }

    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        unreachable!("no place is in these saves")
    }

    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        unreachable!("no place is in these saves")
    }

    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        unreachable!("no place is in these saves")
    }

    fn space(&self, _: Link<Cell>) -> Option<Space> {
        unreachable!("no place is in these saves")
    }

    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        unreachable!("no place is in these saves")
    }

    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }

    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        unreachable!("no place is in these saves")
    }

    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        unreachable!("no place is in these saves")
    }
}

/// What the game writes with one of its functions.
fn written(action: impl FnOnce(usize)) -> Vec<u8> {
    const SIZE: usize = 0x100;

    let [data, buffer] = [SIZE, 0x200].map(zeros);
    write(buffer + 0x8, data);
    write(buffer + 0x10, SIZE as u32);
    NUMBERS.take();
    action(buffer);
    let length: u32 = read(buffer + 0x14);
    (0..length as usize).map(|place| read(data + place)).collect()
}

/// Lets the game read these bytes to their end.
fn reading(bytes: &[u8], action: impl FnOnce(usize)) {
    let buffer = zeros(0x200);
    write(buffer + 0x8, bytes.as_ptr());
    write(buffer + 0x20, bytes.len() as u32);
    action(buffer);
    assert_eq!(read::<u32>(buffer + 0x24) as usize, bytes.len());
}

fn write_ours(action: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    action(&mut writer);
    writer.finish()
}

/// Compares the saves of one of each.
pub fn same_in_saves(both: &mut Both<'_, '_>, random: &mut Random) {
    // What the game asks for the version of the save. Other functions that run here know that there is no save.
    const OBJECTS: [usize; 2] = [0x1_45a7_3360, 0x1_45a7_35c8];

    let before = OBJECTS.map(read::<usize>);
    for place in OBJECTS {
        write(place, zeros(0x500));
    }
    compare(both, random);
    for (place, value) in OBJECTS.into_iter().zip(before) {
        write(place, value);
    }
}

fn compare(both: &mut Both<'_, '_>, random: &mut Random) {
    type Save = unsafe extern "win64" fn(usize, usize, usize);

    /// Behind a step that seeks a talk, that it has no way.
    const NO_WAY: [u8; 4] = [0; 4];

    let (keys, game) = (both.ours.keys, &both.stage.game);
    let names = Names(keys);
    let topics = &both.choices.topics;

    let talk = Talk::random(random, topics);
    let step = talk.ours(keys);
    let bytes = write_ours(|writer| step.save(&names, writer));
    // SAFETY: the signatures here are those of `SaveGame` and `LoadGame` of the states of the three steps, and of a
    // package for a meeting. What they get is as large as theirs.
    unsafe {
        let theirs = zeros(0x20);
        talk.put(theirs);
        assert_eq!(bytes, written(|buffer| game.function::<Save>(0x1_406c_8510)(theirs, buffer, 0)), "{talk:?}");
        let again = zeros(0x20);
        reading(&bytes, |buffer| game.function::<Save>(0x1_406c_8640)(again, buffer, 0));
        let numbers = NUMBERS.take();
        let loaded = TalkStep::load(&names, &mut Reader::new(&bytes, &numbers, VERSION)).unwrap();
        assert_eq!(loaded, steps::talk_at(again, keys), "{talk:?}");
        assert_eq!(loaded, step);

        let seek = Seek::random(random, topics).without_places();
        let step = seek.ours(keys);
        let mut bytes = write_ours(|writer| step.save(&names, writer));
        bytes.extend(NO_WAY);
        let theirs = seek.theirs();
        assert_eq!(bytes, written(|buffer| game.function::<Save>(0x1_406c_9e80)(theirs, buffer, 0)), "{seek:?}");
        let again = zeros(0x40);
        game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_406c_9b00)(again);
        reading(&bytes, |buffer| game.function::<Save>(0x1_406c_a0c0)(again, buffer, 0));
        let numbers = NUMBERS.take();
        let loaded = SeekTalk::load(&names, &mut Reader::new(&bytes, &numbers, VERSION)).unwrap();
        assert_eq!(loaded, steps::seek_at(again, keys), "{seek:?}");

        let step = SayStep { has_begun: once_in(random, 2) };
        let bytes = write_ours(|writer| step.save(writer));
        let theirs = zeros(0x10);
        write(theirs + 0x8, step.has_begun);
        assert_eq!(bytes, written(|buffer| game.function::<Save>(0x1_406f_e260)(theirs, buffer, 0)));
        let again = zeros(0x10);
        reading(&bytes, |buffer| game.function::<Save>(0x1_406f_e2b0)(again, buffer, 0));
        let loaded = SayStep::load(&mut Reader::new(&bytes, &FormNumbers::default(), VERSION)).unwrap();
        assert_eq!((loaded, read::<bool>(again + 0x8)), (step, step.has_begun));

        let [first, second] = [(); 2].map(|()| random.below(CROWD as u32) as usize);
        let meeting = Meeting { first: keys[first], second: keys[second], has_scene: false };
        let bytes = write_ours(|writer| meeting.save(&names, writer));
        let theirs = zeros(0x100);
        write(theirs + 0xd0, [first as u32 + 1, second as u32 + 1, 0]);
        // All such packages have both.
        write(theirs + 0xd8, [1u8, 1]);
        assert_eq!(bytes, written(|buffer| game.function::<Save>(0x1_40f5_2b00)(theirs, buffer, 0)));
        let again = zeros(0x100);
        reading(&bytes, |buffer| game.function::<Save>(0x1_40f5_2c80)(again, buffer, 0));
        let numbers = NUMBERS.take();
        let loaded = Meeting::load(&names, &mut Reader::new(&bytes, &numbers, VERSION)).unwrap();
        assert_eq!(loaded, Some(meeting));
        assert_eq!(read::<[u32; 2]>(again + 0xd0), [first as u32 + 1, second as u32 + 1]);
    }
}
