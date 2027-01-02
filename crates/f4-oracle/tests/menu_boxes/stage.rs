//! Where the game's code ends in these tests: what it asks, and what it does to the rest of the game.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString, c_char, c_void},
};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use f4_ui::{
    movie::screen::Screen,
    names::{GameMenu, Named as _},
    objects::color::GameColors,
};
use f4_world::MessageKind;

use super::player::Replaced;

/// The address of an object of the game.
pub type Address = usize;

/// Calls the game's function at an address.
///
/// The signature has to be right, and so have the arguments.
macro_rules! call {
    ($address:expr, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),* $(,)?) => {
        // SAFETY: the signatures in these files are those of the decompilation, and were compared with the machine code.
        // Objects are alive, as the tests never free them.
        unsafe {
            $crate::player::original::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*)
        }
    };
}
pub(crate) use call;

/// Reads a field of an object of the game.
pub fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: the tests name fields of objects that are there.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Changes a field of an object of the game.
pub fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: as for `read`, and only the game's code uses these objects.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// An object full of zeros, which is never freed.
pub fn zeros(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// Text that ends with a zero byte, or nothing for no address.
pub fn text_at(address: Address) -> String {
    if address == 0 {
        return String::new();
    }
    // SAFETY: what the game gives as text is one.
    unsafe { CStr::from_ptr(address as *const c_char) }.to_string_lossy().into()
}

/// A text for the game, which is never freed.
pub fn text(text: &str) -> Address {
    CString::new(text).expect("no zero bytes").into_raw().expose_provenance()
}

/// The place of a `BSFixedString`, which is never freed.
pub fn name(content: &str) -> Address {
    let place = zeros(8);
    call!(0x1_41b4_1d40, fn(Address, Address) -> Address, place, text(content));
    place
}

/// The text of the `BSFixedString` at a place.
pub fn name_at(place: Address) -> String {
    text_at(call!(0x1_41b4_1fe0, fn(Address) -> Address, place))
}

/// What both sides are told when they ask.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The menus that are open.
    pub open: Vec<String>,
    /// Menus with a message that opens them.
    pub opening: Vec<String>,
    pub uses_gamepad: bool,
    pub can_rest: bool,
    pub hours_left: u32,
    pub now: String,
    /// Whether videos can be shown, and whether one is.
    pub has_videos: bool,
    pub is_video_running: bool,
    /// What a vertibird says when it is to land.
    pub lands: Option<bool>,
}

