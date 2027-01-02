//! What changed about an object in the world, and what actors share with objects.

use bitflags::bitflags;
use f4_formats::Result;
use f4_forms::FormId;

use crate::{
    ActorChanges, ObjectChanges, Reader, ReferenceChanges, Writer,
    extra::Extra,
    fields::{Field, LongList, Stop, fields, read_part, write_part},
    inventory::Item,
};

/// The oldest layout of contents that can be read. Older ones have less here and there. Later versions of the game
/// write what they only keep in the layout in which they found it, so a save can have both.
pub const OLDEST_LAYOUT: u8 = 66;

/// What a save says about an object, which is a reference that is no actor.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedObject {
    /// Where it is.
    pub place: ChangedPlace,
    /// What it shares with actors.
    pub reference: ChangedReference,
}

impl ChangedObject {
    /// Reads all contents of the changed form `form`.
    ///
    /// # Errors
    ///
    /// If the data is broken, or older than [`OLDEST_LAYOUT`].
    pub fn read(form: FormId, changes: ReferenceChanges, mut reader: Reader<'_>) -> Result<Self> {
        check_layout(&reader)?;
        let place = ChangedPlace::read(form, changes, &mut reader)?;
        let reference = ChangedReference::read(changes, OBJECT_EXTRA, &mut reader)?;
        reader.finish()?;
        Ok(Self { place, reference })
    }

    /// Writes it. Whoever does that also says which bits are set, and each bit needs its part.
    pub fn write(&self, writer: &mut Writer<'_>) {
        self.place.write(writer);
        self.reference.write(writer);
    }
}

pub(crate) fn check_layout(reader: &Reader<'_>) -> Result<()> {
    match reader.version() {
        OLDEST_LAYOUT.. => Ok(()),
        layout => Err(reader.invalid(format!("contents of a reference in layout {layout}, which is too old"))),
    }
}

/// Where a reference is, if it is not where its record says.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedPlace {
    /// The place itself.
    pub place: Option<Place>,
    /// How physics moves it, if it does. What is in it is not known yet.
    pub physics: Option<Block>,
}

/// Where a reference is.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// In the cell of its record, but moved.
    Near(Position),
    /// It may be in another cell than its record says.
    Far(FarPlace),
    /// The game made it, so there is no record.
    Created(CreatedReference),
}

fields! {
    /// A place in the world.
    pub struct Position {
        /// The cell, or the world if it is outdoors.
        pub location: FormId,
        /// In game units.
        pub position: [f32; 3],
        /// In radians.
        pub angles: [f32; 3],
    }

    /// The place of a reference that is somewhere else than its record says.
    pub struct FarPlace {
        /// Where it is now.
        pub now: Position,
        /// The cell or world of its record.
        pub original: FormId,
        /// The coordinates of the cell of its record, if that is outdoors.
        pub original_cell: [i16; 2],
    }

    /// What a reference that the game made has instead of a record.
    pub struct CreatedReference {
        /// Where it is.
        pub position: Position,
        /// How long it stays.
        pub flags: CreatedFlags,
        /// What it is a reference of.
        pub base: FormId,
    }

    /// Something whose size stands in front, in a layout of its own.
    ///
    /// The original keeps it unread until the object is loaded.
    pub struct Block {
        /// The version of its layout.
        pub layout: u8,
        /// What is in it. Forms in it are named by their places in the save's [list](crate::FormNumbers).
        pub contents: Vec<u8>,
    }

    /// The flags of a form.
    pub struct FormFlags {
        /// Those of its record. The game only takes over some of them, such as whether it is there at all.
        pub record: u32,
        /// Those that only the running game has. It takes over the lowest six.
        pub game: u16,
    }
}

/// Makes flags something that saves have.
macro_rules! flags {
    ($($type:ty)*) => {$(
        impl $crate::fields::Field for $type {
            fn read(reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                $crate::fields::Field::read(reader).map(Self::from_bits_retain)
            }

            fn write(&self, writer: &mut $crate::Writer<'_>) {
                $crate::fields::Field::write(&self.bits(), writer);
            }
        }
    )*};
}
pub(crate) use flags;

bitflags! {
    /// What kind of reference the game made. Other bits are kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct CreatedFlags: u8 {
        /// Every one has it.
        const CREATED = 1;
        /// It stays when its cell is not loaded.
        const PERSISTENT = 1 << 1;
        /// It exists already, and only needs its place. The original reads it, but never writes it.
        const EXISTS = 1 << 2;
        /// It is persistent for good, and not only as long as something needs it.
        const ALWAYS_PERSISTENT = 1 << 3;

        const _ = !0;
    }
}
flags!(CreatedFlags);

