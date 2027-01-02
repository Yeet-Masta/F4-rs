//! How good weapons are: how fast they shoot, how far they reach, and how much they hurt in a second.

use f4_core::{formulas::combat::Reach, settings::settings};
use f4_forms::{
    Forms, Link,
    combat::CombatChoices,
    equipment::{Ammo, Weapon, WeaponKind},
    instance::MadeWeapon,
    projectile::Projectile,
};

use super::{Object, Rules, Wielder, magic::Vessel};
use crate::combat::formulas::Range;

/// The flag of a weapon that is there only for as long as a spell lasts.
const IS_BOUND: u32 = 1 << 13;
/// The flag of a weapon for which each shot is loaded by itself.
const LOADS_EACH_SHOT: u32 = 1 << 3;

settings! {
    /// How good things are for a fight.
    pub struct Rating {
        /// From this range on, a weapon is one for a fight at a distance.
        ranged_distance: f32 = Game("fCombatRangedDistance", 1024.0),
        /// By how much such a weapon is better.
        ranged_factor: f32 = Game("fCombatInventoryRangedScoreMult", 2.0),
        /// How much worse a weapon is in the second hand.
        second_hand_penalty: f32 = Game("fCombatInventoryDualWieldScorePenalty", 0.01),
        /// Which part of the damage is left of fists for those who could hold a weapon.
        unarmed_factor: f32 = Game("fDamageUnarmedPenalty", 0.2),
        /// How much better weapons out of nothing are, so that they are always used.
        bound_bonus: f32 = Game("fCombatBoundWeaponDPSBonus", 100_000.0),
    }

    /// How fast weapons attack.
    pub struct AttackRates {
        /// The fewest attacks in a second.
        least: f32 = Game("fCombatAttacksPerSecondMin", 0.001),
        /// Seconds that people need beyond the weapon's own pause between two shots.
        shot_time: f32 = Game("fCombatRangedGunShotTime", 0.1),
        /// How many blows one animation has for weapons that keep striking.
        blows_per_animation: f32 = Game("fDispMeleeRoFHitsPerFile", 5.0),
        /// How many shots one animation has for weapons that keep shooting.
        shots_per_animation: f32 = Game("fDispRoFShotsPerFile", 20.0),
    }

    /// How far things can be used in a fight.
    pub struct UseRanges {
        /// The range of magic that reaches whatever one aims at.
        most: f32 = Game("fCombatMaximumRange", 6400.0),
        /// The greatest range of a shot.
        most_for_shots: f32 = Game("fCombatMaximumProjectileRange", 6400.0),
        /// Which part of its range people use of a shot.
        part: f32 = Game("fCombatProjectileMaxRangeMult", 0.9),
        /// The same for what is thrown in a curve.
        part_for_grenades: f32 = Game("fCombatProjectileGrenadeMaxRangeMult", 1.0),
        /// The least range of weapons for a fight at a distance.
        least_for_shots: f32 = Game("fCombatRangedMinimumRange", 256.0),
        /// How much there is at least between the least and the greatest distance.
        span: f32 = Game("fCombatRangeSize", 256.0),
    }
}

/// How fast something falls in the world, in units for each second and second.
const GRAVITY: f32 = 686.378_66;

/// Whether a weapon is for striking, and not for shooting or throwing.
fn strikes(kind: Option<WeaponKind>) -> bool {
    !matches!(
        kind,
        Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine)
    )
}

fn has(weapon: &MadeWeapon<'_>, flag: u32) -> bool {
    weapon.stats.flags & flag != 0
}

impl AttackRates {
    /// How often somebody attacks with a weapon in a second, if loading it is counted in.
    pub fn attacks(&self, weapon: &MadeWeapon<'_>) -> f32 {
        let stats = &weapon.stats;
        let first = stats.attack_seconds / stats.speed;
        let (attacks, seconds) = if matches!(stats.kind, Some(WeaponKind::Bow | WeaponKind::Gun)) {
            let shots = if has(weapon, LOADS_EACH_SHOT) { 1 } else { stats.capacity };
            (shots.max(1).into(), self.magazine_seconds(weapon, first, shots) + reload_seconds(weapon, shots))
        } else if strikes(stats.kind) && has(weapon, Weapon::IS_AUTOMATIC) {
            (1.0, first / self.blows_per_animation)
        } else {
            (1.0, first)
        };
        let attacks = if seconds > 0.0 { attacks / seconds } else { 0.0 };
        if attacks > self.least { attacks } else { self.least }
    }

