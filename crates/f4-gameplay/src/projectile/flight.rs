//! How missiles and arrows fly, follow their target and stay in what they hit.

use f4_core::{
    maths::{self, AngleOrder, Transform, rotation},
    random::Random,
    settings::settings,
};
use f4_forms::projectile::Projectile as Record;
use glam::{Mat3, Vec2, Vec3};

use super::{Event, Kind, Moment, OnHit, Projectile, State, Struck, thrown::Throw};

/// How much faster everything falls with each second, in units.
pub const GRAVITY: f32 = 686.378_66;

settings! {
    /// How missiles and arrows fly.
    pub struct Flight {
        /// How far missiles that go after their target turn, in radians for each unit that they fly.
        seek_strength: f32 = Game("fMissileSeekStrength", 0.00084),
        /// Missiles that fly past what is near their shooter do so for this many units.
        near_distance: f32 = Game("fMissileIgnoreNearCollisionDist", 300.0),
        /// How many units missiles go into what they stick in.
        stick_depth: f32 = Game("fCombatMissileStickDepth", 2.0),
        /// The speed of arrows that fall off, as part of their full speed.
        bounce_speed: f32 = Game("fArrowBounceLinearSpeed", 0.1),
        /// The factor of gravity for an arrow without any power.
        weak_arrow_gravity: f32 = Game("fArrowWeakGravity", 1.75),
        /// Arrows at least this fast have a trail.
        trail_speed: f32 = Game("fArrowMinSpeedForTrails", 1500.0),
        /// How many units arrows fly before one sees their trail.
        trail_distance: f32 = Game("fArrowMinDistanceForTrails", 300.0),
        /// In how many percent of cases one finds an arrow with the one that it hit.
        recovery_chance: i32 = Game("iArrowInventoryChance", 50),
        /// How many units a line goes on behind the first thing that it went through.
        penetration: f32 = Ini("fProjectileMaxPenetration:Combat", 120.0),
        /// How many units away from a line that goes by one still hears it.
        near_miss: f32 = Ini("fProjectileNearMissDist:Combat", 400.0),
        /// How large the splash is of what goes through water.
        splash: f32 = Ini("fProjectileDefaultWaterSplashSize:Combat", 10.0),
    }

    /// How an arrow wobbles in what it hit.
    pub struct Wobble {
        /// How fast the wobbling gets less at first.
        curve: f32 = Game("fArrowWobbleCurve", 1.0),
        /// How many seconds a shot of full power wobbles.
        duration: f32 = Game("fArrowWobbleDuration", 1.0),
        /// How far it turns at first, in radians.
        amplitude: f32 = Game("fArrowWobbleAmplitude", 0.1),
        /// How many seconds it takes to turn there and back.
        period: f32 = Game("fArrowWobblePeriod", 0.05),
    }
}

impl Flight {
    /// Whether an arrow is found with the one whom it hit. `perks` changes the chance in percent for the player.
    pub fn is_recovered(&self, perks: impl FnOnce(f32) -> f32, random: &mut Random) -> bool {
        let chance = perks(self.recovery_chance as f32);
        (random.below(100) as f32) < chance
    }
}

impl Wobble {
    /// How far an arrow is turned up or down `seconds` after it hit with `power`, in radians. Nothing once it is still.
    pub fn angle(&self, seconds: f32, power: f32) -> Option<f32> {
        let part = if power > 0.0 { seconds / (self.duration * power) } else { 1.0 };
        let amplitude = (1.0 - part) / (self.curve + part) * (self.amplitude * power) * self.curve;
        (amplitude > 0.0).then(|| (seconds / self.period * std::f32::consts::TAU).sin() * amplitude)
    }
}

