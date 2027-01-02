//! Who is where: the lists that the AI goes through.
//!
//! [`Lists`] has everybody who thinks, by how closely the game looks at them, and those for whom that has to be found
//! out anew. [`Nearby`] has those around the player, the nearest first. [`EffectLists`] has the effects that end by
//! themselves, such as the glow of somebody under a spell.
//!
//! The order of all of these matters: it decides who thinks first, and so who gets which random number.

mod effects;
mod nearby;
#[cfg(test)]
mod tests;

pub use self::{
    effects::{EffectKind, EffectLists, Effects},
    nearby::{Nearby, closest, within},
};

use f4_save::actor::Attention;
use f4_world::ActorKey;

/// Everybody who thinks. The player is in none of these lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lists {
    /// By [`Attention`], from near to far.
    members: [Vec<ActorKey>; 4],
    /// Whose attention has to be found out anew.
    waiting: Vec<ActorKey>,
}

impl Lists {
    /// Those at whom the game looks so closely.
    pub fn members(&self, attention: Attention) -> &[ActorKey] {
        &self.members[attention as usize]
    }

    /// Puts somebody at the end of a list, unless they are in it.
    pub fn add(&mut self, actor: ActorKey, attention: Attention) {
        let members = &mut self.members[attention as usize];
        if !members.contains(&actor) {
            members.push(actor);
        }
    }

    /// Takes somebody out of a list. The last one in it takes their place.
    pub fn remove(&mut self, actor: ActorKey, attention: Attention) {
        let members = &mut self.members[attention as usize];
        if let Some(place) = members.iter().position(|member| *member == actor) {
            members.swap_remove(place);
        }
    }

    /// Takes everybody out of the four lists who is not there any more. The last one in a list takes the place of each.
    pub fn forget_missing(&mut self, mut exists: impl FnMut(ActorKey) -> bool) {
        for members in &mut self.members {
            let mut place = 0;
            while let Some(&member) = members.get(place) {
                if exists(member) {
                    place += 1;
                } else {
                    members.swap_remove(place);
                }
            }
        }
    }

    /// Those whose attention has to be found out anew, in the order in which that was asked for.
    pub fn waiting(&self) -> &[ActorKey] {
        &self.waiting
    }

    /// Whether somebody is one of them. They do not think until it is done.
    pub fn is_waiting(&self, actor: ActorKey) -> bool {
        self.waiting.contains(&actor)
    }

    /// Adds somebody to them, once.
    pub(crate) fn wait(&mut self, actor: ActorKey) {
        if !self.is_waiting(actor) {
            self.waiting.push(actor);
        }
    }

    /// Nobody has to find out anew any more how closely the game looks at somebody.
    pub(crate) fn stop_waiting(&mut self, actor: ActorKey) {
        self.waiting.retain(|other| *other != actor);
    }
}
