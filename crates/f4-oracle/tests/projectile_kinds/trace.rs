//! Everything that a projectile asks of others, in one order: also light, sound and the flash of the weapon, which the
//! [stage](crate::stage) does not know.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    slice,
};

use f4_gameplay::projectile::{Event, Flight, beam::passing_sound};
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    lives::more,
    ours::{Around, seen_by_ours},
    stage::{self, Seen, at, get, put},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Trace {
    /// It gets its light.
    Lit,
    /// The weapon flashes.
    Flashed,
    /// It makes a sound from now on.
    Sounded,
    /// The sound comes from here, as a line went by.
    SoundsFrom(Vec3),
    /// The poison on it gets into one of the references.
    Poisoned(Option<usize>),
    /// Somebody is told that they are attacked.
    Attacked,
    /// Physics does not move it any more.
    Fixed,
    /// It puts something down.
    Left,
    /// That sound stops.
    Silenced,
    /// What the stage knows.
    Seen(Seen),
}

impl Trace {
    /// What has to be the same bit for bit.
    pub fn kind(&self) -> (&'static str, [Option<usize>; 2]) {
        match self {
            Self::Lit => ("Lit", [None; 2]),
            Self::Flashed => ("Flashed", [None; 2]),
            Self::Sounded => ("Sounded", [None; 2]),
            Self::SoundsFrom(_) => ("SoundsFrom", [None; 2]),
            Self::Poisoned(who) => ("Poisoned", [*who, None]),
            Self::Attacked => ("Attacked", [None; 2]),
            Self::Fixed => ("Fixed", [None; 2]),
            Self::Left => ("Left", [None; 2]),
            Self::Silenced => ("Silenced", [None; 2]),
            Self::Seen(seen) => seen.kind(),
        }
    }

    /// The numbers, which may differ in their last bits.
    pub fn numbers(&self) -> Vec<f32> {
        match self {
            Self::Seen(seen) => {
                let place = seen.place().map(|place| place.to_array());
                seen.numbers().into_iter().chain(place.into_iter().flatten()).collect()
            }
            Self::SoundsFrom(place) => place.to_array().to_vec(),
            _ => Vec::new(),
        }
    }
}

thread_local! {
    static TRACES: RefCell<Vec<Trace>> = RefCell::default();
    /// Where the one is who listens.
    static LISTENER: Cell<Vec3> = const { Cell::new(Vec3::ZERO) };
    /// The projectiles whose sound has stopped. The original stops it again in each frame.
    static QUIET: RefCell<Vec<usize>> = RefCell::default();
}

fn note(trace: Trace) {
    TRACES.with_borrow_mut(|traces| {
        traces.extend(stage::seen().into_iter().map(Trace::Seen));
        traces.push(trace);
    });
}

/// What the original did since the last time.
pub fn theirs() -> Vec<Trace> {
    let mut traces = TRACES.take();
    traces.extend(stage::seen().into_iter().map(Trace::Seen));
    traces
}

/// What our events say, in the words and the order of the original.
pub fn of_ours(around: &Around, events: &[Event]) -> Vec<Trace> {
    let mut traces = Vec::new();
    for event in events {
        match event {
            Event::Started(start) => {
                traces.push(Trace::Lit);
                if start.flashes {
                    traces.push(Trace::Flashed);
                }
            }
            Event::Sounded => traces.push(Trace::Sounded),
            Event::PassedBy { way } => {
                if let Some((place, _)) = passing_sound(*way, LISTENER.get(), &Flight::default()) {
                    traces.extend([Trace::Sounded, Trace::SoundsFrom(place)]);
                }
            }
            Event::Poisoned { who, is_only_harm, .. } => {
                if *is_only_harm {
                    traces.push(Trace::Attacked);
                }
                traces.push(Trace::Poisoned(Some(around.index(*who))));
            }
            Event::Fixed => traces.push(Trace::Fixed),
            Event::Left(_) => traces.push(Trace::Left),
            Event::Silenced => traces.push(Trace::Silenced),
            _ => traces.extend(seen_by_ours(around, slice::from_ref(event)).into_iter().map(Trace::Seen)),
        }
    }
    traces
}

/// Stands in for `Projectile::AttachLight`.
extern "win64" fn light(_projectile: usize) {
    note(Trace::Lit);
}

