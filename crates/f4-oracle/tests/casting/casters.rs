//! Casters of the game, with stand-ins for bodies, animations and what flies.

use std::{
    ffi::{c_char, c_void},
    mem,
    ops::Range,
    ptr,
};

use f4_forms::FormId;
use f4_gameplay::magic::cast::{Landing, QuickRelease, Release};
use f4_oracle::{game::Game, records::GameForm};

use crate::{
    original::{self, id_of, place, read, with, write, zeros},
    stage::{self, Did},
    theirs,
    world::World as Plugins,
};

/// Places in `ActorMagicCaster`.
mod part {
    pub const TARGET: usize = 0x20;
    pub const MAGIC: usize = 0x28;
    pub const STATE: usize = 0x30;
    pub const TIMER: usize = 0x34;
    pub const COST: usize = 0x38;
    pub const NEXT_HIT: usize = 0x40;
    pub const NEXT_SHOT: usize = 0x44;
    pub const CHARGED: usize = 0xf0;
    pub const SOURCE: usize = 0xf4;
    pub const FLAGS: usize = 0xf8;
}

/// The offset of the casters in an actor, one for each source.
const CASTERS: usize = 0x3c8;
/// The test puts one behind them for something that stands where the person does. What is there in an actor is not used.
pub const OF_OBJECTS: usize = 4;
/// Where a caster has who casts.
const ACTOR: usize = 0xb8;
const SIZE: usize = 0x100;

/// A vector of the game.
type Vector = [f32; 3];

fn log(did: Did) {
    with(|it| it.stage.did.push(did));
}

/// Which of the people a caster belongs to.
fn who(caster: usize) -> usize {
    // SAFETY: a caster of the test, which has its actor there.
    let actor = unsafe { read(caster + ACTOR) };
    with(|it| it.index(actor))
}

/// Gives somebody new casters, one for each source.
pub fn make(game: &Game, actor: usize) {
    const CREATE: usize = 0x1_40c5_2420;
    /// The constructor of what people and objects have in common, and the functions of an object.
    const CREATE_COMMON: usize = 0x1_40c6_2d90;
    const OF_OBJECT: usize = 0x1_42c5_2b88;
    /// Where the caster of an object has that object.
    const OBJECT: usize = 0x48;
    // SAFETY: the signature of the constructor, a table of functions, and memory for what both kinds have.
    unsafe {
        let caster = zeros(SIZE);
        game.function::<unsafe extern "win64" fn(usize)>(CREATE_COMMON)(caster);
        write(caster, OF_OBJECT);
        write(caster + OBJECT, actor);
        // The stand-ins look for who casts where people have it, which is behind all that an object has.
        write(caster + ACTOR, actor);
        write(actor + CASTERS + 8 * OF_OBJECTS, caster);
    }
    for source in 0..4 {
        let caster = zeros(SIZE);
        // SAFETY: the signature of the constructor, and the place in an actor for its casters.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize, u32)>(CREATE)(caster, actor, source as u32);
            // What the game casts beside an effect is only written down.
            original::change_table::<34>(caster, &[(0x10, original::cast as *const c_void)]);
            write(actor + CASTERS + 8 * source, caster);
        }
    }
}

/// Begins with casters who cast nothing.
pub fn begin(game: &Game, people: &[usize]) {
    people.iter().for_each(|&actor| make(game, actor));
}

/// The caster of somebody for a source.
pub fn of(actor: usize, source: usize) -> usize {
    // SAFETY: `make` put them there.
    unsafe { read(actor + CASTERS + 8 * source) }
}

