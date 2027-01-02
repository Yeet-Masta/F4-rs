//! The game's own controller, with all of its parts, for somebody whom we make up.

use std::{ffi::CStr, sync::Once};

use f4_oracle::game::Game;

use super::original::{Address, call, get, memory, part, put};

/// The constructors of all sets, in the order of [`SETS`], and how large the largest of them is.
const SETS: [usize; 24] = [
    0x1_40f3_0bb0,
    0x1_40f3_0e30,
    0x1_40f3_10e0,
    0x1_40f3_1180,
    0x1_40f3_1230,
    0x1_40f3_1840,
    0x1_40f3_1c30,
    0x1_40f3_2110,
    0x1_40f3_25f0,
    0x1_40f3_2aa0,
    0x1_40f3_2e70,
    0x1_40f3_3090,
    0x1_40f3_3300,
    0x1_40f3_3750,
    0x1_40f3_3a60,
    0x1_40f3_3d90,
    0x1_40f3_43c0,
    0x1_40f3_49f0,
    0x1_40f3_4da0,
    0x1_40f3_5150,
    0x1_40f3_5460,
    0x1_40f3_5770,
    0x1_40f3_5830,
    0x1_40f3_58f0,
];
const SET: usize = 0x2000;

/// Lets the game make its sets, which it has once.
pub fn make_sets(game: &Game) {
    static MADE: Once = Once::new();
    MADE.call_once(|| {
        /// Who knows how wishes are joined. It is made in the same way, and there is only one as well.
        const MANAGER: usize = 0x1_4251_8550;
        for set in SETS.into_iter().chain([MANAGER]) {
            let place = Box::leak(vec![0u128; SET / 16].into_boxed_slice()).as_mut_ptr().cast();
            // SAFETY: each constructor takes the place for its set, and gives it back.
            unsafe { game.function::<unsafe extern "win64" fn(Address) -> Address>(set)(place) };
        }
    });
}

/// The text of a `BSFixedString`.
pub fn text(string: Address) -> String {
    let entry: Address = get(string, 0);
    if entry.is_null() {
        return String::new();
    }
    // SAFETY: the characters are behind the head of an entry, and end with a 0.
    unsafe { CStr::from_ptr(part(entry, 0x18).cast()) }.to_string_lossy().into_owned()
}

pub struct Original<'g> {
    pub game: &'g Game,
    /// `MovementControllerNPC`.
    pub controller: Address,
}

/// The name of who moves, among the parts of a controller.
const STATE: usize = 0x1_4659_4918;
/// Where a controller has its stages and its parts.
pub const STAGES: usize = 0x10;
pub const PARTS: usize = 0x30;

/// The items of a small list with room for so many pointers in itself.
fn items(list: Address, room: usize) -> Vec<usize> {
    let count: u32 = get(list, 8 + 8 * room);
    let inside = part(list, 8);
    let start = if get::<u32>(list, 0) >> 31 == 1 { inside } else { get(inside, 0) };
    (0..count as usize).map(|number| get(start, 8 * number)).collect()
}

/// Gives a controller an actor who can fly or not, for as long as something runs.
pub fn with_actor(controller: Address, flies: bool, run: impl FnOnce()) {
    /// Where a controller has its actor, an actor their race, and a race the bit that it flies.
    const ACTOR: usize = 0x190;
    const RACE: usize = 0x418;
    const FLIES: (usize, u32) = (0x1a0, 1 << 7);
    let (actor, race) = (memory(0x500), memory(0x200));
    put(actor, RACE, race);
    put(race, FLIES.0, if flies { FLIES.1 } else { 0 });
    put(controller, ACTOR, actor);
    run();
    put(controller, ACTOR, 0_usize);
}

/// The names of all stages or parts of a controller that are loaded, and whether they are active.
pub fn things(controller: Address, list: usize, room: usize) -> Vec<(Address, String, bool)> {
    items(part(controller, list), room)
        .into_iter()
        .map(|item| {
            let thing = (item & !1) as Address;
            // SAFETY: the second function of a part gives its name.
            let name = unsafe { get::<unsafe extern "win64" fn(Address) -> Address>(get(thing, 0), 8)(thing) };
            (thing, text(name), item & 1 == 1)
        })
        .collect()
}

