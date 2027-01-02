//! The loading screen: its hints, and the model that one can turn.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    ffi::c_void,
    fs,
};

use f4_core::{name::Name, random::Random};
use f4_formats::{
    plugin::{self, Header},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    FormId, Forms,
    condition::Conditions,
    load_order::{ADD_ONS, Found, LoadOrder, Plugin},
    record::Texts,
};
use f4_oracle::data;
use f4_platform::files::{Files, Settings as FileSettings};
use f4_ui::{
    Reaction,
    menu::Action,
    menus::loading::{self, Extent, Heard, Journey, Level, Lights, ModelSettings, Occasion, Setup, limits, simplify},
    movie::{Input, screen::Fit},
};
use f4_world::{MessageKind, Payload};
use glam::{Mat3, Vec2, Vec3};

use super::{
    boxes::NOTE,
    engine::Engine,
    pair::{Keys, Original, Pair},
    stage::{
        self, Address, Replacement, begin_anew, call, global, heard, name, nothing, read, same, say, send_data, sent,
        text, text_at, the, with_menus, write, zeros,
    },
};

const LOADING: Original = Original {
    make: 0x1_4129_66b0,
    destroy: 0x1_4129_6d40,
    receive: Some(0x1_4129_6f60),
    advance: Some(0x1_4129_7120),
    functions: Some(0x1_4129_7ae0),
    call: 0x1_4129_7b00,
};
const KEYS: Keys = Keys::Event { wants: 0x1_4129_7750, handle: 0x1_4129_7770, tells: true };

/// Things that there is one of.
mod place {
    pub const MAIN: usize = 0x1_45aa_4278;
    pub const DATA: usize = 0x1_458c_f080;
    /// `BackgroundScreenModel`
    pub const BACKGROUND: usize = 0x1_45a5_f890;
    /// Level, experience, and how much is needed.
    pub const LEVEL: usize = 0x1_45ad_be00;
    /// Whether the menu shows only an icon.
    pub const IS_SPINNER: usize = 0x1_45ad_be0f;
    /// Whether a model was asked for.
    pub const HAS_MODEL: usize = 0x1_45ad_be10;
    pub const MODEL: usize = 0x1_45ad_be38;
    /// The names of five keys, one behind the other.
    pub const KEYS: usize = 0x1_45ad_be48;
    /// Where the mouse was, and whether the key for V.A.T.S. was down.
    pub const MOUSE: usize = 0x1_45ad_bea0;
    pub const WAS_DOWN: usize = 0x1_45ad_bea8;
    /// `bUseAllNonDefaultLoadScreensFirst:Interface`
    pub const SPECIAL_FIRST: usize = 0x1_4380_8240;
    /// The imports `GetAsyncKeyState` and `GetCursorPos`.
    pub const KEY_STATE: usize = 0x1_42c1_8160;
    pub const CURSOR: usize = 0x1_42c1_81e8;
}

/// Fields of the game's menu.
mod field {
    pub const ENTRY: usize = 0x118;
    pub const ANGLE: usize = 0x19c;
    pub const TURNS: usize = 0x1a0;
    pub const ROTATION: usize = 0x1d0;
    pub const MOST: usize = 0x200;
    pub const LEAST: usize = 0x208;
    pub const TOUCHED: usize = 0x218;
    pub const SPINS: usize = 0x275;
}

/// Keys with their letters. The game asks Windows for them by the first letter of their name.
const LETTERS: [(&str, &str); 5] =
    [("Forward", "W"), ("Back", "S"), ("StrafeLeft", "A"), ("StrafeRight", "D"), ("VATS", "V")];
const LEFT_BUTTON: i32 = 1;

/// What is behind the stand-ins.
#[derive(Default)]
struct Room {
    menu: Address,
    /// The model in the game.
    node: Address,
    radius: f32,
    /// What the model is moved away from, if it has such a thing.
    target: Option<Vec3>,
    corners: Vec<Vec3>,
    turns: [f32; 2],
    zooms: [f32; 2],
    lights: Vec<loading::Light>,
    /// How the model stands, for ours.
    setup: Option<Setup>,
    heard: Heard,
    is_hologram: bool,
    mouse: [i32; 2],
    down: BTreeSet<i32>,
}

