//! What is in the way of a projectile, which of it counts as a hit, and what a hit does to the projectile.

use f4_core::{random::Random, settings::settings};
use f4_forms::{Link, physics::MaterialType, projectile::Projectile as Record};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Event, Hit, Kind, Moment, Projectile, State, Target};

/// The layers of collision that decide what a contact is.
pub mod layer {
    /// Weapons, also those that somebody holds.
    pub const WEAPON: u32 = 5;
    /// Water.
    pub const WATER: u32 = 11;
    /// Places that notice who enters them.
    pub const TRIGGER: u32 = 12;
    /// Small things that light goes through.
    pub const TRANSPARENT_SMALL: u32 = 26;
    /// The same, if they move.
    pub const TRANSPARENT_SMALL_ANIMATED: u32 = 28;
    /// Places that notice projectiles.
    pub const PROJECTILE_ZONE: u32 = 23;
    /// Gas that can be set on fire.
    pub const GAS: u32 = 24;
    /// What moves but is too large to count as clutter.
    pub const LARGE_DEBRIS: u32 = 20;
}

/// Something that is in the way, as physics found it, with what is known about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// Where its surface is met.
    pub point: Vec3,
    /// The direction away from its surface.
    pub normal: Vec3,
    /// How much of the way was behind when it was met, from 0 to 1.
    pub part_of_way: f32,
    /// Its layer of collision, such as one of [`layer`].
    pub layer: u32,
    /// The body.
    pub body: Option<BodyKey>,
    /// Which piece of the body it is.
    pub piece: u32,
    /// Whether it was met from the inside, as when something leaves a wall.
    pub is_inside: bool,
    /// Whether it only notices what touches it, and stops nothing.
    pub is_trigger: bool,
    /// Whether it can be pushed.
    pub is_movable: bool,
    /// What it is made of.
    pub material: Option<Material>,
    /// What it belongs to.
    pub struck: Struck,
}

/// The material of something that is hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// The material.
    pub kind: Link<MaterialType>,
    /// Whether arrows stick in it.
    pub holds_arrows: bool,
    /// What the weapon or spell says that happens to whatever hits this. Nothing leaves it to the projectile.
    pub result: Option<OnHit>,
    /// The least and the greatest width of the marks that it leaves there.
    pub mark_widths: Option<[f32; 2]>,
}

/// What something in the way belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Struck {
    /// Nothing that has a name, such as the ground.
    #[default]
    World,
    /// An object.
    Object(ReferenceKey),
    /// Somebody.
    Person(Person),
    /// An explosion that is still going on.
    Explosion {
        /// The explosion.
        key: ReferenceKey,
        /// Who caused it.
        cause: Option<ReferenceKey>,
    },
    /// Another projectile.
    Projectile {
        /// The projectile.
        key: ReferenceKey,
        /// Whether its layer is one that notices what touches it.
        is_trigger: bool,
    },
}

impl Struck {
    /// What it is in the world.
    pub fn key(&self) -> Option<ReferenceKey> {
        match *self {
            Self::World => None,
            Self::Object(key) | Self::Explosion { key, .. } | Self::Projectile { key, .. } => Some(key),
            Self::Person(Person { key, .. }) => Some(key),
        }
    }
}

/// Somebody who is in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Person {
    /// Who.
    pub key: ReferenceKey,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether what hits them stays in them. In children, and in those who cannot die, it does not.
    pub holds_shots: bool,
    /// Whether nothing can hit them, as the console and scripts can say.
    pub is_ghost: bool,
    /// Whether the shooter rides on them.
    pub carries_shooter: bool,
    /// Whether the body is that of a weapon that they hold.
    pub is_weapon: bool,
    /// The number of the limb that was hit.
    pub limb: Option<u32>,
    /// How many percent of arrows their shield lets fall down, if it was the shield that was hit.
    pub shield_bounce: Option<f32>,
    /// What makes them throw shots back, if they have a perk for that.
    pub ricochet: Option<Ricochet>,
}

impl From<Target> for Struck {
    fn from(target: Target) -> Self {
        let Target { key, is_person, limb } = target;
        if !is_person {
            return Self::Object(key);
        }
        Self::Person(Person {
            key,
            is_dead: false,
            holds_shots: true,
            is_ghost: false,
            carries_shooter: false,
            is_weapon: false,
            limb,
            shield_bounce: None,
            ricochet: None,
        })
    }
}

