//! Random moments with the owner's weathers, in the middle of a change, in the light of a flash, and at night.

use std::{collections::BTreeMap, ffi::c_void};

use f4_core::random::Random;
use f4_forms::{
    form::FormId,
    weather::{SkyColor, Weather},
};
use f4_oracle::{
    game::{self, Game, game},
    shading::{Memory, nothing},
};
use f4_scene::sky::{AuroraSettings, Change, Drift, FlashSettings, MoonKind, MoonSettings, ObjectSettings, Phase, Sky};
use glam::{Vec3, Vec4};

use super::{COLORS, compare_light, records::Records, seen};

/// All colors of the sky, in the order of their numbers.
const ALL_COLORS: [SkyColor; SkyColor::COUNT] = [
    SkyColor::SkyUpper,
    SkyColor::FogNear,
    SkyColor::Unused,
    SkyColor::Ambient,
    SkyColor::Sunlight,
    SkyColor::Sun,
    SkyColor::Stars,
    SkyColor::SkyLower,
    SkyColor::Horizon,
    SkyColor::EffectLighting,
    SkyColor::CloudsFarAway,
    SkyColor::CloudsFarAwayAmbient,
    SkyColor::FogFar,
    SkyColor::SkyStatics,
    SkyColor::WaterFactor,
    SkyColor::SunGlare,
    SkyColor::MoonGlare,
    SkyColor::HighFogNear,
    SkyColor::HighFogFar,
];
const COLORS_OF_FOG: [SkyColor; 4] = [SkyColor::FogNear, SkyColor::FogFar, SkyColor::HighFogNear, SkyColor::HighFogFar];

/// Fields of the game's `Sky`.
const CLIMATE: usize = 0x40;
const WEATHER: usize = 0x48;
const BEFORE: usize = 0x50;
const HOUR: usize = 0x358;
const PROGRESS: usize = 0x360;
const MODE: usize = 0x36c;
const FLASH: usize = 0x378;
const FLAGS: usize = 0x394;
const AURORA_TIMES: usize = 0x410;
/// The times of the climate are new.
const NEW_TIMES: u32 = 0x7e00;
/// Where the game has the address of the world.
const WORLD: usize = 0x145aa4288;

static mut ALPHA: f32 = 0.0;

/// Stands for the functions that make a model more or less clear.
unsafe extern "win64" fn set_alpha(_: usize, alpha: f32) {
    // SAFETY: the test reads it while it holds the lock of the game, which calls this from the same thread.
    unsafe { ALPHA = alpha };
}

/// The game's sky at the same moment.
fn original_sky(
    records: &Records,
    [weather, before, climate]: [Option<FormId>; 3],
    sky: &Sky<'_>,
    flash: f32,
) -> Box<Memory> {
    const OUTSIDE: u32 = 3;
    let mut object = Memory::new();
    for (field, form) in [(CLIMATE, climate), (WEATHER, weather), (BEFORE, before)] {
        object.set(field, form.map_or(0, |id| records.address(id)));
    }
    object.set(HOUR, sky.hour);
    object.set(PROGRESS, sky.change.map_or(1.0, |change| change.progress));
    object.set(FLASH, flash);
    object.set(MODE, OUTSIDE);
    object.set(FLAGS, NEW_TIMES);
    object
}

/// A list of 22 numbers that say how the picture looks, and the textures for its colors with their parts.
fn original_look(game: &Game, sky: &mut Memory) -> ([f32; 22], BTreeMap<String, f32>) {
    const LOOK: usize = 0x1459d96b0;
    const TABLES: usize = 0x1459d9710;
    const PARTS: usize = 0x1459d9730;
    /// Where the text of a `BSFixedString` is.
    const TEXT: usize = 0x18;
    // SAFETY: the signature of `UpdateHDRValues`, and the types of what it writes.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x140651d00)(sky);
        let names = game.global::<[usize; 4]>(TABLES).read();
        let parts = game.global::<[f32; 4]>(PARTS).read();
        let mut tables = BTreeMap::new();
        for (name, part) in names.into_iter().zip(parts).filter(|(_, part)| *part > 0.0) {
            let name = if name == 0 { String::new() } else { game::text((name + TEXT) as *const u8).to_lowercase() };
            *tables.entry(name).or_insert(0.0) += part;
        }
        (game.global::<[f32; 22]>(LOOK).read(), tables)
    }
}

