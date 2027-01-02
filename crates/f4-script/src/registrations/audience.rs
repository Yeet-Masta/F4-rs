//! Who wants to know what the player does.

use super::{Listener, REFERENCE, object};
use crate::{Handle, Request, Value};

/// Something that the player does, which everybody is told who has asked for this kind. Times are in days since the
/// beginning of the calendar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayerEvent {
    /// The player goes to sleep.
    SleepBegan {
        /// When.
        begin: f32,
        /// When the player wants to get up.
        end: f32,
        /// Where.
        bed: Option<Handle>,
    },
    /// The player gets up.
    SleepEnded {
        /// Whether that was before the time.
        was_interrupted: bool,
        /// Where.
        bed: Option<Handle>,
    },
    /// The player sits down to wait.
    WaitBegan {
        /// When.
        begin: f32,
        /// When the player wants to go on.
        end: f32,
    },
    /// The player does not wait any more.
    WaitEnded {
        /// Whether that was before the time.
        was_interrupted: bool,
    },
    /// The player comes to another place at once.
    Teleported,
}

/// Scripts that are told what the player does, until they do not want it any more.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Audience {
    /// Who wants to know when the player sleeps.
    pub sleep: Crowd,
    /// Who wants to know when the player waits.
    pub wait: Crowd,
    /// Who wants to know when the player teleports.
    pub teleport: Crowd,
}

impl Audience {
    /// Tells everybody who has asked for it what the player does.
    pub fn tell(&self, what: PlayerEvent, requests: &mut Vec<Request>) {
        let (crowd, event, arguments) = match what {
            PlayerEvent::SleepBegan { begin, end, bed } => {
                let arguments = vec![Value::Number(begin), Value::Number(end), object(bed, REFERENCE)];
                (&self.sleep, "OnPlayerSleepStart", arguments)
            }
            PlayerEvent::SleepEnded { was_interrupted, bed } => {
                (&self.sleep, "OnPlayerSleepStop", vec![Value::Bool(was_interrupted), object(bed, REFERENCE)])
            }
            PlayerEvent::WaitBegan { begin, end } => {
                (&self.wait, "OnPlayerWaitStart", vec![Value::Number(begin), Value::Number(end)])
            }
            PlayerEvent::WaitEnded { was_interrupted } => {
                (&self.wait, "OnPlayerWaitStop", vec![Value::Bool(was_interrupted)])
            }
            PlayerEvent::Teleported => (&self.teleport, "OnPlayerTeleport", Vec::new()),
        };
        requests.extend(crowd.0.iter().map(|listener| listener.tell(event, arguments.clone())));
    }

    /// Lets a script no longer know anything.
    pub(super) fn unregister_all(&mut self, listener: Listener) {
        for crowd in [&mut self.sleep, &mut self.wait, &mut self.teleport] {
            crowd.unregister(listener);
        }
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        let Self { sleep, wait, teleport } = self;
        [sleep, wait, teleport].into_iter().flat_map(|crowd| &mut crowd.0)
    }
}

/// Scripts that are told something, each once, in this order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crowd(Vec<Listener>);

impl Crowd {
    /// Adds a script, if it is not there.
    pub fn register(&mut self, listener: Listener) {
        if !self.0.contains(&listener) {
            self.0.push(listener);
        }
    }

    /// Removes a script. The last one takes its place.
    pub fn unregister(&mut self, listener: Listener) {
        if let Some(place) = self.0.iter().position(|&other| other == listener) {
            self.0.swap_remove(place);
        }
    }
}