thread_local! {
    /// What belongs to the last message that had something.
    static SENT: Cell<Address> = const { Cell::new(0) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static FACTS: RefCell<Facts> = RefCell::default();
    /// What the game wants for the menu that is open.
    static PAUSES: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Writes something down.
pub fn say(what: impl Into<String>) {
    LOG.with_borrow_mut(|log| log.push(what.into()));
}

/// Takes what was written down.
pub fn heard() -> Vec<String> {
    LOG.take()
}

/// Whether the menu that is open is to pause the game from now on, or not, if the game wanted to change that.
pub fn take_pausing() -> Option<bool> {
    PAUSES.take()
}

/// Looks at the facts.
pub fn facts<R>(look: impl FnOnce(&Facts) -> R) -> R {
    FACTS.with_borrow(look)
}

/// Changes the facts.
pub fn change(change: impl FnOnce(&mut Facts)) {
    FACTS.with_borrow_mut(change);
}

/// Forgets the facts, and what was written down.
pub fn begin_anew() {
    heard();
    change(|facts| *facts = Facts::default());
}

pub fn is_open(menu: &str) -> bool {
    facts(|facts| facts.open.iter().any(|open| open.eq_ignore_ascii_case(menu)))
}

/// One of all menus.
pub fn any_menu(random: &mut Random) -> &'static str {
    GameMenu::ALL[random.below(GameMenu::ALL.len() as u32) as usize].text()
}

/// The game's numbers for kinds of messages.
pub fn number_of(kind: MessageKind) -> u32 {
    match kind {
        MessageKind::Update => 0,
        MessageKind::Show => 1,
        MessageKind::ShowAgain => 2,
        MessageKind::Hide => 3,
        MessageKind::ForceHide => 4,
        MessageKind::InventoryUpdate => 7,
        MessageKind::InputDeviceChanged => 11,
        MessageKind::Custom => 99,
    }
}

/// Stand-ins for functions of the game.
mod instead {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }
    /// Constructors of what listens give the object back.
    pub extern "win64" fn same(object: Address) -> Address {
        object
    }
    /// `UI::GetMenuOpen`
    pub extern "win64" fn is_open(_: Address, menu: Address) -> bool {
        super::is_open(&name_at(menu))
    }
    fn names(list: Address) -> Vec<String> {
        let (items, count) = (read::<Address>(list, 0), read::<u32>(list, 0x10));
        (0..count as usize).map(|index| name_at(items + index * 8)).collect()
    }
    pub extern "win64" fn is_any_open(_: Address, menus: Address) -> bool {
        names(menus).iter().any(|menu| super::is_open(menu))
    }
    /// `UIMessageQueue::HasMessage` for a list of menus.
    pub extern "win64" fn opens_any(_: Address, menus: Address, kind: u32) -> bool {
        assert_eq!(kind, number_of(MessageKind::Show));
        let menus = names(menus);
        facts(|facts| facts.opening.iter().any(|opening| menus.contains(opening)))
    }
    pub extern "win64" fn send(_: Address, menu: Address, kind: u32) {
        say(format!("{} {kind}", name_at(menu)));
    }
    /// `UIMessageQueue::AddMessage` for a message with more, which is taken from who sends it.
    pub extern "win64" fn send_data(_: Address, menu: Address, kind: u32, data: Address) {
        say(format!("{} {kind}", name_at(menu)));
        SENT.set(read(data, 0));
        write(data, 0, 0_usize);
    }
    pub extern "win64" fn push_mode(mode: Address) {
        say(format!("mode {} true", name_at(mode)));
    }
    pub extern "win64" fn pop_mode(mode: Address) {
        say(format!("mode {} false", name_at(mode)));
    }
    pub extern "win64" fn set_mode(mode: Address, is_on: bool) {
        say(format!("mode {} {is_on}", name_at(mode)));
    }
    pub extern "win64" fn refresh_meters() {
        say("meters");
    }
    pub extern "win64" fn play(sound: Address) {
        say(format!("sound {}", text_at(sound)));
    }
    pub extern "win64" fn play_early(sound: Address, quieter: u32) {
        assert_eq!(quieter, 1000);
        let is_focus = text_at(sound).ends_with("UI_General_Focus.wav");
        say(if is_focus { "early Focus" } else { "early Accept" });
    }
    pub extern "win64" fn uses_gamepad() -> bool {
        facts(|facts| facts.uses_gamepad)
    }
    /// `UI::UpdateMenuMode`, which changes the flag of a menu that is open already.
    pub extern "win64" fn set_pausing(_: Address, _: Address, is_pausing: bool) {
        PAUSES.set(Some(is_pausing));
    }
    pub extern "win64" fn set_keys(_: Address, context: u32, is_on: bool) {
        say(format!("keys {context} {is_on}"));
    }
    pub extern "win64" fn push_keys(_: Address, context: u32) {
        say(format!("push {context}"));
    }
    /// The loading screen takes contexts away until there is none.
    pub extern "win64" fn pop_keys(_: Address, context: u32) -> bool {
        say(format!("pop {context}"));
        false
    }
    /// `BSScaleformFileOpener::ExistsIn`: the first place where the game looks for a movie.
    pub extern "win64" fn exists(path: Address) -> bool {
        let path = text_at(path);
        path.starts_with("Interface/") && path.ends_with(".swf")
    }
    /// `UIUtils::GetButtonHTMLFromUserEvent`
    pub extern "win64" fn button(action: Address, result: Address) -> bool {
        let html = text(&format!("[{}]", text_at(call!(0x1_41b4_2900, fn(Address) -> Address, action))));
        call!(0x1_4004_4040, fn(Address, Address, usize) -> bool, result, html, 0)
    }
}
pub use instead::{nothing, same, send_data};

/// What belongs to the last message that the game sent through [`send_data`].
pub fn sent() -> Address {
    SENT.get()
}

/// What stands in the place of a function of the game.
pub type Replacement = (usize, *const c_void);

/// What all menus share.
const SHARED: [Replacement; 32] = [
    (0x1_4211_4c40, instead::exists as *const c_void),
    // `IMenu::RefreshPlatform` asks the devices for input. There are none here.
    (0x1_4210_ef40, nothing as *const c_void),
    (0x1_4204_2160, instead::is_open as *const c_void),
    (0x1_4204_2250, instead::is_any_open as *const c_void),
    (0x1_4204_cd20, instead::opens_any as *const c_void),
    (0x1_4204_cb90, instead::send as *const c_void),
    (0x1_4204_40d0, instead::set_pausing as *const c_void),
    (0x1_40ae_1ff0, instead::push_mode as *const c_void),
    (0x1_40ae_2030, instead::pop_mode as *const c_void),
    (0x1_40ae_2070, instead::set_mode as *const c_void),
    (0x1_40ae_2a20, instead::refresh_meters as *const c_void),
    (0x1_412b_e320, instead::play as *const c_void),
    (0x1_412b_e490, instead::play_early as *const c_void),
    (0x1_412b_ea10, instead::button as *const c_void),
    (0x1_41b2_bf40, instead::uses_gamepad as *const c_void),
    (0x1_41b2_87b0, instead::set_keys as *const c_void),
    (0x1_41b2_85a0, instead::push_keys as *const c_void),
    (0x1_41b2_8690, instead::pop_keys as *const c_void),
    // Listening to events, and no more.
    (0x1_40aa_5400, nothing as *const c_void),
    (0x1_40aa_6be0, nothing as *const c_void),
    (0x1_405d_12a0, nothing as *const c_void),
    (0x1_405d_3ad0, nothing as *const c_void),
    (0x1_40b0_91f0, nothing as *const c_void),
    (0x1_40b0_7140, same as *const c_void),
    (0x1_412a_9780, nothing as *const c_void),
    (0x1_412b_2710, nothing as *const c_void),
    (0x1_412b_2ad0, nothing as *const c_void),
    (0x1_4126_e260, same as *const c_void),
    (0x1_40ba_20c0, nothing as *const c_void),
    (0x1_40ba_2900, nothing as *const c_void),
    (0x1_40ba_2b10, nothing as *const c_void),
    // The mouse that Scaleform draws.
    (0x1_4211_3cd0, nothing as *const c_void),
];

