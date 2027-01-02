//! What is around people who use furniture and mounts, and what they want done.

use f4_core::{maths::transform::Transform, random::Random};
use f4_forms::{Link, activator::Furniture, idle::Idle, keyword::Keyword};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey, furniture::Way};
use glam::Vec3;

use super::{Stance, WayIn};
use crate::{
    life::{Flight, Interacting, Weapon},
    packages::tree::live::Animation,
};

/// What one has to know about people and things around furniture and mounts, and who does what follows.
///
/// [`act`](Self::act), [`animate`](Self::animate) and the other functions that change something are called in the order
/// of the original.
pub trait Scene {
    /// The player.
    fn player(&self) -> ActorKey;
    /// The time on the clock of the AI, in seconds.
    fn now(&self) -> f32;
    /// Decides what comes by chance.
    fn random(&mut self) -> &mut Random;
    /// Whether a reference is still there.
    fn is_there(&self, reference: ReferenceKey) -> bool;
    /// Whether somebody is still there.
    fn exists(&self, who: ActorKey) -> bool;
    /// How closely the game looks at somebody. Nothing if they do not think.
    fn attention(&self, who: ActorKey) -> Option<Attention>;
    /// The actor that a reference is, if it is one.
    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey>;
    /// Whether somebody uses furniture or the like.
    fn interacting(&self, who: ActorKey) -> Interacting;
    /// Changes that.
    fn set_interacting(&mut self, who: ActorKey, interacting: Interacting);
    /// Whether the player sleeps or waits, so that hours pass at once.
    fn is_time_skipped(&self) -> bool;

    /// The record of furniture, also of terminals. Nothing if it is something else, or gone.
    fn furniture(&self, reference: ReferenceKey) -> Option<&Furniture>;
    /// Whether the form that belongs to some furniture is a spell. Who uses it feels that.
    fn has_spell(&self, furniture: ReferenceKey) -> bool;
    /// Whether some furniture belongs to somebody, whoever it is.
    fn has_owner(&self, furniture: ReferenceKey) -> bool;
    /// Whether somebody may sit or sleep on some furniture: it is there, in the same room or world as they are, nothing
    /// for grown-ups if they are a child, and they may use it without a crime.
    fn may_rest_on(&self, who: ActorKey, furniture: ReferenceKey) -> bool;
    /// Whether the player can ask others to leave some furniture: a workbench, a terminal, or what they asked for
    /// before.
    fn is_shared_bench(&self, furniture: ReferenceKey) -> bool;
    /// Where something is.
    fn transform(&self, reference: ReferenceKey) -> Transform;
    /// Whether somebody and something are in the same room, or in worlds that share their land.
    fn is_in_same_space(&self, who: ActorKey, reference: ReferenceKey) -> bool;
    /// Whether something has a label.
    fn has_label(&self, reference: ReferenceKey, label: Label) -> bool;
    /// Whether somebody has a label of a place or seat.
    fn has_keyword(&self, who: ActorKey, keyword: Link<Keyword>) -> bool;
    /// Whether something has a model now.
    fn has_model(&self, reference: ReferenceKey) -> bool;
    /// Whether its model is being read.
    fn is_model_loading(&self, reference: ReferenceKey) -> bool;
    /// Whether something has behavior graphs.
    fn has_graphs(&self, reference: ReferenceKey) -> bool;
    /// Whether something is disabled or deleted.
    fn is_absent(&self, reference: ReferenceKey) -> bool;
    /// Whether the cell of something is attached, or about to be.
    fn is_cell_ready(&self, reference: ReferenceKey) -> bool;

