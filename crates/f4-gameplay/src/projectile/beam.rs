//! How beams are drawn: one model between the weapon and what it hit, stretched to that length.

use f4_core::maths::{self, AngleOrder, Transform, rotation};
use f4_forms::projectile::Projectile as Record;
use glam::{Mat3, Vec3};

use super::{Flight, Kind, Moment, Projectile, State, line::pitch_of, saved::Stance};

/// How the model of a beam lies at the moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    /// How it is turned. Its beam goes along its y axis.
    pub rotation: Mat3,
    /// Where it begins.
    pub position: Vec3,
    /// How long it is, in units.
    pub length: f32,
}

impl Drawn {
    /// Where the model goes whose beam is `length_of_model` long as it was made: that is how far its node `BeamEnd` is
    /// along the y axis. Without one, the model stays as long as it is.
    pub fn transform(&self, length_of_model: f32) -> (Transform, f32) {
        let stretch = if length_of_model > 0.0 { self.length / length_of_model } else { 1.0 };
        let rotation = if length_of_model > 0.0 { stretched(&self.rotation, stretch) } else { self.rotation };
        (Transform { rotation, translation: self.position, scale: 1.0 }, stretch)
    }
}

/// A rotation that also makes things `factor` times as long along their y axis.
pub fn stretched(rotation: &Mat3, factor: f32) -> Mat3 {
    let Mat3 { x_axis, y_axis, z_axis } = *rotation;
    let along = maths::direction(y_axis);
    // One that was stretched to nothing before finds its direction again from the other two.
    let along = if along == Vec3::ZERO { z_axis.cross(x_axis) } else { along };
    Mat3 { y_axis: along * factor, ..*rotation }
}

/// The sphere around a part of a stretched beam, as its middle in the world and its radius. `own` is the one around the
/// part as it was made, and `place` is where the part is.
pub fn stretched_bound((middle, radius): (Vec3, f32), place: &Transform, factor: f32) -> (Vec3, f32) {
    // The size of the model does not count, as in the original.
    (place.rotation * middle + place.translation, radius * factor)
}

/// Where the sound comes from of a line that goes [by](super::Event::PassedBy) somebody who listens, and how far away
/// that is: from the nearest place on the line. Nothing if it is too far away to be heard as one.
pub fn passing_sound([from, to]: [Vec3; 2], listener: Vec3, flight: &Flight) -> Option<(Vec3, f32)> {
    let way = to - from;
    let part = ((listener - from).dot(way) / way.length_squared()).clamp(0.0, 1.0);
    // A line without a length has no parts.
    let nearest = if part.is_nan() { from } else { from + way * part };
    let distance = nearest.distance(listener);
    (distance <= flight.near_miss).then_some((nearest, distance))
}

impl Projectile {
    /// Whether its model is turned towards its target instead of with the weapon. `is_followed` is whether the camera of
    /// V.A.T.S. follows it, and `is_players` whether the player fired it.
    pub fn points_at_target(&self, is_followed: bool, is_players: bool) -> bool {
        match self.kind {
            Kind::Beam(_) => {
                self.state.contains(State::HAS_OWN_ORIGIN) || (self.target.is_some() && is_followed && is_players)
            }
            Kind::Flames(_) => is_followed && is_players,
            Kind::Missile(_) | Kind::Arrow(_) | Kind::Grenade { .. } | Kind::Cone(_) | Kind::Barrier { .. } => false,
        }
    }

    /// Notes how the model of flames or of a beam is turned by itself, once it is there: that is how it is turned in the
    /// world while the weapon points along `muzzle`.
    pub fn hold_model(&mut self, model: &Mat3, muzzle: &Mat3) {
        if let Kind::Beam(_) | Kind::Flames(_) = self.kind {
            self.hold.rotation = *model * muzzle.transpose();
        }
    }

    /// Where a beam is drawn. Nothing before its first moment.
    pub fn drawn(&self) -> Option<Drawn> {
        match &self.kind {
            Kind::Beam(beam) => beam.drawn,
            _ => None,
        }
    }

    /// Notes where the shooter of a beam that stays on stands, so that the beam can turn with them until it is known
    /// what is in its way now.
    pub(super) fn note_stance(&mut self, moment: &Moment<'_>) {
        if let Some(Stance { position, heading, pitch }) = self.stance_of_shooter(moment)
            && self.design.is(Record::IS_UPDATED_ALWAYS)
        {
            self.hold.rotation = turned(heading, pitch).transpose();
            self.hold.translation = position;
        }
    }

