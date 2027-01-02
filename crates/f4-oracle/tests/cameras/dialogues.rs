//! The view of dialogues: the game's own `DialogueCameraState` with its paths and shots, for made-up scenes.

use std::{cell::RefCell, collections::BTreeMap, ffi::CString};

use f4_forms::{FormId, Link, camera::CameraShot, condition::Conditions, store::Forms};
use f4_gameplay::camera::{
    dialogue::{self, Cue, DialogueSettings, Director, Scene, Set, StepBack, Talk, TopicMenu, Voice},
    path::CameraPaths,
    shot::{Cast, Part, Person, Recorded, Scenery},
};

use super::{
    path_choice::{self, FOR_PATHS, OBJECTS, PATH_CONDITIONS, SHOT_CONDITIONS, find_form},
    shots::{CONTEXT, PLAYER_CAMERA, node},
    *,
};

/// Everybody, by the numbers of the game's handles. Two of the numbers are for other tests.
const COUNT: usize = 5;
/// The only one of them who is a thing that talks.
const THING: usize = 4;
/// The parts of somebody, by the game's numbers, and then the whole.
const PARTS: [Part; 6] = [Part::Torso, Part::Head, Part::Eye, Part::LookAt, Part::OtherHead, Part::Whole];

/// What goes on in a dialogue, for both sides.
#[derive(Clone, Debug, Default)]
struct Around {
    people: [Option<Person>; COUNT],
    voices: [Option<Voice>; COUNT],
    /// The parts of everybody, as far as they have them.
    parts: [[Option<Vec3>; 6]; COUNT],
    on_screen: Vec3,
    /// Who takes part in each scene, and who speaks to whom.
    scenes: [SceneNow; 3],
    /// Which scene the player is in.
    current: usize,
    /// The shots whose model is there, by their numbers.
    films: Vec<u32>,
    /// Which conditions are true for whom.
    truth: u32,
}

#[derive(Clone, Debug, Default)]
struct SceneNow {
    actors: Vec<u32>,
    speaker: u32,
    listener: u32,
}

/// Where the model of a shot has the camera at a time.
fn pose(shot: u32, time: f32) -> Recorded {
    let angle = time * 0.3 + shot as f32;
    Recorded {
        position: Vec3::new(angle.sin() * 30.0, -90.0 + time, 30.0 + angle.cos() * 10.0),
        turn: shot.is_multiple_of(2).then(|| Mat3::from_euler(EulerRot::XYZ, 0.1, angle.sin() * 0.1, 0.05)),
        sides: Some(Vec2::new(0.7, 0.4) + 0.01 * angle.cos()),
    }
}

/// Whether something is true for two people. Any mixture of the numbers does.
fn mixed(truth: u32, which: u32, [attacker, target]: [u32; 2]) -> bool {
    let mixed = (truth ^ which.wrapping_mul(0x9e37_79b9) ^ attacker.wrapping_mul(77) ^ target.wrapping_mul(1313))
        .wrapping_mul(0x85eb_ca6b);
    // The game does not get along without the path for when no other fits.
    which == CameraPaths::FALLBACK.0 || (mixed >> 24) % 10 < 7
}

/// The same for the Rust, with the places of all conditions and their numbers.
struct Ours<'a> {
    around: &'a Around,
    conditions: &'a [(*const Conditions, u32)],
}

impl Scenery for Ours<'_> {
    fn person(&self, person: ReferenceKey) -> Option<Person> {
        self.around.people[handle(person) as usize]
    }

    fn part(&self, owner: ReferenceKey, part: Part) -> Option<Vec3> {
        let parts = self.around.parts[handle(owner) as usize];
        // A thing has the point that one looks at where people have their bodies.
        let is_thing = self.around.people[handle(owner) as usize].is_none_or(|person| person.eye_height.is_none());
        let part = match part {
            Part::LookAtNode if is_thing => Part::Torso,
            Part::Torso if is_thing => return None,
            part => part,
        };
        parts[PARTS.iter().position(|&other| other == part)?]
    }

    fn on_screen(&self, _: Vec3) -> Vec3 {
        self.around.on_screen
    }
}

impl dialogue::Surroundings for Ours<'_> {
    fn voice(&self, person: ReferenceKey) -> Option<Voice> {
        self.around.voices[handle(person) as usize]
    }

    fn holds(&self, conditions: &Conditions, cast: Cast) -> bool {
        let which = self.conditions.iter().find(|(place, _)| ptr::eq(*place, conditions)).unwrap().1;
        mixed(self.around.truth, which, [cast.attacker, cast.target].map(|person| person.map_or(0, handle)))
    }

    fn recorded(&self, shot: Link<CameraShot>, time: f32) -> Option<Recorded> {
        self.around.films.contains(&shot.id.0).then(|| pose(shot.id.0, time))
    }
}

/// What the stand-ins answer, and what they were told.
#[derive(Default)]
struct Answers {
    around: Around,
    people: [usize; COUNT],
    /// The node of each part of everybody.
    parts: [[usize; 6]; COUNT],
    scenes: [usize; 3],
    conditions: Vec<(usize, u32)>,
    /// For each model: what has its path, what has the model, its node and its camera, the shot, and when it began.
    films: Vec<Film>,
    cues: Vec<Cue>,
    /// How the player got away from somebody who was too close.
    steps: Vec<StepBack>,
    /// Whether the game has just asked where the player is, which comes before it finds that they are too close.
    looks_at_player: bool,
    walks_freely: bool,
    is_seated: bool,
    movement: usize,
    controller: usize,
}

#[derive(Clone, Copy, Debug)]
struct Film {
    path: usize,
    holder: usize,
    node: usize,
    camera: usize,
    shot: u32,
    start: f32,
}

thread_local! {
    static ANSWERS: RefCell<Answers> = RefCell::default();
}

fn answers<R>(action: impl FnOnce(&mut Answers) -> R) -> R {
    ANSWERS.with_borrow_mut(action)
}

fn tell(cue: Cue) {
    answers(|answers| answers.cues.push(cue));
}

fn number(memory: &Memory) -> usize {
    memory.get::<u32>(own::HANDLE) as usize
}