thread_local! {
    static ROOM: RefCell<Room> = RefCell::default();
    /// The dice for the game, the location of the journey, and the number of the round.
    static DICE: RefCell<Random> = RefCell::new(Random::new(1));
    static LOCATION: Cell<u32> = const { Cell::new(0) };
    static ROUND: Cell<u32> = const { Cell::new(0) };
}

fn room<R>(use_it: impl FnOnce(&mut Room) -> R) -> R {
    ROOM.with_borrow_mut(use_it)
}

/// Where on the screen a point is, for a camera that looks along y.
fn project(point: Vec3) -> Vec2 {
    Vec2::new(0.5 + point.x / (point.y * 1.2), 0.5 + point.z / (point.y * 0.7))
}

/// Whether as many conditions are true in this round.
fn are_true(count: usize) -> bool {
    count == 0 || !(count as u32 * 7 + ROUND.get()).is_multiple_of(3)
}

mod instead {
    use super::*;

    pub extern "win64" fn can_show(screen: Address) -> bool {
        let location: Address = read(the(global::PLAYER), 0xcc8);
        assert_eq!(location, LOCATION.get() as usize, "the player is there already");
        are_true(read(screen, 0x20))
    }
    pub extern "win64" fn below(count: u32) -> u32 {
        DICE.with_borrow_mut(|dice| dice.below(count))
    }
    pub extern "win64" fn text_of(screen: Address) -> Address {
        read(screen, 0x88)
    }
    pub extern "win64" fn model_of(screen: Address) -> Address {
        read(screen, 0x80)
    }
    /// `BSModelDB::Request`
    pub extern "win64" fn request(path: Address) {
        say(format!("model of {}", text_at(path)));
    }
    pub extern "win64" fn show_room(_: Address) {
        say("room true");
    }
    pub extern "win64" fn hide_room(_: Address) {
        say("room false");
    }
    pub extern "win64" fn clear() {
        say("clear effects");
    }
    pub extern "win64" fn renderer(room: Address) -> Address {
        room
    }
    /// Gives the corners of the model to who asks for its size.
    pub extern "win64" fn visit(_: Address, visitor: Address) -> u32 {
        let corners = room(|room| room.corners.clone());
        let [x, y, least, most] = [0, 8, 0x10, 0x18].map(|offset| read::<Address>(visitor, offset));
        for corner in corners {
            write(x, 0, read::<f32>(x, 0).max(corner.x));
            write(y, 0, read::<f32>(y, 0).max(corner.y));
            write(least, 0, read::<f32>(least, 0).min(corner.z));
            write(most, 0, read::<f32>(most, 0).max(corner.z));
        }
        0
    }
    pub extern "win64" fn is_ready(_: Address) -> bool {
        true
    }
    pub extern "win64" fn to_screen(_: Address, point: Address, x: Address, y: Address) {
        let place = project(read::<[f32; 3]>(point, 0).into());
        write(x, 0, place.x);
        write(y, 0, place.y);
    }
    /// `Interface3D::Renderer::MainScreen_AddSpotLight`
    pub extern "win64" fn light(
        _: Address,
        place: Address,
        target: Address,
        _: Address,
        angle: f32,
        color: Address,
        radius: f32,
        strength: f32,
        has_shadows: bool,
    ) {
        assert!(has_shadows && read::<[f32; 3]>(target, 0) == [0.0; 3]);
        let light = loading::Light { place: read(place, 0), color: read(color, 0), strength, angle, radius };
        let count = room(|room| {
            room.lights.push(light);
            room.lights.len()
        });
        if count == 3 {
            // This is the last that the game does to a new model.
            stand();
        }
    }
    pub extern "win64" fn is_sound(_: Address) -> bool {
        true
    }
    fn set_heard(sound: Address, is_heard: bool) {
        room(|room| {
            let is_turning = sound == room.menu + 0x238;
            *(if is_turning { &mut room.heard.turning } else { &mut room.heard.moving }) = is_heard;
        });
    }
    pub extern "win64" fn play(sound: Address) {
        set_heard(sound, true);
    }
    pub extern "win64" fn stop(sound: Address) {
        set_heard(sound, false);
    }
    fn set_hologram(is_on: bool) {
        if room(|room| std::mem::replace(&mut room.is_hologram, is_on)) != is_on {
            say(format!("hologram {is_on}"));
        }
    }
    pub extern "win64" fn begin_hologram(_: Address) {
        set_hologram(true);
    }
    pub extern "win64" fn end_hologram(_: bool) {
        set_hologram(false);
    }
    pub extern "win64" fn is_down(key: i32) -> i16 {
        room(|room| if room.down.contains(&key) { -1 } else { 0 })
    }
    pub extern "win64" fn mouse(place: Address) -> bool {
        write(place, 0, room(|room| room.mouse));
        true
    }
    /// `NiAVObject::GetObjectByName`
    pub extern "win64" fn target(_: Address, _: Address) -> Address {
        let Some(target) = room(|room| room.target) else { return 0 };
        let node = zeros(0x200);
        write(node, 0xa0, target.to_array());
        node
    }
    pub extern "win64" fn empty(_: Address) -> Address {
        text("")
    }
    pub extern "win64" fn zero(_: Address) -> Address {
        0
    }
}

