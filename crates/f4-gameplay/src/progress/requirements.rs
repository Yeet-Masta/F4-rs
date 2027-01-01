//! What a perk needs, and how the menu says it.

use f4_forms::{Form, Forms, Link, actor_value::ActorValue, condition::Comparison, perk::Perk};

use super::{Player, asked_value, chain::needed_level, function, truncated};

/// What the menu says that a perk needs.
///
/// Perks can have other conditions as well, which the menu does not tell.
#[derive(Clone, Debug, PartialEq)]
pub struct Requirements<'a> {
    /// The level, and whether the player has it.
    pub level: Option<(i8, bool)>,
    /// The last of the actor values that it needs.
    pub value: Option<NeededValue<'a>>,
}

/// An actor value that a perk needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeededValue<'a> {
    /// The short name of the value.
    pub name: &'a str,
    /// How much of it.
    pub amount: i32,
    /// Whether the player has that.
    pub is_met: bool,
}

/// The words that requirements are told with, which are settings in the language of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words<'a> {
    /// What comes before all: `sRequirementsText`.
    pub requirements: &'a str,
    /// A short word for level: `sLevelAbbrev`.
    pub level: &'a str,
}

impl<'a> Requirements<'a> {
    /// What a perk needs of a player with this `level`.
    pub fn of(perk: &Form<Perk>, level: u16, player: &impl Player, forms: &'a Forms) -> Self {
        let needed = needed_level(perk);
        let value = perk.data.conditions.0.iter().rev().find_map(|condition| {
            let value = asked_value(condition)?;
            let has = match condition.function {
                function::BASE_VALUE => player.base_value(value),
                function::PERMANENT_VALUE => player.permanent_value(value),
                _ => return None,
            };
            if !is_least(condition.comparison) {
                return None;
            }
            let needed = player.compared_with(condition);
            Some(NeededValue { name: abbreviation(value, forms)?, amount: truncated(needed), is_met: has >= needed })
        });
        Self { level: (needed > 0).then(|| (needed, i32::from(needed) <= i32::from(level))), value }
    }

    /// The line that stands before the description of the perk. What is missing is gray. It is empty if nothing is
    /// needed.
    pub fn line(&self, words: Words<'_>) -> String {
        let level = self.level.map(|(level, is_met)| shaded(&format!("{} {level}", words.level), is_met));
        let value = self.value.map(|value| shaded(&format!("{} {}", value.name, value.amount), value.is_met));
        let all: Vec<_> = level.into_iter().chain(value).collect();
        if all.is_empty() { String::new() } else { format!("{}{}\n", words.requirements, all.join(", ")) }
    }
}

/// Whether a comparison asks for a value of at least some amount.
pub(super) fn is_least(comparison: Comparison) -> bool {
    matches!(comparison, Comparison::Greater | Comparison::GreaterOrEqual)
}

fn abbreviation(value: Link<ActorValue>, forms: &Forms) -> Option<&str> {
    Some(forms.get(value)?.data.abbreviation.as_deref().unwrap_or_default())
}

fn shaded(text: &str, is_met: bool) -> String {
    if is_met { text.to_owned() } else { format!("<font color='#888888'>{text}</font>") }
}

#[cfg(test)]
mod tests {
    use super::{NeededValue, Requirements, Words};

    #[test]
    fn what_is_missing_is_gray() {
        let words = Words { requirements: "Needs: ", level: "Level" };
        let line = |level, value| Requirements { level, value }.line(words);
        let luck = NeededValue { name: "LCK", amount: 3, is_met: false };
        assert_eq!(line(None, None), "");
        assert_eq!(line(Some((7, true)), None), "Needs: Level 7\n");
        assert_eq!(line(Some((7, true)), Some(luck)), "Needs: Level 7, <font color='#888888'>LCK 3</font>\n");
    }
}