    /// Whether somebody is dead.
    fn is_dead(&self, who: ActorKey) -> bool;
    /// Whether somebody lies bleeding or unconscious.
    fn is_helpless(&self, who: ActorKey) -> bool;
    /// How somebody flies.
    fn flight(&self, who: ActorKey) -> Flight;
    /// Whether somebody can fly.
    fn can_fly(&self, who: ActorKey) -> bool;
    /// Where somebody has their weapon.
    fn weapon(&self, who: ActorKey) -> Weapon;
    /// Whether somebody has a shield on their arm.
    fn has_shield(&self, who: ActorKey) -> bool;
    /// Whether somebody fights.
    fn is_fighting(&self, who: ActorKey) -> bool;
    /// Whether somebody fights, or is on their guard.
    fn is_alert(&self, who: ActorKey) -> bool;
    /// Whether somebody warns another person who came too close.
    fn is_warning(&self, who: ActorKey) -> bool;
    /// Whether a ragdoll moves somebody now.
    fn is_ragdoll(&self, who: ActorKey) -> bool;
    /// Whether somebody has a body that walks, which physics knows.
    fn has_controller(&self, who: ActorKey) -> bool;
    /// Whether the body of somebody is in physics also while their animation moves it, by their race.
    fn always_has_body(&self, who: ActorKey) -> bool;
    /// Whether physics has the model of somebody.
    fn is_in_physics(&self, who: ActorKey) -> bool;
    /// Whether the animation of somebody is in the middle of a jump.
    fn is_jumping(&self, who: ActorKey) -> bool;
    /// Where somebody is.
    fn position(&self, who: ActorKey) -> Vec3;
    /// Whether somebody is in the sky of a world.
    fn is_in_sky(&self, who: ActorKey) -> bool;
    /// What people are told to do for now.
    fn order(&self, who: ActorKey) -> Option<Order>;
    /// Whom or what that is about.
    fn order_target(&self, who: ActorKey) -> Option<ReferenceKey>;
    /// Whether somebody lets others interrupt what their package makes them do.
    fn can_interrupt(&self, who: ActorKey) -> bool;

    /// Whether somebody is one that others can ride.
    fn is_mount(&self, who: ActorKey) -> bool;
    /// Whether the player steers this mount with their own keys.
    fn is_steered_directly(&self, mount: ActorKey) -> bool;
    /// Whether somebody gets on or off at the moment, or is got on or off.
    fn is_mounting(&self, who: ActorKey) -> bool;
    /// Changes that.
    fn set_mounting(&mut self, who: ActorKey, is_mounting: bool);
    /// Whether somebody is a horse, by their faction.
    fn is_horse(&self, who: ActorKey) -> bool;
    /// Whether the race of a mount fights with somebody on its back.
    fn race_allows_combat(&self, mount: ActorKey) -> bool;
    /// Whether a mount flies along a route, by what its package does at the moment.
    fn flies_route(&self, mount: ActorKey) -> bool;
    /// The mount that was given to somebody.
    fn kept_mount(&self, who: ActorKey) -> Option<ReferenceKey>;
    /// The mount to which somebody is linked.
    fn linked_mount(&self, who: ActorKey) -> Option<ReferenceKey>;
    /// Everybody at whom the game looks most closely, in its order.
    fn people_near(&self) -> Vec<ActorKey>;
    /// How a mount stands, and from where its race lets others get on.
    fn stance(&self, mount: ActorKey) -> Stance;
    /// Where a seat is in the model of a mount. Without a label, this is the whole model.
    fn seat_place(&self, mount: ActorKey, seat: Option<Link<Keyword>>) -> Option<Transform>;
    /// The animation with which somebody gets into a seat, and the size of its steps, if there is one.
    fn way_to_seat(&self, who: ActorKey, mount: ActorKey) -> Option<(Way<Animation>, f32)>;
    /// Whether there is one only for those without power armor, or only for those in it if they wear none.
    fn armor_keeps_out(&self, who: ActorKey, mount: ActorKey) -> bool;
    /// Whether somebody has room at a point beside a mount.
    fn has_room(&self, who: ActorKey, point: Vec3, purpose: Room) -> bool;
    /// The nearest point where somebody can walk, no farther from `point` than `tolerance`. Without one, this is `point`.
    fn walkable_near(&self, who: ActorKey, point: Vec3, tolerance: f32) -> Vec3;
    /// The labels of the seats of a mount, in the order of its model. Nothing for a point of the model that is no seat.
    fn seats(&self, mount: ActorKey) -> Vec<Option<Link<Keyword>>>;
    /// Whether a mount belongs to somebody, also by their faction.
    fn owns(&self, who: ActorKey, mount: ActorKey) -> bool;
    /// Whether taking a mount is no crime, whoever owns it.
    fn is_free_to_take(&self, mount: ActorKey) -> bool;
    /// The square of the distance between two people, as far as they are in the same place. Otherwise it is very large.
    fn distance_squared(&self, one: ActorKey, other: ActorKey) -> f32;

