//! Whether something is between an observer and what they look at.

use f4_core::settings;
use glam::Vec3;

use super::{
    awareness::BodyPart,
    cones::{self, ALL_AROUND},
};

settings! {
    /// How far to the sides one sees.
    pub struct FieldOfView {
        /// Degrees of the whole cone.
        angle: f32 = Game("fDetectionViewCone", 190.0),
    }
}

impl FieldOfView {
    /// The whole cone.
    pub fn degrees(&self) -> f32 {
        self.angle
    }

    /// Whether one sees something that one has to turn this far to.
    pub fn has(&self, turn: f32) -> bool {
        cones::is_within(turn, self.angle.to_radians())
    }
}

/// Something that a line met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// Whether it is what was looked at.
    pub is_target: bool,
    /// Where the line met it.
    pub place: Vec3,
}

/// Lines through the world, for somebody who looks at something.
pub trait Lines {
    /// The first thing between two places that hides what is behind it. Never the observer.
    fn first(&mut self, from: Vec3, to: Vec3) -> Option<Obstacle>;

    /// Whether the target can be seen along a line: it is the first thing there, or there is nothing.
    fn reaches(&mut self, from: Vec3, to: Vec3) -> bool {
        self.first(from, to).is_none_or(|obstacle| obstacle.is_target)
    }
}

impl<F: FnMut(Vec3, Vec3) -> Option<Obstacle>> Lines for F {
    fn first(&mut self, from: Vec3, to: Vec3) -> Option<Obstacle> {
        self(from, to)
    }
}

/// Where the parts of a body are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Where it stands.
    pub position: Vec3,
    /// The eyes of its model, if it has any and is loaded.
    pub eyes: Option<Vec3>,
    /// The bone of the head, in the same way.
    pub head: Option<Vec3>,
    /// The bone of the torso, in the same way.
    pub torso: Option<Vec3>,
    /// How high the eyes are without a model.
    pub eye_level: f32,
    /// How high the whole body is.
    pub height: f32,
}

impl Body {
    /// Where a part is.
    pub fn part(&self, part: BodyPart) -> Vec3 {
        const HEAD: f32 = 0.85;
        const TORSO: f32 = 0.5;
        const FEET: f32 = 0.15;

        let above = |height| self.position + Vec3::Z * height;
        match part {
            BodyPart::Eyes => self.eyes.or(self.head).unwrap_or_else(|| above(self.eye_level)),
            BodyPart::Head => self.head.unwrap_or_else(|| above(self.height * HEAD)),
            BodyPart::Torso => self.torso.unwrap_or_else(|| above(self.height * TORSO)),
            BodyPart::Feet => above(self.height * FEET),
        }
    }
}

/// The body of the player, who has other bones while one looks through their eyes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerBody {
    /// The body that others see.
    pub body: Body,
    /// Whether that body is shown.
    pub is_shown: bool,
    /// How high the eyes of the body are that the player sees of themselves.
    pub own_eyes: Option<f32>,
    /// How high its torso is.
    pub own_torso: Option<f32>,
}

impl PlayerBody {
    /// Where a part is.
    pub fn part(&self, part: BodyPart) -> Vec3 {
        let height = match part {
            BodyPart::Eyes | BodyPart::Head => self.own_eyes,
            BodyPart::Torso => self.own_torso,
            BodyPart::Feet => None,
        };
        match height {
            Some(height) if !self.is_shown => self.body.position + Vec3::Z * height,
            _ => self.body.part(part),
        }
    }
}

/// Somebody who looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewer {
    /// Where they stand.
    pub position: Vec3,
    /// The compass heading in which they aim.
    pub heading: f32,
    /// Where their eyes are.
    pub eyes: Vec3,
    /// Whether their cell is loaded with everything in it. Nobody sees anything otherwise.
    pub is_loaded: bool,
}

impl Viewer {
    /// Whether a point is within a cone of so many degrees in front of them.
    pub fn faces(&self, point: Vec3, degrees: f32) -> bool {
        degrees >= ALL_AROUND
            || cones::is_within(cones::turn_to(self.position, self.heading, point), degrees.to_radians())
    }

    /// The first of some parts of a body that they see.
    pub fn visible_part(
        &self,
        position: Vec3,
        parts: impl IntoIterator<Item = (BodyPart, Vec3)>,
        degrees: f32,
        lines: &mut impl Lines,
    ) -> Option<BodyPart> {
        if !self.is_loaded || !self.faces(position, degrees) {
            return None;
        }
        parts.into_iter().find(|&(_, place)| lines.reaches(self.eyes, place)).map(|(part, _)| part)
    }

    /// What hides a point from them, if it is in front of them. Gives nothing for points that they do not face too.
    pub fn obstacle(&self, point: Vec3, degrees: f32, lines: &mut impl Lines) -> Option<Obstacle> {
        if self.is_loaded && self.faces(point, degrees) { lines.first(self.eyes, point) } else { None }
    }

    /// Whether nothing hides a point from them. Something that is met just before the point does not count.
    ///
    /// As in the original, this also holds for points that they do not face.
    pub fn sees_point(&self, point: Vec3, degrees: f32, lines: &mut impl Lines) -> bool {
        const NEAR: f32 = 5.0;

        self.obstacle(point, degrees, lines).is_none_or(|obstacle| obstacle.place.distance_squared(point) < NEAR * NEAR)
    }

