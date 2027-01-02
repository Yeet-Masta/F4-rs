//! The game's own menus, with the made-up game behind them.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::{CString, c_char, c_void},
    sync::OnceLock,
};

use f4_oracle::game::Game;
use f4_platform::settings::current::Value as Setting;
use f4_ui::{
    Value,
    hud::colors::Palette,
    movie::{Input, Nobody},
    objects::color::{Color, GameColors},
};
use f4_world::MessageKind;

use super::{
    areas::{self, Areas},
    border::{self, Hand, NOW, Save, TOPICS, change_world, say, world},
    ours::{self, ADD_ONS, LEFT_OUT, SCREEN, WITH_CHARACTER},
    player::{Replaced, Running, original},
    world::{Address, Given, World as Globals, call, get, memory, name, set, text, text_at},
};

/// Places of variables of the game.
mod global {
    pub const MESSAGES: usize = 0x1_458d_0ac8;
    pub const QUESTIONS: usize = 0x1_458d_0ae8;
    pub const SAVES: usize = 0x1_45a7_35c8;
    pub const SAVE_LIST: usize = 0x1_459d_a208;
    pub const CONTROLS: usize = 0x1_459d_a210;
    pub const DEVICES: usize = 0x1_45a5_f668;
    pub const BACKGROUND: usize = 0x1_45a5_f890;
    pub const FORMS: usize = 0x1_458c_f080;
    pub const IMAGE_SPACE: usize = 0x1_4672_20e8;
    pub const PREFERENCES: usize = 0x1_45b5_be58;
    pub const UI: usize = 0x1_458d_0898;
    pub const APP: usize = 0x1_45aa_4278;
    pub const VIDEOS: usize = 0x1_4659_3be8;
    /// The `FlatScreenModel`, which all menus ask for the name of their first model.
    pub const SCREEN_MODEL: usize = 0x1_45a6_00f0;
    pub const SERVICE: usize = 0x1_45a6_79f0;
    /// Where the executable has the addresses of `GetTickCount64`, `sscanf_s` and `_strtoui64`.
    pub const CLOCK: usize = 0x1_42c1_7510;
    pub const SCAN: usize = 0x1_42c1_7fd8;
    pub const NUMBER: usize = 0x1_42c1_7970;
    /// The file with the music, and how much quieter it is.
    pub const MUSIC: usize = 0x1_45ad_c0f8;
    pub const MUSIC_QUIETER: usize = 0x1_45ad_bf98;
    /// Whether the program has just begun, and begins with a video.
    pub const IS_FIRST: usize = 0x1_4380_8992;
    /// The player agreed to leave without a save.
    pub const IS_AGREED: usize = 0x1_45a6_7da1;
    /// The page with mods.
    pub const SHAPE_OF_SCREEN: usize = 0x1_4654_1f68;
}

/// A menu of the game: how it is made, and what its functions are called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    constructor: usize,
    /// The table with its functions.
    table: usize,
    /// The function that names what the movie can call.
    names: usize,
    /// Whether it is the main menu, which has the picture behind it as its own.
    is_main: bool,
}

pub const PAUSE: Kind =
    Kind { name: "PauseMenu", constructor: 0x1_40b7_e6d0, table: 0x1_42d2_1298, names: 0x1_40b7_f630, is_main: false };
pub const MAIN: Kind =
    Kind { name: "MainMenu", constructor: 0x1_4129_ff30, table: 0x1_42d8_ad48, names: 0x1_412a_06c0, is_main: true };
