//! Whom an explosion reaches, and what that does to them.

use f4_forms::{Link, actor_value::ActorValue, explosion::Explosion as Record};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;

use super::{Event, Explosion, KnocksDown, Moment, State, Thing, layer};

/// Something that an explosion reaches.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// What.
    pub key: ReferenceKey,
    /// Whether it can move.
    pub is_movable: bool,
    /// Whether its limbs are known.
    pub has_limbs: bool,
    /// The square of the distance to its nearest place.
    pub distance_squared: f32,
    /// The limbs of it that are nearest, at most two and no condition twice. The nearest is the first.
    pub limbs: Vec<ReachedLimb>,
}

/// A limb that an explosion reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReachedLimb {
    /// Its [kind](f4_forms::body::BodyPartNumbers::kind).
    pub limb: u8,
    /// Its condition.
    pub condition: Link<ActorValue>,
    /// How far away it is.
    pub distance: f32,
}

/// A part of somebody's body near an explosion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchedLimb {
    /// Its [layer] of collision.
    pub layer: u32,
    /// Whether nothing collides with it.
    pub is_off: bool,
    /// The [kind](f4_forms::body::BodyPartNumbers::kind) of the limb that it belongs to.
    pub limb: Option<u8>,
    /// The condition of that limb.
    pub condition: Option<Link<ActorValue>>,
    /// How far away it is.
    pub distance: f32,
}

impl TouchedLimb {
    /// The limb that is reached, if it is one that can be damaged.
    fn reached(self) -> Option<ReachedLimb> {
        let is_limb = matches!(self.layer, layer::LIMBS | layer::DEAD_LIMBS | layer::LOOSE_LIMBS) && !self.is_off;
        let (limb, condition) = self.limb.zip(self.condition).filter(|_| is_limb)?;
        Some(ReachedLimb { limb, condition, distance: self.distance })
    }
}

impl Target {
    /// Notes a limb, if it is among the two nearest.
    fn add_limb(&mut self, limb: ReachedLimb) {
        /// How many limbs one explosion can damage.
        const MOST: usize = 2;

        if let Some(known) = self.limbs.iter_mut().find(|known| known.condition == limb.condition) {
            // The original leaves it at its place, even if it is the nearest now.
            if limb.distance < known.distance {
                *known = limb;
            }
            return;
        }
        if self.limbs.len() >= MOST {
            if self.limbs.last().is_none_or(|last| last.distance <= limb.distance) {
                return;
            }
            self.limbs.pop();
        }
        let place = self.limbs.iter().position(|known| known.distance >= limb.distance).unwrap_or(self.limbs.len());
        self.limbs.insert(place, limb);
    }
}

impl Explosion {
    /// The limbs of somebody that it reached, if it reached them.
    pub fn limbs_of(&self, who: ReferenceKey) -> Option<&[ReachedLimb]> {
        self.targets.iter().rfind(|target| target.key == who).map(|target| &*target.limbs)
    }

    /// Notes that it reaches something, or that it reaches it nearer than it did.
    fn add_target(&mut self, key: ReferenceKey, is_movable: bool, distance_squared: f32) -> usize {
        if let Some(index) = self.targets.iter().position(|target| target.key == key) {
            let known = &mut self.targets[index];
            known.is_movable |= is_movable;
            if distance_squared < known.distance_squared {
                known.distance_squared = distance_squared;
            }
            return index;
        }
        self.targets.push(Target { key, is_movable, has_limbs: false, distance_squared, limbs: Vec::new() });
        self.targets.len() - 1
    }

    /// Looks for everything within its reach. The player is always among the targets, as they may see it.
    pub(super) fn find_targets(&mut self, moment: &mut Moment<'_>) {
        let (player, place) = moment.surroundings.player();
        let owner = self.owner.filter(|owner| owner.is_person).map(|owner| owner.key);
        let of_player = self.add_target(player, true, place.distance_squared(self.place));
        self.touched = moment.surroundings.touch(self.place, self.outer_radius);
        for index in 0..self.touched.len() {
            let touched = self.touched[index];
            let Some(key) = touched.thing.key() else { continue };
            let is_person = matches!(touched.thing, Thing::Person(_));
            if is_person && moment.surroundings.is_spared(key, owner) {
                continue;
            }
            let target = if key == player {
                of_player
            } else if is_person && Some(key) == owner {
                continue;
            } else {
                let is_movable = touched.is_movable && !touched.is_trigger;
                self.add_target(key, is_movable, touched.place.distance_squared(self.place))
            };
            if is_person && !self.targets[target].has_limbs && self.damage(moment) > 0.0 {
                let limbs = moment.surroundings.touch_limbs(key, self.place, self.outer_radius);
                limbs.into_iter().filter_map(TouchedLimb::reached).for_each(|limb| self.targets[target].add_limb(limb));
                self.targets[target].has_limbs = true;
            }
        }
        self.state |= State::LOOKED;
    }

