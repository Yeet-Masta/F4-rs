//! Which sounds are played, and which give way to others.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_forms::{Link, physics::MaterialType};
use f4_gameplay::impact::collision::{CollisionSounds, RecentCollisions, SoundSlots, StepSlots, is_audible};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{forms::Both, replace_all};

/// `BGSImpactManager::PlayImpactDataSounds`.
pub const PLAY_SOUNDS: usize = 0x1_40d1_9f20;

/// Gets the impact, which of its sounds are played, and where.
type Listener = Box<dyn FnMut(usize, [bool; 2], Vec3) + Send>;
static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

/// Calls `heard` whenever the game would play the sounds of an impact, until the next one listens.
pub fn listen_to(heard: impl FnMut(usize, [bool; 2], Vec3) + Send + 'static) {
    *LISTENER.lock().unwrap() = Some(Box::new(heard));
}

/// Stands for [`PLAY_SOUNDS`]: all can be heard.
pub unsafe extern "win64" fn play_sounds(_: usize, sounds: *const usize, _: usize) -> bool {
    // SAFETY: the game gives an impact, a place, and behind other things which sounds to play.
    let (impact, place, played) = unsafe {
        (*sounds, (*sounds.add(1) as *const Vec3).read_unaligned(), sounds.byte_add(0x28).cast::<[u8; 2]>().read())
    };
    LISTENER.lock().unwrap().as_mut().unwrap()(impact, played.map(|played| played != 0), place);
    true
}

static MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Stands for `BGSMaterialType::GetMaterialFromID`: 1 is the one of [`set_material`], and others are found by number.
unsafe extern "win64" fn material_with_id(id: u32) -> usize {
    match id {
        1 => MATERIAL.load(Ordering::Relaxed),
        _ => MATERIALS.lock().unwrap().get(id as usize - 2).copied().unwrap_or(0),
    }
}
static MATERIALS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// What the game finds as the material that is hit.
pub fn set_material(game: &mut Game, material: usize) {
    MATERIAL.store(material, Ordering::Relaxed);
    // SAFETY: the signatures are the same.
    unsafe { replace_all(game, &[(0x1_404b_3580, material_with_id as *const c_void)]) };
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn collisions_match() {
    /// What the game gets for each collision.
    #[repr(C)]
    struct Collision {
        materials: [u32; 2],
        place: Vec3,
        speed: f32,
    }
    const TIME: usize = 0x1_45b5_b6d8;
    static HEARD: Mutex<Vec<(usize, [bool; 2])>> = Mutex::new(Vec::new());

    let mut game = game();
    let both = Both::get(&mut game);
    // SAFETY: the signatures are the same.
    unsafe { replace_all(&mut game, &[(PLAY_SOUNDS, play_sounds as *const c_void)]) };
    set_material(&mut game, 0);
    let materials: Vec<Link<MaterialType>> = both.ours.material_types.iter().map(|form| Link::new(form.id)).collect();
    *MATERIALS.lock().unwrap() = materials.iter().map(|&material| both.their(Some(material))).collect();
    listen_to(|impact, played, _| HEARD.lock().unwrap().push((impact, played)));
    let game = &*game;
    let settings: CollisionSounds = game.settings(0);
    let mut random = Random::new(3);
    let mut recent = RecentCollisions::default();
    let mut list = [0usize; 8];
    let mut heard = 0;
    // Few pairs, so that many wait.
    let few: Vec<_> = (0..40).map(|_| [(); 2].map(|()| random.below(materials.len() as u32) as usize)).collect();
    let mut time = 1_000_000;
    for step in 0..60_000 {
        time += u64::from(random.below(12));
        let mut pair = if step % 3 == 0 {
            few[random.below(40) as usize]
        } else {
            [(); 2].map(|()| random.below(materials.len() as u32) as usize)
        };
        if random.below(2) == 0 {
            pair.swap(0, 1);
        }
        let speed = random.between(0.0, 400.0);
        let event = Collision { materials: pair.map(|index| index as u32 + 2), place: Vec3::ZERO, speed };
        HEARD.lock().unwrap().clear();
        // SAFETY: the signatures of `CleanCollisionSoundHistory` and of `ProcessEvent` for collisions, which gets the
        // manager as the third of its bases.
        unsafe {
            *game.global::<u64>(TIME) = time;
            game.function::<unsafe extern "win64" fn(*mut usize, u64)>(0x1_40d1_a050)(list.as_mut_ptr(), time);
            let process: unsafe extern "win64" fn(*mut usize, *const Collision, usize) -> u32 =
                game.function(0x1_40d1_9e10);
            process(list.as_mut_ptr().add(2), &event, 0);
        }
        let theirs: Vec<_> = HEARD
            .lock()
            .unwrap()
            .drain(..)
            .map(|(impact, played)| {
                let sounds = both.ours.impacts.get(both.id_of(impact).unwrap()).unwrap().data.sounds;
                if played[1] { sounds[1] } else { sounds[0] }
            })
            .collect();
        let pair = pair.map(|index| materials[index]);
        recent.forget(&settings, time);
        let mut ours = Vec::new();
        if recent.is_due(pair) {
            ours.extend(
                [pair, [pair[1], pair[0]]].into_iter().filter_map(|[a, b]| settings.sound(&both.ours, a, b, speed)),
            );
            if !ours.is_empty() {
                recent.add(pair, time);
            }
        }
        // The game goes on with an impact without a sound, and nothing is heard.
        let theirs: Vec<_> = theirs.into_iter().flatten().collect();
        assert_eq!(ours, theirs, "{pair:?} at {time} with a speed of {speed}");
        heard += ours.len();
    }
    println!("{heard} sounds");
    assert!(heard > 1000);
}

static PLAYING: AtomicU32 = AtomicU32::new(0);
static SLOTS: AtomicUsize = AtomicUsize::new(0);
static PLAYED: AtomicUsize = AtomicUsize::new(usize::MAX);
static NOW: AtomicU32 = AtomicU32::new(0);
static LISTENS_AT: [f32; 3] = [10.0, 20.0, 30.0];

const SLOT_SIZE: usize = 0x18;

fn number_of(slot: usize) -> usize {
    (slot - SLOTS.load(Ordering::Relaxed)) / SLOT_SIZE
}
unsafe extern "win64" fn is_playing(slot: usize) -> bool {
    PLAYING.load(Ordering::Relaxed) >> number_of(slot) & 1 != 0
}
/// Stands for asking a sound whether it repeats. The test gives this behind the distance.
unsafe extern "win64" fn repeats(sound: *const f32) -> bool {
    // SAFETY: the test gives two numbers in place of a sound.
    unsafe { *sound.add(1) != 0.0 }
}
unsafe extern "win64" fn listener(_: usize) -> *const f32 {
    LISTENS_AT.as_ptr()
}
unsafe extern "win64" fn manager() -> usize {
    0
}
unsafe extern "win64" fn audible_distance(sound: *const f32) -> f32 {
    // SAFETY: the test gives the distance in place of a sound.
    unsafe { *sound }
}
unsafe extern "win64" fn stop(_: usize) -> bool {
    true
}
unsafe extern "win64" fn play_in(slot: usize) -> bool {
    PLAYED.store(number_of(slot), Ordering::Relaxed);
    true
}
extern "win64" fn now() -> u64 {
    NOW.load(Ordering::Relaxed).into()
}

#[test]
#[ignore = "needs the game's executable"]
fn slots_for_sounds_match() {
    const CLOCK: usize = 0x1_42c1_7510;
    let mut game = game();
    let functions: [(usize, *const c_void); 7] = [
        (0x1_404b_f080, repeats as _),
        (0x1_41ac_9a70, manager as _),
        (0x1_41ac_ceb0, listener as _),
        (0x1_404b_f060, audible_distance as _),
        (0x1_41ac_81f0, is_playing as _),
        (0x1_41ac_8110, stop as _),
        (0x1_40d1_d010, play_in as _),
    ];
    // SAFETY: the signatures are the same, and the clock is an import.
    let clock = unsafe {
        replace_all(&mut game, &functions);
        let clock = *game.global::<usize>(CLOCK);
        *game.global::<usize>(CLOCK) = now as *const () as usize;
        clock
    };
    let mut random = Random::new(5);
    let mut pool = [0usize; 4];
    // SAFETY: the signature of the constructor.
    unsafe { game.function::<unsafe extern "win64" fn(*mut usize, u32)>(0x1_40d1_9120)(pool.as_mut_ptr(), 8) };
    SLOTS.store(pool[0], Ordering::Relaxed);
    let mut ours = StepSlots::default();
    let [mut refused, mut unheard] = [0; 2];
    for time in 0..20_000u32 {
        NOW.store(time / 3, Ordering::Relaxed);
        let playing = if random.below(4) == 0 { random.number() } else { u32::MAX };
        PLAYING.store(playing, Ordering::Relaxed);
        PLAYED.store(usize::MAX, Ordering::Relaxed);
        let most = random.between(0.0, 3000.0);
        let place = Vec3::from_array([(); 3].map(|()| random.between(-900.0, 900.0)));
        let repeats = random.below(3) == 0;
        let sound = [most, f32::from(u8::from(repeats))];
        // SAFETY: the signature of `SoundHandlePool::PlayInstance`.
        let is_heard = unsafe {
            let play: unsafe extern "win64" fn(*mut usize, *const f32, *const Vec3, usize) -> bool =
                game.function(0x1_40d1_9260);
            play(pool.as_mut_ptr(), sound.as_ptr(), &place, 0)
        };
        let listener = Vec3::from_array(LISTENS_AT);
        assert_eq!(is_audible(place, listener, most, repeats), is_heard);
        if !is_heard {
            unheard += 1;
            continue;
        }
        let theirs = Some(PLAYED.load(Ordering::Relaxed)).filter(|&slot| slot != usize::MAX);
        let distance = SoundSlots::<8>::distance(place, listener, most);
        let slot = ours.take(distance, (time / 3).into(), |slot| playing >> slot & 1 == 0);
        assert_eq!(slot, theirs, "at {time}");
        refused += usize::from(slot.is_none());
    }
    // SAFETY: as above.
    unsafe { *game.global::<usize>(CLOCK) = clock };
    println!("{refused} refused, {unheard} too far away");
    assert!((100..19_000).contains(&refused) && unheard > 1000);
}
