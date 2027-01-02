//! What the game's menus call of the rest of the game. Most of it only writes down that it was called.

use std::{
    ffi::{c_char, c_void},
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_ui::objects::color::GameColors;

use super::{
    Address, call,
    flash::{Raw, Running},
    log, read, text_at, write, zeros,
};

/// The movie of the game's menu and the menu in it.
static THEIR_MOVIE: AtomicUsize = AtomicUsize::new(0);
static THEIR_ROOT: AtomicUsize = AtomicUsize::new(0);

/// Says which movie the next menu of the game opens, and what the menu is in it. Both have to stay until it did.
pub fn set_movie(movie: &Running, root: &Raw) {
    THEIR_ROOT.store(std::ptr::from_ref(root).expose_provenance(), Relaxed);
    THEIR_MOVIE.store(movie.address().expose_provenance(), Relaxed);
}

extern "win64" fn nothing() -> usize {
    0
}

/// `BSScaleformManager::LoadMovie`
extern "win64" fn load_movie(_: Address, menu: Address) -> bool {
    /// Where a menu has the one in its movie, and the movie.
    const ROOT_VALUE: usize = 0x20;
    const MOVIE: usize = 0x40;
    write(menu, MOVIE, THEIR_MOVIE.load(Relaxed));
    write(menu, ROOT_VALUE, read::<[u64; 4]>(THEIR_ROOT.load(Relaxed), 0));
    true
}

/// `SendHUDMessage::PushHudMode` and `PopHudMode`
extern "win64" fn show_in_hud(_: Address) {
    log("hud true");
}

extern "win64" fn hide_in_hud(_: Address) {
    log("hud false");
}

/// `UIUtils::PlayMenuSound`
extern "win64" fn play(sound: *const c_char) {
    log(format!("play {}", text_at(sound)));
}

/// `UIMessageQueue::AddMessage`
extern "win64" fn send(_: Address, menu: Address, kind: u32) {
    log(format!("message {kind} to {}", name_at(menu)));
}

/// Lets the game throw a menu away, but for its movie, which is ours.
pub fn close(game: &Game, menu: Address) {
    /// What the one in the movie is, which is nothing then.
    const ROOT_KIND: usize = 0x28;
    const KEEPS_MEMORY: u32 = 0;
    write(menu, ROOT_KIND, 0_u32);
    let table: Address = read(menu, 0);
    // SAFETY: the first function of a menu is its destructor, with this signature.
    unsafe {
        game.function::<unsafe extern "win64" fn(Address, u32) -> Address>(read(table, 0))(menu, KEEPS_MEMORY);
    }
}

/// The text of a `BSFixedString`.
pub fn name_at(name: Address) -> String {
    // SAFETY: the signature of `BSFixedString::QString`, which is at this address of the game.
    text_at(unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(Address) -> *const c_char>(0x1_41b4_1fe0)(name)
    })
}

/// Puts all of these into the place of functions of the game.
pub fn prepare(game: &mut Game) {
    let functions: [(usize, *const c_void); 9] = [
        (0x1_4211_0ad0, load_movie as *const c_void),
        (0x1_40ae_1ff0, show_in_hud as *const c_void),
        (0x1_40ae_2030, hide_in_hud as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        (0x1_4204_cb90, send as *const c_void),
        // `IMenu::ProcessMessage`
        (0x1_4210_ee50, nothing as *const c_void),
        // `UI::RefreshCursor`
        (0x1_4204_43b0, nothing as *const c_void),
        // `IMenu::~IMenu`, which would also throw away the movie.
        (0x1_4210_ed80, nothing as *const c_void),
        (0x1_4210_ef40, nothing as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    /// Where the game has the address of its `FlatScreenModel`, which menus ask for its name.
    const MODEL: usize = 0x1_45a6_00f0;
    static FLAT_MODEL: OnceLock<Address> = OnceLock::new();
    // SAFETY: the game has an address there.
    unsafe { *game.global::<Address>(MODEL) = *FLAT_MODEL.get_or_init(|| zeros(0x1000)) };
}

/// Colors that differ from each other.
pub fn some_colors() -> GameColors {
    let color = |number: u8| [f32::from(number) / 16.0, 0.5, 1.0 - f32::from(number) / 16.0];
    GameColors {
        hud: color(1),
        chosen: color(2),
        power_armor: color(3),
        warning: color(4),
        other_warning: color(5),
        hud_background: color(6),
        chosen_background: color(7),
        power_armor_background: color(8),
    }
}

/// Gives the game these colors, which tells everything that has one.
pub fn set_colors(game: &Game, colors: &GameColors) {
    let GameColors { hud, chosen, power_armor, warning, other_warning, .. } = *colors;
    let all = [
        hud,
        chosen,
        power_armor,
        warning,
        other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    // What hands out news about colors.
    call!(game, 0x1_41b1_b4f0, fn());
    call!(game, 0x1_420f_1f40, fn(Address), (&raw const all).expose_provenance());
}

/// One of them, by chance.
pub fn pick<T: Copy>(from: &[T], random: &mut Random) -> T {
    from[random.below(from.len() as u32) as usize]
}
