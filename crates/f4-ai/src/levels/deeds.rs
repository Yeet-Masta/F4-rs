//! What others have to say about people when the attention to them changes, and what they have to do.

use bitflags::bitflags;
use f4_save::actor::Attention;
use f4_world::ActorKey;
use glam::Vec3;

use super::{CellNow, Whereabouts};
use crate::{
    life::{Fading, Flight, LifeState},
    packages::{
        choose::Posture,
        rules::{flags::Flags, kind::Kind},
    },
};

bitflags! {
    /// What is kept of somebody only while the game looks at them closely enough.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Parts: u8 {
        /// For [`Attention::MiddleLow`] and closer. In the original this is one number.
        const LITTLE = 1;
        /// For [`Attention::MiddleHigh`] and closer: furniture, what interrupts them, what they hold, timers, and
        /// [`Life::near`](crate::life::Life::near).
        const MUCH = 1 << 1;
        /// For [`Attention::High`]: whom they notice, what they say, where they look, how they fade, and
        /// [`Life::close`](crate::life::Life::close).
        const ALL = 1 << 2;
        /// Values that are worked out once and then remembered. They go with [`MUCH`](Self::MUCH).
        const REMEMBERED_VALUES = 1 << 3;
    }
}

impl Parts {
    /// What there is for somebody at whom the game looks so closely.
    pub const fn of(attention: Attention) -> Self {
        let much = Self::LITTLE.union(Self::MUCH).union(Self::REMEMBERED_VALUES);
        match attention {
            Attention::High => much.union(Self::ALL),
            Attention::MiddleHigh => much,
            Attention::MiddleLow => Self::LITTLE,
            Attention::Low => Self::empty(),
        }
    }
}

/// What the lists have to know of somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Person {
    /// How they are.
    pub state: LifeState,
    /// Where they are.
    pub place: Whereabouts,
    /// Whether the AI may let them do anything. Scripts can forbid it.
    pub has_ai: bool,
    /// Whether their fight keeps them from thinking for a moment.
    pub is_held_back: bool,
    /// Whether they are disabled.
    pub is_disabled: bool,
    /// Whether they are deleted.
    pub is_deleted: bool,
    /// Whether what they are is still being read from a file.
    pub is_being_read: bool,
    /// Whether their model is being taken away, or the contents of their cell are being read.
    pub is_place_changing: bool,
    /// Whether they are in a plugin, and not made by the game.
    pub is_from_plugin: bool,
    /// Whether they are always there, and not only while their cell is.
    pub is_persistent: bool,
    /// Whether their package is one to [follow](Kind::Follow) or to [escort](Kind::Escort).
    pub keeps_company: bool,
    /// Whether they come back after their death.
    pub rest: Rest,
}

impl Person {
    /// Whether they are dead and have been so for long enough, with nobody near.
    pub fn comes_back(&self) -> bool {
        let is_over = self.rest.respawns && !self.rest.is_essential && self.rest.is_over;
        self.state.is_dead() && self.place.cell == CellNow::Missing && is_over
    }
}

/// What decides whether somebody comes back after their death.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rest {
    /// Whether they come back at all.
    pub respawns: bool,
    /// Whether nobody can kill them.
    pub is_essential: bool,
    /// Whether [enough time](crate::life::ResetGuard) has passed.
    pub is_over: bool,
    /// Whether the area where they are is never reset. Then they wait forever.
    pub is_forbidden: bool,
}

/// A package, as far as it matters here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Package {
    /// What kind it is of.
    pub kind: Kind,
    /// What its plugin says about it, and whether the game runs it.
    pub flags: Flags,
}

/// What interrupts what somebody does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Interrupting {
    /// The kind of its package.
    pub kind: Kind,
    /// Whether the game has made the package.
    pub is_made: bool,
}

/// What somebody does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Errand {
    /// Their package.
    pub package: Option<Package>,
    /// What interrupts it.
    pub interruption: Option<Interrupting>,
}

impl Errand {
    /// The kind of the package that they follow now.
    pub fn running(&self) -> Option<Kind> {
        self.interruption.map(|interruption| interruption.kind).or(self.kind())
    }