/// Why somebody may throw back what hits them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ricochet {
    /// The chance that their perks give them once they have no health left, from 0 to 1.
    pub most: f32,
    /// How much of their health is left, from 0 to 1.
    pub health: f32,
}

settings! {
    /// How often shots are thrown back.
    pub struct Ricochets {
        /// The part of the highest chance that somebody in full health has.
        full_health: f32 = Game("fRicochetMaxChanceMult", 0.25),
    }
}

impl Ricochets {
    /// The chance that somebody throws a shot back. It grows as they lose health.
    pub fn chance(&self, ricochet: Ricochet) -> f32 {
        let least = self.full_health * ricochet.most;
        (ricochet.most - least) * (1.0 - ricochet.health) + least
    }
}

/// What becomes of a missile or an arrow that hit something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnHit {
    /// It has not hit anything yet.
    #[default]
    Undecided,
    /// It is gone.
    Vanishes,
    /// It falls off, and lies around.
    Bounces,
    /// It goes through somebody, and can pin a limb to the wall behind.
    Impales,
    /// It stays in there.
    Sticks,
}

/// Something that a projectile hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// What was met. Its point and its [`struck`](Contact::struck) can differ from what physics found, if the
    /// projectile always hits its target.
    pub contact: Contact,
    /// Whether the hit was handled.
    pub is_handled: bool,
    /// Whether the spell that it carries has already been cast here.
    pub was_cast: bool,
    /// Whether it counts as a hit on its target, and where it really went is not known any more.
    pub is_on_target: bool,
    /// What the weapon or spell says that happens to it there.
    pub result: Option<OnHit>,
    /// How wide the mark is that it leaves.
    pub mark_size: f32,
    /// Whether its marks and sounds were shown. They are not shown again after a save was loaded.
    pub was_shown: bool,
}

/// How many things a projectile goes through at most.
pub(super) const MOST_PENETRATED: usize = 3;

/// The splash of something that only goes into water, in the setting `fProjectileDefaultWaterSplashSize:Combat`, and of
/// something that counts water as a hit. Both are the same.
const SPLASH_OF_HIT: f32 = 10.0;

impl Projectile {
    /// Whether something in its way is a hit at all.
    pub(super) fn counts(&self, contact: &Contact) -> bool {
        let is_small_and_transparent =
            matches!(contact.layer, layer::TRANSPARENT_SMALL | layer::TRANSPARENT_SMALL_ANIMATED);
        if contact.is_trigger || (is_small_and_transparent && !self.hits_small_transparent_things()) {
            return false;
        }
        match contact.struck {
            Struck::Person(person) => {
                let is_target = self.target.is_some_and(|target| target.key == person.key);
                let is_excluded = self.state.contains(State::ONLY_TARGET) && self.target.is_some() && !is_target;
                let is_held_weapon = person.is_weapon && !person.is_dead;
                let is_missed = is_target && self.state.contains(State::MISSES_ON_PURPOSE);
                let is_own = self.shooter == Some(person.key) || person.carries_shooter;
                !(is_excluded || is_held_weapon || person.is_ghost || is_missed || is_own)
            }
            Struck::Explosion { cause, .. } => cause.is_none() || cause != self.shooter,
            Struck::World | Struck::Object(_) | Struck::Projectile { .. } => true,
        }
    }

    /// Whether it is stopped by small things that light goes through, such as bottles.
    fn hits_small_transparent_things(&self) -> bool {
        match self.design.flags & Record::MOTION {
            Record::GRENADE => true,
            Record::MISSILE => !self.design.is(Record::HITS_AT_ONCE) && !self.design.is(Record::PASSES_TRANSPARENT),
            _ => false,
        }
    }

    /// Lets it meet everything on a way, the nearest first. Gives whether it can go on.
    pub(super) fn meet(&mut self, contacts: &[Contact], moment: &mut Moment<'_>) -> bool {
        let mut goes_on = true;
        for contact in contacts {
            if !goes_on {
                break;
            }
            let was_cast = self.cast_at(contact, moment.events);
            let is_hit = self.hit(contact, was_cast, moment).is_some();
            if !is_hit && contact.layer == layer::WATER && !self.state.contains(State::WAS_IN_WATER) {
                self.state |= State::WAS_IN_WATER;
                let size = moment.rules.flight.splash;
                moment.events.push(Event::Splashed { place: contact.point, size });
            }
            if !is_hit && let Some(key) = contact.struck.key() {
                trigger(contact, key, moment.events);
                continue;
            }
            goes_on = self.goes_on();
            if self.ends_at_once() {
                self.end(moment.events);
            }
        }
        goes_on
    }

