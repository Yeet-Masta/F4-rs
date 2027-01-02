//! Getting into furniture, and how far somebody is with it.

use f4_forms::activator::Furniture;
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{Approach, CAN_SLEEP, Deed, Interaction, Label, Leaving, Order, Scene, Seating, WayIn, ways::place_of};
use crate::{
    life::{Interacting, Weapon},
    packages::tree::use_object::activation::Rest,
};

impl<S: Scene> Seating<'_, S> {
    /// Lets somebody go to some furniture or a mount, without a place yet. Nothing makes them give up what they had.
    ///
    /// Returns whether they can. People who are far away cannot.
    pub fn go_to(&mut self, who: ActorKey, goal: Option<ReferenceKey>) {
        if goal.is_none() {
            self.clear(who, None);
        } else if let Some(user) = self.near_mut(who) {
            user.goal = goal;
        }
    }

    /// Reserves a place of some furniture for somebody, and lets them go there. `way` gives the [best](super::best_entry)
    /// place and how they get into it. Returns whether they have one.
    pub fn reserve(
        &mut self,
        who: ActorKey,
        furniture: ReferenceKey,
        way: impl FnOnce(&mut Self) -> Option<Approach>,
    ) -> bool {
        self.go_to(who, Some(furniture));
        if !self.is_near(who) {
            return false;
        }
        let Some(approach) = way(self) else { return false };
        self.approach(who, furniture, approach);
        let is_reserved = self.reserve_place(furniture, approach.place, who);
        if !is_reserved {
            self.clear(who, None);
        }
        is_reserved
    }

    /// Lets somebody get into a place of their furniture in this way from now on.
    pub fn approach(&mut self, who: ActorKey, furniture: ReferenceKey, approach: Approach) {
        if approach.way_in.animation.is_some_and(|animation| animation.graph != 0) {
            self.act(who, Deed::ForgetNextAnimations);
            self.state.user_mut(who).has_begun = false;
            self.scene.read_animations(who, furniture);
        }
        let user = self.state.user_mut(who);
        user.goal_place = Some(approach.place);
        user.way_in = approach.way_in;
    }

    /// Reserves a place. Returns false if another person has it.
    pub fn reserve_place(&mut self, furniture: ReferenceKey, place: u32, who: ActorKey) -> bool {
        self.act(furniture, Deed::NoteChange);
        let scene = &*self.scene;
        self.state.places_mut(furniture).reserve(place, who, scene.now(), |user| scene.exists(user))
    }

    /// Gives up the place that somebody has reserved.
    pub fn give_up_place(&mut self, who: ActorKey) {
        let Some(user) = self.near(who) else { return };
        if let Some(furniture) = user.goal {
            self.let_place_go(furniture, user.goal_place, who);
        }
    }

    pub(super) fn let_place_go(&mut self, furniture: ReferenceKey, place: Option<u32>, who: ActorKey) {
        self.act(furniture, Deed::NoteChange);
        let now = self.scene.now();
        let end = now + self.habits.keeping.seconds_after;
        let scene = &*self.scene;
        let places = self.state.places_mut(furniture);
        places.give_up(place.unwrap_or(u32::MAX), who, now, end, |user| scene.exists(user));
    }

    /// Lets somebody who stands at their furniture get into it, one step for each call: they put their weapon away,
    /// wait for the animations, and begin. Returns false if they cannot.
    pub fn get_in(&mut self, who: ActorKey) -> bool {
        let Some(user) = self.near(who) else { return false };
        if self.scene.is_warning(who) {
            return false;
        }
        let is_at_once = self.scene.order(who) == Some(Order::UseAtOnce);
        let Some(furniture) = user.goal else { return false };
        if !self.scene.has_model(furniture) && !self.is_perch(furniture) && !is_at_once {
            return false;
        }
        if self.must_put_weapon_away(who, furniture) {
            self.act(who, Deed::PutWeaponAway);
            return true;
        }
        self.act(who, Deed::HideShield(true));
        let lies = self.is_for_sleeping(user.goal);
        if self.rest(who) == Rest::Up {
            self.act(who, Deed::StopSneaking);
            let other = user.goal_place.and_then(|place| self.place_user(furniture, place));
            if !is_at_once && other.is_some_and(|other| other != who) {
                self.set_rest(who, Rest::Up);
                return true;
            }
            if user.way_in.animation.is_some() {
                self.act(who, Deed::UseNextAnimations);
                self.act(who, Deed::ForgetNextAnimations);
            }
            self.set_rest(who, if lies { Rest::WantsToSleep } else { Rest::WantsToSit });
            self.take_place(furniture, user.goal_place, who);
        }
        if matches!(self.rest(who), Rest::WantsToSit | Rest::WantsToSleep) {
            self.act(who, Deed::ForgetPath);
            if self.scene.has_animations(who) && self.scene.play_way_in(who, furniture, &user.way_in) {
                self.set_rest(who, if lies { Rest::WaitsToSleep } else { Rest::WaitsToSit });
                self.adjust_to(who, furniture);
            }
        }
        true
    }

    fn must_put_weapon_away(&self, who: ActorKey, furniture: ReferenceKey) -> bool {
        /// The flag of furniture that people can use with a weapon in their hands.
        const ALLOWS_WEAPON: u32 = 1 << 23;
        let allows_weapon = || self.scene.furniture(furniture).is_some_and(|record| record.flags & ALLOWS_WEAPON != 0);
        self.scene.weapon(who) != Weapon::Away
            && !self.scene.is_alert(who)
            && !allows_weapon()
    }

    /// What some furniture does with somebody who has begun to get into it.
    fn adjust_to(&mut self, who: ActorKey, furniture: ReferenceKey) {
        if self.is_player(who)
            && self.scene.furniture(furniture).is_some()
            && self.scene.has_label(furniture, Label::Workbench)
        {
            self.act(who, Deed::ShowWorkbench(furniture));
        }
        if self.scene.has_label(furniture, Label::ChangesSize) {
            self.change_size(who, 1.0);
            self.act(who, Deed::NoteChange);
            self.act(who, Deed::KeepSize);
        }
        if self.scene.has_label(furniture, Label::PowerArmor) {
            self.act(who, Deed::EnterPowerArmor { armor: furniture, at_once: false });
        }
    }

    fn change_size(&mut self, who: ActorKey, to: f32) {
        if self.scene.has_model(who.into()) {
            let times = self.habits.size;
            let seconds = if self.is_player(who) { times.player } else { times.others };
            self.act(who, Deed::ChangeModelSize { to, seconds });
        }
    }

    /// Lets somebody who is at their furniture get in, or does it at once if they have no place.
    pub fn arrive(&mut self, who: ActorKey) {
        if self.scene.is_time_skipped() {
            return;
        }
        let Some(user) = self.near(who) else { return };
        if user.goal_place.is_none() {
            self.stop_at_once(who, Leaving::AT_ONCE);
        } else if !self.get_in(who) {
            self.scene.act(who.into(), Deed::FailAction);
        }
    }

    /// Says how far somebody is in sitting or lying down, and does what follows from it.
    ///
    /// Whoever plays the animations calls this when they say that somebody sits, lies or stands.
    pub fn set_rest(&mut self, who: ActorKey, rest: Rest) {
        if !self.is_near(who) {
            return;
        }
        let before = self.rest(who);
        let begins = matches!(rest, Rest::WantsToSit | Rest::WantsToSleep) || before == Rest::Up && rest.is_done();
        let user = self.state.user_mut(who);
        if begins {
            (user.occupied, user.occupied_place) = (user.goal, user.goal_place);
        }
        let (furniture, place) = (user.occupied, user.occupied_place);
        let is_mount = furniture.is_some_and(|furniture| self.is_mount(furniture));
        let was_complete = furniture.is_some_and(|furniture| self.is_group_complete(furniture));

        if let Some(furniture) = furniture.filter(|_| !is_mount)
            && rest.is_done()
            && !before.is_done()
            && !self.is_player(who)
            && self.scene.has_model(who.into())
        {
            self.take_place(furniture, place, who);
        }
        if rest != before {
            self.follow_rest(who, rest, furniture, is_mount);
            if begins {
                self.share_events(who, furniture, is_mount);
            }
            if !is_mount && rest == Rest::Up {
                self.stop_sharing_events(who, furniture);
            }
            self.finish_mounting(who, rest);
            if before == Rest::Sleeps {
                self.act(who, Deed::MoveByAnimation);
            }
        }
        if self.scene.has_controller(who) {
            if matches!(rest, Rest::WantsToSit | Rest::WantsToSleep) {
                self.seat_body(who, furniture, place);
            } else if rest == Rest::Up && before != Rest::Up {
                self.stand_body_up(who);
            }
        }
        self.show_rest(who, rest);
        if rest == Rest::Up && before != Rest::Up {
            let user = self.state.user(who);
            if user.occupied == user.goal {
                self.clear(who, Some(Rest::Up));
            }
            self.clear_occupied(who, Some(Rest::Up));
        }
        self.act(who, Deed::UpdateSounds);
        if let Some(furniture) = furniture {
            self.tell_change(who, furniture, [before, rest], was_complete);
        }
    }

    /// Tells others that somebody comes or goes.
    fn tell_change(
        &mut self,
        who: ActorKey,
        furniture: ReferenceKey,
        [before, rest]: [Rest; 2],
        was_complete: bool,
    ) {
        let (enters, leaves) = (rest.is_done() && !before.is_done(), before.is_done() && !rest.is_done());
        let begins = before == Rest::Up && rest != Rest::Up;
        if (begins || leaves) && (!self.is_player(who) || self.scene.tells_of_player()) {
            self.act(who, if leaves { Deed::TellLeave(furniture) } else { Deed::TellBegin(furniture) });
        }
        let is_complete = enters && self.is_group_complete(furniture);
        if is_complete || leaves && was_complete {
            self.act(furniture, Deed::ChangeGroup { by: who, is_complete });
        }
    }

    /// Whether everybody is there whom some furniture waits for. Most furniture waits for nobody.
    fn is_group_complete(&self, furniture: ReferenceKey) -> bool {
        self.scene
            .furniture(furniture)
            .is_some_and(|record| Self::needs_everybody(record) && self.is_complete(furniture, record))
    }

    /// What follows for somebody from how far they are now.
    fn follow_rest(&mut self, who: ActorKey, rest: Rest, furniture: Option<ReferenceKey>, is_mount: bool) {
        /// How long it takes until somebody who lies falls asleep, in seconds.
        const UNTIL_ASLEEP: f32 = 5.0;

        let patience = self.habits.patience;
        match rest {
            Rest::WantsToSit | Rest::WantsToSleep => self.state.user_mut(who).animation_seconds = patience.start,
            Rest::WaitsToSit | Rest::WaitsToSleep | Rest::WantsToStand | Rest::WantsToWake => {
                self.state.user_mut(who).animation_seconds = patience.animation;
            }
            Rest::Sits | Rest::Sleeps => {
                if rest == Rest::Sleeps {
                    self.state.user_mut(who).sleep_seconds = UNTIL_ASLEEP;
                }
                self.act(who, Deed::HideShield(true));
                if let Some(furniture) = furniture.filter(|_| !is_mount) {
                    self.act(who, Deed::TellIn(furniture));
                }
                if let Some(furniture) = furniture.filter(|furniture| self.scene.has_spell(*furniture)) {
                    self.act(who, Deed::FeelSpell(furniture));
                }
                self.state.user_mut(who).animation_seconds = 0.0;
            }
            Rest::Up => {
                if let Some(furniture) = furniture {
                    self.act(who, Deed::TellOut(furniture));
                }
                self.act(who, Deed::HideShield(false));
                if furniture.is_some_and(|furniture| self.scene.has_label(furniture, Label::ChangesSize)) {
                    let [model, own] = self.scene.kept_size(who);
                    self.change_size(who, model);
                    self.act(who, Deed::SetSize(in_percent(own)));
                    self.act(who, Deed::ForgetSize);
                }
                self.state.user_mut(who).animation_seconds = 0.0;
            }
        }
    }

    /// Lets the graphs of somebody get the events of their furniture. Mounts lead their rider in another way.
    pub(super) fn share_events(&mut self, who: ActorKey, furniture: Option<ReferenceKey>, is_mount: bool) {
        if let Some(furniture) = furniture.filter(|_| !is_mount)
            && self.scene.has_graphs(furniture)
            && self.scene.has_graphs(who.into())
        {
            self.act(who, Deed::ShareEvents(furniture));
        }
    }

    fn stop_sharing_events(&mut self, who: ActorKey, furniture: Option<ReferenceKey>) {
        if let Some(furniture) = furniture
            && self.scene.has_graphs(furniture)
            && self.scene.has_graphs(who.into())
        {
            self.act(who, Deed::StopSharingEvents(furniture));
        }
    }

    /// Somebody who sits on a mount, or stands beside it, does not get on or off any more.
    fn finish_mounting(&mut self, who: ActorKey, rest: Rest) {
        if !matches!(rest, Rest::Up | Rest::Sits) {
            return;
        }
        if let Some((_, &Interaction { user, target, .. })) = self.state.first(who)
            && let Some(target) = self.scene.actor(target)
            && self.scene.exists(user)
        {
            self.set_mounting(user, false);
            self.set_mounting(target, false);
        }
    }

    /// The body of somebody who gets into a place, or onto a mount, only follows their animation from now on.
    fn seat_body(&mut self, who: ActorKey, furniture: Option<ReferenceKey>, place: Option<u32>) {
        let Some(furniture) = furniture else { return };
        let is_mount = self.is_mount(furniture);
        let has_marker = |place: u32| {
            self.scene.furniture(furniture).is_some_and(|record| (place as usize) < record.markers.len())
        };
        if !is_mount && !self.is_perch(furniture) && !place.is_some_and(has_marker) {
            return;
        }
        if self.scene.has_model(who.into()) {
            self.act(who, Deed::SetInFurniture(true));
        }
        if self.scene.has_graphs(who.into()) {
            self.act(who, Deed::KnowPhysics(false));
        }
        self.act(who, Deed::BodyFollowsAnimation);
        if self.scene.has_controller(who) {
            self.act(who, Deed::CollideWithPeople(false));
        }
        self.act(who, Deed::BodyRides(if is_mount { furniture } else { who.into() }));
        self.act(who, Deed::AddBody);
    }

    /// The body of somebody who stands is as before they sat down.
    fn stand_body_up(&mut self, who: ActorKey) {
        self.act(who, Deed::CollideWithPeople(true));
        if self.scene.has_model(who.into()) {
            self.act(who, Deed::SetInFurniture(false));
        }
        if !self.scene.is_ragdoll(who) {
            self.act(who, Deed::ForgetFall);
            let always_has_body = self.scene.always_has_body(who);
            if !self.habits.physics.keeps_body && !always_has_body {
                self.act(who, Deed::RemoveBody);
            }
            self.act(who, Deed::BodyStands);
            if always_has_body {
                self.act(who, Deed::AddBody);
            }
            if self.scene.has_graphs(who.into()) {
                self.act(who, Deed::ResetRagdoll);
            }
        }
        if self.scene.has_graphs(who.into()) {
            self.act(who, Deed::KnowPhysics(true));
        }
    }

    /// Puts somebody into a place of some furniture, without an animation that leads there. Returns whether they are, or
    /// will be once the furniture has its model.
    pub fn put_there(&mut self, who: ActorKey, furniture: Option<ReferenceKey>, place: Option<u32>) -> bool {
        if self.scene.is_time_skipped() && self.scene.attention(who) != Some(Attention::High) {
            return false;
        }
        if self.scene.attention(who).is_some() && !self.scene.keeps_furniture(who) {
            self.clear(who, Some(Rest::Up));
        }
        let Some(furniture) = furniture.filter(|furniture| !self.scene.is_absent(*furniture)) else { return false };
        let is_loaded = self.scene.has_model(furniture) && !self.scene.is_model_loading(furniture);
        let is_perch = self.is_perch(furniture);
        let mut is_there = false;
        if is_perch || is_loaded || self.scene.is_cell_ready(furniture) {
            is_there = self.begin_at_once(who, furniture, place, !is_loaded);
            if is_there && (is_loaded || is_perch) {
                is_there = self.take_position(who) == Placing::Done;
            }
            if is_there && self.scene.has_label(furniture, Label::PowerArmor) {
                self.act(who, Deed::EnterPowerArmor { armor: furniture, at_once: true });
            }
        }
        if self.scene.has_model(who.into()) && self.scene.has_label(furniture, Label::ChangesSize) {
            self.act(who, Deed::NoteChange);
            self.act(who, Deed::KeepSize);
            self.act(who, Deed::FitSizeToModel);
        }
        is_there
    }

    /// Somebody is in their furniture from now on, as soon as the animations are read.
    fn begin_at_once(&mut self, who: ActorKey, furniture: ReferenceKey, place: Option<u32>, waits: bool) -> bool {
        if self.scene.attention(who).is_none() {
            return false;
        }
        self.act(who, Deed::HideShield(true));
        self.act(who, Deed::PutWeaponAway);
        let lies = self.scene.furniture(furniture).is_some_and(|record| record.flags & CAN_SLEEP != 0);
        self.go_to(who, Some(furniture));
        if let Some(user) = self.near_mut(who) {
            user.goal_place = place;
        }
        self.set_rest(who, if lies { Rest::WantsToSleep } else { Rest::WantsToSit });
        let is_there = if self.scene.use_read_animations(who, furniture) {
            self.show_at_once(who, true)
        } else {
            self.load_at_once(who)
        };
        if is_there {
            if !self.near(who).is_some_and(|user| user.is_at_once) {
                if lies {
                    self.act(who, Deed::CloseEyes);
                }
                self.set_rest(who, if lies { Rest::Sleeps } else { Rest::Sits });
            }
            if waits {
                self.act(who, Deed::AwaitFurniture);
            }
        } else {
            self.stop_at_once(who, Leaving::AT_ONCE);
        }
        is_there
    }

    /// Asks for the animations of what somebody is put into. Returns false if nothing can show them there.
    pub(super) fn load_at_once(&mut self, who: ActorKey) -> bool {
        if let Some(furniture) = self.near(who).and_then(|user| user.occupied)
            && self.scene.read_animations_at_once(who, furniture)
        {
            self.state.user_mut(who).is_at_once = true;
            return true;
        }
        self.scene.restart_graphs(who) && self.scene.interacting(who) == Interacting::Yes
    }

    /// Shows somebody in their furniture as soon as the animations for it are there, if they have to be there at once or
    /// `always`. Returns whether that happened.
    pub fn show_at_once(&mut self, who: ActorKey, always: bool) -> bool {
        /// How long it takes until somebody who already sleeps falls asleep, in seconds.
        const UNTIL_ASLEEP: f32 = 0.2;

        let Some(user) = self.near(who) else { return false };
        if !always && (!user.is_at_once || self.scene.awaits_furniture(who)) || !self.scene.has_animations(who) {
            return false;
        }
        let furniture = user.occupied;
        if furniture.is_some_and(|furniture| self.scene.is_model_loading(furniture)) {
            return false;
        }
        self.state.user_mut(who).is_at_once = false;
        if let Some(furniture) = furniture {
            let is_mount = self.is_mount(furniture);
            self.share_events(who, Some(furniture), is_mount);
            self.act(who, Deed::NoteAtOnce);
            if self.scene.restart_graphs(who) {
                let lies = self.scene.furniture(furniture).is_some_and(|record| record.flags & CAN_SLEEP != 0);
                if lies {
                    self.act(who, Deed::CloseEyes);
                }
                if self.rest(who) == Rest::Sleeps {
                    self.state.user_mut(who).sleep_seconds = UNTIL_ASLEEP;
                }
                if self.scene.has_label(furniture, Label::PowerArmor) && self.scene.has_empty_armor(who) {
                    self.act(who, Deed::Activate(furniture));
                }
                self.state.user_mut(who).needs_pose = false;
                self.act(who, Deed::ShowThings(furniture));
                return true;
            }
        }
        self.stop_at_once(who, Leaving::AT_ONCE);
        false
    }

    /// Puts somebody to where the marker of their place is.
    pub fn take_position(&mut self, who: ActorKey) -> Placing {
        let Some(user) = self.near(who) else { return Placing::Failed };
        if matches!(self.rest(who), Rest::Up | Rest::WantsToStand | Rest::WantsToWake) {
            self.stop_at_once(who, Leaving::AT_ONCE);
            return Placing::Failed;
        }
        let Some(furniture) = user.occupied else { return Placing::Failed };
        if self.scene.has_model(furniture) {
            let marker = self.scene.furniture(furniture).and_then(|record| record.markers.get(user.occupied_place? as usize));
            let Some(marker) = marker.copied() else { return Placing::Failed };
            self.act(who, Deed::ForgetPath);
            let (position, angles) = place_of(&self.scene.transform(furniture), &marker);
            let leans = self.scene.can_fly(who);
            let angles = if leans { angles } else { Vec3::new(0.0, 0.0, angles.z) };
            self.act(who, Deed::PutInto { position, angles, leans });
            Placing::Done
        } else if self.is_perch(furniture) {
            Placing::Done
        } else if self.scene.is_cell_ready(furniture) {
            Placing::Waits
        } else {
            Placing::Failed
        }
    }

    /// Takes the time off that somebody still needs to fall asleep. Returns whether they do now.
    pub fn count_sleep(&mut self, who: ActorKey, seconds: f32) -> bool {
        if self.rest(who) != Rest::Sleeps {
            return false;
        }
        let Some(user) = self.near_mut(who).filter(|user| user.sleep_seconds > 0.0) else { return false };
        user.sleep_seconds -= seconds;
        user.sleep_seconds <= 0.0
    }

    /// Whether some furniture is a perch for those who fly.
    pub(super) fn is_perch(&self, furniture: ReferenceKey) -> bool {
        self.scene.furniture(furniture).is_some_and(|record| record.flags & Furniture::IS_PERCH != 0)
    }

    /// Resets where somebody goes.
    pub(super) fn forget_goal(&mut self, who: ActorKey) {
        let user = self.state.user_mut(who);
        (user.goal, user.goal_place, user.way_in) = (None, None, WayIn::default());
    }
}

/// How far somebody is who is put somewhere at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placing {
    /// They are there.
    Done,
    /// The furniture has no model yet.
    Waits,
    /// They cannot be there.
    Failed,
}

/// A size as references have it: in percent, rounded to the nearest whole number.
fn in_percent(size: f32) -> u16 {
    (size * 100.0).round() as u16
}
