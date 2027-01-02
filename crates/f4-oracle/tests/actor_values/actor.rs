//! An actor of the game, and everything that its values touch elsewhere.

use std::{
    cell::Cell,
    ffi::c_void,
    mem, ptr,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_ai::{
    perks::Place,
    values::{Body, Consequence, Fall, Hand, Owner, State, Traits},
};
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, actor_value::ActorValue};
use f4_oracle::{game::Game, records::GameForm};
use f4_world::ActorKey;

/// What both sides see of the world.
#[derive(Clone, Debug, Default)]
pub struct World {
    pub state: State,
    /// What the records say about a value: this times a number that depends on the value.
    pub recorded: f32,
    /// What the race says about how fast conditions recover.
    pub of_race: f32,
    pub armor_rating: f32,
    /// What all perks do to a number.
    pub factor: f32,
    pub bonus: f32,
    /// A limb that is gone.
    pub gone: Option<Link<ActorValue>>,
    pub body: Option<Body>,
    /// What the game did, as the consequences that stand for it.
    pub told: Vec<Consequence>,
}

impl World {
    pub fn perks(&self, place: Place, number: f32) -> f32 {
        number * self.factor + self.bonus + f32::from(place.0)
    }
}

impl Owner for World {
    fn state(&self) -> State {
        self.state
    }

    fn recorded(&self, value: Link<ActorValue>, _: Traits) -> f32 {
        // Not the same for all values, and sometimes a fraction.
        self.recorded * (value.id.0 % 7) as f32
    }

    fn of_race(&self, _: Link<ActorValue>) -> f32 {
        self.of_race
    }

    fn armor_rating(&self) -> f32 {
        self.armor_rating
    }

    fn ask_perks(&self, place: Place, number: f32) -> f32 {
        self.perks(place, number)
    }

