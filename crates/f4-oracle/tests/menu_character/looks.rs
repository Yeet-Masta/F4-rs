//! The menu for looks: both menus show the same, and the same changes give the same faces.

use std::{
    ffi::{c_char, c_void},
    fmt::Write as _,
    sync::Mutex,
};

use f4_core::{name::Name, random::Random};
use f4_forms::{
    FormId, Link,
    person::{Looks, Person},
};
use f4_platform::input::layers::{Actions, Features as InputFeatures, Layers};
use f4_ui::{
    Movie, Object, Value,
    menu::Action,
    menus::looks::{
        self, Change, Choices, Editor, HeadPlace, Host, Mode, Opening, Pick, Pose, Question, Redraw, Repeating, Source,
        Stick, Turning,
    },
    movie::{Input, screen::Fit},
};
use f4_world::{Message, MessageKind, Payload};
use glam::{Mat3, Vec3};

use super::{
    people::{self, IS_STRICT, Known, RACES, known, sorted},
    player::Running,
    stage::{
        Basics, Data, KNOWN_ANSWERS, Ours, Picture, Theirs, action, basics, both, button_event, differences, message,
        note, nothing, reaction, read, set_gamepad, take_done, with_menus,
    },
    world::{Address, Given, World, call, get, lock, memory, name, set, text, text_at},
};

const ROOT: &str = "root1.LooksMenu_mc";

