//! Objects that the game's functions take for actors and the like.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, OnceLock, PoisonError},
};

use f4_core::random::Random;

use crate::game::{Game, stop};

/// Number of the actor values that the game's code knows by name.
const VALUES: usize = 143;

/// Positions of actor values in the game's own list.
pub mod value {
    /// Action points.
    pub const ACTION_POINTS: usize = 1;
    /// Agility.
    pub const AGILITY: usize = 0x18 / 8;
    /// Endurance.
    pub const ENDURANCE: usize = 0xc0 / 8;
    /// Experience.
    pub const EXPERIENCE: usize = 0xd0 / 8;
    /// Fatigue.
    pub const FATIGUE: usize = 0x1e0 / 8;
    /// Health.
    pub const HEALTH: usize = 0xd8 / 8;
    /// Luck.
    pub const LUCK: usize = 0x140 / 8;
    /// Radiation.
    pub const RADS: usize = 0x1d0 / 8;
    /// Speed in percent.
    pub const SPEED: usize = 0x238 / 8;
    /// Strength.
    pub const STRENGTH: usize = 0x248 / 8;
    /// Strength of a ward.
    pub const WARD_POWER: usize = 0x270 / 8;
    /// Resistance to bullets, blades and blows.
    pub const DAMAGE_RESISTANCE: usize = 0xa8 / 8;
    /// Resistance to poison.
    pub const POISON_RESISTANCE: usize = 0x188 / 8;
    /// Resistance to fire.
    pub const FIRE_RESISTANCE: usize = 92;
    /// Resistance to electricity.
    pub const ELECTRICAL_RESISTANCE: usize = 93;
    /// Resistance to cold.
    pub const FROST_RESISTANCE: usize = 94;
    /// Resistance to radiation in food.
    pub const RAD_INGESTION_RESISTANCE: usize = 96;
    /// Resistance to radiation from outside.
    pub const RAD_EXPOSURE_RESISTANCE: usize = 97;
    /// Resistance to lasers and plasma.
    pub const ENERGY_RESISTANCE: usize = 99;
}

/// What an actor value is.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// None of the others.
    Plain,
    /// A skill.
    Skill,
    /// A resistance.
    Resistance,
    /// A resistance in percent.
    PercentageResistance,
}

/// What the game knows about an actor value: the parts that formulas look at.
#[repr(C)]
pub struct ActorValueInfo {
    form: [u8; 0x16c],
    flags: u32,
    kind: u32,
    rest: [u8; 0x1c],
}

/// Somebody with actor values, and nothing else.
#[repr(C)]
pub struct Values {
    functions: *const FunctionTable,
    is_player: bool,
    /// The values as they are now.
    pub now: [f32; VALUES],
    /// The values without damage.
    pub permanent: [f32; VALUES],
    /// The values without damage and effects.
    pub base: [f32; VALUES],
    /// What temporary effects add to the values.
    pub modifiers: [f32; VALUES],
}

impl Values {
    /// Somebody whose actor values are all 0.
    pub fn new(is_player: bool) -> Self {
        static FUNCTIONS: FunctionTable = FunctionTable([
            unexpected as *const c_void,
            now as *const c_void,
            permanent as *const c_void,
            base as *const c_void,
            unexpected as *const c_void,
            unexpected as *const c_void,
            unexpected as *const c_void,
            modifier as *const c_void,
            unexpected as *const c_void,
            unexpected as *const c_void,
            self::is_player as *const c_void,
        ]);
        Self {
            functions: &FUNCTIONS,
            is_player,
            now: [0.0; VALUES],
            permanent: [0.0; VALUES],
            base: [0.0; VALUES],
            modifiers: [0.0; VALUES],
        }
    }
}

#[repr(transparent)]
struct FunctionTable([*const c_void; 11]);

// SAFETY: addresses of functions, which any thread may use.
unsafe impl Sync for FunctionTable {}

extern "win64" fn now(owner: &Values, info: *const ActorValueInfo) -> f32 {
    owner.now[index(info)]
}

extern "win64" fn permanent(owner: &Values, info: *const ActorValueInfo) -> f32 {
    owner.permanent[index(info)]
}

extern "win64" fn base(owner: &Values, info: *const ActorValueInfo) -> f32 {
    owner.base[index(info)]
}

