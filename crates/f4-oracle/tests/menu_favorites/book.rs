//! Books and notes.

use std::{
    ffi::{c_char, c_void},
    sync::{Arc, Mutex},
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_ui::{
    Menu,
    buttons::Request,
    menu::{Action, Surface},
    menus::{
        book::{self, Approaching, BookMenu, Host, Pose, Reading, Turn},
        lock::BarHost,
    },
    movie::{Input, screen::Fit},
    names::{GameMenu, Named},
    objects::color::GameColors,
};
use f4_world::{Message, Reference, ReferenceKey, References};
use glam::{Mat3, Vec3};
use proptest::prelude::*;

use super::{
    border::{
        Address, Changed, SCREEN, WORLD, World, call, check, get, global, heard, instead::something, lock, memory,
        name_at, object_with, rounds, say, set, text_at, told, with_border, with_border_and,
    },
    ours::{Ours, note, surroundings},
    shown::{differences, read_all},
    theirs::{Theirs, listen_to_keys, message, pass},
};

const MENU: &str = "BookMenu";
/// The form of the book.
const BOOK: FormId = FormId(0x1234);

/// What is the same for both sides.
#[derive(Clone, Copy, Debug)]
struct Desk {
    /// Whether the game still loads other things.
    is_loading: bool,
    /// Whether a page turns.
    is_turning: bool,
    is_pipboy_open: bool,
}

static DESK: Mutex<Desk> = Mutex::new(Desk { is_loading: false, is_turning: false, is_pipboy_open: false });

/// The model of the book in the game, an `NiAVObject`, and the book in the world.
static MODEL: Mutex<Address> = Mutex::new(0);
static REFERENCE: Mutex<Address> = Mutex::new(0);

/// Where something is that is on the screen, in the space of a made-up camera.
fn in_space(point: [f32; 2], distance: f32) -> Vec3 {
    Vec3::new(point[0] * 3.0 - 7.0, distance * 1.5, point[1] * -2.0)
}

mod instead {
    use super::*;

    /// `JobListManager::CheckState`
    pub extern "win64" fn is_loading(_: u32) -> bool {
        lock(&DESK).is_loading
    }
    /// `BSModelDB::Demand`
    pub extern "win64" fn load(path: *const c_char, model: *mut Address) -> u32 {
        say(format!("model {}", text_at(path)));
        // SAFETY: the game gives a place for the address of the model.
        unsafe { model.write(*lock(&MODEL)) };
        0
    }
    /// `NiObject::Clone`
    pub extern "win64" fn same(object: Address) -> Address {
        object
    }
    /// `BSTextureDB::Demand`, which finds nothing.
    pub extern "win64" fn load_picture(path: *const c_char) -> u32 {
        say(format!("picture {}", text_at(path)));
        1
    }
    /// `BSScaleformExternalTexture::LoadPNG`
    pub extern "win64" fn load_drawing(_: Address, path: Address) -> bool {
        say(format!("picture {}", name_at(path)));
        false
    }
    /// `GetGraphVariableImpl`
    pub extern "win64" fn variable(_: Address, variable: Address, value: *mut bool) -> bool {
        assert_eq!(name_at(variable), "bPageFlipping");
        // SAFETY: the game gives a place for the value.
        unsafe { value.write(lock(&DESK).is_turning) };
        true
    }
    /// `NotifyAnimationGraphImpl`
    pub extern "win64" fn animate(_: Address, event: Address) -> bool {
        say(format!("turn {}", name_at(event)));
        true
    }
    /// `PipboyManager::QPipboyActive`
    pub extern "win64" fn is_pipboy_open() -> bool {
        lock(&DESK).is_pipboy_open
    }
    /// `PipboyManager::LowerPipboy`
    pub extern "win64" fn lower_pipboy(_: Address, reason: u32) {
        assert_eq!(reason, 1, "the number for reading");
        say("the Pip-Boy goes down");
    }
    /// `PipboyManager::RaisePipboy`
    pub extern "win64" fn raise_pipboy() {
        say("the Pip-Boy comes up");
    }
    /// `TESObjectREFR::GetHandle`, and what finds the reference again.
    pub extern "win64" fn handle(_: Address, handle: Address) -> Address {
        handle
    }
    pub extern "win64" fn resolve(_: Address, reference: *mut Address) -> bool {
        // SAFETY: the game gives a place for the address of the reference.
        unsafe { reference.write(*lock(&REFERENCE)) };
        true
    }
    /// `TESObjectREFR_Events::SendBookRead`
    pub extern "win64" fn tell_scripts() {
        say("scripts hear of it");
    }
    /// `TESObjectBOOK::Read`
    pub extern "win64" fn learn() {
        say("the book is read");
    }
    /// `PlayerCharacter::PickUpObject`
    pub extern "win64" fn take(_: Address, reference: Address, count: u32, _: bool) {
        assert_eq!((reference, count), (*lock(&REFERENCE), 1));
        say("the player takes it");
    }
    /// `PlayerCharacter::UpdateAnimation`
    pub extern "win64" fn move_player() {
        say("the player moves");
    }
    /// `Interface3D::Renderer::GetWorldPointFromScreenPoint`
    pub extern "win64" fn point(_: Address, place: *mut [f32; 3], point: *const [f32; 2], distance: f32) {
        // SAFETY: the game gives a place for the point, and one of the screen.
        unsafe { place.write(in_space(*point, distance).to_array()) };
    }
}

/// Our game, as far as a book asks it.
struct Engine {
    messages: Vec<Message>,
    reading: Option<Reading>,
    /// Where the model is.
    pose: Option<Pose>,
    /// How often the model moved.
    moves: u32,
}
surroundings!(Engine);

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        GameColors::default()
    }
    fn ask_bar(&mut self, _: Request) {}
}