fn compare_look(game: &Game, records: &Records, sky: &Sky<'_>, original: &mut Memory) {
    let (numbers, tables) = original_look(game, original);
    let look = sky.image_space(&records.forms).unwrap();
    let (light, focus) = (&look.light, &look.focus);
    let ours = [
        &[light.adapt_speed, light.toe, light.bloom_threshold, light.bloom_scale][..],
        &light.exposure,
        &[light.sunlight_scale, light.sky_scale, light.average, look.saturation, look.brightness, look.contrast],
        &look.tint,
        &[focus.strength, focus.distance, focus.range, focus.mode, focus.vignette_radius, focus.vignette_strength],
    ]
    .concat();
    for (place, (ours, theirs)) in ours.iter().zip(numbers).enumerate() {
        assert!((ours - theirs).abs() <= theirs.abs().max(1.0) * 1e-5, "{place}: {ours} {theirs} {sky:?}");
    }
    let mut ours = BTreeMap::new();
    for (path, part) in sky.color_tables(&records.forms) {
        // The game puts the folder in front.
        let path = path.map_or(String::new(), |path| format!("textures\\{}", path.to_lowercase()));
        *ours.entry(path).or_insert(0.0) += part;
    }
    let same = ours.len() == tables.len()
        && ours.iter().zip(&tables).all(|(ours, theirs)| ours.0 == theirs.0 && (ours.1 - theirs.1).abs() < 1e-5);
    assert!(same, "{ours:?} {tables:?}");
}

fn compare_rays(game: &Game, records: &Records, sky: &Sky<'_>, original: &mut Memory) {
    let [mut air, mut picture] = [(); 2].map(|()| Memory::new());
    // SAFETY: the signature of `GetGodraysSettings`.
    unsafe {
        let get: unsafe extern "win64" fn(*mut Memory, *mut Memory, *mut Memory) = game.function(0x14064cb40);
        get(original, &raw mut *air, &raw mut *picture);
    }
    let rays = sky.rays(&records.forms);
    let ours = [rays.air, rays.forward, rays.back, Vec3::new(rays.forward_phase, rays.back_phase, rays.intensity)];
    let [forward_phase, back_phase] = air.get::<[f32; 2]>(0x24);
    let theirs = air.get::<[Vec3; 3]>(0);
    let theirs = [theirs[0], theirs[1], theirs[2], Vec3::new(forward_phase, back_phase, picture.get(0))];
    assert!(ours.iter().zip(theirs).all(|(ours, theirs)| ours.abs_diff_eq(theirs, 1e-4)), "{ours:?} {theirs:?}");
}

/// How strong lights in the sky are, and whether an object there is seen.
fn compare_objects(game: &Game, records: &Records, sky: &Sky<'_>, original: &mut Memory, random: &mut Random) {
    const PLAYER: usize = 0x145aa4388;
    const PLACE: usize = 0xd0;
    const BASE: usize = 0xe0;
    const ROOT: usize = 0x8;
    const MODEL: usize = 0x18;
    /// The functions of an object that hide it and that give its model.
    const FUNCTIONS: usize = 0x470 / 8;
    extern "win64" fn itself(object: usize) -> usize {
        object
    }
    let mut functions = [nothing as *const c_void; FUNCTIONS];
    functions[0x460 / 8] = itself as *const c_void;
    let [mut node, player] = [(); 2].map(|()| Memory::new());
    node.set(0, functions.as_ptr());
    original.set(ROOT, node.address());
    original.set(MODEL, node.address());
    let (times, objects): (AuroraSettings, ObjectSettings) = (game.settings(0), game.settings(0));
    original.set(AURORA_TIMES, [times.appears, times.is_there, times.vanishes, times.is_gone]);
    // SAFETY: the signature of `UpdateAurora`.
    let lights = unsafe {
        ALPHA = 0.0;
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x140650bf0)(original);
        ALPHA
    };
    let ours = sky.aurora(&times).map_or(0.0, |aurora| aurora.alpha);
    assert!((ours - lights).abs() < 1e-5, "{ours} {lights} {sky:?}");

    let all: Vec<_> = [Some(sky.weather), sky.change.map(|change| change.from)].into_iter().flatten().collect();
    let all: Vec<_> = all.iter().flat_map(|weather: &&Weather| weather.sky_objects.iter().flatten()).copied().collect();
    if all.is_empty() {
        return;
    }
    let object = all[random.below(all.len() as u32) as usize];
    let distance = random.between(0.0, 25_000.0);
    node.set(BASE, records.address_of_numbered(object.id));
    node.set(PLACE, [distance * 0.6, distance * 0.8]);
    let mut state = [node.address(), 0];
    // SAFETY: a place for the address of the player, who stays until this is over, and the signature of
    // `UpdateSkyStaticReference`. It finds the object by its number, which is the first thing in its state.
    unsafe {
        ALPHA = f32::NAN;
        game.global::<usize>(PLAYER).write(player.address());
        OBJECT = node.address();
        let update: unsafe extern "win64" fn(*mut Memory, *mut [usize; 2]) -> bool = game.function(0x140655f60);
        assert!(update(original, &raw mut state));
        game.global::<usize>(PLAYER).write(0);
        OBJECT = 0;
    }
    drop(player);
    // SAFETY: as above.
    let theirs = unsafe { ALPHA };
    let ours = sky.object_alpha(object, distance, &objects);
    assert!((ours - theirs).abs() < 1e-4, "{ours} {theirs} at {distance}, {sky:?}");
}

