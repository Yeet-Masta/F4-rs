//! What is around the menu for looks: functions that stand for the game's, and our game.

use std::{
    ffi::{c_char, c_void},
    sync::Mutex,
};

use f4_forms::{
    Link,
    person::{Looks, Person},
};
use f4_platform::input::layers::{Actions, Features as InputFeatures, Layers};
use f4_ui::{
    Value,
    menu::Action,
    menus::looks::{
        self, Change, HeadPlace, Host, Mode, Opening, Pick, Pose, Question, Redraw, Repeating, Stick, Turning,
    },
};
use glam::{Mat3, Vec3};

use crate::{
    people::{self, RACES, known},
    stage::{Basics, KNOWN_ANSWERS, basics, note, nothing, uses_gamepad, with_menus, yes},
    world::{Address, Given, World, get, lock, memory, set, text, text_at},
};

/// Globals of the game's menu.
pub mod global {
    pub const TARGETS: usize = 0x1_45a6_7400;
    pub const SPOUSE: usize = 0x1_45a6_7410;
    pub const VENDOR: usize = 0x1_45a6_7418;
    pub const EDITORS: usize = 0x1_45a6_7420;
    pub const MODE: usize = 0x1_45a6_7430;
    /// What is under the cursor, now and before.
    pub const PICKED: [usize; 2] = [0x1_45a6_7444, 0x1_45a6_7458];
    /// The pictures of regions, one for each sex.
    pub const MASKS: usize = 0x1_45a6_74b0;
    pub const CURSOR: usize = 0x1_4377_e198;
    pub const MEETS_CAMERA: usize = 0x1_45a5_d210;
    /// Names of variables of animations.
    pub const CAMERA_NAME: usize = 0x1_45a6_74e8;
    pub const POSTURE_NAME: usize = 0x1_458d_5028;
}

/// What both menus are asked about.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub is_loading: bool,
    pub is_moving: bool,
    pub has_bones: bool,
    pub camera: f32,
    pub eyes: [f32; 3],
    /// How the body is turned, about the axis that goes up.
    pub angle: f32,
    pub pick: Pick,
    /// Whose hair shines.
    pub lit: Option<usize>,
    /// The point to look at.
    pub target: Option<[f32; 3]>,
}

pub static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

pub fn scene<R>(read: impl FnOnce(&mut Scene) -> R) -> R {
    read(lock(&SCENE).as_mut().expect("there is a scene"))
}

/// The made-up actors: two people to choose from, and the husband.
pub static ACTORS: Mutex<[usize; 3]> = Mutex::new([0; 3]);

fn who(actor: Address) -> usize {
    lock(&ACTORS).iter().position(|other| *other == actor as usize).expect("somebody of the scene")
}