    /// Whether others hear when the player begins or ends to use furniture. They do not while a package moves them.
    fn tells_of_player(&self) -> bool;
    /// Whether the camera looks at somebody.
    fn is_camera_on(&self, who: ActorKey) -> bool;
    /// Where the game leads the player at the moment.
    fn lead(&self) -> Lead;
    /// Whether somebody is in power armor that they have taken off, but not left.
    fn leaves_power_armor(&self, who: ActorKey) -> bool;
    /// How large somebody was before their furniture changed it: their model, and themselves. 0 if it did not.
    fn kept_size(&self, who: ActorKey) -> [f32; 2];
    /// Where somebody gets to who leaves a place at once, if there is such a point.
    fn exit_at_once(&self, who: ActorKey, furniture: ReferenceKey, place: Option<u32>) -> Option<Vec3>;

    /// The idle with which somebody gets up best from a place. Without one, any of the action does.
    fn way_up(&self, who: ActorKey, furniture: ReferenceKey, place: Option<u32>) -> Option<Link<Idle>>;

    /// Whether somebody is being loaded together with their furniture, for which animations were read already.
    fn keeps_furniture(&self, who: ActorKey) -> bool;
    /// Gives somebody the animations that were read for furniture before they were loaded. Returns false if there are
    /// none.
    fn use_read_animations(&mut self, who: ActorKey, furniture: ReferenceKey) -> bool;
    /// Asks for the animations for what somebody already uses. Returns whether there are any.
    fn read_animations_at_once(&mut self, who: ActorKey, about: ReferenceKey) -> bool;
    /// Whether somebody is among those who wait until the model of their furniture is there.
    fn awaits_furniture(&self, who: ActorKey) -> bool;
    /// Whether a power armor is there for somebody that nobody is in.
    fn has_empty_armor(&self, who: ActorKey) -> bool;
    /// Lets somebody play the animation into a place. Returns whether it begins.
    fn play_way_in(&mut self, who: ActorKey, furniture: ReferenceKey, way: &WayIn) -> bool;
    /// Asks for the animations for furniture or a mount. Returns whether there are any.
    fn read_animations(&mut self, who: ActorKey, about: ReferenceKey) -> bool;
    /// Whether the animations for what somebody uses are there.
    fn has_animations(&self, who: ActorKey) -> bool;
    /// Whether the animations for what somebody goes to are there.
    fn has_next_animations(&self, who: ActorKey) -> bool;
    /// Lets the graphs of somebody begin anew, without a transition. Returns whether they have any.
    fn restart_graphs(&mut self, who: ActorKey) -> bool;
    /// Fixes a rider to their seat, or to the saddle. Returns false if the model of the mount has none.
    fn fix_to(&mut self, rider: ActorKey, mount: ActorKey, seat: Option<Link<Keyword>>, is_passenger: bool) -> bool;
    /// Lets somebody begin an action. Returns whether they do.
    fn animate(&mut self, action: Action) -> bool;
    /// Lets somebody do one thing that needs no answer.
    fn act(&mut self, who: ReferenceKey, deed: Deed);
}

/// For what somebody needs room beside a mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Room {
    /// To get on. Everybody but the player keeps away from danger there. Nothing else matters.
    GettingOn,
    /// To get off. There has to be ground, and nothing in the way.
    GettingOff,
}

/// A label by what it means. Each is a default object of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    /// A mount with seats for passengers.
    CarriesPassengers,
    /// Power armor that one can get into.
    PowerArmor,
    /// People get the size of their model while they use it.
    ChangesSize,
    /// The player sees it only through their own eyes.
    FirstPersonOnly,
    /// People can fight from it.
    AllowsCombat,
    /// It is a workbench.
    Workbench,
    /// Somebody is a horse.
    Horse,
}

/// What a person does for now, by their package.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    /// To get up.
    GetUp,
    /// To be at furniture at once.
    UseAtOnce,
    /// To get on a mount.
    Mount,
    /// To get off it.
    Dismount,
    /// Anything else.
    Other,
}

/// Where the game leads the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lead {
    /// Nowhere: the player walks.
    #[default]
    Nowhere,
    /// Into furniture or onto a mount.
    In,
    /// Out of it.
    Out,
}

