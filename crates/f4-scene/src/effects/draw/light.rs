//! The lights of magic: those of what somebody is under, and those in the hands of who casts it.
//!
//! Which one shines on somebody, and how many there can be, is decided by the effects themselves, in `f4-gameplay`.

use f4_core::maths::Transform;
use f4_forms::{light::Light, placed::PlacedObject};
use f4_render::light::Lamp;

use crate::light::lamp;

/// The light of a record at the place that it shines from.
///
/// Unlike lamps that somebody has placed, it is always on, and as large and strong as its record says.
pub fn at(light: &Light, place: &Transform) -> Option<Lamp> {
    const STARTS_OFF: u32 = 0x20;
    let light = Light { flags: light.flags & !STARTS_OFF, ..light.clone() };
    lamp(&light, &PlacedObject::default(), 0, place, None)
}

/// What a model or a glow of magic gives for its light to hang on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hook {
    /// It is not there yet.
    Waits,
    /// It is on the body itself, as glows are.
    Body,
    /// It is a model. This is the place of its node for light, or else that of the model:
    /// see [`lamp_place`](crate::mesh::lamp_place).
    Model(Transform),
}

/// Where the light of magic shines from: the first of its models. Without one there is no light, and it waits for all
/// that come before that.
pub fn place(hooks: impl IntoIterator<Item = Hook>) -> Option<Transform> {
    for hook in hooks {
        match hook {
            Hook::Waits => return None,
            Hook::Body => {}
            Hook::Model(place) => return Some(place),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    #[test]
    fn lights_hang_on_the_first_model() {
        let at = |x| Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
        let [one, two] = [1.0, 2.0].map(at);
        assert_eq!(place([Hook::Body, Hook::Model(one), Hook::Model(two)]), Some(one));
        assert_eq!(place([Hook::Model(one), Hook::Waits]), Some(one));
        assert_eq!(place([Hook::Waits, Hook::Model(one)]), None);
        assert_eq!(place([Hook::Body]), None);
    }

    #[test]
    fn magic_shines_even_if_its_lamp_starts_off() {
        let light = Light { flags: 0x20, radius: 300, color: [255, 0, 0, 0], fade: 2.0, ..Light::default() };
        let lamp = at(&light, &Transform::IDENTITY).unwrap();
        assert_eq!((lamp.radius, lamp.color, lamp.strength), (300.0, Vec3::X, 2.0));
    }
}
