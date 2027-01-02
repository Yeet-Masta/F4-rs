//! People in chairs and beds, at benches, on mounts and in vertibirds.
//!
//! [`Interactions`] is what is kept of all of them: which [places](Places) of furniture are taken, what each
//! [`User`] sits on or goes to, and who rides on whom ([`Interaction`]). [`Seating`] puts it together with the
//! [`Scene`] around it, and changes it.
//!
//! **Furniture.** Somebody goes to furniture and [reserves](Seating::reserve) a place of it on the way. There they
//! [get in](Seating::get_in): an animation begins, and whoever plays it says when they sit, with
//! [`set_rest`](Seating::set_rest). To leave, they [get up](Seating::go_on_getting_up) with another animation, or
//! [at once](Seating::stop_at_once) without one. Without somebody to watch, they are also [put there](Seating::put_there)
//! at once.
//!
//! **Mounts** are actors. A horse carries one rider, and a vertibird has a seat for each passenger. Both know of an
//! [`Interaction`], which the rider has, and the mount too. It [begins](Seating::begin) and [ends](Seating::end) with an
//! animation of the rider, and while it lasts, the rider goes where the mount goes.
//!
//! What others have to do, such as to play an animation or to move a camera, goes to the scene as [`Deed`]s and
//! [`Action`]s, in the order of the original. Nothing here waits for an animation.

mod entering;
mod finding;
mod leaving;
mod loading;
mod mounting;
mod passengers;
mod places;
mod player;
mod riding;
mod saves;
mod scene;
mod stepping;
#[cfg(test)]
mod tests;
mod ways;

pub use self::{
    entering::Placing,
    finding::{Found, SearchRange, find_seats, take_any},
    leaving::Leaving,
    mounting::{MountSearch, Overtaking},
    passengers::{first_free_seat, own_seat},
    places::{Keeping, Places},
    player::Seated,
    saves::SavedInteraction,
    scene::{Action, ActionKind, Deed, Label, Lead, Order, Room, Scene},
    stepping::{Cycle, StepMatching, Stride},
    ways::{Approach, EntrySettings, Exit, Exits, Leaver, Stance, Step, WayIn, best_entry, exits_for, mount_point, seat_entry},
};

use f4_core::settings::settings;
use f4_forms::{Link, activator::Furniture, keyword::Keyword};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;
use slotmap::{SecondaryMap, SlotMap, new_key_type};

use crate::{
    life::Interacting,
    packages::tree::use_object::activation::Rest,
};

settings! {
    /// How long things take, in seconds.
    pub struct Patience {
        /// How long somebody waits for the animation into furniture to begin.
        start: f32 = Ini("fFurnitureAnimationStartTimeout:Animation", 10.0),
        /// How long the animation into or out of furniture can take.
        animation: f32 = Ini("fFurnitureAnimationTimeout:Animation", 24.0),
        /// How long somebody can take to get on a mount, or off it.
        mounting: f32 = Ini("fMountDismountTimeout:Animation", 8.0),
    }
}

settings! {
    /// How long the model of somebody takes to change its size for furniture that wants that, in seconds.
    pub struct SizeTimes {
        /// For the player.
        player: f32 = Game("fFurnitureScaleAnimDurationPlayer", 0.01),
        /// For anybody else.
        others: f32 = Game("fFurnitureScaleAnimDurationNPC", 0.5),
    }
}

settings! {
    /// What the physics of people in furniture do.
    pub struct Physics {
        /// Whether the body of somebody who only follows an animation is in physics all the time.
        keeps_body: bool = Ini("bAddBipedWhenKeyframed:HAVOK", false),
    }
}

/// All settings about furniture and mounts.
#[derive(Clone, Copy, Debug, Default)]
pub struct Habits {
    /// How long things take.
    pub patience: Patience,
    /// How long places are kept.
    pub keeping: Keeping,
    /// Who looks for a mount how far.
    pub search: MountSearch,
    /// From where people get into furniture.
    pub entries: EntrySettings,
    /// How long changes of size take.
    pub size: SizeTimes,
    /// What physics do.
    pub physics: Physics,
}