impl<'g> Original<'g> {
    /// A controller without an actor, for who moves like `state`, an `IMovementState`.
    pub fn new(game: &'g Game, state: Address) -> Self {
        make_sets(game);
        let controller = memory(0x1c0);
        call!(game, 0x1_40f2_7500, (Address, usize) -> Address, controller, 0);
        call!(game, 0x1_424e_c860, (Address, usize, Address) -> bool, controller, STATE, state);
        call!(game, 0x1_40f2_7850, (Address), controller);
        Self { game, controller }
    }

    /// Loads the parts for somebody who is near, or far away, and who can fly or not.
    pub fn load(&self, is_near: bool, flies: bool) {
        with_actor(self.controller, flies, || {
            if is_near {
                call!(self.game, 0x1_40f2_8710, (Address), self.controller);
            } else {
                call!(self.game, 0x1_40f2_87d0, (Address), self.controller);
            }
        });
    }

    /// Calls a function without arguments of the part of the controller that says who moves somebody.
    pub fn motion(&self, place: usize) -> bool {
        let control = part(self.controller, 0x128);
        // SAFETY: these take nothing else, and give nothing or a flag.
        unsafe { get::<unsafe extern "win64" fn(Address) -> bool>(get(control, 0), 8 * place)(control) }
    }

    /// The names of all parts that are loaded, and whether they are active.
    pub fn parts(&self, list: usize, room: usize) -> Vec<(Address, String, bool)> {
        things(self.controller, list, room)
    }

    /// The names of all parts that are active.
    pub fn active_parts(&self) -> Vec<String> {
        self.parts(PARTS, 1).into_iter().filter(|(.., active)| *active).map(|(_, name, _)| name).collect()
    }

    /// As whom each active part sees somebody: nothing for somebody as they are, and otherwise the name of another part.
    pub fn views(&self) -> Vec<(String, Option<String>)> {
        /// Where a part has whom it asks how somebody moves, and how far into a part that answers that this can be.
        const STATE: usize = 0x10;
        const MOST: usize = 0x20;
        let parts = self.parts(PARTS, 1);
        let active = parts.iter().filter(|(.., active)| *active);
        active
            .map(|(part, name, _)| {
                let state: usize = get(*part, STATE);
                let is_state = |name: &str| name.ends_with("Movement State");
                let whose = parts
                    .iter()
                    .find(|(other, name, _)| is_state(name) && (other.addr()..=other.addr() + MOST).contains(&state));
                (name.clone(), whose.map(|(_, name, _)| name.clone()))
            })
            .collect()
    }

    /// Says which kind of correction there is for the animation that moves somebody, as the game numbers them.
    pub fn set_correction(&self, kind: u32) {
        /// Where the stage for nudges has it.
        const CORRECTION: usize = 0x50;
        let stages = self.parts(STAGES, 2);
        if let Some((stage, ..)) = stages.iter().find(|(_, name, _)| name == "Tweener Stage") {
            put(*stage, CORRECTION, kind);
        }
    }

    /// The names of the parts that each stage runs, in their order.
    pub fn lineup(&self) -> Vec<(String, Vec<String>)> {
        let agents = self.parts(PARTS, 1);
        let stages = self.parts(STAGES, 2);
        stages
            .into_iter()
            .filter(|(.., active)| *active)
            .map(|(stage, name, _)| {
                let list = match &*name {
                    "Path Manager Stage" => 0x28,
                    "Planner Stage" => 0x30,
                    "Handler Stage" => 0x48,
                    "Tweener Stage" => 0xe8,
                    _ => return (name, Vec::new()),
                };
                let (start, count) = (get::<Address>(stage, list), get::<u32>(stage, list + 0x10));
                let member = |number: usize| {
                    let member: usize = get(start, 8 * number);
                    // A part is known here by where it has the functions for this stage.
                    let whose = agents.iter().filter(|(agent, ..)| *agent as usize <= member);
                    whose.max_by_key(|(agent, ..)| *agent as usize).unwrap().1.clone()
                };
                (name, (0..count as usize).map(member).collect())
            })
            .collect()
    }
}
