//! Models of the sky that stand in the world, and light from outside, compared with the game.

#[path = "sky/records.rs"]
mod records;

#[path = "sky_models/clouds.rs"]
mod clouds;
#[path = "sky_models/sources.rs"]
mod sources;

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_core::random::Random;
use f4_forms::form::FormId;
use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};
use f4_scene::sky::{Change, FlashSettings, Sky};

use records::Records;

/// Fields of the game's `Sky`.
const FLAGS: usize = 0x394;
/// The times of the climate are new.
const NEW_TIMES: u32 = 0x7e00;
/// Where the game has the address of the sky.
const SKY: usize = 0x1459db980;

/// Fields of a form, and the types of forms that matter here.
const TYPE: usize = 0x1a;
const LIGHT: u8 = 0x22;
const STATIC: u8 = 0x24;
const MOVING_STATIC: u8 = 0x26;

/// Fields of something in the world. The list for what only some have stands for the source of its light here.
const BASE: usize = 0xe0;
const SOURCE: usize = 0x100;

/// The functions of something in the world.
type Functions = [*const c_void; 0x470 / 8];

thread_local! {
    /// What the game finds by the numbers that it has for what is in the world.
    static THINGS: RefCell<HashMap<u32, usize>> = RefCell::default();
}

/// Stands for both copies of the function that finds something in the world.
unsafe extern "win64" fn find_thing(number: *const u32, found: *mut usize) -> bool {
    /// Where a thing counts how often it is used.
    const USES: usize = 0x28;
    // SAFETY: the game gives the number and a place for an address. All that is found has room for the count, and is never
    // thrown away.
    unsafe {
        let thing = THINGS.with_borrow(|things| things.get(&*number).copied().unwrap_or(0));
        *found = thing;
        if thing != 0 {
            *((thing + USES) as *mut u32) = 100;
        }
        thing != 0
    }
}

/// Lets the game find things.
fn prepare(game: &mut Game) {
    // SAFETY: the signatures of both copies.
    unsafe {
        for address in [0x14000ac90, 0x14000ab60] {
            game.replace(address, find_thing as *const c_void);
        }
    }
}

/// Something in the world whose model is itself.
fn thing(base: usize, functions: &Functions) -> Box<Memory> {
    let mut thing = Memory::new();
    thing.set(0, functions.as_ptr());
    thing.set(BASE, base);
    thing
}

fn functions() -> Box<Functions> {
    const MODEL: usize = 0x460 / 8;
    extern "win64" fn itself(thing: usize) -> usize {
        thing
    }
    let mut functions = Box::new([nothing as *const c_void; 0x470 / 8]);
    functions[MODEL] = itself as *const c_void;
    functions
}

/// A random moment with the owner's weathers: in the middle of a change or not, and maybe in the light of a flash. Also
/// gives the game's sky at that moment.
fn moment<'a>(records: &'a Records, flashes: &FlashSettings, random: &mut Random) -> (Sky<'a>, Box<Memory>) {
    const OUTSIDE: u32 = 3;
    let forms = &records.forms;
    let one_of = |ids: &[FormId], random: &mut Random| ids[random.below(ids.len() as u32) as usize];
    let weathers = Records::ids(forms.weathers.iter());
    let [weather, from] = [(); 2].map(|()| one_of(&weathers, random));
    let climate = one_of(&Records::ids(forms.climates.iter()), random);
    let changes = random.below(3) != 0;
    let progress = if changes { random.between(0.0, 1.0) } else { 1.0 };
    let strength = if random.below(2) == 0 { random.between(0.0, 1.0) } else { 0.0 };
    let get = |id| &forms.weathers.get(id).unwrap().data;
    let sky = Sky {
        change: changes.then(|| Change { from: get(from), progress }),
        flash: flashes.flash(strength),
        ..Sky::new(get(weather), &forms.climates.get(climate).unwrap().data, random.between(0.0, 24.0))
    };
    let mut original = Memory::new();
    let addresses = [climate, weather, from].map(|id| records.address(id));
    original.set(0x40, [addresses[0], addresses[1], if changes { addresses[2] } else { 0 }]);
    original.set(0x358, sky.hour);
    original.set(0x360, progress);
    original.set(0x36c, OUTSIDE);
    original.set(0x378, strength);
    original.set(FLAGS, NEW_TIMES);
    (sky, original)
}
