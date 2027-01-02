//! Where on the body armor is worn: the little figure on the page, and what the player wears below.

use f4_forms::{Link, keyword::Keyword};

use crate::items::{Object, Thing};

/// The torso, arms and legs, without what is worn over them.
const UNDER_ARMOR: u32 = 0b1_1111 << 6;

/// The parts of the body that armor is on, a bit for each. Anything else is on none.
pub(super) fn parts(object: Object<'_>) -> u32 {
    if let Object::Armor(form) = object { form.data.body_parts } else { 0 }
}

/// Which parts of the figure light up for armor, in the order in which the movie has them: all that is below armor, the
/// left leg, the right leg, the left arm, the right arm, the torso, the head, the eyes and the face.
pub(super) fn figure(object: Object<'_>, power_armor_frame: Option<Link<Keyword>>) -> [bool; 9] {
    const TORSO: u32 = 1 << 11;
    const LEFT_ARM: u32 = 1 << 12;
    const RIGHT_ARM: u32 = 1 << 13;
    const LEFT_LEG: u32 = 1 << 14;
    const RIGHT_LEG: u32 = 1 << 15;
    /// The top of the hair, or a headband.
    const HEAD: u32 = 1 | 1 << 16;
    const EYES: u32 = 1 << 17;
    /// A beard and the mouth, which both have to be covered.
    const FACE: u32 = 0b11 << 18;

    let worn = parts(object);
    let is_on = |parts: u32| worn & parts != 0;
    let is_frame = power_armor_frame.is_some_and(|label| object.labels().contains(&label));
    [
        is_on(UNDER_ARMOR) || is_frame,
        is_on(LEFT_LEG),
        is_on(RIGHT_LEG),
        is_on(LEFT_ARM),
        is_on(RIGHT_ARM),
        is_on(TORSO),
        is_on(HEAD),
        is_on(EYES),
        worn & FACE == FACE,
    ]
}

/// What the player wears below armor, with the numbers that the movie has for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underwear {
    /// Nothing but their own skin.
    #[default]
    None,
    /// Some clothes.
    Clothes,
    /// The suit of a vault.
    VaultSuit,
}

impl Underwear {
    /// What is worn among the player's things. As in the original, only things count of which the first stack is worn.
    pub(super) fn of(things: &[Thing<'_>], vault_suit: Option<Link<Keyword>>) -> Self {
        let worn = things.iter().find(|thing| thing.stack == 0 && thing.is_worn() && thing.object.is_underwear());
        match worn {
            None => Self::None,
            Some(thing) if vault_suit.is_some_and(|label| thing.object.labels().contains(&label)) => Self::VaultSuit,
            Some(_) => Self::Clothes,
        }
    }
}
