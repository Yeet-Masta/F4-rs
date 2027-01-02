//! What the player tells a companion to do.
//!
//! - [`Target::command`] is what a companion is told if the player points at something.
//! - [`Commanding`] is the companion who waits, and what they are told. It asks [`Companions`] for what follows.

use f4_ai::packages::choose::CommandKind;
use f4_core::settings::settings;
use f4_world::{ActorKey, ReferenceKey};

settings! {
    /// How a companion is helped up.
    pub struct HealSettings {
        /// How long somebody lies there after they got a stimpak, in seconds.
        rest: f32 = Game("fEssentialStimpakTime", 2.0),
    }
}

/// The companion who waits for a command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Companion {
    /// Whether they are told where to work in a settlement.
    pub gets_work: bool,
    /// Whether they lie on the ground, badly hurt.
    pub is_down: bool,
    /// Whether they obey somebody else, as who was summoned does.
    pub is_commanded: bool,
}

/// What the player points at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// What it is.
    pub kind: TargetKind,
    /// Whether it is so close that the player can use it themselves.
    pub is_close: bool,
    /// Whether people can work at it in a settlement.
    pub gives_work: bool,
}

/// Kinds of things, by what a companion can do with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TargetKind {
    /// Nothing at all.
    Nothing,
    /// None of the others. Companions go there.
    #[default]
    Other,
    /// An activator or a plant.
    Usable,
    /// A door, furniture or a terminal.
    Fixed,
    /// Power armor.
    PowerArmor,
    /// A container, or something that one can take. Keys are not among them.
    Takeable,
    /// Somebody.
    Person(Person),
}

/// Somebody at whom the player points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Person {
    /// Whether it is the companion who waits.
    pub is_companion: bool,
    /// Whether they would do the player a favor.
    pub does_favors: bool,
    /// Whether they do what the player told them.
    pub has_command: bool,
    /// Whether they wait for the player.
    pub waits: bool,
    /// Whether they go after the player, or do what they do by themselves when they follow somebody.
    pub follows: bool,
    /// Whether they lie on the ground, badly hurt.
    pub is_down: bool,
    /// Whether the player can help them up.
    pub can_be_healed: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether the player should attack them.
    pub is_hostile: bool,
    /// Whether they are a mount with a free seat.
    pub has_free_seat: bool,
}

impl Target {
    /// What a companion is told to do here. Without one it is what the player can ask somebody for.
    ///
    /// `is_commanded` is whether the player obeys somebody themselves.
    pub fn command(&self, companion: Option<&Companion>, is_commanded: bool) -> Option<CommandKind> {
        if companion.is_some_and(|companion| companion.gets_work) {
            return self.work();
        }
        let command = match self.kind {
            TargetKind::Person(person) if person.is_down || companion.is_some_and(|other| other.is_down) => {
                // Help comes also from who obeys somebody else.
                let is_asked = person.is_companion || companion.is_none();
                return (is_asked && person.can_be_healed).then_some(CommandKind::Heal);
            }
            TargetKind::Person(person) => self.command_about(&person, companion.is_some()),
            TargetKind::Takeable => Some(CommandKind::Retrieve),
            TargetKind::Nothing | TargetKind::Other => Some(CommandKind::Move),
            TargetKind::Usable | TargetKind::Fixed | TargetKind::PowerArmor if self.is_close => None,
            TargetKind::Usable | TargetKind::Fixed => Some(CommandKind::Inspect),
            TargetKind::PowerArmor => Some(CommandKind::Enter),
        };
        let obeys = is_commanded || companion.is_some_and(|companion| companion.is_commanded);
        if obeys { None } else { command }
    }

    /// Where somebody is told to work.
    fn work(&self) -> Option<CommandKind> {
        match self.kind {
            TargetKind::Person(_) => None,
            TargetKind::Nothing => Some(CommandKind::Move),
            TargetKind::Takeable => Some(CommandKind::Assign),
            // They go there if they cannot work there.
            TargetKind::Fixed | TargetKind::PowerArmor if !self.gives_work => Some(CommandKind::Move),
            TargetKind::Other | TargetKind::Usable | TargetKind::Fixed | TargetKind::PowerArmor => {
                self.gives_work.then_some(CommandKind::Assign)
            }
        }
    }

    fn command_about(&self, person: &Person, has_companion: bool) -> Option<CommandKind> {
        if !has_companion {
            return person.does_favors.then_some(CommandKind::Call);
        }
        if person.is_companion {
            return Some(if !person.has_command {
                CommandKind::Call
            } else if !person.waits && person.follows {
                CommandKind::Stay
            } else {
                CommandKind::Follow
            });
        }
        if self.is_close {
            None
        } else if person.is_dead {
            Some(CommandKind::Retrieve)
        } else if person.is_hostile {
            Some(CommandKind::Attack)
        } else if person.has_free_seat {
            Some(CommandKind::Ride)
        } else {
            Some(CommandKind::Inspect)
        }
    }
}

/// The companion who waits for a command, and what they are told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Commanding {
    /// Who waits.
    pub companion: Option<ActorKey>,
    /// What the command is about.
    pub target: Option<ReferenceKey>,
    /// What they are told. The HUD shows it.
    pub kind: Option<CommandKind>,
}