impl Host for Engine {
    fn send(&mut self, message: Message) {
        note(&message);
    }
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
    fn reading(&mut self) -> &mut Option<Reading> {
        &mut self.reading
    }
    fn is_pipboy_open(&self) -> bool {
        lock(&DESK).is_pipboy_open
    }
    fn lower_pipboy(&mut self) {
        say("the Pip-Boy goes down");
    }
    fn raise_pipboy(&mut self) {
        say("the Pip-Boy comes up");
    }
    fn tell_scripts(&mut self, _: &Reading) {
        say("scripts hear of it");
    }
    fn learn(&mut self, book: FormId) {
        assert_eq!(book, BOOK);
        say("the book is read");
    }
    fn take(&mut self, _: ReferenceKey) {
        say("the player takes it");
    }
    fn language(&self) -> Arc<str> {
        "en".into()
    }
    fn uses_gamepad(&self) -> bool {
        lock(&WORLD).uses_gamepad
    }
    fn approaching(&self) -> Approaching {
        Approaching::default()
    }
    fn move_player(&mut self) {
        say("the player moves");
    }
    fn load_picture(&mut self, file: &str) {
        say(format!("picture {file}"));
    }
    fn forget_pictures(&mut self) {}
    fn load_model(&mut self, _: FormId) -> bool {
        let is_possible = !lock(&DESK).is_loading;
        if is_possible {
            say("model Note01/Note01.nif");
        }
        is_possible
    }
    fn place_model(&mut self, pose: Pose) {
        self.pose = Some(pose);
        self.moves += 1;
    }
    fn show_model(&mut self, _: bool) {}
    fn forget_model(&mut self) {}
    fn point_in_space(&self, [x, y]: [f32; 2], distance: f32) -> Vec3 {
        in_space([x * SCREEN[0] as f32, y * SCREEN[1] as f32], distance)
    }
    fn is_turning(&self) -> bool {
        lock(&DESK).is_turning
    }
    fn turn(&mut self, turn: Turn) {
        say(match turn {
            Turn::Next => "turn PageForward",
            Turn::Previous => "turn PageBack",
        });
    }
}

/// What somebody reads, and how they come to it.
#[derive(Clone, Debug)]
struct Case {
    text: String,
    is_in_world: bool,
    is_in_inventory: bool,
    offset: [u32; 2],
    angles: [f32; 3],
    place: [f32; 3],
    scale: f32,
    desk: Desk,
    uses_gamepad: bool,
}

