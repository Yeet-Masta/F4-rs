//! How far a journey or a rest is, and what others do then.

/// How far the player is. Everybody who keeps something about the world around the player is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// They are about to leave.
    Leaves,
    /// They travel over the map, and the time for it is about to go by.
    PassesTime,
    /// That time is over.
    HasPassedTime,
    /// They are at the new place.
    IsThere,
    /// Everything around them is ready.
    Arrives,
}

/// A moment of a rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RestMoment {
    /// The player falls asleep or begins to wait.
    Begins,
    /// They get up.
    Ends,
}

/// What others do at a [`Stage`] or a [`RestMoment`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    /// Cells are not loaded on the side, and what follows from that waits.
    PauseWorld,
    /// That goes on.
    ResumeWorld,
    /// People who bump into each other do not notice it.
    IgnoreBumps,
    /// They notice it again.
    NoticeBumps,
    /// Whoever wants a way gets it at once, and not from another thread.
    FindWaysAtOnce,
    /// All ways that other threads look for are finished first.
    FinishWays,
    /// Ways are found by other threads again.
    FindWaysAside,
    /// Changes of places that one has to walk around are forgotten, as the places are gone.
    ForgetObstacles,
    /// Everybody is moved as if they were far away, without animations and physics.
    MoveAsIfFar,
    /// Everybody whom the game looks at closely is moved as such again.
    MoveAsNear,
}

impl Stage {
    /// What others do.
    pub fn orders(self) -> &'static [Order] {
        match self {
            Self::Leaves => &[Order::PauseWorld, Order::IgnoreBumps],
            Self::PassesTime => &[Order::FindWaysAtOnce, Order::MoveAsIfFar],
            Self::HasPassedTime => &[Order::FinishWays, Order::FindWaysAside, Order::MoveAsNear],
            Self::IsThere => &[Order::ResumeWorld, Order::NoticeBumps, Order::ForgetObstacles],
            Self::Arrives => &[],
        }
    }
}

impl RestMoment {
    /// What others do. It is the same for sleeping and waiting.
    pub fn orders(self) -> &'static [Order] {
        match self {
            Self::Begins => &[Order::FindWaysAtOnce, Order::MoveAsIfFar],
            Self::Ends => &[Order::FindWaysAside, Order::MoveAsNear],
        }
    }
}
