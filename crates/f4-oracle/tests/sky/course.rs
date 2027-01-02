//! Which weather follows which, over weeks.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_forms::{Link, form::FormId, global::Global, region::Region, weather::Weather};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_world::weather::{Course, Kind, Pace, Surroundings, Wind, WindSettings};
use glam::Vec2;

use super::records::Records;

/// Fields of the game's `Sky`.
const CLIMATE: usize = 0x40;
const WEATHER: usize = 0x48;
const BEFORE: usize = 0x50;
const USUAL: usize = 0x58;
const FORCED: usize = 0x60;
const REGION: usize = 0x68;
const WIND: usize = 0x31c;
const HOUR: usize = 0x358;
const BEGAN: usize = 0x35c;
const PROGRESS: usize = 0x360;
const MODE: usize = 0x36c;
const HURRIED_FROM: usize = 0x390;
const FLAGS: usize = 0x394;
/// The weather is new, or was set.
const IS_NEW: u32 = 3;
/// Changes are faster.
const HURRIES: u32 = 8;
/// Changes take no time.
const AT_ONCE: u32 = 0x10;
/// A whole sky, and one that is only seen from a room.
const OUTSIDE: u32 = 3;
const SEEN: u32 = 2;

/// The game's sky, and what it asks about the rest of the game.
struct Original {
    sky: Box<Memory>,
    /// The cell that the player is in, if it is a room.
    world: &'static mut Memory,
    /// The state of regions, whose field is that of the region outside.
    regions: &'static mut Memory,
}

/// The region of the weather, in the state of regions.
const OUTSIDE_REGION: usize = 0x48;
/// The cell that the player is in, in the world.
const ROOM: usize = 0x58;
static mut HOUR_NOW: f32 = 0.0;
/// The region that the room has its weather from.
static mut ROOM_REGION: usize = 0;

/// Stands for `Calendar::GetHour`.
unsafe extern "win64" fn hour_now() -> f32 {
    // SAFETY: the test sets it while it holds the lock of the game, which calls this from the same thread.
    unsafe { HOUR_NOW }
}

/// Stands for `TESObjectCELL::GetSkyRegion`.
unsafe extern "win64" fn room_region() -> usize {
    // SAFETY: as above.
    unsafe { ROOM_REGION }
}

impl Original {
    fn new(game: &mut Game) -> Self {
        const SAVES: usize = 0x145a73360;
        const WORLD: usize = 0x145aa4288;
        const REGIONS: usize = 0x1458d3300;
        const PLUGINS: usize = 0x1458cf080;
        // The game keeps the addresses of all but the sky, so these stay.
        let [world, regions, saves, plugins] = [(); 4].map(|()| Box::leak(Memory::new()));
        // SAFETY: the signatures of both functions, and places for addresses of objects that stay. What does nothing gets textures for a lens, ends effects and sounds that are not there, and asks for spells of the player.
        unsafe {
            for (place, object) in [(SAVES, &*saves), (WORLD, &*world), (REGIONS, &*regions), (PLUGINS, &*plugins)] {
                game.global::<usize>(place).write(object.address());
            }
            game.replace(0x140d1dae0, hour_now as *const c_void);
            game.replace(0x1403b5240, room_region as *const c_void);
            for address in [0x140127a00, 0x140129a20, 0x140655620, 0x140655be0, 0x140c6b9b0] {
                game.replace(address, nothing as *const c_void);
            }
        }
        let mut original = Self { sky: Memory::new(), world, regions };
        // As its constructor has it.
        original.sky.set(WIND, [0.0_f32, 1.0, 0.2]);
        original.sky.set(PROGRESS, 1.0_f32);
        original
    }

    fn go_on(&mut self, game: &Game, hour: f32) {
        self.sky.set(HOUR, hour);
        // SAFETY: the signatures of `UpdateWeather` and `UpdateWind`.
        unsafe {
            for address in [0x14064e530, 0x140650190] {
                game.function::<unsafe extern "win64" fn(*mut Memory)>(address)(&raw mut *self.sky);
            }
        }
    }

    fn links(&self, records: &Records) -> [Option<FormId>; 5] {
        [WEATHER, BEFORE, USUAL, FORCED, REGION].map(|field| match self.sky.get(field) {
            0 => None,
            address => Some(records.id(address).expect("a form of the test")),
        })
    }
}

