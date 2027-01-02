//! Particles that many things share.

use std::sync::atomic::{AtomicUsize, Ordering};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    scenes::SceneObject,
};
use f4_scene::particles::{Master, Surroundings};
use glam::{Mat3, Vec3};

use super::scene::{
    Distance, Hits, STEP, Tracks, count_of, forget_last_share, is_loadable, is_needed, is_plain, is_system, pairs,
    plain_mesh, prepare, seed, set_camera, set_wind, surroundings,
};

/// Somewhere near the camera, and now and then farther away.
fn any_host(random: &mut Random) -> Transform {
    let translation = Vec3::from_array([(); 3].map(|()| random.between(-3000.0, 3000.0)));
    let rotation = Mat3::from_euler(glam::EulerRot::ZYX, random.unit() * 6.0, random.unit(), random.unit());
    Transform { rotation, translation, scale: 0.5 + random.unit() }
}

/// Lets the game put a place into the scene that has shared particles.
fn add(game: &Game, root: SceneObject, host: SceneObject) {
    // SAFETY: the signature of `BSMasterParticleSystem::AddEmitterObj`.
    unsafe {
        let add: unsafe extern "win64" fn(usize, usize) = game.function(0x1_41cf_a3f0);
        add(root.address(), host.address());
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn many_places_share_particles_as_in_the_game() {
    const STEPS: u16 = 200;
    /// How many places there are, and after how many steps they begin to go.
    const COURSES: [(usize, u16); 3] = [(1, 120), (12, 100), (33, STEPS)];
    let [systems, particles, strays] = [(); 3].map(|()| AtomicUsize::new(0));
    check_archived(".nif", |_, contents| {
        const CLASS: &[u8] = b"BSMasterParticleSystem";
        if !contents.windows(CLASS.len()).any(|bytes| bytes == CLASS) {
            return Ok(());
        }
        let mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
        if !is_loadable(&mesh) || !matches!(mesh.get(mesh.roots[0]), Some(Block::BSMasterParticleSystem(_))) {
            return Err("it cannot be loaded".into());
        }
        for (count, last) in COURSES {
            let game = game();
            prepare(&game);
            let root = game.load_scene(contents.clone(), is_needed);
            let pairs = pairs(&mesh, root).ok_or("other objects")?;
            let theirs: Vec<_> = pairs.into_iter().filter(|&(block, _)| is_system(&mesh, block).is_some()).collect();
            let mut ours = Master::new(&mesh).ok_or("no shared particles")?;
            if ours.systems().count() != theirs.len() {
                return Err(format!("{} systems instead of {}", ours.systems().count(), theirs.len()));
            }
            let mut distances: Vec<_> = theirs.iter().map(|(_, system)| Distance::of(*system)).collect();
            let mut tracks: Vec<_> = theirs.iter().map(|_| Tracks::default()).collect();

            let seed_number = contents.len() as u32;
            let mut random = Random::new(seed_number);
            let mut places: Vec<_> = (0..count).map(|_| any_host(&mut random)).collect();
            // The game sorts them if an emitter cannot visit them all. Otherwise it visits them as they come, and here they
            // are in the same order, as two emitters of one mesh can differ in that.
            let most = mesh.blocks.iter().filter_map(|block| match block {
                Block::BSPSysMultiTargetEmitterCtlr(controller) => Some(usize::from(controller.max_emitters)),
                _ => None,
            });
            // Once some have gone, they stay as they were sorted the last time.
            let has_moving_camera = last == STEPS && most.max() < Some(count);
            if !has_moving_camera {
                places.sort_by(|a, b| a.translation.length().total_cmp(&b.translation.length()));
            }
            let mut hosts: Vec<_> = places
                .iter()
                .map(|place| {
                    let object = game.load_scene(plain_mesh().to_vec(), is_plain);
                    object.place(place);
                    object.update(None);
                    add(&game, root, object);
                    object
                })
                .collect();
            seed(&game, seed_number);
            let mut random = Random::new(seed_number);
            for step in 0..STEPS {
                if step >= last
                    && step.is_multiple_of(4)
                    && let Some(gone) = hosts.pop()
                {
                    const FLAGS: usize = 0x108;
                    places.pop();
                    // SAFETY: everything in a scene has its flags here, and the first is whether it is hidden.
                    unsafe { gone.set(FLAGS, gone.get::<u64>(FLAGS) | 1) };
                }
                let time = f32::from(step) * STEP;
                let camera = if has_moving_camera { Vec3::new(100.0 * time, 50.0, -20.0) } else { Vec3::ZERO };
                let view = set_camera(&game, Mat3::IDENTITY, camera);
                let surroundings = surroundings(time);
                set_wind(&game, surroundings.wind);
                for (distance, (_, system)) in distances.iter_mut().zip(&theirs) {
                    distance.set(surroundings.distance);
                    forget_last_share(*system);
                }
                root.update(Some(STEP));
                ours.look_from(&view);
                ours.update(STEP, &places, camera, &surroundings, &mut random);
                for ((ours, (block, theirs)), tracks) in ours.systems().zip(&theirs).zip(&mut tracks) {
                    let found = tracks.compare(ours, *theirs, Hits::of(&mesh, *block));
                    found.map_err(|error| format!("{count} places, system {block}, step {step}: {error}"))?;
                }
            }
            systems.fetch_add(theirs.len(), Ordering::Relaxed);
            for tracks in tracks {
                particles.fetch_add(tracks.seen.len(), Ordering::Relaxed);
                strays.fetch_add(tracks.strays.len(), Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let [systems, particles, strays] = [systems, particles, strays].map(AtomicUsize::into_inner);
    println!("{systems} systems, {particles} particles, {strays} strays");
    assert!(systems > 500 && particles > 10_000, "only {systems} systems with {particles} particles");
    assert!(strays * 1000 < particles, "{strays} of {particles} particles go another way");
}

/// How many particles there are after some steps, ours and those of the game, if there are these places.
fn count(contents: &[u8], places: &[Transform]) -> Result<[usize; 2], String> {
    const STEPS: u16 = 40;
    let mesh = Nif::read(contents).map_err(|error| error.to_string())?;
    let game = game();
    prepare(&game);
    let root = game.load_scene(contents.to_vec(), is_needed);
    for place in places {
        let object = game.load_scene(plain_mesh().to_vec(), is_plain);
        object.place(place);
        object.update(None);
        add(&game, root, object);
    }
    set_camera(&game, Mat3::IDENTITY, Vec3::ZERO);
    let (mut ours, mut random) = (Master::new(&mesh).ok_or("no shared particles")?, Random::new(1));
    for _ in 0..STEPS {
        root.update(Some(STEP));
        ours.update(STEP, places, Vec3::ZERO, &Surroundings::default(), &mut random);
    }
    let theirs = pairs(&mesh, root).ok_or("other objects")?;
    let theirs = theirs.into_iter().filter(|&(block, _)| is_system(&mesh, block).is_some());
    let theirs = theirs.map(|(_, system)| count_of(system)).sum();
    Ok([ours.systems().map(|system| system.particles().len()).sum(), theirs])
}

/// This is a mistake of the original: a place that is too far away hides those that come after it.
#[test]
#[ignore = "needs the game's executable and files"]
fn a_place_far_away_does_not_hide_others() {
    let at = |x: f32| Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
    let (near, far) = (at(100.0), at(20_000.0));
    let files = check_archived("mpsfiresmall02.nif", |_, contents| {
        let [alone, their_alone] = count(&contents, &[near])?;
        let [behind, their_behind] = count(&contents, &[far, near])?;
        println!("alone: {alone}, and {their_alone} in the game. Behind: {behind}, and {their_behind} in the game");
        assert!(alone > 0 && their_alone > 0);
        assert!(behind > 0 && their_behind == 0);
        Ok(())
    });
    assert_eq!(files, 1);
}
