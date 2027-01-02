//! What happens in the game, and which events tell scripts of it.
//!
//! The parts of the game say what happened with a [`Happening`], and need not know what scripts call it. Events that
//! scripts have to ask for, such as `OnHit`, are not here.

use f4_core::name::Name;

use crate::{Event, Handle, Related, Value};

/// Something that happened to a thing, a person or the player.
///
/// Who did it can be nobody, as nothing says whether that one is still there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Happening {
    /// Something of which scripts only learn that it happened.
    Plain {
        /// What it happened to.
        thing: Handle,
        /// What happened.
        what: Plain,
    },
    /// Something that another reference has to do with.
    With {
        /// What it happened to.
        thing: Handle,
        /// The other one.
        other: Option<Handle>,
        /// What happened.
        what: With,
    },
    /// Something that the player did, or that happened to the player.
    Player(Player),
    /// Somebody begins to die, or is dead.
    Died {
        /// Who.
        victim: Handle,
        /// Who did it, and is told of it once the victim is dead.
        killer: Option<Handle>,
        /// Whether it is over.
        is_dead: bool,
    },
    /// Somebody would have died, but has to stay alive for now.
    Spared {
        /// Who.
        victim: Handle,
        /// Who did it.
        killer: Option<Handle>,
    },
    /// Somebody begins to fight, searches for somebody, or stops.
    CombatChanged {
        /// Who.
        fighter: Handle,
        /// Against whom.
        enemy: Option<Handle>,
        /// 0 for no combat, 1 for a fight, and 2 for a search.
        state: i32,
    },
    /// Somebody loses consciousness, or wakes up.
    ConsciousnessChanged {
        /// Who.
        person: Handle,
        /// Whether that one is unconscious now.
        is_unconscious: bool,
    },
    /// A limb can no longer be used, or can again.
    LimbChanged {
        /// Whose.
        person: Handle,
        /// The value that stands for the condition of the limb.
        limb: Option<Handle>,
        /// Whether it is crippled.
        is_crippled: bool,
        /// Whether it is only damaged so far.
        is_partial: bool,
    },
    /// Somebody gets from one location to another.
    LocationChanged {
        /// Who.
        person: Handle,
        /// The one that they left.
        from: Option<Handle>,
        /// The one where they are.
        to: Option<Handle>,
    },
    /// Somebody uses a spell.
    SpellCast {
        /// Who.
        caster: Handle,
        /// The spell.
        spell: Option<Handle>,
    },
    /// The player tells a follower what to do, or the follower has done it.
    Command {
        /// The follower.
        follower: Handle,
        /// What to do it with.
        target: Option<Handle>,
        /// The number of the command.
        command: i32,
        /// Whether it is done.
        is_done: bool,
    },
    /// An object is damaged so much that it looks different.
    DestructionChanged {
        /// The object.
        object: Handle,
        /// How much it was destroyed before.
        from: i32,
        /// How much it is now.
        to: i32,
    },
    /// A trap begins to touch somebody.
    TrapHit {
        /// The trap.
        trap: Handle,
        /// Who.
        victim: Option<Handle>,
        /// How fast it is there, in the directions of the world.
        velocity: [f32; 3],
        /// Where it touches, in the world.
        position: [f32; 3],
        /// The number of its material.
        material: i32,
        /// Whether it did not touch before.
        is_first: bool,
        /// The number of the way in which it moves.
        motion: i32,
    },
    /// An item changes its owner for caps.
    Sold {
        /// The item.
        item: Handle,
        /// Who sells it.
        seller: Option<Handle>,
    },
    /// An effect of magic begins, or ends.
    ///
    /// Before it begins, it has to [get its scripts](crate::Machine::attach). After its end, the machine has to
    /// [forget](crate::Machine::forget) it.
    Effect {
        /// The effect.
        effect: Handle,
        /// On whom.
        target: Option<Handle>,
        /// From whom.
        caster: Option<Handle>,
        /// Whether it is over.
        is_over: bool,
    },
    /// A radio in the Pip-Boy comes into the range of a transmitter, or gets out of it.
    RadioDetected {
        /// The transmitter.
        transmitter: Handle,
        /// Whether it is in range.
        is_detected: bool,
    },
    /// Something happens to an object that belongs to a workshop. Both are told.
    Workshop {
        /// The workshop.
        workshop: Handle,
        /// The object.
        object: Handle,
        /// What happens.
        what: Workshop,
    },
    /// The player begins to build at a workshop, or stops.
    WorkshopMode {
        /// The workshop.
        workshop: Handle,
        /// Whether it begins.
        is_beginning: bool,
    },
    /// A settler is sent to another settlement.
    SettlerSent {
        /// Who.
        settler: Handle,
        /// The location of the other settlement.
        to: Option<Handle>,
        /// What the settler shall do there, as a keyword.
        reason: Option<Handle>,
    },
}