extern "win64" fn caster_of(actor: usize, source: u32) -> usize {
    of(actor, source as usize)
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn act(actor: usize, action: u32) -> bool {
    with(|it| {
        let who = it.index(actor);
        it.stage.act(who, action)
    })
}

extern "win64" fn want(actor: usize, source: u32, wants: bool) -> bool {
    with(|it| {
        let who = it.index(actor);
        it.stage.want(who, source, wants)
    })
}

/// Comes right after [`want`], which does this here as well.
extern "win64" fn use_both_hands(_: usize, _: bool) {}

extern "win64" fn play_sound(caster: usize, sound: u32) {
    let sign = match sound {
        1 => "charges",
        2 => "is ready",
        // What goes with the release comes with what others hear.
        _ => return,
    };
    log(Did::Signed { who: who(caster), sign });
}

extern "win64" fn is_heard(caster: usize, _: usize) {
    log(Did::Signed { who: who(caster), sign: "is released" });
}

/// The reason why one cannot cast is a text of a setting. What else the player reads here is put together.
extern "win64" fn read_message(text: *const c_char, _: *const c_char, _: bool, _: bool) {
    const PROGRAM: Range<usize> = 0x1_4000_0000..0x1_5000_0000;
    if !theirs::show_message(text.addr()) && PROGRAM.contains(&text.addr()) {
        log(Did::Read);
    }
}

/// `MagicTarget::ResultsCollector`.
#[repr(C)]
struct Results {
    target: usize,
    caster: usize,
    magic: usize,
    immune: u16,
    counted: u16,
}

extern "win64" fn report(results: &Results) {
    if results.caster != 0 && results.target != 0 && results.immune != 0 && results.immune == results.counted {
        log(Did::Immune);
    }
}

unsafe extern "win64" fn launch(
    caster: usize,
    projectile: usize,
    _: usize,
    _: usize,
    _: &Vector,
    _: f32,
    _: f32,
    area: i32,
    _: usize,
) -> bool {
    let who = who(caster);
    with(|it| it.stage.launch(who, id_of(projectile), area))
}

extern "win64" fn can_be_put(_: usize, _: usize) -> bool {
    with(|it| it.stage.can_launch)
}

/// Somebody close, for who is not the player.
unsafe extern "win64" fn check_reach(_: usize, _: usize, closest: &mut usize, _: usize) {
    let found = with(|it| it.stage.in_reach.map(|found| it.people[found]));
    *closest = found.unwrap_or(0);
}

extern "win64" fn whom_player_faces(_: usize, _: f32, _: usize) -> usize {
    with(|it| it.stage.in_reach.map_or(0, |found| it.people[found]))
}

extern "win64" fn one() -> f32 {
    1.0
}

/// `MagicCaster::FindPickTarget`.
unsafe extern "win64" fn aim(caster: usize, to: &mut Vector, _: usize, _: usize) -> usize {
    /// The place of `GetCasterAsActor` in the table of a caster.
    const PERSON: usize = 0x68;
    // SAFETY: a caster of the test has a table of the game, or a copy of one, and the function there has this signature.
    let person = unsafe {
        let person: extern "win64" fn(usize) -> usize = read(read::<usize>(caster) + PERSON);
        person(caster)
    };
    if person == 0 {
        return 0;
    }
    with(|it| {
        let Some((target, place)) = it.stage.aim else { return 0 };
        *to = place;
        target.map_or(0, |target| it.people[target] + place::TARGET)
    })
}

/// Whether an archetype lets somebody cast an effect.
extern "win64" fn lets_cast(caster: usize, _: usize, _: usize, reason: &mut u32) -> bool {
    // SAFETY: the game gives a caster.
    let goes_on = unsafe { read::<f32>(caster + part::NEXT_HIT) } != 0.0;
    with(|it| match it.stage.obstacle.filter(|&obstacle| !(goes_on && obstacle == stage::AT_FIRST)) {
        Some(obstacle) => {
            *reason = obstacle;
            false
        }
        None => true,
    })
}

extern "win64" fn aims_at_something(_: usize) -> bool {
    with(|it| it.stage.aim.is_some())
}

/// What decides which people near a place count.
#[repr(C)]
struct Filter {
    functions: usize,
    place: usize,
    caster: usize,
    through_walls: bool,
}

unsafe extern "win64" fn people_near(_: usize, place: &Vector, radius: f32, to: usize, filter: &Filter) {
    const ADD: usize = 0x1_4010_91f0;
    let near = with(|it| {
        let caster = it.find(filter.caster);
        let near = it.stage.near(*place, radius, caster, !filter.through_walls);
        near.into_iter().map(|who| it.people[who]).collect::<Vec<_>>()
    });
    for actor in near {
        // SAFETY: the list of the caller takes pointers to references, and counts them.
        unsafe { mem::transmute::<usize, unsafe extern "win64" fn(usize, &usize)>(ADD)(to, &actor) };
    }
}

unsafe extern "win64" fn explode(caster: usize, place: &Vector, _: usize, magic: usize, effect: usize, _: usize) {
    // SAFETY: the game gives magic and one of its effects.
    let index = unsafe { original::effects_of(magic) }.iter().position(|&other| other == effect);
    log(Did::Exploded { who: who(caster), place: index.expect("an effect"), at: *place });
}

extern "win64" fn push(_: usize, actor: usize, from: &Vector, force: f32) {
    log(Did::Pushed { who: with(|it| it.index(actor)), from: *from, force });
}

extern "win64" fn is_used(actor: usize, power: usize) -> bool {
    with(|it| it.stage.used.contains(&(it.index(actor), id_of(power))))
}

extern "win64" fn use_power(actor: usize, power: usize) {
    with(|it| {
        let who = it.index(actor);
        it.stage.did.push(Did::UsedPower { who, power: id_of(power) });
    });
}

extern "win64" fn reveal(actor: usize, except: u32) {
    with(|it| {
        let who = it.index(actor);
        it.stage.did.push(Did::Revealed { who, except });
    });
}

extern "win64" fn use_up(actor: usize, _: usize, source: u32) {
    with(|it| {
        let who = it.index(actor);
        it.stage.did.push(Did::UsedUp { who, source });
    });
}

extern "win64" fn was_cast(caster: &usize, magic: u32) {
    with(|it| {
        let who = it.index(*caster);
        it.stage.did.push(Did::WasCast { who, magic: FormId(magic) });
    });
}

extern "win64" fn is_fighting(actor: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].is_fighting)
}

