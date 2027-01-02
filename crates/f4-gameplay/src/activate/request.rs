//! What has to happen because somebody used something.

use f4_forms::{Any, Link, item::Key, sound::Sound, water::Water};
use f4_world::{ActorKey, ReferenceKey, events::Event};
use glam::Vec3;

/// Something that has to happen, for the part of the game that can do it.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Scripts and others are told.
    Tell(Event),
    /// Those who guard something are told that somebody uses it. They only guard it until then.
    TellGuards {
        /// What is guarded.
        thing: ReferenceKey,
        /// Who uses it.
        by: Option<ReferenceKey>,
    },
    /// The user is done with it. What they fight for or ride on depends on it.
    Used {
        /// Who.
        who: ActorKey,
        /// What.
        thing: ReferenceKey,
        /// What they wanted out of it.
        item: Option<Link<Any>>,
        /// How many of it.
        count: i32,
        /// Whether the thing itself did nothing, as scripts want it.
        only_scripts: bool,
    },
    /// The map looks where quests lead, as somebody did something who may be a part of one.
    CheckQuestTargets {
        /// Who.
        who: ActorKey,
    },
    /// Something was used. If somebody did it, spells end that do not last through this, such as invisibility. Then
    /// those are told who wait for that, and the crosshair looks again.
    Finish {
        /// What.
        thing: ReferenceKey,
        /// Who or what used it.
        by: Option<ReferenceKey>,
    },
    /// The crosshair looks again at what is in front of it.
    LookAgain,
    /// The companion who waits for a command gets this as its target, and says something.
    Command {
        /// The target.
        thing: ReferenceKey,
    },
    /// The player says something about a thing, if there is a line for it.
    Say {
        /// What.
        remark: Remark,
        /// About which thing.
        about: ReferenceKey,
    },
    /// The player reads something.
    Show(Notice),
    /// Whoever owns a thing is alarmed, as somebody uses it who may not.
    Trespass {
        /// Who.
        who: ActorKey,
        /// What.
        thing: ReferenceKey,
    },
    /// Somebody stole something, and others may have seen it.
    Steal {
        /// Who.
        who: ActorKey,
        /// Out of what, or from which plant.
        from: ReferenceKey,
        /// What.
        item: Option<Link<Any>>,
        /// How many.
        count: i32,
    },

    /// A sound comes from a thing.
    Sound {
        /// The sound.
        sound: Link<Sound>,
        /// Where.
        at: ReferenceKey,
    },
    /// A sound of a menu, which only the player hears.
    MenuSound(Link<Sound>),
    /// The sound of taking something from a plant: its own, or else that of picking up what one gets, or else one for
    /// everything.
    HarvestSound {
        /// That of the plant.
        own: Option<Link<Sound>>,
        /// What one gets.
        product: Link<Any>,
    },
    /// The sound of a door that somebody goes through. It is only heard if the door has a model and
    /// the sound is not heard already.
    DoorSound {
        /// The sound.
        sound: Link<Sound>,
        /// The door.
        door: ReferenceKey,
    },

    /// Something opens if it is closed, and closes if it is open.
    /// [`Opener`](crate::furnishings::opening::Opener) does it.
    Swing {
        /// What.
        thing: ReferenceKey,
        /// Who does it.
        by: Option<ReferenceKey>,
    },
    /// Something opens or closes, whoever did it.
    SetOpen {
        /// What.
        thing: ReferenceKey,
        /// Whether it is open then.
        is_open: bool,
        /// Whether it is so at once, without moving.
        at_once: bool,
    },
    /// The menu of a container opens.
    OpenContainer {
        /// The container.
        thing: ReferenceKey,
        /// Whether the menu waits until the container is open.
        waits: bool,
    },
    /// The menu opens in which the player picks a lock.
    PickLock {
        /// What is locked.
        thing: ReferenceKey,
    },
    /// Somebody takes something out of a container.
    TakeOut {
        /// Who.
        who: ActorKey,
        /// The container.
        from: ReferenceKey,
        /// What.
        item: Link<Any>,
        /// How many.
        count: i32,
    },
    /// Somebody takes something that lies there.
    Take {
        /// Who.
        who: ActorKey,
        /// What.
        thing: ReferenceKey,
        /// How many of it.
        count: i32,
    },
    /// The player reads a book that lies there.
    Read {
        /// The book.
        book: ReferenceKey,
    },
    /// The player takes a holotape.
    TakeNote {
        /// The holotape.
        note: ReferenceKey,
    },
    /// Somebody gets something from a plant. If it is a leveled list, it is drawn now, for the level of the player.
    Give {
        /// Who.
        who: ActorKey,
        /// What.
        item: Link<Any>,
        /// How many.
        count: u16,
        /// The plant, if it belongs to somebody else. Then the items belong to them too.
        stolen_from: Option<ReferenceKey>,
    },
    /// Quests and statistics are told that the player or a companion took something from a plant.
    Harvested {
        /// Who.
        who: ActorKey,
        /// The plant.
        plant: ReferenceKey,
        /// What.
        product: Link<Any>,
    },
    /// A plant looks different, as nothing is left on it.
    Redraw {
        /// The plant.
        thing: ReferenceKey,
    },
    /// The spell of water works on whoever is in it.
    CastWater {
        /// The kind of water.
        water: Link<Water>,
        /// Where the water is.
        thing: ReferenceKey,
        /// Who used it.
        by: Option<ReferenceKey>,
    },
    /// A radio goes on or off, with its sound.
    SetRadio {
        /// The radio.
        radio: ReferenceKey,
        /// Whether it is on then.
        is_on: bool,
    },

    /// A thing stops talking.
    Hush {
        /// The thing.
        thing: ReferenceKey,
    },
    /// The player turns to a thing that talks. Another greeting has to wait for some time.
    FaceTalker {
        /// The thing.
        thing: ReferenceKey,
    },
    /// A thing talks to the player.
    Talk {
        /// The thing.
        thing: ReferenceKey,
    },
    /// The player says something to a thing that talks, and it answers.
    Address {
        /// The thing.
        thing: ReferenceKey,
    },

    /// The player goes to furniture and sits or lies down. If they can, the camera follows. If it `is_workbench`,
    /// scripts are told that it is used.
    SitDown {
        /// The furniture.
        furniture: ReferenceKey,
        /// Whether it is a workbench.
        is_workbench: bool,
    },
    /// The player does not wait any more, as they get up.
    StopWaiting,
    /// Somebody gets up.
    GetUp {
        /// Who.
        who: ActorKey,
    },
    /// The camera shows the player at furniture. If it `is_workbench`, scripts are told that it is used.
    ShowAtFurniture {
        /// The furniture.
        furniture: ReferenceKey,
        /// Whether it is a workbench.
        is_workbench: bool,
    },
    /// The menu opens in which one chooses how long to sleep.
    Sleep {
        /// The bed.
        bed: ReferenceKey,
    },
    /// The player is asked whether they want to go to jail now.
    AskToServeTime,
    /// A thing plays the animation for being used, if it has one.
    Animate {
        /// The thing.
        thing: ReferenceKey,
    },

    /// Somebody whom the player does not see is behind a door now.
    GoThrough {
        /// Who.
        who: ActorKey,
        /// The door.
        door: ReferenceKey,
    },
    /// Somebody vanishes at a door, and then goes through.
    FadeOut {
        /// Who.
        who: ActorKey,
        /// The door.
        door: ReferenceKey,
    },
    /// The room that is shown on the way through a door appears, or its picture changes if the player is in it.
    ShowWay {
        /// The door.
        door: ReferenceKey,
    },
    /// The player leaves the room that is shown on the way, and is behind the door.
    LeaveWay {
        /// The door.
        door: ReferenceKey,
    },
    /// The player is put somewhere else.
    PlacePlayer(Arrival),
    /// The player opens a door in jail, and so breaks out.
    Escape {
        /// Whether they are out, as the door led somewhere else. Otherwise it begins.
        is_over: bool,
    },
}