impl ChangedPlace {
    /// What the kind of place depends on: who made the form, and then the bits.
    pub(crate) fn read(form: FormId, changes: ReferenceChanges, reader: &mut Reader<'_>) -> Result<Self> {
        /// The highest byte of forms that the game made.
        const CREATED: u32 = 0xff;
        const FAR: ReferenceChanges = ReferenceChanges::CELL.union(ReferenceChanges::PROMOTED);
        const NEAR: ReferenceChanges = ReferenceChanges::MOVED.union(ReferenceChanges::MOVED_BY_PHYSICS);

        let place = if form.0 >> 24 == CREATED {
            Some(Place::Created(Field::read(reader)?))
        } else if changes.intersects(FAR) {
            Some(Place::Far(Field::read(reader)?))
        } else if changes.intersects(NEAR) {
            Some(Place::Near(Field::read(reader)?))
        } else {
            None
        };
        let physics = read_part(reader, changes.contains(ReferenceChanges::MOVED_BY_PHYSICS))?;
        Ok(Self { place, physics })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        match &self.place {
            Some(Place::Near(position)) => position.write(writer),
            Some(Place::Far(place)) => place.write(writer),
            Some(Place::Created(reference)) => reference.write(writer),
            None => {}
        }
        write_part(&self.physics, writer);
    }
}

/// What changed about a reference, apart from its place. Objects and actors share it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedReference {
    /// The flags of the form.
    pub form_flags: Option<FormFlags>,
    /// What it is a reference of.
    pub base: Option<FormId>,
    /// How large it is.
    pub scale: Option<f32>,
    /// What only some references have. Many bits say that it is there, see [`Extra::changes`].
    pub extra: Option<Vec<Extra>>,
    /// All that it carries.
    pub inventory: Option<LongList<Item>>,
    /// What its animations do. What is in it is not known yet.
    pub animation: Option<Block>,
    /// What is not known yet. Nothing is read behind it.
    pub unread: Option<Unread>,
}

/// The end of a changed form, from something on that is not known yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Unread {
    /// The bits that say that it is there. Of those for [extra data](ChangedReference::extra), it has all that are set.
    pub changes: ReferenceChanges,
    /// The bytes. Forms in them are named by their places in the save's [list](crate::FormNumbers).
    pub contents: Vec<u8>,
}

/// The bits that say that there is a list of extra data, if a reference can be anything.
const EXTRA: ReferenceChanges = ReferenceChanges::OWNER
    .union(ReferenceChanges::LINKS)
    .union(ReferenceChanges::WORKSHOP)
    .union(ReferenceChanges::PROMOTED)
    .union(ReferenceChanges::ACTIVATED_CHILDREN)
    .union(ReferenceChanges::ENCOUNTER_ZONE)
    .union(ReferenceChanges::GAME_ONLY);

/// The bits of an object that say that there is a list of extra data.
pub const OBJECT_EXTRA: ReferenceChanges = EXTRA.union(ReferenceChanges::from_bits_retain(
    ObjectChanges::ITEM.union(ObjectChanges::AMMO).union(ObjectChanges::LOCK).union(ObjectChanges::TELEPORT).bits(),
));

/// The bits of an actor that say that there is a list of extra data.
pub const ACTOR_EXTRA: ReferenceChanges = EXTRA.union(ReferenceChanges::from_bits_retain(
    ActorChanges::PACKAGE
        .union(ActorChanges::MERCHANT_CONTAINER)
        .union(ActorChanges::LOST_LIMBS)
        .union(ActorChanges::LEVELED_ACTOR)
        .bits(),
));

