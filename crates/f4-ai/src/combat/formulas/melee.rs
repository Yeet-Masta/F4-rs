//! Blows, and how to block them.

use f4_core::settings::settings;
use f4_forms::combat::{CombatStyle, MeleeStyle};

use super::{Injuries, Temper, lean, mix, stretch};

settings! {
    /// How likely somebody attacks with a melee weapon.
    pub struct MeleeAttack {
        /// Chance for those who do not attack by nature.
        min_chance: f32 = Game("fCombatAttackChanceMin", 0.025),
        /// Chance for those who attack most.
        max_chance: f32 = Game("fCombatAttackChanceMax", 1.0),
        /// Factor while they block a blow that is on its way.
        blocking_swing_factor: f32 = Game("fCombatAttackChanceBlockingSwingMult", 0.0),
        /// Factor while they block, for those who protect themselves most.
        careful_blocking_factor: f32 = Game("fCombatAttackChanceBlockingMultMin", 0.2),
        /// Factor while they block, for those who do not protect themselves.
        careless_blocking_factor: f32 = Game("fCombatAttackChanceBlockingMultMax", 0.67),
        /// For how long the style's factor counts after they could do nothing.
        recovery_time: f32 = Game("fCombatAttackWhenIncapacitatedTimeLimit", 1.0),
        /// Factor for one crippled limb.
        one_injury_factor: f32 = Game("fCombatAttackChanceCrippledSingleMult", 0.25),
        /// Factor for several crippled limbs.
        several_injuries_factor: f32 = Game("fCombatAttackChanceCrippledMultipleMult", 0.125),
        /// Time after an attack until the chance is greatest.
        rest_time: f32 = Game("fCombatAttackChanceLastAttackBonusTime", 5.0),
        /// Factor for the chance after that time.
        rested_factor: f32 = Game("fCombatAttackChanceLastAttackBonus", 1.5),
        /// Chance to attack somebody else than the target for those who do not attack by nature.
        min_retarget_chance: f32 = Game("fCombatRetargetAttackChanceMin", 0.025),
        /// Chance to attack somebody else than the target for those who attack most.
        max_retarget_chance: f32 = Game("fCombatRetargetAttackChanceMax", 1.0),
        /// Chance for a special attack for styles with 0.
        min_special_chance: f32 = Game("fCombatSpecialAttackChanceMin", 0.0),
        /// Chance for a special attack for styles with 1.
        max_special_chance: f32 = Game("fCombatSpecialAttackChanceMax", 1.0),
    }
}

/// What the target does while somebody thinks about a blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeleeTarget {
    /// It can do nothing.
    Helpless,
    /// It is about to hit.
    Swinging,
    /// It uses magic.
    UsingMagic,
    /// None of these.
    Ready,
}

/// The state of somebody who thinks about a blow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attacker {
    /// Whether they block at the moment.
    pub is_blocking: bool,
    /// What they attack with.
    pub injuries: Injuries,
    /// Time since they could last do nothing. Nothing outside a fight.
    pub since_helpless: Option<f32>,
    /// Time since their last attack. Nothing outside a fight.
    pub since_attack: Option<f32>,
}

impl MeleeAttack {
    /// How likely they attack.
    pub fn chance(&self, temper: &Temper, style: &MeleeStyle, attacker: Attacker, target: MeleeTarget) -> f32 {
        let situation = match target {
            MeleeTarget::Helpless => style.attack_incapacitated.max(style.power_attack_incapacitated),
            MeleeTarget::Swinging if attacker.is_blocking => self.blocking_swing_factor,
            MeleeTarget::Ready if attacker.is_blocking => {
                mix(self.careless_blocking_factor, self.careful_blocking_factor, temper.defensive)
            }
            MeleeTarget::Swinging | MeleeTarget::UsingMagic | MeleeTarget::Ready => 1.0,
        };
        let is_recovering = attacker.since_helpless.is_some_and(|time| time < self.recovery_time);
        let recovery = if is_recovering { style.attack_when_incapacitated } else { 1.0 };
        mix(self.min_chance, self.max_chance, temper.boldness())
            * situation
            * recovery
            * self.injury_factor(attacker.injuries)
            * self.rest_factor(attacker.since_attack)
    }

