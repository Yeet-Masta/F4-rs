//! How much care is taken with the contacts of a body.

/// How much care is taken with the contacts of a body.
///
/// Where two bodies touch, the one of the higher [`priority`](Self::priority) decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Quality {
    /// For what never moves.
    Fixed,
    /// For most of what moves.
    #[default]
    Moving,
    /// For grenades and the like, which must not go through thin walls.
    Thrown,
    /// For the forms of people and creatures.
    Character,
}

/// What a [`Quality`] asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Care {
    /// The sides of triangles between two others count too.
    pub interior_triangles: bool,
    /// Contacts are kept from step to step as long as nothing moves much.
    pub caches: bool,
    /// Only the way of a body is looked at to find what it will meet, and not how it turns.
    pub linear_only: bool,
    /// Edges between neighboring triangles are smoothed.
    pub welds_neighbors: bool,
    /// A body that meets such an edge is moved over it.
    pub welds_motion: bool,
    /// A body turns at most so far in a step that none of its sides is missed.
    pub limits_turns: bool,
    /// The box around a body that turns is made from where it will be.
    pub looks_at_next_place: bool,
}

impl Quality {
    /// Which of two that touch decides. It is the one with the higher number.
    pub fn priority(self) -> u32 {
        match self {
            Self::Fixed => 0,
            Self::Moving => 30,
            Self::Thrown => 100,
            Self::Character => 90,
        }
    }

    /// How much room there may be at an edge that is made smooth, in meters.
    pub fn smooth_room(self) -> f32 {
        match self {
            Self::Character => 0.1,
            Self::Fixed | Self::Moving | Self::Thrown => 0.05,
        }
    }

    /// What it asks for.
    pub fn care(self) -> Care {
        let none = Care::default();
        match self {
            Self::Fixed => none,
            Self::Moving => {
                Care { interior_triangles: true, caches: true, linear_only: true, looks_at_next_place: true, ..none }
            }
            Self::Thrown => Care { welds_neighbors: true, welds_motion: true, limits_turns: true, ..none },
            Self::Character => Care { welds_neighbors: true, welds_motion: true, ..none },
        }
    }
}
