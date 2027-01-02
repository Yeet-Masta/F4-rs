//! Which limb a hit meets, and what the limb loses.

use f4_ai::values::Known;
use f4_core::settings::settings;
use f4_forms::{Link, actor_value::ActorValue, body::BodyPart};
use glam::Vec3;

use super::{Bout, Command, Fighters, Hit, Marks, Side, Touch, make::Meeting, places};

/// The trunk, which is hit if nothing says otherwise.
const TORSO: u8 = 0;

settings! {
    /// How armor and other protection weaken what a limb takes. What counts is the ratio of damage to protection.
    pub struct LimbResistance {
        /// Factor for the protection.
        resistance_factor: f32 = Game("fLimbArmorFactor", 1.0),
        /// Added to the protection.
        resistance_base: f32 = Game("fLimbArmorBase", 0.0),
        /// Factor for the damage.
        damage_factor: f32 = Game("fLimbDamageFactor", 0.25),
        /// Added to the damage.
        damage_base: f32 = Game("fLimbDamageBase", 0.0),
        /// Power to which the ratio is raised.
        exponent: f32 = Game("fLimbArmorDmgReductionExp", 0.5),
        /// The smallest part that is held off.
        least_held_off: f32 = Game("fLimbMinDamageReduction", 0.01),
        /// The largest part that is held off.
        most_held_off: f32 = Game("fLimbMaxDamageReduction", 0.85),
    }
}

