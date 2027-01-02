//! Steps: which impacts a foot has on the ground.

use f4_core::settings::settings;
use f4_forms::{
    Forms, Link,
    footstep::FootstepSet,
    impact::{Impact, ImpactSet},
    physics::MaterialType,
};
use glam::Vec3;

use super::impact_on;

/// How somebody moves. Each way has footsteps of its own, in the order of [`FootstepSet::steps`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gait {
    /// Slowly.
    Walk,
    /// At least half as fast as they can run.
    Run,
    /// As fast as possible.
    Sprint,
    /// Crouching.
    Sneak,
    /// In water.
    Swim,
}

/// What decides about the [`Gait`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether they crouch, but not behind cover.
    pub is_sneaking: bool,
    /// Whether they sprint.
    pub is_sprinting: bool,
    /// How much of their speed is that of running: 0 if they walk, 1 if they run.
    pub running: f32,
}

impl Motion {
    /// How they move.
    pub fn gait(&self) -> Gait {
        if self.is_swimming {
            Gait::Swim
        } else if self.is_sneaking {
            Gait::Sneak
        } else if self.is_sprinting {
            Gait::Sprint
        } else if self.running >= 0.5 {
            Gait::Run
        } else {
            Gait::Walk
        }
    }
}

/// The impacts of a step: one for each different set that what somebody wears has, as shoes and legs of armor.
///
/// `worn` has the sets in the order in which things are worn, and `usual` is for those who wear none. `tag` is what the
/// animation calls the foot.
pub fn impacts(
    forms: &Forms,
    worn: impl IntoIterator<Item = Link<FootstepSet>>,
    usual: Option<Link<FootstepSet>>,
    gait: Gait,
    tag: &str,
    ground: Link<MaterialType>,
) -> Vec<Link<Impact>> {
    let mut sets = Vec::new();
    for set in worn {
        if !sets.contains(&set) {
            sets.push(set);
        }
    }
    if sets.is_empty() {
        sets.extend(usual);
    }
    let set_of = |set| of_foot(forms, &forms.get(set)?.data, gait, tag);
    sets.into_iter().filter_map(|set| impact_on(forms, set_of(set)?, ground)).collect()
}

/// The impacts of the first footstep with this tag.
fn of_foot(forms: &Forms, set: &FootstepSet, gait: Gait, tag: &str) -> Option<Link<ImpactSet>> {
    let mut steps = set.steps[gait as usize].iter().filter_map(|&step| forms.get(step));
    steps.find(|step| step.data.tag.eq_ignore_ascii_case(tag))?.data.impacts
}

/// What touches the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foot {
    /// The left foot.
    Left,
    /// The right foot.
    Right,
    /// Something else: the effect is at the place of the whole body.
    Other,
}

impl Foot {
    /// The foot that an animation means. There is none without a tag.
    pub fn of_tag(tag: &str) -> Option<Self> {
        let tag = tag.to_ascii_lowercase();
        if tag.is_empty() {
            None
        } else if tag.contains("left") {
            Some(Self::Left)
        } else if tag.contains("right") {
            Some(Self::Right)
        } else {
            Some(Self::Other)
        }
    }
}

settings! {
    /// When steps show an effect.
    pub struct StepEffects {
        /// How far from the player it can be, for impacts that do not say it.
        most_distance: f32 = Game("fDefaultFootstepParticleMaxDist", 800.0),
    }
}

impl StepEffects {
    /// How far from the player the effect of a step can be.
    pub fn most_distance_of(&self, impact: &Impact) -> f32 {
        if impact.step_distance > 0.0 { impact.step_distance } else { self.most_distance }
    }

    /// Whether the effect of a step this far from the player is shown. Nobody sees that of their own feet through their
    /// own eyes.
    pub fn is_shown(&self, impact: &Impact, distance: f32, is_through_own_eyes: bool) -> bool {
        let most = self.most_distance_of(impact);
        let has_model = impact.model.path.as_deref().is_some_and(|path| !path.is_empty());
        has_model && !is_through_own_eyes && distance * distance <= most * most
    }
}

/// The ray that looks for the ground below a foot: its start, and how far it goes down. Without ground there is neither
/// an effect nor an explosion.
///
/// `up` is the foot's own z axis.
pub fn ray_to_ground(foot: Vec3, up: Vec3) -> (Vec3, f32) {
    const ALONG_FOOT: f32 = 5.0;
    const ABOVE: f32 = 15.0;
    const LENGTH: f32 = 128.0;
    (foot + up * ALONG_FOOT + Vec3::Z * ABOVE, LENGTH)
}

#[cfg(test)]
mod tests {
    use f4_forms::model::Model;

    use super::*;

    #[test]
    fn swimming_goes_before_sneaking_and_that_before_sprinting() {
        let mut motion = Motion { is_swimming: true, is_sneaking: true, is_sprinting: true, running: 1.0 };
        assert_eq!(motion.gait(), Gait::Swim);
        motion.is_swimming = false;
        assert_eq!(motion.gait(), Gait::Sneak);
        motion.is_sneaking = false;
        assert_eq!(motion.gait(), Gait::Sprint);
        motion.is_sprinting = false;
        assert_eq!(motion.gait(), Gait::Run);
        motion.running = 0.49;
        assert_eq!(motion.gait(), Gait::Walk);
    }

    #[test]
    fn tags_name_feet() {
        let feet = ["FootLeft", "FrontRIGHT", "JumpDown", ""].map(Foot::of_tag);
        assert_eq!(feet, [Some(Foot::Left), Some(Foot::Right), Some(Foot::Other), None]);
    }

    #[test]
    fn far_steps_show_nothing() {
        let model = Model { path: Some("Dust.nif".into()), ..Model::default() };
        let near = Impact { model, step_distance: 100.0, ..Impact::default() };
        let usual = Impact { step_distance: 0.0, ..near.clone() };
        let effects = StepEffects::default();
        assert!(effects.is_shown(&near, 100.0, false) && !effects.is_shown(&near, 100.1, false));
        assert!(effects.is_shown(&usual, 800.0, false) && !effects.is_shown(&usual, 801.0, false));
        assert!(!effects.is_shown(&near, 1.0, true) && !effects.is_shown(&Impact::default(), 1.0, false));
    }
}
