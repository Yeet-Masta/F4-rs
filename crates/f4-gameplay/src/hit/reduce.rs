//! What armor, values and blocking hold off of a hit.

use f4_ai::values::Known;
use f4_core::formulas::damage::BlockedWith;

use super::{Bout, Fighters, Hit, Marks, Side, Target, Trait, Vats, is_blow, places, strength::bare_damage};

/// What values of somebody are the most that count, in percent.
const MOST_PERCENT: f32 = 100.0;

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// Weakens a hit by all that protects the target.
    pub(super) fn reduce(&mut self, hit: &mut Hit<'a>, can_be_blocked: bool) {
        let Some(target) = self.target.filter(|target| target.is_processed) else { return };
        if target.is_player && target.is_bleeding_out {
            hit.health *= self.rules.others.bleedout_factor;
        }
        hit.total = hit.health;
        self.hold_off_physical(hit);
        self.hold_off_weapon(hit);
        if can_be_blocked && !hit.is_estimate() {
            self.block(hit, target);
        }
        let is_blow = is_blow(hit.weapon);
        if hit.health > 0.0 && is_blow {
            let reflected = self.fighters.value(Side::Target, Known::ReflectDamage.link());
            let reflected = if reflected > MOST_PERCENT { MOST_PERCENT } else { reflected } * 0.01;
            let reflected = self.ask(places::REFLECTED, Side::Aggressor, hit, reflected);
            if reflected > 0.0 {
                hit.reflected = reflected * hit.health;
            }
        }
        if target.is_player && !hit.is_estimate() {
            self.protect_by_vats(hit);
        }
        let is_harmless = self.aggressor.is_some_and(|aggressor| aggressor.is_harmless);
        if target.is_invulnerable && !hit.is_estimate() || is_blow && is_harmless {
            hit.take_damage_away();
        }
    }

    /// Armor and the value against bullets, blades and blows.
    fn hold_off_physical(&mut self, hit: &mut Hit<'a>) {
        let physical = hit.physical;
        if physical > 0.0 {
            let value = super::PHYSICAL.link();
            let mut rating = self.fighters.value(Side::Target, value);
            if hit.weapon.is_some() {
                rating = self.ask(places::ARMOR, Side::Aggressor, hit, rating);
            }
            hit.physical = self.part_let_through(value, physical, rating) * physical;
            hit.physical_held_off = physical - hit.physical;
            hit.health -= hit.physical_held_off;
        }
    }

    /// The value that protects from this weapon, in percent.
    fn hold_off_weapon(&self, hit: &mut Hit<'a>) {
        let Some(value) = hit.weapon.and_then(|weapon| weapon.stats.resistance) else { return };
        let percent = self.fighters.value(Side::Target, value);
        let held_off = if percent < MOST_PERCENT { percent } else { MOST_PERCENT } * 0.01;
        if held_off > 0.0 && held_off <= 1.0 {
            hit.health *= 1.0 - held_off;
        }
    }

    /// Lets the target block the hit. Who staggers cannot.
    fn block(&mut self, hit: &mut Hit<'a>, target: &Target<'a>) {
        let is_blocking = target.is_blocking && !target.cannot_block;
        let is_from_bow = self.is_by_player()
            && hit.weapon.is_some_and(|weapon| weapon.stats.kind == Some(f4_forms::equipment::WeaponKind::Bow));
        let is_faced = if hit.source.is_none() && is_from_bow {
            self.fighters.is_faced()
        } else {
            (hit.source.is_some() || self.aggressor.is_some()) && self.fighters.faces_danger()
        };
        if !is_blocking || !(hit.is(Marks::MET_SHIELD) || is_faced) || hit.stagger != 0 {
            return;
        }
        hit.marks |= Marks::BLOCKED;
        let has_weapon = target.shield.is_none() && target.has_weapon;
        let has_bare_hands = target.shield.is_none() && !target.has_weapon;
        let is_with_weapon = has_weapon && target.is_weapon_drawn;
        hit.part_blocked = if has_bare_hands && (!is_blow(hit.weapon) || hit.source.is_some()) {
            0.0
        } else {
            self.part_blocked(hit, target, is_with_weapon || has_bare_hands)
        };
        hit.part_blocked = self.ask(places::PART_BLOCKED, Side::Target, hit, hit.part_blocked);
        let most = self.rules.others.most_blocked * 0.01;
        if hit.part_blocked >= most {
            hit.part_blocked = most;
        }
        if hit.part_blocked > 0.0 {
            let part_left = 1.0 - hit.part_blocked;
            hit.health *= part_left;
            hit.limb_damage *= part_left;
        }
        hit.marks.set(Marks::BLOCKED_WITH_WEAPON, is_with_weapon);
        if !has_bare_hands {
            // What armor held off gets less too, and not by as much as is left but by as much as is blocked.
            let held_off = hit.physical_held_off - (1.0 - hit.part_blocked) * hit.physical_held_off;
            hit.physical_held_off = if held_off < 0.0 || hit.part_blocked >= 1.0 { 0.0 } else { held_off };
        }
    }

    /// The part of the damage that a shield, a weapon or fists hold off.
    fn part_blocked(&self, hit: &Hit<'a>, target: &Target<'a>, is_without_shield: bool) -> f32 {
        // Without a shield, the original takes the damage of the weapon that hits, and not of the one that
        // blocks, and without its parts.
        let rating = target.shield.map_or_else(
            || hit.weapon.map_or(0.0, |weapon| bare_damage(&weapon.form.data.stats, hit.ammo)),
            |shield| f32::from(shield.rating),
        );
        let skill = self.fighters.value(Side::Target, Trait::Block.link());
        let perks = self.fighters.value(Side::Target, Trait::ShieldPerks.link());
        let with = if is_without_shield { BlockedWith::WeaponOrHands } else { BlockedWith::Shield { perks } };
        self.rules.blocking.part_blocked(with, rating, skill, hit.is(Marks::POWER_ATTACK))
    }

    /// While the player uses V.A.T.S., they take less.
    fn protect_by_vats(&self, hit: &mut Hit<'a>) {
        let factor = match self.vats {
            Vats::Off => 1.0,
            Vats::Choosing => self.rules.others.vats_menu_factor,
            Vats::Running => self.rules.others.vats_factor,
        };
        // The physical part is left as it is.
        hit.health *= factor;
        hit.total *= factor;
        hit.limb_damage *= factor;
        hit.physical_held_off *= factor;
        hit.kinds_held_off *= factor;
    }
}