/// Whether one can stand at a place. Any mixture of the numbers does.
fn is_good(place: Vec3) -> bool {
    !(place.x.abs() as u32).is_multiple_of(3)
}

/// A node of somebody, or nothing.
fn node_of(person: usize, part: usize) -> usize {
    answers(|answers| answers.around.parts[person][part].map_or(0, |_| answers.parts[person][part]))
}

mod answer {
    use super::*;

    pub extern "win64" fn owner(node: usize) -> usize {
        answers(|answers| {
            let found = answers.parts.iter().position(|parts| parts.contains(&node));
            found.map_or(0, |person| answers.people[person])
        })
    }
    pub unsafe extern "win64" fn resolve(handle: *const u32, out: *mut *mut Memory) -> bool {
        // SAFETY: the game passes a handle and a place for a pointer.
        unsafe {
            *out = answers(|answers| answers.people[*handle as usize]) as *mut Memory;
            let Some(person) = (*out).as_mut() else { return false };
            person.set(REFERENCES, person.get::<i32>(REFERENCES) + 1);
        }
        true
    }
    pub extern "win64" fn handle_of(out: &mut u32, person: Option<&Memory>) -> *const u32 {
        *out = person.map_or(0, |person| person.get(own::HANDLE));
        out
    }
    pub extern "win64" fn eyes(memory: &Memory, out: &mut Vec3) -> *const Vec3 {
        *out = answers(|answers| answers.around.people[number(memory)]).unwrap_or_default().eyes;
        out
    }
    pub extern "win64" fn name(_: usize) -> *const u8 {
        c"somebody".as_ptr().cast()
    }
    pub extern "win64" fn name_of_event(event: *const u8) -> *const u8 {
        event.wrapping_add(0x100)
    }
    pub extern "win64" fn is_dead(_: usize) -> bool {
        false
    }
    pub extern "win64" fn whole(memory: &Memory) -> usize {
        node_of(number(memory), 5)
    }
    pub extern "win64" fn part(memory: &Memory, part: &u32) -> usize {
        let index = match part {
            0..=3 => *part as usize,
            5 => 4,
            part => panic!("part {part}"),
        };
        node_of(number(memory), index)
    }
    /// Other views look for the camera's target in the same way.
    pub extern "win64" fn look_at_node(whole: usize) -> usize {
        let is_thing = answers(|answers| answers.parts[THING].contains(&whole));
        if is_thing { node_of(THING, 0) } else { stage(|stage| stage.target) }
    }
    pub extern "win64" fn is_paired(_: usize, handle: &u32) -> bool {
        answers(|answers| answers.around.people[*handle as usize]).unwrap_or_default().is_in_paired_animation
    }
    pub extern "win64" fn is_moved(memory: &Memory) -> bool {
        answers(|answers| answers.around.people[number(memory)]).unwrap_or_default().is_on_moving_object
    }
    pub extern "win64" fn no_body(_: usize) -> usize {
        0
    }
    pub extern "win64" fn on_screen(_: usize, _: &Vec3, x: &mut f32, y: &mut f32, z: &mut f32) {
        [*x, *y, *z] = answers(|answers| answers.around.on_screen).to_array();
    }
    pub extern "win64" fn is_true(conditions: usize, attacker: Option<&Memory>, target: Option<&Memory>) -> bool {
        answers(|answers| {
            let which = answers.conditions.iter().find(|(place, _)| *place == conditions).unwrap().1;
            let cast = [attacker, target].map(|person| person.map_or(0, |person| number(person) as u32));
            mixed(answers.around.truth, which, cast)
        })
    }

    pub extern "win64" fn current_scene(_: usize) -> usize {
        answers(|answers| answers.scenes.get(answers.around.current).copied().unwrap_or(0))
    }
    fn scene<R>(scene: usize, action: impl FnOnce(&SceneNow) -> R) -> R {
        answers(|answers| {
            let index = answers.scenes.iter().position(|&other| other == scene).unwrap();
            action(&answers.around.scenes[index])
        })
    }
    pub extern "win64" fn speaker(of: usize, out: &mut u32) -> *const u32 {
        *out = scene(of, |scene| scene.speaker);
        out
    }
    pub extern "win64" fn listener(of: usize, out: &mut u32) -> *const u32 {
        *out = scene(of, |scene| scene.listener);
        out
    }
    pub extern "win64" fn place_in_scene(of: usize, person: &Memory) -> i32 {
        scene(of, |scene| scene.actors.iter().position(|&actor| actor as usize == number(person)))
            .map_or(-1, |place| place as i32)
    }
    /// The list of actors is where the test has put it. The numbers of actors are those of their handles.
    pub extern "win64" fn actors(of: &Memory) -> *const Memory {
        of.get(own::HEADING)
    }
    pub extern "win64" fn alias(_: usize, out: &mut u32, number: u32) -> *const u32 {
        *out = number;
        out
    }

    pub extern "win64" fn face(_: usize, person: &Memory) -> usize {
        person.get(own::BODY)
    }
    pub extern "win64" fn greeting(process: &Memory) -> *const Memory {
        let voice = answers(|answers| answers.around.voices[number(process)]);
        if voice.is_some_and(|voice| voice.line.is_some()) { process } else { ptr::null() }
    }
    pub extern "win64" fn line(process: &Memory) -> usize {
        answers(|answers| answers.around.voices[number(process)]).and_then(|voice| voice.line).unwrap_or(0) as usize
    }

