//! Getting on a mount and off it again: who may, how it is asked for, and how the packages for it go on.

use f4_core::settings::settings;
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{Deed, Label, Lead, Leaving, Manner, Order, Room, Scene, Seating, mount_point};
use crate::{
    life::{Flight, Weapon},
    packages::tree::use_object::activation::Rest,
};

settings! {
    /// How far people look for a mount.
    pub struct MountSearch {
        /// How near a mount has to be, in game units.
        distance: f32 = Game("fAIHorseSearchDistance", 3000.0),
    }
}

/// What a mount does that has no room beside it for its rider to get on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overtaking {
    /// It has found a place: its package is done.
    Clear,
    /// It is on its way to another place.
    Walks,
}

impl<S: Scene> Seating<'_, S> {
    /// Whether somebody can ride this mount. Who does not get on `at_once` has to be near.
    pub fn can_mount(&self, rider: ActorKey, mount: ActorKey, at_once: bool) -> bool {
        self.scene.is_mount(mount)
            && !self.scene.is_dead(mount)
            && (at_once || matches!(self.scene.flight(mount), Flight::None | Flight::Perching))
            && self.has_seat_for(rider, mount)
            && !self.is_on_mount(rider)
            && (at_once || self.scene.distance_squared(mount, rider) <= self.habits.search.distance.powi(2))
    }

    /// Whether somebody could take a mount now: nobody rides it, and nobody else has.
    pub fn can_use_mount(&self, who: ActorKey) -> bool {
        !self.scene.is_mount(who) && self.state.first(who).is_none()
    }

    /// Whether the riders of a mount can get off: it stands, sits on a perch or hovers.
    pub fn can_be_left(&self, mount: ActorKey) -> bool {
        matches!(self.scene.flight(mount), Flight::None | Flight::Perching | Flight::Hovering)
    }

    /// Lets somebody get on a mount, or puts them there `at_once` if they ride it already as far as one can tell.
    /// Returns whether they can go on. Somebody without a free seat can, but does nothing.
    pub fn mount(&mut self, who: ActorKey, mount: ActorKey, at_once: bool) -> bool {
        let has_seat = at_once || self.has_seat_for(who, mount);
        let mut is_possible = true;
        if has_seat {
            if self.scene.attention(who).is_some() {
                self.set_rest(who, Rest::WantsToSit);
            }
            let interaction =
                if at_once { self.state.first(who).map(|(key, _)| key) } else { Some(self.pair(who, mount)) };
            is_possible = interaction.is_some_and(|interaction| self.begin(who, interaction, at_once));
            if at_once && self.scene.flight(mount) != Flight::None {
                self.act(who, Deed::JoinSky);
            }
        }
        if !is_possible || !has_seat {
            self.set_mounting(who, false);
            self.set_mounting(mount, false);
        }
        is_possible
    }

    /// Lets somebody get off their mount. Returns whether an animation for it has begun.
    pub fn dismount(&mut self, who: ActorKey, manner: Manner) -> bool {
        if !self.is_on_mount(who) {
            return false;
        }
        if self.is_player(who)
            && let Some(mount) = self.mount_of_any_kind(who)
            && self.scene.is_camera_on(mount)
        {
            self.act(who, Deed::LookAtMe);
        }
        let interaction = self.state.first(who).map(|(key, _)| key);
        interaction.is_some_and(|interaction| self.end(interaction, manner))
    }

    fn mount_of_any_kind(&self, who: ActorKey) -> Option<ActorKey> {
        self.scene.actor(self.state.first(who)?.1.target)
    }

    /// Puts somebody back on the mount that they ride, as after loading. Returns whether they are on it.
    pub fn remount(&mut self, who: ActorKey) -> bool {
        if !self.is_on_mount(who) {
            return false;
        }
        let Some(mount) = self.mount_of_any_kind(who) else { return false };
        self.go_to(who, Some(mount.into()));
        self.mount(who, mount, true)
    }

    /// Puts somebody straight into furniture or on a mount. Returns whether they are there.
    pub fn snap_to(&mut self, who: ActorKey, target: ReferenceKey) -> bool {
        if self.scene.attention(who).is_none() {
            return false;
        }
        if self.near(who).and_then(|user| user.occupied) == Some(target) {
            return true;
        }
        if !self.scene.has_model(who.into()) || !self.scene.has_model(target) {
            return false;
        }
        if let Some(mount) = self.scene.actor(target).filter(|mount| self.scene.is_mount(*mount)) {
            self.pair(who, mount);
            return self.remount(who);
        }
        if self.scene.furniture(target).is_none() || self.free_place(target, None, None).is_none() {
            return false;
        }
        let place = self.free_place(target, Some(who), None);
        self.put_there(who, Some(target), place)
    }

    /// The first place of furniture that somebody can have. `reserved_at` is the time if reservations count.
    pub fn free_place(
        &self,
        furniture: ReferenceKey,
        who: Option<ActorKey>,
        reserved_at: Option<f32>,
    ) -> Option<u32> {
        let record = self.scene.furniture(furniture)?;
        let nobody = super::Places::default();
        let places = self.state.places(furniture).unwrap_or(&nobody);
        let has = |label| who.is_some_and(|who| self.scene.has_keyword(who, label));
        places.first_free(record, who, reserved_at, has, |user| self.scene.exists(user))
    }

    /// Lets somebody get a package to ride: this mount, or the one that they have, that they are linked to, or that is
    /// near and theirs. Far away from the player, they are on it at once. Returns whether that works out.
    pub fn want_on(&mut self, who: ActorKey, wanted: Option<ActorKey>) -> bool {
        self.act(who, Deed::ForgetPath);
        let Some(mount) = wanted.or_else(|| self.own_mount(who, self.scene.has_model(who.into()))) else {
            return false;
        };
        let has_model = self.scene.has_model(mount.into());
        if !has_model && self.scene.is_model_loading(mount.into()) {
            return true;
        }
        let attention = self.scene.attention(who);
        let is_near = matches!(attention, None | Some(Attention::High | Attention::MiddleHigh));
        if !self.can_mount(who, mount, !is_near) || !has_model {
            return false;
        }
        if !is_near {
            if self.scene.flight(mount) == Flight::None {
                self.pair(who, mount);
                return false;
            }
            self.act(who, Deed::GoWith(mount));
            self.act(who, Deed::JoinSky);
            return true;
        }
        if self.rest(who) != Rest::Up {
            self.want_up(who);
            return true;
        }
        self.go_to(who, Some(mount.into()));
        if attention == Some(Attention::MiddleHigh) {
            self.pair(who, mount);
            self.mount(who, mount, true);
            return self.carries_passengers(mount);
        }
        if !self.find_mount_point(who, mount, Vec3::ZERO) {
            self.clear(who, Some(Rest::Up));
            return false;
        }
        if self.is_player(who) {
            if self.carries_passengers(mount) {
                self.act(who, Deed::SeatCamera(mount.into()));
            }
            self.act(who, Deed::Lead(Lead::In));
            self.act(mount, Deed::LimitInput(mount.into()));
        }
        self.act(who, Deed::GetOn(mount));
        self.act(mount, Deed::ForgetPath);
        self.set_mounting(mount, true);
        self.set_mounting(who, true);
        self.read_next_animations(who, mount.into());
        true
    }

    /// Asks for the animations for where somebody goes.
    fn read_next_animations(&mut self, who: ActorKey, about: ReferenceKey) {
        if self.is_near(who) {
            self.act(who, Deed::ForgetNextAnimations);
            self.state.user_mut(who).has_begun = false;
            self.scene.read_animations(who, about);
        }
    }

    /// The mount of somebody: the one that they have, the one that they are linked to, or one near them that nobody
    /// rides and that is theirs.
    fn own_mount(&self, who: ActorKey, looks_around: bool) -> Option<ActorKey> {
        let own = self.scene.kept_mount(who).or_else(|| self.scene.linked_mount(who));
        match own {
            Some(own) => self.scene.actor(own),
            None if looks_around => {
                self.scene.people_near().into_iter().find(|other| self.is_mount_for(who, *other))
            }
            None => None,
        }
    }

    fn is_mount_for(&self, who: ActorKey, mount: ActorKey) -> bool {
        self.scene.exists(mount)
            && self.scene.is_horse(mount)
            && !self.is_ridden(mount)
            && self.scene.distance_squared(mount, who) <= self.habits.search.distance.powi(2)
            && !self.scene.is_mounting(mount)
            && self.scene.owns(who, mount)
    }

    /// Lets somebody ride again after loading who rode before, if their mount is there.
    pub fn find_mount_after_loading(&mut self, who: ActorKey) {
        if !self.is_on_mount(who)
            && let Some(mount) = self.own_mount(who, true)
            && self.can_mount(who, mount, true)
        {
            self.pair(who, mount);
        }
    }

    /// Finds the point from which somebody gets on a mount, or to which they get off it with an `offset`. Returns whether
    /// there is one.
    fn find_mount_point(&mut self, who: ActorKey, mount: ActorKey, offset: Vec3) -> bool {
        if !self.is_near(who) {
            return false;
        }
        if !self.carries_passengers(mount) {
            self.state.user_mut(who).mount_point = mount_point(&self.scene.stance(mount), offset);
            return true;
        }
        let seats = self.scene.seats(mount);
        let seat = super::own_seat(&seats, |seat| self.scene.has_keyword(who, seat))
            .or_else(|| super::first_free_seat(&seats, |seat| self.is_seat_taken(mount, seat)));
        let Some(place) = self.scene.seat_place(mount, seat) else { return false };
        let Some((way, scale)) = self.scene.way_to_seat(who, mount) else {
            if !self.is_player(who) && self.scene.armor_keeps_out(who, mount) {
                self.act(who, Deed::LeavePowerArmor);
            }
            return false;
        };
        let user = self.state.user_mut(who);
        (user.mount_point, user.way_in.heading) = super::seat_entry(&place, &way, scale);
        true
    }

    /// Lets somebody get a package to get off their mount. Returns false if they ride none, or are about to get on or
    /// off. It is true even if the mount flies or there is no room, so that they stay where they are.
    pub fn want_off(&mut self, who: ActorKey) -> bool {
        if !self.is_on_mount(who) || self.scene.is_mounting(who) {
            return false;
        }
        if !matches!(self.scene.attention(who), None | Some(Attention::High | Attention::MiddleHigh)) {
            self.end_all(who);
            return false;
        }
        let Some(mount) = self.mount_of(who) else { return false };
        if self.can_be_left(mount) && !self.scene.is_jumping(who) && self.has_room_to_get_off(who, mount) {
            if self.is_player(who) {
                self.act(who, Deed::Lead(Lead::Out));
            }
            self.act(who, Deed::GetOff(mount));
            self.set_mounting(who, true);
        }
        true
    }

    /// Whether the player has room beside their mount. Nobody asks for others, or for passengers.
    fn has_room_to_get_off(&mut self, who: ActorKey, mount: ActorKey) -> bool {
        if !self.is_player(who) || self.is_passenger(who) {
            return true;
        }
        let offset = self.scene.stance(mount).offset_off;
        self.find_mount_point(who, mount, offset);
        let point = self.near(who).unwrap_or_default().mount_point;
        if !self.scene.has_controller(who) || self.scene.has_room(who, point, Room::GettingOff) {
            return true;
        }
        self.act(who, Deed::SoundRefusal);
        false
    }

    /// Finds out whether there is room beside a mount for its rider to get on. Without a rider there always is.
    pub fn is_mount_point_clear(&self, mount: ActorKey) -> bool {
        /// How much nearer to the mount there has to be room as well, in game units.
        const STEP: f32 = 25.0;

        let Some(rider) = self.rider_of(mount).filter(|_| self.scene.has_model(mount.into())) else { return true };
        if !self.scene.has_controller(rider) {
            return true;
        }
        let point = self.near(rider).unwrap_or_default().mount_point;
        let nearer = || {
            let way = self.scene.position(mount) - point;
            let length = way.length();
            point + if length > SMALL { way / length * STEP } else { Vec3::ZERO }
        };
        self.scene.has_room(rider, point, Room::GettingOn)
            && self.scene.has_room(rider, nearer(), Room::GettingOn)
    }

    /// Lets somebody go on with getting on a mount, in each frame of their package for it: they put their weapon away,
    /// wait for the animation and for other passengers, and get on.
    pub fn go_on_mounting(&mut self, who: ActorKey, mount: ActorKey) {
        match self.scene.weapon(who) {
            Weapon::Away => {}
            Weapon::WantsToDraw | Weapon::Drawing => return,
            _ => {
                self.act(who, Deed::PutWeaponAway);
                return;
            }
        }
        if !self.scene.has_next_animations(who) || self.carries_passengers(mount) && self.is_seat_changing(mount) {
            return;
        }
        if self.scene.has_shield(who) {
            self.act(who, Deed::HideShield(true));
        }
        let point = self.near(who).unwrap_or_default().mount_point;
        self.act(who, Deed::MoveTo(point));
        if self.mount(who, mount, false) {
            self.act(who, Deed::FinishStep);
        } else {
            self.want_on(who, Some(mount));
        }
    }

    /// Lets somebody go on with getting off their mount, in each frame of their package for it. Everybody but the player
    /// waits until the mount stands or hovers.
    pub fn go_on_dismounting(&mut self, who: ActorKey) {
        let mount = self.mount_of(who);
        if self.is_player(who) || mount.is_none_or(|mount| self.can_be_left(mount)) {
            self.dismount(who, Manner::Normal);
            self.act(who, Deed::FinishStep);
            if let Some(mount) = mount {
                self.act(mount, Deed::BlockFlight(false));
            }
        }
    }

    /// Lets a mount go on with looking for a place where its rider has room to get on, in each frame of its package for
    /// it. `is_clear` is whether it stands at one, and `walk` says how its last way ended.
    pub fn go_on_clearing(&mut self, mount: ActorKey, is_clear: bool, has_arrived: bool) -> Overtaking {
        if is_clear {
            self.act(mount, Deed::Halt);
            if let Some(rider) = self.rider_of(mount) {
                self.act(rider, Deed::Halt);
            }
            self.act(mount, Deed::FinishStep);
            return Overtaking::Clear;
        }
        if has_arrived {
            /// How far away the mount tries it again, in game units.
            const LEAST: f32 = 1000.0;
            const MOST: f32 = 2000.0;
            /// How near to that there has to be a place where it can walk.
            const TOLERANCE: f32 = 500.0;

            let random = self.scene.random();
            let way = Vec3::new(random.unit(), random.unit(), 0.0);
            let length = way.length();
            let direction = if length > SMALL { way * (1.0 / length) } else { Vec3::ZERO };
            let distance = (random.unit() * MOST).max(LEAST);
            let goal = direction * distance + self.scene.position(mount);
            let goal = self.scene.walkable_near(mount, goal, TOLERANCE);
            if let Some(user) = self.near_mut(mount) {
                user.mount_point = goal;
            }
            self.act(mount, Deed::WalkTo(goal));
        }
        Overtaking::Walks
    }

    /// Lets a mount get a package to look for a place where its rider has room.
    pub fn want_clear(&mut self, mount: ActorKey) {
        if self.scene.attention(mount).is_some() {
            self.act(mount, Deed::FindRoom);
        }
    }

    /// Takes the time off that somebody can still take to get on or off. It stands still while the mount flies.
    pub fn count_mounting(&mut self, who: ActorKey, seconds: f32) {
        let Some(left) = self.near(who).and_then(|user| user.mounting_seconds) else { return };
        let counts = self.mount_of(who).is_none_or(|mount| self.can_be_left(mount));
        let left = if counts { left - seconds } else { left };
        self.state.user_mut(who).mounting_seconds = Some(left);
        if left <= 0.0 {
            self.set_mounting(who, false);
        }
    }

    /// Nobody gets on or off any more if the package for it has failed.
    pub fn give_up_mounting(&mut self, who: ActorKey) {
        if matches!(self.scene.order(who), Some(Order::Mount | Order::Dismount))
            && let Some(mount) = self.scene.order_target(who).and_then(|target| self.scene.actor(target))
            && self.scene.is_mount(mount)
        {
            self.set_mounting(who, false);
            self.set_mounting(mount, false);
        }
    }

    /// Lets everybody go along whose mount is put somewhere at once. The player gets off instead.
    pub fn bring_riders(&mut self, mount: ActorKey) {
        for (key, _) in self.state.of(mount).map(|(key, it)| (key, *it)).collect::<Vec<_>>() {
            let Some(rider) = self.state.get(key).map(|it| it.user).filter(|rider| self.scene.exists(*rider)) else {
                continue;
            };
            if self.is_player(rider) {
                self.dismount(rider, Manner::AtOnce);
            } else {
                self.act(rider, Deed::GoWith(mount));
            }
        }
    }

    /// Puts a mount at a marker, where it stays.
    pub fn place_mount(&mut self, mount: ActorKey, marker: ReferenceKey) {
        self.act(mount, Deed::WarpTo(marker));
        self.act(mount, Deed::StandStill);
    }

    /// Lets a mount that flies land, so that its riders can get off. Returns whether it does now.
    ///
    /// One that fights stays on the ground from then on. Another one lands if it flies along a route.
    pub fn force_landing(&mut self, mount: ActorKey) -> bool {
        if self.scene.is_fighting(mount) {
            self.act(mount, Deed::BlockFlight(true));
            return false;
        }
        let is_on_route = self.scene.attention(mount).is_some() && self.scene.flies_route(mount);
        if is_on_route {
            self.act(mount, Deed::Land);
        }
        is_on_route
    }

    /// Whether a mount lets its rider fight.
    pub fn allows_combat(&self, mount: ActorKey) -> bool {
        self.carries_passengers(mount) || self.scene.race_allows_combat(mount)
    }

    /// Whether somebody is a mount, by what they are: a horse, or something with seats.
    pub fn should_be_mount(&self, who: ActorKey) -> bool {
        self.scene.has_label(who.into(), Label::Horse) || self.carries_passengers(who)
    }

    /// Lets everybody but the player get off who rides on a mount that begins to fight.
    pub fn others_on(&self, mount: ActorKey) -> Vec<ActorKey> {
        let riders = self.state.of(mount).map(|(_, interaction)| interaction.user);
        riders.filter(|rider| self.scene.exists(*rider) && !self.is_player(*rider)).collect()
    }

    /// Lets somebody stop using what they use, if their package for that had no other end.
    pub fn end_hour_of_getting_up(&mut self, who: ActorKey) {
        if self.is_near(who) {
            self.stop_at_once(who, Leaving::AT_ONCE);
        }
    }
}

/// A length below which there is no direction, in game units.
const SMALL: f32 = 1e-6;