    /// Lets the spell that it carries reach what it met. Gives whether it carries one.
    pub(super) fn cast_at(&self, contact: &Contact, events: &mut Vec<Event>) -> bool {
        if self.is_spell {
            events.push(Event::Cast { at: *contact, shows: !is_zone(contact.layer) });
        }
        self.is_spell
    }

    /// Whether its hits leave it the strength to fly on.
    fn goes_on(&self) -> bool {
        let is_impaling = matches!(self.kind, Kind::Missile(OnHit::Impales) | Kind::Arrow(OnHit::Impales));
        self.impacts.is_empty() || !self.is_spent() || is_impaling
    }

    /// Whether it cannot go through anything more.
    pub(super) fn is_spent(&self) -> bool {
        !self.state.contains(State::PENETRATES) || self.impacts.len() >= MOST_PENETRATED
    }

    /// Whether it is over as soon as it met something.
    fn ends_at_once(&self) -> bool {
        match self.kind {
            Kind::Missile(on_hit) | Kind::Arrow(on_hit) => on_hit == OnHit::Vanishes && self.is_spent(),
            Kind::Grenade { .. } | Kind::Flames(_) => true,
            Kind::Beam(_) | Kind::Cone(_) | Kind::Barrier { .. } => false,
        }
    }

    /// Notes something that it met as a hit, if it is one. Gives the place among its [impacts](Self::impacts).
    pub(super) fn hit(&mut self, contact: &Contact, was_cast: bool, moment: &mut Moment<'_>) -> Option<usize> {
        match self.kind {
            Kind::Missile(_) => self.hit_by_missile(contact, was_cast, moment),
            Kind::Arrow(_) => {
                let place = self.hit_by_missile(contact, was_cast, moment)?;
                self.decide_for_arrow(contact, moment.random);
                if let (Struck::Person(person), Some(poison), Some(_)) =
                    (contact.struck, self.fired_with.poison, self.shooter)
                {
                    let is_only_harm = self.is_from_person && self.damage * self.power <= 0.0 && !self.is_spell;
                    moment.events.push(Event::Poisoned { who: person.key, poison, is_only_harm });
                }
                Some(place)
            }
            Kind::Grenade { .. } => self.hit_by_grenade(contact, was_cast, moment),
            Kind::Beam(_) => self.hit_by_beam(contact, was_cast, moment),
            Kind::Flames(_) => self.hit_by_flames(contact, was_cast, moment),
            Kind::Cone(_) => self.counts(contact).then(|| self.add_impact(contact, was_cast, moment)),
            Kind::Barrier { .. } => Some(self.add_impact(contact, was_cast, moment)),
        }
    }

    /// Adds a hit. One that always hits its target counts its first hit as one on the target.
    pub(super) fn add_impact(&mut self, contact: &Contact, was_cast: bool, moment: &mut Moment<'_>) -> usize {
        let is_first = self.impacts.is_empty();
        let mut impact = Impact {
            contact: *contact,
            is_handled: false,
            was_cast,
            is_on_target: false,
            result: None,
            mark_size: 0.0,
            was_shown: false,
        };
        match self.target {
            Some(target) if is_first && self.state.contains(State::ALWAYS_HITS) => {
                impact.is_on_target = true;
                impact.contact.struck = target.into();
                impact.contact.body = None;
                impact.contact.material = None;
                if target.limb.is_some()
                    && let Some(limb) = moment.surroundings.aim_point(self)
                {
                    impact.contact.point = limb;
                    impact.contact.normal = -self.direction;
                }
            }
            _ => {
                if contact.layer == layer::WATER {
                    moment.events.push(Event::Splashed { place: contact.point, size: SPLASH_OF_HIT });
                }
                if self.state.contains(State::WAS_IN_WATER) {
                    impact.contact.material = None;
                }
            }
        }
        if let Some(material) = impact.contact.material {
            impact.result = material.result;
            impact.mark_size = material.mark_widths.map_or(0.0, |[least, most]| moment.random.between(least, most));
        }
        self.impacts.push(impact);
        self.impacts.len() - 1
    }