extern "win64" fn reset_3d(actor: Address, _: bool, _: u32, _: bool, flags: u32) {
    note(match (who(actor), flags) {
        (2, _) => "the husband is made".into(),
        (person, 0) => format!("{person} is made"),
        (person, _) => format!("{person} has another body"),
    });
}
extern "win64" fn scale_bones(_: Address, model: usize, _: bool) {
    assert_eq!(model, MODEL.load(std::sync::atomic::Ordering::Relaxed));
    note("the bones move");
}
/// The model of everybody, which only knows how the body is turned.
pub fn model() -> Address {
    MODEL.load(std::sync::atomic::Ordering::Relaxed) as Address
}
static MODEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
extern "win64" fn model_of(_: Address) -> usize {
    MODEL.load(std::sync::atomic::Ordering::Relaxed)
}
unsafe extern "win64" fn change_shape(_: Address, _: Address, _: Address, name: *const usize, amount: f32) {
    // SAFETY: the game gives a name.
    note(format!("more of {}: {amount}", text(unsafe { *name }).to_lowercase()));
}
extern "win64" fn mix_textures() {
    note("the textures are mixed");
}
extern "win64" fn is_loading(_: Address) -> bool {
    scene(|scene| scene.is_loading)
}
unsafe extern "win64" fn handle(_: Address, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game gives a place for it.
    unsafe { handle.write(0) };
    handle
}
extern "win64" fn replace_part(_: Address, _: Address, before: usize, now: usize) {
    let id = |part| known().loaded.id(part).map(|id| id.0);
    note(format!("the part {:?} becomes {:?}", id(before), id(now)));
}
extern "win64" fn light_region(actor: Address, region: i32) {
    let region = if matches!(region, -1 | i32::MAX) { "none".into() } else { region.to_string() };
    note(format!("the region {region} of {} shines", who(actor)));
}
extern "win64" fn light_hair(actor: Address) {
    scene(|scene| scene.lit = Some(who(actor)));
}
extern "win64" fn darken_hair(_: Address) {
    scene(|scene| scene.lit = None);
}
extern "win64" fn ask_for_pick(_: Address) {
    // SAFETY: two numbers in the image.
    let [x, y] = unsafe { (global::CURSOR as *const [f32; 2]).read() };
    note(format!("picks at {x} {y}"));
}
unsafe extern "win64" fn remark(_: Address, event: *const i32) {
    // SAFETY: the game gives an event, which is a number.
    note(format!("the remark {}", unsafe { *event }));
}
unsafe extern "win64" fn teach(_: Address, event: *const usize) {
    // SAFETY: the game gives an event, which begins with a name.
    note(format!("teaches {}", text(unsafe { *event })));
}
unsafe extern "win64" fn set_number(holder: Address, name: usize, value: f32) {
    let person = who(holder.wrapping_byte_sub(0x48));
    match name {
        global::CAMERA_NAME => {
            scene(|scene| scene.camera = value);
            note(format!("the camera at {value}"));
        }
        global::POSTURE_NAME => note(format!("{person} stands like {value}")),
        // How fast heads follow.
        _ => {}
    }
}
unsafe extern "win64" fn number(_: Address, name: usize, value: *mut f32) -> bool {
    if name == global::CAMERA_NAME {
        // SAFETY: the game gives a place for it.
        unsafe { value.write(scene(|scene| scene.camera)) };
    }
    true
}
unsafe extern "win64" fn flag(_: Address, _: usize, value: *mut bool) -> bool {
    // SAFETY: the game gives a place for it.
    unsafe { value.write(scene(|scene| scene.is_moving)) };
    true
}
/// `AIProcess::SetProcedureHeadTrackTarget`. What people look at who are not the player does not matter here.
extern "win64" fn follow(_: Address, actor: Address, target: Address) {
    if get::<u32>(target, 0x100) == 0 {
        note(format!("{} follows", who(actor)));
    }
}
extern "win64" fn stop_following(_: Address, actor: Address, is_for_good: bool) {
    if is_for_good {
        note(format!("{} does not follow", who(actor)));
    }
}
/// `TESObjectREFR::SetLocationOnReference`
unsafe extern "win64" fn place(reference: Address, place: *const [f32; 3]) {
    if get::<u32>(reference, 0x100) == 0 {
        // SAFETY: the game gives a place.
        scene(|scene| scene.target = Some(unsafe { *place }));
    }
}
/// `AnimationSystemUtils::Get…Idle`
extern "win64" fn idle<const NUMBER: usize>() -> usize {
    NUMBER
}
extern "win64" fn play_idle(_: Address, _: Address, _: i32, idle: usize, _: bool, _: Address) -> bool {
    note(format!("the pose {idle}"));
    true
}
/// What the game gets back when it asks the player something.
pub static ASKED: Mutex<usize> = Mutex::new(0);
unsafe extern "win64" fn ask(
    _: Address,
    _: *const c_char,
    text: *const c_char,
    callback: usize,
    _: u32,
    ok: *const c_char,
    no: *const c_char,
) {
    *lock(&ASKED) = callback;
    note(format!("asks {} {} {}", text_at(text), text_at(ok), text_at(no)));
}
/// `TESDataHandler::CreateFormOfType`, for the copy that the game keeps of somebody.
extern "win64" fn new_person(_: u32) -> Address {
    known().new_person(RACES[0], 0)
}
/// The constructor of `TESObjectREFR`, for the points that people look at. The first one is for the player.
extern "win64" fn new_reference(reference: Address) -> Address {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let table = memory(0x800);
    for place in 0..0x100 {
        set(table, place * 8, nothing as *const c_void);
    }
    set(reference, 0, table);
    set(reference, 0x20, table);
    set(reference, 0x100, COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 2);
    reference
}
unsafe extern "win64" fn eyes(_: Address, eyes: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the game gives a place for it.
    unsafe { eyes.write(scene(|scene| scene.eyes)) };
    eyes
}
/// `BSFaceGenUtils::PickFaceRegion`
unsafe extern "win64" fn pick(
    _: Address,
    _: Address,
    _: Address,
    shade: *mut u32,
    _: Address,
    _: u32,
    with_hair: bool,
) -> u32 {
    note(format!("looks for hair {with_hair}"));
    match scene(|scene| scene.pick) {
        Pick::Nothing => 0,
        Pick::Hair => 1,
        Pick::Face(number) => {
            // SAFETY: the game gives a place for it.
            unsafe { shade.write(number) };
            2
        }
        Pick::Eyes => 3,
    }
}
extern "win64" fn limit_other_actions(_: Address, _: u32, bits: u32, is_allowed: bool, _: u32) {
    assert_eq!((bits, is_allowed), (InputFeatures::FAVORITES.bits(), false));
}
extern "win64" fn limit_actions(_: Address, _: u32, bits: u32, is_allowed: bool, _: u32) {
    assert_eq!((bits, is_allowed), (Actions::POINT_OF_VIEW.bits(), false));
}
unsafe extern "win64" fn new_layer(_: Address, layer: *mut Address, _: *const c_char) -> *mut Address {
    // SAFETY: the game gives a place for it.
    unsafe { layer.write(memory(0x20)) };
    layer
}
/// `Actor::ReEquipAll`, `TESObjectREFR::ActivateRef` and `TESNPC::ApplyChangesToTemplatedNPCs`
extern "win64" fn dress(actor: Address) {
    note(format!("{} is dressed", who(actor)));
}
extern "win64" fn stand_up(actor: Address) -> bool {
    note(format!("{} stands up", who(actor)));
    true
}
/// `BGSChargenUtils::ChangeSex`. What it makes of the face is gone at once, as another one is copied.
extern "win64" fn change_sex(editor: Address, sex: u32) {
    let person: Address = get(editor, 0x60);
    set(person, 0x70, (get::<u32>(person, 0x70) & !1) | sex);
}
/// `BSPointerHandleManagerInterface::GetSmartPointer`, which finds nothing.
extern "win64" fn no_furniture() -> bool {
    false
}

