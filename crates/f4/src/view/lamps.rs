//! Lamps that somebody has placed, as they are at a moment.

use f4_core::{maths::Transform, random::Random};
use f4_forms::light::Light;
use f4_render::light::Lamp;
use f4_scene::light::flicker::{Change, Flicker, Glow};

/// A lamp in a cell.
pub struct PlacedLamp<'a> {
    /// With its full strength, at its own place.
    steady: Lamp,
    /// Nothing if it shines evenly.
    flame: Option<Flame<'a>>,
}

/// What makes a lamp flicker.
struct Flame<'a> {
    light: &'a Light,
    change: Change,
    /// The place of the node that the lamp hangs on.
    place: Transform,
    flicker: Flicker,
    /// Nothing before it has begun.
    glow: Option<Glow>,
}

impl<'a> PlacedLamp<'a> {
    /// A lamp of a kind that hangs on a node at this place.
    pub fn new(steady: Lamp, light: &'a Light, place: Transform) -> Self {
        let flame = |change| Flame { light, change, place, flicker: Flicker::default(), glow: None };
        Self { steady, flame: Change::of(light).map(flame) }
    }

    /// Lets it flicker for some seconds.
    pub fn go_on(&mut self, seconds: f32, random: &mut Random) {
        if let Some(Flame { light, change, flicker, glow, .. }) = &mut self.flame {
            *glow = Some(flicker.update(*change, light, seconds, random));
        }
    }

    /// The lamp at this moment.
    pub fn now(&self) -> Lamp {
        let glow = self.flame.as_ref().and_then(|flame| Some((flame.glow?, &flame.place)));
        glow.map_or(self.steady, |(glow, place)| glow.on(&self.steady, place))
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    #[test]
    fn only_lamps_that_flicker_change() {
        const FLICKERS: u32 = 8;
        let place = Transform { translation: Vec3::new(10.0, 20.0, 30.0), ..Transform::IDENTITY };
        let steady = Lamp { position: place.translation, strength: 2.0, mask: Some(3), ..Lamp::default() };
        let random = &mut Random::new(1);
        for flags in [0, FLICKERS] {
            let light =
                Light { flags, flicker_rate: 1.0, flicker_strength: 0.5, flicker_movement: 4.0, ..Light::default() };
            let mut lamp = PlacedLamp::new(steady, &light, place);
            assert_eq!(lamp.now(), steady);
            let moments: Vec<_> = (0..60)
                .map(|_| {
                    lamp.go_on(1.0 / 30.0, random);
                    lamp.now()
                })
                .collect();
            if flags == 0 {
                assert!(moments.iter().all(|moment| *moment == steady));
                continue;
            }
            assert!(moments.windows(2).all(|pair| pair[0].strength != pair[1].strength));
            for Lamp { position, strength, mask, .. } in moments {
                assert!((1.0..=2.0).contains(&strength) && mask == Some(3), "{strength}");
                assert!(position.distance(place.translation) <= 4.0, "{position}");
            }
        }
    }
}