    fn hit_by_missile(&mut self, contact: &Contact, was_cast: bool, moment: &mut Moment<'_>) -> Option<usize> {
        let struck = contact.struck.key();
        let is_person = matches!(contact.struck, Struck::Person(_));
        let was_hit_before = struck.is_some()
            && self.impacts.iter().any(|impact| {
                impact.contact.struck.key() == struck && (is_person || impact.contact.piece == contact.piece)
            });
        let is_too_near = self.state.contains(State::IGNORES_NEAR)
            && self.target.is_some()
            && self.target.map(|target| target.key) != struck
            && moment.rules.flight.near_distance > self.distance;
        if was_hit_before || is_too_near || !self.counts(contact) {
            return None;
        }
        let place = self.add_impact(contact, was_cast, moment);
        let hit_person_first = matches!(self.impacts[0].contact.struck, Struck::Person(_));
        let went_through = self.impacts[0].is_handled;
        let result = self.impacts[place].contact.material.and_then(|material| material.result);
        if let Kind::Missile(on_hit) | Kind::Arrow(on_hit) = &mut self.kind {
            *on_hit = match result {
                _ if *on_hit == OnHit::Impales && went_through => OnHit::Sticks,
                Some(result) => result,
                None if self.design.is(Record::PINS_LIMBS) && hit_person_first => OnHit::Impales,
                None if self.design.is(Record::PINS_LIMBS) => OnHit::Sticks,
                None if self.design.is(Record::CAN_BE_PICKED_UP) => OnHit::Bounces,
                None => OnHit::Vanishes,
            };
        }
        Some(place)
    }

    /// Arrows stick in soft materials and fall off hard ones, and shields can make them fall down.
    fn decide_for_arrow(&mut self, contact: &Contact, random: &mut Random) {
        const ALL: f32 = 100.0;

        let Some(impact) = self.impacts.last_mut() else { return };
        let Kind::Arrow(on_hit) = &mut self.kind else { return };
        let mut is_decided = impact.contact.material.is_some_and(|material| material.result.is_some());
        if let (Struck::Person(person), Some(_)) = (contact.struck, impact.contact.body) {
            // For people, it is the limb that counts, also in water.
            impact.contact.material = contact.material;
            if let Some(chance) = person.shield_bounce {
                self.state |= State::HIT_SHIELD;
                if random.between(0.0, ALL) < chance.min(ALL) {
                    *on_hit = OnHit::Bounces;
                    impact.result = Some(OnHit::Bounces);
                    is_decided = true;
                }
            }
        }
        let material = impact.contact.material;
        if !is_decided && matches!(*on_hit, OnHit::Undecided | OnHit::Vanishes | OnHit::Bounces) {
            *on_hit = match material {
                Some(material) if material.holds_arrows => OnHit::Sticks,
                Some(_) => OnHit::Bounces,
                None => OnHit::Vanishes,
            };
        }
    }

    fn hit_by_beam(&mut self, contact: &Contact, was_cast: bool, moment: &mut Moment<'_>) -> Option<usize> {
        if !self.counts(contact) {
            return None;
        }
        let is_continuous = self.design.is(Record::IS_UPDATED_ALWAYS);
        if is_continuous {
            self.impacts.clear();
        }
        let place = self.add_impact(contact, was_cast, moment);
        if !contact.is_inside {
            self.check_explosion(0.0, moment);
        }
        // A beam that stays on hurts once each time that it is fired, and only shows where it ends in between.
        if is_continuous && let Kind::Beam(beam) = &mut self.kind {
            if beam.has_hurt {
                self.impacts[place].contact.struck = Struck::World;
            }
            beam.has_hurt = true;
        }
        Some(place)
    }

    fn hit_by_flames(&mut self, contact: &Contact, was_cast: bool, moment: &mut Moment<'_>) -> Option<usize> {
        let struck = contact.struck.key();
        if (struck.is_some() && struck == self.shooter) || !self.counts(contact) {
            return None;
        }
        match self.impacts.iter().position(|impact| impact.contact.struck.key() == struck) {
            // Somebody is hurt once, but stays in the way of no flames.
            Some(_) if matches!(contact.struck, Struck::Person(_)) => None,
            Some(place) => Some(place),
            None => Some(self.add_impact(contact, was_cast, moment)),
        }
    }

