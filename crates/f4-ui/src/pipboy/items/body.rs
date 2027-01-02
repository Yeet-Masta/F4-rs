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
pub fn figure(object: Object<'_>, power_armor_frame: Option<Link<Keyword>>) -> [bool; 9] {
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

/// How many of the six places for armor are covered: torso, arms, legs and head. What is worn below armor covers all but
/// the head. The page about the player counts this.
pub fn covered_places(object: Object<'_>, power_armor_frame: Option<Link<Keyword>>) -> usize {
    let [below, limbs_and_head @ ..] = figure(object, power_armor_frame);
    let (limbs, head) = limbs_and_head.split_at(5);
    let limbs = if below { limbs.len() } else { limbs.iter().filter(|is_covered| **is_covered).count() };
    limbs + usize::from(head.contains(&true))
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

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};
    use f4_world::item::Item;

    use super::{Underwear, figure};
    use crate::items::{Object, Worn, testing};

    #[test]
    fn armor_lights_up_where_it_is_worn() {
        let mut armor = testing::armor(1, "Mask", 5);
        for (parts, lit) in [
            (1 << 6, &[0][..]),
            (1 << 11 | 1 << 14, &[1, 5]),
            (1, &[6]),
            (1 << 17, &[7]),
            (1 << 18, &[]),
            (0b11 << 18, &[8]),
        ] {
            armor.data.body_parts = parts;
            let figure = figure(Object::Armor(&armor), None).into_iter().enumerate();
            let found: Vec<_> = figure.filter(|(_, is_lit)| *is_lit).map(|(place, _)| place).collect();
            assert_eq!(found, lit, "{parts:b}");
        }
    }

    #[test]
    fn the_suit_of_a_vault_is_no_other_clothes() {
        let label = Link::new(FormId(9));
        let mut clothes = testing::armor(1, "Clothes", 0);
        clothes.data.body_parts = 1 << 6;
        let mut suit = clothes.clone();
        suit.data.equipment.keywords.0.push(label);
        let item = Item::default();
        let worn = |form| {
            let mut thing = testing::thing(Object::Armor(form), 0, 1, &item);
            thing.worn = Worn::FIRST;
            Underwear::of(&[thing], Some(label))
        };
        assert_eq!((worn(&clothes), worn(&suit)), (Underwear::Clothes, Underwear::VaultSuit));
        let lying = testing::thing(Object::Armor(&suit), 0, 1, &item);
        assert_eq!(Underwear::of(&[lying], Some(label)), Underwear::None);
    }
}