fn any_text() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "A line that is long enough to need more than one line on a page of a note. ",
        "\r\n",
        "\n",
        "[pagebreak]",
        "\"Quotes\" stay",
        "<font face=\"$HandwrittenFont\" size='30'>by hand</font>",
        "<font size=\"40\">LARGE</font>",
        "<p align=\"center\">middle</p>",
        "<b>bold</b>",
        "<img src='img://textures\\interface\\note.dds' height='20' width='20'>",
        "<img src=\"img://Textures/Interface/Map.DDS\">",
        "<img src='img://Interface/Drawing.PNG'>",
        "5 < 6",
        "Ünïcode",
    ]);
    prop::collection::vec(piece, 0..60).prop_map(|pieces| pieces.concat())
}

fn any_case() -> impl Strategy<Value = Case> {
    let desk = prop::array::uniform3(any::<bool>()).prop_map(|[is_loading, is_turning, is_pipboy_open]| Desk {
        is_loading,
        is_turning,
        is_pipboy_open,
    });
    let pose = (prop::array::uniform3(-3.0..3.0_f32), prop::array::uniform3(-50.0..50.0_f32), 0.125..2.0_f32);
    (any_text(), any::<[bool; 3]>(), prop::array::uniform2(0..200_u32), pose, desk).prop_map(
        |(text, [is_in_world, is_in_inventory, uses_gamepad], offset, (angles, place, scale), desk)| Case {
            text,
            is_in_world,
            is_in_inventory,
            offset,
            angles,
            place,
            scale,
            desk,
            uses_gamepad,
        },
    )
}

/// Something that happens to both.
#[derive(Clone, Debug)]
enum Step {
    Act(&'static str, f32, f32),
    Key(u32, bool),
    Mouse([f32; 2]),
    /// A page begins to turn, or has turned.
    Turning(bool),
    /// Other things are loaded.
    Ready,
    /// So many milliseconds pass in each of so many frames.
    Wait(u32, u64),
}

fn any_step() -> impl Strategy<Value = Step> {
    let actions = ["Cancel", "Accept", "Activate", "NextPage", "PrevPage", "Jump"];
    let presses = vec![(1.0, 0.0), (1.0, 0.4), (0.0, 0.4)];
    // Shift, arrows, and a letter.
    let keys = vec![16, 37, 38, 39, 40, 39, 40, 65];
    let place = (0..1280_u16, 0..720_u16).prop_map(|(x, y)| [x.into(), y.into()]);
    prop_oneof![
        3 => (prop::sample::select(actions.to_vec()), prop::sample::select(presses))
            .prop_map(|(action, (value, held))| Step::Act(action, value, held)),
        6 => (prop::sample::select(keys), prop::bool::weighted(0.7)).prop_map(|(key, is_down)| Step::Key(key, is_down)),
        1 => place.prop_map(Step::Mouse),
        3 => prop::bool::weighted(0.2).prop_map(Step::Turning),
        3 => Just(Step::Ready),
        4 => (1..12_u32, 1..90_u64).prop_map(|(frames, milliseconds)| Step::Wait(frames, milliseconds)),
    ]
}

/// A matrix as the game has it: three rows of four numbers.
fn rows_of(turn: Mat3) -> [[f32; 4]; 3] {
    turn.transpose().to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0])
}

