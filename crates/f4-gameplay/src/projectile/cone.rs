//! Something that gets wider on its way, such as a shout or a blast of wind.

use super::{
    Contact, Event, Kind, Moment, Projectile, Push, State, Struck, any_spin,
    contact::{layer, trigger},
};
use f4_core::settings::settings;

settings! {
    /// What cones do to what is around them.
    pub struct Cones {
        /// How hard they push, as part of the force in their record.
        force: f32 = Game("fConeProjectileForceBase", 0.5),
        /// The part of that which moves things.
        linear: f32 = Game("fConeProjectileForceMultLinear", 1.0),
        /// The part of that which makes them spin.
        angular: f32 = Game("fConeProjectileForceMultAngular", 0.5),
        /// How many seconds are between two times that they raise dust or water.
        dust_interval: f32 = Game("fConeProjectileEnvironmentTimer", 0.1),
        /// How many units below them that reaches.
        dust_distance: f32 = Game("fConeProjectileEnvironmentDistance", 500.0),
        /// How much water they raise for each unit of their radius.
        spray: f32 = Game("fConeProjectileWaterScaleMult", 100.0),
    }
}

impl Projectile {
    /// Lets a cone fly on and get wider.
    pub(super) fn widen(&mut self, moment: &mut Moment<'_>) {
        if let Kind::Cone(cone) = &mut self.kind
            && self.design.fade_time > 0.0
        {
            cone.opacity = ((self.design.lifetime - self.age) / self.design.fade_time).clamp(0.0, 1.0);
        }
        if !self.has_range_left() {
            self.end(moment.events);
        }
        if self.is_from_person
            && self.target.is_some()
            && let Some(aim) = moment.surroundings.aim_point(self)
        {
            self.point_at(aim);
        }
        // It does not move in its first moment.
        if self.age > 0.0 {
            self.advance(moment);
            let distance = self.distance;
            if let Kind::Cone(cone) = &mut self.kind
                && distance > 0.0
            {
                cone.radius = distance * cone.widening + cone.first_radius;
            }
        }
        self.check_explosion(moment.seconds, moment);
        self.raise_dust(moment);
        if !self.has_range_left() {
            self.end(moment.events);
        }
    }

    /// Lets it meet what is on its way. Nothing stops it.
    pub(super) fn meet_with_cone(&mut self, contacts: &[Contact], moment: &mut Moment<'_>) -> bool {
        for contact in contacts {
            if let Struck::Person(person) = contact.struck {
                let is_new = !self.impacts.iter().any(|impact| impact.contact.struck.key() == Some(person.key));
                if is_new
                    && let Some(place) = self.hit(contact, false, moment)
                    && self.reaches_person(contact, moment)
                {
                    // What its spell does takes the place of a hit.
                    self.impacts[place].is_handled = true;
                    self.cast_at(contact, moment.events);
                }
                continue;
            }
            let key = contact.struck.key();
            if let Some(key) = key
                && trigger(contact, key, moment.events)
            {
                continue;
            }
            let Kind::Cone(cone) = &mut self.kind else { return true };
            if cone.met.contains(&(contact.body, key)) {
                continue;
            }
            cone.met.push((contact.body, key));
            self.sweep_away(contact, moment);
        }
        true
    }

    /// Pushes an object, and lets the spell reach it, if nothing is in between.
    fn sweep_away(&self, contact: &Contact, moment: &mut Moment<'_>) {
        let Kind::Cone(cone) = &self.kind else { return };
        let way = [cone.origin, contact.point];
        let can_be_pushed = contact.is_movable || contact.layer == layer::LARGE_DEBRIS;
        let is_pushed = can_be_pushed && moment.surroundings.is_clear(self, way, None);
        if is_pushed {
            let rules = &moment.rules.cones;
            let spin = any_spin(moment.random);
            moment.events.push(Event::Pushed(Push {
                body: contact.body,
                // The original means to push what is at the edge less, but always works out that nothing is.
                force: rules.force * self.design.force,
                direction: (contact.point - cone.origin).normalize_or_zero() * rules.linear,
                spin: spin * rules.angular,
            }));
        }
        if let Some(key) = contact.struck.key()
            && (is_pushed || moment.surroundings.is_clear(self, way, Some(key)))
            && self.is_spell
        {
            moment.events.push(Event::Cast { at: *contact, shows: false });
        }
    }

    /// Whether nothing is between where the cone began and somebody: where it met them, their middle or their head.
    fn reaches_person(&self, contact: &Contact, moment: &Moment<'_>) -> bool {
        let Kind::Cone(cone) = &self.kind else { return false };
        let key = contact.struck.key();
        let sees = |place| moment.surroundings.is_clear(self, [cone.origin, place], key);
        sees(contact.point)
            || key
                .and_then(|key| moment.surroundings.heights(key))
                .is_some_and(|[_, middle, top]| sees(middle) || sees(top))
    }

    /// Whether its hits count already. Those of a cone that hits at once wait until it looks as if it got there, or is
    /// faded.
    pub(super) fn cone_reaches_hits(&self) -> bool {
        /// How long the last step before the end counts, in seconds.
        const LAST_STEP: f32 = 0.0333;

        let Kind::Cone(cone) = &self.kind else { return true };
        let is_on_its_way = self.state.contains(State::IS_LINE)
            && cone.opacity > 0.0
            && self.range - (self.speed() * LAST_STEP).abs() >= self.distance;
        !self.state.contains(State::SETTLED) && !is_on_its_way
    }

    /// Raises dust from the ground or water from its surface now and then, whichever is nearer.
    fn raise_dust(&mut self, moment: &mut Moment<'_>) {
        /// The original has the radius in meters here, as physics does, and uses it with what is in units. So a cone
        /// counts as far smaller than it is, and the setting for the spray is as large as it is.
        const METERS_PER_UNIT: f32 = 1.0 / 69.991_25;

        let rules = &moment.rules.cones;
        let Kind::Cone(cone) = &mut self.kind else { return };
        cone.since_dust += moment.seconds;
        if cone.since_dust < rules.dust_interval {
            return;
        }
        cone.since_dust = 0.0;
        let radius = cone.radius * METERS_PER_UNIT;
        let water = moment.surroundings.water_level(self.position).map(|level| {
            let distance = (self.position.z + radius - level).abs();
            (level, distance)
        });
        let water = water.filter(|&(_, distance)| rules.dust_distance >= distance);
        let ground = moment.surroundings.ground(self, self.position, radius + rules.dust_distance);
        let ground = ground
            .filter(|ground| water.is_none_or(|(_, distance)| (self.position - ground.point).length() <= distance));
        if let Some(ground) = ground {
            moment.events.push(Event::RaisedDust(ground));
        } else if let Some((level, distance)) = water {
            let nearness = 1.0 - (rules.dust_distance - distance) / rules.dust_distance;
            let size = nearness * radius * rules.spray;
            moment.events.push(Event::Sprayed { place: self.position.with_z(level), size });
        }
    }
}