    pub extern "win64" fn is_seated() -> bool {
        answers(|answers| answers.is_seated)
    }
    pub extern "win64" fn position(person: &Memory) -> *const u8 {
        answers(|answers| answers.looks_at_player = true);
        ptr::from_ref(person).cast::<u8>().wrapping_add(POSITION)
    }
    /// Only asked after where the player is if they are too close to somebody, when that is measured exactly.
    pub extern "win64" fn length(way: &mut Vec3) -> f32 {
        let length = way.length();
        *way = way.normalize_or_zero();
        if answers(|answers| std::mem::take(&mut answers.looks_at_player)) {
            tell(Cue::StepBack(key(PLAYER)));
        }
        length
    }
    pub extern "win64" fn is_good_place(_: usize, place: &Vec3) -> bool {
        is_good(*place)
    }
    pub extern "win64" fn put(_: usize, place: &Vec3) {
        answers(|answers| answers.steps.push(StepBack::To(*place)));
    }
    pub extern "win64" fn walk(_: usize, _: usize, distance: f32) {
        answers(|answers| answers.steps.push(StepBack::Walk(distance)));
    }
    pub extern "win64" fn movement(_: usize) -> *const usize {
        answers(|answers| answers.movement) as *const usize
    }
    pub extern "win64" fn walks_freely(_: usize) -> bool {
        answers(|answers| answers.walks_freely)
    }

    pub extern "win64" fn talk_to(_: usize, person: &Memory) {
        tell(Cue::TalkTo(key(number(person) as u32)));
    }
    pub extern "win64" fn turn_to(_: usize, person: &Memory) {
        tell(Cue::TurnTo(key(number(person) as u32)));
    }
    pub extern "win64" fn release() {
        tell(Cue::ReleasePlayer);
    }
    pub extern "win64" fn stop(_: usize, resumes: bool) {
        tell(Cue::Stop { resumes });
    }
    pub extern "win64" fn first_person() {
        tell(Cue::FirstPerson);
    }
    pub extern "win64" fn picture(state: &Memory) {
        let form = state.get::<usize>(0x148);
        let shot =
            OBJECTS.with_borrow(|objects| objects.iter().find(|(_, object)| **object == form).map(|(id, _)| *id));
        tell(Cue::Shot(Link::new(FormId(shot.unwrap()))));
    }

    /// The path of a model is the place where the shot has it.
    pub extern "win64" fn path(model: usize) -> usize {
        model
    }
    pub unsafe extern "win64" fn demand(path: usize, out: *mut usize) -> u32 {
        answers(|answers| {
            let Some(film) = answers.films.iter().find(|film| film.path == path) else { return 1 };
            if !answers.around.films.contains(&film.shot) {
                return 1;
            }
            // SAFETY: the game passes a place for a pointer to what has the model.
            unsafe { *out = film.holder };
            0
        })
    }
    pub extern "win64" fn set_phase(node: usize, phase: f32) {
        answers(|answers| {
            answers.films.iter_mut().filter(|film| film.node == node).for_each(|film| film.start = phase);
        });
    }
    /// Updates a node: the camera in a model moves, and others are where they are in their parent.
    pub unsafe extern "win64" fn update(node: *mut Memory, time: &f32) {
        // SAFETY: nodes of the game, which the test has made in larger places.
        unsafe {
            let film = answers(|answers| answers.films.iter().find(|film| film.node == node.addr()).copied());
            let Some(film) = film else {
                let local: [f32; 16] = (*node).get(0x30);
                return (*node).set(0x70, local);
            };
            let Recorded { position, turn, sides } = pose(film.shot, *time + film.start);
            let place = Transform { rotation: turn.unwrap_or(Mat3::IDENTITY), translation: position, scale: 1.0 };
            let camera = &mut *(film.camera as *mut Memory);
            camera.set_transform(0x30, &place);
            camera.set_transform(0x70, &place);
            let sides = sides.unwrap_or(Vec2::ONE);
            camera.set(0x160, [-sides.x, sides.x, sides.y, -sides.y]);
        }
    }
    /// What moves the camera of a model, if that turns it: the same object is all that the game asks for.
    pub extern "win64" fn controller(node: usize) -> usize {
        answers(|answers| {
            let film = answers.films.iter().find(|film| film.node == node);
            film.and_then(|film| pose(film.shot, 0.0).turn).map_or(0, |_| answers.controller)
        })
    }
    pub extern "win64" fn itself(controller: usize) -> usize {
        controller
    }
    pub extern "win64" fn no_kind(_: usize) -> usize {
        0
    }
}

const FOR_DIALOGUES: [(usize, *const c_void); 55] = [
    // The game takes a node for the last one if it is at the same place in memory. Here, no place is used again.
    (0x1_41b0_f2e0, nothing as *const c_void),
    (0x1_401c_8980, stand_ins::always as *const c_void),
    (0x1_4040_8790, nothing as *const c_void),
    (0x1_4040_8580, answer::owner as *const c_void),
    (0x1_4000_ab60, answer::resolve as *const c_void),
    (0x1_4000_ac90, answer::resolve as *const c_void),
    (0x1_4000_a8a0, answer::handle_of as *const c_void),
    (0x1_40ca_5ac0, answer::part as *const c_void),
    (0x1_41c9_3980, answer::look_at_node as *const c_void),
    (0x1_4081_1870, answer::is_paired as *const c_void),
    (0x1_40d7_2ae0, answer::is_moved as *const c_void),
    (0x1_40e7_8eb0, answer::no_body as *const c_void),
    (0x1_41ba_dab0, answer::on_screen as *const c_void),
    (0x1_4072_af80, answer::is_true as *const c_void),
    (0x1_4058_e560, answer::speaker as *const c_void),
    (0x1_4058_e640, answer::listener as *const c_void),
    (0x1_4058_f5e0, answer::place_in_scene as *const c_void),
    (0x1_4058_cb40, answer::actors as *const c_void),
    (0x1_405d_cf60, answer::alias as *const c_void),
    (0x1_40e7_03c0, answer::face as *const c_void),
    (0x1_40e3_ab30, answer::greeting as *const c_void),
    (0x1_40ca_0c20, answer::line as *const c_void),
    (0x1_40d7_9b00, answer::is_seated as *const c_void),
    (0x1_40d7_04e0, answer::position as *const c_void),
    (0x1_4010_d960, answer::length as *const c_void),
    (0x1_41d9_8730, answer::is_good_place as *const c_void),
    (0x1_40fe_8410, answer::walk as *const c_void),
    (0x1_40d7_3a00, stand_ins::always as *const c_void),
    (0x1_40d7_2190, nothing as *const c_void),
    (0x1_40d7_d980, nothing as *const c_void),
    (0x1_40da_dbf0, answer::movement as *const c_void),
    (0x1_40ca_3c30, answer::talk_to as *const c_void),
    (0x1_40ea_2360, answer::turn_to as *const c_void),
    (0x1_40f2_8ce0, answer::release as *const c_void),
    (0x1_40ea_38b0, answer::stop as *const c_void),
    (0x1_4124_a230, answer::first_person as *const c_void),
    (0x1_4083_c1c0, answer::picture as *const c_void),
    (0x1_41c8_df60, answer::demand as *const c_void),
    (0x1_401c_f7c0, answer::set_phase as *const c_void),
    (0x1_41ba_3be0, answer::update as *const c_void),
    (0x1_41b9_7e00, answer::controller as *const c_void),
    (0x1_40da_eec0, nothing as *const c_void),
    (0x1_4285_7300, nothing as *const c_void),
    (0x1_4285_1180, nothing as *const c_void),
    (0x1_4282_01f0, nothing as *const c_void),
    (0x1_427d_70e0, nothing as *const c_void),
    (0x1_40a4_ff00, nothing as *const c_void),
    (0x1_412b_9ec0, nothing as *const c_void),
    (0x1_41b2_0c40, nothing as *const c_void),
    (0x1_41b2_0a70, nothing as *const c_void),
    (0x1_41b2_1ea0, nothing as *const c_void),
    (0x1_40f0_a200, nothing as *const c_void),
    (0x1_427b_02e0, nothing as *const c_void),
    (0x1_409e_6090, nothing as *const c_void),
    (0x1_4039_6340, nothing as *const c_void),
];

