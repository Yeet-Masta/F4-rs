//! Shots: the game's own `BGSCameraShot`, with made-up people, models and places.

use f4_forms::camera::CameraShot;
use f4_gameplay::camera::shot::{Anchor, Cast, ForDialogue, Person, Recorded, Scenery, ShotSettings, Shots, Shown};

use super::*;

/// How many people there are. The first numbers of parts are for where they are.
const PEOPLE: usize = 3;
const PARTS: u32 = 2;

/// Made-up people for both sides.
#[derive(Clone, Debug, Default)]
pub struct Crowd {
    pub people: [Person; PEOPLE],
    /// Parts of each of them.
    pub parts: [[Vec3; PARTS as usize]; PEOPLE],
    /// Where the camera shows everything.
    pub on_screen: Vec3,
}

/// The reference of somebody, by their index.
pub fn someone(index: usize) -> ReferenceKey {
    key(index as u32 + 1)
}

impl Scenery for Crowd {
    fn person(&self, person: ReferenceKey) -> Option<Person> {
        self.people.get(handle(person) as usize - 1).copied()
    }

    fn part(&self, owner: ReferenceKey, part: u32) -> Vec3 {
        self.parts[handle(owner) as usize - 1][part as usize]
    }

    fn on_screen(&self, _: Vec3) -> Vec3 {
        self.on_screen
    }
}

