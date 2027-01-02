//! Banks of clouds and other models of the sky: how solid they are, and which ones there are.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_core::random::Random;
use f4_forms::{Link, form::FormId, weather::Weather};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_scene::sky::{Change, FlashSettings, ObjectSettings, Sky, SkyModels};
use f4_world::{Reference, ReferenceKey, References};
use glam::{Vec2, Vec3};

use crate::{FLAGS, Functions, STATIC, THINGS, TYPE, functions, moment, prepare, records::Records, thing};

/// Where something in the world is.
const PLACE: usize = 0xd0;
/// The list of models in the game's sky, and how many there are.
const MODELS: usize = 0x468;
const COUNT: usize = 0x478;
/// The bit of the sky that says that both weathers are those of the last frame.
const SAME_WEATHERS: u32 = 1 << 22;
/// Bits of a model: whether it is in the weather now, and in the one before.
const IS_IN: [u8; 2] = [1, 2];

/// What the game did with a model.
#[derive(Clone, Copy, Debug, Default)]
struct Treated {
    /// How solid it made it, if it did.
    alpha: Option<f32>,
    is_hidden: Option<bool>,
}

thread_local! {
    static TREATED: RefCell<HashMap<usize, Treated>> = RefCell::default();
}

/// Stands for `BSShaderUtil::SetMaterialAlpha`.
extern "win64" fn set_alpha(model: usize, alpha: f32, _: bool) {
    TREATED.with_borrow_mut(|treated| treated.entry(model).or_default().alpha = Some(alpha));
}

/// Stands for `NiAVObject::SetAppCulled`.
extern "win64" fn hide(model: usize, is_hidden: bool) {
    TREATED.with_borrow_mut(|treated| treated.entry(model).or_default().is_hidden = Some(is_hidden));
}

/// A model of the sky in both.
struct Cloud {
    number: u32,
    key: ReferenceKey,
    object: FormId,
    position: Vec3,
    original: Box<Memory>,
}

impl Cloud {
    fn new(number: u32, records: &Records, object: FormId, functions: &Functions, random: &mut Random) -> Self {
        let position = Vec3::from_array([(); 3].map(|()| random.between(-30_000.0, 30_000.0)));
        let mut original = thing(records.address_of_numbered(object), functions);
        original.set(PLACE, position);
        // The key is that of a world in which the reference has the same number.
        let mut references = References::default();
        let keys: Vec<_> =
            (1..=number).map(|number| references.add(Reference::object(FormId(number))).unwrap()).collect();
        Self { number, key: keys[keys.len() - 1], object, position, original }
    }

    /// What the game did with it, since somebody asked the last time.
    fn treated(&self) -> Treated {
        TREATED.with_borrow_mut(|treated| treated.remove(&self.original.address()).unwrap_or_default())
    }
}

/// Compares how solid a model is now.
fn compare(cloud: &Cloud, ours: f32, is_seen: bool, same_weathers: bool) {
    let theirs = cloud.treated();
    assert_eq!(theirs.is_hidden, Some(!is_seen), "{ours} {theirs:?}");
    match theirs.alpha {
        // Equal, and not close to each other. Only the sign of 0 may differ.
        Some(alpha) => assert!(ours == alpha, "{ours} {alpha}"),
        // The game leaves it as it is in the middle of a change, if it is wholly there or not at all.
        None => assert!(same_weathers && (ours <= 0.0 || ours >= 1.0), "{ours} {theirs:?}"),
    }
}

fn compare_all(
    clouds: &[Cloud],
    models: &SkyModels,
    sky: &Sky<'_>,
    (player, settings): (Vec2, &ObjectSettings),
    same_weathers: bool,
) -> usize {
    let seen: HashMap<_, _> = models.seen(sky, player, settings).collect();
    for cloud in clouds {
        let distance = Vec2::new(cloud.position.x, cloud.position.y).distance(player);
        let alpha = sky.object_alpha(Link::new(cloud.object), distance, settings);
        let of_list = seen.get(&cloud.key).copied();
        assert!(of_list.is_none_or(|seen| seen == alpha), "{of_list:?} {alpha}");
        compare(cloud, alpha, of_list.is_some(), same_weathers);
    }
    assert!(seen.keys().all(|key| clouds.iter().any(|cloud| cloud.key == *key)));
    seen.len()
}

/// The functions of the game's sky for its models.
struct Original {
    add: unsafe extern "win64" fn(*mut Memory, *const u32),
    remove: unsafe extern "win64" fn(*mut Memory, *const u32),
    update: unsafe extern "win64" fn(*mut Memory),
}

impl Original {
    fn new(game: &Game) -> Self {
        // SAFETY: the signatures of `AddSkyStaticReference`, `RemoveSkyStaticReference` and `UpdateSkyStaticReferences`.
        unsafe {
            Self {
                add: game.function(0x140655d40),
                remove: game.function(0x140655e10),
                update: game.function(0x140655ec0),
            }
        }
    }

    /// The numbers of the models in the game's list, and their bits.
    fn list(sky: &Memory) -> Vec<*mut (u32, u8)> {
        let (list, count) = (sky.get::<*mut (u32, u8)>(MODELS), sky.get::<u32>(COUNT));
        (0..count as usize).map(|place| list.wrapping_add(place)).collect()
    }
}