extern "win64" fn begin_story(_: usize, _: u32, event: &usize) -> u32 {
    with(|it| {
        let who = it.index(*event);
        it.stage.did.push(Did::Signed { who, sign: "begins" });
    });
    0
}

/// Writes down who casts where the original makes an event out of it.
extern "win64" fn story_event(event: &mut usize, caster: usize, _: usize, _: usize, _: usize) -> usize {
    *event = caster;
    ptr::from_mut(event).expose_provenance()
}

/// A place without any cell.
extern "win64" fn no_location(_: usize, to: usize) -> usize {
    to
}

/// In which direction something has to fly.
extern "win64" fn angle(to: &mut Vector, _: usize) -> *const Vector {
    *to = [0.0; 3];
    to
}

/// The lowest corner of the box around somebody.
extern "win64" fn bottom(_: usize, to: &mut Vector) -> *const Vector {
    *to = [0.0; 3];
    to
}

/// The highest corner of the box around somebody.
extern "win64" fn top(actor: usize, to: &mut Vector) -> *const Vector {
    *to = [0.0, 0.0, with(|it| stage::height(it.index(actor)))];
    to
}

/// Stands in for the queue of what the main thread casts later.
unsafe extern "win64" fn release_at_once(_: usize, actor: usize, parameters: usize) {
    const AT_ONCE: usize = 3;
    const RELEASE: usize = 0x1_40c6_3980;
    // SAFETY: the signature of `MagicCaster::ProcessQuickRelease`.
    unsafe {
        let release = mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(RELEASE);
        release(of(actor, AT_ONCE), parameters);
    }
}

