//! What the player can tell a companion or somebody in a settlement.

macro_rules! commands {
    ($($(#[$doc:meta])* $name:ident)*) => {
        /// What the player can tell somebody to do.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum CommandKind {
            $($(#[$doc])* $name,)*
        }

        impl CommandKind {
            /// All of them, in the order of their numbers in the game, which begin with 1.
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

commands! {
    /// To come here, and to listen.
    Call
    /// To follow the player.
    Follow
    /// To go somewhere.
    Move
    /// To attack somebody.
    Attack
    /// To look at something, or to use it.
    Inspect
    /// To get something.
    Retrieve
    /// To stay where they are.
    Stay
    /// To do as they like.
    Release
    /// To heal somebody, or to be healed.
    Heal
    /// To work at something in a settlement.
    Assign
    /// To ride.
    Ride
    /// To get into something, such as power armor.
    Enter
}

impl CommandKind {
    /// The one with this number. 0 is for none.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?.checked_sub(1)?).copied()
    }

    /// Its number in the game and in saves.
    pub const fn number(self) -> u32 {
        self as u32 + 1
    }
}

#[cfg(test)]
mod tests {
    use super::CommandKind;

    #[test]
    fn numbers_begin_with_one() {
        assert_eq!((CommandKind::Call.number(), CommandKind::Enter.number()), (1, 12));
        assert_eq!(CommandKind::from_number(7), Some(CommandKind::Stay));
        assert_eq!([0, 13, u32::MAX].map(CommandKind::from_number), [None; 3]);
    }
}
