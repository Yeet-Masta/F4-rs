//! How somebody behaves while they do a package.

use f4_forms::package::{FlagChanges, Package};

bitflags::bitflags! {
    /// What a package says about how people do it: [`Package::flags`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Flags: u32 {
        /// They trade and offer other services.
        const OFFERS_SERVICES = 1 << 0;
        /// They have to reach the place.
        const MUST_REACH_PLACE = 1 << 1;
        /// They have to do it to the end.
        const MUST_COMPLETE = 1 << 2;
        /// They wait for a conversation.
        const WAITS_FOR_DIALOGUE = 1 << 5;
        /// They unlock doors when it begins.
        const UNLOCKS_DOORS_AT_START = 1 << 6;
        /// They unlock doors when it ends.
        const UNLOCKS_DOORS_AT_END = 1 << 7;
        /// They do it only once a day.
        const ONCE_PER_DAY = 1 << 10;
        /// The game made it itself.
        const IS_CREATED = 1 << 11;
        /// They do not sit in their furniture at once when they are loaded.
        const NOT_IN_FURNITURE_WHEN_LOADED = 1 << 12;
        /// They move as fast as the package says.
        const HAS_SPEED = 1 << 13;
        /// A script or a scene gave it to them.
        const IS_FROM_SCRIPT = 1 << 14;
        /// Nobody does it.
        const NEVER = 1 << 15;
        /// They wait.
        const IS_WAITING = 1 << 16;
        /// They always sneak.
        const SNEAKS = 1 << 17;
        /// They may swim.
        const MAY_SWIM = 1 << 18;
        /// They may fall down somewhere.
        const MAY_FALL = 1 << 19;
        /// They do not care about fights.
        const IGNORES_COMBAT = 1 << 20;
        /// They put their weapon away.
        const WEAPON_UNEQUIPPED = 1 << 21;
        /// They only defend themselves.
        const IS_DEFENSIVE = 1 << 22;
        /// They have their weapon drawn.
        const WEAPON_DRAWN = 1 << 23;
        /// They go on with it in a fight.
        const CONTINUES_IN_COMBAT = 1 << 26;
        /// A fight nearby does not alert them.
        const NO_COMBAT_ALERT = 1 << 27;
        /// Guards do not warn others first.
        const NO_GUARD_WARNING = 1 << 28;
        /// They wear what they sleep in.
        const WEARS_SLEEP_OUTFIT = 1 << 29;
        // What the others mean is not known yet.
        const _ = !0;
    }

    /// What people do besides a package: [`Package::behavior`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Behavior: u16 {
        /// They greet the player.
        const GREETS_PLAYER = 1 << 0;
        /// They begin conversations with others.
        const CHATS = 1 << 1;
        /// They watch fights.
        const WATCHES_COMBAT = 1 << 2;
        /// They say something about corpses.
        const NOTICES_CORPSES = 1 << 3;
        /// They react to what the player does.
        const REACTS_TO_PLAYER = 1 << 4;
        /// They complain if a friend hits them.
        const COMPLAINS_ABOUT_FRIENDLY_FIRE = 1 << 5;
        /// They warn and attack who comes too near.
        const GUARDS_ITS_RADIUS = 1 << 6;
        /// They talk to themselves now and then.
        const IDLE_CHATTER = 1 << 7;
        /// They avoid radiation.
        const AVOIDS_RADIATION = 1 << 8;
        /// They react to things in the world.
        const WORLD_INTERACTIONS = 1 << 9;
        /// They have no idle chatter during a scene.
        const NO_CHATTER_IN_SCENE = 1 << 10;
        // No package has the others.
        const _ = !0;
    }
}

/// How fast people move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Speed {
    Walk,
    Jog,
    Run,
    FastWalk,
}

impl Speed {
    /// The one with a number in [`Package::speed`], if the game knows it.
    pub const fn from_number(number: u8) -> Option<Self> {
        Some(match number {
            0 => Self::Walk,
            1 => Self::Jog,
            2 => Self::Run,
            3 => Self::FastWalk,
            _ => return None,
        })
    }
}

/// What interrupts somebody to begin a package, if it is not one for every day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interruption {
    /// There is something to watch.
    Spectacle,
    /// There is a corpse.
    Corpse,
    /// Somebody has to be warned.
    GuardWarning,
    /// There is a fight.
    Combat,
    /// The player sent them somewhere.
    CommandTravel,
    /// The player told them to use something.
    CommandActivate,
    /// They have to leave their workstation.
    LeaveWorkstation,
}

impl Interruption {
    /// The one with a number in [`Package::interrupt`]. 0 is for packages that interrupt nothing.
    pub const fn from_number(number: i8) -> Option<Self> {
        Some(match number {
            1 => Self::Spectacle,
            2 => Self::Corpse,
            3 => Self::GuardWarning,
            4 => Self::Combat,
            5 => Self::CommandTravel,
            6 => Self::CommandActivate,
            7 => Self::LeaveWorkstation,
            _ => return None,
        })
    }
}