/// Cuts casters off from everything around them.
pub fn prepare(game: &mut Game) {
    const FUNCTIONS: [(usize, *const c_void); 51] = [
        (0x1_40d5_c590, release_at_once as *const c_void),
        // The list of objects that cast.
        (0x1_40c7_7730, nothing as *const c_void),
        (0x1_40c7_77e0, nothing as *const c_void),
        (0x1_40c6_b0c0, lets_cast as *const c_void),
        (0x1_40c5_50b0, act as *const c_void),
        (0x1_40db_84a0, want as *const c_void),
        (0x1_40e1_39b0, use_both_hands as *const c_void),
        (0x1_40c6_6a70, play_sound as *const c_void),
        (0x1_40c6_6980, nothing as *const c_void),
        (0x1_40c6_6e70, is_heard as *const c_void),
        (0x1_40ae_1e90, read_message as *const c_void),
        (0x1_40c6_c330, report as *const c_void),
        (0x1_40c6_77a0, launch as *const c_void),
        (0x1_40c6_7c60, can_be_put as *const c_void),
        (0x1_40c6_84e0, check_reach as *const c_void),
        (0x1_410a_e1c0, whom_player_faces as *const c_void),
        (0x1_40d8_9a10, one as *const c_void),
        (0x1_403f_8540, one as *const c_void),
        (0x1_40c6_7d60, aim as *const c_void),
        (0x1_41d7_2fd0, aims_at_something as *const c_void),
        (0x1_40f1_0960, people_near as *const c_void),
        (0x1_40c6_50e0, explode as *const c_void),
        (0x1_40e7_3f40, push as *const c_void),
        (0x1_40e1_1e80, is_used as *const c_void),
        (0x1_40e1_18e0, use_power as *const c_void),
        (0x1_40e1_55b0, reveal as *const c_void),
        (0x1_40e1_2550, use_up as *const c_void),
        (0x1_4043_77b0, was_cast as *const c_void),
        (0x1_40df_f2b0, is_fighting as *const c_void),
        // Stories that begin when somebody casts.
        (0x1_4040_eff0, nothing as *const c_void),
        (0x1_407e_7d60, story_event as *const c_void),
        (0x1_4038_ad70, nothing as *const c_void),
        (0x1_407e_d840, begin_story as *const c_void),
        // What is seen and heard of casting.
        (0x1_40c5_4ca0, nothing as *const c_void),
        (0x1_4081_cf50, nothing as *const c_void),
        (0x1_40c5_6240, nothing as *const c_void),
        (0x1_40c5_6710, nothing as *const c_void),
        (0x1_40fe_15b0, nothing as *const c_void),
        (0x1_4007_b8c0, nothing as *const c_void),
        (0x1_4039_6a70, nothing as *const c_void),
        (0x1_41c9_3980, nothing as *const c_void),
        // From where and where to something flies.
        (0x1_41ba_1420, nothing as *const c_void),
        (0x1_40db_6ec0, one as *const c_void),
        (0x1_40db_7010, one as *const c_void),
        (0x1_410a_eed0, angle as *const c_void),
        (0x1_408a_0240, nothing as *const c_void),
        (0x1_410b_8990, nothing as *const c_void),
        // Ways on the ground, of which there are none.
        (0x1_4076_8690, no_location as *const c_void),
        (0x1_4248_9a50, no_location as *const c_void),
        (0x1_4076_8b50, nothing as *const c_void),
        (0x1_4248_91c0, nothing as *const c_void),
    ];
    for (address, function) in FUNCTIONS {
        // SAFETY: the stand-ins take the arguments of the originals that they look at. Tests of this program do not
        // need the originals.
        unsafe { game.replace(address, function) };
    }
    /// What has the lists of everybody who is near. Only the player is looked at without them.
    const PEOPLE: usize = 0x1_458c_ee98;
    // SAFETY: a pointer of the game, which reads how long the lists are.
    unsafe { *game.global::<usize>(PEOPLE) = zeros(0x400) };
}

/// The table of functions of an actor has these in place of others.
pub const OF_ACTOR: [(usize, *const c_void); 3] =
    [(0x3e0, caster_of as *const c_void), (0x498, bottom as *const c_void), (0x4a0, top as *const c_void)];

/// Something that a caster does.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Cast { magic: FormId, target: Option<usize>, is_loaded: bool },
    AtOnce { magic: FormId, target: Option<usize>, magnitude: Option<f32>, release: Release, blamed: Option<usize> },
    Worn { enchantment: FormId, object: Option<FormId>, is_loaded: bool },
    Quick { magic: FormId, target: Option<usize>, quick: QuickRelease },
    Charge,
    Start,
    Release { object: Option<FormId> },
    Update(f32),
    Interrupt { gives_back: bool },
    Finish,
    SkipChecks,
    Land(Landing, Option<usize>, Option<usize>),
}

impl Step {
    /// The magic that it is about.
    pub fn magic(&self) -> Option<FormId> {
        match *self {
            Self::Cast { magic, .. } | Self::AtOnce { magic, .. } | Self::Quick { magic, .. } => Some(magic),
            Self::Worn { enchantment, .. } => Some(enchantment),
            Self::Land(landing, ..) => Some(landing.magic),
            _ => None,
        }
    }
}

