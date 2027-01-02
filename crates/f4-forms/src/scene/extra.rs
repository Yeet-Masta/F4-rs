//! Changing who takes part in a scene.

use super::{Scene, SceneActor};

impl Scene {
    /// Lets somebody take part who does not yet, by the number of the alias. The largest number is for nobody.
    pub fn add_actor(&mut self, alias: u32) {
        if alias != u32::MAX && !self.actors.iter().any(|actor| actor.alias == alias) {
            self.actors.push(SceneActor { alias, flags: 0, progression: SceneActor::PROGRESSION });
        }
    }

    /// Sets or clears one of the bits that say what an actor does, by its place from 0. Somebody who does not take part
    /// has none, where the original writes to a wrong place.
    pub fn set_actor_flag(&mut self, alias: u32, bit: u8, value: bool) {
        let flag = 1_u32.wrapping_shl(bit.into());
        if let Some(actor) = self.actors.iter_mut().find(|actor| actor.alias == alias) {
            if value {
                actor.flags |= flag;
            } else {
                actor.flags &= !flag;
            }
        }
    }
}
