//! How long attacks take.

use crate::person::{Attack, Attacks};

impl Attack {
    /// The flag of hits with a gun or a shield.
    pub const IS_BASH: u32 = 1 << 1;
    /// The flag of strong attacks.
    pub const IS_POWER_ATTACK: u32 = 1 << 2;

    /// Whether it is an ordinary attack that somebody chooses.
    fn is_ordinary(&self) -> bool {
        // What is not a number counts as a chance in the original.
        let is_chosen = self.chance > 0.0 || self.chance.is_nan();
        is_chosen && self.flags & (Self::IS_BASH | Self::IS_POWER_ATTACK) == 0
    }
}

/// An animation with which somebody can attack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackClip<'a> {
    /// The name of the event that begins the attack.
    pub event: &'a str,
    /// How long it is, in seconds.
    pub seconds: f32,
    /// When the event `attackWinStart` comes, in seconds. From then on the next attack can begin.
    pub next_attack: Option<f32>,
}

impl Attacks {
    /// The attack that an event begins.
    pub fn with_event(&self, event: &str) -> Option<&Attack> {
        self.attacks.iter().find(|(name, _)| name.eq_ignore_ascii_case(event)).map(|(_, attack)| attack)
    }

    /// How many seconds lie between ordinary attacks, on average over the animations that somebody could use. Nothing
    /// if there is no ordinary attack among them.
    pub fn average_seconds<'a>(&self, clips: impl IntoIterator<Item = AttackClip<'a>>) -> Option<f32> {
        let clips = clips.into_iter().filter(|clip| self.with_event(clip.event).is_some_and(Attack::is_ordinary));
        let (sum, count) =
            clips.fold((0.0, 0_u32), |(sum, count), clip| (sum + clip.next_attack.unwrap_or(clip.seconds), count + 1));
        (count > 0).then_some(sum / count as f32)
    }
}

#[cfg(test)]
mod tests {
    use crate::person::{Attack, Attacks};

    use super::AttackClip;

    #[test]
    fn only_ordinary_attacks_count() {
        let attack = |chance, flags| Attack { chance, flags, ..Attack::default() };
        let attacks = [
            ("swing", attack(1.0, 1)),
            ("bash", attack(1.0, Attack::IS_BASH)),
            ("power", attack(1.0, Attack::IS_POWER_ATTACK)),
            ("never", attack(0.0, 0)),
        ];
        let mut all = Attacks::default();
        all.attacks = attacks.map(|(name, attack)| (name.to_owned(), attack)).to_vec();
        let clip = |event, next_attack| AttackClip { event, seconds: 4.0, next_attack };
        let clips = ["bash", "power", "never", "unknown"].map(|event| clip(event, None));
        assert_eq!(all.average_seconds(clips), None);
        assert_eq!(
            all.average_seconds(clips.into_iter().chain([clip("Swing", Some(1.0)), clip("swing", None)])),
            Some(2.5)
        );
    }
}