    /// The kind of their package, whether something interrupts it or not.
    pub fn kind(&self) -> Option<Kind> {
        self.package.map(|package| package.kind)
    }
}

/// How the body of somebody is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Body {
    /// Whether they have a model.
    pub has_model: bool,
    /// Whether they have a behavior graph.
    pub has_graph: bool,
    /// Whether something controls how they move.
    pub has_mover: bool,
    /// Whether the place of the parts of their dead body is kept, as a ragdoll or as physics.
    pub is_kept: bool,
    /// Whether they are [marked](Deed::MarkDead) as dead.
    pub is_marked_dead: bool,
}

/// What matters of somebody when the attention to them changes. It is asked for again after [`Deed`]s that change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mover {
    /// How they are.
    pub state: LifeState,
    /// Where they are.
    pub place: Whereabouts,
    /// What they do.
    pub errand: Errand,
    /// How their body is.
    pub body: Body,
    /// Whether they wear power armor.
    pub is_in_power_armor: bool,
    /// Whether the game thinks even about those who were placed dead, as it does while it reads some saves.
    pub wakes_placed_dead: bool,
    /// Whether what they are is still being read from a file.
    pub is_being_read: bool,
    /// Whether all forms are being thrown away, as before a save is loaded.
    pub is_world_ending: bool,
    /// Whether they fight.
    pub is_fighting: bool,
    /// Whether they are alert.
    pub is_alert: bool,
    /// Whether they are under arrest.
    pub is_arrested: bool,
    /// Whether they talk with the player.
    pub talks_to_player: bool,
    /// Whether they go on with a package because of the player. Then they choose anew when they are out of sight.
    pub goes_on_for_player: bool,
    /// Whether they still say something, or may not speak yet.
    pub has_voice_timer: bool,
    /// Whether their health is more than 0.
    pub has_health: bool,
    /// Where they are.
    pub position: Vec3,
    /// Whether their place was marked as a bad one.
    pub is_place_bad: bool,
    /// Whether they are only there for now and never saved.
    pub is_temporary: bool,
    /// Whether their path is being followed.
    pub is_walking: bool,
    /// Whether they fly.
    pub flight: Flight,
    /// Whether their race falls from the sky when it dies, so that a death waits.
    pub crashes: bool,
    /// Whether they follow the player.
    pub follows_player: bool,
    /// Whether they follow the player just now, and do not wait.
    pub follows_player_now: bool,
    /// Whether they follow, escort or accompany the player.
    pub keeps_up_with_player: bool,
    /// Whether a quest needs them.
    pub is_for_quest: bool,
    /// Whether the marks of quests on the map [follow them](Deed::UpdateQuestTargets) although they are far away.
    pub updates_quest_targets: bool,
    /// Whether their cell is the inside of a moving elevator.
    pub is_in_elevator: bool,
    /// Whether the cell that they are in belongs to them.
    pub owns_cell: bool,
    /// Whether the player is in a room.
    pub is_player_inside: bool,
    /// Whether they are a guard, whose alarm goes on when nobody looks.
    pub is_guard: bool,
    /// How they are in their furniture or bed.
    pub posture: Posture,
    /// Whether they have furniture.
    pub has_furniture: bool,
    /// Whether their location has a list of who matters in it, and they are in it.
    pub matters_in_location: bool,
    /// Whether they come back after they have died.
    pub respawns: bool,
    /// Whether their values grow with the level of the player, and were not worked out yet.
    pub needs_values: bool,
    /// Whether the target of their package is somebody at whom the game does not look [most closely](Attention::High).
    pub is_leader_away: bool,
    /// Whether their alarm is about somebody who does not trespass any more.
    pub is_trespasser_gone: bool,
    /// Whether they are angry with the player.
    pub is_angry: bool,
    /// What changes how well they can be seen.
    pub fading: Fading,
    /// Whether they are always there, and not only while their cell is.
    pub is_persistent: bool,
    /// Whether the contents of their cell are being read.
    pub is_cell_being_read: bool,
    /// Whether they have a cell.
    pub has_cell: bool,
    /// Whether magic called them, and lets them go now.
    pub is_summoned: bool,
    /// Whether they fetch something that is in the world.
    pub fetches: bool,
    /// Whether they escort the player.
    pub escorts_player: bool,
    /// Whether the target of their package is the player.
    pub targets_player: bool,
}