/// What saves and loads the game, which the end of a dialogue asks whether it is busy.
/// `fDialogueCameraSkipShortLineCameraTimer`.
const SHORT_LINES: usize = 0x1_4374_d1d8;
const SAVES: usize = 0x1_45a7_3360;
const START_DIALOGUE: usize = 0x1_4124_ac60;
const END_DIALOGUE: usize = 0x1_4124_ad90;
/// The action of the first path and of the first shot.
const SHOTS: u32 = 0x800;
const PATHS: u32 = 0x900;

/// Shots in the order of their actions, and paths that have some of them.
fn made_up(walk: &mut Walk) -> Vec<u8> {
    let mut file = path_choice::record(b"TES4", 0, 1, &[(b"HEDR", &[0; 12])]);
    let count = 14;
    let mut actions: Vec<u32> = (0..count).map(|_| [0, 1, 1, 2, 2, 2][walk.random.below(6) as usize]).collect();
    actions.sort_unstable();
    for (number, action) in actions.iter().enumerate() {
        let person = |walk: &mut Walk| [CameraShot::ATTACKER, CameraShot::TARGET][walk.random.below(2) as usize];
        let (at, target) = (person(walk), person(walk));
        // Only few that do not move along: of those, the game does not even say where they are.
        let flags = walk.random.below(0x100) & !8 | u32::from(walk.chance(3)) << 3 | u32::from(!walk.chance(10));
        let random = &mut walk.random;
        let times = [random.between(0.3, 3.0), if random.below(2) == 0 { 0.0 } else { random.between(0.1, 1.5) }];
        let between = if random.below(6) == 0 { random.between(5.0, 90.0) } else { 0.0 };
        let springs = [(); 2].map(|()| if random.below(3) == 0 { 0.0 } else { random.between(0.5, 30.0) });
        let turn = [(); 3].map(|()| random.between(-20.0, 20.0));
        let numbers = [&[1.0; 3][..], &times, &[between, 0.0], &springs, &turn].concat();
        let data: Vec<u8> = [*action, at, target, flags]
            .iter()
            .map(|number| number.to_le_bytes())
            .chain(numbers.iter().map(|number| number.to_le_bytes()))
            .flatten()
            .collect();
        let name = CString::new(format!("Cameras\\{number}.nif")).unwrap();
        let model: (&[u8; 4], &[u8]) = (b"MODL", name.as_bytes_with_nul());
        let fields = if walk.chance(92) { vec![model, (b"DATA", &data)] } else { vec![(b"DATA", &data[..])] };
        file.extend(path_choice::record(b"CAMS", SHOTS + number as u32, 0, &fields));
    }
    // The path for when no other fits is the only one with that number.
    for path in [CameraPaths::FALLBACK.0, PATHS, PATHS + 1, PATHS + 2, PATHS + 3] {
        let shots: Vec<[u8; 4]> = (0..count)
            .filter(|shot| walk.chance(50) || path == CameraPaths::FALLBACK.0 && *shot == 5)
            .map(|shot| (SHOTS + shot).to_le_bytes())
            .collect();
        let mut fields: Vec<(&[u8; 4], &[u8])> = vec![(b"DATA", &[0])];
        fields.extend(shots.iter().map(|shot| (b"SNAM", &shot[..])));
        file.extend(path_choice::record(b"CPTH", path, 0, &fields));
    }
    file
}

/// What the scene and the player do.
#[derive(Clone, Copy)]
struct Mood {
    /// The flags of the scene, for whether it is paused and whether it allows a camera.
    flags: [u32; 2],
    walks_freely: bool,
    is_seated: bool,
}

impl Mood {
    fn change(&mut self, walk: &mut Walk) {
        if walk.chance(1) {
            self.flags[0] ^= 1 << 2;
        }
        if walk.chance(1) || self.flags[0] != 0 && walk.chance(20) {
            self.flags = [0, if walk.chance(90) { 1 << 5 } else { 1 << 5 | 1 << 11 }];
        }
        self.walks_freely ^= walk.chance(5);
        self.is_seated ^= walk.chance(2);
    }
}

