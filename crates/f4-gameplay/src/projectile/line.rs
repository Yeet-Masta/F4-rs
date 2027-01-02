//! Beams and flames, which find what they hit with lines.

use f4_forms::projectile::Projectile as Record;
use glam::Vec3;

use super::{
    Contact, Drawn, Event, Kind, Moment, Projectile, State, Struck,
    contact::{MOST_PENETRATED, layer, trigger},
};

impl Projectile {
    /// Lets a line hit what it meets, the nearest first. Gives whether anything of that counts.
    pub(super) fn strike(&mut self, [from, to]: [Vec3; 2], contacts: &[Contact], moment: &mut Moment<'_>) -> bool {
        if contacts.is_empty() {
            return false;
        }
        let is_line = self.state.contains(State::IS_LINE);
        let most = if self.state.contains(State::PENETRATES) { MOST_PENETRATED } else { 1 };
        let mut hits = 0;
        // Where the line last went into or out of something: how far away that is, and who or what it was.
        let mut last: Option<(f32, &Contact)> = None;
        let mut way = Vec3::ZERO;
        for contact in contacts {
            if hits >= most {
                break;
            }
            let person = match contact.struck {
                Struck::Person(person) => Some(person.key),
                _ => None,
            };
            let is_same_person = person.is_some() && last.is_some_and(|(_, last)| last.struck.key() == person);
            if is_line && is_same_person {
                continue;
            }
            way = (to - from) * contact.part_of_way;
            let counts = self.counts(contact);
            if counts {
                let mut contact = *contact;
                if is_line {
                    let distance = way.length();
                    if let Some((last_distance, last)) = last
                        && hits > 0
                        && !last.is_inside
                        && !matches!(last.struck, Struck::Person(_))
                        && distance - last_distance > moment.rules.flight.penetration
                    {
                        break;
                    }
                    self.distance = distance;
                    self.direction = way.normalize_or_zero();
                    self.reach = distance;
                    if contact.is_inside {
                        contact.normal = -contact.normal;
                    }
                } else {
                    // Flames do not tell the sides of a surface apart.
                    contact.is_inside = false;
                }
                let was_cast = contact.struck.key().is_some() && self.cast_at(&contact, moment.events);
                if self.hit(&contact, was_cast, moment).is_some() {
                    hits += 1;
                }
            } else if let Some(key) = contact.struck.key() {
                trigger(contact, key, moment.events);
            }
            if is_line && counts {
                last = Some((way.length(), contact));
            }
            if contact.layer == layer::WATER {
                self.state |= State::WAS_IN_WATER;
                moment.events.push(Event::Splashed { place: contact.point, size: moment.rules.flight.splash });
            }
        }
        let mut end = last.map_or(0.0, |(distance, _)| distance);
        if hits == 0 && is_line && self.state.contains(State::WAS_IN_WATER) {
            end = way.length();
            self.direction = way.normalize_or_zero();
            self.reach = 1.0;
            self.step = end;
        }
        if end != 0.0 {
            self.range = end;
        }
        let end = self.impacts.first().map_or(to, |impact| impact.contact.point);
        moment.events.push(Event::PassedBy { way: [from, end] });
        hits > 0
    }

    /// The line that a beam or something else that hits at once follows now.
    pub(super) fn line_ahead(&self) -> [Vec3; 2] {
        let length = if self.state.contains(State::IS_LINE) { self.range - self.distance } else { self.step };
        [self.position, self.position + self.forward() * length]
    }

    /// Lets a beam shine for a moment.
    pub(super) fn shine(&mut self, moment: &mut Moment<'_>) {
        let Kind::Beam(beam) = &mut self.kind else { return };
        let is_continuous = self.design.is(Record::IS_UPDATED_ALWAYS);
        if let Some(way) = beam.asked.take() {
            let mut contacts = Vec::new();
            moment.surroundings.line(self, way, &mut contacts);
            if contacts.is_empty() {
                self.forget_impacts();
            } else {
                self.strike(way, &contacts, moment);
            }
        } else if !beam.is_placed || is_continuous {
            beam.is_placed = true;
            self.place_beam(is_continuous, moment);
        }
        if self.age > self.design.lifetime {
            self.end(moment.events);
        }
    }

