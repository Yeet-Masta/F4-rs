//! What the player tells companions to do.

use f4_forms::{Link, package::Package};
use f4_world::ReferenceKey;

use super::{
    chosen::Chosen,
    errands::{Errands, Marks, Request, Surroundings},
    interruptions::Priority,
};
use crate::packages::inputs::Subject;

macro_rules! commands {
    ($($(#[$doc:meta])* $name:ident)*) => {
        /// What the player can tell somebody to do.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum CommandKind {
            $($(#[$doc])* $name,)*
        }

        impl CommandKind {
            /// All of them, in the order of their numbers in the game, which begin with 1.
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

commands! {
    /// To come here.
    Call
    /// To follow the player.
    Follow
    /// To go somewhere.
    Move
    /// To attack somebody.
    Attack
    /// To look at something.
    Inspect
    /// To get something.
    Retrieve
    /// To stay where they are.
    Stay
    /// To do as they like.
    Release
    /// To heal somebody.
    Heal
    /// To work at something in a settlement.
    Assign
    /// To ride.
    Ride
    /// To get into something, such as power armor.
    Enter
}

/// What keeps people from looking for another package while they do a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blocks {
    /// Nothing does.
    Nothing,
    /// They have to be done with it first.
    UntilDone,
    /// The command does.
    Always,
}

impl CommandKind {
    /// The one with this number. 0 is for none.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?.checked_sub(1)?).copied()
    }

    /// Its number in the game and in saves.
    pub const fn number(self) -> u32 {
        self as u32 + 1
    }

    pub(super) const fn blocks(self) -> Blocks {
        match self {
            Self::Assign | Self::Enter => Blocks::UntilDone,
            Self::Ride => Blocks::Always,
            Self::Call
            | Self::Follow
            | Self::Move
            | Self::Attack
            | Self::Inspect
            | Self::Retrieve
            | Self::Stay
            | Self::Release
            | Self::Heal => Blocks::Nothing,
        }
    }
}

/// From where the player gives commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandMode {
    /// In the world: the companion waits for an order.
    World,
    /// In the workshop of a settlement.
    Workshop,
}

/// What the player told somebody, and whether they listen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    /// What they have to do.
    pub kind: Option<CommandKind>,
    /// The package for it.
    pub package: Option<Chosen>,
    /// Whether they listen to the player now.
    pub mode: Option<CommandMode>,
    /// Seconds for which they stay where the command led them, before they do something else.
    pub stays_for: f32,
}

impl Command {
    /// Forgets what they have to do.
    pub fn clear(&mut self) {
        (self.kind, self.package) = (None, None);
    }

    /// Lets them not stay any longer. Returns whether they did.
    pub(super) fn stop_waiting(&mut self) -> bool {
        let stays = self.stays_for > 0.0;
        if stays {
            self.stays_for = 0.0;
        }
        stays
    }
}

impl<S> Errands<S> {
    /// Lets them listen to the player, or not any more.
    ///
    /// When the workshop closes, they forget what they were told there and look for something to do.
    pub fn set_command_mode<W: Surroundings<State = S>>(&mut self, mode: Option<CommandMode>, world: &mut W) {
        if world.closeness() != super::Closeness::High {
            return;
        }
        let was_in_workshop = self.command.mode == Some(CommandMode::Workshop);
        if mode.is_none() && was_in_workshop {
            self.command.clear();
            // The original looks first, and only then notes that the workshop is closed.
            self.command.mode = Some(CommandMode::Workshop);
            self.reconsider(world);
        }
        self.command.mode = mode;
    }

    /// Sends them somewhere, with the game's package for that. Its place is `goal`, whose number is `id`.
    pub fn go_for_command<W: Surroundings<State = S>>(
        &mut self,
        package: Link<Package>,
        kind: CommandKind,
        goal: (ReferenceKey, f4_forms::FormId),
        world: &mut W,
    ) {
        self.begin_command(package, kind, goal, Subject::Destination, world);
    }

    /// Lets them use something, with the game's package for that.
    pub fn use_for_command<W: Surroundings<State = S>>(
        &mut self,
        package: Link<Package>,
        kind: CommandKind,
        target: (ReferenceKey, f4_forms::FormId),
        world: &mut W,
    ) {
        self.begin_command(package, kind, target, Subject::Commanded, world);
    }

    fn begin_command<W: Surroundings<State = S>>(
        &mut self,
        package: Link<Package>,
        kind: CommandKind,
        (target, id): (ReferenceKey, f4_forms::FormId),
        subject: Subject,
        world: &mut W,
    ) {
        let package = Chosen::Record(package);
        self.end_interruption(false, world);
        self.clear_current(world);
        self.put(package.clone(), Priority::Replaces, world);
        self.set_target(Some(target), world.closeness());
        if world.closeness() == super::Closeness::High {
            (self.command.package, self.command.kind) = (Some(package), Some(kind));
        }
        if let Some(doing) = self.current.as_mut().and_then(|errand| errand.doing.as_mut()) {
            doing.inputs.name_subject(subject, Some(id));
        }
    }

    /// Lets time go by for a command that led them somewhere.
    ///
    /// They stay until the time is over, and then look for something to do. A fight, or to have nothing more to do
    /// there, ends it, too.
    pub fn stay_for_command<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        if self.command.stays_for > 0.0 {
            if world.is_in_fight() && self.command.kind.is_some() {
                self.command.stays_for = 0.0;
            } else {
                self.command.stays_for -= world.timing().seconds;
            }
            if self.command.stays_for <= 0.0 {
                self.command.clear();
                world.request(Request::ForgetDoings);
                self.forget_doings(world.closeness());
                self.marks.insert(Marks::IS_STEP_DONE);
                if !self.look_now(true, world) {
                    self.until_step = 0.0;
                }
            }
        }
        if self.command.kind == Some(CommandKind::Attack) && !world.is_in_fight() && !world.is_player_in_fight() {
            self.command.kind = None;
        }
    }
}
