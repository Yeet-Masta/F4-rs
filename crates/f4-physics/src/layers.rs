//! What collides with what.

use crate::{body::Filter, query::Sought};

/// Which layers see each other, as the plugins say. There can be 64.
///
/// It is the same for a whole game, so an engine gets it when its world is made, and no question has to bring it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layers {
    /// One bit for each layer that a layer collides with.
    pub collides: [u64; 64],
    /// The layers that only notice what touches them, and stop nothing.
    pub triggers: u64,
}

/// Gives [groups](Filter::group) to what has none yet.
#[derive(Clone, Copy, Debug)]
pub struct Groups {
    /// The last one that was new.
    last: u16,
}

impl Groups {
    /// Those below are for things that the game itself knows, such as the player.
    const FIRST: u16 = 10;
    const OF_WATER: u16 = 2;
    const OF_TERRAIN: u16 = 3;
    const OF_TREES: u16 = 4;

    /// The group for everything that belongs together, by the filter of the first body: its own one, the one that all of
    /// its layer share, or else a new one.
    pub fn of(&mut self, first: Filter) -> u16 {
        match (first.group, first.layer) {
            (0, Layers::WATER) => Self::OF_WATER,
            (0, Layers::TERRAIN) => Self::OF_TERRAIN,
            (0, Layers::TREES) => Self::OF_TREES,
            (0, _) => self.next(),
            (own, _) => own,
        }
    }

    /// A new one. After all have been used, they begin again.
    fn next(&mut self) -> u16 {
        self.last = self.last.checked_add(1).unwrap_or(Self::FIRST);
        self.last
    }
}

impl Default for Groups {
    fn default() -> Self {
        Self { last: Self::FIRST }
    }
}

/// Parts of a body, as [`Filter::part`] has them.
mod part {
    pub const HEAD: u8 = 1;
    pub const BODY: u8 = 2;
    pub const SPINE_1: u8 = 3;
    pub const SPINE_2: u8 = 4;
    pub const LEFT_UPPER_ARM: u8 = 5;
    pub const LEFT_FOREARM: u8 = 6;
    pub const LEFT_HAND: u8 = 7;
    pub const LEFT_THIGH: u8 = 8;
    pub const LEFT_CALF: u8 = 9;
    pub const LEFT_FOOT: u8 = 10;
    pub const RIGHT_UPPER_ARM: u8 = 11;
    pub const RIGHT_FOREARM: u8 = 12;
    pub const RIGHT_HAND: u8 = 13;
    pub const RIGHT_THIGH: u8 = 14;
    pub const RIGHT_CALF: u8 = 15;
    pub const RIGHT_FOOT: u8 = 16;
    pub const TAIL: u8 = 17;
    pub const SHIELD: u8 = 18;
    pub const WEAPON: u8 = 20;
    pub const PONYTAIL: u8 = 21;
    pub const WING: u8 = 22;
    pub const CHAIN: u8 = 24;
}

