//! What the game asks of scripts.
//!
//! Every part of the game adds to one list of [`Request`]s, and the machine takes them in that order when its turn
//! comes in the frame. So no script ever runs in the middle of something else.

use std::fmt;

use f4_core::name::Name;

use crate::{Handle, Value};

/// A script that runs, with all functions that it is in.
///
/// Saves have these numbers, so somebody who waits can be found again after loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackId(pub u32);

impl fmt::Display for StackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Something that the game asks of scripts.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Tells scripts that something happened.
    Event(Event),
    /// Runs a function.
    Run(Run),
    /// Lets a script go on that [waits](crate::Waiting).
    Return {
        /// The script. If it is gone, nothing happens.
        stack: StackId,
        /// What the function gives that it waited for.
        value: Value,
    },
}

/// Something that happened, for the scripts on one thing.
///
/// It goes by name, so mods can have events that the game does not know. Scripts without a function of that name do
/// not notice. Who wants to be told about what is a matter of whoever sends it.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// What it happened to.
    pub target: Handle,
    /// Tells only the script of this class, which asked for it. Otherwise all scripts on the target are told, and those
    /// who listen to it from elsewhere.
    pub class: Option<Name>,
    /// The name of the event, such as `OnActivate`.
    pub name: Name,
    /// What the event says.
    pub arguments: Vec<Value>,
    /// Other things whose scripts are told after that, in this order.
    pub also: Vec<Related>,
}

/// Something that gets the events of something else, without having asked for it: an alias that a reference fills, or an
/// effect of magic that works on somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Related {
    /// Whose scripts are told.
    pub target: Handle,
    /// Whether the event also says what it happened to, before everything else. Aliases for many references need that.
    pub names_sender: bool,
}

impl Event {
    /// An event for all scripts on one thing.
    pub fn new(target: Handle, name: Name, arguments: Vec<Value>) -> Self {
        Self { target, class: None, name, arguments, also: Vec::new() }
    }
}

/// A function that the game wants to run, such as what belongs to a stage of a quest.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// What the script is on, or nothing for a global function.
    pub target: Option<Handle>,
    /// The class of the script.
    pub class: Name,
    /// The name of the function.
    pub function: Name,
    /// What it is given.
    pub arguments: Vec<Value>,
    /// Names the answer, if the game waits for the end of the function.
    pub ticket: Option<Ticket>,
}

/// Says which [`Run`] ended. Whoever asks chooses the number, and keeps it in saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ticket(pub u32);

/// The end of a function that the game waited for.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    /// Which one.
    pub ticket: Ticket,
    /// What it gave.
    pub value: Value,
}