    /// How long somebody shoots with a gun until all its `shots` are gone.
    fn magazine_seconds(&self, weapon: &MadeWeapon<'_>, first: f32, shots: u16) -> f32 {
        let stats = &weapon.stats;
        if has(weapon, Weapon::IS_AUTOMATIC) {
            return first * (f32::from(shots.max(1)) / self.shots_per_animation);
        }
        if has(weapon, Weapon::HAS_BOLT) {
            return (weapon.shooting.map_or(0.0, |shooting| shooting.bolt_seconds) / stats.speed
                + stats.attack_seconds)
                * f32::from(shots);
        }
        let delay = stats.attack_delay / stats.speed;
        let shot = weapon.shooting.map_or(0.0, |shooting| shooting.shot_seconds) / stats.speed;
        let pause = if delay > shot { delay } else { shot } + self.shot_time;
        let pause = if pause >= first { first } else { pause };
        match shots.checked_sub(1) {
            Some(others) => f32::from(others) * pause + first,
            None => pause,
        }
    }

    /// How many shots a weapon fires in a second while nobody has to load it. Some weapons are loaded after each one.
    pub fn shots(&self, weapon: &MadeWeapon<'_>) -> f32 {
        let stats = &weapon.stats;
        let (shots, seconds) = if has(weapon, Weapon::HAS_BOLT) {
            let bolt = weapon.shooting.map_or(0.0, |shooting| shooting.bolt_seconds);
            (1.0, bolt / stats.speed + stats.attack_seconds)
        } else if stats.capacity == 1 || has(weapon, LOADS_EACH_SHOT) {
            (1.0, weapon.shooting.map_or(0.0, |shooting| shooting.reload_seconds) / stats.reload_speed)
        } else if has(weapon, Weapon::IS_AUTOMATIC) {
            let shots = if strikes(stats.kind) { self.blows_per_animation } else { self.shots_per_animation };
            (shots, stats.attack_seconds / stats.speed)
        } else {
            (1.0, stats.attack_delay / stats.speed)
        };
        if seconds > 0.0 { shots / seconds } else { 0.0 }
    }
}

fn reload_seconds(weapon: &MadeWeapon<'_>, shots: u16) -> f32 {
    if shots == 0 {
        return 0.0;
    }
    weapon.shooting.map_or(0.0, |shooting| shooting.reload_seconds) / weapon.stats.reload_speed
}

/// What a weapon shoots, with these bullets or none.
pub fn projectile<'a>(weapon: &MadeWeapon<'_>, ammo: Option<Link<Ammo>>, forms: &'a Forms) -> Option<&'a Projectile> {
    let existing = |link: Option<Link<Projectile>>| link.and_then(|link| forms.get(link));
    let own = existing(weapon.shooting.and_then(|shooting| shooting.projectile));
    let projectile = own.or_else(|| existing(forms.get(ammo?)?.data.projectile));
    projectile.map(|projectile| &projectile.data)
}

/// What magic does to reach its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpellReach {
    /// It works on whoever casts it, or needs a touch.
    Own,
    /// It flies.
    Flies(Option<Link<Projectile>>),
    /// It works on whatever one aims at.
    Aimed,
}

impl UseRanges {
    /// How near and how far away the target can be for a weapon with these bullets. Nothing stands for its usual ones.
    ///
    /// A staff has the range of its magic, which [`of_spell`](Self::of_spell) gives.
    pub fn of_weapon(
        &self,
        weapon: &MadeWeapon<'_>,
        ammo: Option<Link<Ammo>>,
        scale: f32,
        rules: &Rules,
        forms: &Forms,
    ) -> Range {
        let stats = &weapon.stats;
        if strikes(stats.kind) {
            return self.near(rules.arms.distance(stats.reach) * scale);
        }
        if stats.kind == Some(WeaponKind::Staff) {
            return self.near(0.0);
        }
        // Somebody who shoots as well farther away than the weapon should, does so.
        let limit = if stats.out_of_range_factor > 0.0 { 0.0 } else { stats.range[1] };
        let Some(projectile) = projectile(weapon, ammo.or(stats.ammo), forms) else { return self.near(limit) };
        let speed = if stats.kind == Some(WeaponKind::Bow) { rules.bow.speed_from_bow(stats.speed) } else { 1.0 };
        self.of_shot(projectile, speed * projectile.speed, limit, rules, forms)
    }

    /// How far somebody of a `scale` reaches with something in their hands that is no weapon.
    pub fn of_arm(&self, scale: f32, arms: &Reach) -> Range {
        self.near(scale * arms.distance(1.0))
    }

    /// How near and how far away the target of magic can be.
    pub fn of_spell(&self, reach: SpellReach, rules: &Rules, forms: &Forms) -> Range {
        match reach {
            SpellReach::Own => self.near(0.0),
            SpellReach::Aimed => self.near(self.most),
            SpellReach::Flies(projectile) => match projectile.and_then(|projectile| forms.get(projectile)) {
                // Its own speed counts.
                Some(projectile) => self.of_shot(&projectile.data, 0.0, 0.0, rules, forms),
                None => self.near(0.0),
            },
        }
    }