const ROOM_PARTS: [Replacement; 49] = [
    NOTE,
    // `TESLoadScreen::CanDisplay`, `BSRandom::UnsignedInt`, `TESLoadScreen::GetLoadingText`, and its model
    (0x1_404d_ff40, instead::can_show as *const c_void),
    (0x1_41b1_2c80, instead::below as *const c_void),
    (0x1_404d_ffa0, instead::text_of as *const c_void),
    (0x1_404d_ff70, instead::model_of as *const c_void),
    (0x1_41c8_de20, instead::request as *const c_void),
    // `UIMessageQueue::AddMessage` with a `LoadingMenuData`
    (0x1_412b_abf0, send_data as *const c_void),
    (0x1_412c_0b80, instead::clear as *const c_void),
    // `BackgroundScreenModel`: `Show`, `Hide`, `SetAttachedArtObject` and `GetRenderer`
    (0x1_409e_5b20, instead::show_room as *const c_void),
    (0x1_409e_5ba0, instead::hide_room as *const c_void),
    (0x1_409e_5be0, nothing as *const c_void),
    (0x1_409e_5b00, instead::renderer as *const c_void),
    // `Interface3D::Renderer`
    (0x1_40ae_60d0, instead::light as *const c_void),
    (0x1_40ae_6290, nothing as *const c_void),
    // `ControlMap::PushInputContext`, `PopInputContext` and `GetButtonNameFromUserEvent`
    (0x1_41b2_85a0, nothing as *const c_void),
    (0x1_41b2_8690, nothing as *const c_void),
    (0x1_41b2_89a0, nothing as *const c_void),
    // `ProcessObjectsCheck`, and what it does to textures
    (0x1_40d6_9810, same as *const c_void),
    (0x1_40d6_98c0, nothing as *const c_void),
    (0x1_40d6_9940, nothing as *const c_void),
    (0x1_40d6_98e0, instead::is_ready as *const c_void),
    (0x1_40d6_a010, nothing as *const c_void),
    (0x1_40d6_9ea0, nothing as *const c_void),
    (0x1_4016_0a20, nothing as *const c_void),
    (0x1_427b_d4a0, nothing as *const c_void),
    // `ImageSpaceLUTData` and `ImageSpaceManager::SetOverrideLUTData`
    (0x1_4048_e8b0, same as *const c_void),
    (0x1_4048_eb00, nothing as *const c_void),
    (0x1_427d_ad90, nothing as *const c_void),
    (0x1_4285_7c20, nothing as *const c_void),
    (0x1_427b_02f0, nothing as *const c_void),
    // Handles of models
    (0x1_4019_5840, nothing as *const c_void),
    (0x1_400e_78b0, nothing as *const c_void),
    (0x1_41b6_e100, nothing as *const c_void),
    // `PowerArmor::QActorInPowerArmor`
    (0x1_409c_c980, nothing as *const c_void),
    // `bhkNPCollisionObject::ResetSim`
    (0x1_41d8_1150, nothing as *const c_void),
    (0x1_4129_b520, instead::visit as *const c_void),
    (0x1_41ba_d940, instead::to_screen as *const c_void),
    // `BSAudioManager::QInstance` and `GetSoundHandleByName`, and `BSSoundHandle`
    (0x1_41ac_9a70, nothing as *const c_void),
    (0x1_41ac_a530, nothing as *const c_void),
    (0x1_41ac_81f0, instead::is_sound as *const c_void),
    (0x1_41ac_8040, instead::play as *const c_void),
    (0x1_41ac_8110, instead::stop as *const c_void),
    (0x1_41ac_88c0, nothing as *const c_void),
    // `VatsEffectTarget`, and `VatsEffectControl::AddTarget` and `Disable`
    (0x1_401e_7d70, same as *const c_void),
    (0x1_401e_7e60, nothing as *const c_void),
    (0x1_401e_83e0, instead::begin_hologram as *const c_void),
    (0x1_401e_82a0, instead::end_hologram as *const c_void),
    // `LoadingMenu::Render` asks for it in another thread; there is none.
    (0x1_4129_7be0, nothing as *const c_void),
    // `atexit`
    (0x1_4293_6bcc, nothing as *const c_void),
];

