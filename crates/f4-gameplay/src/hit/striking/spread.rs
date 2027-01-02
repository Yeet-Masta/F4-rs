//! Diseases that spread by attacks.

use f4_core::{formulas::magic::Infection, random::Random};
use f4_forms::magic::SpellKind;

/// Whether the effect of an attack works on whom it hits. A disease only spreads sometimes, and everything else always.
///
/// When the player catches one, the message `sContractedDisease` with its name appears, and who waits for that is told.
pub fn spreads(kind: Option<SpellKind>, rules: &Infection, random: &mut Random) -> bool {
    /// Everybody resists as well as one can: the original does not look at the value of whom it hits.
    const RESISTANCE: i32 = 100;

    kind != Some(SpellKind::Disease) || {
        let roll = random.between(0.0, 100.0);
        rules.chance(RESISTANCE) > roll
    }
}
