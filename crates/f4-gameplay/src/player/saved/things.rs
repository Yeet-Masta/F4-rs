//! What a save says about things that the player has to do with: weapons, ammunition, and what they did last.

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{LongList, Writer};

use super::stored::{Source, Stored, stored};

stored! {
    /// Something that the player did, which others can speak about for a while.
    pub struct Action {
        /// What they did, by the numbers of the original.
        pub kind: i32 = 0,
        /// How long ago it was, or how long it still counts, in seconds. Which of them is not known yet.
        pub seconds: f32 = 0.0,
        /// To whom or what.
        pub target: FormId = FormId(0),
    }

    /// How a weapon is loaded that somebody holds.
    pub struct LoadedWeapon {
        /// The ammunition.
        pub ammo: FormId = FormId(0),
        /// How many shots are in it.
        pub shots: u32 = 0,
        /// What the weapon is doing, by the numbers of the original.
        pub state: i32 = 0,
    }

    /// Ammunition that the player loads from.
    pub struct Ammo {
        /// Which kind.
        pub base: FormId = FormId(0),
        /// How much of it, by stack.
        pub stacks: LongList<AmmoStack> = LongList::default(),
    }
}

/// Something that was in the player's hand.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldItem {
    /// What it is.
    pub base: FormId,
    /// Its stack in the inventory, or [`u32::MAX`] if it has nothing of its own.
    pub stack: u32,
    /// The slot that it takes.
    pub slot: FormId,
    /// Its place among what is held.
    pub equip_index: u32,
    /// How it is loaded, if it is a weapon.
    pub weapon: Option<LoadedWeapon>,
}

impl HeldItem {
    /// What announces that a weapon follows: the checksum of the name that the original has for it.
    const WEAPON: u32 = 0x6241_c761;
}

impl Stored for HeldItem {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        Ok(Self {
            base: Stored::read(source)?,
            stack: Stored::read(source)?,
            slot: Stored::read(source)?,
            equip_index: Stored::read(source)?,
            weapon: match source.number()? {
                0 => None,
                Self::WEAPON => Some(Stored::read(source)?),
                kind => return Err(source.invalid(format!("something in a hand of the unknown kind {kind:#x}"))),
            },
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.base.write(writer);
        self.stack.write(writer);
        self.slot.write(writer);
        self.equip_index.write(writer);
        match &self.weapon {
            Some(weapon) => {
                Self::WEAPON.write(writer);
                weapon.write(writer);
            }
            None => 0u32.write(writer),
        }
    }
}

/// Ammunition of one stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AmmoStack {
    /// How much there is.
    pub count: u32,
    /// The flags of the stack. They are not known yet.
    pub flags: u16,
}

impl Stored for AmmoStack {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        // Ammunition has nothing that makes one piece differ from another.
        match Vec::<u8>::read(source)?.len() {
            0 => Ok(Self { count: source.number()?, flags: source.number()? }),
            extra => Err(source.invalid(format!("ammunition with {extra} things of its own"))),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.count(0);
        self.count.write(writer);
        self.flags.write(writer);
    }
}
