//! The chart from which players choose perks.

use std::collections::{BTreeMap, HashSet};

use f4_forms::{Form, Forms, Link, perk::Perk};

use super::{
    Attribute, Chain, News, Player, Progress, asked_value, chain::needed_level, function, requirements::is_least,
};

/// The chart from which players choose perks, with a column for each attribute.
///
/// A perk stands in the row of the amount that it needs of its attribute. Row 0 has the perks that raise the attributes
/// themselves. If two are at the same place, the later one counts.
#[derive(Clone, Debug)]
pub struct PerkChart<'a> {
    /// The perks by row and column.
    pub choices: BTreeMap<(u32, Attribute), Choice<'a>>,
}

/// A perk in the chart, with all its ranks.
#[derive(Clone, Debug)]
pub struct Choice<'a> {
    /// Its ranks.
    pub chain: Chain<'a>,
    /// The highest rank that the player has, or 0.
    pub held: u32,
    /// The rank that the menu tells about: the next one, or the one that the player has if there is none or no point
    /// left for it.
    pub shown: &'a Form<Perk>,
    /// Whether the player could take the rank that is shown. Points do not matter here.
    pub is_available: bool,
}

impl<'a> PerkChart<'a> {
    /// The chart for the player as they are now.
    pub fn new(forms: &'a Forms, progress: &Progress, player: &impl Player) -> Self {
        let mut choices = BTreeMap::new();
        let mut done = HashSet::new();
        for perk in &forms.perks {
            let is_wanted = !perk.is_deleted() && is_for_sex(perk, player) && !perk.data.is_hidden;
            if !is_wanted || done.contains(&perk.id) {
                continue;
            }
            let chain = Chain::of(perk, forms);
            done.extend(chain.ranks().iter().map(|rank| rank.id));
            let lowest = chain.lowest();
            if !is_playable(lowest, player) {
                continue;
            }
            if let Some(place) = place(lowest, forms, player) {
                choices.insert(place, Choice::new(chain, progress, player));
            }
        }
        Self { choices }
    }
}

impl<'a> Choice<'a> {
    fn new(chain: Chain<'a>, progress: &Progress, player: &impl Player) -> Self {
        let held = chain.held(player);
        let count = chain.len();
        // Those who have no rank yet always see the first one.
        let looks_ahead = held != count && held != 0 && progress.perk_points != 0;
        let place = if looks_ahead { held } else { held.saturating_sub(1) };
        let last = chain.ranks().len() - 1;
        let shown = chain.ranks()[last.min(place as usize)];
        let is_available = shown.data.conditions.hold(|condition| player.meets(condition))
            && i32::from(needed_level(shown)) <= i32::from(progress.level)
            && held < count;
        Self { chain, held, shown, is_available }
    }
}

/// Whether a perk is for the player's sex. As in the original, the last condition about it counts here.
fn is_for_sex(perk: &Form<Perk>, player: &impl Player) -> bool {
    let asked = perk.data.conditions.0.iter().rfind(|condition| condition.function == function::IS_SEX);
    asked.is_none_or(|condition| condition.parameters[0].number == u32::from(player.is_female()))
}

/// Whether the player could ever have a perk.
fn is_playable(perk: &Form<Perk>, player: &impl Player) -> bool {
    let mut about_sex = perk.data.conditions.0.iter().filter(|condition| condition.function == function::IS_SEX);
    perk.data.is_playable && about_sex.all(|condition| player.meets(condition))
}

/// The row and column of a perk: those of the first actor value that it needs, if that is an attribute.
fn place(perk: &Form<Perk>, forms: &Forms, player: &impl Player) -> Option<(u32, Attribute)> {
    let (condition, value) = perk.data.conditions.0.iter().find_map(|condition| {
        let is_about_value = matches!(condition.function, function::BASE_VALUE | function::PERMANENT_VALUE);
        let value = asked_value(condition).filter(|&value| is_about_value && forms.get(value).is_some())?;
        Some((condition, value))
    })?;
    let row = if is_least(condition.comparison) { whole(player.compared_with(condition)) } else { 0 };
    Some((row, Attribute::of(value)?))
}

/// `value` without what comes after the point, as the original gets it by way of a longer number.
fn whole(value: f32) -> u32 {
    /// The lowest number that does not fit into the longer one, which is exact here.
    const TOO_HIGH: f32 = 9_223_372_036_854_775_808.0;
    // Of a number that does not fit, the lower half is 0.
    if value.abs() < TOO_HIGH { value as i64 as u32 } else { 0 }
}

impl Progress {
    /// Takes the perk that is `ranks` after `perk`, for one point. Gives the perk of which the player gets the next
    /// rank, or nothing if there is no such perk.
    ///
    /// Only the menu asks whether the player [can have it](Choice::is_available) and has a point. Without one, there
    /// are 255 afterwards, as in the original.
    pub fn take_perk<'a>(
        &mut self,
        perk: Link<Perk>,
        ranks: u32,
        forms: &'a Forms,
        news: &mut Vec<News>,
    ) -> Option<&'a Form<Perk>> {
        let first = forms.get(perk)?;
        let taken = Chain::of(first, forms).after(first, ranks)?;
        self.set_perk_points(self.perk_points.wrapping_sub(1), news);
        Some(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::whole;

    #[test]
    fn rows_are_whole_numbers() {
        assert_eq!([3.9, -1.0, 4_294_967_296.0, f32::INFINITY, f32::NAN].map(whole), [3, u32::MAX, 0, 0, 0]);
    }
}
