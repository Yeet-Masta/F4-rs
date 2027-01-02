//! Interactions between a rider and a mount: how they begin, last and end.

use f4_forms::{Link, keyword::Keyword};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};

use super::{ActionKind, Deed, Interaction, InteractionKey, Joining, Kind, Label, Manner, Scene, Seating};
use crate::{life::{Flight, Interacting}, movement::body::is_airborne, packages::tree::use_object::activation::Rest};

impl<S: Scene> Seating<'_, S> {
    /// Whether somebody rides, or is about to.
    pub fn is_on_mount(&self, who: ActorKey) -> bool {
        !self.scene.is_mount(who) && self.state.first(who).is_some()
    }

    /// Whether somebody is a mount that is ridden, or about to be.
    pub fn is_ridden(&self, mount: ActorKey) -> bool {
        self.scene.is_mount(mount) && self.state.first(mount).is_some()
    }

    /// Whether somebody sits on this mount.
    pub fn is_ridden_by(&self, mount: ActorKey, rider: ActorKey) -> bool {
        self.is_ridden(mount)
            && self.scene.interacting(rider) == Interacting::Yes
            && self.state.of(mount).any(|(_, interaction)| interaction.user == rider)
    }

    /// The mount that somebody rides, or is about to.
    pub fn mount_of(&self, who: ActorKey) -> Option<ActorKey> {
        if self.scene.is_mount(who) {
            return None;
        }
        let (_, interaction) = self.state.first(who)?;
        self.scene.actor(interaction.target).filter(|mount| self.scene.is_mount(*mount))
    }

    /// The first rider of a mount.
    pub fn rider_of(&self, mount: ActorKey) -> Option<ActorKey> {
        if !self.scene.is_mount(mount) {
            return None;
        }
        self.state.first(mount).map(|(_, interaction)| interaction.user).filter(|rider| self.scene.exists(*rider))
    }

    /// Whether somebody rides on a mount that flies at the moment.
    pub fn is_on_flying_mount(&self, who: ActorKey) -> bool {
        self.mount_of(who).is_some_and(|mount| is_airborne(self.scene.flight(mount)))
    }

    /// Whether somebody goes along as one of several passengers.
    pub fn is_passenger(&self, who: ActorKey) -> bool {
        self.state.first(who).is_some_and(|(_, interaction)| interaction.user == who && interaction.kind.is_passenger())
    }

    /// Who decides where somebody goes: the mount of a rider, and everybody else for themselves. Nothing if the mount is
    /// gone.
    pub fn leader(&self, who: ActorKey) -> Option<ActorKey> {
        match self.state.first(who) {
            Some((_, interaction)) if !interaction.kind.is_passenger() => self.scene.actor(interaction.target),
            _ => Some(who),
        }
    }

    /// What somebody uses: furniture, or else the mount that they ride.
    pub fn used_by(&self, who: ActorKey) -> Option<ReferenceKey> {
        let furniture = self.near(who).and_then(|user| user.occupied);
        furniture.or_else(|| {
            let (_, interaction) = self.state.first(who).filter(|_| self.is_on_mount(who))?;
            Some(interaction.target)
        })
    }

    /// Lets somebody ride on a mount, or look as if they did. Their interactions with others end.
    ///
    /// Nothing moves yet: [`begin`](Self::begin) does that.
    pub fn pair(&mut self, rider: ActorKey, mount: ActorKey) -> InteractionKey {
        let kind = if self.carries_passengers(mount) {
            let seats = self.scene.seats(mount);
            let own = super::own_seat(&seats, |seat| self.scene.has_keyword(rider, seat));
            Kind::Passenger { seat: own.or_else(|| super::first_free_seat(&seats, |seat| self.is_seat_taken(mount, seat))) }
        } else {
            Kind::Rider
        };
        let interaction = Interaction { user: rider, target: mount.into(), kind, is_joined: false };
        let key = self.state.all.insert(interaction);
        self.assign(key, false);
        key
    }

    /// Lets both sides know of an interaction. `is_told` says whether the animation of it has begun.
    fn assign(&mut self, key: InteractionKey, is_told: bool) {
        let Some(&Interaction { user, target, kind, .. }) = self.state.get(key) else { return };
        let old = self.state.first(user).map(|(old, _)| old);
        if old == Some(key) {
            return;
        }
        if let Some(old) = old {
            self.drop_interaction(old, is_told);
        }
        let occupied = self.near(user).and_then(|user| user.occupied);
        if occupied.is_some_and(|occupied| occupied != target) {
            self.clear(user, Some(Rest::Up));
        }
        self.state.join(user.into(), key, false);
        self.act(user, Deed::NoteChange);
        self.state.join(target, key, kind.is_passenger());
        self.act(target, Deed::NoteChange);
        if self.scene.actor(target).is_some() {
            self.go_to(user, Some(target));
        }
    }

    /// Ends an interaction for good: nobody takes part in it any more.
    fn drop_interaction(&mut self, key: InteractionKey, is_told: bool) {
        self.part(key, is_told, true);
        let Some(Interaction { user, target, kind, .. }) = self.state.all.remove(key) else { return };
        self.state.parts.remove(ReferenceKey::from(user));
        match self.state.parts.get_mut(target) {
            Some(parts) if kind.is_passenger() => parts.retain(|other| *other != key),
            _ => {
                self.state.parts.remove(target);
            }
        }
        if self.state.keys_of(target).is_empty() {
            self.state.parts.remove(target);
        }
        self.act(target, Deed::NoteChange);
    }

    /// Ends all interactions in which somebody takes part, as rider or as mount.
    pub fn end_all(&mut self, who: impl Into<ReferenceKey>) {
        let who = who.into();
        for key in self.state.keys_of(who).to_vec() {
            let Some(&Interaction { user, target, .. }) = self.state.get(key) else { continue };
            if self.scene.exists(user)
                && !self.is_player(user)
                && let Some(mount) = self.scene.actor(target)
                && self.scene.flight(mount) != Flight::None
                && self.scene.is_in_sky(user)
            {
                self.act(user, Deed::LeaveSky);
            }
            self.drop_interaction(key, false);
        }
    }

    /// Lets an interaction begin: the rider gets on. `at_once` puts them there without an animation. Returns false if
    /// that is not possible.
    pub fn begin(&mut self, who: ActorKey, key: InteractionKey, at_once: bool) -> bool {
        let Some(&Interaction { user, target, .. }) = self.state.get(key) else { return false };
        let is_possible = user == who
            && self.scene.actor(target).is_some_and(|mount| self.scene.is_mount(mount) && !self.scene.is_dead(mount));
        if !is_possible || self.scene.attention(who).is_none() {
            return false;
        }
        self.go_to(who, Some(target));
        if let Some(user) = self.near_mut(who) {
            user.goal_place = None;
            (user.occupied, user.occupied_place) = (user.goal, None);
        }
        self.set_rest(who, Rest::WaitsToSit);
        if at_once {
            self.forget_all_animations(who);
            if !self.load_at_once(who) {
                return false;
            }
            self.set_rest(who, Rest::Sits);
        } else if self.is_near(who) {
            self.act(who, Deed::UseNextAnimations);
            self.act(who, Deed::ForgetNextAnimations);
        }
        let joining = self.get_on(key, at_once);
        if joining == Joining::Failed {
            return false;
        }
        self.assign(key, true);
        if at_once && joining == Joining::Done {
            self.join(key);
        }
        self.animate(target, ActionKind::Enter, Some(who.into()));
        true
    }

    fn forget_all_animations(&mut self, who: ActorKey) {
        if self.is_near(who) {
            self.act(who, Deed::ForgetNextAnimations);
            self.act(who, Deed::ForgetAnimations);
        }
    }

    /// The rider gets on, with an animation unless `at_once`.
    fn get_on(&mut self, key: InteractionKey, at_once: bool) -> Joining {
        let Some(&Interaction { user, target, kind, .. }) = self.state.get(key) else { return Joining::Failed };
        let Some(mount) = self.scene.actor(target).filter(|_| self.scene.exists(user)) else { return Joining::Failed };
        if kind.is_passenger() && self.is_player(user) {
            self.act(user, Deed::TellVertibird(target));
        }
        if !at_once && !self.animate(user, ActionKind::Enter, Some(target)) {
            self.end(key, Manner::AtOnce);
            return Joining::Failed;
        }
        if kind.is_passenger() {
            if self.scene.has_controller(user) {
                self.act(user, Deed::WalkByPhysics(false));
            }
            if !self.is_player(user) {
                self.act(user, Deed::LeadByAi);
            }
        } else {
            self.take_over(user, mount);
        }
        let joining = if self.scene.has_model(target) {
            Joining::Done
        } else {
            self.await_model(key);
            Joining::Waits
        };
        if at_once {
            self.set_mounting(user, false);
            self.set_mounting(mount, false);
        }
        joining
    }

    /// The rider steers the mount from now on, and steals it if it belongs to somebody else.
    fn take_over(&mut self, rider: ActorKey, mount: ActorKey) {
        let is_own = self.scene.owns(rider, mount);
        if !is_own && !self.scene.is_free_to_take(mount) {
            self.act(rider, Deed::Steal(mount));
        }
        if self.is_player(rider) {
            if is_own {
                self.remember_mount(mount);
            }
            if self.scene.is_camera_on(rider) {
                self.act(rider, Deed::MountCamera(mount));
            }
            if self.scene.is_steered_directly(mount) {
                self.act(mount, Deed::LeadByPlayer);
            }
        } else {
            self.act(rider, Deed::LeadByAi);
        }
        self.act(mount, Deed::LookLike(rider));
    }

    /// Keeps the last mount of the player loaded, and only that one.
    fn remember_mount(&mut self, mount: ActorKey) {
        let before = self.state.last_mount.filter(|before| self.scene.exists(*before));
        if before != Some(mount) {
            let player = self.scene.player();
            if let Some(before) = before {
                self.act(player, Deed::ReleaseMount(before));
            }
            self.act(player, Deed::KeepMount(mount));
        }
        self.state.last_mount = Some(mount);
    }

    fn await_model(&mut self, key: InteractionKey) {
        if !self.state.waiting.contains(&key) {
            self.state.waiting.push(key);
        }
    }

    /// The rider goes where the mount goes from now on, as soon as both have their models.
    pub fn join(&mut self, key: InteractionKey) {
        let Some(&Interaction { user, target, .. }) = self.state.get(key) else { return };
        let Some(mount) = self.scene.actor(target).filter(|_| self.scene.exists(user)) else { return };
        if self.scene.has_model(target) {
            self.fix(key, user, mount);
        } else {
            self.await_model(key);
        }
    }

    /// Lets everybody join who waited for a model. To be done once in a frame.
    pub fn join_waiting(&mut self) {
        let mut place = 0;
        while let Some(&key) = self.state.waiting.get(place) {
            if self.join_late(key) == Joining::Waits {
                place += 1;
            } else if let Some(place) = self.state.waiting.iter().position(|other| *other == key) {
                self.state.waiting.swap_remove(place);
            }
        }
    }

    fn join_late(&mut self, key: InteractionKey) -> Joining {
        let Some(&Interaction { user, target, kind, .. }) = self.state.get(key) else { return Joining::Failed };
        let is_near = matches!(self.scene.attention(user), None | Some(Attention::High | Attention::MiddleHigh));
        let Some(mount) = self.scene.actor(target).filter(|_| self.scene.exists(user) && is_near) else {
            return Joining::Failed;
        };
        // A passenger counts as soon as they are in, whatever they are in.
        let is_settled = if kind.is_passenger() {
            self.scene.interacting(user) == Interacting::Yes
        } else {
            self.rest(user).is_done()
        };
        if is_settled {
            self.fix(key, user, mount)
        } else {
            self.end(key, Manner::AtOnce);
            Joining::Failed
        }
    }

    /// Fixes the rider to the mount.
    fn fix(&mut self, key: InteractionKey, rider: ActorKey, mount: ActorKey) -> Joining {
        if !self.scene.has_model(mount.into()) || !self.scene.has_model(rider.into()) {
            return Joining::Waits;
        }
        let Some(kind) = self.state.get(key).map(|interaction| interaction.kind) else { return Joining::Failed };
        let seat = match kind {
            Kind::Rider => {
                self.state.join(mount.into(), key, false);
                self.act(rider, Deed::BodyRides(mount.into()));
                None
            }
            Kind::Passenger { seat } => {
                if self.scene.is_in_physics(rider) {
                    self.act(rider, Deed::BodyRides(mount.into()));
                }
                seat.or_else(|| self.find_seat(key, rider, mount))
            }
        };
        if !self.scene.fix_to(rider, mount, seat, kind.is_passenger()) {
            return Joining::Failed;
        }
        if kind == Kind::Rider && self.have_graphs(rider, mount) {
            self.act(rider, Deed::FollowMount(mount));
        }
        if let Some(interaction) = self.state.all.get_mut(key) {
            interaction.is_joined = true;
        }
        Joining::Done
    }

    /// Looks for the seat that only this passenger has.
    pub(super) fn find_seat(&mut self, key: InteractionKey, rider: ActorKey, mount: ActorKey) -> Option<Link<Keyword>> {
        let own = super::own_seat(&self.scene.seats(mount), |seat| self.scene.has_keyword(rider, seat));
        if let (Some(own), Some(interaction)) = (own, self.state.all.get_mut(key)) {
            interaction.kind = Kind::Passenger { seat: Some(own) };
        }
        own
    }

    fn have_graphs(&self, rider: ActorKey, mount: ActorKey) -> bool {
        self.scene.has_graphs(mount.into()) && self.scene.has_graphs(rider.into())
    }

    /// The rider does not go where the mount goes any more. `keeps_graphs` if their graphs go apart in another way, and
    /// `is_over` if they will not join again.
    fn part(&mut self, key: InteractionKey, keeps_graphs: bool, is_over: bool) {
        let Some(&Interaction { user, target, kind, .. }) = self.state.get(key) else { return };
        if !self.scene.exists(user) {
            return;
        }
        self.act(user, Deed::Unfix);
        if is_over && let Some(interaction) = self.state.all.get_mut(key) {
            interaction.is_joined = false;
        }
        if !keeps_graphs
            && kind == Kind::Rider
            && let Some(mount) = self.scene.actor(target)
            && self.have_graphs(user, mount)
        {
            self.act(user, Deed::StopFollowingMount(mount));
        }
    }

    /// Lets the first interaction of somebody rest, as one of both is not loaded any more. `is_over` if it does not go
    /// on later.
    pub fn suspend(&mut self, who: impl Into<ReferenceKey>, is_over: bool) {
        if let Some((key, _)) = self.state.first(who) {
            self.part(key, false, is_over);
        }
    }

    /// Lets an interaction end: the rider gets off. Returns whether their animation for it has begun. Otherwise the
    /// interaction is over already.
    pub fn end(&mut self, key: InteractionKey, manner: Manner) -> bool {
        let Some(&Interaction { user, target, .. }) = self.state.get(key) else { return false };
        let mut is_ending = false;
        if self.scene.exists(user) && self.scene.is_there(target) && self.scene.attention(user).is_some() {
            let rest = match self.rest(user) {
                Rest::Up => Rest::Up,
                Rest::WantsToSit | Rest::WaitsToSit | Rest::Sits | Rest::WantsToStand => Rest::WantsToStand,
                Rest::WantsToSleep | Rest::WaitsToSleep | Rest::Sleeps | Rest::WantsToWake => Rest::WantsToWake,
            };
            self.set_rest(user, rest);
            let (own, of_mount) = match manner {
                Manner::Normal => (ActionKind::Exit, ActionKind::Exit),
                Manner::Quick => (ActionKind::ExitQuickly, ActionKind::ExitQuickly),
                Manner::AtOnce => (ActionKind::BeginAnewAtOnce, ActionKind::ExitQuickly),
            };
            is_ending = self.get_off(key, own, manner == Manner::AtOnce);
            self.animate(target, of_mount, Some(user.into()));
        }
        if !is_ending {
            self.drop_interaction(key, false);
        }
        is_ending
    }

    fn get_off(&mut self, key: InteractionKey, action: ActionKind, at_once: bool) -> bool {
        let Some(&Interaction { user, target, kind, .. }) = self.state.get(key) else { return false };
        let mut has_begun = false;
        if let Some(mount) = self.scene.actor(target) {
            let (is_player, is_passenger) = (self.is_player(user), kind.is_passenger());
            if is_passenger && is_player {
                self.act(user, Deed::EndJourney);
            } else if !is_passenger && self.have_graphs(user, mount) {
                self.act(user, Deed::StopFollowingMount(mount));
            }
            has_begun = self.animate(user, action, Some(target));
            self.act(mount, Deed::LeadByAi);
            if !is_passenger {
                self.act(user, Deed::LookLike(mount));
            }
            if at_once || !has_begun {
                if is_passenger && is_player {
                    self.act(user, Deed::EndSeatCamera);
                }
                if self.scene.attention(user).is_some() {
                    self.set_rest(user, Rest::Up);
                }
                self.finish(key);
            }
        }
        if !kind.is_passenger() {
            self.part(key, true, true);
        }
        has_begun
    }

    /// The rider has got off. Whoever plays the animation calls this when it says so.
    pub fn finish(&mut self, key: InteractionKey) {
        let Some(&Interaction { user, target, kind, .. }) = self.state.get(key) else { return };
        if !self.scene.exists(user) {
            return;
        }
        if self.scene.has_controller(user) {
            self.act(user, Deed::StandBelowBody { walks: kind.is_passenger() });
        }
        if let Some(mount) = self.scene.actor(target) {
            self.set_mounting(user, false);
            self.set_mounting(mount, false);
        }
        self.end_all(user);
        if kind == Kind::Rider {
            self.act(user, Deed::FindMovement);
            if self.is_player(user) {
                self.act(user, Deed::EndMountCamera);
            }
            self.act(user, Deed::StopBlocking);
        }
    }

    /// The same for the first interaction of somebody.
    pub fn finish_first(&mut self, who: impl Into<ReferenceKey>) {
        if let Some((key, _)) = self.state.first(who) {
            self.finish(key);
        }
    }

    /// The first interaction of somebody has begun: the animation says that the rider sits.
    pub fn join_first(&mut self, who: impl Into<ReferenceKey>) {
        if let Some((key, _)) = self.state.first(who) {
            self.join(key);
        }
    }

    pub(super) fn set_mounting(&mut self, who: ActorKey, is_mounting: bool) {
        self.scene.set_mounting(who, is_mounting);
        let seconds = is_mounting.then_some(self.habits.patience.mounting);
        if let Some(user) = self.near_mut(who) {
            user.mounting_seconds = seconds;
        }
    }

    pub(super) fn carries_passengers(&self, mount: ActorKey) -> bool {
        self.scene.has_label(mount.into(), Label::CarriesPassengers)
    }
}