/// Something of which the game only calls functions that do nothing.
extern "win64" fn idle_object() -> Address {
    let (object, table) = (memory(0x1000), memory(0x800));
    for place in 0..0x100 {
        set(table, place * 8, nothing as *const c_void);
    }
    set(object, 0, table);
    object
}

/// Our game.
pub struct Engine {
    pub basics: Basics,
    pub opening: Opening,
    pub scene: Scene,
    pub layers: Layers,
    /// How everybody looks now, by what the menu says.
    pub looks: [Option<Looks>; 3],
    pub redraws: usize,
    pub sexes: [usize; 2],
    pub presets: Vec<(Link<Person>, Looks)>,
    pub picked: Option<Pick>,
    pub sticks: Vec<Stick>,
    pub held: Vec<Action>,
    pub asked: Option<Question>,
    pub meets_camera: bool,
    pub person: usize,
    /// The region that shines.
    pub region: Option<u32>,
    /// The finished people whose looks each has, as the menu says.
    pub last_presets: [Value; 2],
    pub finished: Option<(usize, [Option<Box<Looks>>; 2])>,
}

basics!(Engine);

impl Engine {
    pub fn new(
        opening: Opening,
        scene: Scene,
        looks: [Option<Looks>; 3],
        sexes: [usize; 2],
        presets: Vec<(Link<Person>, Looks)>,
    ) -> Self {
        know_preset(&Value::Unsigned(0));
        Self {
            basics: Basics::default(),
            opening,
            scene,
            layers: Layers::default(),
            looks,
            redraws: 0,
            sexes,
            presets,
            picked: None,
            sticks: Vec::new(),
            held: Vec::new(),
            asked: None,
            meets_camera: true,
            person: 0,
            region: None,
            last_presets: [0, 0].map(Value::Unsigned),
            finished: None,
        }
    }