    /// How likely they attack somebody else who is near. Only some styles do that.
    pub fn retarget_chance(&self, temper: &Temper, style: &CombatStyle, attacker: Attacker) -> f32 {
        /// The flag of styles that attack anybody who is near.
        const ATTACKS_ANYBODY: u32 = 1 << 4;

        if style.flags & ATTACKS_ANYBODY == 0 {
            return 0.0;
        }
        mix(self.min_retarget_chance, self.max_retarget_chance, temper.boldness())
            * self.injury_factor(attacker.injuries)
            * self.rest_factor(attacker.since_attack)
    }

    /// How likely they use a special attack.
    pub fn special_chance(&self, style: &MeleeStyle) -> f32 {
        mix(self.min_special_chance, self.max_special_chance, style.special_attack)
    }

    fn injury_factor(&self, injuries: Injuries) -> f32 {
        match injuries {
            Injuries::None => 1.0,
            Injuries::One => self.one_injury_factor,
            Injuries::Several => self.several_injuries_factor,
        }
    }

    fn rest_factor(&self, since_attack: Option<f32>) -> f32 {
        since_attack
            .map_or(1.0, |time| stretch(time.min(self.rest_time), [0.0, self.rest_time], [1.0, self.rested_factor]))
    }
}

/// How well a target protects itself from a certain blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// It can do nothing.
    Helpless,
    /// It blocks in the direction of the attacker.
    Blocking,
    /// Neither.
    Open,
}

/// How likely somebody chooses an attack that has this `chance` of its own.
pub fn choice_chance(style: &MeleeStyle, chance: f32, is_power_attack: bool, guard: Guard) -> f32 {
    let factor = match (guard, is_power_attack) {
        (Guard::Helpless, true) => style.power_attack_incapacitated,
        (Guard::Helpless, false) => style.attack_incapacitated,
        (Guard::Blocking, true) => style.power_attack_blocking,
        (Guard::Blocking, false) | (Guard::Open, _) => 1.0,
    };
    chance * factor
}

settings! {
    /// How somebody blocks blows.
    pub struct Blocking {
        /// Chance to block for those who do not protect themselves.
        min_chance: f32 = Game("fCombatBlockChanceMin", 0.0),
        /// Chance to block for those who protect themselves most.
        max_chance: f32 = Game("fCombatBlockChanceMax", 0.0),
        /// Factor for the chance without a shield.
        weapon_factor: f32 = Game("fCombatBlockChanceWeaponMult", 0.25),
        /// Chance to block an attack for those who do not protect themselves.
        min_attack_chance: f32 = Game("fCombatBlockAttackChanceMin", 0.0),
        /// Chance to block an attack for those who protect themselves most.
        max_attack_chance: f32 = Game("fCombatBlockAttackChanceMax", 1.0),
        /// Chance to block something dangerous for those who do not protect themselves.
        min_threat_chance: f32 = Game("fCombatBlockThreatChanceMin", 0.0),
        /// Chance to block something dangerous for those who protect themselves most.
        max_threat_chance: f32 = Game("fCombatBlockThreatChanceMax", 1.0),
        /// Chance to parry for those who do not protect themselves.
        min_parry_chance: f32 = Game("fCombatParryChanceMin", 0.0),
        /// Chance to parry for those who protect themselves most.
        max_parry_chance: f32 = Game("fCombatParryChanceMax", 1.0),
        /// For how long the style's factor counts after they could do nothing.
        recovery_time: f32 = Game("fCombatBlockWhenIncapacitatedTimeLimit", 1.0),
        /// Distance beyond the enemy's reach to begin at for those who do not protect themselves.
        min_start_distance: f32 = Game("fCombatBlockStartDistanceMin", 32.0),
        /// Distance beyond the enemy's reach to begin at for those who protect themselves most.
        max_start_distance: f32 = Game("fCombatBlockStartDistanceMax", 192.0),
        /// Distance beyond the enemy's reach to stop at for those who do not protect themselves.
        min_stop_distance: f32 = Game("fCombatBlockStopDistanceMin", 128.0),
        /// Distance beyond the enemy's reach to stop at for those who protect themselves most.
        max_stop_distance: f32 = Game("fCombatBlockStopDistanceMax", 384.0),
        /// Time to block for those who do not protect themselves.
        careless_time: f32 = Game("fCombatBlockTimeMin", 4.0),
        /// Time to block for those in the middle.
        even_time: f32 = Game("fCombatBlockTimeMid", 8.0),
        /// Time to block for those who protect themselves most.
        careful_time: f32 = Game("fCombatBlockTimeMax", 16.0),
    }
}

