//! What a crime costs, and which crimes a faction does not mind.

use f4_core::settings::settings;
use f4_forms::faction::{CrimeValues, Faction};

use super::CrimeKind;

settings! {
    /// The fines of factions that do not have their own, in caps.
    pub struct Fines {
        /// For an attack.
        attack: i32 = Game("iCrimeGoldAttack", 40),
        /// For a murder.
        murder: i32 = Game("iCrimeGoldMurder", 1000),
        /// For theft, as a part of what the stolen thing is worth.
        steal_factor: f32 = Game("fCrimeGoldSteal", 0.5),
        /// For being caught with a hand in somebody's pocket.
        pickpocket: i32 = Game("iCrimeGoldPickpocket", 25),
        /// For being where one may not be.
        trespass: i32 = Game("iCrimeGoldTrespass", 5),
        /// For getting out of jail.
        escape: i32 = Game("iCrimeGoldEscape", 100),
    }
}

impl Fines {
    /// The values that count for a faction.
    pub fn of(&self, faction: &Faction) -> CrimeValues {
        let own = &faction.crime.values;
        if faction.flags & Faction::USES_DEFAULT_FINES == 0 {
            return own.clone();
        }
        // The original keeps the lower half.
        CrimeValues {
            murder: self.murder as u16,
            assault: self.attack as u16,
            trespass: self.trespass as u16,
            pickpocket: self.pickpocket as u16,
            steal_factor: self.steal_factor,
            escape: self.escape as u16,
            ..*own
        }
    }
}

/// What a crime costs, if the loot is worth so much. Theft costs at least one cap, or nothing if the faction wants
/// nothing for it.
pub fn fine(kind: CrimeKind, value: u32, values: &CrimeValues) -> u16 {
    match kind {
        CrimeKind::Steal => {
            let fine = value as f32 * values.steal_factor;
            if fine < 1.0 && values.steal_factor != 0.0 { 1 } else { low_half(fine) }
        }
        CrimeKind::Pickpocket => values.pickpocket,
        CrimeKind::Trespass => values.trespass,
        CrimeKind::Attack => values.assault,
        CrimeKind::Murder => values.murder,
        CrimeKind::Escape => values.escape,
    }
}

/// Large fines start again at 0 after 65,535, as in the original.
fn low_half(fine: f32) -> u16 {
    const TOO_LARGE: f32 = 9_223_372_036_854_775_808.0;
    let whole = if fine.abs() < TOO_LARGE { fine as i64 } else { i64::MIN };
    whole as u16
}

/// Whether the record of a faction says that it does not mind such crimes. Nobody forgives a prisoner who escapes.
pub fn ignores(faction: &Faction, kind: CrimeKind) -> bool {
    let flag = match kind {
        CrimeKind::Steal => Faction::IGNORES_STEALING,
        CrimeKind::Pickpocket => Faction::IGNORES_PICKPOCKETS,
        CrimeKind::Trespass => Faction::IGNORES_TRESPASS,
        CrimeKind::Attack => Faction::IGNORES_ASSAULT,
        CrimeKind::Murder => Faction::IGNORES_MURDER,
        CrimeKind::Escape => return false,
    };
    faction.flags & flag != 0
}

#[cfg(test)]
mod tests {
    use f4_forms::faction::CrimeValues;

    use super::{CrimeKind, fine};

    #[test]
    fn theft_costs_at_least_a_cap() {
        let values = CrimeValues { steal_factor: 0.5, ..CrimeValues::default() };
        assert_eq!(fine(CrimeKind::Steal, 1, &values), 1);
        assert_eq!(fine(CrimeKind::Steal, 101, &values), 50);
        assert_eq!(fine(CrimeKind::Steal, 2 * 65_540, &values), 4);
        assert_eq!(fine(CrimeKind::Steal, 500, &CrimeValues::default()), 0);
    }
}