    fn redraw(&mut self, person: usize, redraw: Redraw) {
        let id = |part: Option<Link<_>>| part.map(|part: Link<f4_forms::head::HeadPart>| part.id.0);
        self.redraws += 1;
        match redraw {
            Redraw::Everything => self.basics.note(format!("{person} is made")),
            Redraw::Bones => self.basics.note("the bones move"),
            Redraw::Body => self.basics.note(format!("{person} has another body")),
            Redraw::Shapes(shapes) => {
                for (name, amount) in shapes {
                    self.basics.note(format!("more of {}: {amount}", name.to_lowercase()));
                }
            }
            Redraw::Textures => self.basics.note("the textures are mixed"),
            Redraw::Part { before, now } => {
                self.basics.note(format!("the part {:?} becomes {:?}", id(before), id(now)));
            }
        }
    }
}

/// The movie asks for the finished person when it learns how many there are.
fn know_preset(preset: &Value) {
    *lock(&KNOWN_ANSWERS) = vec![("GetLastCharacterPreset", preset.clone())];
}

impl Host for Engine {
    fn opening(&mut self) -> Opening {
        self.opening.clone()
    }

    fn looks_of(&self, preset: Link<Person>) -> Option<Looks> {
        self.presets.iter().find(|(other, _)| *other == preset).map(|(_, looks)| looks.clone())
    }

    fn is_ready(&self) -> bool {
        true
    }

    fn is_loading(&self, _: usize) -> bool {
        self.scene.is_loading
    }

    fn can_move_bones(&self, _: usize) -> bool {
        self.scene.has_bones
    }

    fn is_moving(&self) -> bool {
        self.scene.is_moving
    }

    fn head(&self, _: usize) -> Option<HeadPlace> {
        let rotation = Mat3::from_rotation_z(self.scene.angle);
        Some(HeadPlace { eyes: Vec3::from_array(self.scene.eyes), rotation })
    }

    fn camera(&self) -> f32 {
        self.scene.camera
    }

    fn take_pick(&mut self) -> Option<Pick> {
        self.picked.take()
    }

    fn screen(&self) -> [u32; 2] {
        [1920, 1080]
    }

    fn turning(&self) -> Turning {
        Turning::default()
    }

    fn repeating(&self) -> Repeating {
        Repeating::default()
    }

    fn take_sticks(&mut self) -> Vec<Stick> {
        std::mem::take(&mut self.sticks)
    }

    fn take_held(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.held)
    }

    fn layers(&mut self) -> &mut Layers {
        &mut self.layers
    }

    fn ask(&mut self, question: Question) {
        self.asked = Some(question);
        let [ok, no] = question.buttons();
        self.basics.note(format!("asks {} {ok} {no}", question.text()));
    }

    fn change(&mut self, change: Change) {
        let to_mirror = |sex: usize| if sex == 0 { 2 } else { 1 };
        let deed = match change {
            Change::Show { person, looks, redraws } => {
                self.looks[person] = Some(*looks);
                redraws.into_iter().for_each(|redraw| self.redraw(person, redraw));
                return;
            }
            Change::Choose { person } => {
                self.person = person;
                know_preset(&self.last_presets[person]);
                self.basics.note(format!("the pose {}", to_mirror(person)));
                format!("{person} follows")
            }
            Change::Marry(looks) => {
                let posture = looks::body::posture(looks::body::point_of(looks.weight));
                self.looks[2] = Some(*looks);
                self.basics.note("the husband is made");
                format!("2 stands like {posture}")
            }
            Change::LightRegion { person, region } => {
                self.region = region;
                let region = region.map_or("none".into(), |region| region.to_string());
                format!("the region {region} of {person} shines")
            }
            Change::LightHair { person, is_on } => {
                self.scene.lit = is_on.then_some(person);
                return;
            }
            Change::LookAt(target) => {
                self.scene.target = Some(target.to_array());
                return;
            }
            Change::Follow { person, is_on: true } => format!("{person} follows"),
            Change::Follow { person, is_on: false } => format!("{person} does not follow"),
            Change::MeetCamera(is_on) => {
                self.meets_camera = is_on;
                return;
            }
            Change::TurnCamera(place) => {
                self.scene.camera = place;
                format!("the camera at {place}")
            }
            Change::Stand { person, posture } => format!("{person} stands like {posture}"),
            Change::Pose(pose) => {
                let sex = self.sexes[self.person];
                let number = match (self.opening.mode, pose) {
                    (Mode::Beginning | Mode::Everything, Pose::Face) => to_mirror(sex),
                    (Mode::Beginning | Mode::Everything, Pose::Body) => to_mirror(sex) + 2,
                    (Mode::Face, Pose::Body) => 5,
                    (Mode::Face, Pose::Face) => 6,
                    (Mode::Hair, _) => panic!("nobody shows their body at a barber's"),
                };
                format!("the pose {number}")
            }
            Change::Remark(remark) => format!("the remark {}", remark.0),
            Change::PickAt { place: [x, y], .. } => format!("picks at {x} {y}"),
            Change::Teach(what) => format!("teaches {what}"),
            Change::Finish { person, looks } => {
                self.finished = Some((person, looks));
                return;
            }
        };
        self.basics.note(deed);
    }
}