impl ChangedReference {
    /// `with_extra` are the bits of which each says that there is extra data.
    pub(crate) fn read(
        changes: ReferenceChanges,
        with_extra: ReferenceChanges,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        const INVENTORY: ReferenceChanges = ReferenceChanges::INVENTORY.union(ReferenceChanges::LEVELED_INVENTORY);

        let mut this = Self {
            form_flags: read_part(reader, changes.contains(ReferenceChanges::FORM_FLAGS))?,
            base: read_part(reader, changes.contains(ReferenceChanges::BASE))?,
            scale: read_part(reader, changes.contains(ReferenceChanges::SCALE))?,
            ..Self::default()
        };
        let start = reader.clone();
        match read_part(reader, changes.intersects(with_extra)) {
            Ok(extra) => this.extra = extra,
            Err(stop) => {
                *reader = start;
                return this.give_up(stop, changes & (with_extra | INVENTORY | ReferenceChanges::ANIMATION), reader);
            }
        }
        let start = reader.clone();
        match read_part(reader, changes.intersects(INVENTORY)) {
            Ok(inventory) => this.inventory = inventory,
            Err(stop) => {
                *reader = start;
                return this.give_up(stop, changes & (INVENTORY | ReferenceChanges::ANIMATION), reader);
            }
        }
        this.animation = read_part(reader, changes.contains(ReferenceChanges::ANIMATION))?;
        Ok(this)
    }