    /// Hurts all that it reaches, the last one that it found first.
    pub(super) fn hurt(&mut self, moment: &mut Moment<'_>) {
        self.state |= State::HURT;
        let mut damaged_bodies = Vec::new();
        for index in (0..self.targets.len()).rev() {
            let Target { key, distance_squared, .. } = self.targets[index];
            if moment.surroundings.is_gone(key) {
                continue;
            }
            // Something that it touches nowhere is as far away as its place.
            let distance = if distance_squared == f32::MAX {
                moment.surroundings.place(key).distance(self.place)
            } else {
                distance_squared.sqrt()
            };
            let power = self.power(distance);
            let is_player = key == moment.surroundings.player().0;
            if is_player {
                self.change_image(distance, moment.events);
            }
            if power <= 0.0 {
                continue;
            }
            moment.events.push(Event::Hit(key));
            let is_person = is_player || self.touched.iter().any(|touched| touched.thing == Thing::Person(key));
            if is_person {
                self.hurt_person(key, is_player, power, moment);
            } else {
                self.damage_thing(key, power, &mut damaged_bodies, moment);
            }
        }
    }

    /// Changes the whole picture for the player.
    fn change_image(&self, distance: f32, events: &mut Vec<Event>) {
        use f4_core::formulas::explosions::Falloff;

        let Some(modifier) = self.design.image_modifier else { return };
        let strength = if self.image_radius > 0.0 {
            Falloff { inner_radius: 0.0, outer_radius: self.image_radius }.power(distance)
        } else {
            1.0
        };
        if strength > 0.0 {
            events.push(Event::ChangedImage { modifier, strength });
        }
    }

    fn can_reach(&self, who: ReferenceKey, moment: &Moment<'_>) -> bool {
        self.design.is(Record::THROUGH_WALLS) || self.is_in_sight(who, moment)
    }

    fn hurt_person(&mut self, who: ReferenceKey, is_player: bool, power: f32, moment: &mut Moment<'_>) {
        if !self.can_reach(who, moment) {
            return;
        }
        // Magic that harms nobody only brings its effect.
        let taken = if self.state.contains(State::IS_HARMLESS) {
            0.0
        } else {
            let damage = self.damage(moment);
            moment.surroundings.hurt(self, who, &self.blast(damage, power))
        };
        if let Some(magic) = self.design.enchantment {
            moment.events.push(Event::Enchanted { who, magic });
        }
        let person = moment.surroundings.person(who);
        if person.is_dead || person.stands_firm {
            return;
        }
        let falls = match self.design.knockdown() {
            KnocksDown::Nobody => false,
            KnocksDown::Everybody => true,
            KnocksDown::ByChance => {
                let taken = whole(taken);
                moment.rules.knockdown.happens(taken, person.health, person.full_health, moment.random)
            }
            KnocksDown::Others => !is_player,
        };
        if falls && power > moment.rules.explosions.least_knockdown_power {
            moment.events.push(Event::KnockedDown(who));
        }
    }

    fn damage_thing(&mut self, what: ReferenceKey, power: f32, damaged: &mut Vec<BodyKey>, moment: &mut Moment<'_>) {
        let damage = self.damage(moment) * power;
        if damage > 0.0 && moment.surroundings.is_breakable(what) && self.can_reach(what, moment) {
            moment.events.push(Event::Damaged { what, damage });
        }
        // Who keeps the health of the pieces knows whether there are any.
        for touched in &self.touched {
            if touched.thing.key() == Some(what) && !damaged.contains(&touched.body) {
                moment.events.push(Event::DamagedPiece { what, body: touched.body, damage });
                damaged.push(touched.body);
            }
        }
    }
}

/// Cuts off what is behind the point. What does not fit becomes the lowest number, as in the original.
fn whole(number: f32) -> i32 {
    if number.abs() < 2_147_483_648.0 { number as i32 } else { i32::MIN }
}