/// An action that somebody begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    /// Who does it. Furniture and mounts do their part too.
    pub who: ReferenceKey,
    /// What they do.
    pub kind: ActionKind,
    /// With whom or what.
    pub about: Option<ReferenceKey>,
}

/// What kind of action it is. The idles for each are found by a default object of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionKind {
    /// To begin with something.
    Enter,
    /// To end it as usual.
    Exit,
    /// To end it in a hurry.
    ExitQuickly,
    /// To get up, with the idle that leads to the best place, or any.
    GetUp(Option<Link<Idle>>),
    /// To be as at the start.
    BeginAnew,
    /// To be as at the start, without a transition.
    BeginAnewAtOnce,
}

/// Something that somebody does, or that is done to them, without an answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// A save has to say what they are like now.
    NoteChange,

    // Animations.
    /// The animations that were read for where they go are now those that they use.
    UseNextAnimations,
    /// The animations for where they go are not needed any more.
    ForgetNextAnimations,
    /// The animations for what they use are not needed any more.
    ForgetAnimations,
    /// Their graphs also get the events of this one.
    ShareEvents(ReferenceKey),
    /// They do not any more.
    StopSharingEvents(ReferenceKey),
    /// The graphs of a mount also lead their graphs, and give them its speed and how it walks.
    FollowMount(ActorKey),
    /// They do not any more.
    StopFollowingMount(ActorKey),
    /// Their graphs start as at the beginning.
    BeginAnew {
        /// Whether the model shows it at once.
        updates_model: bool,
    },
    /// Nothing but the idles of furniture plays any more.
    StopIdle,
    /// They are as in the middle of an animation, and not at its start.
    NoteAtOnce,
    /// Their animation moves them from now on.
    MoveByAnimation,

    // What they look like.
    /// The shield on their arm is hidden, or seen again.
    HideShield(bool),
    /// They put their weapon away.
    PutWeaponAway,
    /// They do not sneak any more.
    StopSneaking,
    /// They close their eyes.
    CloseEyes,
    /// They open them.
    OpenEyes,
    /// Their model gets another size.
    ChangeModelSize {
        /// The size.
        to: f32,
        /// How long that takes.
        seconds: f32,
    },
    /// Their own size is this from now on, in percent.
    SetSize(u16),
    /// Their own size is such that their model keeps the one that it has.
    FitSizeToModel,
    /// What they hold in an animation shows in furniture.
    ShowThings(ReferenceKey),
    /// They are in no chase, in which others see them from afar.
    EndChase,
    /// The sizes of their model and of themselves are kept, for when they get up.
    KeepSize,
    /// They are not kept any more.
    ForgetSize,

    // Their body in physics.
    /// Others can walk into them again, or cannot any more.
    CollideWithPeople(bool),
    /// Whether their ragdoll is in furniture.
    SetInFurniture(bool),
    /// Their graphs know the physics of the place, or none.
    KnowPhysics(bool),
    /// They fell from nowhere.
    ForgetFall,
    /// Their body is no longer in physics.
    RemoveBody,
    /// It is in physics again.
    AddBody,
    /// Their body is an ordinary one again.
    BodyStands,
    /// Their body is one that rides or sits. It does not meet this one: the mount, or their own.
    BodyRides(ReferenceKey),
    /// Their body only goes where the animation puts it.
    BodyFollowsAnimation,
    /// Their ragdoll forgets how it lay.
    ResetRagdoll,
    /// Physics moves them on their own, or does not any more.
    WalkByPhysics(bool),

    // Where they are.
    /// They are put here.
    MoveTo(Vec3),
    /// They are put into a place of furniture.
    PutInto {
        /// Where.
        position: Vec3,
        /// How they are turned, about each axis. Only people who fly lean.
        angles: Vec3,
        /// Whether they lean.
        leans: bool,
    },
    /// They are put where the mount is, which has gone somewhere at once.
    GoWith(ActorKey),
    /// They stand below the middle of their body, and physics knows.
    StandBelowBody {
        /// Whether physics moves them again.
        walks: bool,
    },
    /// They are in the sky of the world, in which those who fly far away are.
    JoinSky,
    /// They are not any more.
    LeaveSky,
    /// They are no longer fixed to anything.
    Unfix,
    /// They do not go on with their way.
    ForgetPath,
    /// They find out anew how they move.
    FindMovement,
    /// The AI moves them, and not the keys of the player.
    LeadByAi,
    /// The keys of the player move them, as smoothly as `fHorseControlsDampenTimeMultiplier:Controls` says.
    LeadByPlayer,
    /// They look where this person looks.
    LookLike(ActorKey),

    // Who hears of it.
    /// Their sounds fit what they do.
    UpdateSounds,
    /// Scripts hear that they are in furniture now.
    TellIn(ReferenceKey),
    /// Scripts hear that they are not in it any more.
    TellOut(ReferenceKey),
    /// Scripts hear that they begin to use furniture, as if it were activated.
    TellBegin(ReferenceKey),
    /// Scripts hear that they leave it.
    TellLeave(ReferenceKey),
    /// The spell of furniture works on them.
    FeelSpell(ReferenceKey),
    /// Furniture for several people is complete, or not any more, because of this person.
    ChangeGroup {
        /// Who came or went.
        by: ActorKey,
        /// Whether it is complete.
        is_complete: bool,
    },
    /// Somebody notices that they steal this mount.
    Steal(ActorKey),
    /// Scripts hear that the player gets into this vertibird.
    TellVertibird(ReferenceKey),

    // What they do next.
    /// They get a package to get up from here.
    GetUp(Option<ReferenceKey>),
    /// The step of their package is done.
    FinishStep,
    /// They get a package to get on this mount.
    GetOn(ActorKey),
    /// They get a package to get off this mount.
    GetOff(ActorKey),
    /// Their package for now is over.
    EndOrder,
    /// They get into this power armor.
    EnterPowerArmor {
        /// The armor.
        armor: ReferenceKey,
        /// Whether without an animation.
        at_once: bool,
    },
    /// They forget the power armor that they came out of.
    ForgetPowerArmor,
    /// They get out of their power armor, as it keeps them from getting on.
    LeavePowerArmor,
    /// They come to a halt.
    Halt,
    /// They walk here.
    WalkTo(Vec3),
    /// They get a package to look for a place where others can get on.
    FindRoom,
    /// They are put to a marker.
    WarpTo(ReferenceKey),
    /// They get a package to do nothing.
    StandStill,
    /// Their package lets them land.
    Land,
    /// Something keeps them on the ground, or does not any more.
    BlockFlight(bool),
    /// They do not block any more.
    StopBlocking,
    /// The time since they began to get up does not matter any more.
    ForgetUpTime,
    /// What their animation was to do has failed.
    FailAction,
    /// They use something like anybody who activates it.
    Activate(ReferenceKey),
    /// They begin to fly.
    TakeOff,
    /// They fly on from where they hover.
    StopHovering,
    /// They wait until the model of their furniture is there.
    AwaitFurniture,

    // What only the player does.
    /// The keys work again that furniture had switched off.
    AllowInput(ReferenceKey),
    /// Furniture or a mount switches keys off.
    LimitInput(ReferenceKey),
    /// The camera goes back to what it was before.
    ReturnCamera,
    /// The camera shows them at furniture or on a mount with seats.
    SeatCamera(ReferenceKey),
    /// The camera does not any more.
    EndSeatCamera,
    /// The camera shows them on this mount.
    MountCamera(ActorKey),
    /// The camera does not any more.
    EndMountCamera,
    /// The camera looks at them again, and not at their mount.
    LookAtMe,
    /// The game leads them from now on, or they walk themselves. Their keys for walking only work if nobody does.
    Lead(Lead),
    /// No package leads them any more.
    EndLead,
    /// Nobody commands them any more.
    StopObeying,
    /// They put away all that they hold or carry on their belt.
    PutAllAway,
    /// They get a package to sit down here.
    SitAt(ReferenceKey),
    /// The workbench is shown.
    ShowWorkbench(ReferenceKey),
    /// It is not any more.
    CloseWorkbench,
    /// The menu for waiting is closed.
    CloseWaiting,
    /// A journey by vertibird ends.
    EndJourney,
    /// This mount stays loaded, as it is their own.
    KeepMount(ActorKey),
    /// It does not have to any more.
    ReleaseMount(ActorKey),
    /// It sounds as if nothing happens.
    SoundRefusal,
}