    fn can_change(&self, value: Link<ActorValue>) -> bool {
        self.gone != Some(value)
    }
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

/// The world that the stand-ins give to the game.
pub struct Held(MutexGuard<'static, Option<World>>);

impl std::ops::Deref for Held {
    type Target = World;

    fn deref(&self) -> &World {
        self.0.as_ref().expect("it was made when it was locked")
    }
}

impl std::ops::DerefMut for Held {
    fn deref_mut(&mut self) -> &mut World {
        self.0.as_mut().expect("it was made when it was locked")
    }
}

pub fn world() -> Held {
    let mut world = WORLD.lock().unwrap_or_else(PoisonError::into_inner);
    world.get_or_insert_default();
    Held(world)
}

fn tell(consequence: Consequence) {
    world().told.push(consequence);
}

/// Where a form has its number.
const FORM_ID: usize = 0x14;

/// The actor value that an `ActorValueInfo` stands for.
pub fn value_of(info: *const u8) -> Link<ActorValue> {
    // SAFETY: the game gives a form.
    Link::new(FormId(unsafe { info.add(FORM_ID).cast::<u32>().read() }))
}

thread_local! {
    /// The actor that does harm, whom the game only passes on.
    static SOURCE: Cell<(usize, Option<ActorKey>)> = const { Cell::new((0, None)) };
}

/// Who did something, as the game and as we name them.
pub fn set_source(original: usize, ours: Option<ActorKey>) {
    SOURCE.set((original, ours));
}

fn source(original: usize) -> Option<ActorKey> {
    let (address, key) = SOURCE.get();
    if original != 0 && original == address { key } else { None }
}

// Stand-ins for functions of the game, in the order of `prepare`. All but those for questions write down what
// they were called with.

extern "win64" fn ask_perks(place: u32, _actor: usize, number: &mut f32) -> bool {
    *number = world().perks(Place(place as u8), *number);
    true
}

extern "win64" fn recorded(_: usize, info: *const u8) -> f32 {
    world().recorded(value_of(info), Traits::empty())
}

/// What a list of properties says about a value. The made-up race has none, and [`World::of_race`] is for it.
extern "win64" fn of_race(properties: usize, info: *const u8) -> f32 {
    type Find = unsafe extern "win64" fn(usize, *const u8) -> f32;
    const FIND: usize = 0x1_4015_4fb0;

    // SAFETY: the game gives a `BGSPropertySheet`, which has a pointer to its list there, and what it then calls itself
    // has this signature.
    unsafe {
        match *((properties + 0x8) as *const usize) {
            0 => world().of_race,
            list => mem::transmute::<usize, Find>(FIND)(list, info),
        }
    }
}

extern "win64" fn armor_rating(_: usize) -> f32 {
    world().armor_rating
}

extern "win64" fn can_change(_: usize, info: *const u8) -> bool {
    world().can_change(value_of(info))
}

extern "win64" fn is_in_combat(_: usize) -> bool {
    world().state.is_in_combat
}

extern "win64" fn fights_player(_: usize, _: usize) -> bool {
    world().state.fights_player
}

extern "win64" fn is_dead(_: usize, _: bool) -> bool {
    // So that nobody says anything about a crippled limb.
    true
}

extern "win64" fn level(_: usize) -> u16 {
    world().state.level
}

extern "win64" fn carried(_: usize) -> f32 {
    world().state.carried
}

extern "win64" fn down_timer(_: usize) -> f32 {
    f32::from(u8::from(world().state.is_down_for_now))
}

extern "win64" fn bleedout_rate(_: usize) -> f32 {
    world().state.bleedout_rate
}

extern "win64" fn scale(_: usize) -> f32 {
    world().body.expect("a body").scale
}

extern "win64" fn box_min(_: usize, to: &mut [f32; 3]) -> *const [f32; 3] {
    *to = world().body.expect("a body").min;
    to
}

extern "win64" fn box_max(_: usize, to: &mut [f32; 3]) -> *const [f32; 3] {
    *to = world().body.expect("a body").max;
    to
}

/// A `BGSObjectInstance`, which is two pointers.
extern "win64" fn no_weapon(_: usize, to: &mut [usize; 2]) -> *const [usize; 2] {
    *to = [0; 2];
    to
}

extern "win64" fn nothing() -> usize {
    0
}

/// What the game gets for the parts of an actor's body: mostly nothing, so that it asks no more about them.
static BODY_PARTS: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn body_parts() -> usize {
    BODY_PARTS.load(Ordering::Relaxed)
}

/// Runs `action` while the body has limbs with these conditions.
pub fn with_limbs<R>(conditions: &[usize], action: impl FnOnce() -> R) -> R {
    /// Where `BGSBodyPartData` has its parts, how many there can be, and where a part has its condition.
    const PARTS: usize = 0x58;
    const COUNT: usize = 0x1a;
    const CONDITION: usize = 0x100;

    let limb = |&condition| {
        let mut limb = [0usize; CONDITION / 8 + 1];
        limb[CONDITION / 8] = condition;
        limb
    };
    let limbs: Vec<_> = conditions.iter().map(limb).collect();
    let mut body = [0usize; PARTS / 8 + COUNT];
    for (place, limb) in body[PARTS / 8..].iter_mut().zip(&limbs) {
        *place = limb.as_ptr().expose_provenance();
    }
    BODY_PARTS.store(body.as_ptr().expose_provenance(), Ordering::Relaxed);
    let result = action();
    BODY_PARTS.store(0, Ordering::Relaxed);
    result
}

extern "win64" fn yes() -> bool {
    true
}

/// `ActorValueChangedEvent`, as far as it matters: it begins with the value.
extern "win64" fn changed(_: usize, event: &*const u8) {
    tell(Consequence::Changed(value_of(*event)));
}

extern "win64" fn resistance_changed(_: usize, info: *const u8) {
    tell(Consequence::ResistanceChanged(value_of(info)));
}

extern "win64" fn lost_health(_: usize, by: usize, change: f32) {
    tell(Consequence::LostHealth { by: source(by), change });
}

extern "win64" fn bleeding_out(_: usize, before: f32, change: f32) {
    tell(Consequence::BleedingOut { before, change });
}

extern "win64" fn falls_down(_: usize, _: bool) {
    tell(Consequence::FallsDown);
}

extern "win64" fn stays_down(_: usize, seconds: f32) {
    tell(Consequence::StaysDown(seconds));
}

extern "win64" fn set_bleedout_rate(_: usize, rate: f32) {
    tell(Consequence::BleedoutRate(rate));
}

extern "win64" fn injured(_: usize, is_injured: bool) {
    tell(Consequence::Injured(is_injured));
}

extern "win64" fn player_health(part: f32) {
    tell(Consequence::PlayerHealth(part));
}

extern "win64" fn player_damaged(_: usize, info: *const u8, part: f32) {
    tell(Consequence::PlayerDamaged(value_of(info), part));
}

extern "win64" fn player_rads(_: usize) {
    tell(Consequence::PlayerRads);
}

extern "win64" fn player_experience(_: usize, before: f32, change: f32) {
    tell(Consequence::PlayerExperience { before, change });
}

extern "win64" fn player_telekinesis(_: usize, distance: f32) {
    tell(Consequence::PlayerTelekinesis(distance));
}

extern "win64" fn player_overloaded(_: usize, _: bool) {
    tell(Consequence::PlayerOverloaded);
}

extern "win64" fn player_concussion(_: usize, has_one: bool) {
    tell(Consequence::PlayerConcussion(has_one));
}

/// The game tells two menus. The second one stands for both.
extern "win64" fn menu_message() {
    thread_local!(static IS_SECOND: Cell<bool> = const { Cell::new(false) });
    if IS_SECOND.replace(!IS_SECOND.get()) {
        tell(Consequence::PlayerAttributes);
    }
}

extern "win64" fn speeds(_: usize) {
    tell(Consequence::Speeds);
}

extern "win64" fn is_straining(_: usize) -> bool {
    world().state.is_straining
}

/// Stands for the step that looks at everybody near, after the game has forgotten the protection of the actor.
extern "win64" fn armor(_: usize, _: usize) -> u32 {
    tell(Consequence::Armor);
    1
}

extern "win64" fn ward_state(_: usize, _: u32) {
    tell(Consequence::WardBroken);
}

/// What the actor casts with a hand, which the game wants to end if it has no charge. There is nothing.
extern "win64" fn caster(_: usize, which: u32) -> usize {
    tell(Consequence::ChargeUsedUp(if which == 0 { Hand::Left } else { Hand::Right }));
    0
}

extern "win64" fn action_points(_: usize, before: f32, change: f32) {
    tell(Consequence::ActionPoints { before, change });
}

extern "win64" fn battery(_: usize, _: *const u8, before: f32, change: f32) {
    tell(Consequence::Battery { before, change });
}

/// `SendLimbCrippleEvent`.
extern "win64" fn crippled(info: *const u8, is_so: bool, _: usize, is_look: bool) {
    let condition = value_of(info);
    tell(if is_look {
        Consequence::LimbDamaged(condition, is_so)
    } else {
        // The game says whether the actor limps later, and never who did it.
        Consequence::Crippled { condition, is_crippled: is_so, limps: false, by: None }
    });
}

extern "win64" fn set_limps(_: usize, now: bool) {
    if let Some(Consequence::Crippled { limps, .. }) = world().told.last_mut() {
        *limps = now;
    }
}

/// The functions of the game that are always replaced.
fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4056_0d00, ask_perks as *const c_void),
        (0x1_4005_4d70, of_race as *const c_void),
        (0x1_40d9_7050, armor_rating as *const c_void),
        (0x1_40ca_63f0, can_change as *const c_void),
        (0x1_40df_f960, fights_player as *const c_void),
        (0x1_40d7_9e90, level as *const c_void),
        (0x1_4040_0470, carried as *const c_void),
        (0x1_40e2_a1d0, down_timer as *const c_void),
        (0x1_40e0_7910, bleedout_rate as *const c_void),
        (0x1_403f_8540, scale as *const c_void),
        // The weapon in the hand, graphs of animations, the parts of the body, and the sides of limbs that belong to
        // animations.
        (0x1_40df_fd00, no_weapon as *const c_void),
        (0x1_40df_b4f0, nothing as *const c_void),
        (0x1_40d6_fdc0, body_parts as *const c_void),
        (0x1_40df_9920, nothing as *const c_void),
        (0x1_40df_9ae0, nothing as *const c_void),
        // Whether somebody rides.
        (0x1_4002_4370, nothing as *const c_void),
        (0x1_409c_c980, yes as *const c_void),
        (0x1_4042_bfc0, changed as *const c_void),
        (0x1_40c6_d380, resistance_changed as *const c_void),
        (0x1_40e0_7860, bleeding_out as *const c_void),
        (0x1_40d9_8c60, falls_down as *const c_void),
        (0x1_40e2_a1e0, stays_down as *const c_void),
        (0x1_40e0_78f0, set_bleedout_rate as *const c_void),
        (0x1_40d7_1d80, injured as *const c_void),
        (0x1_40c8_e980, player_health as *const c_void),
        (0x1_40eb_3850, nothing as *const c_void),
        (0x1_40eb_7de0, player_damaged as *const c_void),
        (0x1_40eb_98b0, player_rads as *const c_void),
        (0x1_40ec_1f40, player_experience as *const c_void),
        (0x1_40ea_da40, player_telekinesis as *const c_void),
        (0x1_40ea_74d0, player_overloaded as *const c_void),
        (0x1_40eb_38c0, player_concussion as *const c_void),
        (0x1_4204_f6a0, menu_message as *const c_void),
        (0x1_40db_7dd0, speeds as *const c_void),
        (0x1_40df_af30, armor as *const c_void),
        (0x1_40e2_30a0, is_straining as *const c_void),
        (0x1_40e1_4c50, ward_state as *const c_void),
        (0x1_409c_bf70, action_points as *const c_void),
        (0x1_409c_fa50, battery as *const c_void),
        (0x1_4043_82a0, crippled as *const c_void),
        (0x1_40f2_8690, set_limps as *const c_void),
    ]
}