    /// Puts a beam between the weapon and what it hit. One that stays on then looks anew for what is in its way.
    fn place_beam(&mut self, is_continuous: bool, moment: &Moment<'_>) {
        let Some(muzzle) = moment.surroundings.muzzle(self) else { return };
        if !self.state.contains(State::HAS_OWN_ORIGIN) {
            self.position = muzzle.position;
            if let Some(impact) = self.impacts.first() {
                self.range = (impact.contact.point - self.position).length();
            }
        }
        let rotation = self.rotation_of_beam([muzzle.heading, muzzle.pitch], moment);
        let drawn = Drawn { rotation, position: self.position, length: self.range };
        if is_continuous {
            self.position = muzzle.position;
            self.heading = muzzle.heading;
            self.pitch = muzzle.pitch;
            self.range = self.design.range;
            self.distance = 0.0;
            self.note_stance(moment);
        }
        let way = self.line_ahead();
        if let Kind::Beam(beam) = &mut self.kind {
            beam.drawn = Some(drawn);
            if is_continuous {
                self.power = beam.first_power;
                beam.asked = Some(way);
            }
        }
    }

    /// Lets flames burn for a moment.
    pub(super) fn burn(&mut self, moment: &mut Moment<'_>) {
        /// After how many seconds flames are gone that the weapon does not feed.
        const BURNS_ON: f32 = 1.0;

        if let Some(muzzle) = moment.surroundings.muzzle(self) {
            self.position = muzzle.position;
            self.heading = muzzle.heading;
            self.set_pitch(muzzle.pitch);
        }
        let Kind::Flames(flames) = self.kind else { return };
        if flames.unfed == 0.0 {
            self.reach_out(flames.angle, moment);
            self.check_explosion(moment.seconds, moment);
        }
        let unfed = flames.unfed + moment.seconds;
        if let Kind::Flames(flames) = &mut self.kind {
            flames.unfed = unfed;
        }
        if unfed > BURNS_ON && (self.impacts.is_empty() || self.state.contains(State::SETTLED)) {
            self.end(moment.events);
        }
    }

    /// Hits what three lines at the edge of the flames and one in their middle meet.
    fn reach_out(&mut self, angle: f32, moment: &mut Moment<'_>) {
        /// How far behind the weapon of a person the lines begin, so that nobody can stand too near to be hit.
        const BEHIND_WEAPON: f32 = 64.0;

        let forward = self.forward();
        let origin = if self.is_from_person { self.position - forward * BEHIND_WEAPON } else { self.position };
        let edges: [Vec3; 3] =
            cone_edges(origin, [self.heading, self.pitch], angle, self.design.range, moment.random.angle());
        let middle = origin + forward * (self.range - self.distance);
        let mut reach = self.range;
        for end in edges.into_iter().chain([middle]) {
            let mut contacts = Vec::new();
            moment.surroundings.line(self, [origin, end], &mut contacts);
            if let Some(first) = contacts.first().copied()
                && self.strike([origin, end], &contacts, moment)
            {
                reach = reach.min(first.part_of_way * (end - origin).length());
            }
        }
        if self.range > 0.0 {
            moment.events.push(Event::Stretched(reach / self.range));
        }
    }
}

/// How far down a way points, in radians.
pub(super) fn pitch_of(way: Vec3) -> f32 {
    -way.z.atan2(way.truncate().length())
}

/// Places around the middle of a cone's end, the first one `turn` radians from the right.
fn cone_edges<const COUNT: usize>(
    origin: Vec3,
    [heading, pitch]: [f32; 2],
    spread: f32,
    range: f32,
    turn: f32,
) -> [Vec3; COUNT] {
    std::array::from_fn(|index| {
        let angle = index as f32 * (1.0 / COUNT as f32) * std::f32::consts::TAU + turn;
        let pitch = angle.sin() * spread + pitch;
        let heading = angle.cos() * spread + heading;
        let level = pitch.cos();
        Vec3::new(heading.sin() * level, heading.cos() * level, -pitch.sin()) * range + origin
    })
}
