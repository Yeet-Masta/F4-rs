//! Explosions that go on from one person to the next, such as lightning.

use f4_forms::{Any, Link, projectile::Projectile as Record};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Candidate, Design, Event, Explosion, ExplosionSettings, Moment, Owner, Spawn, start::projectile_of};

/// What a chain carries on from the projectile or the spell that it comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Carried {
    /// The projectile that it came with. Without one, the chain sends what the record of the explosion says.
    pub projectile: Option<Link<Record>>,
    /// The spell.
    pub spell: Option<Link<Any>>,
    /// Which hand or voice the spell came from.
    pub source: Option<u32>,
    /// How strong it was. 1 without a projectile.
    pub power: f32,
    /// Who was hit first, if it was somebody.
    pub first: Option<ReferenceKey>,
}

/// What a chain remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    /// What it carries on.
    pub carried: Carried,
    /// What it sends. Without anything, it only chooses targets.
    pub projectile: Option<Link<Record>>,
    /// Where the next projectile begins.
    pub from: Vec3,
    /// How strong the next one is.
    pub effectiveness: f32,
    /// How many seconds it still waits for the one that flies.
    pub timer: f32,
    /// Whether it waits.
    pub waits: bool,
    /// Who was the last one. Nobody if a beam [arrived](Self::arrive) there.
    pub current: Option<ReferenceKey>,
    /// Everybody whom it has had. It goes to nobody twice.
    pub past: Vec<ReferenceKey>,
}

/// Something that a chain sends to the next person. It hits only them, and does not explode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sending {
    /// What.
    pub projectile: Link<Record>,
    /// Where it begins.
    pub from: Vec3,
    /// To whom.
    pub to: ReferenceKey,
    /// Its heading and pitch, in radians.
    pub angles: [f32; 2],
    /// How strong it is.
    pub power: f32,
    /// The spell that it carries.
    pub spell: Option<Link<Any>>,
    /// Which hand or voice the spell came from.
    pub source: Option<u32>,
}

impl Chain {
    pub(super) fn new(design: &Design, spawn: &Spawn, rules: &ExplosionSettings) -> Self {
        let carried = spawn.chain.unwrap_or(Carried { power: 1.0, ..Carried::default() });
        let mut chain = Self {
            projectile: carried.projectile.or_else(|| design.projectile.map(projectile_of)),
            from: spawn.place,
            effectiveness: 1.0 - rules.chain_loss,
            timer: 0.0,
            waits: false,
            current: None,
            past: Vec::new(),
            carried,
        };
        chain.go_to(carried.first);
        chain
    }

    fn go_to(&mut self, next: Option<ReferenceKey>) {
        self.current = next;
        self.past.extend(next);
    }

    /// The beam that it sent hit something there. The next one begins at that place and is weaker.
    ///
    /// The original also forgets who was the last one, so that it looks for the next one near the place of the explosion.
    pub fn arrive(&mut self, place: Vec3, rules: &ExplosionSettings, is_there: impl FnOnce(ReferenceKey) -> bool) {
        self.waits = false;
        self.timer = 0.0;
        self.from = place;
        if self.current.is_some_and(is_there) {
            self.effectiveness -= rules.chain_loss;
            self.current = None;
        }
    }
}

impl Explosion {
    /// Lets a chain go on. It ends when it is too weak, or when nobody is near whom it has not had.
    pub(super) fn go_on(&mut self, moment: &mut Moment<'_>) {
        let Some(chain) = &self.chain else { return };
        let goes_on = if chain.effectiveness <= 0.0 {
            false
        } else if chain.current.is_none() {
            // Chains do not get older, so that all of them are at their start here.
            self.send_to_next(moment)
        } else {
            self.follow(moment)
        };
        if !goes_on {
            self.end(moment.events);
        }
    }

    /// Waits for what it sent, or sends the next one.
    fn follow(&mut self, moment: &mut Moment<'_>) -> bool {
        let Some(chain) = &mut self.chain else { return false };
        if chain.current.is_none_or(|current| moment.surroundings.stands(current).is_none()) {
            return false;
        }
        if chain.waits {
            chain.timer -= moment.seconds;
            chain.waits = chain.timer > 0.0;
            return chain.waits;
        }
        self.send_to_next(moment)
    }

    /// Chooses the next one and sends something there. Gives whether there is one.
    fn send_to_next(&mut self, moment: &mut Moment<'_>) -> bool {
        let Some(next) = self.choose_next(moment) else { return false };
        let Some(chain) = &mut self.chain else { return false };
        chain.go_to(Some(next));
        let Some(projectile) = chain.projectile else { return true };
        moment.events.push(Event::Sent(Sending {
            projectile,
            from: chain.from,
            to: next,
            angles: moment.surroundings.aim(projectile, chain.from, next),
            power: chain.effectiveness,
            spell: chain.carried.spell,
            source: chain.carried.source,
        }));
        // Only beams say when they arrive.
        if moment.forms.get(projectile).is_some_and(|form| form.data.flags & Record::BEAM != 0) {
            /// How many seconds it waits for a beam at most.
            const LONGEST_WAIT: f32 = 1.0;
            chain.waits = true;
            chain.timer = LONGEST_WAIT;
        }
        true
    }

    /// Who is nearest to the chest of the last one, among those to whom it can go.
    fn choose_next(&self, moment: &Moment<'_>) -> Option<ReferenceKey> {
        let chain = self.chain.as_ref()?;
        // Nobody's chain has no enemies.
        let owner = self.owner.filter(|owner| owner.is_person)?;
        let last = chain.current.and_then(|current| moment.surroundings.stands(current));
        let from = last.map_or(self.place, |(place, height)| place.with_z(place.z + height * 0.5));
        let mut nearest = (None, f32::MAX);
        for person in moment.surroundings.people_near(from, self.outer_radius, owner) {
            let distance = person.place.distance_squared(from);
            if distance < nearest.1 && self.can_go_to(&person, owner, from, moment) {
                nearest = (Some(person.key), distance);
            }
        }
        nearest.0
    }

    fn can_go_to(&self, person: &Candidate, owner: Owner, from: Vec3, moment: &Moment<'_>) -> bool {
        /// How far in front of the last one it looks for walls, in game units.
        const BEFORE: f32 = 32.0;

        let is_enemy = if owner.is_player { !person.is_with_player } else { person.is_enemy };
        let is_past = self.chain.as_ref().is_some_and(|chain| chain.past.contains(&person.key));
        if person.is_out || owner.key == person.key || !is_enemy || is_past {
            return false;
        }
        let chest = person.place.with_z(person.place.z + person.height * 0.5);
        moment.surroundings.is_open(from + f4_core::maths::direction(chest - from) * BEFORE, person.key)
    }
}