/// A dialogue on both sides.
struct BothTalk<'a> {
    forms: &'static Forms,
    paths: CameraPaths,
    settings: DialogueSettings,
    director: Director,
    conditions: Vec<(*const Conditions, u32)>,
    around: Around,
    menu: TopicMenu,
    menu_memory: &'static mut Memory,
    scenes: [&'static mut Memory; 3],
    actors: [&'static mut Memory; 3],
    game: &'a Game,
}

/// The conditions of forms with the numbers of these, for both sides.
type Places = (Vec<(*const Conditions, u32)>, Vec<(usize, u32)>);

/// Gives the game all that is in the forms of shots, and a model for each of them that names one.
fn show_shots(game: &Game, forms: &Forms) -> (Vec<Film>, Places) {
    let model = functions(&[(0x38, answer::path as *const c_void)]);
    let mut films = Vec::new();
    let mut conditions = Vec::new();
    let mut places = Vec::new();
    for form in &forms.camera_shots {
        let object = find_form(form.id.0) as *mut Memory;
        // SAFETY: the object that was just made for the form.
        let object = unsafe { &mut *object };
        let shot = &form.data;
        object.set(0x20, model);
        object.set(0x60, [shot.action, shot.location, shot.target, shot.flags]);
        object.set(0x70, (shot.time_factors, shot.time));
        object.set(0x84, [shot.target_between, shot.near_distance, shot.location_spring, shot.target_spring]);
        object.set(0x94, shot.rotation);
        if let Some(path) = &shot.model.path {
            let [camera, holder] = [(); 2].map(|()| kept(Memory::new()));
            let node = node(game);
            holder.set(0x20, node.address());
            let path = CString::new(path.as_str()).unwrap();
            // SAFETY: the signatures of the constructors of `NiCamera` and of a string, and `NiNode::AttachChild`.
            unsafe {
                game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41ba_c3f0)(camera);
                camera.set(8, 0x100);
                let attach: unsafe extern "win64" fn(*const Memory, *const Memory, bool) = game.function(0x1_41b9_8a10);
                attach(node, camera, false);
                let name: unsafe extern "win64" fn(*mut u8, *const u8) = game.function(0x1_41b4_1d40);
                name(ptr::from_mut(object).cast::<u8>().add(0x28), path.as_ptr().cast());
            }
            films.push(Film {
                path: object.address() + 0x20,
                holder: holder.address(),
                node: node.address(),
                camera: camera.address(),
                shot: form.id.0,
                start: 0.0,
            });
        }
        conditions.push((ptr::from_ref(&shot.conditions), form.id.0));
        places.push((object.address() + SHOT_CONDITIONS, form.id.0));
    }
    for form in &forms.camera_paths {
        conditions.push((ptr::from_ref(&form.data.conditions), form.id.0));
        places.push((find_form(form.id.0) + PATH_CONDITIONS, form.id.0));
    }
    (films, (conditions, places))
}

/// Gives everybody the functions that only dialogues ask for.
fn let_people_talk(both: &Both<'_>) {
    let asked: [(usize, *const c_void); 8] = [
        (0x650, answer::put as *const c_void),
        (0x280, nothing as *const c_void),
        (0x1d0, answer::name as *const c_void),
        (0x470, stand_ins::always as *const c_void),
        (0x2e0, answer::current_scene as *const c_void),
        (0x458, answer::whole as *const c_void),
        (0x3d8, answer::eyes as *const c_void),
        (0x600, answer::is_dead as *const c_void),
    ];
    for (offset, function) in asked {
        // SAFETY: the table of functions that the test has made for everybody.
        unsafe { *((both.people[1].get::<usize>(0) + offset) as *mut *const c_void) = function };
    }
    for person in &both.people {
        let index = person.get::<u32>(own::HANDLE);
        // SAFETY: the process was made for this person.
        unsafe { (*person.get::<*mut Memory>(0x300)).set(own::HANDLE, index) };
    }
}