/// Lets a caster cast something at once: magic, target and object. Gives whether it began.
unsafe fn release_quickly(game: &Game, caster: usize, [magic, target, object]: [usize; 3], is_loaded: bool) -> u32 {
    /// `MagicUtilities::QuickReleaseParameters`.
    #[repr(C)]
    struct Parameters {
        magic: usize,
        target: usize,
        object: usize,
        begun: *const c_void,
        number: u32,
        flags: [u8; 4],
    }
    extern "win64" fn begun(_: usize, _: usize, number: u32) {
        with(|it| it.begun = number);
    }
    const RELEASE: usize = 0x1_40c6_3980;
    let flags = [is_loaded.into(), 0, 0, 0];
    let parameters = Parameters { magic, target, object, begun: begun as *const c_void, number: 1, flags };
    with(|it| it.begun = 0);
    // SAFETY: the signature of `MagicCaster::ProcessQuickRelease`, and the caller vouches for the rest.
    unsafe { game.function::<unsafe extern "win64" fn(usize, &Parameters)>(RELEASE)(caster, &parameters) };
    with(|it| it.begun)
}

/// Lets magic hit that flew. It comes with who shot it and what it struck.
unsafe fn land(
    game: &Game,
    plugins: &Plugins,
    caster: usize,
    (landing, shooter, struck): (Landing, Option<usize>, usize),
) {
    /// Places in a `Projectile`.
    const MAGIC: usize = 0x1c8;
    const SHOOTER: usize = 0x1a8;
    const FLAGS: usize = 0x260;
    const BASE: usize = 0xe0;
    const WITH_BOTH_HANDS: u32 = 1 << 28;
    /// What means that the magic says itself how far it reaches.
    const NO_RADIUS: f32 = -1.0;
    const LAND: usize = 0x1_40c6_4a80;
    type Land = unsafe extern "win64" fn(usize, &Vector, usize, usize, f32, f32, bool, bool);
    let projectile = zeros(0x400);
    let base = plugins.forms.get(landing.projectile.expect("something that flies"));
    let flags = if landing.with_both_hands { WITH_BOTH_HANDS } else { 0 };
    let radius = landing.radius.unwrap_or(NO_RADIUS);
    // SAFETY: the signature of the original, a projectile with what it reads, and the caller vouches for the rest.
    unsafe {
        write(projectile + BASE, plugins.theirs(base.expect("a projectile")));
        write(projectile + MAGIC, crate::address(plugins, landing.magic));
        write(projectile + SHOOTER, shooter.map_or(0, |who| who as u32 + 1));
        write(projectile + FLAGS, flags);
        let place = landing.place.to_array();
        let land = game.function::<Land>(LAND);
        land(caster, &place, projectile, struck, landing.strength, radius, true, landing.hits_all);
    }
}

/// Lets the game do a step, and gives its answer.
pub fn step(game: &Game, plugins: &Plugins, people: &[usize], (who, source): (usize, usize), step: Step) -> u32 {
    let caster = of(people[who], source);
    let magic = |id: FormId| crate::address(plugins, id);
    let object = |id: Option<FormId>| id.map_or(0, magic);
    let person = |who: Option<usize>| who.map_or(0, |who| people[who]);
    // SAFETY: the signatures of the originals, which get casters, people and magic of the game.
    unsafe {
        type Plain = unsafe extern "win64" fn(usize);
        let plain = |address: usize| game.function::<Plain>(address)(caster);
        match step {
            Step::Cast { magic: id, target, is_loaded } => {
                type Cast = unsafe extern "win64" fn(usize, usize, usize, bool) -> bool;
                game.function::<Cast>(0x1_40c6_3050)(caster, magic(id), person(target), is_loaded).into()
            }
            Step::AtOnce { magic: id, target, magnitude, release, blamed } => {
                type Cast = unsafe extern "win64" fn(usize, usize, bool, usize, f32, bool, f32, usize);
                let (is_loaded, only_hostile) = (release.is_loaded, release.only_hostile);
                let (target, strength) = (person(target), release.strength);
                let cast = game.function::<Cast>(if source == OF_OBJECTS { 0x1_40c7_73a0 } else { 0x1_40c6_3390 });
                cast(
                    caster,
                    magic(id),
                    is_loaded,
                    target,
                    strength,
                    only_hostile,
                    magnitude.unwrap_or(0.0),
                    person(blamed),
                );
                0
            }
            Step::Worn { enchantment, object: from, is_loaded } => {
                type Cast = unsafe extern "win64" fn(usize, usize, usize, bool);
                game.function::<Cast>(0x1_40c6_3450)(caster, magic(enchantment), object(from), is_loaded);
                0
            }
            Step::Quick { magic: id, target, quick } => {
                release_quickly(game, caster, [magic(id), person(target), object(quick.object)], quick.is_loaded)
            }
            Step::Charge => {
                plain(0x1_40c6_6b90);
                0
            }
            Step::Start => {
                plain(0x1_40c6_6c10);
                0
            }
            Step::Release { object: from } => {
                type Let = unsafe extern "win64" fn(usize, usize, bool) -> bool;
                game.function::<Let>(0x1_40c6_3700)(caster, object(from), true).into()
            }
            Step::Update(seconds) => {
                let update = if source == OF_OBJECTS { 0x1_40c6_2ef0 } else { 0x1_40c5_2c60 };
                game.function::<unsafe extern "win64" fn(usize, f32)>(update)(caster, seconds);
                0
            }
            Step::Interrupt { gives_back } => {
                game.function::<unsafe extern "win64" fn(usize, bool)>(0x1_40c6_3910)(caster, gives_back);
                0
            }
            Step::Finish => {
                plain(0x1_40c6_6750);
                0
            }
            Step::SkipChecks => {
                plain(0x1_40c5_4010);
                0
            }
            Step::Land(landing, shooter, struck) => {
                land(game, plugins, caster, (landing, shooter, person(struck)));
                0
            }
        }
    }
}