    fn stance_of_shooter(&self, moment: &Moment<'_>) -> Option<Stance> {
        self.shooter.and_then(|shooter| moment.surroundings.stance(shooter))
    }

    /// How the model of a beam is turned that begins at the weapon, where `muzzle` points.
    pub(super) fn rotation_of_beam(&mut self, muzzle: [f32; 2], moment: &Moment<'_>) -> Mat3 {
        let hit = self.impacts.first().map(|impact| impact.contact.point);
        if self.state.contains(State::HAS_OWN_ORIGIN) || !self.is_from_person {
            let [heading, pitch] = muzzle;
            let rotation = self.hold.rotation * turned(heading, pitch);
            self.turn_like(&rotation);
            return rotation;
        }
        if self.design.is(Record::IS_UPDATED_ALWAYS) {
            let Some(stance) = self.stance_of_shooter(moment) else { return turned(muzzle[0], muzzle[1]) };
            let now = turned(stance.heading, stance.pitch);
            return match hit {
                None => now,
                Some(hit) => {
                    let in_view = self.hold.rotation * (hit - self.hold.translation);
                    towards(stance.position + now * in_view - self.position)
                }
            };
        }
        match hit {
            Some(hit) => {
                let way = hit - self.position;
                self.heading = way.x.atan2(way.y);
                self.set_pitch(pitch_of(way));
                towards(way)
            }
            None => rotation::from_angles(AngleOrder::Zyx, Vec3::new(self.pitch, 0.0, self.heading)),
        }
    }
}

/// How something is turned that points along a heading and a pitch.
fn turned(heading: f32, pitch: f32) -> Mat3 {
    rotation::from_angles(AngleOrder::Zxy, Vec3::new(pitch, 0.0, heading))
}

/// How something is turned that points along a way with its y axis, and stands upright.
fn towards(way: Vec3) -> Mat3 {
    let forward = maths::direction(way);
    let right = maths::direction(forward.cross(Vec3::Z));
    Mat3::from_cols(right, forward, right.cross(forward))
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Transform;
    use glam::{Mat3, Vec3};

    use super::{Drawn, Flight, passing_sound, stretched, stretched_bound, towards};

    #[test]
    fn beams_reach_from_the_weapon_to_the_hit() {
        let [muzzle, hit] = [Vec3::new(10.0, 20.0, 30.0), Vec3::new(10.0, 620.0, 830.0)];
        let drawn = Drawn { rotation: towards(hit - muzzle), position: muzzle, length: 1_000.0 };
        let (transform, stretch) = drawn.transform(250.0);
        assert_eq!(stretch, 4.0);
        let end = transform.rotation * Vec3::new(0.0, 250.0, 0.0) + transform.translation;
        assert!((end - hit).length() < 1e-2, "{end}");
        // It is as thick as before.
        assert!((transform.rotation * Vec3::X).length() - 1.0 < 1e-6);
    }

    #[test]
    fn a_beam_without_length_finds_its_direction_again() {
        let nothing = stretched(&Mat3::IDENTITY, 0.0);
        assert_eq!(nothing.y_axis, Vec3::ZERO);
        assert_eq!(stretched(&nothing, 2.0).y_axis, Vec3::Y * 2.0);
    }

    #[test]
    fn lines_sound_from_where_they_are_nearest() {
        let flight = Flight { near_miss: 50.0, ..Flight::default() };
        let way = [Vec3::ZERO, Vec3::Y * 128.0];
        assert_eq!(passing_sound(way, Vec3::new(30.0, 64.0, 40.0), &flight), Some((Vec3::Y * 64.0, 50.0)));
        assert_eq!(passing_sound(way, Vec3::new(51.0, 64.0, 0.0), &flight), None);
        assert_eq!(passing_sound(way, Vec3::Y * 158.0, &flight), Some((Vec3::Y * 128.0, 30.0)));
        assert_eq!(passing_sound([Vec3::ZERO; 2], Vec3::Y, &flight), Some((Vec3::ZERO, 1.0)));
    }

    #[test]
    fn bounds_grow_with_the_beam() {
        let place = Transform { translation: Vec3::X, scale: 5.0, ..Transform::IDENTITY };
        assert_eq!(stretched_bound((Vec3::Y, 2.0), &place, 3.0), (Vec3::new(1.0, 1.0, 0.0), 6.0));
    }
}