    /// Whether nothing but the target itself hides a point of it from them. Also holds for what they do not face.
    pub fn sees_target(&self, point: Vec3, degrees: f32, lines: &mut impl Lines) -> bool {
        self.obstacle(point, degrees, lines).is_none_or(|obstacle| obstacle.is_target)
    }
}

/// What about the two decides which parts of a body somebody looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attention {
    /// Whether one of the two is the player.
    pub is_about_player: bool,
    /// Whether the observer fights the target now.
    pub fights_target: bool,
    /// Whether the observer has a weapon for middle distances.
    pub at_middle_range: bool,
    /// The part that they saw last.
    pub seen_before: Option<BodyPart>,
}

impl Attention {
    /// The parts to look for, in this order. Between two others it is only the head.
    pub fn parts(self) -> &'static [BodyPart] {
        if !self.is_about_player && !self.fights_target {
            &[BodyPart::Head]
        } else if self.at_middle_range && self.seen_before == Some(BodyPart::Head) {
            &[BodyPart::Head, BodyPart::Torso, BodyPart::Feet]
        } else {
            &[BodyPart::Torso, BodyPart::Head, BodyPart::Feet]
        }
    }
}

/// Something that shines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    /// The sun, or anything else whose light comes from everywhere in one direction.
    Directional {
        /// The way that the light goes, with a length of 1.
        direction: Vec3,
    },
    /// A lamp or a fire.
    Point {
        /// Where it is.
        position: Vec3,
        /// How far it shines.
        radius: f32,
    },
}

impl Light {
    /// Whether it shines on a place on somebody, who is the target of the lines.
    pub fn reaches(&self, place: Vec3, lines: &mut impl Lines) -> bool {
        /// What is further away throws no shadow.
        const SHADOW_LENGTH: f32 = 4096.0;

        match *self {
            Self::Directional { direction } => lines.reaches(place - direction * SHADOW_LENGTH, place),
            Self::Point { position, radius } => {
                place.distance_squared(position) <= radius * radius && lines.reaches(position, place)
            }
        }
    }
}

/// Whether the player sees something, for conditions and scripts that ask.
///
/// `is_on_screen` says whether its bounds are within the camera's view. Lines go from the camera to three heights of it.
/// If all of them are blocked and it is an actor, what the player [knows](super::Detection::request) of them decides.
pub fn is_seen_by_player(
    camera: Vec3,
    is_on_screen: bool,
    position: Vec3,
    height: f32,
    lines: &mut impl Lines,
    knows: impl FnOnce() -> bool,
) -> bool {
    const PARTS: [f32; 3] = [0.75, 0.5, 0.25];

    is_on_screen
        && (PARTS.iter().any(|part| lines.reaches(camera, position.with_z(height * part + position.z))) || knows())
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Attention, Body, BodyPart, Obstacle, PlayerBody, Viewer, is_seen_by_player};

    const BODY: Body = Body {
        position: Vec3::new(0.0, 100.0, 0.0),
        eyes: None,
        head: None,
        torso: None,
        eye_level: 110.0,
        height: 120.0,
    };
    const VIEWER: Viewer =
        Viewer { position: Vec3::ZERO, heading: 0.0, eyes: Vec3::new(0.0, 0.0, 110.0), is_loaded: true };

    /// A wall that is 70 high.
    fn wall(_from: Vec3, to: Vec3) -> Option<Obstacle> {
        (to.z < 70.0).then_some(Obstacle { is_target: false, place: Vec3::new(0.0, 50.0, 60.0) })
    }

    #[test]
    fn a_wall_hides_the_lower_parts() {
        let attention =
            Attention { is_about_player: true, fights_target: false, at_middle_range: false, seen_before: None };
        let places = attention.parts().iter().map(|&part| (part, BODY.part(part)));
        assert_eq!(VIEWER.visible_part(BODY.position, places.clone(), 90.0, &mut wall), Some(BodyPart::Head));
        let behind = Viewer { heading: 3.0, ..VIEWER };
        assert_eq!(behind.visible_part(BODY.position, places, 90.0, &mut wall), None);
    }

    #[test]
    fn what_is_met_at_the_point_does_not_hide_it() {
        assert!(!VIEWER.sees_point(Vec3::new(0.0, 100.0, 60.0), 360.0, &mut wall));
        assert!(VIEWER.sees_point(Vec3::new(0.0, 52.0, 60.0), 360.0, &mut wall));
        // Nobody looks there, so nothing was met.
        assert!(VIEWER.sees_point(Vec3::new(0.0, -100.0, 60.0), 90.0, &mut wall));
    }

    #[test]
    fn the_player_has_two_bodies() {
        let player = PlayerBody { body: BODY, is_shown: false, own_eyes: Some(95.0), own_torso: None };
        assert_eq!(player.part(BodyPart::Head).z, 95.0);
        assert_eq!(player.part(BodyPart::Torso).z, 60.0);
        assert_eq!(PlayerBody { is_shown: true, ..player }.part(BodyPart::Eyes).z, 110.0);
    }

    #[test]
    fn the_player_sees_what_reaches_over_the_wall() {
        let sees = |height, knows| is_seen_by_player(VIEWER.eyes, true, BODY.position, height, &mut wall, || knows);
        assert!(sees(120.0, false));
        assert!(!sees(80.0, false) && sees(80.0, true));
    }
}
