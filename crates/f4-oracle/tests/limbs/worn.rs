//! Parts of skin and clothes under what else is worn.

use std::{
    ffi::{CString, c_char, c_void},
    sync::atomic::{AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use f4_core::random::Random;
use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};
use f4_scene::limbs::{segments::ShownSegments, worn::Outfit};

use crate::{
    fake::Fake,
    shapes::{Object, Shape, each_mesh, load, ready, same, shown},
};

/// The actor who wears it, or 0 if nobody does.
static WEARER: AtomicUsize = AtomicUsize::new(0);
/// The place for the Pip-Boy, or -1.
static PIP_BOY: AtomicI32 = AtomicI32::new(-1);
/// What the actor lost.
static LOST: AtomicUsize = AtomicUsize::new(0);
/// The segments of limbs that are off, as bits.
static LOST_SEGMENTS: AtomicU32 = AtomicU32::new(0);

/// Stands for the search for a reference by its handle.
unsafe extern "win64" fn find_wearer(_: usize, found: *mut usize) -> bool {
    // SAFETY: the game passes a place for the address.
    unsafe { *found = WEARER.load(Relaxed) };
    true
}

/// Stands for `TESObjectREFR::GetPipboyObject`.
extern "win64" fn pip_boy(_: usize) -> i32 {
    PIP_BOY.load(Relaxed)
}

/// Stands for the search for what an actor lost.
extern "win64" fn lost(_: usize) -> usize {
    LOST.load(Relaxed)
}

/// Stands for `Actor::IsSkinnedToDismemberedLimb`.
extern "win64" fn is_lost(_: usize, segment: u8) -> bool {
    LOST_SEGMENTS.load(Relaxed) >> segment & 1 != 0
}

/// The virtual function that gives the path of a model.
unsafe extern "win64" fn path_of_model(model: *const Memory) -> *const c_char {
    // SAFETY: only called for the objects of `dress_in_game`, which have it here.
    unsafe { (*model).get(8) }
}

/// The virtual function that says whether something is for a place on the body.
unsafe extern "win64" fn fills_place(places: Object, place: u32) -> bool {
    // SAFETY: as above.
    unsafe { places.get::<u32>(8) >> place & 1 != 0 }
}

/// Lets the game hide what is covered.
fn dress_in_game(game: &Game, outfit: &Outfit<'_>, shape: Shape, place: u32, lost_segments: u32) {
    /// The size of what an actor wears at a place, and what it has: the thing, what of it is worn, and the model.
    const WORN: usize = 0x58;
    const THING: usize = 0x10;
    const ADD_ON: usize = 0x28;
    const MODEL: usize = 0x30;
    /// Where a race has the places that one sees of oneself, its hair and its beard.
    const FIRST_PERSON: usize = 0x68;
    const HAIR_AND_BEARD: usize = 0x1b4;

    let mut body = Fake::new(&[]);
    let model = |path: &str| {
        let path = CString::new(path).unwrap();
        let mut model = Fake::new(&[(7, path_of_model as *const c_void)]);
        model.set(8, path.as_ptr());
        (model, path)
    };
    let models: Vec<_> = outfit.models.iter().map(|path| path.map(model)).collect();
    for (number, model) in models.iter().enumerate() {
        body.set(number * WORN + MODEL, model.as_ref().map_or(0, |(model, _)| model.address()));
    }
    if let Some(place) = outfit.pip_boy {
        // A Pip-Boy has an add-on. An empty arm has the same there twice.
        body.set(place as usize * WORN + THING, 1_usize);
        body.set(place as usize * WORN + ADD_ON, 1 + usize::from(outfit.has_pip_boy));
    }
    let mut race = Fake::new(&[]);
    let mut places = Fake::new(&[(7, fills_place as *const c_void)]);
    places.set(8, outfit.first_person.unwrap_or_default());
    for offset in (0..16).step_by(8) {
        race.set(FIRST_PERSON + offset, places.get::<usize>(offset));
    }
    race.set(HAIR_AND_BEARD, [-5_i32; 2]);
    let mut person = Fake::new(&[]);
    person.set(0x1b8, race.address());
    let mut wearer = Fake::actor(&[]);
    wearer.set(0xe0, person.address());
    let mut limbs = Fake::new(&[]);
    limbs.set(0x1a, 1_u16);

    WEARER.store(wearer.address(), Relaxed);
    PIP_BOY.store(outfit.pip_boy.map_or(-1, |place| place as i32), Relaxed);
    LOST.store(if lost_segments == 0 { 0 } else { limbs.address() }, Relaxed);
    LOST_SEGMENTS.store(lost_segments, Relaxed);
    type Function = unsafe extern "win64" fn(*const Memory, Shape, u32, bool);
    // SAFETY: the signature of `BipedAnim::HideShowSkinParts`, and what it reads of a body.
    unsafe { game.function::<Function>(0x1_401c_3530)(&raw const *body, shape, place, outfit.first_person.is_some()) };
}

/// An outfit in which some things are worn at several places. Places are mostly those that a shape has parts for.
fn random_outfit<'a>(shape: &ShownSegments, random: &mut Random) -> (Outfit<'a>, u32) {
    const MODELS: [&str; 4] = [r"Armor\Suit.nif", r"armor\suit.NIF", r"Armor\Hat.nif", r"Armor\Glove.nif"];
    let places: Vec<_> =
        (0..shape.len()).flat_map(|segment| shape.slots(segment)).filter_map(|slot| slot.place()).collect();
    let mut place = || {
        let any = random.below(32);
        places.get(random.below(places.len() as u32 + 2) as usize).copied().unwrap_or(any)
    };
    let (own, pip_boy) = (place(), place());
    let models = [(); 32].map(|()| MODELS.get(random.below(6) as usize).copied());
    let outfit = Outfit {
        models,
        pip_boy: (random.below(3) != 0).then_some(if random.below(3) == 0 { 30 } else { pip_boy }),
        has_pip_boy: random.below(2) == 0,
        first_person: (random.below(3) == 0).then(|| random.number()),
    };
    (Outfit { has_pip_boy: outfit.has_pip_boy && outfit.pip_boy.is_some(), ..outfit }, own)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_is_covered() {
    {
        let mut game = ready();
        // SAFETY: the signatures of those that they stand for.
        unsafe {
            game.replace(0x1_4000_ab60, find_wearer as *const c_void);
            game.replace(0x1_403f_5f30, pip_boy as *const c_void);
            game.replace(0x1_4009_71c0, lost as *const c_void);
            game.replace(0x1_40d9_cd20, is_lost as *const c_void);
            // `BipedAnim::HideHeadExtraGeometry`, which is about heads.
            game.replace(0x1_401c_3900, nothing as *const c_void);
        }
    }
    let (changed, forgotten) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each_mesh(|mesh, file| {
        let Some((game, pairs)) = load(mesh, file) else { return Ok(()) };
        for (number, (file, theirs)) in pairs.into_iter().enumerate() {
            let mut random = Random::new(number as u32);
            let mut ours = shown(file);
            for _ in 0..4 {
                let (outfit, place) = random_outfit(&ours, &mut random);
                let lost = random.number() & random.number() & random.number();
                let before = ours.ranges();
                outfit.dress(&mut ours, place, |segment| lost >> segment & 1 != 0);
                dress_in_game(&game, &outfit, theirs, place, lost);
                forgotten.fetch_add(usize::from(ours.ranges() != theirs.ranges(&game)), Relaxed);
                // The original does not always show again what it once hid, so this compares new shapes.
                ours.show_all();
                theirs.show_all(&game);
                outfit.dress(&mut ours, place, |segment| lost >> segment & 1 != 0);
                dress_in_game(&game, &outfit, theirs, place, lost);
                same(&game, &ours, theirs).map_err(|error| format!("{outfit:?} at {place}, {lost:#x}: {error}"))?;
                changed.fetch_add(usize::from(ours.ranges() != before), Relaxed);
            }
        }
        Ok(())
    });
    let (changed, forgotten) = (changed.into_inner(), forgotten.into_inner());
    println!("{changed} changes, {forgotten} times the game does not show all again");
    assert!(changed > 2000, "only {changed} changes");
    assert!(forgotten > 0);
}
