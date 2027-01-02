//! How somebody fights.

pub mod aim;
pub mod area;
pub mod board;
pub mod held;
pub mod search;
pub mod selector;
pub mod shape;
pub mod state;
pub mod way;
pub mod weapons;

use f4_forms::FormId;

use self::{
    aim::{Aim, View},
    area::Area,
    board::Board,
    held::{Held, Kept},
    selector::Selector,
    state::FightState,
    weapons::Weapons,
};
use super::mind::Timer;
use crate::fields::{Text, fields};

fields! {
    /// How somebody fights, in the order of the file. Times are in seconds.
    pub struct Fight {
        /// Who fights.
        pub fighter: FormId,
        /// Whom they fight.
        pub target: FormId,
        /// The number of the group that they fight in.
        pub group: u32,
        /// How they stand, by the numbers of the original.
        pub stance: u32,
        /// How they want to stand.
        pub wanted_stance: u32,
        /// Whether the first update is over.
        pub has_begun: bool,
        /// Whether the fight has to end.
        pub must_stop: bool,
        /// Whether the fight ends as soon as a blow is finished.
        pub is_stopping: bool,
        /// Whether they ignore the fight for now.
        pub is_paused: bool,
        /// Whether they do not know of a fight yet, and go on with what they did.
        pub is_inactive: bool,
        /// How many seconds somebody far away has to walk at once.
        pub walk_seconds: f32,
        /// Until the next update of somebody who is far from the player.
        pub far_timer: Timer,
        /// What says where they aim.
        pub aims: Vec<Held<Aim>>,
        /// Which of the aims counts, or [`u32::MAX`].
        pub best_aim: u32,
        /// Which of them their body turns to, or [`u32::MAX`].
        pub current_aim: u32,
        /// What says where they look.
        pub views: Vec<Held<View>>,
        /// Which of the views counts, or [`u32::MAX`].
        pub best_view: u32,
        /// The areas that they can stay in.
        pub areas: Vec<Held<Area>>,
        /// Which of the areas counts, or [`u32::MAX`].
        pub best_area: u32,
        /// What can choose their target.
        pub selectors: Vec<Held<Selector>>,
        /// What chooses it if nothing else does.
        pub default_selector: Held<Selector>,
        /// What chooses it now.
        pub selector: Held<Selector>,
        /// What lasts as long as they fight. It can also be in one of the lists above.
        pub kept: Vec<Held<Kept>>,
        /// Trees that they have instead of the usual ones.
        pub own_trees: Vec<OwnTree>,
        /// How the fight goes for them.
        pub state: FightState,
        /// What they know of their weapons.
        pub weapons: Box<Weapons>,
        /// What they keep in mind.
        pub board: Board,
        /// Where they are in the trees that say what they do.
        pub trees: Trees,
    }

    /// A tree that somebody has for themselves.
    pub struct OwnTree {
        /// The name of the usual one.
        pub usual: Text,
        /// The name of the one that they have.
        pub own: Text,
    }

    /// Where somebody is in the trees that say what they do.
    pub struct Trees {
        /// The number of the next thread.
        pub next_number: u32,
        /// The thread that all others come from, with them.
        ///
        /// What is in it depends on the nodes of the trees, which a save only names. So it stays as the save has it.
        /// The bytes name forms by the list of their save, and can only go back into one that goes on with that list.
        pub main: Option<Vec<u8>>,
        /// The numbers of the threads in the order in which they run.
        pub order: Vec<u32>,
        /// What only one thread at a time can use.
        pub resources: Vec<Resource>,
    }

    /// Something that only one thread at a time can use, such as the legs.
    pub struct Resource {
        /// Its name.
        pub name: Text,
        /// The number of the thread that has it, or [`u32::MAX`].
        pub owner: u32,
        /// Those that had it before, and wait until it is free again.
        pub interrupted: Vec<u32>,
        /// Those that want it.
        pub claims: Vec<Claim>,
    }

    /// A thread that wants something.
    pub struct Claim {
        /// How much it matters.
        pub priority: u32,
        /// The number of the thread.
        pub thread: u32,
    }
}