fn with_books(action: impl FnOnce()) {
    /// What the game has of models in menus and of effects on the picture, and its camera.
    const SCENE: usize = 0x1_45aa_4730;
    const EFFECTS: usize = 0x1_4672_20e8;
    const CAMERA: usize = 0x1_458c_eb28;
    let stands_for = |function: extern "win64" fn() -> Address| function as *const c_void;
    let nothing = super::border::instead::nothing as *const c_void;
    with_border_and(
        [told::listener()],
        [
            (0x1_40cb_ce70, instead::is_loading as *const c_void),
            (0x1_41c8_e0c0, instead::load as *const c_void),
            (0x1_41b9_4b00, instead::same as *const c_void),
            (0x1_41c9_63b0, instead::load_picture as *const c_void),
            (0x1_4211_4580, instead::load_drawing as *const c_void),
            (0x1_4081_e1a0, instead::variable as *const c_void),
            (0x1_4081_dfc0, instead::animate as *const c_void),
            (0x1_40c1_ffd0, instead::is_pipboy_open as *const c_void),
            (0x1_40c1_f810, instead::lower_pipboy as *const c_void),
            (0x1_40c1_f950, instead::raise_pipboy as *const c_void),
            (0x1_4041_1410, instead::handle as *const c_void),
            (0x1_4000_ac90, instead::resolve as *const c_void),
            (0x1_4043_4d40, instead::tell_scripts as *const c_void),
            (0x1_4033_6eb0, instead::learn as *const c_void),
            (0x1_40ae_6e60, instead::point as *const c_void),
            // `Interface3D::Renderer::GetByName` and `Create`, and what they do with the scene, its lights and its pictures.
            (0x1_40ae_5ca0, stands_for(something)),
            (0x1_40ae_59b0, stands_for(something)),
            (0x1_40ae_5ad0, nothing),
            (0x1_40ae_5bc0, nothing),
            (0x1_40ae_5eb0, nothing),
            (0x1_40ae_5ec0, nothing),
            (0x1_40ae_63d0, nothing),
            (0x1_40ae_6420, nothing),
            (0x1_40ae_6470, nothing),
            (0x1_40ae_5f80, nothing),
            (0x1_412b_6710, nothing),
            (0x1_412b_67e0, nothing),
            (0x1_412b_6870, nothing),
            (0x1_412b_6940, nothing),
            (0x1_40b3_2970, nothing),
            (0x1_41ba_55b0, nothing),
            // `NiAVObject::Update`, `TESCamera::GetCameraRoot`, and the animation of the model.
            (0x1_41ba_3be0, nothing),
            (0x1_4082_e7c0, nothing),
            (0x1_4082_18e0, nothing),
            (0x1_4081_ce90, nothing),
        ],
        || {
            const TAKE: usize = 0x760;
            const MOVE: usize = 0x4f8;
            let player = object_with(&[(TAKE, instead::take as *const _), (MOVE, instead::move_player as *const _)]);
            let _globals = [
                Changed::new(global::PLAYER, player),
                Changed::new(global::PIPBOY, memory(0x1000)),
                Changed::new(SCENE, memory(0x1000)),
                Changed::new(EFFECTS, memory(0x1000)),
                Changed::new(CAMERA, object_with(&[])),
            ];
            action();
        },
    );
}

/// Lets the game begin to read something, and says what it wanted.
fn begin_theirs(case: &Case) -> Vec<String> {
    /// The fields of a `TESObjectBOOK` with the place of its text.
    const OFFSET: usize = 0x180;
    const USERS: usize = 0x28;
    const MANY: u32 = 0x100;

    // `BookMenu::OpenBookMenu`
    // The words of a text with its length, and no labels for it.
    let letters = case.text.bytes().chain([0]).collect::<Vec<_>>().leak().as_ptr() as Address;
    let text = memory(0x10);
    set(text, 0, letters);
    set(text, 8, [case.text.len() as u16, case.text.len() as u16 + 1]);
    let book = memory(0x200);
    set(book, OFFSET, case.offset);
    let reference = object_with(&[]);
    set(reference, 0x20, get::<Address>(reference, 0));
    set(reference, USERS, MANY);
    *lock(&REFERENCE) = reference;
    let (place, turn) = (memory(0x10), memory(0x30));
    set(place, 0, case.place);
    set(turn, 0, rows_of(turned(case.angles)));
    call!(
        0x1_4125_8680,
        (Address, Address, Address, Address, Address, Address, f32, bool),
        text,
        0,
        if case.is_in_world { reference } else { 0 },
        book,
        place,
        turn,
        case.scale,
        !case.is_in_inventory,
    );
    heard()
}

fn turned([x, y, z]: [f32; 3]) -> Mat3 {
    use f4_core::maths::rotation::{AngleOrder, from_angles};
    from_angles(AngleOrder::Xyz, Vec3::new(x, y, z))
}

