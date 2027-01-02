//! Scripts that wait until the player has travelled.

use std::time::Duration;

use f4_script::{Call, Request, Waiting, native::Severity};

use super::DebugHost;

/// Where a script sends the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal<'a> {
    /// A cell, by its name in the editor.
    Cell(&'a str),
    /// Where a reference is, by its name in the editor.
    Reference(&'a str),
}

/// The script that waits for the player to arrive. There is only one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Travel {
    is_under_way: bool,
    /// Who waits, and how long the player had travelled when the journey began.
    waiting: Option<(Waiting<f32>, Duration)>,
    /// The time since any moment that stays the same. Whoever runs the frame keeps it up to date.
    pub now: Duration,
}

impl Travel {
    /// Lets the script go on that waits, with the seconds that it took. This is for whenever the player comes into another
    /// cell, for whatever reason.
    #[must_use = "the script goes on when the machine gets this"]
    pub fn arrive(&mut self) -> Option<Request> {
        self.is_under_way = false;
        let (waiting, start) = self.waiting.take()?;
        Some(waiting.done(self.now.saturating_sub(start).as_secs_f32()))
    }
}

/// Sends the player somewhere for a script, which waits for that. If they cannot go there, it goes on with 0.
///
/// If there is no reference of that name, the script waits until the player comes into another cell for some other reason.
/// That is so in the original, too.
pub(super) fn begin<E: DebugHost>(call: &mut Call<'_>, game: &mut E, goal: Goal<'_>) -> Waiting<f32> {
    let waiting = call.waiting();
    let (Goal::Cell(name) | Goal::Reference(name)) = goal;
    if name.is_empty() || game.travel().is_under_way {
        call.complain(Severity::Error, "Destination string is empty, or already teleporting");
        game.requests().push(waiting.done(0.0));
        return waiting;
    }
    let travel = game.travel();
    travel.waiting = Some((waiting, travel.now));
    travel.is_under_way = true;
    if !game.go_to(goal) {
        call.complain(Severity::Error, format!("LatentPlayerMover could not find destination reference: {name}"));
        game.travel().is_under_way = false;
    }
    waiting
}