impl<'a> BothTalk<'a> {
    fn new(both: &Both<'a>, walk: &mut Walk, seed: u32) -> Self {
        let game = both.game;
        let forms: &'static Forms = Box::leak(Box::new(path_choice::load(&made_up(walk))));
        path_choice::show(game, forms);
        let mut settings: DialogueSettings =
            super::made_up(game, seed, |it: &DialogueSettings| it.turn_back_time > 1.0);
        if seed % 4 == 1 {
            // So little that it ends here.
            settings.short_lines = walk.random.between(0.1, 0.8);
            // SAFETY: the value of the same setting.
            unsafe { *game.global(SHORT_LINES) = settings.short_lines };
        }
        // The game has made its view before the settings changed.
        both.state(12).set(0x219, settings.plays_opening);
        // Where the eyes of the player are.
        // SAFETY: the player was made for this test.
        unsafe { (*(both.people[1].address() as *mut Memory)).set(0xb90, 120f32) };
        let (films, (conditions, places)) = show_shots(game, forms);
        let mut scenes = [(); 3].map(|()| kept(Memory::new()));
        let actors = [(); 3].map(|()| kept(Memory::new()));
        let menu_memory = kept(Memory::new());
        let context = kept(Memory::new());
        // SAFETY: the signature of the constructor of what shots remember, and the addresses of pointers and numbers.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_404a_5bd0)(context);
            *game.global(CONTEXT) = context.address();
            *game.global(place::WORLD_ROOT) = context.address();
            *game.global(SAVES) = kept(Memory::new()).address();
            *game.global(PLAYER_CAMERA) = both.theirs.address();
            *game.global(0x1_458c_eb30) = menu_memory.address();
            *game.global(0x1_459d_bbc8) = find_form(0x16);
            *game.global(0x1_4374_d164) = -1f32;
            *game.global(0x1_45a5_9230) = 0usize;
            *game.global(0x1_45a5_916c) = 0f32;
            *game.global(0x1_45a5_9168) = 0f32;
            *game.global(0x1_45a5_9164) = 0f32;
        }
        for (index, scene) in scenes.iter_mut().enumerate() {
            let id = 0xa00 + index as u32;
            scene.set(0x14, id);
            // The first two scenes are of the same quest.
            scene.set(0xa8, 0x1000 + index / 2);
            scene.set(own::HEADING, actors[index].address());
            OBJECTS.with_borrow_mut(|objects| objects.insert(id, scene.address()));
        }
        let mut parts = [(); COUNT].map(|()| [(); 6].map(|()| node(game).address()));
        parts[1][5] = both.nodes[BASE].address();
        let controller = kept(Memory::new());
        let calls = [(0x1b0, answer::itself as *const c_void), (0x10, answer::no_kind as *const c_void)];
        controller.set(0, functions(&calls));
        let movement = kept(Memory::new());
        movement.set(0x128, functions(&[(0x20, answer::walks_freely as *const c_void)]));
        let movement = Box::leak(Box::new(movement.address()));
        answers(|answers| {
            *answers = Answers {
                people: std::array::from_fn(|index| if index == 0 { 0 } else { both.people[index].address() }),
                parts,
                scenes: scenes.each_ref().map(|scene| scene.address()),
                conditions: places,
                films,
                movement: ptr::from_ref(movement).addr(),
                controller: controller.address(),
                ..Answers::default()
            }
        });
        let_people_talk(both);
        Self {
            forms,
            paths: CameraPaths::new(forms),
            director: Director::new(&settings),
            settings,
            conditions,
            around: Around {
                films: answers(|answers| answers.films.iter().map(|film| film.shot).collect()),
                ..Around::default()
            },
            menu: TopicMenu::default(),
            menu_memory,
            scenes,
            actors,
            game,
        }
    }

    /// Lets everybody do something else.
    fn act(&mut self, both: &mut Both<'_>, walk: &mut Walk) {
        let around = &mut self.around;
        let player = both.now.people[0].position;
        for index in [1, 3, 4] {
            let position = if index == 1 { player } else { player + Vec3::new(90.0, 10.0 * index as f32, 0.0) };
            let is_thing = index == THING;
            let old = around.people[index].unwrap_or_default();
            let person = Person {
                position,
                eyes: position + Vec3::Z * 110.0 + walk.vector(1.0),
                eye_height: (!is_thing).then_some(120.0),
                heading: if index == 1 { both.now.people[0].body_heading } else { 0.0 },
                is_in_paired_animation: old.is_in_paired_animation ^ walk.chance(1),
                is_on_moving_object: old.is_on_moving_object ^ (!is_thing && walk.chance(1)),
                ..Person::default()
            };
            around.people[index] = Some(person);
            for (part, place) in around.parts[index].iter_mut().enumerate() {
                // Things only have the point that one looks at, and themselves.
                let is_there = !is_thing || matches!(part, 0 | 5);
                let is_there = is_there && (place.is_some() ^ walk.chance(if place.is_some() { 1 } else { 20 }));
                *place = is_there.then(|| position + Vec3::Z * 20.0 * part as f32 + walk.vector(3.0));
            }
            // The player's model is the one that the other views have, which is always there.
            if index == 1 {
                around.parts[1][5] = both.now.people[0].root.map(|root| root.translation);
            }
            // Without a model, nobody has any parts.
            if around.parts[index][5].is_none() {
                around.parts[index] = [None; 6];
            }
            let old = around.voices[index].unwrap_or_default();
            let line = if walk.chance(3) { Some(u64::from(walk.random.below(4))) } else { old.line };
            around.voices[index] = (!is_thing).then(|| Voice {
                is_silent: old.is_silent ^ walk.chance(3),
                time: if walk.chance(3) { walk.random.between(0.0, 3.0) } else { old.time },
                line: line.filter(|&line| line != 0),
            });
        }
        // The view out of the player's own eyes wants to know this as well.
        both.now.doing.walks_freely = around.people[1].is_some_and(|player| !player.is_on_moving_object);
        around.on_screen = walk.vector(0.2) + Vec3::new(0.35, 0.5, 0.15);
        if walk.chance(3) {
            around.truth = walk.random.number();
        }
        if walk.chance(2) {
            // The model that is shown stays.
            let gone = SHOTS + walk.random.below(20);
            let shown = self.director.film().map(|shot| shot.id.0);
            around.films.retain(|&film| film != gone || Some(film) == shown);
        }
        if walk.chance(3) {
            let films = answers(|answers| answers.films.iter().map(|film| film.shot).collect());
            around.films = films;
        }
        let person = |walk: &mut Walk| [0, 1, 1, 3, 3, 4][walk.random.below(6) as usize];
        for scene in &mut around.scenes {
            if walk.chance(4) {
                (scene.speaker, scene.listener) = (person(walk), person(walk));
            }
            if walk.chance(1) || scene.actors.is_empty() {
                scene.actors = [1, 3, 4].into_iter().filter(|_| walk.chance(80)).collect();
                if walk.chance(50) {
                    scene.actors.reverse();
                }
            }
        }
        if walk.chance(2) {
            // Mostly there is a scene.
            around.current = [0, 0, 1, 2, 9][walk.random.below(5) as usize];
        }
        let menu = &mut self.menu;
        menu.is_open ^= walk.chance(4);
        menu.takes_input ^= walk.chance(3);
        if walk.chance(3) {
            menu.speaker = Some(person(walk)).filter(|&person| person != 0).map(key);
        }
    }

    /// Gives the game what is around the dialogue now.
    fn show(&mut self, both: &mut Both<'_>, Mood { flags, walks_freely, is_seated }: Mood) {
        for index in [1, 3, 4] {
            let Some(person) = self.around.people[index] else { continue };
            let memory = &mut both.people[index];
            memory.set(0x1a, if person.eye_height.is_some() { 0x41u8 } else { 0x24 });
            memory.set(POSITION, person.position);
            memory.set(own::EYES, person.eye_height.unwrap_or(0.0));
            memory.set(0x38c, self.around.voices[index].map_or(0.0, |voice| voice.time));
            // What the game knows of a face is where the test has the bones of somebody, which it does not ask for.
            let face = kept_face(index);
            face.set(0x2e0, u32::from(self.around.voices[index].is_some_and(|voice| !voice.is_silent)));
            if index != 1 {
                memory.set(own::BODY, face.address());
            }
        }
        answers(|answers| {
            for (nodes, places) in answers.parts.iter().zip(&self.around.parts) {
                for (&node, place) in nodes.iter().zip(places) {
                    // SAFETY: a node that the test has made.
                    unsafe { (*(node as *mut Memory)).set(0xa0, place.unwrap_or(Vec3::ZERO)) };
                }
            }
            answers.around = self.around.clone();
            answers.looks_at_player = false;
            (answers.walks_freely, answers.is_seated) = (walks_freely, is_seated);
        });
        for ((scene, actors), now) in self.scenes.iter_mut().zip(&mut self.actors).zip(&self.around.scenes) {
            scene.set(0x28, flags[0]);
            scene.set(0xb8, flags[1]);
            actors.set(0x100, <[u32; 3]>::try_from([&now.actors[..], &[0; 3]].concat()[..3].to_vec()).unwrap());
            actors.set(0, actors.address() + 0x100);
            actors.set(0x10, now.actors.len() as u32);
        }
        self.menu_memory.set(0x14, self.menu.speaker.map_or(0, handle));
        self.menu_memory.set(0x4c, self.menu.is_open);
        self.menu_memory.set(0x55, self.menu.takes_input);
    }
}

