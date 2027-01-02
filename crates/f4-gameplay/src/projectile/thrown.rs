//! Grenades and mines, which physics moves.

use f4_core::{random::Random, settings::settings};
use glam::Vec3;

use super::{Contact, Event, Kind, Moment, Projectile, State, Struck, any_spin, flight::reflect};

settings! {
    /// How grenades and mines move and how long they stay.
    pub struct Grenades {
        /// Seconds until a grenade is gone that did not explode.
        longest_age: f32 = Game("fGrenadeAgeMax", 90.0),
        /// The same for mines. 0 means never.
        longest_age_of_mine: f32 = Game("fMineAgeMax", 0.0),
        /// The least spin of a grenade, in radians a second.
        least_spin: f32 = Game("fGrenadeAngularVelocityMin", 256.0),
        /// The most spin.
        most_spin: f32 = Game("fGrenadeAngularVelocityMax", 1024.0),
        /// Which part of its speed a grenade loses each second until it hits something. Below 0, the model says it.
        flying_damping: f32 = Game("fGrenadeInitialLinearDamping", 0.0),
        /// The same for its spin.
        flying_spin_damping: f32 = Game("fGrenadeInitialAngularDamping", -1.0),
        /// Which part of its speed it loses each second after that.
        rolling_damping: f32 = Game("fGrenadeLinearDamping", 2.0),
        /// The same for its spin.
        rolling_spin_damping: f32 = Game("fGrenadeAngularDamping", 3.0),
        /// Which part of its speed a mine loses each second.
        mine_damping: f32 = Game("fMineLinearDamping", 0.75),
        /// The same for its spin.
        mine_spin_damping: f32 = Game("fMineAngularDamping", 10.0),
    }
}

/// How something moves from now on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throw {
    /// How many units it flies each second. What it did before does not count any more.
    pub velocity: Vec3,
    /// The axis that it turns around, as long as the radians of each second.
    pub spin: Vec3,
    /// Where it is put first, if it does not go on from where it is.
    pub from: Option<Vec3>,
    /// The direction in which it then has to be moved by as much as its model is large, to be clear of a surface.
    pub clear_of: Option<Vec3>,
}

/// The [event](Event::Damped) for two settings, which change nothing if they are below 0.
fn damped(linear: f32, angular: f32) -> Event {
    let known = |damping: f32| (damping >= 0.0).then_some(damping);
    Event::Damped { linear: known(linear), angular: known(angular) }
}

impl Projectile {
    /// Says how physics slows a grenade or a mine down until it hits something.
    pub(super) fn enter_physics(&self, moment: &mut Moment<'_>) {
        let (Kind::Grenade { .. }, false) = (&self.kind, self.state.contains(State::HAS_NO_MODEL)) else { return };
        let grenades = &moment.rules.grenades;
        moment.events.push(if self.design.is_mine() {
            damped(grenades.mine_damping, grenades.mine_spin_damping)
        } else {
            damped(grenades.flying_damping, grenades.flying_spin_damping)
        });
    }

    /// Throws a grenade or lays a mine.
    pub(super) fn throw(&mut self, moment: &mut Moment<'_>) {
        let grenades = &moment.rules.grenades;
        let is_mine = self.design.is_mine();
        let velocity = self.forward() * self.speed();
        let spin = if is_mine { Vec3::ZERO } else { spin(grenades, moment.random) };
        moment.events.push(Event::Thrown(Throw { velocity, spin, ..Throw::default() }));
    }

    /// Lets time pass for something that physics moves. Whoever runs physics keeps its [position](Self::position).
    pub(super) fn roll(&mut self, moment: &mut Moment<'_>) {
        /// For how many seconds it cannot hit the one who threw it.
        const CLEAR_OF_THROWER: f32 = 1.0;

        if let Kind::Grenade { hits_thrower } = &mut self.kind
            && !*hits_thrower
            && self.age > CLEAR_OF_THROWER
            && !self.state.contains(State::PLANTED)
        {
            *hits_thrower = true;
            moment.events.push(Event::HitsThrower);
        }
        let grenades = &moment.rules.grenades;
        let longest_age = match self.design.lifetime {
            0.0 if self.design.is_mine() => grenades.longest_age_of_mine,
            0.0 => grenades.longest_age,
            lifetime => lifetime,
        };
        if longest_age != 0.0 && longest_age < self.age && !self.is_placed {
            self.end(moment.events);
        }
        if let Some(target) = self.target
            && self.state.contains(State::PLANTED)
        {
            if self.age > moment.rules.mines.pocket_notice && !self.state.contains(State::NOTICED) {
                self.state |= State::NOTICED;
                moment.events.push(Event::Noticed(target.key));
            }
            if let Some([feet, ..]) = moment.surroundings.heights(target.key) {
                self.position = feet;
            }
        }
        self.check_explosion(moment.seconds, moment);
    }

    /// Tells it that physics let it touch something. For grenades and mines, only the first touch counts.
    pub fn touch(&mut self, contact: &Contact, moment: &mut Moment<'_>) {
        self.hit(contact, false, moment);
    }

    pub(super) fn hit_by_grenade(
        &mut self,
        contact: &Contact,
        was_cast: bool,
        moment: &mut Moment<'_>,
    ) -> Option<usize> {
        if !self.impacts.is_empty() || !self.counts(contact) {
            return None;
        }
        let place = self.add_impact(contact, was_cast, moment);
        if let Struck::Person(_) = contact.struck {
            // It falls down in front of them.
            moment.events.push(Event::Thrown(Throw::default()));
        } else if self.age == 0.0 {
            self.bounce(contact, moment.events);
            self.state |= State::SETTLED;
        }
        if !self.design.is_mine() {
            if self.is_from_person {
                let time = moment.rules.grenade_fuse.time_after_impact();
                self.timer = Some(self.timer.map_or(time, |timer| if time < timer { time } else { timer }));
            }
            let grenades = &moment.rules.grenades;
            moment.events.push(damped(grenades.rolling_damping, grenades.rolling_spin_damping));
        }
        Some(place)
    }

    /// Bounces off something that it touches as soon as it is thrown.
    fn bounce(&mut self, contact: &Contact, events: &mut Vec<Event>) {
        let normal = contact.normal.normalize_or_zero();
        events.push(Event::Thrown(Throw {
            velocity: reflect(-self.forward(), normal) * self.design.speed,
            spin: Vec3::ZERO,
            from: Some(contact.point),
            clear_of: Some(contact.normal),
        }));
    }
}

/// How a grenade turns in the air, which is up to chance.
fn spin(grenades: &Grenades, random: &mut Random) -> Vec3 {
    any_spin(random) * random.between(grenades.least_spin, grenades.most_spin)
}
