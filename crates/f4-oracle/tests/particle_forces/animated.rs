//! Particles of meshes that fly around while their animations run.

use std::{
    collections::{BTreeMap, HashSet},
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Link, Nif};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    scenes::SceneObject,
    shading::nothing,
};
use f4_scene::{
    moving::{Moving, Start, Value},
    particles::{Places, System},
};
use glam::{Mat3, Vec3};

use super::scene::{
    Both, Distance, Hits, STEP, Tracks, flight, forget_last_share, in_world, is_loadable, is_needed, is_system, pairs,
    prepare, seed, set_camera, set_wind, surroundings,
};

/// The sequences of a scene in the game.
struct Sequences<'a> {
    game: &'a Game,
    manager: SceneObject<'a>,
}

impl<'a> Sequences<'a> {
    fn of(game: &'a Game, root: SceneObject<'a>) -> Option<Self> {
        const FIRST: usize = 0x18;
        const NEXT: usize = 0x40;
        let link = |object: SceneObject<'a>, offset| {
            // SAFETY: both offsets are those of fields that hold the address of another object, or 0.
            unsafe { (object.get::<usize>(offset) != 0).then(|| object.at(offset)) }
        };
        std::iter::successors(link(root, FIRST), |&controller| link(controller, NEXT))
            .find(|controller| controller.is("NiControllerManager"))
            .map(|manager| Self { game, manager })
    }

    fn address(&self, number: usize) -> usize {
        // SAFETY: the manager has a list of its sequences here, and the caller only asks for those that there are.
        unsafe { self.manager.at(0x50).get(number * 8) }
    }

    fn start(&self, number: usize) {
        const ACTIVE: u16 = 8;
        type Activate = unsafe extern "win64" fn(usize, i8, bool, f32, f32, usize, bool) -> bool;
        // SAFETY: a controller has its flags here, and this is the signature of `NiControllerSequence::Activate`.
        unsafe {
            self.manager.set(0x10, self.manager.get::<u16>(0x10) | ACTIVE);
            let Start { from_beginning, weight, ease_in, priority } = Start::default();
            let activate = self.game.function::<Activate>(0x1_41c1_5670);
            activate(self.address(number), priority, from_beginning, weight, ease_in, 0, false);
        }
    }

    fn stop(&self, number: usize) {
        // SAFETY: the signature of `NiControllerSequence::Deactivate`.
        unsafe {
            let stop: unsafe extern "win64" fn(usize, f32, bool) -> bool = self.game.function(0x1_41c1_57b0);
            stop(self.address(number), 0.0, false);
        }
    }
}

/// How many systems had how many particles, by what they have.
#[derive(Default)]
struct Tally {
    particles: AtomicUsize,
    strays: AtomicUsize,
    meshes: AtomicUsize,
    skipped: AtomicUsize,
    kinds: Mutex<BTreeMap<&'static str, [usize; 2]>>,
}

/// A mesh here and in the game.
struct Stage<'a> {
    mesh: Nif,
    /// The transform that the root has in the file.
    own: Transform,
    moving: Moving,
    root: SceneObject<'a>,
    sequences: Option<Sequences<'a>>,
    /// The blocks in the order in which the game updates them.
    order: Vec<usize>,
    /// Those that turn to the camera, and what is in them.
    turning: HashSet<usize>,
    systems: Vec<Both<'a>>,
}

impl<'a> Stage<'a> {
    fn new(game: &'a Game, mesh: &Nif, contents: Vec<u8>) -> Option<Self> {
        let mut mesh = mesh.clone();
        let root = game.load_scene(contents, is_needed);
        let pairs = pairs(&mesh, root)?;
        let own = mesh.get(mesh.roots[0])?.placed()?.transform;
        place_root(&mut mesh);
        root.place(&(flight(0.0) * own));
        // Twice, as particles go by where things were the last time.
        root.update(None);
        root.update(None);
        let places = Places::new(&mesh, &(flight(0.0) * own));
        let systems = pairs.iter().filter_map(|&(block, theirs)| {
            let ours = System::in_scene(&mesh, is_system(&mesh, block)?, &places)?;
            Some(Both { block, ours, theirs, distance: Distance::of(theirs), tracks: Tracks::default() })
        });
        Some(Self {
            systems: systems.collect(),
            moving: Moving::new(&mesh),
            own,
            root,
            sequences: Sequences::of(game, root),
            turning: turning(&mesh),
            order: pairs.iter().map(|&(block, _)| block).collect(),
            mesh,
        })
    }