impl BothTalk<'_> {
    /// Begins a dialogue on both sides.
    fn begin(&mut self, both: &mut Both<'_>, walk: &mut Walk) {
        if walk.chance(20) {
            both.show_third_person();
        }
        let resumes = walk.chance(50);
        self.director.begin(&self.settings, both.now.people[0].position, resumes);
        both.both(START_DIALOGUE, [usize::from(resumes), 0], |ours, settings, around| {
            ours.start_shots(settings, around, View::Dialogue);
        });
        answers(|answers| answers.cues.clear());
    }

    /// Ends it again.
    fn end(&mut self, both: &mut Both<'_>, wants_first_person: bool) {
        both.both(END_DIALOGUE, [usize::from(wants_first_person), 0], |ours, settings, around| {
            ours.stop_dialogue(settings, around, wants_first_person);
        });
        both.now.shot = None;
        // The game does this in the next frame.
        self.director.end(&self.settings);
        answers(|answers| answers.cues.clear());
    }

    /// Compares how the player gets away from somebody who is too close.
    fn step_back(&mut self, both: &Both<'_>, cues: &mut Vec<Cue>, theirs: &mut Vec<Cue>) {
        // Both let the player get away, but stay where they are here.
        let player = both.now.people[0].position;
        let steps: Vec<_> = cues
            .iter()
            .filter_map(|cue| if let &Cue::StepBack(other) = cue { Some(other) } else { None })
            .filter_map(|other| {
                let other = self.around.people[handle(other) as usize].unwrap().position;
                let walls = Same(both.now.world.clone());
                dialogue::step_back(&self.settings, player, 120.0, other, &walls, is_good)
            })
            .collect();
        if !steps.is_empty() {
            self.director.start_from(player);
            // To turn to the other one is a part of it.
            theirs.retain(|cue| !matches!(cue, Cue::TurnTo(_)));
            cues.retain(|cue| !matches!(cue, Cue::TurnTo(_)));
        }
        let their_steps = answers(|answers| std::mem::take(&mut answers.steps));
        assert!(
            steps.len() == their_steps.len()
                && steps.iter().zip(&their_steps).all(|(ours, theirs)| match (ours, theirs) {
                    (StepBack::To(ours), StepBack::To(theirs)) => ours.abs_diff_eq(*theirs, 1e-3),
                    (ours, theirs) => ours == theirs,
                }),
            "{steps:?} here, {their_steps:?} in the game"
        );
    }

    /// Lets the player move a key, a stick or the mouse, and gives what the two sides say to that.
    fn move_something(&mut self, both: &Both<'_>, walk: &mut Walk, now: &Talk<'_>) -> (Option<Cue>, Vec<Cue>) {
        const BUTTON: usize = 0x1_4083_a850;
        const STICK: usize = 0x1_4083_aa30;
        const MOUSE: usize = 0x1_4083_abc0;
        let (settings, director) = (&self.settings, &mut self.director);
        let event = kept(Memory::new());
        event.set(0, functions(&[(0x10, answer::name_of_event as *const c_void)]));
        let stick = walk.vector(1.0).truncate();
        let (ours, function) = match walk.random.below(4) {
            0 => {
                let name = [c"Forward", c"Back", c"StrafeLeft", c"StrafeRight"][walk.random.below(4) as usize];
                // SAFETY: the signature of the constructor of a string.
                unsafe {
                    let string: unsafe extern "win64" fn(*mut u8, *const u8) = self.game.function(0x1_41b4_1d40);
                    string(ptr::from_mut(event).cast::<u8>().add(0x100), name.as_ptr().cast());
                }
                event.set(0x38, [1f32, 0.5]);
                (director.walk(settings, now), BUTTON)
            }
            1 => {
                event.set(0x30, 11u32);
                event.set(0x38, stick);
                (director.walk_with_stick(settings, now, stick), STICK)
            }
            2 => {
                event.set(0x30, 12u32);
                (director.look_with_stick(settings, now), STICK)
            }
            _ => {
                let way = [(); 2].map(|()| walk.random.integer_between(-100, 100));
                event.set(0x38, way);
                (director.move_mouse(settings, now, way), MOUSE)
            }
        };
        // SAFETY: the signature of the functions for all three kinds of events.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory, *const Memory)>(function)(both.state(12), event);
        }
        let mut theirs = answers(|answers| std::mem::take(&mut answers.cues));
        // The game can say twice that the camera lets go, as only the first time counts.
        theirs.truncate(1);
        (ours, theirs)
    }

    /// Lets the scene ask for a shot.
    fn play(&mut self, both: &Both<'_>, walk: &mut Walk) {
        let shot = self.forms.camera_shots.iter().nth(walk.random.below(14) as usize).unwrap();
        let [at, looks_at] = [(); 2].map(|()| [1, 3, 4][walk.random.below(3) as usize]);
        // Without something to look at, the game can only go on if somebody has spoken.
        self.director.play(self.forms, Link::new(shot.id), key(at), Some(key(looks_at)));
        let person = |number: u32| both.people[number as usize].address();
        // SAFETY: the signature of `DialogueCameraState::PlayEventCamera`.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory, usize, usize, usize)>(0x1_4083_b210)(
                both.state(12),
                find_form(shot.id.0),
                person(at),
                person(looks_at),
            );
        }
    }
}