/// Something that follows from commands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Scripts hear that somebody does not wait for commands any more.
    TellLeft(ActorKey),
    /// Somebody looks for a package, at once.
    ChoosePackage(ActorKey),
    /// It is worked out again whether somebody ignores fights because of their package.
    CheckIgnoresFights(ActorKey),
    /// Somebody gives their attention to the player.
    Attend(ActorKey),
    /// They drop what they carry for the player, as a dog does.
    DropFound(ActorKey),
    /// Scripts hear that somebody waits for commands.
    TellEntered(ActorKey),
    /// What can be done with the thing that the player looks at is found out again.
    TellPickedChanged,
    /// The HUD shows another command.
    Show(Option<CommandKind>),
    /// The player says nothing more.
    StopTalking,
    /// The player says a command.
    Say(Option<CommandKind>, Option<ActorKey>),
    /// Scripts hear of a command.
    TellGiven {
        /// Who gets it.
        companion: ActorKey,
        /// What it is about.
        target: Option<ReferenceKey>,
        /// What they do.
        kind: Option<CommandKind>,
    },
    /// Somebody says that they do not do it.
    Refuse(ActorKey),
    /// They are done with their command.
    StopCommand(ActorKey),
    /// They begin to do it.
    Begin {
        /// Who does it.
        companion: ActorKey,
        /// What it is about.
        target: ReferenceKey,
        /// What they do.
        kind: Option<CommandKind>,
    },
    /// The player uses somebody, and scripts hear of it.
    Use(ActorKey),
    /// Somebody says that they do it.
    Agree(ActorKey),
    /// The player is busy with healing somebody, or not any more.
    SetHealing(bool),
    /// The player gives somebody what heals them.
    GiveStimpak(ActorKey),
    /// The player moves to heal somebody, if there is an animation for it.
    PlayHealing(ActorKey),
    /// Somebody takes the stimpak.
    TakeStimpak(ActorKey),
    /// Somebody gets up after so many seconds.
    GetUpAfter(ActorKey, f32),
    /// Scripts hear that somebody was healed.
    TellHealed(ActorKey),
}

/// A companion or somebody else who can get commands, and the things around them.
pub trait Companions {
    /// Whether somebody is awake enough to look for another package.
    fn is_active(&self, actor: ActorKey) -> bool;

    /// What they are told about something.
    fn command(&self, companion: Option<ActorKey>, target: Option<ReferenceKey>) -> Option<CommandKind>;

    /// Whether something was deleted or disabled by now.
    fn is_gone(&self, target: ReferenceKey) -> bool;

    /// Whether somebody would do something with it.
    fn would_do(&self, companion: ActorKey, target: ReferenceKey) -> bool;

    /// Whether they have a command that they follow.
    fn follows_command(&self, companion: ActorKey) -> bool;

    /// Whether somebody has something that heals them.
    fn has_stimpak(&self, actor: ActorKey) -> bool;

    /// Does something, and says whether it worked.
    fn act(&mut self, order: Order) -> bool;
}

impl Commanding {
    /// Lets somebody else wait for commands, or nobody.
    pub fn choose(&mut self, companion: Option<ActorKey>, others: &mut impl Companions) {
        if companion != self.companion {
            if let Some(before) = self.companion {
                others.act(Order::TellLeft(before));
                if others.is_active(before) {
                    others.act(Order::ChoosePackage(before));
                    others.act(Order::CheckIgnoresFights(before));
                }
            }
            self.companion = companion;
            match companion {
                Some(companion) => {
                    for order in [Order::Attend, Order::DropFound, Order::CheckIgnoresFights, Order::TellEntered] {
                        others.act(order(companion));
                    }
                }
                None => {
                    self.target = None;
                    self.set_kind(None, others);
                }
            }
        }
        others.act(Order::TellPickedChanged);
    }

    /// Finds out what the companion is told about something, and shows it.
    pub fn consider(&mut self, target: Option<ReferenceKey>, others: &mut impl Companions) {
        let kind = others.command(self.companion, target);
        self.set_kind(kind, others);
    }

    fn set_kind(&mut self, kind: Option<CommandKind>, others: &mut impl Companions) {
        if kind != self.kind {
            self.kind = kind;
            others.act(Order::Show(kind));
        }
    }

    /// The player says the command. If they have no words for it, the companion does it at once.
    pub fn say(&self, others: &mut impl Companions) {
        others.act(Order::StopTalking);
        if others.act(Order::Say(self.kind, self.companion)) {
            return;
        }
        let Some(companion) = self.companion else { return };
        others.act(Order::TellGiven { companion, target: self.target, kind: self.kind });
        if let Some(target) = self.target {
            if others.is_gone(target) {
                others.act(Order::Refuse(companion));
                others.act(Order::StopCommand(companion));
            } else if others.would_do(companion, target) {
                others.act(Order::Begin { companion, target, kind: self.kind });
            }
            if target == companion.into() {
                others.act(Order::Use(companion));
            }
        }
        if others.follows_command(companion) {
            others.act(Order::Agree(companion));
        }
    }

    /// The player helps somebody up. `hurt` is who lies there.
    pub fn begin_healing(&mut self, hurt: ActorKey, others: &mut impl Companions, settings: &HealSettings) {
        others.act(Order::SetHealing(true));
        others.act(Order::GiveStimpak(hurt));
        self.choose(Some(hurt), others);
        self.say(others);
        if !others.act(Order::PlayHealing(hurt)) {
            self.finish_healing(others, settings);
        }
        others.act(Order::TellHealed(hurt));
    }

    /// Who was helped up takes what heals them. Gives back whether they had something.
    pub fn finish_healing(&mut self, others: &mut impl Companions, settings: &HealSettings) -> bool {
        // The original fails if nobody is there any more.
        let healed = self.companion.filter(|&companion| others.has_stimpak(companion));
        if let Some(healed) = healed {
            others.act(Order::TakeStimpak(healed));
            others.act(Order::GetUpAfter(healed, settings.rest));
        }
        others.act(Order::SetHealing(false));
        self.choose(None, others);
        healed.is_some()
    }
}
