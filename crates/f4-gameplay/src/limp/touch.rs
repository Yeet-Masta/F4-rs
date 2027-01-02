//! What touches ragdolls, for graphs that wait for it.

use f4_physics::{BodyKey, Engine, Physics};
use f4_world::ActorKey;

use super::LimpBody;

/// Notes which parts of ragdolls something touches in a step, once its contacts are known.
///
/// Things of the same [group](f4_physics::Filter::group) do not count, nor do those that belong to the same person.
/// Triggers touch nothing.
pub fn find(all: &mut [(ActorKey, LimpBody)], engine: &Engine, is_own: &dyn Fn(ActorKey, BodyKey) -> bool) {
    let owners: Vec<_> = all.iter().map(|(_, body)| engine.bodies(body.system)).collect();
    let owner_of = |body: BodyKey| {
        owners.iter().enumerate().find_map(|(owner, bodies)| {
            let part = bodies.iter().position(|other| *other == body)?;
            Some((owner, part))
        })
    };
    let group_of = |body| engine.world().filter(body).map(|filter| filter.group);
    for found in engine.contacts().found() {
        if !found.contact.points().iter().any(|point| point.distance <= 0.0) {
            continue;
        }
        let [one, other] = found.bodies;
        if group_of(one) == group_of(other) {
            continue;
        }
        for (own, other) in [(one, other), (other, one)] {
            let Some((owner, part)) = owner_of(own) else { continue };
            let (who, body) = &mut all[owner];
            if !is_own(*who, other) {
                body.touched.resize(owners[owner].len(), false);
                body.touched[part] = true;
            }
        }
    }
}
