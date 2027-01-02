//! What perks, surprise and crippled arms make of an attack.

use f4_forms::{Link, combat::DamageType};

use super::{Bout, Command, Fighters, Hit, Marks, PerkQuestion, Side, Target, Trait, is_gun, places};

/// The bit of weapons whose critical effect only comes if the hit kills.
const CRITICAL_ON_DEATH: u32 = 1 << 8;

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// Decides whether the hit is critical, and gives how much more damage it then does. Chance decides unless it is
    /// only predicted. `always` is for shots that are critical anyway.
    pub(super) fn critical_damage(&mut self, hit: &mut Hit<'a>, command: Option<&Command>, always: bool) -> f32 {
        let is_blow_with_gun = hit.is(Marks::MELEE) && is_gun(hit.weapon);
        let mut is_critical = false;
        if !hit.is(Marks::NO_CHANCE | Marks::ESTIMATE | Marks::PREDICTED) {
            let mut chance = self.critical_chance();
            chance = self.ask(places::CRITICAL_CHANCE, Side::Aggressor, hit, chance);
            chance = self.ask(places::ENEMY_CRITICAL_CHANCE, Side::Target, hit, chance);
            if is_blow_with_gun {
                chance = self.ask(places::BLOW_CRITICAL_CHANCE, Side::Aggressor, hit, chance);
            }
            is_critical = chance * 0.01 >= self.random.unit() || always;
        }
        if !is_critical && !command.is_some_and(|command| command.is_critical) {
            return 0.0;
        }
        hit.marks |= Marks::CRITICAL;
        let Some(weapon) = hit.weapon else { return 0.0 };
        hit.critical_factor = self.ask(places::CRITICAL_DAMAGE, Side::Aggressor, hit, weapon.critical_factor);
        if !is_blow_with_gun {
            hit.marks.set(Marks::CRITICAL_ON_DEATH, weapon.stats.flags & CRITICAL_ON_DEATH != 0);
            hit.critical_effect = weapon.critical_effect;
        }
        (hit.critical_factor - 1.0) * hit.health
    }

    /// Adds the special kinds of damage of the weapon. `factor` is for all of them.
    pub(super) fn add_kinds(&mut self, hit: &mut Hit<'a>, factor: f32) {
        let Some(weapon) = hit.weapon else { return };
        for &(kind, amount) in weapon.damage_types.iter().filter(|(_, amount)| *amount != 0) {
            self.add_kind(hit, kind, amount as f32 * factor);
        }
    }

    fn add_kind(&mut self, hit: &mut Hit<'a>, link: Link<DamageType>, damage: f32) {
        let Some(kind) = self.forms.get(link) else { return };
        if self.target.is_some() && self.fighters.is_immune(link) {
            return;
        }
        let mut left = damage;
        if let Some(resistance) = kind.data.resistance {
            if self.target.is_some() {
                let strength = self.fighters.value(Side::Target, resistance);
                left *= self.part_let_through(resistance, damage, strength);
            }
            hit.kinds_held_off += damage - left;
            if damage > 0.0 {
                hit.kinds.push((link, damage));
            }
        }
        let about =
            |place, whose| PerkQuestion { place, whose, knows_other: true, weapon: hit.weapon, kind: Some(link) };
        left = self.ask_about(about(places::KIND, Side::Aggressor), left);
        left = self.ask_about(about(places::INCOMING_KIND, Side::Target), left);
        if hit.is(Marks::RICOCHET) {
            left = self.ask(places::RICOCHET, Side::Target, hit, left);
        }
        if left > 0.0 {
            hit.health += left;
            if kind.data.resistance == Some(super::PHYSICAL.link()) {
                hit.physical += left;
            }
            if let Some(spell) = kind.data.spell.filter(|_| !hit.is(Marks::PREDICTED | Marks::ESTIMATE)) {
                self.fighters.cast(spell);
            }
        }
    }

    /// Changes the damage by what perks say, by surprise, and by all that is the same for the whole attack. Nobody who
    /// is invulnerable takes more or less.
    pub(super) fn adjust(&mut self, hit: &mut Hit<'a>, command: Option<&Command>) {
        if self.target.is_some_and(|target| target.is_invulnerable) && !hit.is_estimate() {
            return;
        }
        if !(hit.is(Marks::MELEE) && is_gun(hit.weapon)) {
            self.ask_for_both(hit, places::ATTACK, Side::Aggressor);
        }
        if self.target.is_some() {
            self.ask_for_both(hit, places::INCOMING, Side::Target);
            if hit.is(Marks::RICOCHET) {
                self.ask_for_both(hit, places::RICOCHET, Side::Aggressor);
            }
        }
        if self.is_surprise(hit, command) {
            let factor = hit.weapon.map_or(1.0, |weapon| self.rules.strength.sneaking.of(weapon.stats.kind));
            hit.sneak_factor = self.ask(places::SNEAK_ATTACK, Side::Aggressor, hit, factor);
            hit.multiply(hit.sneak_factor);
            if hit.sneak_factor > 1.0 {
                hit.marks |= Marks::SNEAK_ATTACK;
            }
        }
        let is_in_kill_move = self.target.is_some_and(|target| target.is_in_kill_move) && !hit.is_estimate();
        let mut factor = if is_in_kill_move { self.rules.others.kill_move_factor } else { 1.0 };
        if let Some(aggressor) = self.aggressor {
            factor *= self.fighters.value(Side::Aggressor, Trait::AttackDamageFactor.link());
            if hit.is(Marks::MELEE) {
                factor *= self.rules.strength.body.crippled_factor(aggressor.crippled_arms);
            }
        }
        if let Some(command) = command {
            factor *= command.damage_factor;
        }
        hit.multiply(factor * hit.bonus_factor);
    }

    /// Asks the same perks about all of the damage, and about the physical part of it.
    fn ask_for_both(&mut self, hit: &mut Hit<'a>, place: f4_ai::perks::Place, whose: Side) {
        hit.health = self.ask(place, whose, hit, hit.health);
        hit.physical = self.ask(place, whose, hit, hit.physical);
    }

    /// Whether the player sneaks up on somebody who does not expect it.
    fn is_surprise(&mut self, hit: &Hit<'a>, command: Option<&Command>) -> bool {
        let (Some(aggressor), Some(target)) = (self.aggressor, self.target) else { return false };
        if hit.is(Marks::NO_CHANCE | Marks::ESTIMATE | Marks::EXPLOSION)
            || !aggressor.is_player
            || target.is_dead
            || !aggressor.is_sneaking
        {
            return false;
        }
        let fights = self.fights_aggressor(target);
        let group = target.awareness.group.unwrap_or_default();
        let may_be_surprised = group.has_targets
            || !fights
            || target.awareness.group.is_some() && !group.has_seen_any && self.fighters.sees_aggressor(false) <= 0;
        may_be_surprised
            && (group.has_targets && fights && !shoots(hit)
                || command.is_some_and(|command| command.is_surprise)
                || self.fighters.sees_aggressor(true) <= 0)
    }

    /// Whether the target has been fighting the aggressor for a while.
    fn fights_aggressor(&self, target: &Target<'_>) -> bool {
        target.awareness.seconds_in_fight.is_some_and(|seconds| seconds >= self.rules.others.surprise_seconds)
    }
}

/// Whether the weapon hits from far away.
fn shoots(hit: &Hit<'_>) -> bool {
    use f4_forms::equipment::WeaponKind::{Bow, Gun, Staff};
    hit.weapon.is_some_and(|weapon| matches!(weapon.stats.kind, Some(Bow | Staff | Gun)))
}