/// The only reference that there is, if there is one.
static mut OBJECT: usize = 0;

/// Stands for the function that finds a reference by its handle. The sky also looks for rooms with it.
unsafe extern "win64" fn find_object(_: *const u32, found: *mut usize) -> bool {
    /// Where an object counts how often it is used.
    const USES: usize = 0x28;
    // SAFETY: the test has set it, and gives it back with another use.
    unsafe {
        *found = OBJECT;
        if OBJECT != 0 {
            *((OBJECT + USES) as *mut u32) += 2;
        }
        OBJECT != 0
    }
}

/// The moons of the game with what they need.
struct Moons {
    moons: [Box<Memory>; 2],
    parts: Vec<Box<Memory>>,
    _functions: Box<[*const c_void; 0x60]>,
}

/// Where a moon has its nodes, its two meshes, and the names of its textures.
const NODES: [usize; 4] = [0x8, 0x10, 0x18, 0x20];
const MESHES: usize = 0x28;
const TEXTURES: usize = 0x38;

impl Moons {
    fn new(game: &Game, settings: &MoonSettings) -> Self {
        const SEEN: u64 = 0x20;
        const NODE_FLAGS: usize = 0x108;
        const PROPERTY: usize = 0x138;
        let functions = Box::new([nothing as *const c_void; 0x60]);
        let mut parts = Vec::new();
        let &MoonSettings { masser_start, masser_end, masser_size, secunda_start, secunda_end, secunda_size } =
            settings;
        let kinds = [
            (c"Masser", [masser_start, masser_end], masser_size),
            (c"Secunda", [secunda_start, secunda_end], secunda_size),
        ];
        let moons = kinds.map(|(name, [start, end], size)| {
            let mut moon = Memory::new();
            // SAFETY: the signature of the constructor of `Moon`, whose other numbers nothing uses, and that of
            // `BSSkyShaderProperty`.
            unsafe {
                type New = unsafe extern "win64" fn(*mut Memory, *const i8, f32, f32, f32, f32, f32, i32) -> usize;
                game.function::<New>(0x140646f20)(&raw mut *moon, name.as_ptr(), start, end, 0.5, 0.3, 50.0, size);
                let mut add = |field: usize| {
                    let [mut node, mut property] = [(); 2].map(|()| Memory::new());
                    game.function::<unsafe extern "win64" fn(*mut Memory)>(0x14287c260)(&raw mut *property);
                    node.set(0, functions.as_ptr());
                    node.set(NODE_FLAGS, SEEN);
                    node.set(PROPERTY, property.address());
                    moon.set(field, node.address());
                    parts.extend([node, property]);
                };
                NODES.into_iter().chain([MESHES, MESHES + 8]).for_each(&mut add);
            }
            moon
        });
        Self { moons, parts, _functions: functions }
    }