/// What the stand-ins answer.
#[derive(Debug, Default)]
struct Answers {
    crowd: Crowd,
    people: [usize; PEOPLE],
    /// Each node with the index of the one whose it is.
    owners: Vec<(usize, usize)>,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn answers<R>(action: impl FnOnce(&mut Answers) -> R) -> R {
    action(ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

fn person(memory: &Memory) -> Person {
    let index = memory.get::<u32>(own::HANDLE) as usize - 1;
    answers(|answers| answers.crowd.people[index])
}

/// How many of our units one of Havok has here.
const HAVOK: f32 = 69.991_25;

mod shot_stand_ins {
    use super::*;

    pub extern "win64" fn owner(node: usize) -> usize {
        answers(|answers| {
            let found = answers.owners.iter().find(|(address, _)| *address == node);
            found.map_or(0, |&(_, index)| answers.people[index])
        })
    }
    pub unsafe extern "win64" fn resolve(handle: *const u32, out: *mut *mut Memory) {
        // SAFETY: the game passes a handle and a place for a pointer.
        unsafe {
            let index = (*handle as usize).wrapping_sub(1);
            *out = answers(|answers| answers.people.get(index).copied().unwrap_or(0)) as *mut Memory;
            if let Some(person) = (*out).as_mut() {
                person.set(REFERENCES, person.get::<i32>(REFERENCES) + 1);
            }
        }
    }
    pub extern "win64" fn handle_of(out: &mut u32, person: Option<&Memory>) -> *const u32 {
        *out = person.map_or(0, |person| person.get(own::HANDLE));
        out
    }
    pub extern "win64" fn eyes(memory: &Memory, out: &mut Vec3) -> *const Vec3 {
        *out = person(memory).eyes;
        out
    }
    pub extern "win64" fn is_dead(memory: &Memory) -> bool {
        person(memory).is_dead
    }
    pub extern "win64" fn is_paired(_: usize, handle: &u32) -> bool {
        answers(|answers| answers.crowd.people[*handle as usize - 1].is_in_paired_animation)
    }
    pub extern "win64" fn is_moved(memory: &Memory) -> bool {
        person(memory).is_on_moving_object
    }
    /// Gives the process of somebody for the body that physics knows.
    pub extern "win64" fn body(process: &Memory) -> *const Memory {
        process
    }
    pub extern "win64" fn bounds(process: &Memory, out: &mut [[f32; 4]; 2]) -> bool {
        let Some(half) = person(process).half_size else { return false };
        *out = [[0.0; 4], (half * 2.0 / HAVOK).extend(0.0).to_array()];
        true
    }
    pub extern "win64" fn always() -> bool {
        true
    }
    pub extern "win64" fn on_screen(_: usize, _: &Vec3, x: &mut f32, y: &mut f32, z: &mut f32, _: f32) -> bool {
        [*x, *y, *z] = answers(|answers| answers.crowd.on_screen).to_array();
        true
    }
    /// Gives a model, whose path the game's database does not get to see.
    pub unsafe extern "win64" fn demand(_: *const u8, out: *mut usize, _: usize) -> u32 {
        // SAFETY: the game passes a place for a pointer to what has the model.
        unsafe { *out = MODEL.load(Ordering::Relaxed) };
        0
    }
}

/// What has the model of the shot.
static MODEL: AtomicUsize = AtomicUsize::new(0);

/// The functions that only shots call, or for which those of other tests give nothing useful here.
const FOR_SHOTS: [(usize, *const c_void); 13] = [
    (0x1_4040_8580, shot_stand_ins::owner as *const c_void),
    (0x1_4000_ab60, shot_stand_ins::resolve as *const c_void),
    (0x1_4000_a8a0, shot_stand_ins::handle_of as *const c_void),
    (0x1_4081_1870, shot_stand_ins::is_paired as *const c_void),
    (0x1_40e7_8eb0, shot_stand_ins::body as *const c_void),
    (0x1_41d8_10c0, shot_stand_ins::bounds as *const c_void),
    (0x1_41d8_0f50, shot_stand_ins::always as *const c_void),
    (0x1_40d7_2ae0, shot_stand_ins::is_moved as *const c_void),
    (0x1_41ba_dab0, shot_stand_ins::on_screen as *const c_void),
    (0x1_41c8_df60, shot_stand_ins::demand as *const c_void),
    (0x1_4282_01f0, nothing as *const c_void),
    (0x1_427d_70e0, nothing as *const c_void),
    (0x1_404a_59c0, nothing as *const c_void),
];

const CONTEXT: usize = 0x1_436e_b8d0;
const PLAYER_CAMERA: usize = 0x1_458c_eb28;

/// A new node of the game.
pub fn node(game: &Game) -> &'static mut Memory {
    let node = kept(Memory::new());
    // SAFETY: the signature of the constructor of `NiNode`, which is smaller than its place.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, u32)>(0x1_41b9_8920)(node, 4) };
    node.set(8, 0x100);
    node
}

/// The game's shots and ours.
struct BothShots<'a> {
    game: &'a Game,
    settings: ShotSettings,
    ours: Shots,
    people: [&'static mut Memory; PEOPLE],
    parts: [[&'static mut Memory; PARTS as usize]; PEOPLE],
    model: &'static mut Memory,
    camera: &'static mut Memory,
    form: &'static mut Memory,
    eye: &'static mut Memory,
    names: [usize; 3],
    crowd: Crowd,
}

/// The names of models. The game compares them without case.
const NAMES: [Option<&str>; 3] = [Some("Cameras\\Over.nif"), Some("Cameras\\Under.nif"), None];

impl<'a> BothShots<'a> {
    fn new(game: &'a Game, seed: u32) -> Self {
        let settings = made_up(game, seed, |_| true);
        let functions = functions(&[
            (0x3d8, shot_stand_ins::eyes as *const c_void),
            (0x600, shot_stand_ins::is_dead as *const c_void),
        ]);
        let people = std::array::from_fn(|index| {
            let [person, process] = [(); 2].map(|()| kept(Memory::new()));
            person.set(0, functions);
            person.set(0x1a, 0x41u8);
            person.set(REFERENCES, 0x100);
            person.set(0x300, process.address());
            for memory in [&mut *person, process] {
                memory.set(own::HANDLE, index as u32 + 1);
            }
            person
        });
        let parts = [(); PEOPLE].map(|()| [(); PARTS as usize].map(|()| node(game)));
        let model = node(game);
        let camera = kept(Memory::new());
        let [holder, form, eye, vats] = [(); 4].map(|()| kept(Memory::new()));
        holder.set(0x20, model.address());
        MODEL.store(holder.address(), Ordering::Relaxed);
        eye.set(0xf0, vats.address());
        form.set(0x20, Self::model_functions());
        // SAFETY: the signatures of the constructor of `NiCamera`, `NiNode::AttachChild`, the constructors of a
        // string and of what shots remember, and the addresses of pointers.
        let names = unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41ba_c3f0)(camera);
            camera.set(8, 0x100);
            let attach: unsafe extern "win64" fn(*const Memory, *const Memory, bool) = game.function(0x1_41b9_8a10);
            attach(model, camera, false);
            let context = kept(Memory::new());
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_404a_5bd0)(context);
            *game.global(CONTEXT) = context.address();
            *game.global(PLAYER_CAMERA) = eye.address();
            *game.global(place::WORLD_ROOT) = eye.address();
            let name: unsafe extern "win64" fn(*mut usize, *const u8) = game.function(0x1_41b4_1d40);
            NAMES.map(|text| {
                let mut string = 0usize;
                name(
                    &mut string,
                    text.map_or(c"".to_owned(), |text| std::ffi::CString::new(text).unwrap()).as_ptr().cast(),
                );
                string
            })
        };
        answers(|answers| {
            answers.people = people.each_ref().map(|person: &&mut Memory| person.address());
            let owned = parts.iter().enumerate();
            answers.owners = owned
                .flat_map(|(index, parts): (_, &[&mut Memory; 2])| {
                    parts.iter().map(move |part| (part.address(), index))
                })
                .collect();
        });
        Self {
            game,
            settings,
            ours: Shots::new(),
            people,
            parts,
            model,
            camera,
            form,
            eye,
            names,
            crowd: Crowd::default(),
        }
    }

    fn model_functions() -> usize {
        extern "win64" fn path() -> *const u8 {
            c"Cameras\\Over.nif".as_ptr().cast()
        }
        functions(&[(0x38, path as *const c_void)])
    }

    fn show(&mut self) {
        for (memory, person) in self.people.iter_mut().zip(&self.crowd.people) {
            memory.set(POSITION, person.position);
            memory.set(ANGLES + 8, person.heading);
        }
        for (nodes, places) in self.parts.iter_mut().zip(&self.crowd.parts) {
            for (node, place) in nodes.iter_mut().zip(places) {
                node.set(0xa0, *place);
            }
        }
        answers(|answers| answers.crowd = self.crowd.clone());
    }

    /// Calls a function of the game for the shot or for what all of them remember.
    fn call(&self, address: usize, first: usize, second: usize) {
        // SAFETY: the functions that the tests name take at most two pointers.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, usize)>(address)(first, second) };
    }

    fn begin(&mut self, shot: &CameraShot, name: usize, cast: Cast, dialogue: Option<ForDialogue>) {
        let CameraShot { action, location, target, flags, time_factors, time, .. } = *shot;
        self.form.set(0x28, self.names[name]);
        self.form.set(0x60, [action, location, target, flags]);
        self.form.set(0x70, (time_factors, time));
        self.form.set(0x84, [shot.target_between, shot.near_distance, shot.location_spring, shot.target_spring]);
        self.form.set(0x94, shot.rotation);
        self.ours.begin(shot, cast, dialogue);
        let person = |key: Option<ReferenceKey>| key.map_or(0, |key| self.people[handle(key) as usize - 1].address());
        let ForDialogue { border, spring } = dialogue.unwrap_or(ForDialogue { border: 0.0, spring: 0.0 });
        let user = if dialogue.is_some() { 2 } else { 1 };
        // SAFETY: the signature of `BGSCameraShot::InitCamera`.
        unsafe {
            type Begin = unsafe extern "win64" fn(*const Memory, usize, usize, f32, u32, f32, f32);
            self.game.function::<Begin>(0x1_404a_3100)(
                &*self.form,
                person(cast.attacker),
                person(cast.target),
                0.0,
                user,
                border,
                spring,
            );
        }
    }

    /// The node for an anchor. A new one for each place, as the game has none for it.
    fn node(&self, anchor: Option<Anchor>) -> usize {
        match anchor {
            Some(Anchor::Part { owner, part }) => self.parts[handle(owner) as usize - 1][part as usize].address(),
            Some(Anchor::Place(place)) => {
                let node = node(self.game);
                node.set(0xa0, place);
                node.address()
            }
            None => 0,
        }
    }

    fn frame(
        &mut self,
        shot: &CameraShot,
        recorded: &Recorded,
        impact: Option<Vec3>,
        seconds: f32,
    ) -> Result<(), String> {
        self.show();
        let Shown { camera, target, angles } =
            self.ours.update(&self.settings, shot, recorded, &self.crowd, impact, seconds);
        let turn = recorded.turn.unwrap_or(Mat3::IDENTITY);
        let pose = Transform { rotation: turn, translation: recorded.position, scale: 1.0 };
        self.camera.set_transform(0x30, &pose);
        let sides = recorded.sides.unwrap_or(Vec2::ONE);
        self.camera.set(0x160, [-sides.x, sides.x, sides.y, -sides.y]);
        let mut theirs = Vec3::ZERO;
        self.eye.set(0xf0, self.eye.get::<usize>(0xf0));
        // SAFETY: the signatures of `BGSCameraShot::Update` and `BGSCameraShot::GetTargetPos`, and the addresses of
        // the game's time and of what the shots remember.
        unsafe {
            *self.game.global(place::REAL_SECONDS) = seconds;
            (**self.game.global::<*mut Memory>(CONTEXT)).set(0x128, i8::from(recorded.turn.is_some()));
            let impact = impact.unwrap_or(Vec3::MAX);
            self.game.function::<unsafe extern "win64" fn(*const Memory, f32, &Vec3)>(0x1_404a_4050)(
                &*self.form,
                0.0,
                &impact,
            );
            self.game.function::<unsafe extern "win64" fn(*const Memory, &mut Vec3)>(0x1_404a_51e0)(
                &*self.form,
                &mut theirs,
            );
        }
        let mut wrong = Vec::new();
        let mut compare = |what: &str, ours: Vec3, theirs: Vec3, tolerance: f32| {
            if (ours - theirs).abs().max_element() > tolerance * theirs.abs().max_element().max(100.0) || ours.is_nan()
            {
                wrong.push(format!("{what}: {ours} here, {theirs} in the game"));
            }
        };
        compare("what it looks at", target, theirs, 1e-5);
        // SAFETY: the state for V.A.T.S. was made here.
        let vats = unsafe { &*self.eye.get::<*const Memory>(0xf0) };
        let theirs: Vec3 = vats.get(0x30);
        // The game goes from a matrix to angles by approximations.
        compare("how it is turned", angles, theirs, 1e-6);
        if let Some((position, width)) = camera {
            compare("where it is", position, vats.get(0x3c), 1e-5);
            // SAFETY: the setting for who sees without a shot's own width.
            let usual = self.settings_width();
            compare("the width", Vec3::splat(width.unwrap_or(usual)), Vec3::splat(self.eye.get(0x168)), 1e-6);
        }
        if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
    }

    fn settings_width(&self) -> f32 {
        f4_gameplay::camera::field_of_view::Widths::default().world
    }
}

fn anchor(walk: &mut Walk) -> Option<Anchor> {
    match walk.random.below(8) {
        0 => Some(Anchor::Place(walk.vector(300.0))),
        _ => Some(Anchor::Part {
            owner: someone(walk.random.below(PEOPLE as u32) as usize),
            part: walk.random.below(PARTS),
        }),
    }
}

fn made_up_shot(walk: &mut Walk) -> CameraShot {
    let random = &mut walk.random;
    let mut spring = || if random.below(3) == 0 { 0.0 } else { random.between(0.5, 30.0) };
    let (location_spring, target_spring) = (spring(), spring());
    CameraShot {
        location: [CameraShot::ATTACKER, CameraShot::TARGET][random.below(2) as usize],
        target: [CameraShot::ATTACKER, CameraShot::TARGET][random.below(2) as usize],
        flags: random.below(0x100),
        target_between: if random.below(4) == 0 { random.between(5.0, 90.0) } else { 0.0 },
        location_spring,
        target_spring,
        rotation: [(); 3].map(|()| random.between(-20.0, 20.0)),
        ..CameraShot::default()
    }
}

#[test]
#[ignore = "needs the game's executable in private/"]
fn shots_follow_people() {
    let mut game = prepared();
    let mut replaced: Vec<[u8; 12]> = Vec::new();
    for (address, function) in FOR_SHOTS {
        // SAFETY: the start of a function, which is put back below, and stand-ins with the same signatures.
        unsafe {
            replaced.push(*game.global(address));
            game.replace(address, function);
        }
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for seed in 0..40 {
            follow_people(&game, seed);
        }
    }));
    for ((address, _), start) in FOR_SHOTS.into_iter().zip(replaced) {
        // SAFETY: this is what was there before.
        unsafe { *game.global(address) = start };
    }
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

