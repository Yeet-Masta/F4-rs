//! Where the game's code ends in these tests: what it asks there, and what it wants of the rest of the game.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_oracle::{game::game, scaleform::Files};
use f4_ui::objects::color::GameColors;
use proptest::{prelude::*, test_runner::TestRunner};

use super::player::Replaced;

/// The address of an object of the game.
pub type Address = usize;

/// Calls the game's function at an address.
///
/// It is `unsafe` in the same way as what it calls: the signature has to be right, and so have the arguments.
macro_rules! call {
    ($address:expr, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),* $(,)?) => {
        // SAFETY: the signatures in these files are those of the decompilation, and were compared with the machine code.
        // Objects are alive: the tests hold what they give to the game.
        unsafe {
            $crate::player::original::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*)
        }
    };
}
pub(super) use call;

/// Memory for an object of the game, which is never freed, as others refer to it.
pub fn memory(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// Writes a value into an object of the game, or into one of its variables.
pub fn set<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects here come from `memory` or from the game, and the tests know what they have.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads a value from an object of the game, or one of its variables.
pub fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `set`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// An object that only has a table of functions, which do nothing but for these. It is never freed.
pub fn object_with(functions: &[(usize, *const c_void)]) -> Address {
    const SIZE: usize = 0x1000;
    let (object, table) = (memory(SIZE), memory(SIZE));
    for place in (0..SIZE).step_by(8) {
        set(table, place, nothing as *const c_void);
    }
    for (place, function) in functions {
        set(table, *place, *function);
    }
    set(object, 0, table);
    object
}

/// A `BSFixedString` with this text. The spelling that came first counts.
pub fn name(text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut made = 0_usize;
    call!(0x1_41b4_1d40, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// The text of the `BSFixedString` at an address.
pub fn name_at(address: Address) -> String {
    text_at(call!(0x1_41b4_1fe0, (Address) -> *const c_char, address))
}

/// A text of the game, or an empty one.
pub fn text_at(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: texts of the game end with a zero.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

/// Tests of which one failed can leave a lock that is poisoned, but what is in it is written anew.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the rest of the game answers, which is the same for both sides.
#[derive(Clone, Debug, Default)]
pub struct World {
    /// The menus that are open.
    pub open: Vec<String>,
    pub uses_gamepad: bool,
}

pub static WORLD: Mutex<World> = Mutex::new(World { open: Vec::new(), uses_gamepad: false });
/// What one side wanted.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Where movies come from.
static FILES: Mutex<Option<Arc<Files>>> = Mutex::new(None);

/// Writes something down.
pub fn say(what: impl Into<String>) {
    lock(&LOG).push(what.into());
}

/// Takes what was written down.
pub fn heard() -> Vec<String> {
    std::mem::take(&mut lock(&LOG))
}

/// Whether there is a movie at a path.
pub fn is_movie(path: &str) -> bool {
    lock(&FILES).as_ref().is_some_and(|files| files.read(path).is_some())
}

/// Stand-ins for functions of the game.
pub mod instead {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    /// For what only has to be there.
    pub extern "win64" fn something() -> Address {
        static THING: OnceLock<Address> = OnceLock::new();
        *THING.get_or_init(|| memory(0x1000))
    }

    /// `BSScaleformFileOpener::ExistsIn`
    pub extern "win64" fn exists(path: *const c_char) -> bool {
        is_movie(&text_at(path))
    }

    /// What kind a message is, by its number.
    fn kind(number: u32) -> &'static str {
        match number {
            1 => "Show",
            3 => "Hide",
            // Terminals have a kind of their own.
            6 | 12 => "Custom",
            _ => panic!("a message of the kind {number}"),
        }
    }

    /// `UIMessageQueue::AddMessage`
    pub extern "win64" fn send(_: Address, menu: Address, number: u32) {
        say(format!("{} {} None", name_at(menu), kind(number)));
    }

    /// `BSUIMessageData::SendUIStringMessage`
    pub extern "win64" fn send_text(menu: Address, number: u32, text: Address) {
        say(format!("{} {} Text({:?})", name_at(menu), kind(number), name_at(text)));
    }

    /// `BSUIMessageData::SendUIStringFloatMessage`
    pub extern "win64" fn send_number(menu: Address, number: u32, text: Address, value: f32) {
        say(format!("{} {} Named({:?}, Number({value:?}))", name_at(menu), kind(number), name_at(text)));
    }

    /// `BSUIMessageData::SendUIBoolMessage`
    pub extern "win64" fn send_bool(menu: Address, number: u32, truth: bool) {
        say(format!("{} {} Bool({truth})", name_at(menu), kind(number)));
    }

    /// `UIUtils::PlayMenuSound`
    pub extern "win64" fn play(sound: *const c_char) {
        say(format!("sound {}", text_at(sound)));
    }

    /// `SendHUDMessage::PushHudMode`
    pub extern "win64" fn begin_mode(mode: Address) {
        say(format!("mode {} true", name_at(mode)));
    }

    /// `SendHUDMessage::PopHudMode`
    pub extern "win64" fn end_mode(mode: Address) {
        say(format!("mode {} false", name_at(mode)));
    }

    /// `UI::GetMenuOpen`
    pub extern "win64" fn is_open(_: Address, menu: Address) -> bool {
        let menu = name_at(menu);
        lock(&WORLD).open.contains(&menu)
    }

    /// `BSInputDeviceManager::QUsingGamepad`
    pub extern "win64" fn uses_gamepad() -> bool {
        lock(&WORLD).uses_gamepad
    }
}
use instead::nothing;

/// What menus tell their movies, as far as one does not see it in them.
pub mod told {
    use super::*;

    /// `ObjectInterface::Invoke`, which also the tests call for our menus.
    const INVOKE: usize = 0x1_420b_1d20;
    /// The functions of movies that are written down.
    const NAMES: [&str; 3] = ["SetButtonVisibility", "OnLeftStickInput", "OnRightStickInput"];
    /// How long a jump to another function is.
    type Start = [u8; 12];
    /// How the function begins without a stand-in.
    static START: Mutex<Start> = Mutex::new([0; 12]);

    /// The stand-in, which writes the call down before the movie gets it.
    pub fn listener() -> (usize, *const c_void) {
        (INVOKE, invoke as *const c_void)
    }

    /// Looks at the function before it gets a stand-in. The game has to be there.
    pub(super) fn prepare() {
        *lock(&START) = get(INVOKE, 0);
    }

    extern "win64" fn invoke(
        interface: Address,
        object: Address,
        result: Address,
        function: *const c_char,
        arguments: Address,
        count: usize,
        is_shown: bool,
    ) -> bool {
        let name = text_at(function);
        if NAMES.contains(&&*name) {
            let arguments: Vec<_> = (0..count).map(|index| number(arguments + index * 0x20)).collect();
            say(format!("movie {name}{arguments:?}"));
        }
        // What the movie calls meanwhile is not written down, on both sides.
        let stand_in: Start = get(INVOKE, 0);
        set(INVOKE, 0, *lock(&START));
        let worked = call!(
            INVOKE,
            (Address, Address, Address, *const c_char, Address, usize, bool) -> bool,
            interface,
            object,
            result,
            function,
            arguments,
            count,
            is_shown,
        );
        set(INVOKE, 0, stand_in);
        worked
    }

    /// A value of Scaleform as a number, whatever kind of number it is.
    fn number(value: Address) -> f64 {
        const VALUE: usize = 0x10;
        match get::<u32>(value, 8) {
            2 => u8::from(get::<bool>(value, VALUE)).into(),
            3 => get::<i32>(value, VALUE).into(),
            4 => get::<u32>(value, VALUE).into(),
            5 => get(value, VALUE),
            other => panic!("a value of the kind {other}"),
        }
    }
}

/// Gives the game these colors, which tells everything that has one.
pub fn set_colors(colors: &GameColors) {
    let all = [
        colors.hud,
        colors.chosen,
        colors.power_armor,
        colors.warning,
        colors.other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    call!(0x1_420f_1f40, (*const [[f32; 3]; 8]), &all);
}

/// How large the screen is here.
pub const SCREEN: [u32; 2] = [1280, 720];

/// Variables of the game that the menus look at.
pub mod global {
    pub const PLAYER: usize = 0x1_45aa_4388;
    /// The width and height of the screen, and the edges of what is drawn of it.
    pub const SCREEN: usize = 0x1_4654_1f68;
    pub const EDGES: usize = 0x1_438c_5100;
    /// What menus take a name from when they are made.
    pub const MODEL: usize = 0x1_45a6_00f0;
    /// Time in milliseconds, and how many seconds the last frame had, for the world and for the clock.
    pub const NOW: usize = 0x1_45b5_b6d8;
    pub const SECONDS: [usize; 2] = [0x1_45b5_b6d0, 0x1_45b5_b6d4];
    /// What gives layers that forbid actions.
    pub const LAYERS: usize = 0x1_458d_0780;
    pub const PIPBOY: usize = 0x1_459d_9dd0;
    /// The manager of open menus.
    pub const MENUS: usize = 0x1_458d_0898;
}

/// A variable of the game that has another value for as long as this exists.
pub struct Changed<T: Copy> {
    address: usize,
    before: T,
}

impl<T: Copy> Changed<T> {
    pub fn new(address: usize, value: T) -> Self {
        let before = get(address, 0);
        set(address, 0, value);
        Self { address, before }
    }
}

impl<T: Copy> Drop for Changed<T> {
    fn drop(&mut self) {
        set(self.address, 0, self.before);
    }
}

/// Runs something with Scaleform, while these functions and the ones of [`instead`] stand for those of the game.
pub fn with_border<const N: usize>(functions: [(usize, *const c_void); N], action: impl FnOnce()) {
    with_border_and([], functions, action);
}

/// The same with two lists of functions.
pub fn with_border_and<const N: usize, const M: usize>(
    others: [(usize, *const c_void); M],
    functions: [(usize, *const c_void); N],
    action: impl FnOnce(),
) {
    let mut game = game();
    told::prepare();
    // SAFETY: the signatures of the functions, without arguments and results that nobody looks at.
    let _replaced = unsafe {
        [
            Replaced::new(
                &mut game,
                [
                    (0x1_4211_4c40, instead::exists as *const c_void),
                    (0x1_4204_cb90, instead::send as *const c_void),
                    (0x1_4204_f6a0, instead::send_text as *const c_void),
                    (0x1_4204_fa20, instead::send_number as *const c_void),
                    (0x1_4204_fb60, instead::send_bool as *const c_void),
                    (0x1_412b_e320, instead::play as *const c_void),
                    (0x1_40ae_1ff0, instead::begin_mode as *const c_void),
                    (0x1_40ae_2030, instead::end_mode as *const c_void),
                    (0x1_4204_2160, instead::is_open as *const c_void),
                    (0x1_41b2_bf40, instead::uses_gamepad as *const c_void),
                    // `IMenu::RefreshPlatform`, which asks the devices for input, and whether the workshop is open or a
                    // message waits, for the bar with buttons.
                    (0x1_4210_ef40, nothing as *const c_void),
                    (0x1_4204_2070, nothing as *const c_void),
                    (0x1_4204_cc90, nothing as *const c_void),
                ],
            ),
            Replaced::new(&mut game, functions),
            Replaced::new(&mut game, others),
        ]
    };
    let files = Files::open(&["Fallout4 - Interface.ba2"]);
    *lock(&FILES) = Some(Arc::clone(&files));
    let _screen = Changed::new(global::SCREEN, SCREEN);
    let _edges = Changed::new(global::EDGES, [1.0_f32, 0.0]);
    let _model = Changed::new(global::MODEL, memory(0x1000));
    let _time = Changed::new(global::NOW, 0_u64);
    game.with_scaleform(files, |_| {
        // `InitSDM` for the singleton `BSTGlobalEvent`, which makes it if it is not there.
        call!(0x1_41b1_b4f0, (),);
        heard();
        action();
    });
}

/// Runs a test over many made-up cases. One that fails is made simpler only a few times, as it leaves its movies open and
/// Scaleform has little room here.
pub fn check<S: Strategy>(cases: u32, strategy: &S, test: impl Fn(S::Value) -> Result<(), TestCaseError>) {
    let config = ProptestConfig { cases, failure_persistence: None, max_shrink_iters: 10, ..ProptestConfig::default() };
    if let Err(error) = TestRunner::new(config).run(strategy, test) {
        panic!("{error}");
    }
}

/// How many situations a test makes up: these, or twenty times as many if `F4_ALL_MENUS` is set.
pub fn rounds(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_MENUS").is_some() { usual * 20 } else { usual }
}
