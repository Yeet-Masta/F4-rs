//! How boldly somebody fights at the moment.

use f4_core::settings::settings;
use f4_forms::combat::CombatChoices;

/// How boldly and how carefully somebody fights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temper {
    /// How much they attack, from the combat style.
    pub offensive: f32,
    /// How much they protect themselves, from the combat style.
    pub defensive: f32,
    /// How much of `offensive` is left while others attack the same target, from [`Restraint::temper`].
    pub restraint: f32,
}

impl Temper {
    /// How much they attack now.
    pub fn boldness(&self) -> f32 {
        self.offensive * self.restraint
    }

    /// How much more they attack by nature than they protect themselves.
    pub fn natural_lead(&self) -> f32 {
        self.offensive - self.defensive
    }

    /// How much more they protect themselves by nature than they attack.
    pub fn natural_caution(&self) -> f32 {
        self.defensive - self.offensive
    }

    /// How much more they attack now than they protect themselves.
    pub fn lead(&self) -> f32 {
        self.boldness() - self.defensive
    }

    /// How much more they protect themselves now than they attack.
    pub fn caution(&self) -> f32 {
        self.defensive - self.boldness()
    }
}

/// What somebody knows who attacks the player together with others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedTarget {
    /// How many attack the player, this one included.
    pub attackers: u32,
    /// Whether the player has this one in view, see [`Restraint::view_cone`].
    pub is_in_view: bool,
    /// Whether this one has a place around the player, but is not there.
    pub is_out_of_place: bool,
}

settings! {
    /// How those hold back who attack the player together, so that not all come at once.
    pub struct Restraint {
        /// The least part that is left of how much somebody attacks.
        min: f32 = Game("fCombatGroupOffensiveMultMin", 0.0),
        /// How far from the middle of the player's view somebody may be to count as seen, in degrees.
        view_angle: f32 = Game("fCombatGroupOffensiveMultMinimumAngle", 20.0),
    }
}

impl Restraint {
    /// The width of the cone in which the player sees attackers, in radians.
    pub fn view_cone(&self) -> f32 {
        self.view_angle.to_radians() * 2.0
    }

    /// The part that is left of how much somebody attacks. All of it is, if `target` is not given because it is not
    /// the player, and for those who are in front of the player and where they belong.
    pub fn part_left(&self, style: &CombatChoices, target: Option<SharedTarget>) -> f32 {
        match target {
            Some(SharedTarget { attackers, is_in_view, is_out_of_place })
                if attackers > 1 && style.group_offensive < 1.0 && (!is_in_view || is_out_of_place) =>
            {
                style.group_offensive.powf(attackers as f32 - 1.0)
            }
            _ => 1.0,
        }
    }

    /// How somebody with this `style` fights now. `target` is given if it is the player.
    pub fn temper(&self, style: &CombatChoices, target: Option<SharedTarget>) -> Temper {
        Temper {
            offensive: style.offensive,
            defensive: style.defensive,
            restraint: self.part_left(style, target).max(self.min),
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::combat::CombatChoices;

    use super::{Restraint, SharedTarget};

    #[test]
    fn those_behind_the_player_hold_back() {
        let style = CombatChoices { offensive: 0.5, group_offensive: 0.5, ..CombatChoices::default() };
        let boldness = |attackers, is_in_view| {
            let target = SharedTarget { attackers, is_in_view, is_out_of_place: false };
            Restraint::default().temper(&style, Some(target)).boldness()
        };
        assert_eq!([boldness(1, false), boldness(3, true), boldness(3, false)], [0.5, 0.5, 0.125]);
    }
}
