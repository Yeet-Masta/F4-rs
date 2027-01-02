//! What a frame does, and in which order.

/// A part of a frame.
///
/// The order is that of the original's lists of jobs. Much depends on it that players notice: what a script sees after
/// it moved something, or whether somebody hits what the animation shows. So a job belongs to the stage that it has
/// there, and may only move if nothing can tell.
///
/// # What runs side by side
///
/// Stages run one after another, and a stage ends when all its jobs are done. Inside of one, jobs may run side by side
/// where this says so. They are scoped tasks that borrow different fields, so the compiler finds those that would get
/// into each other's way. Results must not depend on which job is faster:
///
/// - A job for many actors gives each of them what it needs to read, and collects what they want to change. That is
///   then done for one after the other, in the order of the list of actors.
/// - Random numbers come from a generator of the job or the actor, not from one for all.
/// - Scripts, menus and requests to them have an order, so there is only one job for each of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// Time goes on. Files that were read arrive, and the cells around the player become those of where they are.
    /// Settlements go on, and scenes and formations look for their people.
    ///
    /// The original measures the time right before [`Effects`](Self::Effects), so these get the time of the next frame
    /// there. Settlements come after [`Controls`](Self::Controls).
    Begin,
    /// Input is read, and the player moves, turns and looks. Magic that works on the player goes on, also while a menu
    /// stops the game, but without time then.
    Controls,
    /// Actors near the player move and play their animations, and so do things in cells. What was shot or thrown flies
    /// on. Each of them is a job. When all actors are done, those who fight decide what they do next, each in a job of
    /// their own.
    Actors,
    /// Menus take input and messages, and their movies go on. In the original, this runs beside [`Actors`](Self::Actors).
    Menus,
    /// Everybody decides what to do, groups that fight first. Single fighters have done so in [`Actors`](Self::Actors).
    /// Then scripts get what happened, and the results of functions that are not
    /// [immediate](f4_script::Native::is_immediate).
    ///
    /// Actors that are farther away are looked at less often, and can be jobs of their own.
    Minds,
    /// Who sees and hears whom, what the player aims at, what hurts, what breaks, and the poses that pull at ragdolls.
    /// These are side by side.
    Senses,
    /// Quests start for what happened. Then paths are searched, with the obstacles of now, and those who walk them
    /// avoid each other. Paths that need to ask physics are searched in [`Scripts`](Self::Scripts) in the original.
    Plans,
    /// Physics: changes that were collected, then the steps. The engine uses all threads for itself.
    Physics,
    /// Scripts run for as long as the settings allow, one after another. Scenes of quests begin, go on and end.
    Scripts,
    /// Feet are put on the ground, sounds follow what makes them, and the HUD learns what is new. These are side by
    /// side.
    Placement,
    /// Actors come nearer or go away, and change how closely they are looked at. Cells are put into the world or taken
    /// out of it, files are asked for, and what nobody needs is dropped. Work that was put off is done, explosions go
    /// on, and stories hear what happened.
    Streaming,
    /// Sky, particles and cloth go on, and rays are answered that can wait. These are side by side, and nobody reads
    /// them before the picture.
    Surroundings,
    /// Limbs come off, trees sway, and the looks of magic and others that end by themselves go on. What was shot begins
    /// to exist, and what has hit is gone. It flies in [`Actors`](Self::Actors).
    Effects,
    /// The picture is drawn from what everything is now, with the menus above it.
    ///
    /// Nothing changes meanwhile. The original already works on the next frame beside it.
    Picture,
}

/// Whether time goes on in the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pace {
    /// It does.
    #[default]
    Running,
    /// A menu stops it. Scripts that wait for a time in menus still go on, and so does what menus need.
    Paused,
}

impl Pace {
    /// How many of the seconds of a frame go by in the world.
    pub const fn of_world(self, seconds: f32) -> f32 {
        match self {
            Self::Running => seconds,
            Self::Paused => 0.0,
        }
    }
}

impl Stage {
    /// All stages in their order.
    pub const ORDER: [Self; 14] = [
        Self::Begin,
        Self::Controls,
        Self::Actors,
        Self::Menus,
        Self::Minds,
        Self::Senses,
        Self::Plans,
        Self::Physics,
        Self::Scripts,
        Self::Placement,
        Self::Streaming,
        Self::Surroundings,
        Self::Effects,
        Self::Picture,
    ];

    /// Whether a frame has this stage.
    ///
    /// While the game is paused, a stage may do less. That is up to its jobs.
    pub const fn runs(self, pace: Pace) -> bool {
        match pace {
            Pace::Running => true,
            Pace::Paused => match self {
                Self::Begin
                | Self::Controls
                | Self::Menus
                | Self::Minds
                | Self::Plans
                | Self::Scripts
                | Self::Placement
                | Self::Streaming
                | Self::Picture => true,
                Self::Actors | Self::Senses | Self::Physics | Self::Surroundings | Self::Effects => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Pace, Stage};

    #[test]
    fn each_stage_comes_once() {
        assert!(Stage::ORDER.is_sorted_by(|a, b| a < b));
        assert_eq!((Stage::ORDER[0], Stage::ORDER[13]), (Stage::Begin, Stage::Picture));
    }

    #[test]
    fn a_menu_stops_the_world_but_not_scripts() {
        let paused = Stage::ORDER.into_iter().filter(|stage| !stage.runs(Pace::Paused));
        let world = [Stage::Actors, Stage::Senses, Stage::Physics, Stage::Surroundings, Stage::Effects];
        assert!(paused.eq(world));
        assert!(Stage::ORDER.into_iter().all(|stage| stage.runs(Pace::Running)));
    }
}