/// Which parts of one body collide with each other. Each pair is here once.
const PARTS: [(u8, &[u8]); 20] = {
    use part::*;
    [
        (HEAD, &[LEFT_FOREARM, LEFT_HAND, RIGHT_FOREARM, RIGHT_HAND, TAIL, WING]),
        (BODY, &[LEFT_FOREARM, LEFT_HAND, LEFT_CALF, RIGHT_FOREARM, RIGHT_HAND, RIGHT_CALF, WING, CHAIN]),
        (SPINE_1, &[LEFT_FOREARM, LEFT_HAND, RIGHT_FOREARM, RIGHT_HAND, WING, CHAIN]),
        (SPINE_2, &[LEFT_FOREARM, LEFT_HAND, RIGHT_FOREARM, RIGHT_HAND, TAIL, WING, CHAIN]),
        (LEFT_UPPER_ARM, &[RIGHT_FOREARM, RIGHT_HAND, WING]),
        (LEFT_FOREARM, &[LEFT_THIGH, RIGHT_UPPER_ARM, RIGHT_FOREARM, RIGHT_HAND, RIGHT_THIGH, TAIL, WING]),
        (LEFT_HAND, &[LEFT_THIGH, LEFT_CALF, LEFT_FOOT, RIGHT_UPPER_ARM, RIGHT_FOREARM]),
        (LEFT_HAND, &[RIGHT_HAND, RIGHT_THIGH, RIGHT_CALF, RIGHT_FOOT, WING]),
        (LEFT_THIGH, &[RIGHT_FOREARM, RIGHT_HAND, RIGHT_THIGH, RIGHT_CALF, RIGHT_FOOT, SHIELD, WING, CHAIN]),
        (LEFT_CALF, &[RIGHT_HAND, RIGHT_THIGH, RIGHT_CALF, RIGHT_FOOT, SHIELD, WING, CHAIN]),
        (LEFT_FOOT, &[RIGHT_HAND, RIGHT_THIGH, RIGHT_CALF, RIGHT_FOOT, SHIELD, WING, CHAIN]),
        (RIGHT_UPPER_ARM, &[WING]),
        (RIGHT_FOREARM, &[RIGHT_THIGH, TAIL, WING]),
        (RIGHT_HAND, &[RIGHT_THIGH, RIGHT_CALF, RIGHT_FOOT, SHIELD, WING]),
        (RIGHT_THIGH, &[SHIELD, WING, CHAIN]),
        (RIGHT_CALF, &[SHIELD, WING, CHAIN]),
        (RIGHT_FOOT, &[SHIELD, WING, CHAIN]),
        (TAIL, &[WING]),
        (SHIELD, &[WING]),
        (WING, &[WEAPON, PONYTAIL]),
    ]
};

impl Layers {
    /// Trees.
    pub const TREES: u8 = 9;
    /// Water.
    pub const WATER: u8 = 11;
    /// Land as a mesh. What a cell outside has is in the layer [`GROUND`](Self::GROUND).
    pub const TERRAIN: u8 = 13;
    /// The ground outside.
    pub const GROUND: u8 = 17;
    /// Parts of somebody alive, which their animation moves.
    pub const BIPED: u8 = 8;
    /// The forms of people and creatures for walls and floors.
    pub const CHARACTER: u8 = 30;
    /// Parts of somebody dead.
    pub const DEAD_BIPED: u8 = 32;
    /// Parts of somebody alive who has no form for walls and floors.
    pub const BIPED_ALONE: u8 = 33;

    /// Whether two bodies collide.
    ///
    /// A body without a [group](Filter::group) collides with everything that is not off, whatever its layer.
    pub fn collide(&self, one: Filter, other: Filter) -> bool {
        if one.is_off || other.is_off {
            return false;
        }
        if one.group == 0 || other.group == 0 {
            return true;
        }
        let both = [one, other];
        let layers_collide = self.sees(one.layer, other.layer);
        // Such as the forms for walls of somebody who is in something else.
        let is_linked_character = both.iter().any(|own| own.layer == Self::CHARACTER && own.is_linked);
        if one.group != other.group {
            let notices = both.iter().any(|own| has(self.triggers, own.layer));
            return layers_collide && (!is_linked_character || notices);
        }
        if !layers_collide || is_linked_character {
            return false;
        }
        if one.is_linked && other.is_linked {
            return one.part.abs_diff(other.part) != 1;
        }
        let is_biped = |own: &Filter| matches!(own.layer, Self::BIPED | Self::DEAD_BIPED | Self::BIPED_ALONE);
        both.iter().all(is_biped) && parts_collide(one.part, other.part)
    }

    /// Whether a question finds a body with a filter.
    ///
    /// If it names [layers](Sought::layers), it finds their bodies, but for those of its own group. Like
    /// [`collide`](Self::collide), it always finds bodies without a group.
    pub fn finds(&self, sought: Sought, body: Filter) -> bool {
        match sought.layers {
            None => self.collide(sought.filter, body),
            Some(layers) => {
                !body.is_off && (body.group == 0 || body.group != sought.filter.group && has(layers, body.layer))
            }
        }
    }

    fn sees(&self, layer: u8, other: u8) -> bool {
        self.collides.get(usize::from(layer)).is_some_and(|&layers| has(layers, other))
    }
}