    /// Keeps the rest as bytes, if it is only unknown and not broken.
    fn give_up(mut self, stop: Stop, changes: ReferenceChanges, reader: &mut Reader<'_>) -> Result<Self> {
        match stop {
            Stop::Unknown(_) => {
                self.unread = Some(Unread { changes, contents: reader.rest().to_vec() });
                Ok(self)
            }
            Stop::Broken(error) => Err(error),
        }
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        write_part(&self.base, writer);
        write_part(&self.scale, writer);
        write_part(&self.extra, writer);
        write_part(&self.inventory, writer);
        write_part(&self.animation, writer);
        if let Some(unread) = &self.unread {
            writer.bytes(&unread.contents);
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{
        ACTOR_EXTRA, Block, ChangedObject, ChangedReference, CreatedFlags, FormFlags, OBJECT_EXTRA, Place, Position,
    };
    use crate::{
        Extra, FormNumbers, LongList, Reader, ReferenceChanges, Writer,
        inventory::{Item, Stack},
    };

    const CREATED: FormId = FormId(0xff00_0801);
    const OF_PLUGIN: FormId = FormId(0x0100_0800);
    /// Three bytes for the form 14.
    const PLAYER: [u8; 3] = [0x40, 0, 0x14];

    /// Reads an object, and checks that it gives the same bytes again.
    fn read(form: FormId, changes: ReferenceChanges, data: &[u8]) -> ChangedObject {
        let mut numbers = FormNumbers::default();
        let object = ChangedObject::read(form, changes, Reader::new(data, &numbers, 68)).unwrap();
        let mut writer = Writer::new(&mut numbers);
        object.write(&mut writer);
        assert_eq!(writer.finish(), data);
        object
    }

    /// The bytes of a place with these coordinates, without angles.
    fn position(position: [f32; 3]) -> Vec<u8> {
        let numbers = position.into_iter().chain([0.0; 3]).flat_map(f32::to_le_bytes);
        PLAYER.into_iter().chain(numbers).collect()
    }

    #[test]
    fn an_object_has_its_parts_in_the_order_of_the_game() {
        let changes = ReferenceChanges::FORM_FLAGS
            | ReferenceChanges::MOVED
            | ReferenceChanges::MOVED_BY_PHYSICS
            | ReferenceChanges::SCALE
            | ReferenceChanges::INVENTORY
            | ReferenceChanges::BASE
            | ReferenceChanges::GAME_ONLY
            | ReferenceChanges::ANIMATION;
        let data = [
            &position([1.0, 2.0, 3.0])[..],
            &[68, 2 << 2, 0xaa, 0xbb],          // what physics does
            &[0x00, 0x08, 0, 0, 0x01, 0],       // the flags of the form
            &[0x40, 0, 0x0f],                   // the base
            &1.5f32.to_le_bytes(),              // the scale
            &[1 << 2, 0x1f, 1],                 // extra data: a ghost
            &[1, 0, 0, 0, 0x40, 0, 0x0f],       // one kind of item
            &[1, 0, 0, 0, 0, 7, 0, 0, 0, 3, 0], // in one stack without extra data
            &[68, 1 << 2, 0xcc],                // the animation
        ]
        .concat();
        let object = read(OF_PLUGIN, changes, &data);

        let Some(Place::Near(position)) = object.place.place else { panic!("{:?}", object.place) };
        assert_eq!(position, Position { location: FormId(0x14), position: [1.0, 2.0, 3.0], angles: [0.0; 3] });
        assert_eq!(object.place.physics, Some(Block { layout: 68, contents: vec![0xaa, 0xbb] }));
        let stack = Stack { extra: Vec::new(), count: 7, flags: 3 };
        let expected = ChangedReference {
            form_flags: Some(FormFlags { record: 0x800, game: 1 }),
            base: Some(FormId(0x0f)),
            scale: Some(1.5),
            extra: Some(vec![Extra::Ghost(true)]),
            inventory: Some(LongList(vec![Item { base: FormId(0x0f), stacks: LongList(vec![stack]) }])),
            animation: Some(Block { layout: 68, contents: vec![0xcc] }),
            unread: None,
        };
        assert_eq!(object.reference, expected);
    }

    #[test]
    fn what_the_game_made_says_what_it_is() {
        let data = [&position([0.0; 3])[..], &[0b1011], &[0x40, 0, 0x0f]].concat();
        // Whether it moved does not matter.
        for changes in [ReferenceChanges::empty(), ReferenceChanges::MOVED, ReferenceChanges::CELL] {
            let Some(Place::Created(created)) = read(CREATED, changes, &data).place.place else { panic!("no place") };
            assert_eq!(created.base, FormId(0x0f));
            assert!(
                created.flags.contains(CreatedFlags::ALWAYS_PERSISTENT)
                    && !created.flags.contains(CreatedFlags::EXISTS)
            );
        }
        assert_eq!(read(OF_PLUGIN, ReferenceChanges::empty(), &[]).place.place, None);
    }

    #[test]
    fn what_went_to_another_cell_knows_its_old_one() {
        let data = [&position([5.0; 3])[..], &PLAYER, &[0xfe, 0xff, 3, 0]].concat();
        let Some(Place::Far(place)) = read(OF_PLUGIN, ReferenceChanges::CELL, &data).place.place else {
            panic!("no place")
        };
        assert_eq!((place.now.position, place.original, place.original_cell), ([5.0; 3], FormId(0x14), [-2, 3]));
    }

    #[test]
    fn what_is_not_known_stays_as_bytes() {
        /// A ghost, and then something that has no meaning.
        const UNKNOWN: [u8; 6] = [2 << 2, 0x1f, 1, 0xfe, 0x12, 0x34];
        let changes = ReferenceChanges::SCALE | ReferenceChanges::GAME_ONLY;
        let data = [&1.0f32.to_le_bytes()[..], &UNKNOWN].concat();
        let reference = read(OF_PLUGIN, changes, &data).reference;
        assert_eq!((reference.scale, &reference.extra), (Some(1.0), &None));
        let unread = reference.unread.unwrap();
        assert_eq!((unread.changes, &unread.contents[..]), (ReferenceChanges::GAME_ONLY, &UNKNOWN[..]));

        // The same in something that is carried. What is in front of it is still known.
        let item = [&[0, 1, 0, 0, 0, 0x40, 0, 0x0f, 1, 0, 0, 0][..], &UNKNOWN].concat();
        let reference = read(OF_PLUGIN, ReferenceChanges::GAME_ONLY | ReferenceChanges::INVENTORY, &item).reference;
        assert_eq!((reference.extra, reference.inventory), (Some(Vec::new()), None));
        assert_eq!(reference.unread.unwrap().changes, ReferenceChanges::INVENTORY);
    }

    #[test]
    fn the_same_bits_as_in_the_game_say_that_there_is_extra_data() {
        // The masks in `TESObjectREFR::LoadGame`.
        assert_eq!(OBJECT_EXTRA.bits(), 0xa602_1f40);
        assert_eq!(ACTOR_EXTRA.bits(), 0xa606_1b40);
    }

    #[test]
    fn broken_data_is_an_error() {
        let numbers = FormNumbers::default();
        let read =
            |changes, data: &[u8], layout| ChangedObject::read(OF_PLUGIN, changes, Reader::new(data, &numbers, layout));
        let scale = ReferenceChanges::SCALE;
        assert!(read(scale, &[0; 4], 68).is_ok());
        assert!(read(scale, &[0; 4], 66).is_ok());
        assert!(read(scale, &[0; 4], 65).is_err(), "a layout that is too old");
        assert!(read(scale, &[0; 3], 68).is_err(), "too few bytes");
        assert!(read(scale, &[0; 5], 68).is_err(), "too many bytes");
        // More in a list than there are bytes.
        assert!(read(ReferenceChanges::INVENTORY, &[0xff; 8], 68).is_err());
    }
}