/// Stands in for `MuzzleFlash::SpawnMuzzleFlash`, which only weapons with a model for it get to.
extern "win64" fn flash(_shooter: usize, _projectile: usize) {
    note(Trace::Flashed);
}

/// Shows a hit once, as the original does.
extern "win64" fn show(
    _projectile: usize,
    struck: usize,
    point: usize,
    normal: usize,
    _material: u32,
    _turned: bool,
    impact: usize,
) {
    const WAS_SHOWN: usize = 0x5a;
    if !get::<bool>(impact, WAS_SHOWN) {
        put(impact, WAS_SHOWN, true);
        let [point, normal] = [point, normal].map(|vector| Vec3::from_array(get(vector, 0)));
        stage::note(Seen::Shown { owner: stage::index_of(struck), point, normal });
    }
}

/// Says where the one is who listens.
pub fn listen(place: Vec3) {
    LISTENER.set(place);
}

extern "win64" fn listener() -> usize {
    thread_local!(static PLACE: usize = stage::zeros(0x10));
    PLACE.with(|&place| {
        put(place, 0, LISTENER.get().to_array());
        place
    })
}

extern "win64" fn sound_from(_handle: usize, place: usize) {
    note(Trace::SoundsFrom(Vec3::from_array(get(place, 0))));
}

/// A sound that one hears from any distance, as far as the game asks that.
pub fn any_sound() -> usize {
    const RANGE: usize = 0x20;
    const IS_IN_RANGE: usize = 0x18;
    thread_local!(static SOUND: usize = {
        let (sound, functions) = (stage::zeros(0x40), stage::zeros(0x40));
        put(functions, IS_IN_RANGE, yes as *const c_void);
        put(sound, RANGE, functions);
        sound
    });
    SOUND.with(|&sound| sound)
}

extern "win64" fn sound() {
    note(Trace::Sounded);
}

/// Stands in for `BSSoundHandle::Stop`. Mines also stop the sound of their timer, which never began here.
extern "win64" fn silence(handle: usize) {
    const SOUND: usize = 0x1b0;
    let projectile = handle - SOUND;
    let is_known = STARTED.with_borrow(|started| started.contains(&projectile));
    if is_known && QUIET.with_borrow(|quiet| !quiet.contains(&projectile)) {
        QUIET.with_borrow_mut(|quiet| quiet.push(projectile));
        note(Trace::Silenced);
    }
}

thread_local!(static STARTED: RefCell<Vec<usize>> = RefCell::default());

/// Says which projectile is watched from now on.
pub fn watch(projectile: usize) {
    STARTED.set(vec![projectile]);
    QUIET.take();
    TRACES.take();
    stage::seen();
}

extern "win64" fn nothing() -> usize {
    0
}

/// `Projectile::Kill`.
const KILL: usize = 0x140fcb600;