pub const CREDITS: Kind = Kind {
    name: "CreditsMenu",
    constructor: 0x1_4126_a1a0,
    table: 0x1_42d8_6798,
    names: 0x1_4126_a460,
    is_main: false,
};
thread_local! {
    static QUEUE: RefCell<Vec<Sent>> = const { RefCell::new(Vec::new()) };
    /// The `IMessageBoxCallback` of each question.
    static CALLBACKS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static IS_MAIN: Cell<bool> = const { Cell::new(false) };
    /// Whether the game draws no models of items, as it does while a menu is over them.
    static IS_FROZEN: Cell<bool> = const { Cell::new(false) };
    /// The `Call` of the menu, and the names of its functions by number.
    static CALL: Cell<usize> = const { Cell::new(0) };
    static NAMES: RefCell<HashMap<usize, String>> = RefCell::default();
    /// The form that was asked for last.
    static ASKED: Cell<u32> = const { Cell::new(0) };
    /// How much of the credits is read.
    static READ: Cell<usize> = const { Cell::new(0) };
    static VIDEO: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A message that the game has sent.
struct Sent {
    menu: String,
    kind: u32,
    data: usize,
}

/// A text that lives for ever, as the game keeps its address.
fn lasting(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// Objects that are made up, and made only once.
struct MadeUp {
    saves: usize,
    topics: Vec<usize>,
    videos: usize,
    app: usize,
    defaults: usize,
    utility: usize,
    audio: usize,
    any: usize,
}

fn made_up() -> &'static MadeUp {
    static MADE: OnceLock<MadeUp> = OnceLock::new();
    MADE.get_or_init(|| {
        let text_table = memory(0x80);
        set(text_table, 0x40, title_of as *const c_void);
        let topics = TOPICS.map(|[title, _]| {
            let form = memory(0x100);
            set(form, 0x20, text_table);
            set(form, 0x28, lasting(title));
            set(form, 0x70, name(title));
            form as usize
        });
        let list = memory(0x40);
        let items = memory(0x40);
        topics.iter().enumerate().for_each(|(index, topic)| set(items, index * 8, *topic));
        set(list, 0x20, items);
        set(list, 0x30, topics.len() as u32);
        let defaults = memory(0x1000);
        set(defaults, 0x20 + 8 * 0xe4, list);
        set(defaults, 0x20 + 8 * 0xe5, list);
        let videos = memory(0x100);
        set(videos, 0x18, memory(0x80));
        let [saves, app, utility, audio, any] = [0x200, 0x200, 0x200, 0x400, 0x1000].map(|size| memory(size) as usize);
        MadeUp {
            saves,
            topics: topics.into(),
            videos: videos as usize,
            app,
            defaults: defaults as usize,
            utility,
            audio,
            any,
        }
    })
}

fn at(address: usize) -> Address {
    address as Address
}

fn save_at(entry: Address) -> Save {
    let file = text_at(get(entry, 0));
    world(|world| world.saves.iter().find(|save| save.file == file).cloned()).expect("a save that is there")
}

fn say_message(sent: &Sent) {
    let kind = match sent.kind {
        0 => MessageKind::Update,
        1 => MessageKind::Show,
        3 => MessageKind::Hide,
        6 => MessageKind::Custom,
        other => panic!("message {other}"),
    };
    let kind = ours::kind_name(kind);
    if sent.data == 0 {
        say(format!("{} {kind}", sent.menu));
    } else {
        let what: usize = get(at(sent.data), 0x20);
        say(format!("{} {kind} {} {}", sent.menu, text(what), get::<u8>(at(sent.data), 0x28) != 0));
    }
}

fn send(menu: *const usize, kind: u32, data: usize) {
    // SAFETY: the game gives a name.
    let sent = Sent { menu: text(unsafe { *menu }), kind, data };
    if sent.menu == "CursorMenu" {
        return;
    }
    // The game tells itself who has signed in, and that the saves are listed.
    const TO_ITSELF: [&str; 3] = ["ValidateUserFinishedFS", "RefreshUserNameAndIconFS", "LoadSaveListFinishedFS"];
    if data == 0 || !TO_ITSELF.contains(&&*text(get(at(data), 0x20))) {
        say_message(&sent);
    }
    QUEUE.with_borrow_mut(|queue| queue.push(sent));
}

/// The colors by the settings that the game has now.
fn colors() -> GameColors {
    let byte = |name| match border::setting(name) {
        Setting::Integer(number) => number,
        other => panic!("{other:?}"),
    };
    let palette = Palette {
        chosen_red: byte("iHUDColorR:Interface"),
        chosen_green: byte("iHUDColorG:Interface"),
        chosen_blue: byte("iHUDColorB:Interface"),
        ..Palette::default()
    };
    palette.colors(false)
}

fn set_colors() {
    let colors = colors();
    let all: [Color; 8] = [
        colors.hud,
        colors.chosen,
        colors.power_armor,
        colors.warning,
        colors.other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    call!(0x1_420f_1f40, (*const [Color; 8]), &all);
}

/// What a `GFx::Value` is.
fn describe(value: Address) -> String {
    let (kind, bits): (u32, u64) = (get(value, 8), get(value, 0x10));
    match kind & 0x8f {
        0 => "undefined".into(),
        1 => "null".into(),
        2 => (bits as u8 != 0).to_string(),
        3 => f64::from(bits as u32 as i32).to_string(),
        4 => f64::from(bits as u32).to_string(),
        5 => f64::from_bits(bits).to_string(),
        6 => {
            const IS_OWNED: u32 = 0x40;
            let text = if kind & IS_OWNED != 0 {
                // SAFETY: Scaleform has the text, and this is the address of its address.
                unsafe { *(bits as *const *const c_char) }
            } else {
                bits as *const c_char
            };
            format!("{:?}", text_at(text))
        }
        _ => "object".into(),
    }
}

/// The title of a topic, or the name of a kind of sounds.
extern "win64" fn title_of(part: Address) -> *const c_char {
    get(part, 8)
}

/// The shop of Bethesda.net is left out, so the movie gets another answer here than from the game.
const SHOP: &str = "GetShowCreationClubOption";
/// Whether there is an entry for mods.
const MODS: &str = "GetShowBethesdaNetOption";

mod instead {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }
    pub extern "win64" fn yes() -> bool {
        true
    }
    pub extern "win64" fn clock() -> u64 {
        NOW.get()
    }
    pub extern "win64" fn exists(path: *const c_char) -> bool {
        ["Interface/MainMenu.swf", "Interface/CreditsMenu.swf"].contains(&&*text_at(path))
    }
    /// `PauseMenu::Call` and the others, with a note before and after.
    pub extern "win64" fn call(menu: Address, parameters: Address) {
        let number: usize = get(parameters, 0x30);
        let name = NAMES.with_borrow(|names| names[&number].clone());
        let has_character = WITH_CHARACTER.contains(&&*name);
        let (arguments, count): (Address, u32) = (get(parameters, 0x20), get(parameters, 0x28));
        let count = if has_character { 0 } else { count as usize };
        // SAFETY: so many values lie there.
        let words: Vec<_> = (0..count).map(|index| describe(unsafe { arguments.byte_add(index * 0x20) })).collect();
        say(format!("call {name}({})", words.join(", ")));
        if name == LEFT_OUT {
            return;
        }
        if name == "onSettingsValueChange" {
            // The list of settings has its usual value for the effects as a whole number. The game takes only others, so
            // that this setting stays as it is when all go back to what is usual. Ours changes it.
            const NUMBER: u32 = 5;
            // SAFETY: the second value of two.
            let chosen = unsafe { arguments.byte_add(0x20) };
            let kind: u32 = get(chosen, 8);
            if let 3 | 4 = kind & 0xf {
                set(chosen, 0x10, f64::from(get::<u32>(chosen, 0x10)));
                set(chosen, 8, NUMBER);
            }
        }
        call!(CALL.get(), (Address, Address), menu, parameters);
        let result: Address = get(parameters, 0);
        if name == SHOP || name == MODS && !world(|world| world.shows_mods) {
            const TRUTH: usize = 0x10;
            set(result, TRUTH, false);
        }
        if !has_character && !result.is_null() {
            let answer = describe(result);
            if answer != "undefined" {
                say(format!("call {name} gives {answer}"));
            }
        }
    }
    pub extern "win64" fn note_name(_: Address, name: *const c_char, number: u32) {
        NAMES.with_borrow_mut(|names| names.insert(number as usize, text_at(name)));
    }
    pub extern "win64" fn send_plain(_: Address, menu: *const usize, kind: u32) {
        send(menu, kind, 0);
    }
    pub extern "win64" fn send_data(_: Address, menu: *const usize, kind: u32, data: &mut usize) {
        // The message has the data from now on.
        send(menu, kind, std::mem::take(data));
    }
    pub extern "win64" fn show_hud() {
        say("HUDMenu show");
    }
    fn say_keys(context: u32, is_added: bool) {
        say(match context {
            3 => format!("keys VirtualController {is_added}"),
            0x15 => format!("keys Pause {is_added}"),
            other => panic!("keys {other}"),
        });
    }
    pub extern "win64" fn add_keys(_: Address, context: u32) {
        say_keys(context, true);
    }
    pub extern "win64" fn remove_keys(_: Address, context: u32) -> bool {
        say_keys(context, false);
        true
    }
    pub extern "win64" fn push_mode(mode: *const usize) {
        // SAFETY: a mode is its name.
        say(format!("hud {} true", text(unsafe { *mode })));
    }
    pub extern "win64" fn pop_mode(mode: *const usize) {
        // SAFETY: as above.
        say(format!("hud {} false", text(unsafe { *mode })));
    }
    pub extern "win64" fn play(sound: *const c_char) {
        say(format!("sound {}", text_at(sound)));
    }
    pub extern "win64" fn play_file(sound: *const c_char, quieter: u32) {
        say(format!("sound {} {quieter}", text_at(sound)));
    }
    pub extern "win64" fn show_background() {
        if IS_MAIN.get() {
            say("background true");
        }
    }
    pub extern "win64" fn hide_background() {
        if IS_MAIN.get() {
            say("background false");
        }
    }
    pub extern "win64" fn freeze_time(_: Address, is_frozen: bool) {
        if IS_FROZEN.replace(is_frozen) != is_frozen {
            say(format!("pause {is_frozen}"));
        }
    }
    pub extern "win64" fn first_help() {
        say("help");
    }
    pub extern "win64" fn can_save() -> bool {
        world(|world| world.can_save)
    }
    pub extern "win64" fn can_load() -> bool {
        world(|world| world.can_load)
    }
    pub extern "win64" fn has_saves() -> bool {
        world(|world| !world.saves.is_empty())
    }
    pub extern "win64" fn has_mods() -> bool {
        world(|world| world.has_mods)
    }
    pub extern "win64" fn difficulty() -> u32 {
        world(|world| world.difficulty)
    }
    pub extern "win64" fn set_difficulty(_: Address, number: u32) {
        say(format!("difficulty {number}"));
        change_world(|world| world.difficulty = number);
    }
    pub extern "win64" fn uses_gamepad() -> bool {
        world(|world| world.uses_gamepad)
    }
    /// `BGSSaveLoadManager::BuildSaveGameList`. The oldest save is the first one there.
    pub extern "win64" fn list_saves(saves: Address, character: u64) {
        let found = world(|world| world.saves_of(character as u32));
        let entries = memory(8 * found.len().max(1));
        for (index, save) in found.iter().rev().enumerate() {
            let entry = memory(0x80);
            set(entry, 0, lasting(&save.file));
            if !save.place.is_empty() {
                set(entry, 0x18, lasting(save.place));
            }
            set(entry, 0x30, if save.problem == 2 { 0_u32 } else { 1000 });
            set(entry, 0x3c, save.experience);
            set(entries, index * 8, entry);
        }
        set(saves, 0x8, entries);
        set(saves, 0x18, found.len() as u32);
        set(saves, 0x20, true);
        set(saves, 0x24, found.len() as u32);
        set(saves, 0x30, character);
    }
    /// `BGSSaveLoadManager::QueueBuildSaveGameList`, which another thread does in the game.
    pub extern "win64" fn list_saves_later(saves: Address, finished: usize) {
        list_saves(saves, get(saves, 0xd8));
        call!(finished, (bool), true);
    }
    pub extern "win64" fn forget_saves(saves: Address) {
        set(saves, 0x18, 0_u32);
        set(saves, 0x20, false);
        set(saves, 0x24, 0_u32);
    }
    pub extern "win64" fn show_character(saves: Address, character: u64) {
        set(saves, 0xd8, character);
    }
    /// `BGSSaveLoadManager::FillPlayerIDNameMap`
    pub extern "win64" fn list_characters(saves: Address) {
        const ENTRY: usize = 0x18;
        let characters = world(border::World::characters);
        let table = memory(ENTRY * (characters.len() + 1));
        for (index, (number, who)) in characters.iter().enumerate() {
            set(table, index * ENTRY, u64::from(*number));
            set(table, index * ENTRY + 8, name(who));
            set(table, index * ENTRY + 0x10, usize::MAX);
        }
        set(saves, 0x98, table);
        set(saves, 0x7c, characters.len() as u32 + 1);
        set(saves, 0x80, 1_u32);
    }
    pub extern "win64" fn character_of(file: *const c_char) -> u64 {
        let file = text_at(file);
        world(|world| world.saves.iter().find(|save| save.file == file).map_or(0, |save| save.character.into()))
    }
    pub extern "win64" fn delete_save(entry: Address) {
        let save = save_at(entry);
        say(format!("delete {}", save.file));
        change_world(|world| world.saves.retain(|one| one.file != save.file));
        let saves = at(made_up().saves);
        let (entries, count): (Address, u32) = (get(saves, 8), get(saves, 0x18));
        let all: Vec<Address> = (0..count as usize).map(|index| get(entries, index * 8)).collect();
        for (index, one) in all.into_iter().filter(|one| *one != entry).enumerate() {
            set(entries, index * 8, one);
        }
        set(saves, 0x18, count - 1);
        set(saves, 0x24, count - 1);
    }
    pub extern "win64" fn save_over(entry: Address) {
        say(format!("save over {}", save_at(entry).file));
    }
    pub extern "win64" fn save_new() -> bool {
        say("request Save");
        true
    }
    pub extern "win64" fn task(_: Address, task: u32) {
        say(match task {
            0x2 => "request ForceSave",
            0x8 => "request QuickSave",
            0x4000 => "request SaveAndQuit",
            0x1_0000 => "request SaveAndQuitToDesktop",
            other => panic!("task {other:#x}"),
        });
    }
    pub extern "win64" fn is_corrupt(entry: Address) -> bool {
        save_at(entry).problem == 1
    }
    pub extern "win64" fn is_modded(entry: Address) -> bool {
        save_at(entry).is_modded
    }
    pub extern "win64" fn is_quick(entry: Address) -> bool {
        save_at(entry).kind == 1
    }
    pub extern "win64" fn is_exit(entry: Address) -> bool {
        save_at(entry).kind == 2
    }
    pub extern "win64" fn level(entry: Address) -> u32 {
        save_at(entry).level
    }
    pub extern "win64" fn player_name(entry: Address) -> *const c_char {
        lasting(save_at(entry).name)
    }
    pub extern "win64" fn play_time(entry: Address) -> *const c_char {
        lasting(save_at(entry).play_time)
    }
    pub extern "win64" fn picture_height(entry: Address) -> u32 {
        say(format!("picture {}", save_at(entry).file));
        0
    }
    /// `MessageMenuManager::Create`, with the texts of four buttons.
    pub extern "win64" fn ask(
        _: Address,
        _: *const c_char,
        text: *const c_char,
        callback: usize,
        _: u32,
        first: *const c_char,
        second: *const c_char,
        _: *const c_char,
        _: *const c_char,
        _: bool,
    ) {
        let buttons: Vec<_> = [first, second].map(text_at).into_iter().filter(|text| !text.is_empty()).collect();
        say(format!("ask {} {buttons:?}", text_at(text)));
        CALLBACKS.with_borrow_mut(|callbacks| callbacks.push(callback));
    }
    pub extern "win64" fn save_settings() -> bool {
        say("save settings");
        true
    }
    pub extern "win64" fn save_keys() {
        say("save keys");
    }
    /// `StartMenuBase::ResetControlsToDefaults`
    pub extern "win64" fn reset_keys(menu: Address) {
        set(menu, 0x221, true);
    }
    pub extern "win64" fn recolor() {
        set_colors();
    }
    pub extern "win64" fn audio() -> usize {
        made_up().audio
    }
    pub extern "win64" fn set_volume(_: Address, volume: f32) {
        say(format!("volume 0 {}", volume.to_bits()));
        change_world(|world| world.volume = volume);
        set(at(made_up().audio), 0x210, volume);
    }
    /// `TESForm::GetFormByNumericID`, for kinds of sounds and the quest of the beginning.
    pub extern "win64" fn form(number: u32) -> Address {
        const CATEGORY: u8 = 0x86;
        const QUEST: u8 = 0x50;
        ASKED.set(number);
        let is_category = world(|world| world.volumes.iter().any(|one| one.0 == number));
        let form = memory(0x100);
        set(form, 0x1a, if is_category { CATEGORY } else { QUEST });
        form
    }
    pub extern "win64" fn set_category_volume(_: Address, volume: f32) {
        let number = ASKED.get();
        say(format!("volume {number} {}", volume.to_bits()));
        change_world(|world| world.volumes.iter_mut().filter(|one| one.0 == number).for_each(|one| one.2 = volume));
        set_categories();
    }
    pub extern "win64" fn defaults() -> usize {
        made_up().defaults
    }
    pub extern "win64" fn topic(_: Address, index: u32) -> usize {
        made_up().topics.get(index as usize).copied().unwrap_or(0)
    }
    pub extern "win64" fn topic_text(form: usize, to: *mut usize) {
        let index = made_up().topics.iter().position(|topic| *topic == form).expect("one of the topics");
        // SAFETY: the game gives the place of a name.
        unsafe { *to = super::super::world::exact_name(TOPICS[index][1]) };
    }
    pub extern "win64" fn statistic(_: Address, value: &mut i32) -> bool {
        *value = world(|world| world.has_left_survival).into();
        true
    }
    pub extern "win64" fn set_statistic() {
        say("left survival");
        change_world(|world| world.has_left_survival = true);
    }
    pub extern "win64" fn refresh_armor() {
        say("armor");
    }
    pub extern "win64" fn light(_: Address, is_on: bool) {
        if is_on {
            say("light");
        }
    }
    pub extern "win64" fn fade(_: bool, seconds: f32) {
        say(format!("fade {seconds}"));
    }
    pub extern "win64" fn close_workshop() {
        say("close workshop");
    }
    pub extern "win64" fn utility() -> usize {
        made_up().utility
    }
    /// `BSSystemUtility::DisplaySelectUserDialogAsync`, as the version for Steam does it.
    pub extern "win64" fn choose_user(utility: Address, callback: extern "win64" fn(bool)) {
        let was_there = get(utility, 0xe4);
        set(utility, 0xe4, true);
        change_world(|world| world.has_begun = true);
        callback(was_there);
    }
    pub extern "win64" fn user_name(_: Address, to: *mut u8) {
        // SAFETY: the game gives room for a name.
        unsafe { *to = 0 };
    }
    pub extern "win64" fn add_on_is_there(_: Address, number: u32) -> bool {
        world(|world| world.add_ons[number as usize - 1][0])
    }
    pub extern "win64" fn is_loaded(_: Address, plugin: *const c_char) -> usize {
        let plugin = text_at(plugin);
        let index = ADD_ONS.iter().position(|name| *name == plugin).expect("an add-on");
        world(|world| world.add_ons[index][1]).into()
    }
    pub extern "win64" fn video(settings: Address, file: *const c_char) -> Address {
        VIDEO.replace(text_at(file));
        settings
    }
    pub extern "win64" fn play_video() -> bool {
        let file = VIDEO.take();
        say(format!("video {}", if file == "MainMenuLoop.bk2" { &file } else { "intro" }));
        change_world(|world| world.is_video_running = true);
        sync();
        true
    }
    pub extern "win64" fn stop_video() {
        say("stop video");
        change_world(|world| world.is_video_running = false);
        sync();
    }
    pub extern "win64" fn music_plays() -> bool {
        world(|world| world.is_music_playing)
    }
    pub extern "win64" fn play_music() {
        let quieter: u16 = get(at(global::MUSIC_QUIETER), 0);
        let file = text_at(get(at(global::MUSIC), 0));
        say(if quieter == 2000 { "other music".into() } else { format!("music {file} {quieter}") });
        change_world(|world| world.is_music_playing = true);
    }
    pub extern "win64" fn stop_music(_: Address, fade: u16) -> bool {
        say(format!("stop music {fade}"));
        change_world(|world| world.is_music_playing = false);
        true
    }
    pub extern "win64" fn resume_sounds(_: Address, _: bool, fade: u16) {
        say(format!("resume sounds {fade}"));
    }
    pub extern "win64" fn some_category() -> usize {
        made_up().any
    }
    pub extern "win64" fn has_data() -> bool {
        world(|world| world.has_data)
    }
    pub extern "win64" fn prepare_world() {
        say("prepare world");
    }
    pub extern "win64" fn begin_quest() -> bool {
        say("new game");
        true
    }
    /// `BGSObjectInstance`, for nothing.
    pub extern "win64" fn no_object(instance: Address) -> Address {
        set(instance, 0, [0_usize; 2]);
        instance
    }
    /// `BSResourceNiBinaryStream`, for the file with the credits.
    pub extern "win64" fn open_credits(stream: Address) -> Address {
        READ.set(0);
        let functions = memory(0x40);
        set(functions, 8, yes as *const c_void);
        set(functions, 0x28, read_credits as *const c_void);
        set(stream, 0, functions);
        stream
    }
    pub extern "win64" fn read_credits(_: Address, to: &mut u8, _one: u32) -> u64 {
        let text = super::super::credits::text();
        let Some(byte) = text.get(READ.get()) else { return 0 };
        *to = *byte;
        READ.set(READ.get() + 1);
        1
    }
    pub extern "win64" fn quit() {
        say("quit");
        change_world(|world| world.is_leaving = true);
        sync();
    }
    /// `sscanf_s` for the number of the quest.
    pub extern "win64" fn scan(_: *const c_char, _: *const c_char, number: &mut u32) -> i32 {
        *number = 0x1_ed86;
        1
    }
    /// `_strtoui64` for a text that begins with a digit, or has no number.
    pub extern "win64" fn number(text: *const c_char, end: &mut *const c_char, _base: i32) -> u64 {
        let words = text_at(text);
        let digits = words.bytes().take_while(u8::is_ascii_digit).count();
        // SAFETY: the digits are inside the text.
        *end = unsafe { text.add(digits) };
        if digits == 0 { 0 } else { words[..digits].parse().unwrap_or(u64::MAX) }
    }
}

/// Lets the game find the kinds of sounds, each as it is now.
fn set_categories() {
    const SHOWN: u32 = 2;
    let all = world(|world| world.volumes.clone());
    let table = memory(0x80);
    set(table, 0x40, title_of as *const c_void);
    let forms = memory(8 * all.len().max(1));
    for (index, (number, title, volume, usual)) in all.iter().enumerate() {
        let form = memory(0x100);
        set(form, 0x14, *number);
        set(form, 0x20, table);
        set(form, 0x28, lasting(title));
        set(form, 0x48, *volume);
        set(form, 0x60, SHOWN);
        set(form, 0x74, *usual);
        set(forms, index * 8, form);
    }
    let handler: Address = get(at(global::FORMS), 0);
    set(handler, 0xcf8, forms);
    set(handler, 0xd08, all.len() as u32);
}

/// Gives the game what it looks up in its variables, after the world has changed.
pub fn sync() {
    const IS_LOADED: usize = 0x1_45aa_425d;
    let made = made_up();
    let [has_data, is_running, has_begun] = world(|world| [world.has_data, world.is_video_running, world.has_begun]);
    set(at(IS_LOADED), 0, has_data);
    set(at(made.app), 0x24, world(|world| world.is_leaving));
    set(get(at(made.videos), 0x18), 0x30, if is_running { 2_u32 } else { 0 });
    set(at(made.utility), 0xe4, has_begun);
    set(at(made.audio), 0x210, world(|world| world.volume));
}

/// Writes down what the game left in its variables for others: the save to load, and that it goes to the main menu.
fn say_what_is_left() {
    const LOADS: u32 = 0x40;
    let made = made_up();
    let saves = at(made.saves);
    let flags: u32 = get(saves, 0x40);
    if flags & LOADS != 0 {
        set(saves, 0x40, flags & !LOADS);
        say(format!("load {}", save_at(get(saves, 0x48)).file));
    }
    let app = at(made.app);
    if get::<[u8; 2]>(app, 0x25) != [0; 2] {
        set(app, 0x25, [0_u8; 2]);
        if IS_MAIN.get() {
            say("start again");
            change_world(|world| world.is_leaving = true);
            sync();
        } else {
            say("request Quit");
        }
    }
}

#[expect(clippy::too_many_lines, reason = "it is a list of functions")]
fn stand_ins(game: &mut Game) -> Replaced {
    let nothing = instead::nothing as *const c_void;
    let yes = instead::yes as *const c_void;
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_4211_4c40, instead::exists as *const c_void),
                // Messages, keys, and the HUD.
                (0x1_4204_cb90, instead::send_plain as *const c_void),
                (0x1_40b8_0ae0, instead::send_data as *const c_void),
                (0x1_40ae_1f10, instead::show_hud as *const c_void),
                (0x1_41b2_85a0, instead::add_keys as *const c_void),
                (0x1_41b2_8690, instead::remove_keys as *const c_void),
                (0x1_40ae_1ff0, instead::push_mode as *const c_void),
                (0x1_40ae_2030, instead::pop_mode as *const c_void),
                (0x1_4204_2160, nothing),
                (0x1_41b2_bf40, instead::uses_gamepad as *const c_void),
                (0x1_41b2_bf70, instead::uses_gamepad as *const c_void),
                // Sounds, and what is behind the menu.
                (0x1_412b_e320, instead::play as *const c_void),
                (0x1_412b_e490, instead::play_file as *const c_void),
                (0x1_409e_5b20, instead::show_background as *const c_void),
                (0x1_409e_5ba0, instead::hide_background as *const c_void),
                (0x1_41b2_5df0, nothing),
                (0x1_41b2_5e20, nothing),
                (0x1_4128_b7e0, nothing),
                (0x1_412c_0b80, nothing),
                (0x1_4125_8a20, nothing),
                (0x1_4124_a850, nothing),
                (0x1_40b8_1bc0, instead::freeze_time as *const c_void),
                (0x1_412b_5640, instead::first_help as *const c_void),
                // Saves.
                (0x1_40ce_e3d0, instead::can_save as *const c_void),
                (0x1_40ce_e590, instead::can_load as *const c_void),
                (0x1_40ce_f290, instead::has_saves as *const c_void),
                (0x1_40ce_eb90, instead::list_saves as *const c_void),
                (0x1_40ce_f340, instead::forget_saves as *const c_void),
                (0x1_40cf_1ae0, instead::show_character as *const c_void),
                (0x1_40cf_18c0, instead::list_characters as *const c_void),
                (0x1_40cf_3860, instead::character_of as *const c_void),
                (0x1_40cd_a9c0, instead::delete_save as *const c_void),
                (0x1_40cd_a8d0, instead::save_over as *const c_void),
                (0x1_40ce_d1d0, instead::save_new as *const c_void),
                (0x1_40cf_1220, instead::task as *const c_void),
                (0x1_40cf_1390, instead::list_saves_later as *const c_void),
                (0x1_40cd_ad80, nothing),
                (0x1_40cd_aa90, nothing),
                (0x1_40cd_ad50, instead::is_corrupt as *const c_void),
                (0x1_40cd_ad40, instead::is_modded as *const c_void),
                (0x1_40cd_ad20, instead::is_quick as *const c_void),
                (0x1_40cd_ad10, instead::is_exit as *const c_void),
                (0x1_40cd_aa30, instead::level as *const c_void),
                (0x1_40cd_aa00, instead::player_name as *const c_void),
                (0x1_40cd_aa60, instead::play_time as *const c_void),
                (0x1_40cd_ab70, instead::picture_height as *const c_void),
                (0x1_4211_4450, nothing),
                (0x1_41c9_7840, nothing),
                // Questions, difficulty and settings.
                (0x1_412a_d190, instead::ask as *const c_void),
                (0x1_4011_7d00, instead::has_mods as *const c_void),
                (0x1_40eb_06b0, instead::difficulty as *const c_void),
                (0x1_40eb_06e0, instead::set_difficulty as *const c_void),
                (0x1_4010_a0a0, nothing),
                (0x1_41c9_1e10, nothing),
                (0x1_41b2_6490, nothing),
                (0x1_40ae_2730, nothing),
                (0x1_400f_ecc0, nothing),
                (0x1_427d_2240, nothing),
                (0x1_4019_1d60, nothing),
                (0x1_41b2_7e60, instead::save_keys as *const c_void),
                (0x1_4204_3f00, nothing),
                (0x1_40a8_c400, nothing),
                (0x1_40bc_08f0, nothing),
                (0x1_40bb_f990, instead::reset_keys as *const c_void),
                (0x1_40bb_f890, nothing),
                (0x1_40b6_0360, nothing),
                (0x1_40a5_6d50, nothing),
                (0x1_40bb_f320, instead::recolor as *const c_void),
                (0x1_41ac_9a70, instead::audio as *const c_void),
                (0x1_41ac_cff0, instead::set_volume as *const c_void),
                (0x1_40c8_ec40, instead::some_category as *const c_void),
                (0x1_4015_2c90, instead::form as *const c_void),
                (0x1_41ae_e0e0, nothing),
                (0x1_41ae_e320, instead::set_category_volume as *const c_void),
                // Help.
                (0x1_4006_b2a0, instead::defaults as *const c_void),
                (0x1_404b_0940, instead::topic as *const c_void),
                (0x1_404b_59f0, instead::topic_text as *const c_void),
                // Survival, light, and how the player leaves.
                (0x1_401e_1440, instead::statistic as *const c_void),
                (0x1_401e_11e0, instead::set_statistic as *const c_void),
                (0x1_402f_7b50, instead::no_object as *const c_void),
                (0x1_409c_c980, nothing),
                (0x1_40eb_93f0, yes),
                (0x1_40eb_9410, instead::light as *const c_void),
                (0x1_412b_96c0, instead::fade as *const c_void),
                (0x1_4021_7d30, instead::close_workshop as *const c_void),
                (0x1_40d3_cbd0, nothing),
                // The main menu: Steam, the service, videos and music.
                (0x1_4148_13f0, instead::utility as *const c_void),
                (0x1_4292_c720, instead::choose_user as *const c_void),
                (0x1_4292_c6d0, yes),
                (0x1_4292_c6e0, instead::user_name as *const c_void),
                (0x1_4292_c6f0, nothing),
                (0x1_4292_c700, nothing),
                (0x1_4292_c7b0, nothing),
                (0x1_4292_c760, nothing),
                (0x1_4292_c770, instead::add_on_is_there as *const c_void),
                (0x1_4292_c780, nothing),
                (0x1_4011_5390, instead::is_loaded as *const c_void),
                (0x1_41b2_bfd0, nothing),
                (0x1_4257_6700, nothing),
                (0x1_4257_6830, nothing),
                (0x1_41b9_3740, instead::open_credits as *const c_void),
                (0x1_41b9_3a00, nothing),
                (0x1_4257_2260, nothing),
                (0x1_4257_4ff0, nothing),
                (0x1_4257_6c10, nothing),
                (0x1_4257_6c90, nothing),
                (0x1_4248_3730, instead::video as *const c_void),
                (0x1_4248_3f20, instead::play_video as *const c_void),
                (0x1_4248_4900, instead::stop_video as *const c_void),
                (0x1_4248_41c0, nothing),
                (0x1_41ac_81f0, instead::music_plays as *const c_void),
                (0x1_412a_6ce0, instead::play_music as *const c_void),
                (0x1_41ac_8a60, instead::stop_music as *const c_void),
                (0x1_41ac_8310, nothing),
                (0x1_41ae_e0f0, instead::resume_sounds as *const c_void),
                (0x1_4082_fc20, instead::some_category as *const c_void),
                (0x1_40d0_cdc0, nothing),
                (0x1_41c9_63b0, yes),
                (0x1_405d_12a0, nothing),
                (0x1_405d_3ad0, nothing),
                (0x1_40d3_b7d0, nothing),
                (0x1_40d3_c330, instead::has_data as *const c_void),
                (0x1_40d3_c220, instead::prepare_world as *const c_void),
                (0x1_405d_70c0, instead::begin_quest as *const c_void),
                (0x1_40cf_1b10, nothing),
                (0x1_40d3_b5c0, instead::quit as *const c_void),
            ],
        )
    }
}