/// The rotation in the game's memory, whose vectors are rows.
fn rotation_at(address: Address) -> Mat3 {
    let [x, y, z] = [0, 0x10, 0x20].map(|row| Vec3::from_array(read(address, row)));
    Mat3::from_cols(x, y, z).transpose()
}

/// How the model of the game stands now, for ours. Where it can be moved is compared first.
fn stand() {
    let (menu, node) = room(|room| (room.menu, room.node));
    let place = Vec3::from_array(read(node, 0x60));
    let setup = room(|room| {
        write(menu, field::TURNS, room.turns);
        let toward = room.target.map_or(Vec3::Y, |target| target.normalize());
        let nearest = place - toward * (room.radius * room.zooms[1]);
        let extent = Extent::of(room.corners.iter().copied());
        let [least, most] = limits(nearest, place, extent, &ModelSettings::default(), project);
        let theirs = [field::LEAST, field::MOST].map(|offset| Vec2::from_array(read(menu, offset)));
        let difference = (least - theirs[0]).abs().max((most - theirs[1]).abs()).max_element();
        assert!(difference < 0.01, "{least} {most} {theirs:?}");
        Setup {
            rotation: rotation_at(menu + field::ROTATION),
            place,
            turns: room.turns,
            zooms: room.zooms,
            radius: room.radius,
            toward,
            limits: theirs,
        }
    });
    room(|room| room.setup = Some(setup));
}

/// The loading screens of the game without its add-ons, whose texts are in files that not everybody has. Behind them are
/// some that are made up.
fn forms() -> [&'static Forms; 2] {
    const PLUGIN: &str = "Fallout4";
    let path = data::folder().join(format!("{PLUGIN}.esm"));
    let plugin = fs::read(&path).unwrap();
    let (header, _) = plugin::read(&plugin).unwrap();
    let written = path.metadata().unwrap().modified().unwrap();
    let order = LoadOrder::new(vec![Found { name: format!("{PLUGIN}.esm"), written, header }], &[], "").unwrap();

    let mut files = Files::new(data::folder());
    files.add_all(&FileSettings::default(), &ADD_ONS, &[]).unwrap();
    let table = |extension, ends| {
        StringTable::read(&files.read(&format!("Strings/{PLUGIN}_en.{extension}")).unwrap(), ends).unwrap()
    };
    let texts = Texts {
        names: table("strings", TextEnds::Zero),
        descriptions: table("dlstrings", TextEnds::Size),
        speech: table("ilstrings", TextEnds::Size),
    };
    let plugin_of_game = &order.plugins()[0];
    let mut forms = Forms::default();
    forms.load(plugin_of_game, &only_screens(&plugin), Some(&texts)).unwrap();
    let mut made_up = Forms::default();
    let header = Header { localized: false, ..plugin_of_game.header.clone() };
    let plugin = &plugin[..HEAD + size_at(&plugin, 0)];
    made_up.load(&Plugin { header, ..plugin_of_game.clone() }, &[plugin, &made_up_screens()].concat(), None).unwrap();
    [forms, made_up].map(|forms| &*Box::leak(Box::new(forms)))
}

