//! Alive, dying, dead, and what lies between.

/// How much somebody lives. The numbers are those of saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LifeState {
    /// As usual.
    #[default]
    Alive = 0,
    /// They fall, and are [`Dead`](Self::Dead) a few seconds later.
    Dying = 1,
    /// Dead.
    Dead = 2,
    /// Out cold, until a script wakes them.
    Unconscious = 3,
    /// A dead body that magic has made walk.
    Reanimated = 4,
    /// Counts as dead. Nothing in the game's code sets it.
    Recycled = 5,
    /// Tied up: awake, but they do nothing.
    Restrained = 6,
    /// Down on their knees instead of dead, as nobody can kill them.
    EssentialDown = 7,
    /// Down on their knees, and a blow kills them.
    BleedingOut = 8,
}

impl LifeState {
    /// All of them, by their numbers.
    pub const ALL: [Self; 9] = [
        Self::Alive,
        Self::Dying,
        Self::Dead,
        Self::Unconscious,
        Self::Reanimated,
        Self::Recycled,
        Self::Restrained,
        Self::EssentialDown,
        Self::BleedingOut,
    ];

    /// The state that a save has as this number.
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// The number that saves have for it.
    pub fn number(self) -> u8 {
        self as u8
    }

    /// Whether most of the game takes them for dead. That includes [`EssentialDown`](Self::EssentialDown), from
    /// which they get up again.
    pub fn is_dead(self) -> bool {
        self.is_dead_for_good() || self == Self::EssentialDown
    }

    /// Whether they are dead and do not get up by themselves.
    pub fn is_dead_for_good(self) -> bool {
        matches!(self, Self::Dying | Self::Dead | Self::Recycled)
    }

    /// Whether they are down on their knees.
    pub fn is_down(self) -> bool {
        matches!(self, Self::EssentialDown | Self::BleedingOut)
    }

    /// Whether they make no noises of their own, such as growling. Some noises go on while they are
    /// [`Unconscious`](Self::Unconscious).
    pub fn silences(self, stops_when_unconscious: bool) -> bool {
        self.is_dead() || self == Self::Unconscious && stops_when_unconscious
    }
}