/// The names of the functions of the menu that is prepared.
pub fn function_names() -> Vec<String> {
    NAMES.with_borrow(|names| names.values().cloned().collect())
}

/// The names of the functions of a menu, by their numbers. This comes before Scaleform is started.
fn read_names(game: &mut Game, kind: Kind) {
    NAMES.take();
    // SAFETY: the signatures of `SWFToCodeFunctionHandler::MapCodeMethodToASFunction`, and of the function of the menu, which
    // only passes itself on.
    unsafe {
        game.with_replaced(0x1_4211_0390, instead::note_name as *const c_void, |_| {
            original::<unsafe extern "win64" fn(usize)>(kind.names)(0);
        });
    }
}

/// Everything around a menu of the game. It is as before when this goes.
pub struct Prepared {
    globals: Globals,
    _replaced: Replaced,
}

/// Prepares the game for a menu of this kind.
pub fn prepare(game: &mut Game, kind: Kind) -> Prepared {
    read_names(game, kind);
    IS_MAIN.set(kind.is_main);
    IS_FROZEN.set(false);
    QUEUE.take();
    CALLBACKS.take();
    NOW.set(1_000_000);
    let replaced = stand_ins(game);
    let mut globals = Globals::new(Given::default());
    let made = made_up();

    let player_table = memory(0xa00);
    set(player_table, 0x960, instead::refresh_armor as *const c_void);
    set(globals.player, 0, player_table);

    let shader_table = memory(0x80);
    set(shader_table, 0x40, instead::nothing as *const c_void);
    let (image_space, shaders, shader) = (memory(0x200), memory(0x400), memory(0x40));
    set(image_space, 0x18, shaders);
    set(shaders, 0x220, shader);
    set(shader, 0, shader_table);

    let file_table = memory(0x80);
    set(file_table, 0x28, instead::yes as *const c_void);
    set(file_table, 0x30, instead::save_settings as *const c_void);
    set(file_table, 0x40, instead::nothing as *const c_void);
    let preferences = memory(0x400);
    set(preferences, 0, file_table);

    let saves = at(made.saves);
    for offset in (0..0x200).step_by(8) {
        set(saves, offset, 0_usize);
    }
    set(saves, 0xd8, u64::from(world(|world| world.played)));

    let screen = u64::from(SCREEN.size[0]) | u64::from(SCREEN.size[1]) << 32;
    for (address, value) in [
        (global::MESSAGES, made.any),
        (global::QUESTIONS, made.any),
        (global::SAVES, made.saves),
        (global::SAVE_LIST, memory(0x100) as usize),
        (global::CONTROLS, made.any),
        (global::DEVICES, memory(0x400) as usize),
        (global::BACKGROUND, made.any),
        (global::FORMS, memory(0x1000) as usize),
        (global::IMAGE_SPACE, image_space as usize),
        (global::PREFERENCES, preferences as usize),
        (global::UI, memory(0x400) as usize),
        (global::APP, made.app),
        (global::VIDEOS, made.videos),
        (global::SCREEN_MODEL, memory(0x100) as usize),
        (global::SERVICE, memory(0x400) as usize),
        (global::CLOCK, instead::clock as *const () as usize),
        (global::SCAN, instead::scan as *const () as usize),
        (global::NUMBER, instead::number as *const () as usize),
    ] {
        globals.set_global(address, value as u64);
    }
    globals.set_global(global::SHAPE_OF_SCREEN, screen);
    CALL.set(get(at(kind.table), 8));
    globals.set_global(kind.table + 8, instead::call as *const () as u64);
    set(at(global::IS_AGREED), 0, false);
    set_categories();
    set_colors();
    sync();
    Prepared { globals, _replaced: replaced }
}