new_key_type! {
    /// Finds an [`Interaction`].
    pub struct InteractionKey;
}

/// Somebody rides on a mount, or is about to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interaction {
    /// Who rides.
    pub user: ActorKey,
    /// The mount.
    pub target: ReferenceKey,
    /// How.
    pub kind: Kind,
    /// Whether the rider goes where the mount goes.
    pub is_joined: bool,
}

/// How somebody rides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// On the back of the mount, which they steer.
    Rider,
    /// As one of several.
    Passenger {
        /// The label of their seat. Nothing if they found none.
        seat: Option<Link<Keyword>>,
    },
}

impl Kind {
    fn is_passenger(self) -> bool {
        matches!(self, Self::Passenger { .. })
    }
}

/// How somebody stops riding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Manner {
    /// As usual.
    Normal,
    /// In a hurry.
    Quick,
    /// Without an animation.
    AtOnce,
}

/// How far somebody is who joins a mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Joining {
    Done,
    /// The models are not there yet.
    Waits,
    Failed,
}

/// What is kept of somebody and the furniture or mount that they use. Only those have it who are near the player.
///
/// What [`Interacting`] says is beside it, as it is a part of their [posture](crate::life::Posture).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct User {
    /// What they go to, or already use.
    pub goal: Option<ReferenceKey>,
    /// Which place of it they want.
    pub goal_place: Option<u32>,
    /// What they use. It stays while they get up.
    pub occupied: Option<ReferenceKey>,
    /// Which place of it.
    pub occupied_place: Option<u32>,
    /// How they get into the place.
    pub way_in: WayIn,
    /// Where they get on the mount that they want to ride.
    pub mount_point: Vec3,
    /// Whether the animation into the place has begun.
    pub has_begun: bool,
    /// Whether they have to be there at once, as soon as the animations for it are read.
    pub is_at_once: bool,
    /// Whether their pose still has to fit the place since they were put there.
    pub needs_pose: bool,
    /// How long they still wait for an animation, in seconds.
    pub animation_seconds: f32,
    /// How long it still takes until somebody who lies falls asleep, in seconds.
    pub sleep_seconds: f32,
    /// How long they can still take to get on a mount, or off it. Nothing if they do neither.
    pub mounting_seconds: Option<f32>,
}

/// Everybody who uses furniture or a mount.
#[derive(Clone, Debug, Default)]
pub struct Interactions {
    all: SlotMap<InteractionKey, Interaction>,
    /// In which interactions somebody takes part, as rider or as mount.
    parts: SecondaryMap<ReferenceKey, Vec<InteractionKey>>,
    /// Those that wait for a model.
    waiting: Vec<InteractionKey>,
    places: SecondaryMap<ReferenceKey, Places>,
    users: SecondaryMap<ActorKey, User>,
    /// The last mount of their own that the player rode.
    last_mount: Option<ActorKey>,
    /// The workbench that the player wants to have, and who was asked to leave it.
    wanted_bench: Option<(ReferenceKey, ActorKey)>,
}

impl Interactions {
    /// What somebody uses.
    pub fn user(&self, who: ActorKey) -> User {
        self.users.get(who).copied().unwrap_or_default()
    }

    /// For whoever finds the way into a place, and for loading.
    pub fn user_mut(&mut self, who: ActorKey) -> &mut User {
        if !self.users.contains_key(who) {
            self.users.insert(who, User::default());
        }
        &mut self.users[who]
    }

    /// Forgets what somebody uses, as they are far away now.
    pub fn forget_user(&mut self, who: ActorKey) {
        self.users.remove(who);
    }

    /// Who has which place of some furniture.
    pub fn places(&self, furniture: ReferenceKey) -> Option<&Places> {
        self.places.get(furniture)
    }