/// Where the game has the addresses of things that there is one of.
pub mod global {
    pub const MENUS: usize = 0x1_458d_0898;
    pub const MESSAGES: usize = 0x1_458d_0ac8;
    pub const QUESTIONS: usize = 0x1_458d_0ae8;
    pub const LAYERS: usize = 0x1_458d_0780;
    pub const TES: usize = 0x1_45aa_4288;
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const PIPBOY: usize = 0x1_459d_9dd0;
    pub const FLAT_SCREEN: usize = 0x1_45a6_00f0;
    pub const DEVICES: usize = 0x1_45a5_f668;
    pub const CONTROLS: usize = 0x1_459d_a210;
    /// `PlayerControls`
    pub const PLAYER_CONTROLS: usize = 0x1_459d_a218;
    /// Whether the loading screen is open.
    pub const IS_LOADING: usize = 0x1_458d_08b3;
    /// The time of a frame in the game, and that of a clock.
    pub const SECONDS: usize = 0x1_45b5_b6d0;
    pub const REAL_SECONDS: usize = 0x1_45b5_b6d4;
    /// Width and height of the back buffer, whether there are black bars, and the edges between them.
    pub const SIZE: usize = 0x1_4654_1f68;
    pub const HAS_BARS: usize = 0x1_4654_1f91;
    pub const EDGES: usize = 0x1_438c_5100;
}

pub const SCREEN: Screen = Screen { size: [1280, 720], drawn: [1.0; 2], letterbox: None };

/// Starts Scaleform with the game's menus in front of a made-up game.
pub fn with_menus(more: &[Replacement], action: impl FnOnce()) {
    let mut game = game();
    // SAFETY: the signatures of the functions, without arguments that are not looked at.
    let _shared = unsafe { Replaced::new(&mut game, SHARED) };
    let _more: Vec<_> = more
        .iter()
        // SAFETY: as above, and the tests vouch for theirs.
        .map(|replacement| unsafe { Replaced::new(&mut game, [*replacement]) })
        .collect();
    with_globals(&mut game, |game| {
        game.with_scaleform(Files::open(&["Fallout4 - Interface.ba2"]), |_| {
            // `InitSDM` for the singleton `BSTGlobalEvent`, which makes it if it is not there.
            call!(0x1_41b1_b4f0, fn(),);
            call!(0x1_420f_1f40, fn(*const [[f32; 3]; 8]), &COLORS);
            action();
        });
    });
}

/// The game's list: HUD, chosen, power armor, both warnings, and the backgrounds of the second, third and first.
const COLORS: [[f32; 3]; 8] = [
    [0.1, 0.9, 0.3],
    [0.8, 0.7, 0.1],
    [0.3, 0.3, 0.9],
    [1.0, 0.1, 0.1],
    [0.9, 0.2, 0.3],
    [0.2, 0.3, 0.2],
    [0.1, 0.1, 0.4],
    [0.3, 0.2, 0.1],
];

/// The same for us.
pub fn colors() -> GameColors {
    let [hud, chosen, power_armor, warning, other_warning, chosen_background, power_armor_background, hud_background] =
        COLORS;
    GameColors {
        hud,
        chosen,
        power_armor,
        warning,
        other_warning,
        hud_background,
        chosen_background,
        power_armor_background,
    }
}

/// Gives the game things that there is one of, and takes them away again.
fn with_globals(game: &mut Game, action: impl FnOnce(&mut Game)) {
    use global::*;
    const ALL: [usize; 11] =
        [MENUS, MESSAGES, QUESTIONS, LAYERS, TES, PLAYER, PIPBOY, FLAT_SCREEN, DEVICES, CONTROLS, PLAYER_CONTROLS];
    let before = ALL.map(|place| read::<Address>(place, 0));
    for place in ALL {
        write(place, 0, zeros(0x2000));
    }
    let screen: ([u32; 2], bool, [f32; 2]) = (read(SIZE, 0), read(HAS_BARS, 0), read(EDGES, 0));
    write(SIZE, 0, SCREEN.size);
    write(HAS_BARS, 0, false);
    write(EDGES, 0, [1.0_f32, 0.0]);
    action(game);
    write(SIZE, 0, screen.0);
    write(HAS_BARS, 0, screen.1);
    write(EDGES, 0, screen.2);
    for (place, before) in ALL.into_iter().zip(before) {
        write(place, 0, before);
    }
}

/// A thing that there is one of.
pub fn the(place: usize) -> Address {
    read(place, 0)
}