/// The face of somebody, which is silent or not.
fn kept_face(index: usize) -> &'static mut Memory {
    thread_local! {
        static FACES: [usize; COUNT] = [(); COUNT].map(|()| kept(Memory::new()).address());
    }
    // SAFETY: only this thread uses it, one at a time.
    FACES.with(|faces| unsafe { &mut *(faces[index] as *mut Memory) })
}

/// Whether the cues are the same. The game does not say from whom the player steps back, but does that itself.
fn same_cues(ours: &[Cue], theirs: &[Cue]) -> bool {
    let ours = ours.iter().map(|&cue| if let Cue::StepBack(_) = cue { Cue::StepBack(key(PLAYER)) } else { cue });
    ours.eq(theirs.iter().copied())
}

#[test]
#[ignore = "needs the game's executable"]
fn dialogues() {
    let mut game = prepared();
    let stand_ins: Vec<_> = FOR_PATHS.into_iter().chain(FOR_DIALOGUES).collect();
    with_stand_ins(&mut game, &stand_ins, |game| {
        let mut seen = BTreeMap::new();
        for seed in 0..200 {
            one_dialogue(game, seed, &mut seen);
        }
        assert!(seen.len() == 7 && seen.values().all(|&count| count > 100), "{seen:?}");
    });
}

/// What a cue is about, for counting.
fn kind(cue: Cue) -> &'static str {
    match cue {
        Cue::Shot(_) => "a shot",
        Cue::FirstPerson => "the first person",
        Cue::TalkTo(_) => "talking to another one",
        Cue::TurnTo(_) => "turning",
        Cue::StepBack(_) => "stepping back",
        Cue::ReleasePlayer => "moving again",
        Cue::Stop { .. } => "the end",
    }
}

fn one_dialogue(game: &Game, seed: u32, seen: &mut BTreeMap<&'static str, usize>) {
    let mut both = Both::new(game, seed);
    let mut walk = Walk::new(seed);
    let mut talk = BothTalk::new(&both, &mut walk, seed);
    let mut mood = Mood { flags: [0, 1 << 5], walks_freely: false, is_seated: false };
    let mut ended_in = 0;
    for frame in 0..500 {
        walk.step(&mut both.now);
        talk.act(&mut both, &mut walk);
        mood.change(&mut walk);
        both.now.is_toggle_held = walk.chance(20);
        if frame % 50 == 0 {
            walk.build(&mut both.now);
        }
        talk.show(&mut both, mood);
        let player = both.now.people[0].position;
        // The game forgets the last dialogue in the frame after it, also if another one has begun by then.
        if frame % 20 == 3 && both.ours.view() != View::Dialogue && ended_in + 1 != frame {
            talk.begin(&mut both, &mut walk);
        }
        if both.ours.view() != View::Dialogue {
            if let Err(wrong) = both.frame(1e-3) {
                let (view, changes) = (both.ours.view(), &both.changes);
                panic!("seed {seed}, frame {frame}, {view:?} after {changes:x?}:\n{wrong}");
            }
            continue;
        }
        let around = talk.around.clone();
        let conditions = talk.conditions.clone();
        let ours = Ours { around: &around, conditions: &conditions };
        let current = around.scenes.get(around.current);
        let person = |number: u32| (number != 0).then(|| key(number));
        let actors: Vec<_> = current.iter().flat_map(|scene| &scene.actors).map(|&actor| key(actor)).collect();
        let scene = current.map(|scene| Scene {
            id: FormId(0xa00 + talk.around.current as u32),
            quest: Some(FormId(talk.around.current as u32 / 2)),
            is_paused: mood.flags[0] != 0,
            allows_camera: mood.flags[1] == 1 << 5,
            speaker: person(scene.speaker),
            listener: person(scene.listener),
            actors: &actors,
        });
        both.now.talking = scene.map_or([None; 2], |scene| [scene.speaker, scene.listener]);
        let now = Talk {
            seconds: both.now.real_seconds,
            scene,
            menu: talk.menu,
            player: key(PLAYER),
            player_position: player,
            is_player_seated: mood.is_seated,
            walks_freely: mood.walks_freely,
            look: both.now.look,
            is_toggle_held: both.now.is_toggle_held,
            pivots_to_face_camera: both.now.people[0].pivots_to_face_camera,
        };
        if walk.chance(8) {
            both.show();
            let (ours, theirs) = talk.move_something(&both, &mut walk, &now);
            assert_eq!(ours.as_slice(), theirs, "seed {seed}, frame {frame}, {now:?}");
        }
        if walk.chance(1) {
            talk.play(&both, &mut walk);
        }
        let mut cues = Vec::new();
        both.now.shot = talk.director.update(
            &talk.settings,
            &now,
            &mut Set {
                forms: talk.forms,
                paths: &talk.paths,
                shots: &both.settings.shots,
                around: &ours,
                random: &mut Random::new(0),
                cues: &mut cues,
            },
        );
        both.now.turned_aside = talk.director.turned_aside();
        let result = both.frame(1e-3);
        let mut theirs = answers(|answers| std::mem::take(&mut answers.cues));
        talk.step_back(&both, &mut cues, &mut theirs);
        let state = both.state(12);
        let shot = talk.director.shot().map_or(0, |shot| find_form(shot.id.0));
        let is_same = shot == state.get::<usize>(0x148) && same_cues(&cues, &theirs);
        // When the camera lets go, another view takes over in the same frame.
        let stops = cues.contains(&Cue::Stop { resumes: false });
        if !is_same || result.is_err() && !stops {
            let (actions, times) = (state.get::<[u32; 2]>(0x1d0), state.get::<[f32; 2]>(0x138));
            panic!(
                "seed {seed}, frame {frame}: {result:?}\n{cues:x?} here, {theirs:x?} in the game\nin the game, the \
                 actions are {actions:?} and the times {times:?}\n{:x?}\n{now:?}",
                talk.director
            );
        }
        for cue in cues {
            *seen.entry(kind(cue)).or_default() += 1;
        }
        if stops {
            ended_in = frame;
            talk.end(&mut both, walk.chance(30));
        }
    }
}