/// Lets the game note light and sound instead of making them. The rest of what it does when a model is there has nothing
/// to work on here.
pub fn prepare(game: &mut Game) {
    const ANSWERED: [(usize, *const c_void); 34] = [
        (0x140fce9a0, light as *const c_void),
        (0x140fc7b50, flash as *const c_void),
        (0x140fd58a0, show as *const c_void),    // Projectile::SpawnCollisionEffects
        (0x140d9cab0, no_limb as *const c_void), // Actor::GetDamageLocation
        (0x141acceb0, listener as *const c_void), // BSAudioManager::GetListenerPosition
        (0x141ac8680, sound_from as *const c_void), // BSSoundHandle::SetPosition
        (0x140fc4b80, drop_off as *const c_void),
        (0x14040da90, put_down as *const c_void), // TESObjectREFR::Enable
        (0x140402290, poison as *const c_void),   // TESObjectREFR::QuickRelease
        (0x140d5f700, attacked as *const c_void), // TaskQueueInterface::QueueAttackedBy
        (0x1404acde0, impact_of_weapon as *const c_void), // BGSImpactDataSet::GetImpactData
        (0x141d70e90, set_motion as *const c_void), // bhkWorld::SetMotion
        (0x140d89d90, nothing as *const c_void),  // whether somebody is unconscious
        (0x140fd99c0, sound as *const c_void),    // SetupActiveSound
        (0x141ac8110, silence as *const c_void),
        (0x141ac8720, nothing as *const c_void), // BSSoundHandle::SetObjectToFollow
        (0x141ac8040, nothing as *const c_void), // BSSoundHandle::Play
        (0x141accf10, nothing as *const c_void), // BSAudioManager::GetListenerDistance
        (0x140fcb850, nothing as *const c_void), // Projectile::Init3D
        (0x1400faac0, nothing as *const c_void), // TES::AttachModel
        (0x14013a2f0, nothing as *const c_void), // whether it can break
        (0x140fcf230, nothing as *const c_void), // Projectile::TestProjectileInTriggerZone, whose answer nobody reads
        (0x140fd2b20, nothing as *const c_void), // Projectile::AimProjectile
        (0x141ba3c40, nothing as *const c_void), // NiAVObject::UpdateSelected
        (0x140fd1ee0, nothing as *const c_void), // Projectile::PreCacheCollisionShapes
        (0x140fcba30, nothing as *const c_void), // Projectile::InitHavok
        (0x140fc4320, nothing as *const c_void), // that of missiles
        (0x140fa3310, nothing as *const c_void), // that of barriers
        (0x1403ef430, nothing as *const c_void), // TESObjectREFR::SaveGame
        (0x1403ef5b0, nothing as *const c_void), // TESObjectREFR::LoadGame
        (0x1403ef8a0, nothing as *const c_void), // TESObjectREFR::InitLoadGame
        (0x1403ef9b0, nothing as *const c_void), // TESObjectREFR::FinishLoadGame
        (0x14011b060, is_made_by_game as *const c_void),
        (0x140fddd10, yes as *const c_void), // Projectile::Manager::ContainsProjectile
    ];
    for (address, function) in ANSWERED {
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { game.replace(address, function) };
    }
}

extern "win64" fn yes() -> bool {
    true
}

/// Stands in for what tells the forms of plugins and those that the game made apart.
extern "win64" fn is_made_by_game(_forms: usize, id: u32) -> bool {
    id >> 24 == 0xff
}

/// Stands in for `MissileProjectile::ProcessBounce`: puts down what was shot, or notes that it falls off. The test
/// `projectiles` compares how it does that.
extern "win64" fn drop_off(projectile: usize) -> bool {
    const DROP: usize = 0x140fd3a20;
    const IS_MOVED_BY_PHYSICS: u64 = 1 << 2;
    put(projectile, at::FLAGS, get::<u64>(projectile, at::FLAGS) | IS_MOVED_BY_PHYSICS);
    if get::<usize>(projectile, more::CARGO) == 0 {
        stage::note(Seen::Dropped);
        return true;
    }
    // SAFETY: the signatures of `Projectile::DropRef` and `Kill`, in a game that the test has mapped. The second one is
    // answered by the stage.
    unsafe {
        for function in [DROP, KILL] {
            std::mem::transmute::<usize, extern "win64" fn(usize)>(function)(projectile);
        }
    }
    true
}

extern "win64" fn poison(_shooter: usize, _poison: usize, who: usize) {
    note(Trace::Poisoned(stage::index_of(who)));
}

extern "win64" fn attacked() {
    note(Trace::Attacked);
}

thread_local!(static IMPACT: usize = stage::zeros(0x100));

/// Says what the weapon does to all materials: the number of what happens to its shots, and how wide their marks are.
pub fn set_impact(result: u8, [least, most]: [f32; 2]) {
    IMPACT.with(|&impact| {
        put(impact, 0x65, result);
        put(impact, 0x98, least);
        put(impact, 0x9c, most);
    });
}

extern "win64" fn impact_of_weapon() -> usize {
    IMPACT.with(|&impact| impact)
}

/// Stands in for `bhkWorld::SetMotion`.
extern "win64" fn set_motion(_model: usize, motion: u32) -> bool {
    const IS_FIXED: u32 = 0;
    if motion == IS_FIXED {
        note(Trace::Fixed);
    }
    true
}

/// Stands in for `TESObjectREFR::Enable`, by which something is in the world again.
extern "win64" fn put_down() {
    note(Trace::Left);
}

extern "win64" fn no_limb() -> i32 {
    -1
}