    fn compare(
        &mut self,
        game: &Game,
        sky: &Sky<'_>,
        original: &mut Memory,
        (days, visible_stars): (u32, f32),
        settings: &MoonSettings,
    ) {
        const STARS: usize = 0x78;
        const ALPHA_OF_STARS: usize = 0x18;
        const PHASE: usize = 0x1459db8f8;
        const PLACE: usize = 0x60;
        const COLOR: usize = 0x70;
        /// How many parts a moon has before it, and which of these are the properties of its meshes.
        const PARTS: usize = 12;
        const PROPERTIES: [usize; 2] = [9, 11];
        // The shadow of a moon is as strong as the stars that it hides.
        let mut stars = Memory::new();
        stars.set(ALPHA_OF_STARS, visible_stars);
        original.set(STARS, stars.address());
        // SAFETY: the signature of `Moon::UpdatePhase`, and the number that it changes.
        let phase = unsafe {
            seen::set_days(days);
            game.function::<unsafe extern "win64" fn(*mut Memory) -> bool>(0x140646eb0)(original);
            game.global::<u32>(PHASE).read() as usize
        };
        // It never changes without a length.
        let has_phases = sky.climate.moons & 0x3f != 0;
        assert!(!has_phases || sky.phase(days) == Phase::ALL[phase], "{days} days: {phase}");
        let ours = sky.moons(days, settings);
        for (place, kind) in [MoonKind::Masser, MoonKind::Secunda].into_iter().enumerate() {
            for property in PROPERTIES {
                self.parts[place * PARTS + property].set(COLOR, Vec4::ZERO);
            }
            // SAFETY: the signature of `Moon::Update`.
            unsafe {
                let update: unsafe extern "win64" fn(*mut Memory, *mut Memory, f32) = game.function(0x140647ce0);
                update(&raw mut *self.moons[place], original, 0.0);
            }
            let theirs = PROPERTIES.map(|property| self.parts[place * PARTS + property].get::<Vec4>(COLOR));
            let at: Vec3 = self.parts[place * PARTS].get(PLACE);
            if at.is_finite() {
                assert!(sky.moon_place().abs_diff_eq(at, 0.02), "{} {at}", sky.moon_place());
            }
            let has_moon = sky.climate.moons >> (7 - place) & 1 != 0;
            let ours = ours.iter().find(|moon| moon.kind == kind);
            let is_same = match ours {
                // What does not hide anything gets no color.
                Some(moon) => {
                    moon.color.abs_diff_eq(theirs[0], 1e-4)
                        && (moon.shadow.abs_diff_eq(theirs[1], 1e-4) || moon.shadow.w == 0.0)
                }
                None => !has_moon || theirs[0].w <= 0.0,
            };
            assert!(is_same, "{ours:?} {theirs:?}");
            if let Some(moon) = ours.filter(|_| has_phases) {
                let name: usize = self.moons[place].get(TEXTURES + phase * 0x10);
                // SAFETY: the address of a text.
                let name = unsafe { game::text(name as *const u8) };
                assert_eq!(
                    format!("Data/Textures/{}", moon.kind.texture(moon.phase).replace('\\', "/")),
                    name
                );
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn changes_of_the_weather_look_the_same() {
    const MOMENTS: u32 = 6_000;
    let mut game = game();
    let records = Records::new(&mut game);
    let world = &*Box::leak(Memory::new());
    // SAFETY: a place for an address, and the signatures of what the functions stand for. What does nothing gets and forgets
    // textures of a lens, and asks for a model.
    unsafe {
        game.global::<usize>(WORLD).write(world.address());
        game.replace(0x14000ac90, find_object as *const c_void);
        for address in [0x1427cb7e0, 0x14281a880] {
            game.replace(address, set_alpha as *const c_void);
        }
        for address in [0x140127a00, 0x140129a20, 0x141c8de20] {
            game.replace(address, nothing as *const c_void);
        }
    }
    let forms = &records.forms;
    let weathers = Records::ids(forms.weathers.iter());
    let climates = Records::ids(forms.climates.iter());
    let flashes: FlashSettings = game.settings(0);
    // The usual moons are only there in the middle of the night. One of these already is when stars appear.
    let moon_settings = MoonSettings { masser_start: 0.0, masser_end: 1.5, ..game.settings(0) };
    let mut moons = Moons::new(&game, &moon_settings);
    let mut random = Random::new(21);
    for _ in 0..MOMENTS {
        let mut one_of = |ids: &[FormId]| ids[random.below(ids.len() as u32) as usize];
        let (weather, from, climate) = (one_of(&weathers), one_of(&weathers), one_of(&climates));
        let from = (random.below(4) != 0).then_some(from);
        let flash = if random.below(3) == 0 { random.between(0.0, 1.0) } else { 0.0 };
        let get = |id| &forms.weathers.get(id).unwrap().data;
        let progress = random.between(0.0, 1.0);
        // Steps that some of the edges of twilights are on, and others.
        let hour = if random.below(2) == 0 { random.below(24 * 12) as f32 / 12.0 } else { random.between(0.0, 24.0) };
        let sky = Sky {
            change: from.map(|from| Change { from: get(from), progress }),
            flash: flashes.flash(flash),
            ..Sky::new(get(weather), &forms.climates.get(climate).unwrap().data, hour)
        };
        let (days, seconds) = (random.below(1000), random.between(0.0, 1000.0));
        let original = || original_sky(&records, [Some(weather), from, Some(climate)], &sky, flash);

        compare_light(&mut game, &sky, &mut original());
        let mut object = original();
        let mut drift = Drift::default();
        drift.go_on(&sky, seconds);
        let visible_stars = seen::compare(&mut game, &sky, &mut object, days, seconds, &drift);
        let colors: [Vec3; SkyColor::COUNT] = object.get(COLORS);
        for (which, theirs) in ALL_COLORS.into_iter().zip(colors) {
            // Those of fog have a factor, and are compared with the fog.
            let ours = sky.color(which);
            assert!(
                COLORS_OF_FOG.contains(&which) || ours.abs_diff_eq(theirs, 1e-4),
                "{which:?}: {ours} {theirs} {sky:?}"
            );
        }
        compare_look(&game, &records, &sky, &mut object);
        compare_rays(&game, &records, &sky, &mut object);
        compare_objects(&game, &records, &sky, &mut object, &mut random);
        moons.compare(&game, &sky, &mut object, (days, visible_stars), &moon_settings);
    }
}