/// Lets the game say that these objects belong to the sky, as it does when it has read all weathers.
fn mark(game: &Game, address: usize, functions: &Functions) {
    // SAFETY: a stand-in for a form, which has its type there, and the signature of `SetIsSkyObject`.
    unsafe {
        (address as *mut *const Functions).write(functions);
        ((address + TYPE) as *mut u8).write(STATIC);
        game.function::<unsafe extern "win64" fn(usize, bool)>(0x1403468d0)(address, true);
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn clouds_are_as_solid() {
    const MOMENTS: u32 = 4_000;
    const PLAYER: usize = 0x145aa4388;
    const HIDE: usize = 0x168 / 8;
    let mut game = game();
    let records = Records::new(&mut game);
    prepare(&mut game);
    // SAFETY: the signature of `SetMaterialAlpha`.
    unsafe { game.replace(0x14281a880, set_alpha as *const c_void) };
    let mut functions = functions();
    functions[HIDE] = hide as *const c_void;
    let (flashes, settings): (FlashSettings, ObjectSettings) = (game.settings(0), game.settings(0));
    let (mut player, original) = (Memory::new(), Original::new(&game));
    // SAFETY: a place for an address. The player stays until the test is over.
    unsafe { game.global::<usize>(PLAYER).write(player.address()) };
    let mut random = Random::new(5);
    let mut counts = [0; 3];
    for _ in 0..MOMENTS {
        let (sky, mut theirs) = moment(&records, &flashes, &mut random);
        let of_weathers: Vec<_> =
            [Some(sky.weather), sky.change.map(|change| change.from)].into_iter().flatten().collect();
        let listed: Vec<_> = of_weathers.iter().flat_map(|weather| weather.sky_objects.iter().flatten()).collect();
        // Some of the owner's weathers have none.
        let any: Vec<_> =
            records.forms.weathers.iter().flat_map(|weather| weather.data.sky_objects.iter().flatten()).collect();
        let mut models = SkyModels::new(&records.forms);
        let mut clouds: Vec<Cloud> = Vec::new();
        for number in 1..=1 + random.below(6) {
            let objects = if listed.is_empty() || random.below(4) == 0 { &any } else { &listed };
            let object = objects[random.below(objects.len() as u32) as usize].id;
            mark(&game, records.address_of_numbered(object), &functions);
            clouds.push(Cloud::new(number, &records, object, &functions, &mut random));
        }
        let at = Vec2::new(random.between(-10_000.0, 10_000.0), random.between(-10_000.0, 10_000.0));
        player.set(PLACE, at);
        THINGS.set(clouds.iter().map(|cloud| (cloud.number, cloud.original.address())).collect());

        // What comes gets its looks at once, and what the sky knows about the last frame does not count.
        let same_weathers = random.below(2) == 0;
        theirs.set(FLAGS, if same_weathers { SAME_WEATHERS } else { 0 });
        for cloud in &clouds {
            models.add(cloud.key, Link::new(cloud.object), cloud.position);
            // SAFETY: the game's sky has all that it reads.
            unsafe { (original.add)(&raw mut *theirs, &cloud.number) };
        }
        assert_eq!(theirs.get::<u32>(FLAGS) & SAME_WEATHERS != 0, same_weathers);
        counts[0] += compare_all(&clouds, &models, &sky, (at, &settings), false);

        // One goes, and another one is not in the world any more.
        if clouds.len() > 2 {
            let gone = clouds.remove(random.below(clouds.len() as u32) as usize);
            models.remove(gone.key);
            // SAFETY: as above.
            unsafe { (original.remove)(&raw mut *theirs, &gone.number) };
            let gone = clouds.remove(random.below(clouds.len() as u32) as usize);
            models.remove(gone.key);
            THINGS.with_borrow_mut(|things| things.remove(&gone.number));
        }
        // The change goes on, and the player moves.
        let progress = random.between(0.0, 1.0);
        let sky = Sky { change: sky.change.map(|change| Change { progress, ..change }), ..sky };
        theirs.set(0x360, sky.change.map_or(1.0, |change| change.progress));
        let at = at + Vec2::new(random.between(-3_000.0, 3_000.0), 0.0);
        player.set(PLACE, at);
        // SAFETY: as above.
        unsafe { (original.update)(&raw mut *theirs) };
        counts[1] += compare_all(&clouds, &models, &sky, (at, &settings), same_weathers);
        // SAFETY: the list has so many models.
        let mut left: Vec<_> = Original::list(&theirs).into_iter().map(|model| unsafe { (*model).0 }).collect();
        left.sort_unstable();
        assert_eq!(left, clouds.iter().map(|cloud| cloud.number).collect::<Vec<_>>());

        // In the middle of a change, the game goes by what it noted before.
        theirs.set(FLAGS, SAME_WEATHERS);
        for model in Original::list(&theirs) {
            // SAFETY: as above.
            let (number, bits) = unsafe {
                (*model).1 = random.below(4) as u8;
                *model
            };
            let cloud = clouds.iter().find(|cloud| cloud.number == number).unwrap();
            let weather = |bit| {
                let mut weather = Weather::default();
                weather.sky_objects = (bits & bit != 0).then(|| Some(Link::new(cloud.object))).into_iter().collect();
                weather
            };
            let [now, before] = IS_IN.map(weather);
            let sky = Sky { weather: &now, change: sky.change.map(|change| Change { from: &before, ..change }), ..sky };
            // SAFETY: the signature of `UpdateSkyStaticReference`, with a model of the sky's list.
            let is_there = unsafe {
                let update: unsafe extern "win64" fn(*mut Memory, *mut (u32, u8)) -> bool = game.function(0x140655f60);
                update(&raw mut *theirs, model)
            };
            assert!(is_there);
            let mut models = SkyModels::new(&records.forms);
            models.add(cloud.key, Link::new(cloud.object), cloud.position);
            counts[2] += compare_all(std::slice::from_ref(cloud), &models, &sky, (at, &settings), true);
        }
    }
    THINGS.take();
    assert!(counts.iter().all(|&count| count > 2_000), "too few are seen: {counts:?}");
}