/// The enemy whose blows somebody blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Striker {
    /// How far the blows reach.
    pub reach: f32,
    /// Whether the enemy uses magic. Then it does not count how much one protects oneself.
    pub uses_magic: bool,
}

impl Blocking {
    /// How likely they block. `since_helpless` is the time since they could do nothing, in a fight.
    pub fn chance(&self, temper: &Temper, style: &MeleeStyle, has_shield: bool, since_helpless: Option<f32>) -> f32 {
        let chance = mix(self.min_chance, self.max_chance, temper.defensive);
        let chance = if has_shield { chance } else { chance * self.weapon_factor };
        chance * self.recovery_factor(style, since_helpless)
    }

    /// How likely they block an attack. `since_helpless` is as for [`Self::chance`].
    pub fn attack_chance(&self, temper: &Temper, style: &MeleeStyle, since_helpless: Option<f32>) -> f32 {
        mix(self.min_attack_chance, self.max_attack_chance, temper.defensive)
            * self.recovery_factor(style, since_helpless)
    }

    /// How likely they block something dangerous, such as an explosion.
    pub fn threat_chance(&self, temper: &Temper) -> f32 {
        mix(self.min_threat_chance, self.max_threat_chance, temper.defensive)
    }

    /// How likely they parry a blow. `since_helpless` is as for [`Self::chance`].
    pub fn parry_chance(&self, temper: &Temper, style: &MeleeStyle, since_helpless: Option<f32>) -> f32 {
        mix(self.min_parry_chance, self.max_parry_chance, temper.defensive)
            * self.recovery_factor(style, since_helpless)
    }

    /// At which distance from the enemy they begin to block.
    pub fn start_distance(&self, temper: &Temper, enemy: Striker) -> f32 {
        let care = if enemy.uses_magic { 0.0 } else { temper.defensive };
        enemy.reach + mix(self.min_start_distance, self.max_start_distance, care)
    }

    /// At which distance from the enemy they stop blocking.
    pub fn stop_distance(&self, temper: &Temper, enemy: Striker) -> f32 {
        let care = if enemy.uses_magic { 0.0 } else { temper.defensive };
        enemy.reach + mix(self.min_stop_distance, self.max_stop_distance, care)
    }

    /// How long they block.
    pub fn time(&self, temper: &Temper) -> f32 {
        lean(temper.defensive * 2.0 - 1.0, [self.careless_time, self.even_time, self.careful_time])
    }

    fn recovery_factor(&self, style: &MeleeStyle, since_helpless: Option<f32>) -> f32 {
        let is_recovering = since_helpless.is_some_and(|time| time < self.recovery_time);
        if is_recovering { style.block_when_incapacitated } else { 1.0 }
    }
}