fn links(course: &Course) -> [Option<FormId>; 5] {
    let of = |link: Option<Link<Weather>>| link.map(|link| link.id);
    let Course { weather, before, usual, forced, region, .. } = *course;
    [of(weather), of(before), of(usual), of(forced), region.map(|region| region.id)]
}

/// One of some forms.
fn one_of(ids: &[FormId], random: &mut Random) -> FormId {
    ids[random.below(ids.len() as u32) as usize]
}

/// Follows the weather for so many weeks, while the player travels, sleeps, and runs scripts. Says how often another
/// weather came.
fn follow(game: &mut Game, records: &Records, seed: u32, weeks: f32) -> usize {
    const HOURS_IN_WEEK: f32 = 24.0 * 7.0;
    // What happens, which is not what the game rolls.
    let mut plan = Random::new(seed ^ 0x5eed);
    let forms = &records.forms;
    let (pace, wind_settings): (Pace, WindSettings) = (game.settings(0), game.settings(0));
    let weathers = Records::ids(forms.weathers.iter());
    let regions: Vec<_> = Records::ids(forms.regions.iter());
    let climates = Records::ids(forms.climates.iter());
    let mut original = Original::new(game);
    let (mut course, mut wind) = (Course { progress: 1.0, ..Course::default() }, Wind::default());
    let climate = one_of(&climates, &mut plan);
    course.climate = Some(Link::new(climate));
    original.sky.set(CLIMATE, records.address(climate));

    let mut dice = game.random(seed);
    let (mut hour, mut time, mut count) = (plan.between(0.0, 24.0), 0.0, 0);
    while time < weeks * HOURS_IN_WEEK {
        let step = if plan.below(40) == 0 { plan.between(1.0, 12.0) } else { plan.between(0.0, 0.4) };
        time += step;
        hour = (hour + step) % 24.0;
        // SAFETY: nothing else uses them, as the game is locked.
        unsafe { (&raw mut HOUR_NOW).write(hour) };
        let mut is_outside = course.room_region.is_none() && original.sky.get::<u32>(MODE) != SEEN;
        // Scripts often change their mind.
        let event = if course.before.is_some() && plan.below(5) == 0 { 2 } else { plan.below(60) };
        match event {
            0 => {
                let region = (plan.below(4) != 0).then(|| one_of(&regions, &mut plan));
                course.outside_region = region.map(Link::new);
                original.regions.set(OUTSIDE_REGION, region.map_or(0, |region| records.address(region)));
            }
            1 => {
                is_outside = plan.below(2) == 0;
                let region = (!is_outside && plan.below(2) == 0).then(|| one_of(&regions, &mut plan));
                course.room_region = region.map(Link::<Region>::new);
                original.world.set(ROOM, if is_outside { 0 } else { original.world.address() });
                // SAFETY: as above.
                unsafe { (&raw mut ROOM_REGION).write(region.map_or(0, |region| records.address(region))) };
            }
            2 => {
                let weather = one_of(&weathers, &mut plan);
                let [is_forced, hurries] = [(); 2].map(|()| plan.below(2) == 0);
                course.change_to(Link::new(weather), is_forced, hurries, hour);
                // SAFETY: the signature of `SetWeatherExternal`.
                unsafe {
                    let set: unsafe extern "win64" fn(*mut Memory, usize, bool, bool) = game.function(0x140651a60);
                    set(&raw mut *original.sky, records.address(weather), is_forced, hurries);
                }
            }
            3 => {
                let (weather, is_forced) = (one_of(&weathers, &mut plan), plan.below(2) == 0);
                course.set(Link::new(weather), is_forced, hour);
                // SAFETY: the signature of `ForceWeather`.
                unsafe {
                    let set: unsafe extern "win64" fn(*mut Memory, usize, bool) = game.function(0x140651be0);
                    set(&raw mut *original.sky, records.address(weather), is_forced);
                }
            }
            4 => {
                course.release();
                // SAFETY: the signature of `ReleaseWeatherOverride`.
                unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x140651c80)(&raw mut *original.sky) };
            }
            5 => {
                course.change_at_once();
                original.sky.set(FLAGS, original.sky.get::<u32>(FLAGS) | AT_ONCE);
            }
            _ => {}
        }
        original.sky.set(MODE, if is_outside { OUTSIDE } else { SEEN });
        let value = |global: Link<Global>| Some(forms.get(global)?.data.value);
        let around = Surroundings { forms, value: &value, hour, is_outside, pace: &pace };
        course.go_on(&around, &mut dice);
        if is_outside {
            wind.go_on(&course, forms, &mut dice);
        }
        original.go_on(game, hour);

        let context = || format!("seed {seed}, after {time} hours at {hour}: {course:?}");
        assert_eq!(links(&course), original.links(records), "{}", context());
        let numbers = [course.progress, course.began, course.hurried_from.unwrap_or(0.0)];
        let theirs = [PROGRESS, BEGAN, HURRIED_FROM].map(|field| original.sky.get::<f32>(field));
        assert_eq!(numbers.map(f32::to_bits), theirs.map(f32::to_bits), "{numbers:?} {theirs:?} {}", context());
        let flags: u32 = original.sky.get(FLAGS);
        assert_eq!(course.is_new, flags & IS_NEW != 0, "{}", context());
        assert_eq!(course.hurried_from.is_some(), flags & HURRIES != 0, "{}", context());
        let of_region: usize = original.regions.get(OUTSIDE_REGION);
        assert_eq!(course.outside_region.map_or(0, |region| records.address(region.id)), of_region, "{}", context());
        // SAFETY: the signatures of `GetVisibilityMult` and `FindWeatherOfType`.
        let (visibility, found) = unsafe {
            let visibility: unsafe extern "win64" fn(*const Memory) -> f32 = game.function(0x14064ca90);
            let find: unsafe extern "win64" fn(*const Memory, u32) -> usize = game.function(0x140653760);
            (visibility(&raw const *original.sky), [0, 1, 2, 3].map(|kind| find(&raw const *original.sky, kind)))
        };
        let ours = if is_outside { course.visibility(forms) } else { 1.0 };
        assert!((ours - visibility).abs() < 1e-6, "{ours} {visibility} {}", context());
        let kinds = [Kind::Pleasant, Kind::Cloudy, Kind::Rainy, Kind::Snow];
        let ours = kinds.map(|kind| course.find(kind, &around).map_or(0, |weather| records.address(weather.id)));
        assert_eq!(ours, found, "{}", context());
        compare_wind(game, &wind, &original, &wind_settings);
        // SAFETY: the signature of `BSRandom::Float0To1`.
        let next = unsafe { game.function::<unsafe extern "win64" fn() -> f32>(0x141b12ec0)() };
        assert_eq!(dice.unit(), next, "another number of random numbers, {}", context());
        count += usize::from(course.is_new);
        // `Sky::Update` does this at its end.
        original.sky.set(FLAGS, flags & !IS_NEW);
    }
    count
}