    /// The same, to change it, and to load it.
    pub fn places_mut(&mut self, furniture: ReferenceKey) -> &mut Places {
        if !self.places.contains_key(furniture) {
            self.places.insert(furniture, Places::default());
        }
        &mut self.places[furniture]
    }

    /// An interaction, if it has not ended.
    pub fn get(&self, interaction: InteractionKey) -> Option<&Interaction> {
        self.all.get(interaction)
    }

    /// The interactions of a rider or a mount, in the order in which they began.
    pub fn of(&self, who: impl Into<ReferenceKey>) -> impl Iterator<Item = (InteractionKey, &Interaction)> {
        self.keys_of(who.into()).iter().filter_map(|&key| Some((key, self.all.get(key)?)))
    }

    fn keys_of(&self, who: ReferenceKey) -> &[InteractionKey] {
        self.parts.get(who).map_or(&[], Vec::as_slice)
    }

    /// The first interaction of a rider or a mount.
    pub fn first(&self, who: impl Into<ReferenceKey>) -> Option<(InteractionKey, &Interaction)> {
        self.of(who).next()
    }

    /// The last mount of their own that the player rode.
    pub fn last_mount(&self) -> Option<ActorKey> {
        self.last_mount
    }

    /// The workbench that the player wanted to have, and who was asked to leave it.
    pub fn wanted_bench(&self) -> Option<(ReferenceKey, ActorKey)> {
        self.wanted_bench
    }

    /// Adds somebody to those who take part, unless they do already.
    fn join(&mut self, who: ReferenceKey, interaction: InteractionKey, has_several: bool) {
        let Some(part) = self.parts.entry(who) else { return };
        let parts = part.or_default();
        if parts.is_empty() || has_several {
            parts.push(interaction);
        }
    }
}

/// Lets people use furniture and mounts.
#[derive(Debug)]
pub struct Seating<'a, S> {
    /// What is kept of them.
    pub state: &'a mut Interactions,
    /// What is around them.
    pub scene: &'a mut S,
    /// All settings.
    pub habits: Habits,
}

