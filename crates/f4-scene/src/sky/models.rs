//! Models that stand in the world but belong to the sky, such as banks of clouds on the horizon.

use std::collections::HashSet;

use f4_forms::{Any, FormId, Forms, Link};
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3, Vec3Swizzles};

use super::{ObjectSettings, Sky};

/// The models of the sky that stand in the world now.
///
/// One sees them from any distance, and only from afar: they vanish when the player comes near. Each weather lists those
/// that it has.
#[derive(Clone, Debug, Default)]
pub struct SkyModels {
    /// The objects that at least one weather lists.
    listed: HashSet<FormId>,
    placed: Vec<Placed>,
}

/// A model of the sky, and where it stands.
#[derive(Clone, Copy, Debug)]
struct Placed {
    key: ReferenceKey,
    object: FormId,
    position: Vec2,
}

impl SkyModels {
    /// Finds out what belongs to the sky. Nothing of it stands in the world yet.
    pub fn new(forms: &Forms) -> Self {
        let objects = forms.weathers.iter().flat_map(|weather| weather.data.sky_objects.iter().flatten());
        Self { listed: objects.map(|object| object.id).collect(), placed: Vec::new() }
    }

    /// Whether an object belongs to the sky. That holds for all things of its kind, in any weather.
    pub fn contains(&self, object: Link<Any>) -> bool {
        self.listed.contains(&object.id)
    }

    /// Notes that something came into the world, or stands elsewhere now. What does not belong to the sky is left out.
    ///
    /// The game only looks at models with parts that [are lit from outside](super::LitFromOutside::SkyModel). Any other
    /// one is as solid as anything else, and does not belong here.
    pub fn add(&mut self, key: ReferenceKey, object: Link<Any>, position: Vec3) {
        self.remove(key);
        if self.contains(object) {
            self.placed.push(Placed { key, object: object.id, position: position.xy() });
        }
    }

    /// Notes that something is not in the world any more.
    pub fn remove(&mut self, key: ReferenceKey) {
        self.placed.retain(|placed| placed.key != key);
    }

    /// The models that one sees under this sky from a place on the map, and how solid each is, from 0 to 1. Their color is
    /// [`SkyColor::SkyStatics`](f4_forms::weather::SkyColor::SkyStatics).
    pub fn seen(
        &self,
        sky: &Sky<'_>,
        from: Vec2,
        settings: &ObjectSettings,
    ) -> impl Iterator<Item = (ReferenceKey, f32)> {
        /// What is less solid than this is not drawn.
        const LEAST: f32 = 0.01;
        self.placed.iter().filter_map(move |&Placed { key, object, position }| {
            let alpha = sky.object_alpha(Link::new(object), position.distance(from), settings);
            (alpha >= LEAST).then_some((key, alpha))
        })
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{sky::Climate, weather::Weather};
    use f4_world::{Reference, References};

    use super::*;

    const CLOUD: FormId = FormId(0x800);

    #[test]
    fn clouds_are_seen_from_afar_until_they_are_gone() {
        let mut weather = Weather::default();
        weather.sky_objects = vec![Some(Link::new(CLOUD))];
        let climate = Climate::default();
        let sky = Sky::new(&weather, &climate, 12.0);
        let mut references = References::default();
        let [near, far, tree] = [1, 2, 3].map(|number| references.add(Reference::object(FormId(number))).unwrap());
        let mut models = SkyModels { listed: HashSet::from([CLOUD]), ..SkyModels::default() };
        models.add(far, Link::new(CLOUD), Vec3::new(30_000.0, 0.0, 50_000.0));
        // How high it is does not count.
        models.add(near, Link::new(CLOUD), Vec3::new(0.0, 100.0, 50_000.0));
        models.add(tree, Link::new(FormId(0x801)), Vec3::new(30_000.0, 0.0, 0.0));
        let seen =
            |models: &SkyModels, from| -> Vec<_> { models.seen(&sky, from, &ObjectSettings::default()).collect() };
        assert_eq!(seen(&models, Vec2::ZERO), [(far, 1.0)]);
        // 19,500 away from both.
        models.add(near, Link::new(CLOUD), Vec3::new(-9_000.0, 0.0, 0.0));
        assert_eq!(seen(&models, Vec2::new(10_500.0, 0.0)), [(far, 0.5), (near, 0.5)]);
        models.remove(far);
        assert_eq!(seen(&models, Vec2::new(10_500.0, 0.0)), [(near, 0.5)]);
    }
}