impl Projectile {
    /// Lets a missile or an arrow fly for a moment, or move with what it sticks in.
    pub(super) fn fly(&mut self, moment: &mut Moment<'_>) {
        if self.is_past_range() {
            self.end(moment.events);
        }
        if self.state.contains(State::WILL_IMPALE) {
            self.state -= State::WILL_IMPALE;
            self.impale(moment);
        }
        let (Kind::Missile(on_hit) | Kind::Arrow(on_hit)) = self.kind else { return };
        if self.state.contains(State::SETTLED) && on_hit == OnHit::Sticks {
            self.follow_holder(moment);
        } else if self.impacts.is_empty() || self.state.contains(State::PENETRATES) || on_hit == OnHit::Impales {
            let is_first = self.age <= 0.0;
            if !self.state.contains(State::MISSES_ON_PURPOSE) {
                self.steer(is_first, moment);
            }
            if !is_first {
                self.advance(moment);
            } else if let Some(body) = self.fired_from {
                // Whatever stands between the body of the shooter and the weapon is hit, too.
                let from = body.with_z(body.z.max(self.position.z));
                self.move_between([from, self.position], moment);
            }
            if let Some(impact) = self.impacts.first()
                && !impact.is_handled
            {
                self.position = impact.contact.point;
            }
        }
        self.check_explosion(moment.seconds, moment);
        if self.is_past_range() {
            self.end(moment.events);
        }
        if self.state.contains(State::HIDES_TRAIL) && self.distance >= moment.rules.flight.trail_distance {
            self.state -= State::HIDES_TRAIL;
            moment.events.push(Event::ShowedTrail);
        }
    }

    /// Flies for a moment, and falls.
    pub(super) fn advance(&mut self, moment: &mut Moment<'_>) {
        if moment.seconds > 0.0 {
            let way = self.velocity * moment.seconds;
            self.fall(way, moment);
            self.state |= State::HAS_MOVED;
            self.move_between([self.reached, self.reached + way], moment);
        }
    }

    /// Lets gravity change the velocity for the next moment. `way` is the step of this one, which stays as it is.
    fn fall(&mut self, way: Vec3, moment: &Moment<'_>) {
        let gravity = self.gravity(&moment.rules.flight);
        if gravity == 0.0 {
            return;
        }
        let drop = moment.seconds * GRAVITY * gravity;
        self.velocity.z -= drop;
        // The angle between the way with and without the drop, by the law of cosines. It is always added, so that
        // whatever flies up points down a little too soon.
        let before = way.length();
        let after = way.with_z(way.z - drop).length();
        let cosine = (drop * drop - before * before - after * after) / (before * -2.0 * after);
        self.set_pitch(angle_of(cosine) + self.pitch);
    }

    /// Moves from one place to another, and meets what is in between.
    fn move_between(&mut self, [from, to]: [Vec3; 2], moment: &mut Moment<'_>) {
        let way = to - from;
        self.step = way.length();
        self.direction = maths::direction(way);
        self.distance += self.step;
        self.reached = from;

        let mut contacts = Vec::new();
        moment.surroundings.sweep(self, [from, to], &mut contacts);
        let goes_on = match self.kind {
            Kind::Cone(_) => self.meet_with_cone(&contacts, moment),
            _ => self.meet(&contacts, moment),
        };
        if !goes_on {
            return;
        }
        if let (Kind::Missile(_) | Kind::Arrow(_), Some([lowest, highest])) =
            (&self.kind, moment.surroundings.loaded_area())
            && !(to.cmpge(lowest) & to.cmple(highest)).all()
        {
            self.end(moment.events);
            return;
        }
        self.reached = to;
        self.position = to;
    }

    /// Turns towards the target, if it has one that it did not hit yet.
    fn steer(&mut self, is_first: bool, moment: &Moment<'_>) {
        /// Those that fall turn only towards what is farther away than this, in units and without the height.
        const NEAREST: f32 = 50.0;
        /// Those that fly straight on turn only towards what is less far to the side than this, in degrees.
        const WIDEST: f32 = 45.0;

        let Some(target) = self.target else { return };
        let Some(aim) = moment.surroundings.aim_point(self) else { return };
        if self.impacts.iter().any(|impact| impact.contact.struck.key() == Some(target.key)) {
            return;
        }
        let way = aim - self.position;
        if self.gravity(&moment.rules.flight) != 0.0 {
            if way.truncate().length_squared() > NEAREST * NEAREST {
                let turn = heading_of(way) - heading_of(self.velocity);
                let turned = Vec2::from_angle(-turn).rotate(self.velocity.truncate());
                self.velocity = turned.extend(self.velocity.z);
            }
            return;
        }
        let direction = unit(self.velocity);
        let wanted = unit(way);
        let angle = angle_of(direction.dot(wanted));
        if self.design.is(Record::SEEKS_TARGET) {
            let axis = unit(direction.cross(wanted));
            if axis != Vec3::ZERO {
                let most = moment.seconds * self.design.speed * moment.rules.flight.seek_strength;
                let direction = Mat3::from_axis_angle(axis, angle.min(most)) * direction;
                self.heading = heading_of(direction);
                self.set_pitch(-direction.z.atan2(direction.truncate().length()));
            }
        } else if is_first || angle < WIDEST.to_radians() {
            self.point_at(aim);
        }
        self.reset_velocity();
    }

