//! What a controller tells the one whom it moves, and when.
//!
//! What happens in a frame is not told at once, as that could change the controller while its parts still run. The
//! messages wait in a [`Mailbox`] until the frame is over.

use f4_core::crc::crc32;
use f4_forms::{Any, FormId, Link};
use f4_navigation::{controller::trip::News, follow::Course, walk::correction::Correction};
use f4_save::Text;
use glam::Vec3;

use super::errand::Errand;
use crate::movement::agents::{saved::Spot, warp::Arrival};

/// Something that somebody has to know, or to do, as their controller cannot.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// They do not get ahead.
    Blocked,
    /// They ran into somebody.
    RanInto(Option<FormId>),
    /// Something new about their path.
    Path(News<Errand, Course>),
    /// They come close to a door that they will go through.
    ApproachesDoor(Option<Link<Any>>),
    /// They are at a door, and go through it.
    UsesDoor(Option<Link<Any>>),
    /// They jump.
    Jump(Jump),
    /// They are somewhere else from now on.
    Warp(Arrival),
    /// They are somewhere else, and after that in another place, until one of them does not work.
    WarpAlong(Vec<Arrival>),
    /// They play an animation that moves them.
    Play(Box<Play>),
    /// Their legs change the direction in which they walk.
    Legs(Legs),
    /// They have a new path, and whoever asked for it can still change what is asked for. This one does not wait.
    Renew {
        /// What they asked for.
        errand: Errand,
        /// What was found.
        course: Course,
    },
    /// They are put to another place on a path in a fight.
    FightWarp,
}

/// A jump on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jump {
    /// How high it is.
    pub height: f32,
    /// Whether somebody lands closer than at the next point of their path if that is too far.
    pub is_limited: bool,
}

/// An animation that somebody is to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    /// The form that names it.
    pub idle: FormId,
    /// What is to come of it.
    pub correction: Option<Correction>,
    /// The animation itself, if the form has more than one.
    pub name: Text,
    /// Tells who wants to know when it is over from others who do. Nothing if nobody does.
    pub listener: Option<u32>,
}

/// How legs change the direction in which they walk. Headings are seen from the body, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Legs {
    /// They keep this one, until they get the next one.
    Keep(f32),
    /// They blend into this one.
    BlendInto(f32),
    /// They walk as usual again.
    #[default]
    Release,
    /// They turn through all directions between.
    Turn,
}

impl Legs {
    /// The number of what they do in saves, and the heading.
    pub(super) fn parts(self) -> (u32, f32) {
        match self {
            Self::Keep(heading) => (0, heading),
            Self::BlendInto(heading) => (1, heading),
            Self::Release => (2, 0.0),
            Self::Turn => (4, 0.0),
        }
    }

    /// What the number in a save means. A number that stands for nothing leaves the legs as they are.
    pub(super) fn from_parts(number: u32, heading: f32) -> Self {
        match number {
            // An old way to keep a direction.
            0 | 3 => Self::Keep(heading),
            1 => Self::BlendInto(heading),
            4 => Self::Turn,
            _ => Self::Release,
        }
    }
}

/// What kind a [`Message`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MessageKind {
    /// [`Message::Blocked`].
    Blocked,
    /// [`Message::RanInto`].
    RanInto,
    /// [`News::New`].
    NewPath,
    /// [`News::Arrived`].
    PathComplete,
    /// [`News::Failed`].
    PathFailed,
    /// [`News::Fixed`].
    FixedPath,
    /// [`Message::ApproachesDoor`].
    ApproachesDoor,
    /// [`Message::UsesDoor`].
    UsesDoor,
    /// [`Message::Jump`].
    Jump,
    /// [`Message::Warp`].
    Warp,
    /// [`Message::WarpAlong`].
    WarpAlong,
    /// [`Message::Play`].
    Play,
    /// [`Message::Legs`].
    Legs,
    /// [`Message::Renew`].
    Renew,
    /// [`Message::FightWarp`].
    FightWarp,
}

impl MessageKind {
    /// All of them.
    pub const ALL: [Self; 15] = [
        Self::Blocked,
        Self::RanInto,
        Self::NewPath,
        Self::PathComplete,
        Self::PathFailed,
        Self::FixedPath,
        Self::ApproachesDoor,
        Self::UsesDoor,
        Self::Jump,
        Self::Warp,
        Self::WarpAlong,
        Self::Play,
        Self::Legs,
        Self::Renew,
        Self::FightWarp,
    ];