/// Screens without models, some of them with conditions. Their texts have lines that end as in Windows.
fn made_up_screens() -> Vec<u8> {
    let field = |tag: &[u8; 4], data: &[u8]| [tag, &(data.len() as u16).to_le_bytes()[..], data].concat();
    let part = |tag: &[u8; 4], size: usize, number: u32, rest: &[u8]| {
        let mut head = [tag, &(size as u32).to_le_bytes()[..]].concat();
        head.extend(rest);
        head.extend(number.to_le_bytes());
        head.resize(HEAD, 0);
        head
    };
    let mut records = Vec::new();
    for number in 0..14_u32 {
        let mut fields = field(b"DESC", format!("Hint {number}\r\nof the test\0").as_bytes());
        for _ in 0..number % 4 {
            fields.extend(field(b"CTDA", &[0; 32]));
        }
        records.extend(part(b"LSCR", fields.len(), 0x800 + number, &[0; 4]));
        records.extend(fields);
    }
    [part(b"GRUP", HEAD + records.len(), 0, b"LSCR"), records].concat()
}

const HEAD: usize = 24;

/// The size that a record or a group says.
fn size_at(plugin: &[u8], place: usize) -> usize {
    u32::from_le_bytes(plugin[place + 4..place + 8].try_into().unwrap()) as usize
}

/// A plugin without all that is no loading screen, which takes seconds to read.
fn only_screens(plugin: &[u8]) -> Vec<u8> {
    let mut place = HEAD + size_at(plugin, 0);
    let mut kept = plugin[..place].to_vec();
    while place < plugin.len() {
        // The size of a group is with its own head.
        let end = place + size_at(plugin, place);
        if &plugin[place + 8..place + 12] == b"LSCR" {
            kept.extend(&plugin[place..end]);
        }
        place = end;
    }
    kept
}

/// The game's `TESLoadScreen`s for ours, with the data of those that have a model.
fn screens_there(forms: &Forms) -> Vec<(Address, Option<Address>)> {
    let table = zeros(0x1d8);
    write(table, 0x1d0, instead::empty as extern "win64" fn(Address) -> Address);
    let model_table = zeros(0x50);
    for offset in [0x38, 0x48] {
        write(model_table, offset, instead::zero as extern "win64" fn(Address) -> Address);
    }
    let screens = forms.loading_screens.iter().map(|form| {
        let screen = zeros(0x90);
        write(screen, 0, table);
        write(screen, 0x10, form.flags);
        write(screen, 0x14, form.id.0);
        // As many conditions as this, where the game has the first of them.
        write(screen, 0x20, form.data.conditions.0.len());
        write(screen, 0x88, text(form.data.text.as_deref().unwrap_or_default()));
        let data = form.data.model.as_ref().map(|model| {
            let data = zeros(0x50);
            write(data, 0, usize::from(model.object.is_some()));
            write(data, 0x10, model_table);
            write(screen, 0x28, data);
            let model = zeros(0x10);
            write(model, 0, model_table);
            write(model, 8, read::<Address>(name(&form.id.to_string()), 0));
            write(screen, 0x80, model);
            data
        });
        (screen, data)
    });
    screens.collect()
}

fn between(random: &mut Random, least: f32, most: f32) -> f32 {
    random.between(least, most)
}

