//! Limbs that come off: which triangles of a body, of clothes and of armor are drawn then, and what appears instead.
//!
//! A mesh that can lose limbs has its triangles in segments, one for each limb. [`segments`] keeps which of them are
//! shown, [`worn`] hides the skin under clothes, and [`swap`] and [`cut`] are the two ways in which limbs come off:
//!
//! - Parts of creatures and robots come off as they are in the mesh. The limb is a copy that shows only its segment.
//! - The limbs of people are cut anywhere between two joints, which divides triangles.
//!
//! [`fate`] says which limbs a deadly hit breaks, [`lost`] what an actor lost, and [`wound`] what flies around.

pub mod cut;
pub mod fate;
pub mod lost;
pub mod segments;
pub mod swap;
pub mod worn;
pub mod wound;

use f4_forms::{body::BodyPart, race::Race};

/// A kind of body part, as [`BodyPartNumbers::kind`](f4_forms::body::BodyPartNumbers::kind) has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Limb(pub u8);

impl Limb {
    /// The trunk. What happens to it happens to the whole body.
    pub const TORSO: Self = Self(0);
    /// The head.
    pub const HEAD: Self = Self(1);
}

/// What can happen to a body part, as bits of [`BodyPartNumbers::flags`](f4_forms::body::BodyPartNumbers::flags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Ability {
    /// It can come off.
    Sever = 1,
    /// It can burst.
    Burst = 1 << 3,
    /// It comes off as it is in the mesh, and is not cut.
    ComeOffWhole = 1 << 4,
    /// It bleeds in another way while it is crippled.
    BleedOtherwise = 1 << 5,
    /// It always bursts when a deadly hit breaks it, if its chance is 100 percent.
    AlwaysBurst = 1 << 6,
    /// It shows a wound while it is crippled.
    ShowWound = 1 << 7,
}

impl Ability {
    /// Whether a body part has it.
    pub fn is_of(self, part: &BodyPart) -> bool {
        part.numbers.flags & self as u8 != 0
    }
}

/// Which limb a body part is.
pub fn limb_of(part: &BodyPart) -> Limb {
    Limb(part.numbers.kind)
}

/// Whether a body part comes off as it is in the mesh. The trunk always does.
pub fn comes_off_whole(part: &BodyPart) -> bool {
    Ability::ComeOffWhole.is_of(part) || limb_of(part) == Limb::TORSO
}

/// Whether the armor of a race breaks piece by piece before its limbs do, as that of robots and synths.
pub fn has_breakable_armor(race: &Race) -> bool {
    const BREAKABLE_ARMOR: u32 = 1 << 12;
    race.numbers.more_flags & BREAKABLE_ARMOR != 0
}