/// The game's menu, while it is open.
pub struct Theirs {
    menu: Address,
    kind: Kind,
    is_open: bool,
    /// Whether it is in memory. A menu that closed stays there until the end of the frame, and still gets messages.
    is_loaded: bool,
}

/// The message that closes a menu.
const HIDE: u32 = 3;

/// Where a menu has its functions, with their places in the table.
mod method {
    pub const DESTROY: usize = 0;
    pub const RECEIVE: usize = 0x18;
    pub const ADVANCE: usize = 0x20;
    pub const WANTS: usize = 8;
    pub const HANDLE: usize = 0x40;
}

impl Theirs {
    /// Makes the menu and shows it. `is_first` is for the main menu at the start of the program.
    pub fn open(_setting: &Prepared, kind: Kind, is_first: bool) -> Self {
        set(at(global::IS_FIRST), 0, [is_first; 2]);
        let menu = memory(0x600);
        call!(kind.constructor, (Address, Address) -> Address, menu, memory(0x40));
        let mut theirs = Self { menu, kind, is_open: true, is_loaded: true };
        theirs.receive(1, 0);
        theirs.process();
        theirs
    }

    fn method(&self, part: usize, place: usize) -> usize {
        get(get(self.menu, part), place)
    }

    /// Gives the menu a message.
    fn receive(&mut self, kind: u32, data: usize) -> u32 {
        extern "win64" fn data_of(message: Address) -> usize {
            get(message, 0x18)
        }
        let functions = [data_of as *const () as usize; 4];
        let message = [functions.as_ptr() as usize, 0, kind as usize, data];
        let message = message.as_ptr().cast_mut().cast::<c_void>();
        call!(self.method(0, method::RECEIVE), (Address, Address) -> u32, self.menu, message)
    }