fn follow_people(game: &Game, seed: u32) {
    let mut both = BothShots::new(game, seed);
    let mut walk = Walk::new(seed);
    for person in &mut both.crowd.people {
        person.position = walk.vector(300.0);
        person.half_size = walk.chance(60).then(|| walk.vector(60.0).abs());
        person.is_on_moving_object = walk.chance(20);
    }
    let mut has_ended = true;
    for number in 0..8 {
        let shot = CameraShot { ..made_up_shot(&mut walk) };
        let name = walk.random.below(NAMES.len() as u32) as usize;
        // Without a model, the last one goes on. It has to be there.
        let name = if has_ended { name % 2 } else { name };
        let cast = [(); 2].map(|()| {
            let index = walk.random.below(PEOPLE as u32 + 1) as usize;
            (index < PEOPLE).then(|| someone(index))
        });
        let dialogue = walk.chance(50).then(|| ForDialogue {
            border: if walk.chance(70) { 0.2 } else { 0.0 },
            spring: walk.random.between(1.0, 10.0),
        });
        let mut shot = shot;
        shot.model.path = NAMES[name].map(String::from);
        both.show();
        both.begin(&shot, name, Cast { attacker: cast[0], target: cast[1] }, dialogue);
        let (at, looks_at) = (anchor(&mut walk), anchor(&mut walk).filter(|_| number % 5 != 4));
        let nodes = [at, looks_at].map(|anchor| both.node(anchor));
        both.ours.stand_at(&shot, at, &both.crowd);
        both.call(0x1_404a_3530, both.form.address(), nodes[0]);
        both.ours.look_at(&shot, looks_at, &both.crowd);
        both.call(0x1_404a_38a0, both.form.address(), nodes[1]);
        both.ours.changes_width = walk.chance(80);
        both.call(0x1_404a_5600, usize::from(both.ours.changes_width), 0);
        let has_turn = walk.chance(50);
        let velocities = [(); PEOPLE].map(|()| walk.vector(5.0));
        for frame in 0..60 {
            for (index, person) in both.crowd.people.iter_mut().enumerate() {
                person.position += velocities[index];
                person.heading += 0.02;
                person.eyes = person.position + Vec3::Z * 110.0 + walk.vector(1.0);
                person.is_dead = walk.chance(10);
                person.is_in_paired_animation = seed % 4 == 0 && frame == 40;
                for part in &mut both.crowd.parts[index] {
                    *part = person.position + walk.vector(40.0);
                }
            }
            both.crowd.on_screen = walk.vector(0.2) + Vec3::new(0.35, 0.5, 0.15);
            let recorded = Recorded {
                position: Vec3::new(20.0, -90.0, 30.0) + walk.vector(3.0) + Vec3::Y * frame as f32,
                turn: has_turn.then(|| walk.rotation(0.3)),
                sides: Some(Vec2::new(0.7, 0.4) + 0.001 * frame as f32),
            };
            let impact = walk.chance(20).then(|| walk.vector(200.0));
            let seconds = walk.random.between(0.005, 0.04);
            if let Err(error) = both.frame(&shot, &recorded, impact, seconds) {
                panic!("seed {seed}, shot {number}, frame {frame}, {at:?} {looks_at:?} {dialogue:?} {shot:?}\n{error}");
            }
        }
        has_ended = walk.chance(50);
        if has_ended {
            both.ours.end();
            both.call(0x1_404a_3510, 0, 0);
        }
        if walk.chance(20) {
            both.ours.forget();
            both.call(0x1_404a_55c0, 0, 0);
        }
        if walk.chance(20) {
            both.ours.forget_direction();
            both.call(0x1_404a_55e0, 0, 0);
        }
    }
}
