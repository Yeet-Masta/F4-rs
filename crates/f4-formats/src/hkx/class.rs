//! What the classes of Havok store.

use super::classes::ALL;

/// A class of Havok, as the game describes it to itself.
#[derive(Debug)]
pub struct Class {
    /// Its name, as in the files.
    pub name: &'static str,
    /// The class that it extends. The parent's members come first.
    pub parent: Option<&'static Self>,
    /// How many bytes an object of it has.
    pub size: usize,
    /// A checksum of its description. Files have it too, so it tells whether they mean the same class.
    pub signature: u32,
    /// Its own members, without those of the parent.
    pub members: &'static [Member],
}

/// A member of a [`Class`].
#[derive(Debug)]
pub struct Member {
    /// Its name.
    pub name: &'static str,
    /// Where it is in an object.
    pub offset: usize,
    /// What it holds.
    pub kind: Kind,
}

/// What a [`Member`] holds.
///
/// Enums and flags have the kind of the number that stores them.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// Yes or no, in a byte.
    Bool,
    /// A whole number of 8 bits, which can be negative.
    I8,
    /// A whole number of 8 bits.
    U8,
    /// A whole number of 16 bits, which can be negative.
    I16,
    /// A whole number of 16 bits.
    U16,
    /// A whole number of 32 bits, which can be negative.
    I32,
    /// A whole number of 32 bits.
    U32,
    /// A whole number of 64 bits, which can be negative.
    I64,
    /// A whole number of 64 bits.
    U64,
    /// A number with a fraction, of 32 bits.
    Real,
    /// The upper half of a [`Self::Real`].
    Half,
    /// Four numbers, of which a place or a direction uses three.
    Vector,
    /// A rotation.
    Quaternion,
    /// Three columns of four numbers each.
    Matrix3,
    /// Four columns of four numbers each. The last one is the place.
    Matrix4,
    /// A place, a rotation and a size.
    Pose,
    /// Text, which is elsewhere in the file.
    Text,
    /// Another object, which has the named class or extends it.
    Link(&'static str),
    /// Another object of any class.
    AnyLink,
    /// A part with members of its own.
    Struct(&'static Class),
    /// Any number of values, which are elsewhere in the file.
    Array(&'static Self),
    /// Any number of values, which follow soon after the object.
    NearArray(&'static Self),
    /// This many values.
    Several(usize, &'static Self),
    /// This many bytes that only the running game uses.
    Unsaved(usize),
    /// An [array](Self::Array) that only the running game uses. It is empty.
    UnsavedArray,
}

impl Class {
    /// Finds a class by its name.
    ///
    /// Only those are known that the files of the game use.
    pub fn find(name: &str) -> Option<&'static Self> {
        ALL.binary_search_by_key(&name, |class| class.name).ok().map(|index| ALL[index])
    }

    /// Every known class, by name.
    pub fn all() -> &'static [&'static Self] {
        ALL
    }

    /// This class, the one that it extends, and so on.
    pub fn ancestry(&'static self) -> impl Iterator<Item = &'static Self> {
        std::iter::successors(Some(self), |class| class.parent)
    }

    /// Whether this is the named class or extends it.
    pub fn is_a(&'static self, name: &str) -> bool {
        self.ancestry().any(|class| class.name == name)
    }
}

impl Kind {
    /// How many bytes a value takes in its object.
    pub fn size(self) -> usize {
        match self {
            Self::Bool | Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 | Self::Half => 2,
            Self::I32 | Self::U32 | Self::Real | Self::NearArray(_) => 4,
            Self::I64 | Self::U64 | Self::Text | Self::Link(_) | Self::AnyLink => 8,
            Self::Vector | Self::Quaternion | Self::Array(_) | Self::UnsavedArray => 16,
            Self::Matrix3 | Self::Pose => 48,
            Self::Matrix4 => 64,
            Self::Struct(class) => class.size,
            Self::Several(count, kind) => count * kind.size(),
            Self::Unsaved(size) => size,
        }
    }

    /// Whether values of it are only numbers, which need no look at the rest of the file.
    pub(super) fn is_plain(self) -> bool {
        match self {
            Self::Text
            | Self::Link(_)
            | Self::AnyLink
            | Self::Struct(_)
            | Self::Array(_)
            | Self::NearArray(_)
            | Self::Unsaved(_)
            | Self::UnsavedArray => false,
            Self::Several(_, kind) => kind.is_plain(),
            Self::Bool
            | Self::I8
            | Self::U8
            | Self::I16
            | Self::U16
            | Self::I32
            | Self::U32
            | Self::I64
            | Self::U64
            | Self::Real
            | Self::Half
            | Self::Vector
            | Self::Quaternion
            | Self::Matrix3
            | Self::Matrix4
            | Self::Pose => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_can_be_found() {
        assert!(ALL.is_sorted_by_key(|class| class.name), "the search needs this order");
        for class in ALL {
            assert!(std::ptr::eq(Class::find(class.name).unwrap(), *class), "{}", class.name);
        }
        assert!(Class::find("hkpNothing").is_none());
    }

    #[test]
    fn members_lie_in_their_class() {
        for class in ALL {
            let mut end = 0;
            for member in class.members {
                assert!(member.offset >= end, "{}::{}", class.name, member.name);
                end = member.offset + member.kind.size();
            }
            assert!(end <= class.size, "{}", class.name);
        }
    }

    #[test]
    fn a_class_is_what_it_extends() {
        let sphere = Class::find("hknpSphereShape").unwrap();
        assert!(sphere.is_a("hknpSphereShape") && sphere.is_a("hknpShape") && sphere.is_a("hkReferencedObject"));
        assert!(!sphere.is_a("hknpCapsuleShape"));
    }
}