/// The same for ours.
fn begin_ours(case: &Case, engine: &mut Engine) -> Vec<String> {
    let mut references = References::default();
    let reference = references.add(Reference::object(FormId(1))).unwrap();
    let reading = Reading {
        book: BOOK,
        reference: case.is_in_world.then_some(reference),
        is_known_to_scripts: case.is_in_world,
        is_in_inventory: case.is_in_inventory,
        text: case.text.as_str().into(),
        text_offset: case.offset,
        start: Pose { place: Vec3::from(case.place), turn: turned(case.angles), scale: case.scale },
    };
    book::open(reading, engine);
    heard()
}

/// Where the game's model is.
fn their_pose(model: Address) -> ([[f32; 4]; 3], [f32; 3], f32) {
    (get(model, 0x30), get(model, 0x60), get(model, 0x6c))
}

/// How far two lists of numbers are apart.
fn distance<'a>(ours: impl IntoIterator<Item = &'a f32>, theirs: impl IntoIterator<Item = &'a f32>) -> f32 {
    ours.into_iter().zip(theirs).fold(0.0, |most, (ours, theirs)| most.max((ours - theirs).abs()))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn books_show_and_do_the_same() {
    with_books(|| {
        check(rounds(40), &(any_case(), prop::collection::vec(any_step(), 1..40)), |(case, steps)| {
            compare(&case, &steps)
        });
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn each_key_turns_the_same_page() {
    with_books(|| {
        let desk = Desk { is_loading: false, is_turning: false, is_pipboy_open: false };
        for (is_in_inventory, uses_gamepad) in [(false, false), (true, true)] {
            let case = Case {
                text: "Page[pagebreak]".repeat(6),
                is_in_world: true,
                is_in_inventory,
                offset: [0; 2],
                angles: [0.0; 3],
                place: [0.0; 3],
                scale: 1.0,
                desk,
                uses_gamepad,
            };
            // Forwards by each key, and back again.
            let keys = [39, 40, 39, 40, 37, 38, 38, 37].map(|code| Step::Key(code, true));
            let actions = ["NextPage", "NextPage", "PrevPage"].map(|action| Step::Act(action, 0.0, 0.4));
            let steps: Vec<_> = keys.into_iter().chain(actions).collect();
            if let Err(error) = compare(&case, &steps) {
                panic!("{error}");
            }
        }
    });
}

/// Lets both sides read the same and do the same.
fn compare(case: &Case, steps: &[Step]) -> Result<(), TestCaseError> {
    /// `BookMenu::BookMenu`
    const CONSTRUCTOR: usize = 0x1_4125_7720;

    *lock(&WORLD) = World { open: Vec::new(), uses_gamepad: case.uses_gamepad };
    *lock(&DESK) = case.desk;
    set(global::NOW, 0, 0_u64);
    let model = object_with(&[]);
    set(model, 8, 0x100_u32);
    *lock(&MODEL) = model;

    let mut engine = Engine { messages: Vec::new(), reading: None, pose: None, moves: 0 };
    let their_log = begin_theirs(case);
    prop_assert_eq!(begin_ours(case, &mut engine), their_log);

    let mut theirs = Theirs::made_by(CONSTRUCTOR, "root1");
    theirs.receive(message::SHOW, MENU, 0);
    theirs.come_on_top();
    // The manager of menus tells the menu on top that a frame has passed, after all other messages.
    theirs.receive(message::UPDATE, "TopMenu", 0);
    let their_log = heard();
    let show =
        Message { menu: GameMenu::Book.name(), kind: f4_world::MessageKind::Show, payload: f4_world::Payload::None };
    let mut ours = Ours::open(book::kind::<Engine>(), Fit::Stretch, show, engine);
    prop_assert_eq!(heard(), their_log);

    listen_to_keys(&theirs.movie);
    listen_to_keys(&ours.movie.borrow());
    for step in steps {
        let (frames, milliseconds) = if let Step::Wait(frames, each) = step { (*frames, *each) } else { (1, 33) };
        let seconds = milliseconds as f32 / 1000.0;
        let now = get::<u64>(global::NOW, 0);
        let mut is_taken = [false; 2];
        match step {
            Step::Act(action, value, held) => is_taken[1] = theirs.act(action, *value, *held),
            Step::Key(code, is_down) => {
                theirs.input(Input::Key { code: *code, is_down: *is_down });
            }
            Step::Mouse(place) => {
                theirs.input(Input::MouseMoved(*place));
            }
            Step::Turning(is_turning) => lock(&DESK).is_turning = *is_turning,
            Step::Ready => lock(&DESK).is_loading = false,
            Step::Wait(..) => {}
        }
        for _ in 0..frames {
            theirs.receive(message::UPDATE, "TopMenu", 0);
            theirs.advance(seconds);
            // Ours counts the time of a frame at its end.
            pass(milliseconds);
        }
        let their_log = heard();
        set(global::NOW, 0, now + u64::from(frames) * milliseconds);

        match step {
            Step::Act(action, value, held) => is_taken[0] = ours.act(action, *value, *held),
            Step::Key(code, is_down) => ours.input(Input::Key { code: *code, is_down: *is_down }),
            Step::Mouse(place) => ours.input(Input::MouseMoved(*place)),
            Step::Turning(_) | Step::Ready | Step::Wait(..) => {}
        }
        (0..frames).for_each(|_| ours.frame(seconds));
        // What our menu leaves to the one below goes to its own movie too, which does nothing with this key.
        let our_log: Vec<_> = heard().into_iter().filter(|line| line != "key 16 6").collect();
        prop_assert_eq!(our_log, their_log, "{:?}", step);
        prop_assert_eq!(is_taken[0], is_taken[1], "who takes {:?}", step);

        let shown = read_all(&mut ours.movie.borrow_mut());
        let different = differences(&shown, &read_all(&mut theirs.movie));
        prop_assert!(different.is_empty(), "after {step:?}: {different:?}");

        if let Some(pose) = ours.engine.pose {
            // The sine of Microsoft's library can have another last bit, and turns go through quaternions.
            const CLOSE: f32 = 2e-3;
            // The original leaves the book where it was in the last frame before the end, and ours ends there.
            let end = ours.engine.point_in_space([0.5, 0.5], 36.0);
            if pose.place != end {
                let (turn, place, scale) = their_pose(model);
                let ours = rows_of(pose.turn);
                let is_same = distance(ours.as_flattened(), turn.as_flattened()) < CLOSE
                    && distance(&pose.place.to_array(), &place) < CLOSE * 50.0
                    && (pose.scale - scale).abs() < CLOSE;
                prop_assert!(is_same, "{pose:?} {turn:?} {place:?} {scale}");
            }
        }
    }
    theirs.close();
    let their_log = heard();
    ours.close();
    prop_assert_eq!(heard(), their_log);
    Ok(())
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_book_is_the_same_kind_of_menu() {
    with_books(|| {
        *lock(&WORLD) = World::default();
        let theirs = Theirs::made_by(0x1_4125_7720, "root1");
        let (ours, behavior) = (book::kind::<Engine>().behavior, theirs.behavior());
        assert!(matches!(ours.surface, Surface::Model(_)));
        assert_eq!(f4_ui::menu::Behavior { surface: behavior.surface, ..ours }, behavior);
        let action = Action { name: Name::new("Cancel"), value: 1.0, held: 0.0, is_forbidden: true };
        assert_eq!(Menu::<Engine>::wants(&BookMenu::default(), &action), theirs.wants_forbidden("Cancel"));
        theirs.close();
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn names_of_files_are_the_same() {
    /// `RemapTable::QInstance`, which gives the letters that stand for others in the names of files.
    const LETTERS: usize = 0x1_4125_a350;
    with_border([], || {
        let table = call!(LETTERS, () -> *const [u8; 256],);
        // SAFETY: the table has 256 letters.
        let table = unsafe { *table };
        for letter in (1..=127_u8).map(char::from).filter(|letter| !['\'', '"', '>', '<', '\r'].contains(letter)) {
            let prepared = book::prepare(&format!("<img src='img://{letter}'>"));
            assert_eq!(prepared.pictures, [char::from(table[letter as usize]).to_string()]);
        }
    });
}