extern "win64" fn modifier(owner: &Values, kind: i32, info: *const ActorValueInfo) -> f32 {
    const TEMPORARY: i32 = 1;
    if kind != TEMPORARY {
        stop(format_args!("the game asked for modifiers of kind {kind}, which the stand-in does not have"));
    }
    owner.modifiers[index(info)]
}

extern "win64" fn is_player(owner: &Values) -> bool {
    owner.is_player
}

extern "win64" fn unexpected() {
    stop(format_args!("the game called a function of an actor that its stand-in does not have"));
}

/// All infos, in the game's order.
fn infos() -> *mut ActorValueInfo {
    static INFOS: OnceLock<usize> = OnceLock::new();
    let address = INFOS.get_or_init(|| {
        let infos = (0..VALUES).map(|_| ActorValueInfo { form: [0; 0x16c], flags: 0, kind: 0, rest: [0; 0x1c] });
        Box::leak(infos.collect::<Box<[_]>>()).as_mut_ptr().expose_provenance()
    });
    ptr::with_exposed_provenance_mut(*address)
}

fn index(info: *const ActorValueInfo) -> usize {
    let index = (info.addr() - infos().addr()) / size_of::<ActorValueInfo>();
    assert!(index < VALUES);
    index
}

impl Game {
    /// Tells the game's code that the actor value at `index` is of this `kind`, and gives what the code
    /// uses to refer to it.
    pub fn actor_value(&self, index: usize, kind: Kind) -> *const ActorValueInfo {
        const IN_PERCENT: u32 = 1 << 24;
        assert!(index < VALUES);
        // SAFETY: the infos stay where they are, and only the game uses them, which this thread has.
        // `ActorValue::QInstance` has this signature; what it returns is a list of pointers to infos.
        unsafe {
            let instance: unsafe extern "win64" fn() -> *mut [*const ActorValueInfo; VALUES] =
                self.function(0x14006b1f0);
            *instance() = std::array::from_fn(|index| infos().add(index).cast_const());
            let info = infos().add(index);
            ((*info).flags, (*info).kind) = match kind {
                Kind::Plain => (0, 0),
                Kind::Skill => (0, 2),
                Kind::Resistance => (0, 4),
                Kind::PercentageResistance => (IN_PERCENT, 4),
            };
            info
        }
    }
}

/// What a perk does to the values that the game asks the player's perks about.
#[derive(Clone, Copy, Debug)]
pub struct Perk {
    /// The number of the only entry point that the game should ask about.
    pub entry_point: u32,
    /// How many other arguments the game gives before the value.
    pub before_value: usize,
    /// Factor for the value.
    pub factor: f32,
    /// Added after that.
    pub bonus: f32,
}

impl Perk {
    /// What it makes of `value`.
    pub fn change(&self, value: f32) -> f32 {
        value * self.factor + self.bonus
    }
}

static PERK: Mutex<Option<Perk>> = Mutex::new(None);

/// Stands in for `BGSEntryPoint::HandleEntryPoint`, whose last argument points to the value.
extern "win64" fn handle_entry_point(
    entry_point: u32,
    _owner: usize,
    first: *mut f32,
    second: *mut f32,
    third: *mut f32,
) -> bool {
    match *PERK.lock().unwrap_or_else(PoisonError::into_inner) {
        Some(perk) if perk.entry_point == entry_point => {
            // SAFETY: the test says which argument is the value.
            unsafe {
                let value = [first, second, third][perk.before_value];
                *value = perk.change(*value);
            }
        }
        perk => stop(format_args!("the game asked about entry point {entry_point} with {perk:?}")),
    }
    true
}

impl Game {
    /// Gives the player, and everybody else, a single perk.
    pub fn set_perk(&mut self, perk: Perk) {
        *PERK.lock().unwrap_or_else(PoisonError::into_inner) = Some(perk);
        // SAFETY: the function takes the arguments that all callers give, and the value among them.
        unsafe { self.replace(0x140560d00, handle_entry_point as *const c_void) };
    }

    /// Random numbers that are the same as the ones that the game gets next.
    pub fn random(&self, seed: u32) -> Random {
        // SAFETY: the signature of `BSRandom::Init`.
        unsafe { self.function::<unsafe extern "win64" fn(u32)>(0x141b12b10)(seed) };
        Random::new(seed)
    }
}
