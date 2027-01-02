//! What the player did in the last seconds, so that others can say something about it.

use f4_core::settings::settings;
use f4_world::ReferenceKey;

settings! {
    /// How others remark on what the player does.
    pub struct RecentSettings {
        /// For how many seconds after it they can.
        window: f32 = Game("fAICommentTimeWindow", 1.0),
    }
}

/// Declares the actions with their numbers.
macro_rules! player_actions {
    ($($(#[$about:meta])* $action:ident = $number:literal,)*) => {
        /// Something that others notice. Conditions of plugins know it by its number.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum PlayerAction {
            $($(#[$about])* $action = $number,)*
        }

        impl PlayerAction {
            /// All of them, in the order of their numbers, which begin with 1.
            pub const ALL: &[Self] = &[$(Self::$action,)*];
        }
    };
}

player_actions! {
    /// Swinging a weapon.
    Swinging = 1,
    /// Casting a spell at something.
    CastingAtSomething = 2,
    /// Shooting.
    Shooting = 3,
    /// Carrying something.
    Carrying = 4,
    /// Jumping.
    Jumping = 5,
    /// Knocking something over.
    KnockingOver = 6,
    /// Standing on a table or a chair.
    StandingOnFurniture = 7,
    /// Aiming.
    Aiming = 8,
    /// Destroying something.
    Destroying = 9,
    /// Looking at a lock of somebody else.
    LookingAtLock = 10,
    /// Looking at somebody while sneaking, as a pickpocket does.
    LookingAtPockets = 11,
    /// Casting a spell on themselves.
    CastingOnThemselves = 12,
    /// Shouting.
    Shouting = 13,
    /// Walking into somebody.
    Colliding = 14,
}

/// One of the last actions.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    action: PlayerAction,
    /// What it was done to.
    thing: Option<ReferenceKey>,
    /// For how many more seconds it counts.
    left: f32,
}

/// What the player did a moment ago, the last first. Each action is there once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recent(Vec<Entry>);

impl Recent {
    /// The player did something, and does not fight.
    pub fn add(&mut self, action: PlayerAction, thing: Option<ReferenceKey>, settings: &RecentSettings) {
        self.0.retain(|entry| entry.action != action);
        self.0.insert(0, Entry { action, thing, left: settings.window });
    }

    /// The action is over. If it was done to something else than `thing`, it stays.
    pub fn remove(&mut self, action: PlayerAction, thing: Option<ReferenceKey>) {
        self.0.retain(|entry| entry.action != action || (thing.is_some() && thing != entry.thing));
    }

    /// Nothing that was done to this thing counts any more. Without one, that is all that was done to nothing.
    pub fn forget(&mut self, thing: Option<ReferenceKey>) {
        self.0.retain(|entry| entry.thing != thing);
    }

    /// Lets time pass. What the player carries, and furniture they stand on, count until they are removed.
    pub fn update(&mut self, seconds: f32) {
        self.0.retain_mut(|entry| {
            let stays =
                entry.left > 0.0 || matches!(entry.action, PlayerAction::Carrying | PlayerAction::StandingOnFurniture);
            entry.left -= if stays { seconds } else { 0.0 };
            stays
        });
    }

    /// The last action, and what it was done to.
    pub fn last(&self) -> Option<(PlayerAction, Option<ReferenceKey>)> {
        self.0.first().map(|entry| (entry.action, entry.thing))
    }

    /// Whether an action still counts.
    pub fn contains(&self, action: PlayerAction) -> bool {
        self.0.iter().any(|entry| entry.action == action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_action_is_first_and_ends_first() {
        let settings = RecentSettings { window: 1.0 };
        let mut recent = Recent::default();
        recent.add(PlayerAction::Jumping, None, &settings);
        recent.add(PlayerAction::Carrying, None, &settings);
        recent.update(0.5);
        recent.add(PlayerAction::Jumping, None, &settings);
        assert_eq!(recent.last(), Some((PlayerAction::Jumping, None)));
        recent.update(1.0);
        recent.update(1.0);
        assert_eq!(recent.last(), Some((PlayerAction::Carrying, None)));
        assert!(!recent.contains(PlayerAction::Jumping));
    }
}
