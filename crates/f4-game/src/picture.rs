//! What a frame gives to those who show it.

use f4_gameplay::{Engine, camera::Eye};
use f4_scene::decals::marks::Marks;
use f4_world::{ReferenceKey, cells::Change};

use crate::{body::Body, day::Day};

/// What there is to see at the end of a frame.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    /// Everything that is in the world now.
    pub engine: &'a Engine,
    /// What happened to cells since the last picture, in its order.
    pub changes: &'a [Change],
    /// The body of the player, if they have one.
    pub body: Option<&'a Body>,
    /// Whether one sees it, and does not look out of its eyes.
    pub shows_body: bool,
    /// The marks of hits.
    pub marks: &'a Marks<ReferenceKey>,
    /// Whether the player came to another place, such as through a door. Then all of it has to be there at once, while
    /// what one walks towards may come a little later.
    pub has_arrived: bool,
    /// From where one sees it.
    pub eye: Eye,
    /// How wide one sees in a picture that is as wide as usual, in degrees.
    pub width: f32,
    /// What the weather does there.
    pub day: &'a Day,
    /// How many seconds went by in the world since the last picture. None do while the game is paused.
    pub seconds: f32,
}

/// Something that shows the game, such as a window.
pub trait Screen {
    /// Why it cannot show anything.
    type Error;

    /// Shows a picture of the game as it is now.
    ///
    /// # Errors
    ///
    /// If that cannot be done, and the game cannot go on without it.
    fn show(&mut self, picture: &Picture<'_>) -> Result<(), Self::Error>;
}