/// How somebody behaves now. It begins as their package says, and its steps change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner {
    /// How they do the package.
    pub flags: Flags,
    /// What they do besides.
    pub behavior: Behavior,
    /// How fast they move, if `flags` has [`Flags::HAS_SPEED`]. Nothing if the game does not know the number.
    pub speed: Option<Speed>,
}

impl From<&Package> for Manner {
    fn from(package: &Package) -> Self {
        Self {
            flags: Flags::from_bits_retain(package.flags),
            behavior: Behavior::from_bits_retain(package.behavior),
            speed: Speed::from_number(package.speed),
        }
    }
}

impl Manner {
    /// What a package that the game makes takes over from the one that it replaces.
    const INHERITED: Flags = Flags::HAS_SPEED
        .union(Flags::SNEAKS)
        .union(Flags::MAY_SWIM)
        .union(Flags::MAY_FALL)
        .union(Flags::IGNORES_COMBAT)
        .union(Flags::WEAPON_UNEQUIPPED)
        .union(Flags::IS_DEFENSIVE)
        .union(Flags::WEAPON_DRAWN)
        .union(Flags::CONTINUES_IN_COMBAT)
        .union(Flags::NO_COMBAT_ALERT)
        .union(Flags::NO_GUARD_WARNING)
        .union(Flags::WEARS_SLEEP_OUTFIT);
    /// The same of [`Behavior`]: all that have a name.
    const INHERITED_BEHAVIOR: Behavior = Behavior::from_bits_retain((1 << 11) - 1);

    /// Changes what a step of the package wants to be different. What it both sets and unsets is set.
    pub fn change(&mut self, changes: &FlagChanges) {
        let set = Flags::from_bits_retain(changes.set);
        self.flags = self.flags.difference(Flags::from_bits_retain(changes.unset)).union(set);
        let behavior = self.behavior.difference(Behavior::from_bits_retain(changes.unset_behavior));
        self.behavior = behavior.union(Behavior::from_bits_retain(changes.set_behavior));
        if set.contains(Flags::HAS_SPEED) {
            self.speed = Speed::from_number(changes.speed);
        }
    }

    /// Takes over from the package that is interrupted what should stay the same.
    ///
    /// The game does this for most packages that it makes itself. They also get the other's
    /// [`combat_style`](Package::combat_style).
    pub fn inherit(&mut self, interrupted: &Self) {
        self.flags = self.flags.difference(Self::INHERITED).union(interrupted.flags & Self::INHERITED);
        let behavior = interrupted.behavior & Self::INHERITED_BEHAVIOR;
        self.behavior = self.behavior.difference(Self::INHERITED_BEHAVIOR).union(behavior);
        self.speed = interrupted.speed;
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::package::{FlagChanges, Package};

    use super::{Behavior, Flags, Interruption, Manner, Speed};

    #[test]
    fn a_step_changes_the_speed_only_if_it_says_so() {
        let mut package = Package::default();
        (package.flags, package.behavior) = (1 << 17, 0b11);
        let mut manner = Manner::from(&package);
        let mut changes =
            FlagChanges { set: 1 << 20, unset: 1 << 17, set_behavior: 0b100, unset_behavior: 0b1, speed: 0 };
        manner.change(&changes);
        let behavior = Behavior::CHATS | Behavior::WATCHES_COMBAT;
        assert_eq!(manner, Manner { flags: Flags::IGNORES_COMBAT, behavior, speed: Some(Speed::Run) });

        changes.set = 1 << 13;
        manner.change(&changes);
        assert_eq!(manner.speed, Some(Speed::Walk));
    }

    #[test]
    fn numbers_are_those_of_the_game() {
        let speeds = [Some(Speed::Walk), Some(Speed::Jog), Some(Speed::Run), Some(Speed::FastWalk), None];
        assert_eq!([0, 1, 2, 3, 4].map(Speed::from_number), speeds);
        assert_eq!(Interruption::from_number(1), Some(Interruption::Spectacle));
        assert_eq!(Interruption::from_number(7), Some(Interruption::LeaveWorkstation));
        assert_eq!([-1, 0, 8].map(Interruption::from_number), [None; 3]);
    }

    #[test]
    fn some_flags_belong_to_the_package_alone() {
        let interrupted =
            Manner { flags: Flags::ONCE_PER_DAY | Flags::SNEAKS, behavior: Behavior::CHATS, speed: Some(Speed::Jog) };
        let mut manner = Manner { flags: Flags::IS_CREATED | Flags::MAY_SWIM, ..interrupted };
        manner.inherit(&interrupted);
        assert_eq!(manner, Manner { flags: Flags::IS_CREATED | Flags::SNEAKS, ..interrupted });
    }
}
