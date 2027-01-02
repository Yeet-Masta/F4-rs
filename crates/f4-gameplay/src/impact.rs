//! What one sees and hears where something hits: which [`Impact`] it is, where its effect points to, and which of its
//! sounds is heard.
//!
//! What the marks look like that it leaves is up to `f4_scene::decals`. Nothing here plays a sound or shows an effect:
//! whoever asks gets the forms.

pub mod blow;
pub mod collision;
pub mod step;

use f4_core::maths::{self, Transform};
use f4_forms::{
    Any, Forms, Link,
    impact::{Impact, ImpactDirection, ImpactSet},
    physics::MaterialType,
};
use glam::Vec3;

/// What happens where something with this set hits this material.
///
/// A material that the set does not have gets the impact of its parent, or of the parent's parent, and so on.
pub fn impact_on(forms: &Forms, set: Link<ImpactSet>, material: Link<MaterialType>) -> Option<Link<Impact>> {
    let set = &forms.get(set)?.data;
    find_impact(set, material, |material| forms.get(material)?.data.parent)
}

fn find_impact(
    set: &ImpactSet,
    material: Link<MaterialType>,
    parent: impl Fn(Link<MaterialType>) -> Option<Link<MaterialType>>,
) -> Option<Link<Impact>> {
    /// More than any material has. Only a faulty mod has one that is its own ancestor.
    const MOST_ANCESTORS: usize = 64;
    std::iter::successors(Some(material), |&material| parent(material))
        .take(MOST_ANCESTORS)
        .find_map(|material| set.impact(material))
}

/// The ray that looks for the surface that an effect of a thing hits, such as a fist on the ground: its start, and the
/// way to its end.
///
/// `place` is that of a node of the thing, or of the thing itself. If the effect `turns` with it, `direction` is as the
/// node sees it. The ray begins a bit before the node, so that one which touches the surface finds it too.
pub fn ray(place: &Transform, direction: Vec3, length: f32, turns: bool) -> (Vec3, Vec3) {
    const BEFORE: f32 = 5.0;
    let direction = maths::direction(if turns { place.rotation * direction } else { direction });
    (place.translation - direction * BEFORE, direction * length)
}

/// How something came to a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// Where it was going.
    pub path: Vec3,
    /// Where the surface faces.
    pub normal: Vec3,
    /// Whether it came from behind, as through a wall that is only a sheet.
    pub is_from_behind: bool,
}

impl Contact {
    /// Where the effect of an impact points to, as a unit vector. What comes from behind goes on.
    pub fn effect_direction(&self, kind: ImpactDirection) -> Vec3 {
        let Self { path, normal, is_from_behind } = *self;
        maths::direction(match kind {
            ImpactDirection::Surface => normal,
            ImpactDirection::Path | ImpactDirection::Reflection if is_from_behind => path,
            ImpactDirection::Path => -path,
            ImpactDirection::Reflection => path.reflect(maths::direction(normal)),
        })
    }
}

/// The sound of a step or a blow, as one person hears it.
///
/// The second sound is for the player's own steps, and for blows that hit the player. Everything else has the first.
pub fn sound_of(impact: &Impact, is_about_player: bool) -> Option<Link<Any>> {
    let [usual, for_player] = impact.sounds;
    if is_about_player { for_player.or(usual) } else { usual }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    fn link<T>(id: u32) -> Link<T> {
        Link::new(FormId(id))
    }

    #[test]
    fn materials_take_the_impact_of_their_nearest_ancestor() {
        // 3 is a kind of 2, and that of 1. 8 and 9 are each other's parents.
        let parent = |material: Link<MaterialType>| match material.id.0 {
            3 => Some(link(2)),
            2 => Some(link(1)),
            8 => Some(link(9)),
            9 => Some(link(8)),
            _ => None,
        };
        let found = |set: &[(u32, u32)], material| {
            let set = ImpactSet { impacts: set.iter().map(|&(from, to)| (link(from), link(to))).collect() };
            find_impact(&set, link(material), parent).map(|impact| impact.id.0)
        };
        assert_eq!(found(&[(1, 10), (2, 20)], 3), Some(20));
        assert_eq!(found(&[(1, 10)], 3), Some(10));
        assert_eq!(found(&[(3, 30)], 2), None);
        assert_eq!(found(&[(1, 10)], 8), None);
    }

    #[test]
    fn effects_bounce_off_or_go_on() {
        // Down and to the right, onto the floor.
        let contact = Contact { path: Vec3::new(3.0, 0.0, -4.0), normal: Vec3::Z * 2.0, is_from_behind: false };
        let close = |a: Vec3, b: Vec3| assert!(a.distance(b) < 1e-6, "{a} instead of {b}");
        close(contact.effect_direction(ImpactDirection::Surface), Vec3::Z);
        close(contact.effect_direction(ImpactDirection::Path), Vec3::new(-0.6, 0.0, 0.8));
        close(contact.effect_direction(ImpactDirection::Reflection), Vec3::new(0.6, 0.0, 0.8));
        let behind = Contact { is_from_behind: true, ..contact };
        close(behind.effect_direction(ImpactDirection::Surface), Vec3::Z);
        close(behind.effect_direction(ImpactDirection::Path), Vec3::new(0.6, 0.0, -0.8));
        close(behind.effect_direction(ImpactDirection::Reflection), Vec3::new(0.6, 0.0, -0.8));
    }

    #[test]
    fn the_player_hears_the_second_sound() {
        let both = Impact { sounds: [Some(link(1)), Some(link(2))], ..Impact::default() };
        let one = Impact { sounds: [Some(link(1)), None], ..Impact::default() };
        assert_eq!([sound_of(&both, false), sound_of(&both, true)], [Some(link(1)), Some(link(2))]);
        assert_eq!([sound_of(&one, false), sound_of(&one, true)], [Some(link(1)); 2]);
    }
}
