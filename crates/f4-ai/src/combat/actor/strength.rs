//! How much damage somebody does, and what follows from it.

use f4_core::settings::settings;

settings! {
    /// How far blows reach.
    pub struct Reaching {
        /// The game units in one unit of reach.
        unit: f32 = Game("fCombatDistance", 128.0),
        /// How far somebody reaches who strikes with a shield or a gun, in game units.
        bash: f32 = Game("fCombatBashReach", 128.0),
        /// How many times as far the player reaches in V.A.T.S.
        vats: f32 = Game("fVATSMeleeReachMult", 2.0),
    }
}

/// What somebody does damage with. Each number is the damage in a second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arms {
    /// All that they hold, and that does damage.
    pub held: Vec<f32>,
    /// Their bare hands, if they fight with them or the game does not let them think.
    pub bare: Option<f32>,
    /// The best that they could hold, if they are in a fight and know of it.
    pub best: Option<f32>,
}

impl Arms {
    /// The damage that somebody does in a second. Who fights takes what is best as soon as possible, so that counts.
    pub fn damage_per_second(&self) -> f32 {
        let held = self.held.iter().sum::<f32>() + self.bare.unwrap_or(0.0);
        self.best.map_or(held, |best| if held > best { held } else { best })
    }
}

/// How strong somebody is in a fight: the damage that they can take, and that they do.
pub fn combat_strength(health: f32, damage_per_second: f32) -> f32 {
    health * damage_per_second
}

/// Whether so much damage would kill somebody with this health.
pub fn would_kill(health: f32, damage: f32) -> bool {
    health - damage <= 0.0
}

/// Who strikes, as far as it matters for how far that reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// The reach of their weapon, or of their bare hands, as its record says it.
    pub reach: f32,
    /// How large they are.
    pub scale: f32,
    /// Whether they strike with a shield or a gun.
    pub is_bashing: bool,
    /// Whether it is the player who strikes in V.A.T.S.
    pub is_in_vats: bool,
}

impl Arm {
    /// How far a blow reaches, in game units.
    pub fn attack_reach(self, settings: &Reaching) -> f32 {
        let reach = if self.is_bashing { settings.bash } else { settings.unit * self.reach };
        let reach = reach * self.scale;
        if self.is_in_vats { reach * settings.vats } else { reach }
    }
}
