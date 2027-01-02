//! The figure on the page with the player's things: where on the body armor protects.

use f4_forms::{Link, keyword::Keyword};

use crate::items::Object;

/// A place of the figure, in the order in which the movie has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// All of the body, below armor. What is worn there protects the trunk and limbs alike.
    Body,
    /// The left leg, over clothes.
    LeftLeg,
    /// The right leg, over clothes.
    RightLeg,
    /// The left arm, over clothes.
    LeftArm,
    /// The right arm, over clothes.
    RightArm,
    /// The chest, over clothes.
    Chest,
    /// The top of the head.
    Head,
    /// The eyes.
    Eyes,
    /// The mouth, by something that covers the beard too.
    Mouth,
}

impl Place {
    /// All of them.
    pub const ALL: [Self; 9] = [
        Self::Body,
        Self::LeftLeg,
        Self::RightLeg,
        Self::LeftArm,
        Self::RightArm,
        Self::Chest,
        Self::Head,
        Self::Eyes,
        Self::Mouth,
    ];

    /// The bits of the parts of the body that belong to a place, by their numbers in the editor less 30.
    fn parts(self) -> u32 {
        match self {
            Self::Body => 0b1_1111 << 6,
            Self::Chest => 1 << 11,
            Self::LeftArm => 1 << 12,
            Self::RightArm => 1 << 13,
            Self::LeftLeg => 1 << 14,
            Self::RightLeg => 1 << 15,
            Self::Head => 1 | 1 << 16,
            Self::Eyes => 1 << 17,
            Self::Mouth => 0b11 << 18,
        }
    }
}

/// The places that a piece of clothes or armor protects.
///
/// `frame` is the label of the frame of power armor, which counts as being everywhere on the body.
pub fn places(object: Object<'_>, frame: Option<Link<Keyword>>) -> impl Iterator<Item = Place> {
    let Object::Armor(armor) = object else { return Covered::default().into_places() };
    let parts = armor.data.body_parts;
    let is_frame = frame.is_some_and(|label| object.labels().contains(&label));
    Covered { parts, is_frame }.into_places()
}

/// What something covers.
#[derive(Clone, Copy, Debug, Default)]
struct Covered {
    parts: u32,
    is_frame: bool,
}

impl Covered {
    fn into_places(self) -> impl Iterator<Item = Place> {
        Place::ALL.into_iter().filter(move |place| {
            let covered = self.parts & place.parts();
            match place {
                Place::Body => covered != 0 || self.is_frame,
                Place::Mouth => covered == place.parts(),
                _ => covered != 0,
            }
        })
    }
}

/// Which part of its protection a piece of armor gives to each place that it covers.
///
/// What is worn on all of the body counts for the chest and four limbs, and everything on the head counts once.
pub fn share(places: impl IntoIterator<Item = Place>) -> f32 {
    const TRUNK_AND_LIMBS: u8 = 5;
    let (mut on_body, mut is_underwear, mut is_on_head) = (0, false, false);
    for place in places {
        match place {
            Place::Body => is_underwear = true,
            Place::LeftLeg | Place::RightLeg | Place::LeftArm | Place::RightArm | Place::Chest => on_body += 1,
            Place::Head | Place::Eyes | Place::Mouth => is_on_head = true,
        }
    }
    1.0 / f32::from(if is_underwear { TRUNK_AND_LIMBS } else { on_body } + u8::from(is_on_head))
}

#[cfg(test)]
mod tests {
    use f4_forms::{Form, FormId, Link, equipment::Armor};

    use super::{Place, places, share};
    use crate::items::Object;

    fn armor(body_parts: u32, labels: &[u32]) -> Form<Armor> {
        let mut armor = Form::<Armor>::default();
        armor.data.body_parts = body_parts;
        armor.data.equipment.keywords.0 = labels.iter().map(|label| Link::new(FormId(*label))).collect();
        armor
    }

    #[test]
    fn armor_protects_where_it_is_worn() {
        let frame = Some(Link::new(FormId(7)));
        let found = |armor: &Form<Armor>| {
            let places: Vec<_> = places(Object::Armor(armor), frame).collect();
            let share = share(places.iter().copied());
            (places, share)
        };
        // A suit with sleeves of armor, a helmet with goggles, a bandana, a beard alone, and a frame.
        assert_eq!(found(&armor(0x3700, &[])), (vec![Place::Body, Place::LeftArm, Place::RightArm], 0.2));
        assert_eq!(found(&armor(0x0003_0001, &[])), (vec![Place::Head, Place::Eyes], 1.0));
        assert_eq!(found(&armor(0x000c_0800, &[])), (vec![Place::Chest, Place::Mouth], 0.5));
        assert_eq!(found(&armor(0x0004_0000, &[])).0, []);
        assert_eq!(found(&armor(0, &[7])), (vec![Place::Body], 0.2));
    }
}