/// Makes an enum whose variants are events, and a function that gives their names.
macro_rules! named_events {
    ($(#[$about:meta])* $name:ident { $($(#[$doc:meta])* $variant:ident = $event:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($(#[$doc])* $variant,)*
        }

        impl $name {
            /// What scripts call it.
            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $event,)*
                }
            }
        }
    };
}

named_events! {
    /// Something of which scripts only learn that it happened.
    Plain {
        /// Its model is there. This is for all things, also those in a cell that was there before.
        Loaded = "OnLoad",
        /// Its model goes away.
        Unloaded = "OnUnload",
        /// The cell of a thing is there with all that is in it. The last thing in the cell is told first. Deleted ones
        /// are not told.
        CellLoaded = "OnCellLoad",
        /// The cell of a thing is near enough to take part in the game.
        CellAttached = "OnCellAttach",
        /// The cell of a thing is too far away for that.
        CellDetached = "OnCellDetach",
        /// A thing is as it was at first. Its scripts [begin anew](crate::Machine::reset) before.
        Reset = "OnReset",
        /// The player picks something up with the hand.
        Grabbed = "OnGrab",
        /// The player lets it go.
        Released = "OnRelease",
        /// Something is locked or unlocked.
        LockChanged = "OnLockStateChanged",
        /// Something has no power any more.
        PowerLost = "OnPowerOff",
        /// Somebody reads a book. An item that has a number of its own is told, and otherwise the reference.
        Read = "OnRead",
        /// A thing comes to where a script moves it.
        MoveEnded = "OnTranslationComplete",
        /// It is almost there.
        MoveAlmostEnded = "OnTranslationAlmostComplete",
        /// It does not get there.
        MoveFailed = "OnTranslationFailed",
        /// A location is there.
        LocationLoaded = "OnLocationLoaded",
        /// All enemies in a location are dead. It is only told if that is still so.
        LocationCleared = "OnLocationCleared",
        /// A follower is sent away.
        CompanionDismissed = "OnCompanionDismiss",
        /// A follower waits for commands.
        CommandsBegan = "OnCommandModeEnter",
        /// A follower does not wait for commands any more.
        CommandsEnded = "OnCommandModeExit",
        /// Somebody kneels and bleeds, and does not die.
        BleedoutBegan = "OnEnterBleedout",
        /// Somebody begins to sneak.
        SneakingBegan = "OnEnterSneaking",
        /// Somebody waits for those that they lead.
        EscortWaitBegan = "OnEscortWaitStart",
        /// They go on.
        EscortWaitEnded = "OnEscortWaitStop",
        /// The player looks at somebody to talk to them.
        DialogueTargeted = "OnPlayerDialogueTarget",
        /// Somebody notices that the player wants to steal from them.
        PickpocketFailed = "OnPickpocketFailed",
        /// Somebody belongs to another race, and looks like it.
        RaceChanged = "OnRaceSwitchComplete",
        /// A quest begins for the first time. Its aliases are told after it.
        QuestBegan = "OnQuestInit",
        /// A quest begins once more, after its scripts [began anew](crate::Machine::reset). Its aliases are told after it.
        QuestReset = "OnReset",
        /// The quest of an alias begins for the first time.
        AliasBegan = "OnAliasInit",
        /// The quest of an alias begins once more.
        AliasReset = "OnAliasReset",
    }
}

named_events! {
    /// Something that another reference has to do with.
    With {
        /// The other one uses it.
        Activated = "OnActivate",
        /// The other one opens it.
        Opened = "OnOpen",
        /// The other one closes it.
        Closed = "OnClose",
        /// The other one gets into it.
        Entered = "OnTriggerEnter",
        /// The other one gets out of it.
        Left = "OnTriggerLeave",
        /// A trap does not touch the other one any more.
        TrapLeft = "OnTrapHitStop",
        /// The other one gives it power.
        Powered = "OnPowerOn",
        /// Somebody sits down on the other one, or uses it.
        SatDown = "OnSit",
        /// Somebody gets up from it.
        GotUp = "OnGetUp",
        /// The other one gets up from this piece of furniture.
        FurnitureLeft = "OnExitFurniture",
    }
}