/// Whether the game thinks that some magic kills somebody.
pub fn will_kill(game: &Game, people: &[usize], caster: usize, target: usize, magic: usize) -> bool {
    type Ask = unsafe extern "win64" fn(usize, usize, usize) -> bool;
    // SAFETY: the signature of `MagicCaster::CheckWillKill`.
    unsafe { game.function::<Ask>(0x1_40c6_5f00)(of(people[caster], 0), people[target], magic) }
}

/// How a caster is doing: magic, target, state, flags, and its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub magic: FormId,
    pub target: u32,
    pub state: u32,
    pub flags: u32,
    /// Timer, cost, until the next shot, and what was paid while it charged.
    pub numbers: [f32; 4],
}

/// How a caster of the game is doing.
pub fn state(people: &[usize], (who, source): (usize, usize)) -> State {
    const FLAGS: u32 = 0b11;
    let caster = of(people[who], source);
    // SAFETY: the places in a caster.
    unsafe {
        assert!(source == OF_OBJECTS || read::<u32>(caster + part::SOURCE) == source as u32);
        let places = [part::TIMER, part::COST, part::NEXT_SHOT, part::CHARGED];
        State {
            magic: id_of(read(caster + part::MAGIC)),
            target: read(caster + part::TARGET),
            state: read(caster + part::STATE),
            flags: read::<u32>(caster + part::FLAGS) & FLAGS,
            numbers: places.map(|place| read(caster + place)),
        }
    }
}

/// Which effects of some magic the game chooses by their places: the main one, the one with the largest area, and those
/// that put something somewhere. Then whether somebody very large appears.
pub fn choose(game: &Game, plugins: &Plugins, magic: FormId) -> ([Option<usize>; 2], Vec<usize>, bool) {
    /// The constructor of `MagicItemDataCollector`, and what it does with each effect.
    const CREATE: usize = 0x1_40c7_3c90;
    const LOOK: usize = 0x1_40c7_3d10;
    /// Places in it.
    const PLACED: usize = 0x10;
    const MAIN: usize = 0x28;
    const WIDEST: usize = 0x38;
    const IS_GIANT: usize = 0x48;
    let collector = zeros(0x80);
    let magic = crate::address(plugins, magic);
    // SAFETY: the signatures of the originals, which get magic of the game, and the places in what they fill.
    unsafe {
        let effects: Vec<usize> = GameForm { address: magic }.array(original::place::EFFECTS_OF_MAGIC);
        game.function::<unsafe extern "win64" fn(usize, usize)>(CREATE)(collector, magic);
        let look = game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(LOOK);
        for &effect in &effects {
            if !look(collector, effect) {
                break;
            }
        }
        let find = |address: usize| effects.iter().position(|&effect| effect == address);
        let placed: Vec<usize> = GameForm { address: collector }.array(PLACED);
        let chosen = [MAIN, WIDEST].map(|place| find(read(collector + place)));
        (chosen, placed.into_iter().filter_map(find).collect(), read(collector + IS_GIANT))
    }
}