/// Makes up how models stand in this round, and lets all screens have that.
fn furnish(random: &mut Random, screens: &[(Address, Option<Address>)]) {
    let zooms = [-between(random, 0.2, 1.0), between(random, 0.2, 1.0)];
    let turns: [i16; 2] = [[-180, 180], [-40, 60], [-180, 30], [0, 180]][random.below(4) as usize];
    let transform = zeros(0x40);
    let place = [between(random, -20.0, 20.0), between(random, 200.0, 400.0), between(random, -30.0, 30.0)];
    let angles = [0; 3].map(|_| between(random, -3.0, 3.0));
    write(transform, 0x20, place);
    write(transform, 0x2c, angles);
    write(transform, 0x38, between(random, 0.5, 2.0));
    for data in screens.iter().filter_map(|(_, data)| *data) {
        write(data, 8, turns);
        write(data, 0x40, transform);
        write(data, 0x48, zooms);
    }
    let corner = |random: &mut Random| Vec3::from([0; 3].map(|_| between(random, -60.0, 60.0)));
    let (corners, radius) = ((0..random.below(6) + 2).map(|_| corner(random)).collect(), between(random, 20.0, 100.0));
    let target = (random.below(3) == 0)
        .then(|| Vec3::new(between(random, -30.0, 30.0), between(random, 100.0, 300.0), between(random, -30.0, 30.0)));
    ROOM.set(Room { turns: turns.map(f32::from), zooms, corners, radius, target, ..Room::default() });
}

/// The model of the game is loaded.
fn finish_loading() {
    let (node, entry, table) = (zeros(0x200), zeros(0x30), zeros(0x200));
    for offset in (0..0x200).step_by(8) {
        write(table, offset, nothing as extern "win64" fn() -> usize);
    }
    write(table, 0x170, instead::target as extern "win64" fn(Address, Address) -> Address);
    write(node, 0, table);
    write(node, 8, 0x1000_u32);
    write(node, 0xbc, room(|room| room.radius));
    const LOADED: u32 = 0x3000_0000;
    write(entry, 0xc, LOADED);
    write(entry, 0x20, node);
    room(|room| room.node = node);
    let menu = room(|room| room.menu);
    write(menu, field::ENTRY, entry);
    // For ours, what the player did while there was no model does not keep the model from turning.
    write(menu, field::SPINS, true);
    write(menu, field::TOUCHED, 0_u64);
}

