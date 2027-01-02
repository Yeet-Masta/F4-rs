//! What a frame gives to those who show it.

use f4_gameplay::{Engine, debris::Instances};
use f4_scene::decals::marks::Marks;
use f4_world::{ReferenceKey, cells::Change};

use crate::{day::Day, viewpoint::Viewpoint};

/// What there is to see at the end of a frame.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    /// Everything that is in the world now.
    pub engine: &'a Engine,
    /// What happened to cells since the last picture, in its order.
    pub changes: &'a [Change],
    /// The marks of hits.
    pub marks: &'a Marks<ReferenceKey>,
    /// Whether the player came to another place, such as through a door. Then all of it has to be there at once, while
    /// what one walks towards may come a little later.
    pub has_arrived: bool,
    /// Where the eyes are.
    pub viewpoint: Viewpoint,
    /// What the weather does there.
    pub day: &'a Day,
    /// How many seconds went by in the world since the last picture. None do while the game is paused.
    pub seconds: f32,
}

/// Something that shows the game, such as a window.
pub trait Screen {
    /// Why it cannot show anything.
    type Error;

    /// Takes the debris for the [picture](Self::show) that comes next. Who does not draw any need not care.
    fn take_debris(&mut self, _debris: &[Instances<'_>]) {}

    /// Shows a picture of the game as it is now.
    ///
    /// # Errors
    ///
    /// If that cannot be done, and the game cannot go on without it.
    fn show(&mut self, picture: &Picture<'_>) -> Result<(), Self::Error>;
}
