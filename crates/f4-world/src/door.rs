//! Doors that lead to other places.

pub mod extra;

use f4_forms::{Any, Link, cell::Cell, placed::Teleport};
use f4_save::ObjectChanges;
use glam::Vec3;

use crate::{ReferenceKey, References};

/// Where a door leads to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door {
    /// The other door, by its number, as its cell comes and goes.
    pub other: Option<Link<Any>>,
    /// Where one comes out.
    pub position: Vec3,
    /// Which way one looks then, in radians.
    pub angle: Vec3,
    /// Bits such as [`IS_INSTANT`](Self::IS_INSTANT). What the others mean is not known.
    pub flags: u8,
    /// A cell that is shown on the way.
    pub cell: Option<Link<Cell>>,
}

impl Door {
    /// One is there at once.
    pub const IS_INSTANT: u8 = 1 << 1;
    /// One comes out as far from the other door as one was from this one.
    pub const IS_RELATIVE: u8 = 1 << 2;
}

impl From<&Teleport> for Door {
    /// A place with a number that is none or has no end becomes the middle of the world.
    fn from(record: &Teleport) -> Self {
        let &Teleport { door, position, angle, flags, cell } = record;
        Self { other: door, position: finite(position), angle: finite(angle), flags, cell }
    }
}

/// The vector, or zeros if one of its numbers is none or has no end.
pub(crate) fn finite(vector: Vec3) -> Vec3 {
    if vector.is_finite() { vector } else { Vec3::ZERO }
}

impl References {
    /// The door that a door leads to, if it is in the world now.
    pub fn other_door(&self, key: ReferenceKey) -> Option<ReferenceKey> {
        self.key(self.extra.doors.get(key)?.other?.id)
    }

    /// The cell that a door leads to, if the other door is in the world now.
    pub fn cell_behind(&self, key: ReferenceKey) -> Option<Link<Cell>> {
        self.get(self.other_door(key)?)?.cell
    }

    /// Where one comes out of this door from the other one, and which way one looks then. The other door knows that,
    /// so it has to be in the world.
    pub fn exit(&self, key: ReferenceKey) -> Option<(Vec3, Vec3)> {
        let other = self.extra.doors.get(self.other_door(key)?)?;
        Some((other.position, other.angle))
    }

    /// Lets a door lead somewhere, or nowhere. The other door stays as it is.
    pub fn set_door(&mut self, key: ReferenceKey, door: Option<Door>) {
        let Some(reference) = self.get_mut(key) else { return };
        reference.note_change(ObjectChanges::TELEPORT);
        match door {
            Some(door) => self.extra.doors.insert(key, door),
            None => self.extra.doors.remove(key),
        };
    }
}