    /// Points at a place.
    pub(super) fn point_at(&mut self, place: Vec3) {
        /// How far those that fall turn at once at most, in radians.
        const LARGEST_TURN: f32 = 2.5;

        let direction = maths::direction(place - self.position);
        if direction == Vec3::ZERO {
            return;
        }
        // Unlike for how it falls, the power of a shot does not matter here.
        let falls = self.design.is(Record::GRENADE) || self.design.gravity != 0.0;
        let heading = if direction.z.abs() == 1.0 { 0.0 } else { maths::heading(direction).unwrap_or(0.0) };
        if !falls || (heading - self.heading).abs() <= LARGEST_TURN {
            self.heading = heading;
        }
        // The original divides by the square of what it should divide by, and so points too far up or down.
        let pitch = if falls { self.pitch } else { -(direction.z / (1.0 - direction.z * direction.z)).atan() };
        self.set_pitch(pitch);
    }

    /// Ends the flight of a missile or an arrow as its hits say.
    pub(super) fn finish_flight(&mut self, on_hit: OnHit, moment: &mut Moment<'_>) {
        if let Some(target) = self.target
            && self.impacts.iter().any(|impact| impact.contact.struck.key() == Some(target.key))
        {
            self.state |= State::REACHED_TARGET;
        }
        if !self.is_spent() {
            return;
        }
        match on_hit {
            OnHit::Undecided => {}
            OnHit::Vanishes => self.end(moment.events),
            OnHit::Bounces => self.drop_off(moment),
            OnHit::Impales => self.state |= State::WILL_IMPALE,
            OnHit::Sticks => self.stick(moment),
        }
    }

    /// Takes the limb along that the hit tore off, or stays in there.
    fn impale(&mut self, moment: &mut Moment<'_>) {
        let Some(&impact) = self.impacts.first() else { return };
        let has_limb = moment.surroundings.is_limb_off(&impact);
        if has_limb {
            moment.events.push(Event::Impales(impact));
        }
        if !has_limb || self.impacts.len() > 1 {
            if let Kind::Missile(on_hit) | Kind::Arrow(on_hit) = &mut self.kind {
                *on_hit = OnHit::Sticks;
            }
            self.stick(moment);
        }
    }

    /// Stays in what it hit last.
    fn stick(&mut self, moment: &mut Moment<'_>) {
        let Some(&impact) = self.impacts.last() else { return };
        let place = impact.contact.point + self.direction * moment.rules.flight.stick_depth;
        match impact.contact.struck {
            // The model goes on as a part of theirs.
            Struck::Person(person) if impact.contact.body.is_some() => {
                if person.holds_shots {
                    moment.events.push(Event::Stuck { impact, place });
                }
                self.end(moment.events);
            }
            struck if impact.contact.body.is_none() => {
                if struck.key().is_some() {
                    self.end(moment.events);
                }
            }
            _ => {
                moment.events.push(Event::Stuck { impact, place });
                // What moves with something goes back to where it hit, without the depth, as the original does it.
                let own = Transform { rotation: self.rotation(), translation: self.position, scale: 1.0 };
                self.position = place;
                if impact.contact.is_movable
                    && let Some(holder) = moment.surroundings.holder(&impact)
                {
                    self.turn_like(&own.rotation);
                    self.state |= State::FOLLOWS;
                    self.hold = holder.inverse() * own;
                }
            }
        }
    }

    /// Moves with what it sticks in, and is gone once that is.
    fn follow_holder(&mut self, moment: &mut Moment<'_>) {
        let Some(impact) = self.impacts.first() else { return };
        if impact.contact.struck.key().is_none() && !self.state.contains(State::FOLLOWS) {
            return;
        }
        match moment.surroundings.holder(impact) {
            None => self.end(moment.events),
            Some(holder) if self.state.contains(State::FOLLOWS) => {
                let own = holder * self.hold;
                self.position = own.translation;
                self.turn_like(&own.rotation);
            }
            Some(_) => {}
        }
    }