named_events! {
    /// What happens to an object of a workshop.
    Workshop {
        /// It is built.
        Placed = "OnWorkshopObjectPlaced",
        /// It is somewhere else.
        Moved = "OnWorkshopObjectMoved",
        /// The player takes it to move it.
        Grabbed = "OnWorkshopObjectGrabbed",
        /// It is destroyed.
        Destroyed = "OnWorkshopObjectDestroyed",
        /// It is whole again.
        Repaired = "OnWorkshopObjectRepaired",
    }
}

/// Something that the player did, or that happened to the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Player {
    /// A game is loaded.
    LoadedGame,
    /// The player begins to swim.
    Swam,
    /// The player has built this robot.
    BuiltRobot(Option<Handle>),
    /// The player has changed a part of a robot: of which one, and the new part.
    ChangedRobot(Option<Handle>, Option<Handle>),
    /// The player has changed an item: the form of it, and the new part.
    ChangedItem(Option<Handle>, Option<Handle>),
    /// The player gets into this vertibird.
    EnteredVertibird(Option<Handle>),
    /// The player has fallen this far and is hurt.
    Fell(f32),
    /// The player has used this weapon.
    Fired(Option<Handle>),
    /// The player has healed this follower.
    HealedFollower(Option<Handle>),
    /// The player uses this workbench.
    UsedWorkbench(Option<Handle>),
    /// The player can try to convince this one.
    CouldConvince(Option<Handle>),
    /// The player makes the game harder or easier. These are the numbers of the old and the new level.
    ChangedDifficulty(i32, i32),
}

/// The classes of scripts that events name things as.
mod kinds {
    pub const REFERENCE: &str = "ObjectReference";
    pub const ACTOR: &str = "Actor";
    pub const FORM: &str = "Form";
    pub const LOCATION: &str = "Location";
    pub const MOD: &str = "ObjectMod";
    pub const ACTOR_VALUE: &str = "ActorValue";
    pub const KEYWORD: &str = "Keyword";
}

/// A thing as an argument of an event.
fn object(handle: Option<Handle>, class: &str) -> Value {
    handle.map_or(Value::None, |handle| Value::Object { handle, class: Name::new(class) })
}