    /// Where everything is, if the root is at a place. What turns to the camera is where the game has it.
    fn places(&self, root: &Transform) -> Places {
        let mut places = Places::new(&self.mesh, root);
        let objects = self.root.all();
        for (&block, object) in self.order.iter().zip(&objects).filter(|(block, _)| self.turning.contains(block)) {
            places.set(block, in_world(*object));
        }
        places
    }

    /// Lets both run for some time, with one sequence after the other. Gives the most particles of each system.
    fn run(&mut self, game: &Game, seed_number: u32) -> Result<Vec<usize>, String> {
        const STEPS: u16 = 200;
        const STEPS_OF_SEQUENCE: u16 = 70;
        seed(game, seed_number);
        let mut random = Random::new(seed_number);
        let mut most = vec![0; self.systems.len()];
        let mut before = self.places(&(flight(0.0) * self.own));
        let count = self.moving.sequences().len();
        for step in 0..STEPS {
            let time = f32::from(step) * STEP;
            if let Some(theirs) = &self.sequences
                && count > 0
                && step.is_multiple_of(STEPS_OF_SEQUENCE)
            {
                let number = usize::from(step / STEPS_OF_SEQUENCE);
                if number > 0 {
                    self.moving.stop((number - 1) % count, 0.0);
                    theirs.stop((number - 1) % count);
                }
                self.moving.start(number % count, &Start::default());
                theirs.start(number % count);
            }
            let camera = Mat3::from_euler(glam::EulerRot::ZYX, time, 0.3, 0.2 * time);
            let view = set_camera(game, camera, Vec3::ZERO);
            let surroundings = surroundings(time);
            set_wind(game, surroundings.wind);
            for system in &mut self.systems {
                system.distance.set(surroundings.distance);
                forget_last_share(system.theirs);
            }
            let mut place = flight(time) * self.own;
            self.root.place(&place);
            self.root.update(Some(time));

            let changes = self.moving.update(time);
            for change in &changes {
                match change.value {
                    // Animations can move the root, which the test has just put somewhere.
                    Value::Translation(translation) if change.block == self.order[0] => place.translation = translation,
                    Value::Rotation(rotation) if change.block == self.order[0] => place.rotation = rotation,
                    Value::Scale(scale) if change.block == self.order[0] => place.scale = scale,
                    _ => change.place(&mut self.mesh),
                }
            }
            let now = self.places(&place);
            for (Both { block, ours, theirs, tracks, .. }, most) in self.systems.iter_mut().zip(&mut most) {
                // In the game, what comes after a system in the scene is where it was in the last step.
                let mut seen = now.clone();
                let later = self.order.iter().skip_while(|number| *number != block).skip(1);
                later.for_each(|&later| seen.set(later, before.get(later).unwrap_or_default()));
                ours.move_to(&seen);
                ours.look_from(&view);
                ours.follow(&changes, &mut random);
                ours.update(time, &surroundings, &mut random);
                let found = tracks.compare(ours, *theirs, Hits::of(&self.mesh, *block)).map_err(|error| {
                    let name = self.mesh.blocks[*block].placed().map(|placed| placed.object.name);
                    format!("{name:?} in step {step}: {error}")
                })?;
                *most = (*most).max(found);
            }
            if self.systems.iter().any(|system| system.tracks.has_parted) {
                break;
            }
            before = now;
        }
        Ok(most)
    }
}

/// What turns to the camera in a mesh, with everything in it.
fn turning(mesh: &Nif) -> HashSet<usize> {
    let is_turning = |number: &usize| matches!(mesh.blocks[*number], Block::NiBillboardNode(_));
    let mut left: Vec<_> = (0..mesh.blocks.len()).filter(is_turning).collect();
    let mut turning = HashSet::new();
    while let Some(number) = left.pop() {
        if turning.insert(number) {
            let children = mesh.blocks[number].node().into_iter().flat_map(|node| &node.children);
            left.extend(children.filter_map(|child| child.0));
        }
    }
    turning
}