    /// Lets the hits count that it has collected.
    pub(super) fn handle_impacts(&mut self, moment: &mut Moment<'_>) {
        if let Kind::Cone(_) = self.kind
            && !self.cone_reaches_hits()
        {
            return;
        }
        if self.impacts.is_empty() {
            return;
        }
        let is_new = self.impacts.iter().any(|impact| !impact.is_handled);
        for place in 0..self.impacts.len() {
            if !self.impacts[place].is_handled {
                self.impacts[place].is_handled = true;
                self.ricochet(place, moment);
                let hit = self.consequences(&self.impacts[place]);
                self.impacts[place].was_shown |= hit.shows;
                moment.events.push(Event::Hit(hit));
            }
        }
        self.state |= State::SETTLED;
        match self.kind {
            Kind::Barrier { .. } => self.forget_impacts(),
            Kind::Missile(on_hit) | Kind::Arrow(on_hit) if is_new => self.finish_flight(on_hit, moment),
            _ => {}
        }
    }

    /// What a hit does to what was hit.
    fn consequences(&self, impact: &Impact) -> Hit {
        // Most explosions hide the marks of what caused them.
        let shows = !self.state.contains(State::IS_SILENT)
            && self.charge.is_none_or(|charge| charge.is_chain || self.design.is(Record::HAS_OTHER_TRIGGER));
        Hit {
            impact: *impact,
            hurts: impact.contact.struck.key().is_some() && (self.damage * self.power > 0.0 || self.is_spell),
            shows: shows && !impact.was_cast && !impact.was_shown,
            push: (shows && impact.contact.body.is_some()).then_some(self.direction),
            distance: self.distance_of(impact),
        }
    }

    /// How far it flew to a hit. A line that went through something first reaches the next one with the least power
    /// that its weapon has at any distance.
    fn distance_of(&self, impact: &Impact) -> f32 {
        let from_here = |impact: &Impact| (impact.contact.point - self.position).length();
        let key = impact.contact.struck.key();
        let nearest = self.impacts.iter().map(from_here).fold(f32::MAX, f32::min);
        let nearest_of_it = self
            .impacts
            .iter()
            .filter(|other| other.contact.struck.key() == key)
            .map(from_here)
            .fold(f32::MAX, f32::min);
        let is_behind = key.is_some() && nearest_of_it < f32::MAX && nearest < nearest_of_it;
        let loses_power = self.state.contains(State::PENETRATES) && !self.state.contains(State::KEEPS_POWER);
        if loses_power && is_behind { f32::MAX } else { self.distance }
    }

    /// Lets somebody with a perk for it throw the shot back at the one who fired it.
    fn ricochet(&mut self, place: usize, moment: &mut Moment<'_>) {
        let Struck::Person(Person { key, ricochet: Some(ricochet), .. }) = self.impacts[place].contact.struck else {
            return;
        };
        let (Some(shooter), false) = (self.shooter, self.is_spell) else { return };
        if moment.random.unit() > moment.rules.ricochets.chance(ricochet) {
            return;
        }
        let contact = &mut self.impacts[place].contact;
        self.shooter = Some(key);
        contact.struck = Struck::Object(shooter);
        contact.normal = f4_core::maths::direction(self.direction);
        contact.body = None;
        if let Some([_, middle, _]) = moment.surroundings.heights(shooter) {
            contact.point = middle;
        }
        self.state |= State::RICOCHETED;
    }
}

/// Whether a layer is one of places that one goes through.
fn is_zone(layer: u32) -> bool {
    matches!(layer, layer::TRIGGER | layer::PROJECTILE_ZONE | layer::GAS)
}

/// Lets a place that notices things notice that something goes through.
pub(super) fn trigger(contact: &Contact, key: ReferenceKey, events: &mut Vec<Event>) -> bool {
    let is_trigger = matches!(contact.struck, Struck::Projectile { is_trigger: true, .. }) || is_zone(contact.layer);
    if is_trigger {
        events.push(Event::Triggered(key));
    }
    is_trigger
}