/// Whether the bit of a layer is set. There are none above 63.
fn has(layers: u64, layer: u8) -> bool {
    layers.checked_shr(layer.into()).unwrap_or(0) & 1 != 0
}

fn parts_collide(one: u8, other: u8) -> bool {
    let has = |from: u8, to: u8| PARTS.iter().any(|(part, others)| *part == from && others.contains(&to));
    has(one, other) || has(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATIC: u8 = 1;
    const TRIGGER: u8 = 12;

    /// Everything collides but things that never move.
    fn layers() -> Layers {
        let mut collides = [u64::MAX; 64];
        collides[usize::from(STATIC)] &= !(1 << STATIC);
        Layers { collides, triggers: 1 << TRIGGER }
    }

    fn filter(layer: u8, group: u16) -> Filter {
        Filter { layer, group, ..Filter::default() }
    }

    #[test]
    fn layers_count_for_bodies_with_groups() {
        let layers = layers();
        assert!(!layers.collide(filter(STATIC, 1), filter(STATIC, 2)));
        assert!(layers.collide(filter(STATIC, 1), filter(STATIC, 0)));
        assert!(layers.collide(filter(STATIC, 1), filter(4, 2)) && !layers.collide(filter(STATIC, 1), filter(4, 1)));
        assert!(!layers.collide(Filter { is_off: true, ..filter(4, 0) }, filter(4, 0)));
        // No bit stands for these, which files could have.
        assert!(!layers.collide(filter(64, 1), filter(4, 2)) && !layers.collide(filter(4, 1), filter(127, 2)));
        assert!(layers.collide(filter(63, 1), filter(63, 2)));
    }

    #[test]
    fn limbs_collide_if_they_can_reach_each_other() {
        let layers = layers();
        let limb = |part| Filter { part, ..filter(Layers::BIPED, 5) };
        assert!(layers.collide(limb(part::HEAD), limb(part::LEFT_HAND)));
        assert!(layers.collide(limb(part::LEFT_HAND), limb(part::HEAD)));
        assert!(!layers.collide(limb(part::HEAD), limb(part::BODY)));
        // Links of a chain collide with all but their neighbors.
        let link = |part| Filter { is_linked: true, ..limb(part) };
        assert!(layers.collide(link(1), link(1)));
        assert!(
            layers.collide(link(1), link(3)) && !layers.collide(link(1), link(2)) && !layers.collide(link(2), link(1))
        );
    }

    #[test]
    fn linked_characters_only_meet_triggers() {
        let layers = layers();
        let character = Filter { is_linked: true, ..filter(Layers::CHARACTER, 1) };
        assert!(layers.collide(character, filter(TRIGGER, 2)) && !layers.collide(character, filter(4, 2)));
        assert!(layers.collide(filter(Layers::CHARACTER, 1), filter(4, 2)));
    }

    #[test]
    fn groups_are_own_or_shared_or_new() {
        let mut groups = Groups::default();
        assert_eq!(groups.of(filter(STATIC, 7)), 7);
        assert_eq!([groups.of(filter(STATIC, 0)), groups.of(filter(STATIC, 0))], [11, 12]);
        assert_eq!([Layers::WATER, Layers::TERRAIN, Layers::TREES].map(|layer| groups.of(filter(layer, 0))), [2, 3, 4]);
        // None is 0, and none is one of those that the game knows.
        groups.last = u16::MAX - 1;
        assert_eq!([groups.of(filter(STATIC, 0)), groups.of(filter(STATIC, 0))], [u16::MAX, 10]);
    }

    #[test]
    fn questions_can_name_layers() {
        let layers = layers();
        let sought = Sought { filter: filter(STATIC, 3), layers: Some(1 << 4) };
        assert!(layers.finds(sought, filter(4, 1)) && !layers.finds(sought, filter(5, 1)));
        assert!(!layers.finds(sought, filter(4, 3)) && layers.finds(sought, filter(5, 0)));
        assert!(!layers.finds(sought, Filter { is_off: true, ..filter(4, 1) }));
        assert!(!layers.finds(Sought { layers: None, ..sought }, filter(STATIC, 1)));
    }
}