/// The root is where the test puts it.
fn place_root(mesh: &mut Nif) {
    let root = mesh.roots[0];
    if let Some(Block::NiNode(node)) = root.0.and_then(|root| mesh.blocks.get_mut(root)) {
        node.placed.transform = Transform::IDENTITY;
    }
}

/// What a system has that only matters in a scene that lives.
fn kinds(mesh: &Nif, system: usize) -> Vec<&'static str> {
    let Block::NiParticleSystem(block) = &mesh.blocks[system] else { return Vec::new() };
    let mut kinds = vec!["all"];
    kinds.extend(block.modifiers.iter().filter_map(|&link| match mesh.get(link)? {
        Block::BSPSysInheritVelocityModifier(_) => Some("takes over speed"),
        Block::BSParentVelocityModifier(_) => Some("is carried"),
        Block::BSPSysRecycleBoundModifier(_) => Some("stays in a box"),
        _ => None,
    }));
    if let Some(Block::NiPSysData(data)) = mesh.get(block.data)
        && data.aspect_flags & 2 != 0
    {
        kinds.push("starts turned to the camera");
    }
    let mut controller = block.geometry.placed.object.controller;
    while let Some(block) = mesh.get(controller) {
        if let Block::NiPSysEmitterCtlr(emitter) = block
            && matches!(mesh.get(emitter.visibility), Some(Block::NiBlendBoolInterpolator(_)))
        {
            kinds.push("works in sequences");
        }
        controller = block.controller().map_or(Link(None), |controller| controller.next);
    }
    kinds
}

#[test]
#[ignore = "needs the game's executable and files"]
fn particles_follow_animations_and_things_that_move() {
    let tally = Tally::default();
    check_archived(".nif", |_, contents| {
        const CLASS: &[u8] = b"NiParticleSystem";
        if !contents.windows(CLASS.len()).any(|bytes| bytes == CLASS) {
            return Ok(());
        }
        let mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
        if matches!(mesh.get(mesh.roots[0]), Some(Block::BSMasterParticleSystem(_))) {
            return Ok(());
        }
        let mut game = game();
        // SAFETY: the signatures. The first would look for the manager of shared particles, which is not there, and the
        // second would read the file with the parts of a body.
        unsafe {
            game.replace(0x1_41cd_5e40, nothing as *const c_void);
            game.replace(0x1_41d2_a2f0, nothing as *const c_void);
        }
        prepare(&game, &contents);
        let seed = contents.len() as u32;
        let Some(mut stage) = is_loadable(&mesh).then(|| Stage::new(&game, &mesh, contents)).flatten() else {
            tally.skipped.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        };
        let most = stage.run(&game, seed)?;
        tally.meshes.fetch_add(1, Ordering::Relaxed);
        for Both { tracks, .. } in &stage.systems {
            tally.particles.fetch_add(tracks.seen.len(), Ordering::Relaxed);
            tally.strays.fetch_add(tracks.strays.len(), Ordering::Relaxed);
        }
        let mut all = tally.kinds.lock().unwrap();
        for (system, most) in stage.systems.iter().zip(most) {
            for kind in kinds(&mesh, system.block) {
                let [systems, particles] = all.entry(kind).or_default();
                *systems += 1;
                *particles += most;
            }
        }
        Ok(())
    });
    let Tally { particles, strays, meshes, skipped, kinds } = tally;
    let [particles, strays, meshes, skipped] = [particles, strays, meshes, skipped].map(AtomicUsize::into_inner);
    let kinds = kinds.into_inner().unwrap();
    println!("{meshes} meshes, {skipped} skipped, {particles} particles, {strays} strays: {kinds:?}");
    assert!(strays * 1000 < particles, "{strays} of {particles} particles go another way");
    let enough = [
        ("all", 1000),
        ("works in sequences", 700),
        ("takes over speed", 100),
        ("is carried", 7),
        ("starts turned to the camera", 30),
        ("stays in a box", 15),
    ];
    for (kind, least) in enough {
        assert!(kinds[kind][0] >= least && kinds[kind][1] > 100, "only {:?} of {kind}", kinds[kind]);
    }
}