/// The player, as references and as `PlayerCharacter`.
const PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];

/// Whether the player is immortal, and whether nothing harms them.
const CHEATS: [usize; 2] = [0x1_45ac_7bb5, 0x1_45ac_7bb4];

/// Cuts the values off from the rest of the game, and begins with a world in which perks change nothing.
pub fn prepare(game: &mut Game) {
    /// What says whether a save is being loaded, the lists of who is near, and the camera of the player.
    const SAVE_AND_LOAD: usize = 0x1_45a7_3360;
    const PROCESS_LISTS: usize = 0x1_458c_ee98;
    const CAMERA: usize = 0x1_458c_eb28;
    static NOTHING: [u64; 0x200] = [0; 0x200];

    for (address, function) in replaced() {
        // SAFETY: the stand-ins take the arguments of the originals that they look at.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: the game has pointers there.
    unsafe {
        for place in [SAVE_AND_LOAD, PROCESS_LISTS, CAMERA] {
            *game.global::<*const u64>(place) = NOTHING.as_ptr();
        }
        for place in PLAYER {
            *game.global::<usize>(place) = 0;
        }
        for place in CHEATS {
            *game.global::<bool>(place) = false;
        }
    }
    number_values(game);
    *world() = World { factor: 1.0, ..World::default() };
}

/// Gives the game's actor values the numbers that their forms have in the running game.
fn number_values(game: &Game) {
    const OLD_NUMBER: usize = 0x168;
    const FIRST: u32 = 700;
    for value in game.actor_values() {
        // SAFETY: an `ActorValueInfo` has both numbers there.
        unsafe {
            let number: u32 = value.get(OLD_NUMBER);
            ((value.address + FORM_ID) as *mut u32).write(FIRST + number);
        }
    }
}

/// An actor of the game.
pub struct Made {
    /// The `Actor`. It is never freed, as with all forms.
    pub actor: usize,
    /// Its `AIProcess`, and three of the parts of that.
    pub process: usize,
    pub middle_high: usize,
    pub high: usize,
    pub cached: usize,
}

/// Memory with zeros that is never freed.
fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// Places in an `Actor`.
mod place {
    pub const BASE: usize = 0xe0;
    pub const LIFE: usize = 0x130;
    pub const FLAGS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const RACE: usize = 0x418;
    pub const OTHER_FLAGS: usize = 0x43c;
    pub const MORE_FLAGS: usize = 0x440;
}

impl Made {
    pub fn new(game: &Game) -> Self {
        /// Virtual functions of `Actor` by their places in the table, and how many it has.
        const FUNCTIONS: [(usize, *const c_void); 9] = [
            (0x498, box_min as *const c_void),
            (0x4a0, box_max as *const c_void),
            (0x488, race as *const c_void),
            (0x600, is_dead as *const c_void),
            (0x7f0, is_in_combat as *const c_void),
            (0x880, lost_health as *const c_void),
            (0x3e0, caster as *const c_void),
            (0x460, nothing as *const c_void),
            (0x988, 0x1_40df_9200 as *const c_void),
        ];
        const COUNT: usize = 0x150;
        const AI_PROCESS: usize = 0x1_40e2_8120;
        const CACHED_VALUES: usize = 0x1_40e9_1da0;

        extern "win64" fn race(actor: usize) -> usize {
            // SAFETY: the game gives the actor that is made here.
            unsafe { *((actor + place::RACE) as *const usize) }
        }

        let GameForm { address: actor } = game.create_form(Tag(*b"ACHR")).expect("an actor");
        let (process, middle_high, high, cached) = (zeros(0xe8), zeros(0x4c0), zeros(0x5a0), zeros(0x60));
        // SAFETY: the objects have at least these sizes, the constructors these signatures, and the actor's table the
        // functions that are replaced in a copy of it.
        unsafe {
            let original = *(actor as *const *const [*const c_void; COUNT]);
            let table = Box::leak(Box::new(*original));
            for (place, function) in FUNCTIONS {
                table[place / 8] = function;
            }
            *(actor as *mut *const [*const c_void; COUNT]) = table;
            for (address, object) in [(AI_PROCESS, process), (CACHED_VALUES, cached)] {
                game.function::<unsafe extern "win64" fn(usize) -> usize>(address)(object);
            }
            *((process + 0x8) as *mut usize) = middle_high;
            *((process + 0x10) as *mut usize) = high;
            *((process + 0x58) as *mut usize) = cached;
            *((actor + place::PROCESS) as *mut usize) = process;
            *((actor + place::BASE) as *mut usize) = base();
            *((actor + place::RACE) as *mut usize) = zeros(0x800);
        }
        Self { actor, process, middle_high, high, cached }
    }

    /// Gives the record of the actor perks with these ranks, by the address of each.
    pub fn set_recorded_perks(&self, perks: &[(usize, u8)]) {
        /// Where a person has `BGSPerkRankArray`, which has a list and its length.
        const PERKS: usize = 0x188;

        let list: Vec<[usize; 2]> = perks.iter().map(|&(perk, rank)| [perk, rank.into()]).collect();
        // SAFETY: the place of the fields. The list is never freed.
        unsafe {
            *((base() + PERKS + 0x8) as *mut *const [usize; 2]) = list.leak().as_ptr();
            *((base() + PERKS + 0x10) as *mut u32) = perks.len() as u32;
        }
    }

    /// Lets the actor be as `state` says.
    pub fn set_state(&self, game: &Game, state: &State) {
        const ESSENTIAL_DOWN: u32 = 7;
        const BLEEDING_OUT: u32 = 8;
        const LOOKS_BY_PARTS: u32 = 1 << 12;
        const LIMIT_OF_OTHERS: usize = 0x1_40df_9200;
        const LIMIT_OF_PLAYER: usize = 0x1_40eb_7ce0;

        let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
        let life = match state.fall {
            Fall::Stands => 0,
            Fall::Essential => ESSENTIAL_DOWN,
            Fall::BleedingOut => BLEEDING_OUT,
        };
        // SAFETY: the places are those of the original's fields, and the game does not run meanwhile.
        unsafe {
            let write = |place: usize, number: u32| ((self.actor + place) as *mut u32).write(number);
            write(place::LIFE, life << 17);
            write(place::FLAGS, bit(state.is_companion, 26));
            // Where the game looks for whether somebody cannot die.
            write(place::OTHER_FLAGS, bit(state.needs_help, 5) | bit(state.is_essential, 18));
            write(place::MORE_FLAGS, bit(state.has_no_essential_bonus, 8));
            let race = *((self.actor + place::RACE) as *const usize);
            let write = |place: usize, number: u32| ((race + place) as *mut u32).write(number);
            write(0x1a0, bit(state.is_immobile, 9) | bit(state.recovers_in_combat, 19));
            write(0x1bc, state.injured_part.to_bits());
            write(0x1d8, LOOKS_BY_PARTS);

            let base = base();
            let write = |place: usize, number: u32| ((base + place) as *mut u32).write(number);
            write(0x70, bit(state.bleedout_health.is_some(), 18));
            write(0x80, u32::from(state.bleedout_health.unwrap_or(0) as u16));
            let class = *((base + 0x240) as *const usize);
            ((class + 0x6c) as *mut f32).write(state.bleedout_part);
            // The lowest bits after the other flags of `TESAIForm`.
            ((base + 0x100) as *mut u32).write(u32::from(state.aggression));

            let is_player = if state.is_player { self.actor } else { 0 };
            for place in PLAYER {
                *game.global::<usize>(place) = is_player;
            }
            let table = *(self.actor as *const *mut usize);
            *table.byte_add(0x988) = if state.is_player { LIMIT_OF_PLAYER } else { LIMIT_OF_OTHERS };
            for (place, is_on) in CHEATS.into_iter().zip([state.is_immortal, state.is_invulnerable]) {
                *game.global::<bool>(place) = is_on;
            }
        }
    }
}

/// What all actors here are made from: a person whose values come from [`World::recorded`].
fn base() -> usize {
    static BASE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *BASE.get_or_init(|| {
        let base = zeros(0x400);
        let table = vec![ptr::null::<c_void>(), recorded as *const c_void].leak();
        // SAFETY: the memory is as large as a `TESNPC`, which has a table for values and its class there.
        unsafe {
            *((base + 0x130) as *mut *const *const c_void) = table.as_ptr();
            *((base + 0x240) as *mut usize) = zeros(0x100);
        }
        base
    })
}