/// Whether both models are drawn in the same way, if there is one.
fn compare_models(pair: &mut Pair, about: &str) {
    let (menu, node, theirs) = room(|room| (room.menu, room.node, room.heard));
    assert_eq!(pair.engine.heard, if node == 0 { Heard::default() } else { theirs }, "{about}");
    let Some(ours) = pair.engine.placed.as_ref().filter(|_| node != 0) else { return };
    let place = Vec3::from_array(read(node, 0x60));
    assert!((ours.place() - place).abs().max_element() < 1e-3, "{about}: {} {place}", ours.place());
    let rotation = rotation_at(node + 0x30);
    let angle: f32 = read(menu, field::ANGLE);
    assert!(ours.rotation().abs_diff_eq(rotation, 1e-5), "{about}: {} {rotation} {angle}", ours.rotation());
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::too_many_lines, reason = "one arm for each kind of step")]
fn hints_and_models_are_the_same() {
    let forms = forms();
    let counts = Cell::new([0_u32; 4]);
    let count = |place: usize| {
        let mut now = counts.get();
        now[place] += 1;
        counts.set(now);
    };
    with_menus(&ROOM_PARTS, || {
        let screens = forms.map(screens_there);
        let data_of_game = screens.each_ref().map(|screens| {
            let list = zeros(screens.len() * 8);
            for (place, (screen, _)) in screens.iter().enumerate() {
                write(list, place * 8, *screen);
            }
            let data = zeros(0x900);
            write(data, 0x848, list);
            write(data, 0x858, screens.len() as u32);
            data
        });
        let things = [place::MAIN, place::DATA, place::BACKGROUND, place::KEY_STATE, place::CURSOR];
        let before = things.map(|thing| read::<Address>(thing, 0));
        write(place::MAIN, 0, zeros(0x100));
        // Who draws in the room, and its camera.
        write(place::BACKGROUND, 0, zeros(0x200));
        write(place::KEY_STATE, 0, instead::is_down as extern "win64" fn(i32) -> i16);
        write(place::CURSOR, 0, instead::mouse as extern "win64" fn(Address) -> bool);
        for (place, (_, letter)) in LETTERS.iter().enumerate() {
            write(place::KEYS, place * 8, read::<Address>(name(letter), 0));
        }

        // `InterfaceStrings::QLoadingMenuNewLocation`
        let new_location: Address = call!(0x1_4204_b790, fn() -> Address,);
        for round in 0..60 {
            begin_anew();
            ROUND.set(round);
            let random = &mut Random::new(round + 1);
            let which = usize::from(round % 5 == 4);
            let forms = forms[which];
            write(place::DATA, 0, data_of_game[which]);
            furnish(random, &screens[which]);
            DICE.set(Random::new(round + 100));
            let mut engine = Engine { random: Random::new(round + 100), forms: Some(forms), ..Engine::default() };
            engine.holds = |conditions: &Conditions, location| {
                assert_eq!(location.map_or(0, |location: FormId| location.0), LOCATION.get());
                are_true(conditions.0.len())
            };
            let level = Level {
                level: random.below(80) as i32 + 1,
                experience: between(random, -10.0, 300.0),
                needed: between(random, 50.0, 200.0),
            };
            engine.level = Some(level);
            write(place::LEVEL, 0, level.level);
            write(place::LEVEL, 4, [level.experience, level.needed]);
            engine.loading.special_first = round % 2 == 0;
            write(place::SPECIAL_FIRST, 0, engine.loading.special_first);
            engine.size = if round % 4 == 0 { [1280, 800] } else { stage::SCREEN.size };
            write(global::SIZE, 0, engine.size);
            let occasion = if round % 10 == 9 { Occasion::Moment } else { Occasion::Journey };
            write(place::IS_SPINNER, 0, occasion == Occasion::Moment);
            write(place::HAS_MODEL, 0, false);
            write(place::MOUSE, 0, [0_i32; 2]);
            write(place::WAS_DOWN, 0, false);

            let mut pair = Pair::new(("LoadingMenu", Fit::ShowAll), LOADING, loading::kind(occasion), engine, 0);
            room(|room| room.menu = pair.theirs.menu);
            assert_eq!(pair.open(0, Payload::None), Reaction::Handled);
            let mut is_loaded = false;
            // Sticks that are held from before count only after they were let go.
            let held = [[0.0; 2], [0.9, 0.5]][random.below(2) as usize];
            let mut sticks = [held; 2];
            for frame in 0..90 {
                let about = format!("{round} {frame}");
                let has_hints = frame > 2;
                match random.below(12) {
                    0 | 1 if frame > 0 && !(has_hints && frame < 6) => {
                        let location = random.below(3) * 0x1000;
                        LOCATION.set(if room(|room| room.lights.is_empty()) { location } else { LOCATION.get() });
                        let location = LOCATION.get();
                        let goes_inside = random.below(8) == 0;
                        call!(
                            0x1_412b_9b70,
                            fn(u32, Address, Address, bool),
                            0,
                            new_location,
                            location as usize,
                            goes_inside
                        );
                        let journey = Journey { location: (location > 0).then_some(FormId(location)), goes_inside };
                        loading::set_out(journey, &mut pair.engine);
                        assert_eq!(heard(), ["LoadingMenu 0"; 2]);
                        let payload = pair.engine.messages.pop().unwrap().payload;
                        pair.tell(MessageKind::Update, sent(), payload);
                        count(0);
                    }
                    2 if random.below(6) == 0 => {
                        pair.tell(simplify().kind, 0, simplify().payload);
                    }
                    3 if random.below(3) == 0 => {
                        pair.call("requestLoadingText", &[]);
                        count(1);
                    }
                    4 if is_loaded => {
                        let keys = ["XButton", "LTrigger", "RTrigger", "Accept"];
                        let action = Action {
                            name: Name::new(keys[random.below(4) as usize]),
                            value: random.below(2) as f32 * 0.7,
                            held: 0.1,
                            is_forbidden: false,
                        };
                        pair.press(KEYS, &action);
                    }
                    5 | 6 if is_loaded => {
                        let is_down = random.below(3) > 0;
                        room(
                            |room| {
                                if is_down { room.down.insert(LEFT_BUTTON) } else { room.down.remove(&LEFT_BUTTON) }
                            },
                        );
                        pair.point(Input::MouseButton { button: 0, is_down });
                        let mouse = [random.below(1280) as i32, random.below(720) as i32];
                        room(|room| room.mouse = mouse);
                        pair.point(Input::MouseMoved(mouse.map(|place| place as f32)));
                    }
                    7 | 8 if is_loaded => {
                        pair.engine.keys_down =
                            LETTERS.iter().filter(|_| random.below(4) == 0).map(|(action, _)| *action).collect();
                        let is_held = |action: &str| pair.engine.keys_down.contains(&action);
                        let down = LETTERS.iter().filter(|(action, _)| is_held(action));
                        let down: Vec<_> = down.map(|(_, letter)| i32::from(letter.as_bytes()[0])).collect();
                        room(|room| {
                            room.down.retain(|key| *key == LEFT_BUTTON);
                            room.down.extend(down);
                        });
                    }
                    9 | 10 if is_loaded => {
                        sticks = [0; 2].map(|_| {
                            let way = [-1.0, -0.5, 0.0, 0.0, 0.3, 0.8];
                            [0; 2].map(|_| way[random.below(6) as usize])
                        });
                    }
                    _ => {}
                }
                // An event comes while a stick is held, and when it is let go.
                for (stick, (now, last)) in sticks.into_iter().zip(pair.engine.sticks).enumerate() {
                    if now == [0.0; 2] && last == [0.0; 2] {
                        continue;
                    }
                    let event = zeros(0x48);
                    write(event, 0x30, 11 + stick as u32);
                    write(event, 0x38, now);
                    pair.theirs.run(|menu| call!(0x1_4129_7940, fn(Address, Address), menu + 0x10, event));
                }
                pair.engine.sticks = sticks;
                if has_hints && !is_loaded && random.below(10) == 0 && read(pair.theirs.menu, 0x27d) {
                    finish_loading();
                    is_loaded = true;
                    count(2);
                }
                let seconds = [0.03125, 0.03125, 0.125, 0.5][random.below(4) as usize];
                advance(&mut pair, seconds);
                compare_models(&mut pair, &about);
                if is_loaded && frame % 10 == 0 {
                    count(3);
                }
            }
            if is_loaded {
                let lights = room(|room| std::mem::take(&mut room.lights));
                assert_eq!(lights, Lights::default().all());
            }
            write(pair.theirs.menu, field::ENTRY, 0_usize);
            write(place::MODEL, 0, 0_usize);
            let (mut ours, mut theirs) = pair.close_by(MessageKind::Hide, 0, Payload::None);
            if occasion == Occasion::Moment {
                // The original hides the room that it did not show.
                theirs.retain(|what| what != "room false");
            }
            ours.sort();
            theirs.sort();
            assert_eq!(ours, theirs, "{round}");
        }
        write(place::IS_SPINNER, 0, false);
        write(place::KEYS, 0, [0_usize; 5]);
        for (thing, value) in things.into_iter().zip(before) {
            write(thing, 0, value);
        }
    });
    let counts = counts.get();
    println!("{counts:?}");
    assert!(counts.iter().zip([100, 50, 30, 150]).all(|(count, least)| *count >= least));
}

/// Lets a frame go by, in which ours learns of a new model as soon as the game's menu has it.
fn advance(pair: &mut Pair, seconds: f32) {
    pair.advance_with(seconds, |engine| engine.loaded = room(|room| room.setup.take()));
}