    /// The name that it has in the original.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Blocked => "MovementMessageBlocked",
            Self::RanInto => "MovementMessageActorCollision",
            Self::NewPath => "MovementMessageNewPath",
            Self::PathComplete => "MovementMessagePathComplete",
            Self::PathFailed => "MovementMessagePathFailed",
            Self::FixedPath => "MovementMessageSetStaticPath",
            Self::ApproachesDoor => "MovementMessageApproachingDoor",
            Self::UsesDoor => "MovementMessageActivateDoor",
            Self::Jump => "MovementMessageJump",
            Self::Warp => "MovementMessageWarpToLocation",
            Self::WarpAlong => "MovementMessageWarpToMultiple",
            Self::Play => "MovementMessagePlayIdle",
            Self::Legs => "MovementMessageFreezeDirection",
            Self::Renew => "MovementMessageNewPathImmediate",
            Self::FightWarp => "CombatPathMovementMessage",
        }
    }

    /// The number by which those who want to hear of it know it. It comes from its name.
    ///
    /// For two kinds, the original takes the length of the name by mistake. Saves have that, so it stays.
    pub fn number(self) -> u32 {
        match self {
            Self::RanInto | Self::Jump => self.name().len() as u32,
            _ => crc32(0, self.name().bytes()),
        }
    }

    /// The number that it has in saves. Only a warp in a fight has another one there, as it is one of several events that
    /// fights could have.
    pub fn saved_number(self) -> u32 {
        const EVENT: [&str; 2] = ["CombatPathMovementMessageEvent", "CombatPathTeleportEvent"];
        match self {
            Self::FightWarp => EVENT.into_iter().fold(0, |number, name| number ^ crc32(0, name.bytes())),
            _ => self.number(),
        }
    }

    /// The kind with a number in saves.
    pub fn from_saved_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.saved_number() == number)
    }
}

impl Message {
    /// What kind it is.
    pub fn kind(&self) -> MessageKind {
        match self {
            Self::Blocked => MessageKind::Blocked,
            Self::RanInto(_) => MessageKind::RanInto,
            Self::Path(News::New { .. }) => MessageKind::NewPath,
            Self::Path(News::Arrived { .. }) => MessageKind::PathComplete,
            Self::Path(News::Failed { .. }) => MessageKind::PathFailed,
            Self::Path(News::Fixed(_)) => MessageKind::FixedPath,
            Self::ApproachesDoor(_) => MessageKind::ApproachesDoor,
            Self::UsesDoor(_) => MessageKind::UsesDoor,
            Self::Jump(_) => MessageKind::Jump,
            Self::Warp(_) => MessageKind::Warp,
            Self::WarpAlong(_) => MessageKind::WarpAlong,
            Self::Play(_) => MessageKind::Play,
            Self::Legs(_) => MessageKind::Legs,
            Self::Renew { .. } => MessageKind::Renew,
            Self::FightWarp => MessageKind::FightWarp,
        }
    }
}

/// A warp that waits between other messages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaitingWarp {
    /// The place.
    pub spot: Spot,
    /// How they stand there.
    pub angles: Vec3,
    /// How many of the other messages come before it.
    pub after: u32,
}

/// Whether the messages that are left still matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Delivery {
    /// They do.
    GoesOn,
    /// They do not, as somebody is gone, or has a new controller now.
    Ends,
}

/// The messages that wait for the end of a frame.
///
/// Most warps are kept beside the others. That does not change the order in which all of them are told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mailbox {
    /// All but these warps. Old saves can have gaps between them.
    pub(super) messages: Vec<Option<Message>>,
    pub(super) warps: Vec<WaitingWarp>,
}

impl Mailbox {
    /// Lets a message wait.
    pub fn post(&mut self, message: Message) {
        self.messages.push(Some(message));
    }

    /// Lets a warp wait.
    pub fn post_warp(&mut self, Arrival { spot, angles }: Arrival) {
        let after = u32::try_from(self.messages.len()).unwrap_or(u32::MAX);
        self.warps.push(WaitingWarp { spot, angles, after });
    }

    /// Whether nothing waits.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.warps.is_empty()
    }

    /// Whether a message of this kind waits. Those from [`Self::post_warp`] do not count.
    pub fn has(&self, kind: MessageKind) -> bool {
        self.messages.iter().flatten().any(|message| message.kind() == kind)
    }

    /// Forgets all messages of a kind. Says whether there was any, but of warps it always says so, as the original does.
    ///
    /// Warps after such a message come one earlier among the others then. For [`MessageKind::Warp`], all warps are
    /// forgotten.
    pub fn forget(&mut self, kind: MessageKind) -> bool {
        let before = self.messages.len();
        let mut place = 0;
        while let Some(message) = self.messages.get(place) {
            if message.as_ref().is_some_and(|message| message.kind() == kind) {
                self.messages.remove(place);
                let later = self.warps.iter_mut().filter(|warp| warp.after as usize > place);
                later.for_each(|warp| warp.after -= 1);
            } else {
                place += 1;
            }
        }
        if kind == MessageKind::Warp {
            self.warps.clear();
            return true;
        }
        self.messages.len() < before
    }

    /// Tells all that waits, in the order in which it happened, until somebody says that the rest does not matter. What
    /// is posted meanwhile waits for the next time.
    pub fn deliver(&mut self, mut tell: impl FnMut(&mut Self, Message) -> Delivery) {
        let Self { messages, warps } = std::mem::take(self);
        let mut warps = warps.into_iter().peekable();
        let warp = |warp: WaitingWarp| Message::Warp(Arrival { spot: warp.spot, angles: warp.angles });
        for (place, message) in messages.into_iter().enumerate() {
            while let Some(waiting) = warps.next_if(|warp| warp.after as usize <= place) {
                if tell(self, warp(waiting)) == Delivery::Ends {
                    return;
                }
            }
            if message.is_some_and(|message| tell(self, message) == Delivery::Ends) {
                return;
            }
        }
        for waiting in warps {
            if tell(self, warp(waiting)) == Delivery::Ends {
                return;
            }
        }
    }
}