/// Where the player comes out of a door.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    /// The other door, whose cell or world it is.
    pub door: ReferenceKey,
    /// Where.
    pub position: Vec3,
    /// How the player is turned, in radians.
    pub angle: Vec3,
    /// Whether the game may be saved on the way.
    pub can_save: bool,
    /// Whether the player walks out of the other door.
    pub walks_out: bool,
}

/// What the player says when they use something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Remark {
    /// About a door or a container.
    DoorOrContainer,
    /// About a terminal.
    Terminal,
    /// About furniture.
    Furniture,
    /// About anything else that does something.
    Activator,
}

/// What the player reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    /// This key opened the lock.
    OpenedWithKey(Link<Key>),
    /// Only this key opens the lock.
    NeedsThisKey(Link<Key>),
    /// Something else opens the lock.
    OpensElsewhere,
    /// Nothing opens the lock.
    CannotBeOpened,
    /// A terminal opens the lock.
    NeedsTerminal,
    /// The player has nothing to pick the lock with.
    HasNoLockpick,
    /// The player cannot pick locks that are so hard.
    LockIsTooHard,
    /// The terminal does not let the player try again yet.
    IsLockedOut,
    /// Only this key opens the terminal.
    TerminalNeedsThisKey(Link<Key>),
    /// The terminal needs a password.
    NeedsPassword,
    /// The player cannot hack terminals that are so hard.
    TerminalIsTooHard,
    /// Somebody else uses it.
    IsInUse,
    /// Not in a fight.
    NotInCombat,
    /// There is no part on the power armor that could be changed.
    NoPowerArmorToModify,
    /// The player has no armor.
    NoArmorToModify,
    /// The player has no weapons.
    NoWeaponsToModify,
}