fn compare_wind(game: &Game, wind: &Wind, original: &Original, settings: &WindSettings) {
    let [speed, angle, turbulence] = original.sky.get::<[f32; 3]>(WIND);
    let is_close = |ours: f32, theirs: f32| (ours - theirs).abs() <= 1e-6 * theirs.abs().max(1.0);
    let ours = [wind.speed, wind.angle, wind.turbulence];
    assert!(
        ours.into_iter().zip([speed, angle, turbulence]).all(|(ours, theirs)| is_close(ours, theirs)),
        "{wind:?} {speed} {angle} {turbulence}"
    );
    // The direction, the frequency, and the speeds.
    let mut theirs = Memory::new();
    // SAFETY: the signature of `GetWindUpdateData`.
    unsafe {
        let get: unsafe extern "win64" fn(*const Memory, *mut Memory) = game.function(0x14064c9c0);
        get(&raw const *original.sky, &raw mut *theirs);
    }
    let gusts = wind.gusts(settings);
    let Vec2 { x, y } = wind.direction();
    let ours = [x, y, gusts.weakest, gusts.strongest, gusts.frequency];
    let theirs: [f32; 5] = theirs.get(0);
    assert!(ours.into_iter().zip(theirs).all(|(ours, theirs)| is_close(ours, theirs)), "{ours:?} {theirs:?}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_weathers_follow_each_other() {
    const WEEKS: f32 = 3.0;
    let mut game = game();
    let records = Records::new(&mut game);
    let count: usize = (1..=40).map(|seed| follow(&mut game, &records, seed, WEEKS)).sum();
    assert!(count > 2000, "the weather changed only {count} times");
}
