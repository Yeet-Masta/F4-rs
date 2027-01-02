//! What actions cost in action points.

use f4_core::settings::settings;
use f4_forms::equipment::{WeaponKind, WeaponStats};

settings! {
    /// Action points for what somebody does.
    pub struct ActionCosts {
        /// For a blow with bare hands.
        unarmed: f32 = Game("fActionPointsAttackUnarmed", 1.0),
        /// For a blow with a weapon for one hand, if the weapon does not say.
        one_handed: f32 = Game("fActionPointsAttackOneHandMelee", 1.0),
        /// For a blow with a weapon for two hands, if the weapon does not say.
        two_handed: f32 = Game("fActionPointsAttackTwoHandMelee", 1.0),
        /// For a spell.
        spell: f32 = Game("fActionPointsAttackMagic", 1.0),
        /// For a shot, if the weapon does not say.
        shot: f32 = Game("fActionPointsAttackRanged", 20.0),
        /// For reloading.
        reload: f32 = Game("fActionPointsReload", 10.0),
        /// For taking another weapon.
        switch_weapon: f32 = Game("fActionPointsSwitchWeapon", 1.0),
        /// For drawing a weapon or putting it away.
        draw_weapon: f32 = Game("fActionPointsToggleWeaponDrawn", 1.0),
        /// For healing oneself.
        heal: f32 = Game("fActionPointsHeal", 1.0),
        /// Factor for strong blows.
        strong_blow: f32 = Game("fActionPointsPowerAttackMult", 1.5),
        /// Factor for blows in V.A.T.S.
        blow_in_vats: f32 = Game("fActionPointsVATSMeleeMult", 5.0),
        /// Factor for everything outside of V.A.T.S.
        outside_vats: f32 = Game("fActionPointsRunAndGunMult", 0.5),
    }
}

/// Something that costs action points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A blow with bare hands.
    Unarmed,
    /// A blow with a weapon for one hand.
    OneHanded,
    /// A blow with a weapon for two hands.
    TwoHanded,
    /// A spell.
    Spell,
    /// A shot.
    Shot,
    /// Reloading.
    Reload,
    /// Taking another weapon.
    SwitchWeapon,
    /// Drawing a weapon or putting it away.
    DrawWeapon,
    /// Healing oneself.
    Heal,
}

impl Action {
    /// The attack with a kind of weapon. Staffs, grenades and mines count as weapons for one hand.
    pub fn attack(weapon: WeaponKind) -> Self {
        match weapon {
            WeaponKind::HandToHand => Self::Unarmed,
            WeaponKind::TwoHandSword | WeaponKind::TwoHandAxe => Self::TwoHanded,
            WeaponKind::Bow | WeaponKind::Gun => Self::Shot,
            WeaponKind::OneHandSword
            | WeaponKind::Dagger
            | WeaponKind::OneHandAxe
            | WeaponKind::Mace
            | WeaponKind::Staff
            | WeaponKind::Grenade
            | WeaponKind::Mine => Self::OneHanded,
        }
    }

    /// Whether it harms somebody.
    pub fn is_attack(self) -> bool {
        self.is_blow() || matches!(self, Self::Spell | Self::Shot)
    }

    /// Whether it harms somebody who is within reach.
    pub fn is_blow(self) -> bool {
        matches!(self, Self::Unarmed | Self::OneHanded | Self::TwoHanded)
    }
}

/// Where somebody acts, as far as it matters for the costs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    /// In the running game.
    Play,
    /// In V.A.T.S.
    Vats {
        /// What the perks of whoever acts make of 1 at
        /// [`Place::RELOAD_COST_IN_VATS`](crate::perks::Place::RELOAD_COST_IN_VATS).
        reload_factor: f32,
    },
}

impl ActionCosts {
    /// What an action costs. Nothing costs anything while nothing can harm the player: that is up to the caller.
    pub fn of(&self, action: Action, setting: Setting, is_strong: bool) -> f32 {
        let cost = match action {
            Action::Unarmed => self.unarmed,
            Action::OneHanded => self.one_handed,
            Action::TwoHanded => self.two_handed,
            Action::Spell => self.spell,
            Action::Shot => self.shot,
            Action::Reload => self.reload,
            Action::SwitchWeapon => self.switch_weapon,
            Action::DrawWeapon => self.draw_weapon,
            Action::Heal => self.heal,
        };
        self.adjust(cost, Some(action), setting, is_strong)
    }

    /// What an attack costs with a weapon, or with bare hands.
    pub fn of_attack(&self, weapon: Option<&WeaponStats>, setting: Setting, is_strong: bool) -> f32 {
        match weapon {
            Some(weapon) => self.adjust(weapon.action_points, weapon.kind.map(Action::attack), setting, is_strong),
            None => self.adjust(self.unarmed, Some(Action::Unarmed), setting, is_strong),
        }
    }

    fn adjust(&self, cost: f32, action: Option<Action>, setting: Setting, is_strong: bool) -> f32 {
        let is_blow = action.is_some_and(Action::is_blow);
        let cost = if is_blow && is_strong { cost * self.strong_blow } else { cost };
        match setting {
            Setting::Play => cost * self.outside_vats,
            Setting::Vats { .. } if is_blow => cost * self.blow_in_vats,
            Setting::Vats { reload_factor } if action == Some(Action::Reload) => reload_factor * cost,
            Setting::Vats { .. } => cost,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::equipment::{WeaponKind, WeaponStats};

    use super::{Action, ActionCosts, Setting};

    #[test]
    fn strong_blows_and_vats_have_factors() {
        let costs = ActionCosts::default();
        let vats = Setting::Vats { reload_factor: 0.5 };
        assert_eq!(costs.of(Action::Reload, Setting::Play, false), 5.0);
        assert_eq!(costs.of(Action::Reload, vats, true), 5.0);
        let weapon = |kind| WeaponStats { kind: Some(kind), action_points: 30.0, ..WeaponStats::default() };
        assert_eq!(costs.of_attack(Some(&weapon(WeaponKind::Gun)), vats, true), 30.0);
        assert_eq!(costs.of_attack(Some(&weapon(WeaponKind::Mace)), vats, true), 30.0 * 1.5 * 5.0);
        assert_eq!(costs.of_attack(None, Setting::Play, true), 0.75);
    }
}