impl<S: Scene> Seating<'_, S> {
    /// How far somebody is in sitting or lying down.
    pub fn rest(&self, who: ActorKey) -> Rest {
        let interacting = self.scene.interacting(who);
        if interacting == Interacting::No {
            return Rest::Up;
        }
        let user = self.near(who).unwrap_or_default();
        let lies = self.is_for_sleeping(user.occupied.or(user.goal));
        match (interacting, lies, user.has_begun) {
            (Interacting::No, _, _) => Rest::Up,
            (Interacting::Beginning, false, false) => Rest::WantsToSit,
            (Interacting::Beginning, false, true) => Rest::WaitsToSit,
            (Interacting::Beginning, true, false) => Rest::WantsToSleep,
            (Interacting::Beginning, true, true) => Rest::WaitsToSleep,
            (Interacting::Yes, false, _) => Rest::Sits,
            (Interacting::Yes, true, _) => Rest::Sleeps,
            (Interacting::Ending, false, _) => Rest::WantsToStand,
            (Interacting::Ending, true, _) => Rest::WantsToWake,
        }
    }

    /// Whether somebody uses furniture, or a mount if that counts, and is neither about to begin nor to end.
    pub fn is_settled(&self, who: ActorKey, counts_mounts: bool) -> bool {
        (counts_mounts || !self.is_on_mount(who)) && self.scene.interacting(who) == Interacting::Yes
    }

    /// Whether somebody lies in something. What is gone, and things that are neither furniture nor a mount, count as
    /// beds.
    fn is_for_sleeping(&self, furniture: Option<ReferenceKey>) -> bool {
        let Some(furniture) = furniture else { return false };
        match self.scene.furniture(furniture) {
            Some(record) => record.flags & CAN_SLEEP != 0,
            None => !self.is_mount(furniture),
        }
    }

    /// Whether something is an actor that one can ride.
    fn is_mount(&self, reference: ReferenceKey) -> bool {
        self.scene.actor(reference).is_some_and(|actor| self.scene.is_mount(actor))
    }

    /// What is kept of somebody near the player.
    fn near(&self, who: ActorKey) -> Option<User> {
        self.is_near(who).then(|| self.state.user(who))
    }

    fn near_mut(&mut self, who: ActorKey) -> Option<&mut User> {
        self.is_near(who).then(|| self.state.user_mut(who))
    }

    fn is_near(&self, who: ActorKey) -> bool {
        matches!(self.scene.attention(who), Some(Attention::High | Attention::MiddleHigh))
    }

    fn is_player(&self, who: ActorKey) -> bool {
        self.scene.player() == who
    }

    fn act(&mut self, who: impl Into<ReferenceKey>, deed: Deed) {
        self.scene.act(who.into(), deed);
    }

    /// Lets somebody begin an action with something. Returns whether they do.
    fn animate(&mut self, who: impl Into<ReferenceKey>, kind: ActionKind, about: Option<ReferenceKey>) -> bool {
        self.scene.animate(Action { who: who.into(), kind, about })
    }

    /// Sets how far somebody is.
    fn show_rest(&mut self, who: ActorKey, rest: Rest) {
        if matches!(rest, Rest::WaitsToSit | Rest::WaitsToSleep)
            && let Some(user) = self.near_mut(who)
        {
            user.has_begun = true;
        }
        let interacting = match rest {
            Rest::Up => Interacting::No,
            Rest::WantsToSit | Rest::WaitsToSit | Rest::WantsToSleep | Rest::WaitsToSleep => Interacting::Beginning,
            Rest::Sits | Rest::Sleeps => Interacting::Yes,
            Rest::WantsToStand | Rest::WantsToWake => Interacting::Ending,
        };
        self.scene.set_interacting(who, interacting);
    }

    /// Lets somebody have a place.
    fn take_place(&mut self, furniture: ReferenceKey, place: Option<u32>, who: ActorKey) {
        self.act(furniture, Deed::NoteChange);
        // The original keeps the largest number for no place, and lists people under it too.
        let place = place.unwrap_or(u32::MAX);
        let scene = &*self.scene;
        self.state.places_mut(furniture).take(place, who, |user| scene.exists(user));
    }

    /// Takes a place from somebody.
    fn leave_place(&mut self, furniture: ReferenceKey, place: Option<u32>, who: ActorKey) {
        self.act(furniture, Deed::NoteChange);
        let (place, is_player) = (place.unwrap_or(u32::MAX), self.is_player(who));
        let end = self.scene.now() + self.habits.keeping.seconds_after;
        let scene = &*self.scene;
        self.state.places_mut(furniture).leave(place, who, is_player, end, |user| scene.exists(user));
    }

    /// Who uses a place.
    fn place_user(&self, furniture: ReferenceKey, place: u32) -> Option<ActorKey> {
        self.state.places(furniture)?.user(place, |user| self.scene.exists(user))
    }

    /// Whether everybody is there whom furniture for several people needs.
    fn is_complete(&self, furniture: ReferenceKey, record: &Furniture) -> bool {
        let nobody = Places::default();
        self.state.places(furniture).unwrap_or(&nobody).are_all_settled(
            record,
            |user| self.scene.interacting(user) == Interacting::Yes && !self.state.user(user).is_at_once,
            |user| self.scene.exists(user),
        )
    }

    /// Whether some furniture waits for somebody at each of its places.
    fn needs_everybody(record: &Furniture) -> bool {
        record.flags & Furniture::PLAYS_WHEN_FULL != 0
    }
}

/// The flag of furniture that people sit on.
const CAN_SIT: u32 = 1 << 30;
/// The flag of furniture that people sleep in.
const CAN_SLEEP: u32 = 1 << 31;

