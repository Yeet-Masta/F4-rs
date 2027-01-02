//! Steps of somebody who wears things with footsteps.

use std::{
    ffi::{CString, c_void},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_forms::{Link, footstep::FootstepSet, impact::Impact};
use f4_gameplay::impact::step::{Motion, StepEffects, impacts};
use f4_oracle::{game::game, shading::Memory};

use crate::{
    forms::Both,
    replace_all,
    sounds::{PLAY_SOUNDS, listen_to, play_sounds, set_material},
};

static PERSON: AtomicUsize = AtomicUsize::new(0);
static WORN: AtomicUsize = AtomicUsize::new(0);
static MOTION: Mutex<Option<Motion>> = Mutex::new(None);
static SHOWN: Mutex<Vec<usize>> = Mutex::new(Vec::new());

unsafe extern "win64" fn person(_: *const u32, result: *mut usize) -> usize {
    // SAFETY: the game gives a place for the person, who has the number of users here.
    unsafe {
        *result = PERSON.load(Ordering::Relaxed);
        *((*result + 0x28) as *mut u32) += 1;
    }
    result as usize
}
unsafe extern "win64" fn is_loaded(_: usize, _: usize, _: bool) -> bool {
    true
}
unsafe extern "win64" fn ground(_: usize, material: *mut u32, _: usize) {
    // SAFETY: the game gives a place for the number.
    unsafe { *material = 1 };
}
/// Stands for the virtual function `GetSprinting`.
unsafe extern "win64" fn is_sprinting(_: usize) -> bool {
    MOTION.lock().unwrap().is_some_and(|motion| motion.is_sprinting)
}
/// Stands for `IMovementState::GetCurrentWalkRunPercent`.
unsafe extern "win64" fn share_of_running(_: usize, _: *mut f32, running: *mut f32) -> bool {
    // SAFETY: the game gives a place for the number.
    MOTION.lock().unwrap().inspect(|motion| unsafe { *running = motion.running }).is_some()
}
/// Stands for the virtual function `GetBiped`.
unsafe extern "win64" fn worn(_: usize, _: bool) -> *const AtomicUsize {
    &raw const WORN
}
/// Stands for `DoFootstepFX`.
unsafe extern "win64" fn show(_: usize, impact: usize, _: usize, _: usize) {
    SHOWN.lock().unwrap().push(impact);
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn steps_match() {
    /// `BGSDefaultObjectManager::QInstance`, and where it has the usual footsteps.
    const DEFAULTS: usize = 0x1_4006_b2a0;
    const USUAL: usize = 0xc8;
    static OBJECTS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "win64" fn defaults() -> usize {
        OBJECTS.load(Ordering::Relaxed)
    }

    let mut game = game();
    let both = Both::get(&mut game);
    let functions: [(usize, *const c_void); 7] = [
        (0x1_4002_3870, person as _),
        (0x1_400f_73a0, is_loaded as _),
        (0x1_40d1_bae0, ground as _),
        (0x1_424c_b880, share_of_running as _),
        (0x1_40d1_b560, show as _),
        (PLAY_SOUNDS, play_sounds as _),
        (DEFAULTS, defaults as _),
    ];
    // SAFETY: the signatures are the same.
    unsafe { replace_all(&mut game, &functions) };
    listen_to(|_, _, _| {});
    // What a person is doing has functions of its own.
    const STATE: usize = 0x128;
    let mut functions_of_state = [0usize; 0x20];
    functions_of_state[0xf8 / 8] = is_sprinting as *const () as usize;
    let mut functions = [0usize; 0xb0];
    functions[0x508 / 8] = worn as *const () as usize;
    let [mut actor, mut objects] = [(); 2].map(|()| Memory::new());
    actor.set(0, functions.as_ptr());
    actor.set(0x28, 1_u32);
    actor.set(STATE, functions_of_state.as_ptr());
    PERSON.store(actor.address(), Ordering::Relaxed);
    OBJECTS.store(objects.address(), Ordering::Relaxed);

    let sets: Vec<Link<FootstepSet>> = both.ours.footstep_sets.iter().map(|form| Link::new(form.id)).collect();
    let mut tags: Vec<_> = both.ours.footsteps.iter().map(|form| form.data.tag.clone()).collect();
    tags.sort();
    tags.dedup();
    let mut random = Random::new(13);
    let mut found = 0;
    for step in 0..60_000 {
        let mut any = |count: usize| random.below(count as u32) as usize;
        let material = both.ours.material_types.iter().nth(any(both.ours.material_types.len())).unwrap().id;
        let motion = Motion {
            is_swimming: any(5) == 0,
            is_sneaking: any(4) == 0,
            is_sprinting: any(3) == 0,
            running: [0.0, 0.3, 0.5, 1.0][any(4)],
        };
        let gait = motion.gait();
        let usual = (any(4) != 0).then(|| sets[any(sets.len())]);
        // Each thing is twice there now and then.
        let few = [(); 3].map(|()| sets[any(sets.len())]);
        let worn: Vec<_> = (0..any(5)).map(|_| few[any(3)]).collect();
        // Half of the time, a tag that the first set has.
        let first = worn.first().or(usual.as_ref()).map(|set| &both.ours.footstep_sets.get(set.id).unwrap().data);
        let of_set = first.and_then(|set| set.steps[gait as usize].first());
        let tag = match of_set.and_then(|step| both.ours.footsteps.get(step.id)) {
            Some(footstep) if step % 2 == 0 => footstep.data.tag.to_uppercase(),
            _ => tags[any(tags.len())].clone(),
        };

        // Each thing that is worn: 44 places, each with the model of an armor, which has the footsteps.
        let mut models: Vec<Box<Memory>> = Vec::new();
        let mut biped = Memory::new();
        biped.set(0, 100u32);
        let mut place = 0;
        for set in &worn {
            const PLACE_SIZE: usize = 0x58;
            place += 1 + any(8);
            let mut model = Memory::new();
            model.set(0x208, both.their(Some(*set)));
            biped.set(0x28 + PLACE_SIZE * place, model.address());
            models.push(model);
        }
        WORN.store(biped.address(), Ordering::Relaxed);
        objects.set(USUAL, both.their(usual));
        *MOTION.lock().unwrap() = Some(motion);
        // SAFETY: the actor is not used while this changes the two places for what they do.
        unsafe {
            let state = PERSON.load(Ordering::Relaxed) + STATE;
            ((state + 8) as *mut u32).write(u32::from(motion.is_swimming) << 10);
            ((state + 12) as *mut u32).write(u32::from(motion.is_sneaking) << 11);
        }
        set_material(&mut game, both.theirs[&material]);
        SHOWN.lock().unwrap().clear();

        let text = CString::new(tag.as_str()).unwrap();
        let mut event = [0usize; 2];
        let manager = [0usize; 8];
        // SAFETY: the signatures of the constructor and destructor of `BSFixedString`, and of `ProcessEvent`.
        unsafe {
            let create: unsafe extern "win64" fn(*mut usize, *const c_void) = game.function(0x1_41b4_1d40);
            create(&raw mut event[1], text.as_ptr().cast());
            let process: unsafe extern "win64" fn(*const usize, *const usize, usize) -> u32 =
                game.function(0x1_40d1_93e0);
            process(manager.as_ptr(), event.as_ptr(), 0);
            game.function::<unsafe extern "win64" fn(*mut usize)>(0x1_41b4_1e60)(&raw mut event[1]);
        }
        let theirs: Vec<_> = SHOWN.lock().unwrap().iter().map(|&impact| both.id_of(impact).unwrap()).collect();
        let ours = impacts(&both.ours, worn.iter().copied(), usual, gait, &tag, Link::new(material));
        let ours: Vec<_> = ours.into_iter().map(|impact| impact.id).collect();
        assert_eq!(ours, theirs, "{tag} {gait:?} with {worn:?} and {usual:?}");
        found += ours.len();
    }
    println!("{found} impacts of steps, {} sets, {} tags", sets.len(), tags.len());
    assert!(found > 10_000);
}

#[test]
#[ignore = "needs the game's executable"]
fn distances_of_steps_match() {
    let game = game();
    let mut random = Random::new(17);
    for seed in 0..2000 {
        let effects: StepEffects = game.settings(seed);
        let distance = if random.below(3) == 0 { 0.0 } else { random.between(-10.0, 900.0) };
        let mut impact = Memory::new();
        impact.set(0xbc, distance);
        // SAFETY: the signature of `GetMaxFootstepParticleDist`.
        let theirs =
            unsafe { game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_404a_c150)(impact.address()) };
        let ours = Impact { step_distance: distance, ..Impact::default() };
        assert_eq!(effects.most_distance_of(&ours), theirs);
    }
}