    /// Hands out the messages that were sent, until there are no more.
    pub fn process(&mut self) {
        const MOST_ROUNDS: usize = 16;
        for _ in 0..MOST_ROUNDS {
            say_what_is_left();
            let sent = QUEUE.take();
            if sent.is_empty() {
                return;
            }
            for Sent { menu, kind, data } in sent {
                if menu == self.kind.name && self.is_loaded {
                    self.receive(kind, data);
                    self.is_open &= kind != HIDE;
                }
            }
        }
    }

    /// Whether it lets itself be drawn.
    pub fn is_shown(&self) -> bool {
        get(self.menu, 0x61)
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Sends the menu a message with a name and a truth value, as the game has them.
    pub fn tell(&mut self, kind: u32, what: &str, is_so: bool) {
        let data = memory(0x40);
        set(data, 0x20, name(what));
        set(data, 0x28, is_so);
        self.receive(kind, data as usize);
        self.process();
    }

    /// Somebody else closes the menu.
    pub fn hide(&mut self) {
        QUEUE.with_borrow_mut(|queue| queue.push(Sent { menu: self.kind.name.into(), kind: HIDE, data: 0 }));
        self.process();
    }

    /// The key for the menu is pressed while it is open.
    pub fn toggle(&mut self) {
        const TOGGLED: usize = 0x1_45a6_7dc8;
        let data = memory(0x40);
        set(data, 0x20, get::<usize>(at(TOGGLED), 0));
        self.receive(6, data as usize);
        self.process();
    }

    /// Frees the menu if it has closed, which comes at the end of a frame.
    pub fn let_go(&mut self) {
        const ONLY_DESTROY: u32 = 0;
        if self.is_loaded && !self.is_open {
            self.is_loaded = false;
            // The game frees the movie first and then gives back an object of it. Nothing may take that memory in between.
            let _movie = Running::of_game(get(self.menu, 0x40));
            call!(self.method(0, method::DESTROY), (Address, u32), self.menu, ONLY_DESTROY);
            say_what_is_left();
        }
    }

    /// Lets so many seconds pass.
    pub fn advance(&mut self, seconds: f32) {
        if self.is_open {
            call!(self.method(0, method::ADVANCE), (Address, f32, u64), self.menu, seconds, NOW.get());
            say_what_is_left();
        }
    }

    pub fn input(&mut self, input: Input) {
        if self.takes_input() {
            let movie = get(self.menu, 0x40);
            ours::hand_input(movie, input);
        }
        self.process();
    }

    /// Lets somebody do something in the movie itself.
    pub fn hand(&mut self, hand: &Hand) {
        if self.takes_input() {
            self.with_movie(|movie| hand.act(movie, &mut Nobody));
        }
        self.process();
    }

    /// Asks the menu as the game does it: it only hands on an event if it wants any.
    fn takes_input(&self) -> bool {
        let ignores = self.with_movie(|movie| {
            let root = f4_ui::Movie::variable(movie, f4_ui::menus::pause::ROOT);
            let root = root.object().expect("the movie has the menu").clone();
            f4_ui::Movie::member(movie, &root, "shouldIgnoreInput") == Value::Bool(true)
        });
        let is_first_picture = self.kind.is_main && !world(|world| world.has_begun);
        !ignores && !is_first_picture
    }

    /// Gives the menu something that the player does.
    pub fn act(&mut self, action: &str, value: f32, held: f32) {
        extern "win64" fn user_event(event: Address) -> Address {
            // SAFETY: the event below is larger than this.
            unsafe { event.byte_add(0x28) }
        }
        let event = memory(0x80);
        let functions = memory(0x40);
        for place in 0..8 {
            set(functions, place * 8, user_event as *const c_void);
        }
        set(event, 0, functions);
        set(event, 0x28, name(action));
        set(event, 0x38, value);
        set(event, 0x3c, held);
        // SAFETY: the part of the menu that gets events.
        let listener = unsafe { self.menu.byte_add(0x10) };
        if call!(self.method(0x10, method::WANTS), (Address, Address) -> bool, listener, event) {
            call!(self.method(0x10, method::HANDLE), (Address, Address), listener, event);
        }
    }

    /// The player answers the question that came last, if there is one.
    pub fn answer(&mut self, button: u32) {
        let callback = CALLBACKS.with_borrow_mut(Vec::pop);
        if let Some(callback) = callback.filter(|callback| *callback != 0) {
            let run: usize = get(get(at(callback), 0), 8);
            call!(run, (usize, u8), callback, button as u8);
        }
        self.process();
    }

    pub fn with_movie<R>(&self, look: impl FnOnce(&mut Running) -> R) -> R {
        look(&mut Running::of_game(get(self.menu, 0x40)))
    }

    /// What the menu gives to the renderer.
    pub fn areas(&self) -> Areas {
        areas::of_game(self.menu)
    }

    /// The depth, and the bits for its features.
    pub fn behavior(&self) -> (u8, u32) {
        (get(self.menu, 0x64), get(self.menu, 0x58))
    }
}

impl Prepared {
    /// Somebody else changed a setting of the game.
    pub fn refresh(&self) {
        let _ = &self.globals;
        set_colors();
    }
}