impl Happening {
    /// The events that tell scripts of it, in their order. `related` gives those who are told of all that happens to a
    /// thing: first the aliases that it fills, and then the effects of magic on it.
    pub fn events(self, player: Handle, related: impl Fn(Handle) -> Vec<Related>) -> Vec<Event> {
        use kinds::{ACTOR, ACTOR_VALUE, FORM, KEYWORD, LOCATION, REFERENCE};

        let event =
            |thing, name, arguments| Event { also: related(thing), ..Event::new(thing, Name::new(name), arguments) };
        let one = match self {
            Self::Plain { thing, what } => event(thing, what.name(), Vec::new()),
            Self::With { thing, other, what } => event(thing, what.name(), vec![object(other, REFERENCE)]),
            Self::Player(what) => event(player, what.name(), what.arguments()),
            Self::Died { victim, killer, is_dead } => {
                let name = if is_dead { "OnDeath" } else { "OnDying" };
                let mut events = vec![event(victim, name, vec![object(killer, ACTOR)])];
                if let Some(killer) = killer.filter(|_| is_dead) {
                    events.push(event(killer, "OnKill", vec![object(Some(victim), ACTOR)]));
                }
                return events;
            }
            Self::Spared { victim, killer } => event(victim, "OnDeferredKill", vec![object(killer, ACTOR)]),
            Self::CombatChanged { fighter, enemy, state } => {
                event(fighter, "OnCombatStateChanged", vec![object(enemy, ACTOR), Value::Integer(state)])
            }
            Self::ConsciousnessChanged { person, is_unconscious } => {
                event(person, "OnConsciousnessStateChanged", vec![Value::Bool(is_unconscious)])
            }
            Self::LimbChanged { person, limb, is_crippled, is_partial } => {
                let name = if is_partial { "OnPartialCripple" } else { "OnCripple" };
                event(person, name, vec![object(limb, ACTOR_VALUE), Value::Bool(is_crippled)])
            }
            Self::LocationChanged { person, from, to } => {
                event(person, "OnLocationChange", vec![object(from, LOCATION), object(to, LOCATION)])
            }
            Self::SpellCast { caster, spell } => event(caster, "OnSpellCast", vec![object(spell, FORM)]),
            Self::Command { follower, target, command, is_done } => {
                let name = if is_done { "OnCommandModeCompleteCommand" } else { "OnCommandModeGiveCommand" };
                event(follower, name, vec![Value::Integer(command), object(target, REFERENCE)])
            }
            Self::DestructionChanged { object, from, to } => {
                event(object, "OnDestructionStageChanged", vec![Value::Integer(from), Value::Integer(to)])
            }
            Self::TrapHit { trap, victim, velocity, position, material, is_first, motion } => {
                let places = velocity.into_iter().chain(position).map(Value::Number);
                let rest = [Value::Integer(material), Value::Bool(is_first), Value::Integer(motion)];
                let arguments = [object(victim, REFERENCE)].into_iter().chain(places).chain(rest);
                event(trap, "OnTrapHitStart", arguments.collect())
            }
            Self::Sold { item, seller } => event(item, "OnSell", vec![object(seller, ACTOR)]),
            Self::Effect { effect, target, caster, is_over } => {
                let name = if is_over { "OnEffectFinish" } else { "OnEffectStart" };
                Event::new(effect, Name::new(name), vec![object(target, ACTOR), object(caster, ACTOR)])
            }
            Self::RadioDetected { transmitter, is_detected } => {
                event(transmitter, "OnPipboyRadioDetection", vec![Value::Bool(is_detected)])
            }
            Self::Workshop { workshop, object: built, what } => {
                let tell = |thing, other| event(thing, what.name(), vec![object(Some(other), REFERENCE)]);
                return vec![tell(workshop, built), tell(built, workshop)];
            }
            Self::WorkshopMode { workshop, is_beginning } => {
                event(workshop, "OnWorkshopMode", vec![Value::Bool(is_beginning)])
            }
            Self::SettlerSent { settler, to, reason } => {
                event(settler, "OnWorkshopNPCTransfer", vec![object(to, LOCATION), object(reason, KEYWORD)])
            }
        };
        vec![one]
    }
}

impl Player {
    /// What scripts call it.
    fn name(self) -> &'static str {
        match self {
            Self::LoadedGame => "OnPlayerLoadGame",
            Self::Swam => "OnPlayerSwimming",
            Self::BuiltRobot(_) => "OnPlayerCreateRobot",
            Self::ChangedRobot(..) => "OnPlayerModRobot",
            Self::ChangedItem(..) => "OnPlayerModArmorWeapon",
            Self::EnteredVertibird(_) => "OnPlayerEnterVertibird",
            Self::Fell(_) => "OnPlayerFallLongDistance",
            Self::Fired(_) => "OnPlayerFireWeapon",
            Self::HealedFollower(_) => "OnPlayerHealTeammate",
            Self::UsedWorkbench(_) => "OnPlayerUseWorkBench",
            Self::CouldConvince(_) => "OnSpeechChallengeAvailable",
            Self::ChangedDifficulty(..) => "OnDifficultyChanged",
        }
    }

    fn arguments(self) -> Vec<Value> {
        use kinds::{ACTOR, FORM, MOD, REFERENCE};

        match self {
            Self::LoadedGame | Self::Swam => Vec::new(),
            Self::BuiltRobot(one) | Self::HealedFollower(one) => vec![object(one, ACTOR)],
            Self::ChangedRobot(robot, part) => vec![object(robot, ACTOR), object(part, MOD)],
            Self::ChangedItem(item, part) => vec![object(item, FORM), object(part, MOD)],
            Self::EnteredVertibird(one) | Self::UsedWorkbench(one) | Self::CouldConvince(one) => {
                vec![object(one, REFERENCE)]
            }
            Self::Fell(distance) => vec![Value::Number(distance)],
            Self::Fired(weapon) => vec![object(weapon, FORM)],
            Self::ChangedDifficulty(from, to) => vec![Value::Integer(from), Value::Integer(to)],
        }
    }
}
