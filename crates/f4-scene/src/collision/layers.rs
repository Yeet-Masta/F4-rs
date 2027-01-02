//! What collides with what, from the plugins.

use f4_forms::{Forms, form::Link, physics::CollisionLayer};
use f4_physics::Layers;

/// How many layers the game can have.
const COUNT: u32 = 64;

/// The layers that the plugins have. Those that none has collide with all, which only matters without the main plugin:
/// that one has all layers of the game.
///
/// If two have the same number, the first one counts. But a layer is a trigger if any of them says so.
pub fn layers(forms: &Forms) -> Layers {
    /// Flag of a [`CollisionLayer`].
    const ONLY_NOTICES: u32 = 1;

    let mut layers = Layers { collides: [u64::MAX; COUNT as usize], triggers: 0 };
    let mut known = 0;
    for CollisionLayer { index, flags, collides_with, .. } in forms.collision_layers.iter().map(|form| &form.data) {
        if *index < COUNT && known & bit(*index) == 0 {
            known |= bit(*index);
            let others = collides_with.iter().flatten().filter_map(|&other: &Link<_>| forms.get(other));
            layers.collides[*index as usize] = others.fold(0, |all, other| all | bit(other.data.index));
        }
        if flags & ONLY_NOTICES != 0 {
            layers.triggers |= bit(*index);
        }
    }
    layers
}

/// The bit of a layer. As in the original, numbers that are too high begin again at 0.
fn bit(index: u32) -> u64 {
    1_u64.wrapping_shl(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forms, record};

    #[test]
    fn layers_collide_as_their_records_say() {
        let layer = |id, index: u32, flags: u32, others: &[u32]| {
            let others: Vec<u8> = others.iter().flat_map(|other: &u32| other.to_le_bytes()).collect();
            let fields: [(&str, &[u8]); 3] =
                [("BNAM", &index.to_le_bytes()), ("GNAM", &flags.to_le_bytes()), ("CNAM", &others)];
            record("COLL", id, 0, &fields)
        };
        let layers = layers(&forms(&[
            layer(0x800, 1, 0, &[0x801, 0x802]),
            layer(0x801, 2, 1, &[0x800, 0x999]),
            layer(0x802, 63, 2, &[]),
            // The number of another one.
            layer(0x803, 1, 1, &[0x803]),
        ]));
        assert_eq!(layers.collides[1], 1 << 2 | 1 << 63);
        assert_eq!(layers.collides[2], 1 << 1);
        assert_eq!(layers.collides[63], 0);
        assert_eq!(layers.collides[0], u64::MAX);
        assert_eq!(layers.triggers, 1 << 1 | 1 << 2);
    }
}