impl Mover {
    /// Whether their cell is there, or soon will be.
    pub(super) fn has_place(&self) -> bool {
        self.has_cell && (self.is_cell_being_read || self.place.cell != CellNow::Missing)
    }
}

/// Something that somebody has to do for another part of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Look again at whom they fight and what they do it for.
    FindTargetAnew,
    /// Only look whether there is another package for them now.
    CheckPackage,
    /// Do what one does in a frame: move, breathe, drown, die.
    Live,
    /// The same for somebody who does not think.
    LiveWithoutAi,
    /// Recover while the player sleeps, by so much health, condition of limbs, stamina, action points and rads.
    Recover(f32),

    /// Come back to life where they belong, without what they dropped.
    Resurrect,
    /// Take away what they have dropped.
    DeleteDroppedItems,
    /// Take away all that is known of their thinking.
    StopThinking,
    /// Delete them, once nobody looks.
    Delete,
    /// Be deleted for everybody, although they are always there.
    WantDelete,
    /// Count as deleted from now on.
    MarkDeleted,
    /// Disable them.
    Disable {
        /// At once, and not in the next frame.
        at_once: bool,
    },
    /// Take their model away.
    RemoveModel,
    /// Forget everything about them but for what saves have.
    Unload,
    /// Dispel all effects of magic on them.
    DispelAll,
    /// Dispel the effects of what they have and are, such as abilities.
    DispelPermanent {
        /// Those that are only remembered by what they come from as well.
        for_good: bool,
    },
    /// Forget those effects until they are close again.
    UnloadPermanentMagic,

    /// Let the player take again what they wanted to fetch.
    ReleaseFetched,
    /// Stop following a command of the player.
    EndCommand,
    /// Stop where they are.
    Halt,
    /// Make these parts of what is kept of them.
    Make(Parts),
    /// Throw these parts away.
    Forget(Parts),

    /// Look as their kind usually does.
    ShowUsualFace,
    /// Note that the player has last seen them at this hour since the game began. 0 stands for now.
    NoteSeen {
        /// The hour.
        hour: u32,
    },
    /// Note the same in their location, for which [`u32::MAX`] stands for somebody who never comes back.
    NoteSeenInLocation {
        /// The hour.
        hour: u32,
    },
    /// Get out of their furniture at once.
    LeaveFurniture,
    /// Count as standing.
    CountAsStanding,
    /// Get up from their furniture as if an hour had passed.
    FinishGettingUp,
    /// Choose a package.
    ChoosePackage {
        /// Also if it is not time for it yet.
        is_forced: bool,
    },
    /// Join the [living](crate::life::Living) ones close to the player.
    JoinLiving,
    /// Leave them.
    LeaveLiving,
    /// Leave the lists of those who may start to chatter.
    LeaveChatter,
    /// Forget that their place was bad.
    ForgetBadPlace,
    /// Get to a place where they can stand.
    MoveToSafePlace {
        /// Even if they are on their way.
        at_once: bool,
    },
    /// Note where their package has begun.
    NotePackageStart,
    /// Be invisible until the elevator has come.
    HideInElevator,
    /// Forget how their face was.
    ForgetFace,
    /// Draw their weapon.
    DrawWeapon,
    /// Note where they have seen their target last.
    NoteTargetPlace,
    /// End with locking and unlocking the doors of their package.
    FinishDoors,
    /// Hear in their fight that the game looks at them more or less closely.
    TellFighter {
        /// How closely it did.
        from: Attention,
    },
    /// Be marked as dead, as nobody has kept how their body lies. Such a one does not draw a weapon.
    MarkDead,
    /// Move their body in physics to where they are.
    PlaceInPhysics,
    /// Make their ragdoll right again.
    RepairRagdoll,
    /// Be [shown](crate::life::Life::is_in_bleedout_animation) as somebody who is down, or not any more.
    MarkDown(bool),
    /// Work out how transparent they are.
    UpdateTransparency,
    /// Begin with the first step of their package.
    RestartPackage,
    /// Work out some remembered answers: whether they are hurt, and whether they are a ghost.
    UpdateKnown,
    /// Let what moves them know that they are close.
    BeginMoving,
    /// Let what moves them know that they are not.
    EndMoving,
    /// Look for a new path to where they go.
    FindPathAnew,
    /// Have the state of their animations in the next save.
    SaveAnimations,
    /// Have no changes of their values for a time in the next save.
    ForgetTemporaryValues,
    /// Let their death wait until they have come down from the sky.
    HoldDeath,
    /// Let their animations go on.
    UpdateAnimations,
    /// Work out their values by the level of the player.
    WorkOutValues,
    /// Hear of their damaged health, action points and stamina.
    CheckDamagedValues,
    /// Close their eyes.
    CloseEyes,
    /// Become visible.
    Appear,

    /// Stop what they say.
    StopTalking,
    /// Stop what interrupts their package.
    EndInterruption,
    /// Have no simple model for the distance any more.
    RemoveFarModel,
    /// Let nobody follow them for a crime any more, and nobody raise an alarm.
    StopAlarm,
    /// Forget what they were told to say.
    ForgetWhatToSay,
    /// Have less power armor, for somebody at whom the game looks less closely.
    SimplifyPowerArmor {
        /// How closely it will look.
        to: Attention,
    },
    /// Speak as if the time for it were over.
    EndVoiceTimer,
    /// Stop sneaking.
    StopSneaking,
    /// Have no part any more in a scene that began by chance.
    LeaveRandomScene,
    /// Not be angry with the player any more.
    ForgetAnger,
    /// Have the value `Suspicious` at 0.
    ForgetSuspicion,
    /// Go through the door at once that they were about to go through.
    UseDoor,
    /// Be [alive](LifeState::Alive) again after they were down, with full health.
    GetUpHealthy,
    /// Get up from being down, as usual.
    GetUp,
    /// Stop casting.
    StopCasting,
    /// [Die](crate::life::ActorLife::end_dying) at once.
    FinishDying,
    /// Note that physics has moved their dead body.
    NoteBodyMoved,
    /// Walk again after they were reanimated.
    WakeReanimated,
    /// Get up at once from where somebody knocked them down.
    ForgetKnock,
    /// Forget animations that were still being read for them.
    ForgetAwaitedAnimations,
    /// Forget the time until they are on or off their mount.
    ForgetMounting,
    /// Leave an animation that they share with somebody.
    LeaveSharedAnimation,
    /// Take back what magic does to them at the moment. It will begin anew.
    RevertEffects,
    /// Wear what waits to be worn.
    WearQueued,
    /// Lock the doors around them, as the trespasser is gone.
    LockDoors,
    /// Let the marks of quests on the map follow them from now on.
    UpdateQuestTargets,
    /// Have no shot, blow or cover any more that was going on, and no weapon out.
    ForgetMoves,
    /// Have nothing in their hands to cast.
    ForgetCasters,
    /// Forget the sizes of their bones.
    ForgetBoneSizes,
}

/// Everybody else, and all others of the game.
pub trait People {
    /// What the lists have to know of somebody. Nothing if they do not exist any more.
    fn person(&self, actor: ActorKey) -> Option<Person>;

    /// What matters of somebody when the attention to them changes, as it is now.
    fn mover(&self, actor: ActorKey) -> Mover;

    /// Lets somebody think about what they do, as if so many seconds had passed. 0 stands for as long as it was since
    /// the last time.
    ///
    /// Says whether that counts as thinking. It does not for somebody who could not do anything now, and then it is
    /// their turn again very soon.
    fn think(&mut self, actor: ActorKey, seconds: f32) -> bool;

    /// Does something for somebody, or lets them do it.
    fn act(&mut self, actor: ActorKey, deed: Deed);

    /// Whether somebody can do [without a turn](super::LookAway) this time.
    fn look_away(&mut self, actor: ActorKey) -> super::LookAway;

    /// Who follows somebody.
    fn followers(&self, actor: ActorKey) -> Vec<ActorKey>;
}