    fn near(&self, max: f32) -> Range {
        self.spread(Range { min: 0.0, max })
    }

    /// Both distances for something that flies, or has the range `limit` if that is not 0.
    fn of_shot(&self, shot: &Projectile, speed: f32, limit: f32, rules: &Rules, forms: &Forms) -> Range {
        let flight = flight_range(shot, speed);
        let range = if limit > 0.0 && limit < flight { limit } else { flight };
        let is_grenade = shot.flags & Projectile::MOTION == Projectile::GRENADE;
        let range = range * if is_grenade { self.part_for_grenades } else { self.part };
        let max = if range < self.most_for_shots { range } else { self.most_for_shots };
        let min = if max > rules.rating.ranged_distance { self.least_for_shots.max(0.0) } else { 0.0 };
        // Nobody wants to be hurt by their own explosion. Some records have one, but not the flag for it.
        let explosion = shot.explosion.filter(|_| shot.flags & Projectile::EXPLODES != 0);
        let min = match explosion.and_then(|explosion| forms.get(explosion)) {
            Some(explosion) => min.max(explosion.data.outer_radius).min(max),
            None => min,
        };
        self.spread(Range { min, max })
    }

    /// Leaves enough between both distances.
    fn spread(&self, range: Range) -> Range {
        let latest = range.max - self.span;
        let latest = if latest > 0.0 { latest } else { 0.0 };
        Range { min: if range.min >= latest { latest } else { range.min }, ..range }
    }
}

/// How far something flies with a speed, or with its own if that is 0.
fn flight_range(shot: &Projectile, speed: f32) -> f32 {
    let moves_straight =
        shot.flags & Projectile::HITS_AT_ONCE != 0 || shot.flags & Projectile::MOTION == Projectile::FLAMES;
    let gravity = if shot.flags & Projectile::GRENADE != 0 { 1.0 } else { shot.gravity };
    if moves_straight || gravity <= 0.0 {
        return shot.range;
    }
    let speed = if speed == 0.0 { shot.speed } else { speed };
    // This is where it comes down that was thrown upwards at half a right angle.
    speed * speed / (gravity * GRAVITY)
}

impl Rating {
    /// How much a weapon hurts in a second, for somebody who likes what their `style` says.
    ///
    /// `damage` is that of one attack.
    pub fn of_weapon(
        &self,
        weapon: &MadeWeapon<'_>,
        damage: f32,
        attacks: f32,
        can_hold_weapons: bool,
        style: &CombatChoices,
    ) -> f32 {
        if weapon.form.data.stats.flags & Weapon::NOT_IN_NORMAL_COMBAT != 0 {
            return 0.0;
        }
        let kind = weapon.stats.kind;
        let is_unarmed = kind == Some(WeaponKind::HandToHand);
        let mut score = attacks * damage;
        if is_unarmed && can_hold_weapons {
            score *= self.unarmed_factor;
        }
        score *= match kind {
            Some(WeaponKind::HandToHand) => style.unarmed,
            Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade) => style.ranged,
            _ => style.melee,
        };
        if weapon.form.data.stats.flags & IS_BOUND != 0 { score + self.bound_bonus } else { score }
    }
}

/// How good a weapon to strike with is for somebody now.
pub(super) fn melee_score(object: Object, wielder: &impl Wielder, rules: &Rules) -> f32 {
    weapon_score(object, None, wielder, rules)
}

/// How good a weapon that shoots or is thrown is for somebody now.
pub(super) fn gun_score(
    object: Object,
    ammo: Option<Link<Ammo>>,
    range: f32,
    wielder: &impl Wielder,
    rules: &Rules,
) -> f32 {
    let score = weapon_score(object, ammo, wielder, rules);
    if range > rules.rating.ranged_distance { score * rules.rating.ranged_factor } else { score }
}

fn weapon_score(object: Object, ammo: Option<Link<Ammo>>, wielder: &impl Wielder, rules: &Rules) -> f32 {
    let Some(weapon) = wielder.weapon(object) else { return 0.0 };
    let attacks = rules.rates.attacks(&weapon);
    let damage = wielder.predicted_damage(object, ammo);
    rules.rating.of_weapon(&weapon, damage, attacks, wielder.can_hold_weapons(), &wielder.style())
}

/// What the worth of magic is multiplied by.
pub(super) fn spell_factor(vessel: Vessel, range: f32, style: &CombatChoices, rating: &Rating) -> f32 {
    let factor = match vessel {
        Vessel::Spell => style.magic,
        Vessel::Staff => style.staff,
        Vessel::Potion | Vessel::Scroll => 1.0,
    };
    if range > rating.ranged_distance { factor * rating.ranged_factor } else { factor }
}
