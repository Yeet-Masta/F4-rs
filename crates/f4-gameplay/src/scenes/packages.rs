//! Packages that actors follow in a scene.

use f4_forms::{Link, package::Package, scene::ActionKind};
use f4_world::ReferenceKey;

use super::{Company, Direction, Doing, People, Performance, people::Following};

/// The packages do not let anything come between, and actors can keep to them afterwards.
const IS_FIRM: u32 = 0x80;

impl<W: People> Company<'_, W> {
    fn packages(scene: &Performance, place: usize) -> &[Option<Link<Package>>] {
        match &scene.plan().actions[place].kind {
            ActionKind::Packages(packages) => packages,
            _ => &[],
        }
    }

    /// Lets an actor follow the first package that they can follow. Without one, the action is over.
    pub(super) fn start_packages(&mut self, scene: &mut Performance, place: usize) -> Doing {
        let action = &scene.plan().actions[place];
        let (number, is_firm) = (action.actor, action.flags & IS_FIRM != 0);
        let Some(who) = self.member(scene.plan(), number) else { return Doing::IsOver };
        let person = self.people.person(who);
        let is_helpless = person.is_reanimated || person.is_paralyzed;
        if person.is_dead || person.is_disabled || person.is_deleted || !person.is_actor || is_helpless {
            return Doing::IsOver;
        }
        let packages = Self::packages(scene, place).to_vec();
        let can_follow = |package: &Option<Link<Package>>| {
            person.has_process && package.is_some_and(|package| self.people.can_follow(who, package))
        };
        let found = packages.iter().position(can_follow);
        // Without any, the last one counts as the one that the actor was given.
        scene.deed(place).package = found.unwrap_or(packages.len().saturating_sub(1));
        let package = found.and_then(|found| packages[found]);
        let is_new = package.is_some_and(|package| self.people.progress(who, package) == Following::Lost);
        if let Some(package) = package.filter(|_| is_new) {
            if !person.is_with_player {
                self.people.direct(who, Direction::EndInterruption);
            }
            self.people.follow(who, package);
        }
        if package.is_some() {
            self.people.direct(who, Direction::KeepPackage(true));
        }
        if package.is_some_and(|package| self.people.progress(who, package) == Following::IsDone)
            && person.scene == Some(scene.plan().scene)
        {
            // This is another action if its phase has just ended.
            let places = 0..scene.plan().actions.len();
            let mut own =
                places.filter(|&other| scene.is_action_active(other) && self.has_packages_for(scene, other, who));
            if let Some(done) = own.next() {
                scene.complete(done);
            }
        }
        self.people.direct(who, Direction::CanBeInterrupted(!is_firm));
        if !person.has_process {
            return Doing::IsOver;
        }
        if self.is_player(who) {
            if is_new {
                self.people.direct(who, Direction::LookAway);
            }
        } else {
            if scene.plan().is_with_player {
                self.people.direct(who, Direction::EndInterruption);
            }
            if !self.people.person(who).keeps_package {
                self.people.direct(who, Direction::ChoosePackage);
            }
        }
        if package.is_none() { Doing::IsOver } else { Doing::GoesOn }
    }

    pub(super) fn update_packages(&mut self, scene: &mut Performance, place: usize) -> Doing {
        let Some((who, package)) = self.follower(scene, place) else { return Doing::GoesOn };
        let person = self.people.person(who);
        if !person.is_actor || !person.has_process {
            return Doing::GoesOn;
        }
        match self.people.progress(who, package) {
            Following::IsDone => Doing::IsOver,
            Following::Follows if person.is_dead || person.is_disabled => Doing::IsOver,
            Following::Lost if person.scene == Some(scene.plan().scene) => Doing::BeginsAgain,
            Following::Follows | Following::Interrupted | Following::Lost => Doing::GoesOn,
        }
    }

    /// Lets an actor go, unless another action of the scene wants the same package.
    pub(super) fn leave_packages(&mut self, scene: &mut Performance, place: usize) {
        let Some((who, package)) = self.follower(scene, place) else { return };
        let person = self.people.person(who);
        let has_it = self.people.progress(who, package) != Following::Lost;
        if !person.is_actor || !person.has_process || !has_it {
            return;
        }
        let places = 0..scene.plan().actions.len();
        let mut others = places.filter(|&other| other != place && scene.is_action_active(other));
        if others.any(|other| self.follower(scene, other) == Some((who, package))) {
            return;
        }
        self.people.direct(who, Direction::KeepPackage(false));
        if scene.plan().actions[place].flags & IS_FIRM == 0 {
            self.people.direct(who, Direction::ChoosePackage);
        }
    }

    /// Whether somebody follows packages in an action.
    fn has_packages_for(&self, scene: &Performance, place: usize, who: ReferenceKey) -> bool {
        matches!(scene.plan().actions[place].kind, ActionKind::Packages(_)) && self.actor(scene, place) == Some(who)
    }

    /// Who follows which package in an action.
    fn follower(&self, scene: &Performance, place: usize) -> Option<(ReferenceKey, Link<Package>)> {
        let package = Self::packages(scene, place).get(scene.deed_at(place).package)?;
        let who = self.member(scene.plan(), scene.plan().actions[place].actor)?;
        Some((who, (*package)?))
    }
}
