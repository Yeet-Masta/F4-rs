//! The lights of magic: those of what somebody is under, and those in the hands of who casts it.

use f4_core::{maths::Transform, settings::settings};
use f4_forms::{light::Light, placed::PlacedObject};
use f4_render::light::Lamp;

use crate::light::lamp;

settings! {
    /// How many lights of magic there can be.
    pub struct MagicLightSettings {
        /// No new one begins while there are more than this, so that one more can be there.
        most: i32 = Game("iMagicLightMaxCount", 4),
    }
}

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

/// Which magic shines on whom. `K` names somebody, and `E` the magic that they are under.
#[derive(Clone, Debug, PartialEq)]
pub struct MagicLights<K, E> {
    lit: Vec<(K, E)>,
}

impl<K, E> Default for MagicLights<K, E> {
    fn default() -> Self {
        Self { lit: Vec::new() }
    }
}

impl<K: Copy + PartialEq, E: Copy + PartialEq> MagicLights<K, E> {
    /// Chooses the light of somebody from all magic with a light that they are under, each with its magnitude. Only the
    /// strongest shines, and of equal ones the first. Magic that is dispelled already does not belong to them.
    ///
    /// `can_begin` says whether it has a light and a [`place`] for that. It is only asked if the light is not there yet.
    pub fn choose(
        &mut self,
        who: K,
        magic: impl IntoIterator<Item = (E, f32)>,
        can_begin: impl FnOnce(E) -> bool,
        settings: &MagicLightSettings,
    ) -> Option<E> {
        let strongest = magic.into_iter().reduce(|best, next| if best.1 >= next.1 { best } else { next });
        let strongest = strongest.map(|(magic, _)| magic);
        if let Some(now) = self.of(who)
            && Some(now) == strongest
        {
            return Some(now);
        }
        self.lit.retain(|(other, _)| *other != who);
        let is_free = i32::try_from(self.lit.len()).is_ok_and(|count| count <= settings.most);
        let new = strongest.filter(|&magic| is_free && can_begin(magic));
        self.lit.extend(new.map(|magic| (who, magic)));
        new
    }

    /// The magic that shines on somebody.
    pub fn of(&self, who: K) -> Option<E> {
        self.lit.iter().find(|(other, _)| *other == who).map(|&(_, magic)| magic)
    }

    /// Somebody is gone, and their light with them.
    pub fn remove(&mut self, who: K) {
        self.lit.retain(|(other, _)| *other != who);
    }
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
    fn only_the_strongest_shines() {
        let settings = MagicLightSettings::default();
        let mut lights = MagicLights::default();
        let mut choose = |magic: &[(u8, f32)]| lights.choose('a', magic.iter().copied(), |_| true, &settings);
        assert_eq!(choose(&[(1, 5.0), (2, 5.0)]), Some(1));
        assert_eq!(choose(&[(1, 5.0), (2, 5.5), (3, 1.0)]), Some(2));
        assert_eq!(choose(&[(3, 1.0)]), Some(3));
        assert_eq!(choose(&[]), None);
    }

    #[test]
    fn there_are_five_at_most() {
        let settings = MagicLightSettings::default();
        let mut lights = MagicLights::default();
        let mut begin = |who: u8| lights.choose(who, [(who, 1.0)], |_| true, &settings).is_some();
        assert_eq!([0, 1, 2, 3, 4, 5, 4].map(&mut begin), [true, true, true, true, true, false, true]);
        lights.remove(2);
        // One that waits for its model takes nothing away from others.
        assert_eq!(lights.choose(5, [(5, 1.0)], |_| false, &settings), None);
        assert_eq!(lights.choose(6, [(6, 1.0)], |_| true, &settings), Some(6));
        assert_eq!((lights.of(5), lights.of(6)), (None, Some(6)));
    }

    #[test]
    fn magic_shines_even_if_its_lamp_starts_off() {
        let light = Light { flags: 0x20, radius: 300, color: [255, 0, 0, 0], fade: 2.0, ..Light::default() };
        let lamp = at(&light, &Transform::IDENTITY).unwrap();
        assert_eq!((lamp.radius, lamp.color, lamp.strength), (300.0, Vec3::X, 2.0));
    }
}
