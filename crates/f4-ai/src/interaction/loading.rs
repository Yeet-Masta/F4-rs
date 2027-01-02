//! People in furniture and on mounts after loading a save.

use f4_world::{ActorKey, ReferenceKey};

use super::{Deed, InteractionKey, Kind, Scene, Seating};

impl<S: Scene> Seating<'_, S> {
    /// Gives somebody their place back that they had in a save, in the furniture that they used or went to. They lose it
    /// if they are dead, or if it is somewhere else now.
    pub fn restore_place(&mut self, who: ActorKey, furniture: Option<ReferenceKey>, place: Option<u32>) {
        if !self.is_near(who) {
            return;
        }
        let Some(furniture) = furniture else { return };
        let is_usable = self.scene.furniture(furniture).is_some() || self.is_mount(furniture);
        let is_here = self.scene.is_in_same_space(who, furniture) || self.is_perch(furniture);
        if !is_usable || self.scene.is_dead(who) || !is_here {
            self.clear(who, None);
            return;
        }
        let Some(place) = place else { return };
        if self.state.user(who).occupied == Some(furniture) {
            self.take_place(furniture, Some(place), who);
        } else {
            self.reserve_place(furniture, place, who);
        }
    }

    /// Lets an interaction go on that was saved, once rider and mount are both there.
    pub fn resume(&mut self, key: InteractionKey) {
        let Some(&super::Interaction { user, target, kind, is_joined }) = self.state.get(key) else { return };
        if self.scene.exists(user) {
            let mount = self.scene.actor(target);
            if mount.is_some() {
                self.state.join(target, key, kind.is_passenger());
                if self.scene.has_model(user.into()) {
                    self.act(user, Deed::BodyRides(target));
                }
            }
            if kind.is_passenger() {
                if self.scene.has_controller(user) {
                    self.act(user, Deed::WalkByPhysics(false));
                }
                if let Some(mount) = mount {
                    self.find_seat(key, user, mount);
                }
            }
        }
        if is_joined {
            self.join(key);
        }
    }

    /// Lets physics know that a passenger has a model now.
    pub fn place_in_physics(&mut self, key: InteractionKey) {
        let Some(&super::Interaction { user, target, kind: Kind::Passenger { .. }, .. }) = self.state.get(key) else {
            return;
        };
        if !self.scene.exists(user) {
            return;
        }
        if self.scene.actor(target).is_some() {
            self.act(user, Deed::BodyRides(target));
        }
        if self.scene.has_controller(user) {
            self.act(user, Deed::WalkByPhysics(false));
        }
    }
}