/// A function of the game by its address, and what stands for it.
type StandIn = (usize, *const c_void);

/// What the menu does with people and the screen.
fn listeners() -> [StandIn; 45] {
    [
        (0x1_4072_af80, people::is_met as *const c_void),
        (0x1_41b9_3740, people::open_lines as *const c_void),
        (0x1_41b9_3c40, people::read_line as *const c_void),
        (0x1_41b9_3a00, nothing as *const c_void),
        (0x1_4011_9e10, new_person as *const c_void),
        (0x1_4015_3f00, nothing as *const c_void),
        // `BGSChargenUtils::GenerateCharacterCustomizationTextureArrays` and the textures of finished people
        (0x1_40cb_0f60, nothing as *const c_void),
        (0x1_40ca_c810, nothing as *const c_void),
        (0x1_40ca_c850, nothing as *const c_void),
        (0x1_40d8_a1f0, reset_3d as *const c_void),
        (0x1_405b_1810, scale_bones as *const c_void),
        (0x1_40e7_8a10, model_of as *const c_void),
        (0x1_4067_9010, change_shape as *const c_void),
        (0x1_4067_a5d0, mix_textures as *const c_void),
        (0x1_40e4_61d0, is_loading as *const c_void),
        (0x1_4041_1410, handle as *const c_void),
        (0x1_40d8_9690, handle as *const c_void),
        (0x1_40d5_f040, replace_part as *const c_void),
        (0x1_4068_c3d0, light_region as *const c_void),
        (0x1_4068_e130, light_hair as *const c_void),
        (0x1_4068_df30, darken_hair as *const c_void),
        (0x1_40d5_e870, ask_for_pick as *const c_void),
        (0x1_40b4_4ec0, remark as *const c_void),
        (0x1_40b1_4510, teach as *const c_void),
        (0x1_4081_d410, set_number as *const c_void),
        (0x1_40e4_53e0, follow as *const c_void),
        (0x1_40e4_5650, stop_following as *const c_void),
        (0x1_40da_df50, nothing as *const c_void),
        (0x1_4040_c060, place as *const c_void),
        (0x1_4080_2df0, idle::<1> as *const c_void),
        (0x1_4080_2e10, idle::<2> as *const c_void),
        (0x1_4080_2e30, idle::<3> as *const c_void),
        (0x1_4080_2e50, idle::<4> as *const c_void),
        (0x1_4080_2e70, idle::<5> as *const c_void),
        (0x1_4080_2e90, idle::<6> as *const c_void),
        (0x1_40e3_5510, play_idle as *const c_void),
        (0x1_412a_d190, ask as *const c_void),
        (0x1_403e_b590, new_reference as *const c_void),
        (0x1_41ba_cba0, nothing as *const c_void),
        (0x1_4068_cf70, pick as *const c_void),
        (0x1_41b2_0a70, new_layer as *const c_void),
        (0x1_41b2_1fc0, limit_other_actions as *const c_void),
        (0x1_41b2_1ea0, limit_actions as *const c_void),
        (0x1_41b2_bfd0, idle_object as *const c_void),
        (0x1_41b2_bf70, uses_gamepad as *const c_void),
    ]
}