/// Globals of the game's menu.
mod global {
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
struct Scene {
    is_loading: bool,
    is_moving: bool,
    has_bones: bool,
    camera: f32,
    eyes: [f32; 3],
    /// How the body is turned, about the axis that goes up.
    angle: f32,
    pick: Pick,
    /// Whose hair shines.
    lit: Option<usize>,
    /// The point to look at.
    target: Option<[f32; 3]>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn scene<R>(read: impl FnOnce(&mut Scene) -> R) -> R {
    read(lock(&SCENE).as_mut().expect("there is a scene"))
}

/// The made-up actors: two people to choose from, and the husband.
static ACTORS: Mutex<[usize; 3]> = Mutex::new([0; 3]);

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
static ASKED: Mutex<usize> = Mutex::new(0);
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
struct Engine {
    basics: Basics,
    opening: Opening,
    scene: Scene,
    layers: Layers,
    /// How everybody looks now, by what the menu says.
    looks: [Option<Looks>; 3],
    redraws: usize,
    sexes: [usize; 2],
    presets: Vec<(Link<Person>, Looks)>,
    picked: Option<Pick>,
    sticks: Vec<Stick>,
    held: Vec<Action>,
    asked: Option<Question>,
    meets_camera: bool,
    person: usize,
    /// The finished people whose looks each has, as the menu says.
    last_presets: [Value; 2],
    finished: Option<(usize, [Option<Box<Looks>>; 2])>,
}

basics!(Engine);

impl Engine {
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

/// Runs something with the game's menu and everything around it made up.
fn with_world(action: impl FnOnce(&mut World)) {
    let _ = known();
    with_menus(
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
            (0x1_41b2_bf70, super::stage::uses_gamepad as *const c_void),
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
            (0x1_41b2_2460, super::stage::yes as *const c_void),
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
        ],
        || {
            let mut world = World::new(Given::default());
            let model = memory(0x200);
            MODEL.store(model as usize, std::sync::atomic::Ordering::Relaxed);
            // `Main::spWorldRoot`, whose node has the place that the other person looks at.
            let root = memory(0x200);
            set(root, 0x140, memory(0x200));
            world.set_global(0x1_45aa_4358, root as u64);
            // `BSFaceGenManager`, the cursor, `TaskQueueInterface`, `MessageMenuManager`, `UI`, the source of remarks, and
            // `ControlMap`
            let places = [
                0x1_458d_0880,
                0x1_45a6_7210,
                0x1_45ac_64f0,
                0x1_458d_0ae8,
                0x1_458d_0898,
                0x1_45a6_75a0,
                0x1_459d_a210,
            ];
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
            action(&mut world);
        },
    );
}

/// An actor with this `TESNPC`.
fn actor(person: Address) -> Address {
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

/// A file that maps what the movie shows in another way, for regions of both sexes. All shades are those of the owner's.
fn any_mapping(known: &Known, race: FormId, random: &mut Random) -> String {
    let mut text = String::from(";Made up\r\n");
    for (place, region) in known.regions(race).concat().iter().enumerate() {
        let axes = (0..6).map(|_| ["X", "Y", "Z", "-X", "-y", "-z"][random.below(6) as usize]).collect::<Vec<_>>();
        let (shade, remark) = (place % 22 * 5 + 25, random.below(12));
        let _ = write!(text, "Region\t{}\t{}\t{shade}\t{remark}\t;Region\r\n", region.id, axes.join("\t"));
        for (place, slider) in region.sliders.iter().enumerate() {
            // Each region has one for each of the first two axes, as the game's menu does not survive others.
            let axis = if random.below(2) == 0 { "-" } else { "" }.to_owned() + if place == 0 { "1" } else { "2" };
            let _ = write!(text, "Slider\t{slider}\t{axis}\r\n");
        }
    }
    text
}

/// What one test of the menu is about.
struct Case {
    mode: Mode,
    race: FormId,
    has_two: bool,
    sex: usize,
    /// The people of the game: two to choose from, and the husband.
    people: [Address; 3],
    /// The husband and the wife of the plugins, `PlayerSpouseMale` and `PlayerSpouseFemale`.
    spouses: [Address; 2],
}

/// Changes somebody of the game at random, so that there is something to begin with.
fn change_at_random(known: &Known, case: (FormId, usize), person: Address, random: &mut Random) {
    let (race, sex) = case;
    let editor = memory(0x600);
    call!(0x1_40ca_af70, (Address, Address, bool) -> Address, editor, actor(person), true);
    call!(0x1_40ca_b620, (Address, Address, u32), editor, std::ptr::null_mut(), 1);
    for kind in [2, 3, 4] {
        call!(0x1_40ca_d7d0, (Address, i32, u32), editor, kind, random.below(20));
    }
    call!(0x1_40ca_d540, (Address, u32), editor, random.below(20));
    call!(0x1_40ca_f980, (Address, u32), editor, random.below(8));
    for region in known.regions(race)[sex] {
        call!(0x1_40ca_ed00, (Address, u32, u32, f32), editor, region.id, random.below(6), random.unit());
        call!(0x1_40ca_e010, (Address, u32, i32, f32), editor, region.id, random.below(9) as i32, random.signed_unit());
    }
    for _ in 0..4 {
        let [group, place] = [random.below(8), random.below(10)];
        call!(0x1_40cb_0210, (Address, u32, u32, f32, bool), editor, group, place, random.unit(), false);
    }
    let weight = [random.unit(), 0.25, 0.25];
    call!(0x1_40ca_ce60, (Address, *const [f32; 3]), editor, &weight);
}

fn open(world: &mut World, known: &'static Known, random: &mut Random, round: u64) -> (Ours<Engine>, Theirs, Case) {
    const CONSTRUCTOR: usize = 0x1_40b3_c330;
    /// The default object `ChargenOptionSortedList`.
    const ORDER: usize = 0x1_459d_b3b8;

    let mode = Mode::from_number((round % 4) as u32).unwrap();
    let race = RACES[usize::from(round % 7 == 6)];
    let (has_two, sex) = (mode == Mode::Beginning && round % 3 != 2, (round / 4 % 2) as usize);
    let sexes = if has_two { [0, 1] } else { [sex, 1 - sex] };
    let people = [sexes[0], sexes[1], 0].map(|sex| known.new_person(race, sex));
    let actors = people.map(actor);
    let spouses = [0, 1].map(|sex| known.new_person(race, sex));
    for (place, spouse) in [0x1_459d_ad60, 0x1_459d_ad98].into_iter().zip(spouses) {
        world.set_global(place, spouse as u64);
    }
    *lock(&ACTORS) = actors.map(|actor| actor as usize);
    // Nobody else is the player, which matters for tints.
    world.set_global(0x1_45aa_4388, actors[0] as u64);
    world.set_global(0x1_459d_6fd0, actors[0] as u64);
    let tints = memory(0x40);
    // `BSTArrayHeapAllocator` and `BSTArrayBase`
    call!(0x1_41b1_0fd0, (Address) -> Address, tints);
    call!(0x1_41b1_0d00, (Address) -> Address, tints.wrapping_byte_add(0x10));
    set(actors[0], 0xd00, tints);
    set(actors[0], 0xd10, known.loaded.address(race));

    *lock(&IS_STRICT) = round % 5 == 4;
    // All choices are in the list, except for some colors. Without a place, they would come in an order that says nothing.
    let head = |sex: usize| &known.forms.races.get(race).unwrap().data.heads[sex];
    let colors = (0..2).flat_map(|sex| &head(sex).hair_colors).map(|color| color.id);
    let colors = colors.enumerate().filter(|(place, _)| mode == Mode::Hair || place % 5 != 3).map(|(_, color)| color);
    let mut listed: Vec<_> = colors.chain(known.forms.head_parts.iter().map(|part| part.id)).collect();
    for place in (1..listed.len()).rev() {
        listed.swap(place, random.below(place as u32 + 1) as usize);
    }
    let (order, their_order) = people::order(known, &listed);
    world.set_global(ORDER, their_order as u64);

    *lock(&SCENE) = Some(Scene { has_bones: true, ..Scene::default() });
    let mut presets = Vec::new();
    for sex in 0..2 {
        for preset in head(sex).presets.iter().take(6) {
            let person = known.loaded.address(preset.id) as Address;
            known.become_somebody(person, race, sex);
            change_at_random(known, (race, sex), person, random);
            presets.push((*preset, known.looks(person)));
        }
        // The others look like everybody.
        presets.extend(head(sex).presets.iter().skip(6).map(|preset| {
            let person = known.loaded.address(preset.id) as Address;
            known.become_somebody(person, race, sex);
            (*preset, known.looks(person))
        }));
    }
    for place in 0..if has_two { 2 } else { 1 } {
        change_at_random(known, (race, sexes[place]), people[place], random);
    }
    let own_tints: Address = get(people[0], 0x300);
    if !own_tints.is_null() {
        // `BGSCharacterTint::Entries::CopyFrom`: the player has them twice.
        call!(0x1_402a_4740, (Address, Address), tints, own_tints);
    }

    let mappings = sexes.map(|sex| match round % 5 {
        2 => any_mapping(known, race, random),
        _ => known.mapping(race, sex).to_owned(),
    });
    people::set_mappings(known, race, [&mappings[sexes[0]], &mappings[sexes[1]]]);
    let editor = |place: usize| {
        let source = Source {
            forms: &known.forms,
            race: known.forms.races.get(race).unwrap(),
            sex: sexes[place],
            mode,
            regions: known.regions(race),
            mapping: Some(&mappings[place]),
            order: Some(&order),
            is_for_players: true,
            is_met: &people::ours_is_met,
        };
        Editor::new(Choices::new(&source), known.looks(people[place]), place == 0)
    };
    let opening = Opening { mode, people: [Some(editor(0)), has_two.then(|| editor(1))], is_female: sexes[0] == 1 };

    for address in [global::EDITORS, global::EDITORS + 8, global::VENDOR] {
        world.set_global(address, 0);
    }
    for (place, actor) in [global::TARGETS, global::TARGETS + 8, global::SPOUSE].into_iter().zip(actors) {
        let is_there = place == global::TARGETS || has_two;
        world.set_global(place, if is_there { actor as u64 } else { 0 });
    }
    // SAFETY: numbers in the image, which nobody else uses meanwhile.
    unsafe {
        (global::MODE as *mut u32).write(mode as u32);
        for place in global::PICKED {
            (place as *mut u32).write(0);
        }
        (global::MEETS_CAMERA as *mut bool).write(true);
        // The pictures of regions are there, although nobody looks into them.
        for sex in 0..2 {
            ((global::MASKS + sex * 0x18 + 0x10) as *mut u32).write(1);
        }
    }
    take_done();
    let start = Scene {
        has_bones: random.below(3) != 0,
        camera: 0.25,
        eyes: [(); 3].map(|()| random.signed_unit() * 500.0),
        angle: random.signed_unit() * 3.0,
        ..Scene::default()
    };
    *lock(&SCENE) = Some(start.clone());
    let (sin, cos) = start.angle.sin_cos();
    let model = MODEL.load(std::sync::atomic::Ordering::Relaxed) as Address;
    // `kWorld`, with its rows and a gap behind each.
    set(model, 0x70, [[cos, sin, 0.0, 0.0], [-sin, cos, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);
    for actor in actors {
        set(actor, 0x440, u32::from(start.has_bones) << 5);
    }

    let engine = Engine {
        basics: Basics::default(),
        opening,
        scene: start,
        layers: Layers::default(),
        looks: [Some(known.looks(people[0])), has_two.then(|| known.looks(people[1])), None],
        redraws: 0,
        sexes,
        presets,
        picked: None,
        sticks: Vec::new(),
        held: Vec::new(),
        asked: None,
        meets_camera: true,
        person: 0,
        last_presets: [0, 0].map(Value::Unsigned),
        finished: None,
    };
    know_preset(&Value::Unsigned(0));
    let dice = super::stage::Dice::now();
    let mut ours = Ours::open(looks::kind::<Engine>(), Fit::Stretch, engine);
    assert_eq!(ours.receive(&looks::opening(mode, true).unwrap()), f4_ui::Reaction::Handled);
    dice.put_back();
    let theirs = Theirs::open(CONSTRUCTOR, 0x300, ROOT);
    assert!(!ours.engine.layers.allow_actions(Actions::POINT_OF_VIEW));
    (ours, theirs, Case { mode, race, has_two, sex: sexes[0], people, spouses })
}

/// Everything in an object of a movie, in words.
fn deep(movie: &mut dyn Movie, value: &Value, members: &[&str]) -> String {
    let Value::Object(object) = value else { return format!("{value:?}") };
    let mut all = String::new();
    if movie.member(object, "length") != Value::Undefined {
        let items = f4_ui::objects::items(movie, object);
        for item in items {
            let _ = write!(all, "[{}] ", deep(movie, &item, members));
        }
        return all;
    }
    for member in members {
        let value = movie.member(object, member);
        if value != Value::Undefined {
            let _ = write!(all, "{member}: {} ", deep(movie, &value, members));
        }
    }
    all
}

fn regions_of(movie: &mut dyn Movie, root: &Object) -> String {
    const MEMBERS: [&str; 17] = [
        "name",
        "regionID",
        "banterFlavor",
        "axisArray",
        "presetCount",
        "presetIndex",
        "presetIntensity",
        "presetsSupportIntensity",
        "associatedPresetGroup",
        "headPart",
        "buttonMapping",
        "axisIndex",
        "isSlider",
        "axisSliderValue",
        "isScalingAxis",
        "axisScalingValue",
        "text",
    ];
    let regions = movie.member(root, "FacialBoneRegions");
    deep(movie, &regions, &MEMBERS)
}

/// What a movie shows. The size of everything together depends on the bar with buttons, which only ours has taken over.
fn picture(movie: &mut Running) -> Picture {
    const SIZE: std::ops::Range<usize> = 7..9;

    let mut picture = read(movie);
    for (_, values) in picture.iter_mut().take(2) {
        values.drain(SIZE);
    }
    picture
}

/// The first place where two texts differ, with what is around it.
fn first_difference(ours: &str, theirs: &str) -> Option<[String; 2]> {
    let same = ours.bytes().zip(theirs.bytes()).take_while(|(ours, theirs)| ours == theirs).count();
    let around = |text: &str| text.chars().skip(same.saturating_sub(300)).take(400).collect::<String>();
    (ours != theirs).then(|| [around(ours), around(theirs)])
}

/// The time in milliseconds, as both menus see it.
#[derive(Debug, Default)]
struct Clock {
    now: u32,
    /// The buttons of the mouse that are down.
    buttons: [bool; 2],
}

const INPUT: usize = 0x10;

fn input_of(theirs: &Theirs) -> Address {
    theirs.menu.wrapping_byte_add(INPUT)
}

fn give_button(theirs: &Theirs, event: Address) {
    call!(0x1_40b3_e300, (Address, Address), input_of(theirs), event);
}

/// An event for a key, whose name is also where keys that count again look for it.
fn key_event(action: &Action) -> Address {
    let event = button_event(action);
    set(event, 0x28, name(&action.name));
    event
}

/// A button of the mouse, as the game has it.
fn mouse_button(button: u32, value: f32, held: f32) -> Address {
    let event = key_event(&action("", value, held));
    set(event, 0x8, 1_u32);
    set(event, 0x30, button);
    event
}

/// How long the frame is that follows each step.
const LAST: u32 = 119;

/// Lets a frame pass in both. Times are so that nothing happens right at the end of one.
fn frame(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, milliseconds: u32) {
    clock.now += milliseconds;
    let seconds = milliseconds as f32 / 1000.0;
    super::stage::set_frame_time(seconds);
    // SAFETY: a number in the image, `appTimer.uiLastTime`.
    unsafe { (0x1_45b5_b6d8 as *mut u64).write(clock.now.into()) };
    if clock.buttons[0] {
        give_button(theirs, mouse_button(0, 1.0, 0.5));
    }
    for action in &ours.engine.held {
        give_button(theirs, key_event(action));
    }
    for stick in &ours.engine.sticks {
        let (side, place) = match stick {
            Stick::Left(place) => (11_u32, place),
            Stick::Right(place) => (12, place),
        };
        let event = memory(0x80);
        set(event, 0x10, 3_u32);
        set(event, 0x30, side);
        set(event, 0x38, *place);
        call!(0x1_40b3_eb60, (Address, Address), input_of(theirs), event);
    }
    let now = clock.now;
    both(
        ours,
        theirs,
        |ours| ours.advance(seconds),
        |theirs| call!(0x1_40b3_d880, (Address, f32, u64), theirs.menu, seconds, now.into()),
    );
}

/// Calls a function of the game from both movies.
fn call_both(ours: &mut Ours<Engine>, theirs: &mut Theirs, function: &str, arguments: &[Value]) {
    let (answer, expected) =
        both(ours, theirs, |ours| ours.call(function, arguments), |theirs| theirs.call(function, arguments));
    assert_eq!(answer, expected, "{function}{arguments:?}");
}

/// Lets both fill a list of their movie.
fn list_both(ours: &mut Ours<Engine>, theirs: &mut Theirs, arguments: &[Value]) {
    const MEMBERS: [&str; 2] = ["text", "applied"];
    let fill = |list: &Value| [std::slice::from_ref(list), arguments].concat();
    let ours = {
        let list = ours.movie.create_array(&[]);
        let answer = ours.call("GetFeatureData", &fill(&list));
        (answer, deep(&mut ours.movie, &list, &MEMBERS))
    };
    let theirs = {
        let list = theirs.movie.create_array(&[]);
        let answer = theirs.call("GetFeatureData", &fill(&list));
        (answer, deep(&mut theirs.movie, &list, &MEMBERS))
    };
    assert_eq!(ours, theirs, "the list of {arguments:?}");
}

/// Lets a call ask for what there is. The game's menu reads whatever is behind the last one, and the movie does not ask
/// for that.
fn keep_within(function: &str, arguments: &mut [Value], ours: &mut Ours<Engine>) {
    let count = match function {
        "SetDetailColor" => ours.call("GetDetailColorCount", &arguments[..2]).unsigned(),
        "ChangePreset" => {
            let list = ours.movie.create_array(&[]);
            ours.call("GetFeatureData", &[list.clone(), Value::Integer(6), arguments[0].clone()]);
            f4_ui::objects::items(&mut ours.movie, list.object().unwrap()).len() as u32
        }
        // All pairs of changes are for the first two axes.
        "ChangeBoneRegionMorphSlider" => 2,
        _ => return,
    };
    let last = if function == "SetDetailColor" { 2 } else { 1 };
    arguments[last] = Value::Unsigned(arguments[last].unsigned() % count.max(1));
}

/// Does one random thing in both menus, and says what.
fn step(ours: &mut Ours<Engine>, theirs: &mut Theirs, clock: &mut Clock, case: &Case, random: &mut Random) -> String {
    const KEYS: [&str; 14] = [
        "Accept",
        "Cancel",
        "XButton",
        "YButton",
        "LShoulder",
        "RShoulder",
        "LTrigger",
        "RTrigger",
        "Left",
        "Right",
        "Up",
        "Down",
        "KeyLeft",
        "KeyRight",
    ];
    /// Multiples of 17, as no time that matters is one.
    const TIMES: [u32; 4] = [17, 34, 68, 119];

    match random.below(20) {
        0 | 1 => {
            let time = TIMES[random.below(4) as usize];
            frame(ours, theirs, clock, time);
            format!("{time} ms")
        }
        2 | 3 => {
            let place = [random.below(1920) as f32, random.below(1080) as f32];
            // SAFETY: a pointer in the image, which `with_world` has set.
            let cursor = unsafe { *(0x1_45a6_7210 as *const Address) };
            set(cursor, 0x24, place.map(|side| side as i32));
            both(
                ours,
                theirs,
                |ours| ours.with(|menu, reach| menu.point(Input::MouseMoved(place), reach)),
                |theirs| {
                    let event = memory(0x40);
                    set(event, 0x10, 1_u32);
                    // `LooksMenu::ShouldHandleEvent` and `LooksMenu::HandleEvent`
                    if call!(0x1_40b3_e2c0, (Address, Address) -> bool, input_of(theirs), event) {
                        call!(0x1_40b3_e7f0, (Address, Address), input_of(theirs), event);
                    }
                },
            );
            format!("the mouse at {place:?}")
        }
        4 | 5 => {
            let button = random.below(2) as usize;
            let is_down = !clock.buttons[button];
            clock.buttons[button] = is_down;
            let event = mouse_button(button as u32, f32::from(u8::from(is_down)), if is_down { 0.0 } else { 0.5 });
            let pressed = action("", f32::from(u8::from(is_down)), if is_down { 0.0 } else { 0.5 });
            let input = Input::MouseButton { button: button as u8, is_down };
            both(
                ours,
                theirs,
                |ours| {
                    ours.act(&pressed);
                    ours.with(|menu, reach| menu.point(input, reach))
                },
                |theirs| give_button(theirs, event),
            );
            format!("the button {button} {is_down}")
        }
        6 => {
            let by = if random.below(2) == 0 { 1.0 } else { -1.0 };
            let event = mouse_button(if by > 0.0 { 2048 } else { 2304 }, by * 120.0, 0.0);
            both(
                ours,
                theirs,
                |ours| {
                    ours.act(&action("", by * 120.0, 0.0));
                    ours.with(|menu, reach| menu.point(Input::Wheel(by), reach))
                },
                |theirs| give_button(theirs, event),
            );
            format!("the wheel {by}")
        }
        7..10 => {
            let key = KEYS[random.below(KEYS.len() as u32) as usize];
            let (press, release) = (action(key, 1.0, 0.0), action(key, 0.0, 0.7));
            let give = |ours: &mut Ours<Engine>, theirs: &mut Theirs, action: &Action| {
                let event = key_event(action);
                both(ours, theirs, |ours| ours.act(action), |theirs| give_button(theirs, event));
            };
            give(ours, theirs, &press);
            let frames = random.below(6);
            for number in 0..frames {
                ours.engine.held.push(action(key, 1.0, 0.07 * (number + 1) as f32));
                frame(ours, theirs, clock, 68);
            }
            give(ours, theirs, &release);
            format!("the key {key} for {frames} frames")
        }
        10 | 11 => {
            let stick = [(); 2].map(|()| random.signed_unit());
            let stick = if random.below(2) == 0 { Stick::Left(stick) } else { Stick::Right(stick) };
            ours.engine.sticks.push(stick);
            format!("{stick:?}")
        }
        12 | 13 => {
            let shades = [0, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100, 105, 110, 115, 120, 125, 130];
            let pick = match random.below(8) {
                0 => Pick::Nothing,
                1 => Pick::Hair,
                2 => Pick::Eyes,
                _ => Pick::Face(shades[random.below(shades.len() as u32) as usize]),
            };
            scene(|scene| scene.pick = pick);
            ours.engine.picked = Some(pick);
            // `LooksMenu::ThrowPick`
            call!(0x1_40b4_1210, (),);
            ours.engine.basics.note(format!("looks for hair {}", case.mode != Mode::Face));
            format!("the pick {pick:?}")
        }
        14 => {
            let (is_loading, is_moving) = (random.below(3) == 0, random.below(3) == 0);
            (ours.engine.scene.is_loading, ours.engine.scene.is_moving) = (is_loading, is_moving);
            scene(|scene| (scene.is_loading, scene.is_moving) = (is_loading, is_moving));
            let uses_gamepad = random.below(4) == 0;
            ours.engine.basics.uses_gamepad = uses_gamepad;
            set_gamepad(uses_gamepad);
            format!("loading {is_loading}, moving {is_moving}, a gamepad {uses_gamepad}")
        }
        15 if ours.engine.asked.is_some() => {
            let (question, button) = (ours.engine.asked.take().unwrap(), random.below(2));
            let callback = *lock(&ASKED);
            if let Some(message) = looks::answered(question, button) {
                // The question whether all is done ends in a message to the menu itself.
                if question == Question::Done {
                    ours.engine.basics.messages.push(message);
                } else {
                    ours.receive(&message);
                }
            }
            // `ExitConfirmCallback` and `ChangePresetConfirmCallback`
            let function = if question == Question::Done { 0x1_40b4_4460 } else { 0x1_40b4_4440 };
            call!(function, (usize, u8), callback, button as u8);
            if question == Question::Done && button != 0 {
                // The stack of menus makes this of the message, as the menu is open.
                let again =
                    Message { menu: Name::new("LooksMenu"), kind: MessageKind::ShowAgain, payload: Payload::None };
                let (answer, expected) = both(ours, theirs, |ours| ours.receive(&again), |theirs| tell(theirs, 2));
                // Others below would get it from the game's menu, which does not matter to them.
                assert_eq!((answer, reaction(expected)), (f4_ui::Reaction::Handled, f4_ui::Reaction::PassOn));
            }
            format!("{question:?} answered with {button}")
        }
        _ => {
            let (function, mut arguments) = any_call(case, random);
            keep_within(function, &mut arguments, ours);
            if function == "GetFeatureData" {
                list_both(ours, theirs, &arguments);
            } else {
                call_both(ours, theirs, function, &arguments);
            }
            format!("{function}{arguments:?}")
        }
    }
}

/// Gives the game's menu a message of a kind.
fn tell(theirs: &Theirs, kind: u32) -> u32 {
    call!(0x1_40b3_d7a0, (Address, Address) -> u32, theirs.menu, message("LooksMenu", kind, &Data::Nothing))
}

/// Something that the movie can call.
fn any_call(case: &Case, random: &mut Random) -> (&'static str, Vec<Value>) {
    let regions = known().regions(case.race);
    let regions = regions[if case.has_two { random.below(2) as usize } else { case.sex }];
    let region = Value::Unsigned(regions[random.below(regions.len() as u32) as usize].id);
    let mut below = |limit: u32| random.below(limit);
    let [axis, group, place, color] = [Value::Unsigned(below(9)), below(8).into(), below(12).into(), below(8).into()];
    let feature = Value::Integer(below(7).cast_signed());
    let is_on = Value::Bool(below(2) == 0);
    let (choice, work, kind) = (Value::Unsigned(below(24)), Value::Integer(below(8).cast_signed()), below(40));
    // Percents, as the menu has.
    let amount = Value::Number((f64::from(random.below(101)) - 50.0) / 50.0);
    let part = Value::Number(f64::from(random.below(101)) / 100.0);
    match kind {
        0 => ("ConfirmAndCloseMenu", vec![]),
        1 => ("ChangeSex", vec![]),
        2 | 3 => ("ChangeCharacterPreset", vec![is_on]),
        4 => ("HighlightBoneRegion", vec![region]),
        5 => ("ClearBoneRegionTint", vec![]),
        // Regions of ghouls have some that the race does not, which the original does not survive.
        9 | 10 if case.race == RACES[0] => ("ChangeBoneRegionMorphSlider", vec![region, axis, amount]),
        6..11 => ("ChangeBoneRegionAxis", vec![region, axis, amount]),
        11 | 12 => ("ChangePreset", vec![region, place]),
        13 => ("ChangePresetIntensity", vec![part]),
        14 => ("GetLastCharacterPreset", vec![]),
        15 => ("StartBodyEdit", vec![]),
        16 => ("EndBodyEdit", vec![]),
        17 => ("SetSculptMode", vec![is_on]),
        18 => ("SetFeatureMode", vec![is_on]),
        19 => ("SetBumpersRepeat", vec![is_on]),
        20 => ("ChangeBeard", vec![choice]),
        21 => ("ChangeHairStyle", vec![choice]),
        22 => ("ChangeHairColor", vec![choice]),
        23 => ("ChangeColor", vec![choice]),
        24 => ("GetStepperMax", vec![feature, if is_on.is_true() { u32::MAX.into() } else { group }]),
        25 => ("GetStepperCurrent", vec![feature]),
        26 => ("NotifyForWittyBanter", vec![feature]),
        27 => ("SetHairHighlight", vec![is_on]),
        28 => ("CreateUndoPoint", vec![work, region]),
        29 => ("UndoLastAction", vec![]),
        30 => ("CreateSavePoint", vec![work, region]),
        31 => ("LoadLastSave", vec![]),
        32 => ("GetDetailIntensity", vec![group, place, is_on]),
        // What is only tried out is known by its place alone, and the movie takes it off before it shows another group.
        33 => ("SetDetailIntensity", vec![Value::Unsigned(3), place, part, true.into()]),
        34 => ("SetDetailIntensity", vec![group, place, part, false.into()]),
        35 => match random.below(4) {
            0 => ("GetDetailColorCount", vec![group, place]),
            1 => ("GetDetailColor", vec![group, place]),
            2 => ("GetHasDetailsApplied", vec![]),
            _ => ("GetExtraGroupName", vec![group]),
        },
        36 => ("SetDetailColor", vec![group, place, color]),
        37 => match random.below(4) {
            0 => ("ClearDetails", vec![]),
            1 => ("ClearPickData", vec![]),
            _ => ("ClearTemporaryDetail", vec![Value::Unsigned(3)]),
        },
        38 => ("WeightPointChange", vec![part, amount]),
        _ => {
            let within = match feature.integer() {
                6 => region,
                _ if is_on.is_true() => u32::MAX.into(),
                _ => group,
            };
            ("GetFeatureData", vec![feature, within])
        }
    }
}

/// Compares everything that both did and have.
fn compare(ours: &mut Ours<Engine>, case: &Case, where_it_is: &str) {
    let (mut done, mut expected) = (ours.engine.basics.take_done(), take_done());
    // Ours does some things at the next frame, and both come together here.
    done.deeds.sort();
    expected.deeds.sort();
    assert_eq!(done, expected, "{where_it_is}");
    let their_scene = scene(|scene| scene.clone());
    assert_eq!(ours.engine.scene.lit, their_scene.lit, "{where_it_is}");
    if let (Some(ours), Some(theirs)) = (ours.engine.scene.target, their_scene.target) {
        // One looks at a point 100 away. The original turns it with other functions for sines.
        let distance = Vec3::from_array(ours).distance(Vec3::from_array(theirs));
        assert!(distance < 0.01, "{where_it_is}: {ours:?} and {theirs:?}");
    }
    // SAFETY: a byte in the image.
    let meets_camera = unsafe { (global::MEETS_CAMERA as *const bool).read() };
    assert_eq!(ours.engine.meets_camera, meets_camera, "{where_it_is}");
    // Tints wait while a head is made, and the game hears of them afterwards.
    let is_waiting = ours.engine.scene.is_loading;
    for (place, person) in case.people.iter().enumerate().filter(|_| !is_waiting) {
        if let Some(looks) = ours.engine.looks[place].clone() {
            // The same part can come first again, which is nothing to show. The order is compared at the end.
            let [ours, theirs] = [sorted(looks), known().looks(*person)].map(|mut looks| {
                looks.head_parts.sort();
                looks
            });
            assert_same_looks(&ours, &theirs, &format!("{where_it_is}, person {place}"));
        }
    }
}

fn assert_same_looks(ours: &Looks, theirs: &Looks, where_it_is: &str) {
    assert_eq!(ours.weight, theirs.weight, "{where_it_is}");
    assert_eq!(ours.head_parts, theirs.head_parts, "{where_it_is}");
    assert_eq!((ours.hair_color, ours.beard_color), (theirs.hair_color, theirs.beard_color), "{where_it_is}");
    assert_eq!(ours.face_shapes, theirs.face_shapes, "{where_it_is}");
    // The movie can make numbers that are none.
    assert_eq!(format!("{:?}", ours.face_bones), format!("{:?}", theirs.face_bones), "{where_it_is}");
    assert_eq!(ours.tints, theirs.tints, "{where_it_is}");
    assert_eq!(
        (ours.height, ours.face, ours.body_tint),
        (theirs.height, theirs.face, theirs.body_tint),
        "{where_it_is}"
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_changes_give_the_same_face() {
    with_world(|world| {
        let (known, mut redraws, mut called) = (known(), 0, std::collections::BTreeSet::new());
        for round in 0..24 {
            let random = &mut Random::new(round);
            set_gamepad(false);
            let (mut ours, mut theirs, case) = open(world, known, random, round.into());
            let mut clock = Clock::default();
            compare(&mut ours, &case, &format!("round {round}, at the beginning"));
            for number in 0..90 {
                let what = step(&mut ours, &mut theirs, &mut clock, &case, random);
                // What changed is shown at once, as enough time passes.
                frame(&mut ours, &mut theirs, &mut clock, LAST);
                ours.engine.last_presets[ours.engine.person] = ours.call("GetLastCharacterPreset", &[]);
                let where_it_is = format!("round {round}, step {number}: {what}");
                compare(&mut ours, &case, &where_it_is);
                called.extend(what.split_once('[').map(|(function, _)| function.to_owned()));
                if number % 6 == 5 {
                    let root = ours.root.clone();
                    let regions = regions_of(&mut ours.movie, &root);
                    let root = theirs.root.clone();
                    let expected = regions_of(&mut theirs.movie, &root);
                    assert_eq!(first_difference(&regions, &expected), None, "{where_it_is}");
                    let different = differences(&picture(&mut ours.movie), &picture(&mut theirs.movie));
                    assert!(different.is_empty(), "{where_it_is}: {different:#?}");
                }
            }
            redraws += ours.engine.redraws;
            close(&mut ours, &mut theirs, &case);
        }
        assert!(redraws > 200, "{redraws}");
        let functions = looks::kind::<Engine>().functions;
        let missing: Vec<_> = functions.iter().filter(|function| !called.contains(&***function)).collect();
        assert!(missing.is_empty(), "nobody called {missing:?}");
    });
}

/// Closes both, and lets the game's menu do what it does when it is gone.
fn close(ours: &mut Ours<Engine>, theirs: &mut Theirs, case: &Case) {
    let hide = Message { menu: Name::new("LooksMenu"), kind: MessageKind::Hide, payload: Payload::None };
    let (answer, expected) = both(ours, theirs, |ours| ours.receive(&hide), |theirs| tell(theirs, 3));
    assert_eq!(answer, reaction(expected));
    assert!(ours.engine.layers.allow_actions(Actions::POINT_OF_VIEW));
    // `LooksMenu::~LooksMenu`
    call!(0x1_40b3_ced0, (Address), theirs.menu);

    let (person, looks) = ours.engine.finished.take().unwrap();
    let [first, second] = looks.map(|looks| looks.map(|looks| sorted(*looks)));
    // What `Change::Finish` says: who the player is now, and who looks like whom.
    let (player, husband) = if person == 1 { (second, first) } else { (first, None) };
    let player = player.unwrap();
    let sex = |person: Address| (get::<u32>(person, 0x70) & 1) as usize;
    let [their_player, _, their_husband] = case.people;
    assert_eq!(sex(their_player), if person == 1 { 1 } else { case.sex });
    let same = |ours: &Looks, theirs: Address, what: &str| assert_same_looks(ours, &known().looks(theirs), what);
    same(&player, their_player, "the player at the end");
    if let Some(husband) = husband {
        same(&husband, their_husband, "the husband at the end");
    }
    if matches!(case.mode, Mode::Beginning | Mode::Everything) {
        same(&player, case.spouses[sex(their_player)], "the one of the couple that the player is");
    }
    let mut done = ours.engine.basics.take_done();
    done.deeds.push("0 is dressed".into());
    if matches!(case.mode, Mode::Hair | Mode::Face) {
        done.deeds.push("0 stands up".into());
    }
    let mut expected = take_done();
    done.deeds.sort();
    expected.deeds.sort();
    assert_eq!(done, expected);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn looks_is_the_same_kind_of_menu() {
    with_world(|world| {
        let (mut ours, mut theirs, case) = open(world, known(), &mut Random::new(0), 0);
        assert_eq!(ours.behavior.features - f4_ui::menu::Features::HAS_BUTTONS, theirs.features());
        assert_eq!(ours.behavior.depth, theirs.depth());
        ours.engine.basics.take_done();
        take_done();
        close(&mut ours, &mut theirs, &case);
    });
}
