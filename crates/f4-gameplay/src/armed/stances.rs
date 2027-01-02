//! How high somebody is in each pose. The animations for what they hold say it.

use f4_ai::movement::body::height::PoseHeights;
use glam::Vec3;

/// The heights in all poses, from the places that the animations name for the top of the body: for each
/// [`Stance`](f4_ai::life::Stance) without and with aiming, and zero if there is no such animation.
///
/// Some people are larger than their `height_of_race`, which has their scale in it: they are as much higher in each pose,
/// but never higher than `height`. A pose without an animation has a height below zero.
pub fn pose_heights(places: &[[Vec3; 2]; 6], height: f32, height_of_race: f32) -> PoseHeights {
    const NO_ANIMATION: f32 = -1.0;
    let above_race = height - height_of_race;
    let above_race = if height_of_race > 0.0 && above_race > 0.0 { above_race } else { 0.0 };
    PoseHeights(places.map(|poses| {
        poses.map(|place| {
            if place == Vec3::ZERO {
                return NO_ANIMATION;
            }
            let top = above_race + place.z;
            if top >= height { height } else { top }
        })
    }))
}