impl LimbResistance {
    /// What is left of `damage` under this much protection.
    pub fn damage_left(&self, damage: f32, protection: f32) -> f32 {
        let protection = protection * self.resistance_factor + self.resistance_base;
        if protection > 0.0 {
            let ratio = (self.damage_factor * damage + self.damage_base) / protection;
            let part = ratio.powf(self.exponent);
            let (least, most) = (1.0 - self.most_held_off, 1.0 - self.least_held_off);
            // Below 0, there is no such power. The least part counts then, as in the original.
            let part = if part > most {
                most
            } else if part >= least {
                part
            } else {
                least
            };
            part * damage
        } else {
            damage
        }
    }
}

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// Finds out where the hit is and which limb it meets, and what that takes from the limb.
    pub(super) fn meet_limb(&mut self, hit: &mut Hit<'a>, command: Option<&Command>, shot: Option<&Meeting>) {
        let Some(target) = self.target else { return };
        if hit.is_estimate() {
            return;
        }
        let part = |limb: Option<u8>| target.body.and_then(|body| body.part(limb?));
        let mut met = None;
        let mut is_open = command.is_none() && shot.is_none();
        if let Some(command) = command {
            if let Some(limb) = command.limb.filter(|_| target.body.is_some()) {
                let counts_as_torso = hit.is(Marks::PREDICTED) && command.is_melee;
                met = part(Some(if counts_as_torso { TORSO } else { limb }));
                hit.limb = Some(met.map_or(TORSO, |part| part.numbers.kind));
            } else if command.is_melee && !hit.is(Marks::NO_CHANCE) {
                is_open = true;
            } else {
                hit.limb = Some(TORSO);
            }
        } else if let Some(Meeting { aimed_limb, touched: Some(touched), .. }) = shot {
            hit.limb = aimed_limb.or(touched.limb);
            met = part(hit.limb);
        }
        if !is_open {
            self.touch(hit, command, shot);
        } else if !hit.is(Marks::PREDICTED)
            && let Some(limb) = self.strike(hit)
        {
            met = part(limb).filter(|part| self.is_hit(part));
            hit.limb = met.map(|part| part.numbers.kind);
        }
        if let Some(part) = met {
            hit.limb = hit.limb.or(Some(part.numbers.kind));
            hit.limb_damage = self.limb_damage(hit, part);
        }
    }

    /// Throws the dice whether a blow that is near a limb hits it. It does unless the limb cannot be hit at all.
    fn is_hit(&mut self, part: &BodyPart) -> bool {
        let chance = u32::from(part.numbers.hit_chance);
        self.random.below(chance) < chance
    }

    /// Notes where a shot, or an attack in V.A.T.S., hits.
    fn touch(&self, hit: &mut Hit<'a>, command: Option<&Command>, shot: Option<&Meeting>) {
        let Some(target) = self.target else { return };
        let is_melee = command.is_some_and(|command| command.is_melee);
        if let Some(touched) = shot.and_then(|shot| shot.touched) {
            (hit.touch.place, hit.touch.body) = (touched.place, touched.body);
        } else if target.is_processed {
            if let Some((place, body)) = self.fighters.node_of_limb(hit.limb) {
                (hit.touch.place, hit.touch.body) = (place, body);
            } else if is_melee {
                hit.touch.place = target.place + Vec3::Z * (target.height * 0.5);
            }
        }
        let way = if let Some(shot) = shot {
            hit.touch.velocity = shot.direction;
            shot.direction
        } else if let Some(aggressor) = self.aggressor.filter(|_| is_melee) {
            target.place - aggressor.place
        } else {
            Vec3::ZERO
        };
        hit.touch.normal = f4_core::maths::direction(way);
    }

    /// Notes where a blow hits, and gives the limb that is nearest to it. Nothing if that cannot be known.
    fn strike(&mut self, hit: &mut Hit<'a>) -> Option<Option<u8>> {
        /// How far in front of the middle of the target a blow hits, in game units.
        const DEPTH: f32 = 32.0;

        self.aggressor?;
        let reach = self.fighters.reach()?;
        let normal = reach.swing.unwrap_or(reach.target - reach.aggressor);
        let in_front = || f4_core::maths::direction(reach.aggressor - reach.target) * DEPTH + reach.target;
        let place = reach.seen.map_or_else(in_front, |(place, _)| place);
        hit.touch = Touch { place, normal, ..hit.touch };
        Some(reach.seen.map_or(reach.nearest, |(_, limb)| limb))
    }

    /// What the hit takes from the condition of a limb.
    fn limb_damage(&mut self, hit: &Hit<'a>, part: &BodyPart) -> f32 {
        let rules = &self.rules.others;
        let is_player = self.target.is_some_and(|target| target.is_player);
        let armor = self.fighters.armor_over(part.numbers.actor_value);
        let left = |damage, value: Link<ActorValue>| {
            self.rules.limbs.damage_left(damage, self.fighters.value(Side::Target, value) + armor)
        };
        let mut damage = left(hit.physical, Known::DamageResistance.link());
        for &(kind, amount) in &hit.kinds {
            let resistance = self.forms.get(kind).and_then(|kind| kind.data.resistance);
            damage += resistance.map_or(amount, |value| left(amount, value));
        }
        let health = f32::from(part.numbers.health) * self.fighters.full_health() * 0.01;
        let part_lost = if health == 0.0 { 0.0 } else { limited(damage / health) };
        let mut lost = part_lost * 100.0;
        if is_player {
            lost *= rules.player_condition_factor;
        }
        lost = self.by_difficulty(lost);
        if hit.is(Marks::BASH) { self.ask(places::BASHED_LIMB, Side::Aggressor, hit, lost) } else { lost }
    }

    /// Lets the limb count that was hit: each has a factor for all damage.
    pub(super) fn count_limb(&self, hit: &mut Hit<'a>) {
        let Some(target) = self.target else { return };
        let Some(part) = target.body.and_then(|body| body.part(hit.limb?)) else { return };
        let mut factor = part.numbers.damage;
        if target.is_player {
            /// The head, which is no weak spot of the player.
            const HEAD: u8 = 1;
            if part.numbers.kind == HEAD {
                factor = 1.0;
            }
            factor *= self.rules.others.player_limb_factor;
        }
        hit.health *= factor;
        hit.limb_damage *= factor;
    }
}

/// A part from 0 to 1, or 0 for what is no number.
fn limited(part: f32) -> f32 {
    if part > 1.0 {
        1.0
    } else if part >= 0.0 {
        part
    } else {
        0.0
    }
}