    /// Falls off what it hit, and lies around from then on.
    fn drop_off(&mut self, moment: &mut Moment<'_>) {
        self.state |= State::IS_MOVED_BY_PHYSICS;
        if self.leave_cargo(moment) {
            return;
        }
        let Some(impact) = self.impacts.first() else { return };
        let normal = impact.contact.normal.normalize_or_zero();
        let back = self.direction * -1.0;
        let speed = moment.rules.flight.bounce_speed * self.design.speed;
        let rotation = self.rotation();
        moment.events.push(Event::Dropped(Throw {
            velocity: reflect(back, normal) * speed,
            spin: tumble(&rotation, normal) * moment.rules.flight.bounce_speed,
            from: Some(impact.contact.point),
            clear_of: None,
        }));
    }

    /// How its model is turned. What flies points where it goes, and not where it would for its angles: those pitch
    /// down a little more with all that falls.
    pub fn rotation(&self) -> Mat3 {
        let is_flying = match self.kind {
            Kind::Missile(_) | Kind::Arrow(_) => !self.state.contains(State::FOLLOWS),
            Kind::Cone(_) => self.design.gravity > 0.0 && !self.design.is(Record::HITS_AT_ONCE),
            Kind::Grenade { .. } | Kind::Beam(_) | Kind::Flames(_) | Kind::Barrier { .. } => false,
        };
        let pitch = if is_flying && self.age > 0.0 { -self.direction.z.clamp(-1.0, 1.0).asin() } else { self.pitch };
        rotation::from_angles(AngleOrder::Zxy, Vec3::new(pitch, 0.0, self.heading))
    }

    /// Points where something turned like this does.
    pub(super) fn turn_like(&mut self, rotation: &Mat3) {
        let angles = rotation::to_angles(AngleOrder::Zxy, rotation);
        self.heading = angles.z;
        self.set_pitch(angles.x);
    }

    /// The direction that it points in.
    pub fn forward(&self) -> Vec3 {
        let level = self.pitch.cos();
        Vec3::new(self.heading.sin() * level, self.heading.cos() * level, -self.pitch.sin())
    }
}

/// The direction in which something leaves a surface that it came to from the direction `back`.
pub(super) fn reflect(back: Vec3, normal: Vec3) -> Vec3 {
    (normal * normal.dot(back) - back) * 2.0 + back
}

/// The axis around which an arrow turns that hit a surface with its tip.
fn tumble(rotation: &Mat3, normal: Vec3) -> Vec3 {
    let Vec3 { x, y, z } = rotation.transpose() * normal;
    // A surface that it hit straight on turns it up or down, whichever it leans to.
    let up = if y.abs() > z.abs() {
        y.abs()
            * if z > 0.0 {
                1.0
            } else if z < 0.0 {
                -1.0
            } else {
                0.0
            }
    } else {
        z
    };
    let side = Vec2::new(x, up).normalize_or_zero();
    rotation * Vec3::new(-side.y, 0.0, -side.x)
}

/// The direction of a vector, or zero if it has none. Near the target, the angle to it hangs on the last bits, which
/// `glam` has different.
fn unit(vector: Vec3) -> Vec3 {
    let length = vector.length();
    if length == 0.0 || length == f32::INFINITY { Vec3::ZERO } else { vector / length }
}

/// The heading of a vector from half a turn to the left of north to half a turn to the right.
fn heading_of(vector: Vec3) -> f32 {
    vector.x.atan2(vector.y)
}

/// The angle with a cosine, which may be a little out of range. It is half a turn for what is not a number.
fn angle_of(cosine: f32) -> f32 {
    if cosine > -1.0 { cosine.min(1.0).acos() } else { std::f32::consts::PI }
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};

    use super::{Wobble, reflect, tumble};

    #[test]
    fn balls_leave_a_wall_as_they_came() {
        // From above and the south against the ground.
        let back = Vec3::new(0.0, -0.6, 0.8);
        assert_eq!(reflect(back, Vec3::Z), Vec3::new(0.0, 0.6, 0.8));
    }

    #[test]
    fn arrows_turn_over_their_tip() {
        // North against a wall that leans back.
        let axis = tumble(&Mat3::IDENTITY, Vec3::new(0.0, -0.8, 0.6));
        assert_eq!(axis, -Vec3::X);
    }

    #[test]
    fn arrows_come_to_rest() {
        let wobble = Wobble::default();
        assert_eq!(wobble.angle(0.0, 1.0), Some(0.0));
        assert!(wobble.angle(0.0125, 1.0).is_some_and(|angle| angle > 0.09));
        assert_eq!(wobble.angle(1.0, 1.0), None);
        assert_eq!(wobble.angle(0.1, 0.0), None);
    }
}
