//! The kinds of events, with what each of them tells.

use std::sync::Arc;

use f4_forms::{
    Any, FormId, Link, activator::Terminal, actor_value::ActorValue, answer::Answer, cell::Cell, keyword::Keyword,
    magic::MagicEffect, package::Package, part::Part, perk::Perk, person::Person, quest::Quest, scene::Scene,
    world_location::WorldLocation,
};
use glam::Vec3;

use super::{FollowUp, Hit};

/// Makes the enum of all events, and the one of their kinds.
macro_rules! events {
    ($(
        $(#[$doc:meta])*
        $kind:ident $(($content:ty))? $({ $($(#[$field_doc:meta])* $field:ident: $type:ty,)* })?,
    )*) => {
        /// Something that happened.
        ///
        /// Things and people go by their number, and not by a [key](crate::ReferenceKey): they may be gone when somebody
        /// is told, and scripts and quests name them so. What is not known, or already gone when the event is sent, is
        /// `None`.
        ///
        /// The comments say when the original sends each of them.
        #[derive(Clone, Debug, PartialEq)]
        pub enum Event {
            $(
                $(#[$doc])*
                $kind $(($content))? $({ $($(#[$field_doc])* $field: $type,)* })?,
            )*
        }

        /// What kind of [`Event`] it is. Listeners join each kind for itself.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum EventKind {
            $(
                #[doc = concat!("See [`Event::", stringify!($kind), "`].")]
                $kind,
            )*
        }

        impl EventKind {
            /// All kinds, in their order.
            pub const ALL: [Self; [$(stringify!($kind)),*].len()] = [$(Self::$kind),*];
        }

        impl Event {
            /// What kind of event it is.
            pub fn kind(&self) -> EventKind {
                match self {
                    $(Self::$kind { .. } => EventKind::$kind,)*
                }
            }
        }
    };
}

events! {
    // What is done with things.

    /// Somebody uses something, and nothing forbids it. It is sent before anything happens, such as a door that opens.
    /// Somebody who sits down uses the furniture as well, and so does a follower who is told to.
    Activated {
        /// What is used.
        thing: FormId,
        /// Who uses it.
        by: Option<FormId>,
    },
    /// The animation that opens or closes something is over. What belongs to a workshop and has no such animation is open
    /// or closed at once.
    OpenedOrClosed {
        /// What it is, such as a door.
        thing: FormId,
        /// Who did it.
        by: Option<FormId>,
        /// Whether it is open.
        is_open: bool,
    },
    /// Something is locked or unlocked, or its lock is another one.
    LockChanged {
        /// What has the lock.
        thing: FormId,
    },
    /// The player picks something up with the hand, or lets it go.
    Grabbed {
        /// What it is.
        thing: FormId,
        /// Whether the player holds it now.
        is_held: bool,
    },
    /// An object is damaged or repaired so much that it is in another stage of its destruction.
    DestructionChanged {
        /// The object.
        thing: FormId,
        /// The stage before, from 0.
        from: u32,
        /// The stage now.
        to: u32,
    },
    /// Somebody gets into an area that notices it.
    TriggerEntered {
        /// The area.
        trigger: FormId,
        /// Who or what got in.
        by: Option<FormId>,
    },
    /// Somebody is still in such an area. This is sent again and again, but not more often than the setting
    /// `fTriggerEventDelayMS` says. Nobody in the original listens.
    TriggerOccupied {
        /// The area.
        trigger: FormId,
        /// Who or what is in it.
        by: Option<FormId>,
    },
    /// Somebody gets out of such an area, or is gone.
    TriggerLeft {
        /// The area.
        trigger: FormId,
        /// Who or what got out.
        by: Option<FormId>,
    },
    /// A trap begins to touch something, or does not touch it any more.
    TrapTouched {
        /// The trap.
        trap: FormId,
        /// What it touches.
        target: Option<FormId>,
        /// How it touches, or nothing if it stops.
        contact: Option<Contact>,
    },
    /// Something moves to where a script sent it.
    Moved {
        /// What moves.
        thing: FormId,
        /// How far it is.
        journey: Journey,
    },

    // Items.

    /// Items get into a container or somebody's pockets, out of them, or from one to another.
    ItemsMoved {
        /// Who or what had them, or nothing for the world.
        from: Option<FormId>,
        /// Who or what has them, or nothing for the world.
        to: Option<FormId>,
        /// What they are.
        item: Option<Link<Any>>,
        /// How many.
        count: i32,
        /// The reference in the world that it was or is.
        reference: Option<FormId>,
        /// Its own number with the new owner, or 0.
        number: u16,
    },
    /// Somebody puts something on, takes it in the hand or chooses it, or the opposite. Spells and powers are items here.
    Equipped {
        /// Who.
        person: FormId,
        /// What it is.
        item: Link<Any>,
        /// The reference that it was before somebody picked it up, if that still matters.
        reference: Option<FormId>,
        /// Its own number, or 0.
        number: u16,
        /// Whether it is in use now.
        is_equipped: bool,
    },
    /// Somebody buys an item that scripts know.
    Sold {
        /// Who sells it.
        seller: Option<FormId>,
        /// What it is now that the buyer has it.
        item: ItemNumber,
    },
    /// An item gets another number of its own, as it has another owner.
    ItemNumberChanged {
        /// What kind of item it is.
        item: Link<Any>,
        /// Its number before.
        from: ItemNumber,
        /// Its number now. An item that is dropped is a reference again: that one is the owner, with the number 0.
        to: ItemNumber,
    },
    /// The player opens a book, or gets something that is read at once.
    BookRead {
        /// The book, if it is or was in the world.
        reference: Option<FormId>,
        /// What tells it from others, if it is in a container.
        item: ItemNumber,
    },
    /// The player plays a holotape.
    HolotapePlayed {
        /// The holotape, if it was in the world.
        reference: Option<FormId>,
        /// The terminal that plays it, or nothing for the Pip-Boy.
        terminal: Option<FormId>,
        /// What tells it from others that the player has.
        item: ItemNumber,
    },
    /// A program on a holotape says something to scripts.
    HolotapeSpoke {
        /// Who plays it: always the player.
        player: FormId,
        /// The holotape, if it was in the world.
        reference: Option<FormId>,
        /// What tells it from others that the player has.
        item: ItemNumber,
        /// What it says. The program and its scripts agree on that.
        text: Arc<str>,
        /// A number that belongs to it, or 0.
        number: f32,
    },
    /// The player chooses a line in the menu of a terminal, which runs a piece of a script.
    TerminalItemRun {
        /// The terminal that the line is from. It can be another one that the first shows.
        terminal: Link<Terminal>,
        /// The number of the line.
        item: u16,
        /// The terminal in the world.
        reference: Option<FormId>,
        /// What goes on once the script is ready.
        then: FollowUp,
    },

    // Fights, and what becomes of people.

    /// Something is hit.
    Hit(Hit),
    /// Somebody begins to fight, searches for somebody, or stops.
    CombatChanged {
        /// Who.
        fighter: FormId,
        /// Against whom.
        enemy: Option<FormId>,
        /// What they do now.
        state: CombatState,
    },
    /// Somebody begins to die, or is dead.
    Died {
        /// Who.
        victim: FormId,
        /// Who did it.
        killer: Option<FormId>,
        /// Whether it is over.
        is_dead: bool,
    },
    /// Somebody would have died, but a script wants to decide when.
    DeathDeferred {
        /// Who.
        victim: FormId,
        /// Who did it.
        killer: Option<FormId>,
    },
    /// Somebody who cannot die kneels and bleeds.
    BleedoutBegan {
        /// Who.
        person: FormId,
    },
    /// Somebody loses consciousness, or wakes up.
    ConsciousnessChanged {
        /// Who.
        person: FormId,
        /// Whether that one is unconscious now.
        is_unconscious: bool,
    },
    /// A limb can no longer be used, or can again.
    LimbCrippled {
        /// Whose.
        person: FormId,
        /// The value that stands for the condition of the limb.
        limb: Link<ActorValue>,
        /// Whether it is crippled.
        is_crippled: bool,
        /// Whether only a part of the limb is meant. Scripts get another event for that.
        is_partial: bool,
    },
    /// The player gets radiation.
    Irradiated {
        /// Who: always the player.
        person: FormId,
        /// Whether it comes from food or drink.
        is_ingested: bool,
    },

    // Magic.

    /// An effect of magic touches somebody. Whether it does anything to them is not decided yet.
    EffectReceived {
        /// Whom.
        target: FormId,
        /// Who cast it.
        caster: Option<FormId>,
        /// What it does.
        effect: Option<Link<MagicEffect>>,
    },
    /// An effect of magic begins to work on somebody, or ends.
    EffectChanged {
        /// Who cast it.
        caster: Option<FormId>,
        /// On whom it works.
        target: Option<FormId>,
        /// The number of the effect among all that work on that one.
        number: u16,
        /// Whether it works now.
        is_active: bool,
    },
    /// Somebody uses a spell, a power, or what works like one.
    SpellCast {
        /// Who.
        caster: FormId,
        /// What.
        spell: Link<Any>,
    },

    // What people do.

    /// Somebody sits, lies or works at a piece of furniture now, or is up from it.
    FurnitureUsed {
        /// Who.
        person: FormId,
        /// The furniture.
        furniture: FormId,
        /// Whether they begin.
        is_entering: bool,
    },
    /// Somebody gets up, or uses the furniture once more to do so. It is sent instead of [`Activated`](Self::Activated).
    FurnitureLeft {
        /// The furniture.
        furniture: FormId,
        /// Who.
        by: Option<FormId>,
    },
    /// Somebody begins to sneak.
    SneakingBegan {
        /// Who.
        person: FormId,
    },
    /// Somebody who leads others waits for them.
    EscortWaitBegan {
        /// Who.
        person: FormId,
    },
    /// Somebody who waited for others goes on, or leads them no longer.
    EscortWaitEnded {
        /// Who.
        person: FormId,
    },
    /// Somebody gets from one location to another.
    LocationChanged {
        /// Who.
        person: FormId,
        /// The one that they left.
        from: Option<Link<WorldLocation>>,
        /// The one where they are.
        to: Option<Link<WorldLocation>>,
    },
    /// Somebody begins with a package, is done with it, or changes it.
    PackageChanged {
        /// Who.
        person: FormId,
        /// The package.
        package: Link<Package>,
        /// What becomes of it.
        change: PackageChange,
    },
    /// Somebody's animation asks for the next idle.
    IdleWanted {
        /// Who.
        person: FormId,
    },
    /// Somebody belongs to another race, and their model is there.
    RaceChanged {
        /// Who.
        person: FormId,
    },
    /// Somebody notices that the player tries to steal from their pockets.
    PickpocketFailed {
        /// From whom.
        victim: FormId,
    },
    /// An entry of a perk runs a piece of a script.
    PerkEntryRun {
        /// The perk.
        perk: Link<Perk>,
        /// The number of the entry.
        entry: u16,
        /// What the perk is used on.
        target: Option<FormId>,
        /// Who has the perk.
        owner: Option<FormId>,
    },

    // What the player does.

    /// The player falls so far that it hurts.
    PlayerFell {
        /// How much damage it does. Scripts take it for a distance.
        damage: f32,
    },
    /// The player fires a weapon while they do not fight and no enemy is near. It is not sent for each shot.
    PlayerFired {
        /// The weapon.
        weapon: Option<Link<Any>>,
    },
    /// The player begins to swim, or gets up in water.
    PlayerSwam,
    /// The player gets into a vertibird.
    PlayerEnteredVertibird {
        /// The vertibird.
        vertibird: FormId,
    },
    /// The player uses a workbench.
    PlayerUsedWorkbench {
        /// The workbench.
        workbench: FormId,
    },
    /// The player changes a part of a weapon or a piece of armor.
    PlayerModifiedItem {
        /// The weapon or the armor.
        item: Option<Link<Any>>,
        /// The new part.
        part: Option<Link<Part>>,
    },
    /// The player builds a robot.
    PlayerBuiltRobot {
        /// The robot.
        robot: FormId,
    },
    /// The player changes a part of a robot.
    PlayerModifiedRobot {
        /// The robot.
        robot: FormId,
        /// The new part.
        part: Option<Link<Part>>,
    },
    /// The player heals a follower.
    PlayerHealedFollower {
        /// Who is healed.
        follower: FormId,
    },
    /// The player begins to sleep.
    SleepBegan {
        /// When, in days since the game began.
        start: f32,
        /// When the player wants to get up.
        planned_end: f32,
        /// The bed.
        bed: Option<FormId>,
    },
    /// The player gets up.
    SleepEnded {
        /// Whether something woke the player.
        is_interrupted: bool,
        /// The bed.
        bed: Option<FormId>,
    },
    /// The player begins to wait.
    WaitBegan {
        /// When, in days since the game began.
        start: f32,
        /// When it shall be over.
        planned_end: f32,
    },
    /// The player waits no longer, which also comes after sleeping.
    WaitEnded {
        /// Whether something interrupted it.
        is_interrupted: bool,
    },
    /// A number about what the player did is another one.
    StatisticChanged {
        /// The name of the number.
        statistic: Arc<str>,
        /// What it is now.
        value: i32,
    },

    // Followers.

    /// A follower waits for commands.
    CommandsBegan {
        /// Who.
        follower: FormId,
    },
    /// A follower does not wait for commands any more.
    CommandsEnded {
        /// Who.
        follower: FormId,
    },
    /// The player tells a follower what to do.
    CommandGiven {
        /// Who.
        follower: FormId,
        /// What to do it with.
        target: Option<FormId>,
        /// The number of the command.
        command: i32,
    },
    /// A follower has done what the player said.
    CommandCompleted {
        /// Who.
        follower: FormId,
        /// What they did it with.
        target: Option<FormId>,
        /// The number of the command.
        command: i32,
    },
    /// A follower is sent away. Nothing in the original sends this, although scripts would be told.
    CompanionDismissed {
        /// Who.
        companion: FormId,
    },
    /// The player sends a settler to another settlement.
    SettlerSent {
        /// Who.
        settler: FormId,
        /// Where to.
        to: Option<Link<WorldLocation>>,
        /// What the settler shall do there.
        reason: Option<Link<Keyword>>,
    },

    // Talk, scenes and quests.

    /// The player can talk to somebody who takes part in a scene.
    DialogueTargeted {
        /// Who.
        person: FormId,
    },
    /// The player may say something that has to convince somebody.
    SpeechChallengeAvailable {
        /// Who has to be convinced.
        person: FormId,
    },
    /// Somebody begins to say something, or is done. Pieces of scripts run then.
    LineSpoken {
        /// What is said.
        line: Link<Answer>,
        /// Who says it.
        speaker: Option<FormId>,
        /// Whether they begin.
        boundary: Boundary,
        /// The stage that the quest of the line gets.
        stage: Option<u16>,
    },
    /// A scene begins or ends.
    SceneChanged {
        /// The scene.
        scene: Link<Scene>,
        /// Whether it begins.
        boundary: Boundary,
        /// The stage that its quest gets.
        stage: Option<u16>,
        /// What goes on once the script is ready.
        then: FollowUp,
    },
    /// A phase of a scene begins or ends.
    ScenePhaseChanged {
        /// The scene.
        scene: Link<Scene>,
        /// The place of the phase, from 0. Scripts count from 1.
        phase: u32,
        /// Whether it begins.
        boundary: Boundary,
        /// The stage that the quest of the scene gets.
        stage: Option<u16>,
        /// What goes on once the script is ready.
        then: FollowUp,
    },
    /// An action of a scene is over.
    SceneActionEnded {
        /// The scene.
        scene: Link<Scene>,
        /// The number of the action.
        action: u32,
        /// The quest of the scene.
        quest: Link<Quest>,
        /// The number of the alias of that quest who did it.
        alias: u32,
        /// The stage that the quest gets.
        stage: Option<u16>,
        /// What goes on once the script is ready.
        then: FollowUp,
    },
    /// A quest begins for the first time.
    QuestInitialized {
        /// The quest.
        quest: Link<Quest>,
    },
    /// A quest runs, ends, or cannot begin.
    QuestChanged {
        /// The quest.
        quest: Link<Quest>,
        /// What becomes of it.
        change: QuestChange,
    },
    /// An entry of a stage of a quest runs a piece of a script.
    QuestStageSet {
        /// The quest.
        quest: Link<Quest>,
        /// The stage.
        stage: u16,
        /// The place of the entry in the stage.
        entry: u8,
        /// What goes on once the script is ready.
        then: FollowUp,
    },
    /// An entry of a stage of a quest is done. If it had a piece of a script, that is over.
    QuestStageDone {
        /// The quest.
        quest: Link<Quest>,
        /// The stage.
        stage: u16,
        /// The place of the entry in the stage.
        entry: u8,
    },
    /// The story manager has looked for quests that begin with something that happened.
    StoryEventHandled {
        /// The number that it got when it was noted. That counts all of them.
        event: u32,
        /// Whether a quest began.
        has_started_quest: bool,
    },

    // What is there and what is not.

    /// The scripts of a thing have to begin. It is sent for each thing in a cell that is loaded, the last one first.
    ScriptsWanted {
        /// The thing.
        thing: FormId,
    },
    /// The model of a thing is there, or goes away.
    Loaded {
        /// The thing.
        thing: FormId,
        /// Whether it is there.
        is_loaded: bool,
    },
    /// A thing gets into the part of the world around the player, or out of it, because its cell does.
    Attached {
        /// The thing.
        thing: FormId,
        /// Whether it is in.
        is_attached: bool,
    },
    /// Everything in a cell is there.
    CellLoaded {
        /// The cell.
        cell: Link<Cell>,
    },
    /// Everything in a cell is there, and saved decals can be put on it.
    CellReadyForDecals {
        /// The cell.
        cell: Link<Cell>,
    },
    /// Everything that is in a location is there.
    LocationLoaded {
        /// The location.
        location: Link<WorldLocation>,
    },
    /// All enemies in a location are dead, or it has new ones. The location itself knows which.
    LocationCleared {
        /// The location.
        location: Link<WorldLocation>,
    },
    /// A thing is as it was at first.
    Reset {
        /// The thing.
        thing: FormId,
    },
    /// A reference is gone for good. The original tells this of some only, by a flag whose meaning is not known here.
    Deleted {
        /// Its number, which can belong to something else later.
        thing: FormId,
    },
    /// Somebody from a leveled list is another one now.
    PersonReplaced {
        /// The base that they had.
        from: FormId,
        /// The base that they have.
        to: FormId,
    },
    /// A person gets what their templates have.
    TemplatesResolved {
        /// The base of the person.
        person: Link<Person>,
    },
    /// A game was loaded, and everything is there.
    GameLoaded,
}

/// What tells an item from others of its kind in the same container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemNumber {
    /// Who or what has the item and gave it the number.
    pub owner: FormId,
    /// The number, or 0 if nobody needed one yet.
    pub number: u16,
}

/// Whether something begins or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    /// It begins.
    Begin,
    /// It ends.
    End,
}

/// How a trap touches something.
///
/// The original only fills in the material and whether it is the first time: it gives no place and no velocity, and
/// says that it does not know the motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// How fast the trap is there.
    pub velocity: Vec3,
    /// Where it touches.
    pub position: Vec3,
    /// The number of the material.
    pub material: u32,
    /// Whether it did not touch before.
    pub is_first: bool,
    /// The number of the way in which the trap moves, or [`UNKNOWN_MOTION`](Self::UNKNOWN_MOTION).
    pub motion: u32,
}

impl Contact {
    /// The number for a motion that is not known.
    pub const UNKNOWN_MOTION: u32 = 0xffff;
}

/// How far something is that a script moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Journey {
    /// It does not get there, as it has no model, a script stops it or sends it somewhere else.
    Failed,
    /// It is there.
    Complete,
    /// It is almost there.
    AlmostComplete,
}

/// What somebody does about enemies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatState {
    /// Nothing.
    Peaceful,
    /// They fight.
    Fighting,
    /// They search for somebody whom they lost.
    Searching,
}

/// What becomes of a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageChange {
    /// Somebody begins with it.
    Begin,
    /// They are done.
    End,
    /// They change to another one before they are done.
    Change,
}

/// What becomes of a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestChange {
    /// It runs.
    Started,
    /// It does not run any more.
    Stopped,
    /// It should have begun, but one of its aliases found nobody.
    CouldNotStart,
}