settings! {
    /// How likely somebody bashes with a shield or a gun.
    pub struct Bashing {
        /// Chance for those who do not protect themselves.
        min_chance: f32 = Game("fCombatBashChanceMin", 0.025),
        /// Chance for those who protect themselves most.
        max_chance: f32 = Game("fCombatBashChanceMax", 0.2),
        /// Chance to bash as an attack for those who do not attack by nature.
        min_offensive_chance: f32 = Game("fCombatOffensiveBashChanceMin", 0.0),
        /// Chance to bash as an attack for those who attack most.
        max_offensive_chance: f32 = Game("fCombatOffensiveBashChanceMax", 0.05),
        /// Factor for a target that blocks in this direction.
        blocking_target_factor: f32 = Game("fCombatBashTargetBlockingMult", 0.0),
    }
}

/// What the target of a bash does. The first that fits counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BashTarget {
    /// It recoils from a blow that did not get through.
    Recoiling,
    /// It makes a power attack.
    PowerAttacking,
    /// It attacks in another way.
    Attacking,
    /// It blocks in the direction of the attacker.
    Blocking,
    /// None of these.
    Ready,
}

impl Bashing {
    /// How likely they bash to protect themselves.
    pub fn chance(&self, temper: &Temper, style: &MeleeStyle, target: BashTarget) -> f32 {
        self.factor(style, target) * mix(self.min_chance, self.max_chance, temper.defensive)
    }

    /// How likely they bash as an attack.
    pub fn offensive_chance(&self, temper: &Temper, style: &MeleeStyle, target: BashTarget) -> f32 {
        self.factor(style, target) * mix(self.min_offensive_chance, self.max_offensive_chance, temper.boldness())
    }

    /// The factor for either chance, from the style and what the target does.
    pub fn factor(&self, style: &MeleeStyle, target: BashTarget) -> f32 {
        let target = match target {
            BashTarget::Recoiling => style.bash_recoiled,
            BashTarget::PowerAttacking => style.bash_power_attack,
            BashTarget::Attacking => style.bash_attack,
            BashTarget::Blocking => self.blocking_target_factor,
            BashTarget::Ready => 1.0,
        };
        style.bash * target
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::combat::{CombatStyle, MeleeStyle};

    use super::{Attacker, BashTarget, Bashing, Blocking, MeleeAttack, MeleeTarget, Striker};
    use crate::combat::formulas::{Injuries, Temper};

    const BOLD: Temper = Temper { offensive: 1.0, defensive: 0.0, restraint: 1.0 };
    const RESTED: Attacker =
        Attacker { is_blocking: false, injuries: Injuries::None, since_helpless: None, since_attack: Some(9.0) };

    #[test]
    fn rest_helps_and_injuries_do_not() {
        let style = MeleeStyle::default();
        let chance = |attacker: Attacker| MeleeAttack::default().chance(&BOLD, &style, attacker, MeleeTarget::Swinging);
        assert_eq!(chance(RESTED), 1.5);
        assert_eq!(chance(Attacker { since_attack: Some(0.0), ..RESTED }), 1.0);
        assert_eq!(chance(Attacker { injuries: Injuries::One, ..RESTED }), 0.375);
        assert_eq!(chance(Attacker { is_blocking: true, ..RESTED }), 0.0);
    }

    #[test]
    fn only_some_styles_attack_anybody() {
        let attacks = MeleeAttack::default();
        let chance = |flags| attacks.retarget_chance(&BOLD, &CombatStyle { flags, ..CombatStyle::default() }, RESTED);
        assert_eq!([chance(0xef), chance(0x10)], [0.0, 1.5]);
    }

    #[test]
    fn the_careless_block_late_and_do_not_bash_shields() {
        let enemy = Striker { reach: 100.0, uses_magic: false };
        assert_eq!(Blocking::default().start_distance(&BOLD, enemy), 132.0);
        assert_eq!(Blocking::default().time(&BOLD), 4.0);
        assert_eq!(Bashing::default().chance(&BOLD, &MeleeStyle::default(), BashTarget::Blocking), 0.0);
    }
}