/// What does not matter here, and the end of the menu.
fn others() -> [StandIn; 21] {
    [
        // `BSDFPrePassShader::InitChargenBoneTintTextures`, `CompanionListener::EndCompanionCommandState`,
        // `BSTextureDB::Request` and `BSFaceGenManager::ClearModelCache`
        (0x1_4286_1dc0, nothing as *const c_void),
        (0x1_409f_fd90, nothing as *const c_void),
        (0x1_41c9_6040, nothing as *const c_void),
        (0x1_4067_8a70, nothing as *const c_void),
        // `MenuCursor::RestoreDefaultGamepadCursorSpeed`, the end of points to look at, bits for collisions, who sits
        // where, who listens, the end of the editors, and the end of textures
        (0x1_4211_40b0, nothing as *const c_void),
        (0x1_4012_7fd0, nothing as *const c_void),
        (0x1_40d7_3a00, nothing as *const c_void),
        (0x1_40b4_3be0, nothing as *const c_void),
        (0x1_40e7_53a0, nothing as *const c_void),
        (0x1_4000_ac90, no_furniture as *const c_void),
        (0x1_40b4_5dd0, nothing as *const c_void),
        (0x1_40ca_b290, nothing as *const c_void),
        (0x1_41b2_2460, yes as *const c_void),
        (0x1_4286_1e20, nothing as *const c_void),
        (0x1_4054_5700, nothing as *const c_void),
        (0x1_405b_da90, nothing as *const c_void),
        (0x1_40d8_e400, dress as *const c_void),
        (0x1_4040_c750, stand_up as *const c_void),
        (0x1_40ca_cb10, change_sex as *const c_void),
        // `TESForm::GetFile`, for people that no plugin has.
        (0x1_4015_3690, nothing as *const c_void),
        // `UI::GetMenuOpen`
        (0x1_4204_2160, nothing as *const c_void),
    ]
}

/// Makes up what the menu finds in globals.
fn surroundings() -> World {
    let mut world = World::new(Given::default());
    let model = memory(0x200);
    MODEL.store(model as usize, std::sync::atomic::Ordering::Relaxed);
    // `Main::spWorldRoot`, whose node has the place that the other person looks at.
    let root = memory(0x200);
    set(root, 0x140, memory(0x200));
    world.set_global(0x1_45aa_4358, root as u64);
    // `BSFaceGenManager`, the cursor, `TaskQueueInterface`, `MessageMenuManager`, `UI`, the source of remarks, and
    // `ControlMap`
    let places =
        [0x1_458d_0880, 0x1_45a6_7210, 0x1_45ac_64f0, 0x1_458d_0ae8, 0x1_458d_0898, 0x1_45a6_75a0, 0x1_459d_a210];
    for place in places {
        world.set_global(place, memory(0x4000) as u64);
    }
    // `ImageSpaceManager`
    let (manager, effects) = (memory(0x100), memory(0x100));
    set(manager, 0x18, effects);
    set(effects, 0x50, idle_object());
    world.set_global(0x1_4672_20e8, manager as u64);
    // The parts of heads that `TESDataHandler` knows.
    let parts = &known().forms.head_parts;
    let (data, list) = (memory(0x1000), memory(parts.iter().count() * 8));
    for (place, part) in parts.iter().enumerate() {
        set(list, place * 8, known().loaded.address(part.id));
    }
    set(data, 0x1d0, list);
    set(data, 0x1e0, parts.iter().count() as u32);
    world.set_global(0x1_458c_f080, data as u64);
    world
}

/// Runs something with the game's menu and everything around it made up.
pub fn with_world(action: impl FnOnce(&mut World)) {
    let _ = known();
    let (listeners, others) = (listeners(), others());
    let all: [StandIn; 66] =
        std::array::from_fn(|place| listeners.get(place).copied().unwrap_or_else(|| others[place - listeners.len()]));
    with_menus(all, || action(&mut surroundings()));
}

/// An actor with this `TESNPC`.
pub fn actor(person: Address) -> Address {
    let (actor, table, holder) = (memory(0x1000), memory(0x800), memory(0x200));
    for place in 0..0x100 {
        set(table, place * 8, nothing as *const c_void);
    }
    set(table, 0x3d8, eyes as *const c_void);
    set(table, 0x460, model_of as *const c_void);
    set(holder, 0x98, number as *const c_void);
    set(holder, 0xa8, flag as *const c_void);
    set(actor, 0, table);
    set(actor, 0x1a, 0x41_u8);
    set(actor, 0x48, holder);
    set(actor, 0xe0, person);
    set(actor, 0x300, memory(0x100));
    actor
}
