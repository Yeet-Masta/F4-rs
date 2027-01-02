//! What the game asks for around the HUD, made up.

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_oracle::game::Game;

use super::player::Replaced;

pub type Address = *mut c_void;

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
    Box::leak(vec![0u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().cast()
}

/// Writes a value into an object of the game.
pub fn set<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects here come from `memory` or from the game, and the tests know their size.
    unsafe { object.byte_add(offset).cast::<T>().write(value) };
}

/// Reads a value from an object of the game.
pub fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `set`.
    unsafe { object.byte_add(offset).cast::<T>().read() }
}

/// A `BSFixedString` with this text. The spelling that came first counts.
pub fn name(text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut made = 0usize;
    call!(0x1_41b4_1d40, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// A `BSFixedStringCS`, which has just this text.
pub fn exact_name(text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut made = 0usize;
    call!(0x1_41b4_2740, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// The text of a name of either kind.
pub fn text(name: usize) -> String {
    text_at(call!(0x1_41b4_1fe0, (*const usize) -> *const c_char, &name))
}

/// A text of the game, or an empty one.
pub fn text_at(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: texts of the game end with a zero.
    unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned()
}

/// What the made-up world answers.
#[derive(Clone, Debug, Default)]
pub struct Given {
    pub is_dead: bool,
    pub wears_power_armor: bool,
    pub cannot_move: bool,
    pub is_loading: bool,
    pub is_console_open: bool,
    pub is_inside_memory: bool,
    pub beginning: u32,
    /// Actor values with their damage, by the address of the `ActorValueInfo`.
    pub values: HashMap<usize, (f32, f32)>,
}

static GIVEN: Mutex<Option<Given>> = Mutex::new(None);
/// The sounds that the game wanted to play.
static SOUNDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Tests of which one failed can leave a lock that is poisoned, but what is in it is written anew.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn given<R>(answer: impl FnOnce(&Given) -> R) -> R {
    answer(lock(&GIVEN).as_ref().expect("there is a world"))
}

/// Takes the sounds that were played since this was last asked.
pub fn take_sounds() -> Vec<String> {
    std::mem::take(&mut lock(&SOUNDS))
}

/// `Actor::IsDead`
extern "win64" fn is_dead(_: Address, _: bool) -> bool {
    given(|given| given.is_dead)
}

/// `PowerArmor::QActorInPowerArmor`
extern "win64" fn wears_power_armor(_: Address) -> bool {
    given(|given| given.wears_power_armor)
}

/// `Actor::GetVisualsRace`, which is another one in power armor.
extern "win64" fn race_of(_: Address) -> usize {
    given(|given| usize::from(given.wears_power_armor))
}

/// `PowerArmor::GetPowerArmorRace`
extern "win64" fn race_in_power_armor() -> usize {
    1
}

/// `BSInputEnableManager::UserEventEnabled`
extern "win64" fn is_event_enabled(_: Address, event: u32) -> bool {
    assert_eq!(event, 1, "the bit for walking");
    given(|given| !given.cannot_move)
}

/// `UI::GetMenuOpen`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn is_menu_open(_: Address, menu: *const usize) -> bool {
    // SAFETY: the game gives a name.
    let menu = text(unsafe { *menu });
    given(|given| match &*menu {
        "LoadingMenu" => given.is_loading,
        "Console" => given.is_console_open,
        _ => panic!("somebody asks for {menu}"),
    })
}

/// `ActorValueOwner::GetActorValue`
extern "win64" fn value_of(_: Address, value: usize) -> f32 {
    given(|given| given.values.get(&value).map_or(0.0, |(value, _)| *value))
}

/// `ActorValueOwner::GetModifier`
extern "win64" fn modifier_of(_: Address, kind: u32, value: usize) -> f32 {
    assert_eq!(kind, 2, "the number for damage");
    given(|given| given.values.get(&value).map_or(0.0, |(_, damage)| *damage))
}

extern "win64" fn nothing() -> usize {
    0
}

/// `UIUtils::PlayMenuSound`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn play_sound(sound: *const c_char) {
    // Nothing is heard for a name that is empty.
    lock(&SOUNDS).extend(Some(text_at(sound)).filter(|sound| !sound.is_empty()));
}

/// `UIUtils::PlayMenuSound` for a record, which is only a number here.
extern "win64" fn play_form(sound: usize, _: bool) {
    lock(&SOUNDS).extend((sound != 0).then(|| format!("the sound {sound}")));
}

/// Lets the game ask the made-up world, until this is dropped.
pub fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_409c_c980, wears_power_armor as *const c_void),
                (0x1_401e_2c10, race_in_power_armor as *const c_void),
                (0x1_41b2_0ce0, is_event_enabled as *const c_void),
                (0x1_4204_2160, is_menu_open as *const c_void),
                (0x1_412b_e320, play_sound as *const c_void),
                (0x1_412b_e3f0, play_form as *const c_void),
                // `Interface3D::Renderer::GetByName`, `UI::UpdateControllerType`, `Actor::GetMount` and
                // `PlayerCharacter::GetActorDoingPlayerCommand`
                (0x1_40ae_5ca0, nothing as *const c_void),
                (0x1_4204_3f00, nothing as *const c_void),
                (0x1_40e0_f2c0, nothing as *const c_void),
                (0x1_40eb_5ce0, nothing as *const c_void),
            ],
        )
    }
}

/// The player, and what else the game looks at. Everything is as before when this goes.
pub struct World {
    pub player: Address,
    /// Addresses of globals, with what was there.
    globals: Vec<(usize, u64)>,
}

impl World {
    /// Where the game has the address of the player.
    const PLAYER: usize = 0x1_45aa_4388;
    /// `Main::bGameDataLoaded`
    const IS_LOADED: usize = 0x1_45aa_425d;
    /// Time in milliseconds, and the seconds of the last frame.
    const TIME: [usize; 2] = [0x1_45b5_b6d8, 0x1_45b5_b6d4];

    /// The game has to use [`stand_ins`] for as long as there is this.
    pub fn new(given: Given) -> Self {
        // `InitSDM` of the one that has all sources of events.
        call!(0x1_41b1_b4f0, (),);

        let player = memory(0x1000);
        let table = memory(0x800);
        set(table, 0x600, is_dead as *const c_void);
        set(table, 0x488, race_of as *const c_void);
        set(player, 0, table);
        let values = memory(0x40);
        set(values, 0x8, value_of as *const c_void);
        set(values, 0x38, modifier_of as *const c_void);
        set(player, 0x58, values);
        set(player, 0xdf8, given.beginning);
        set(player, 0xdfc, u8::from(given.is_inside_memory));
        *lock(&GIVEN) = Some(given);
        take_sounds();

        let mut world = Self { player, globals: Vec::new() };
        world.set_global(Self::PLAYER, player as u64);
        // Seven other bytes come with this one, and stay as they are.
        // SAFETY: a number in the image.
        let loaded = unsafe { (Self::IS_LOADED as *const u64).read_unaligned() };
        world.set_global(Self::IS_LOADED, loaded & !0xff | 1);
        world.set_time(0, 0.0);
        world
    }

    /// Changes a global of the game for as long as there is this world.
    pub fn set_global(&mut self, address: usize, value: u64) {
        // SAFETY: the address is that of a global in the image.
        unsafe {
            self.globals.push((address, (address as *const u64).read_unaligned()));
            (address as *mut u64).write_unaligned(value);
        }
    }

    /// Changes what the world answers.
    pub fn change(&self, change: impl FnOnce(&mut Given)) {
        change(lock(&GIVEN).as_mut().expect("there is a world"));
    }

    /// Changes what time it is.
    pub fn set_time(&self, milliseconds: u64, seconds: f32) {
        let [now, frame] = Self::TIME;
        // SAFETY: two numbers in the image.
        unsafe {
            (now as *mut u64).write(milliseconds);
            (frame as *mut f32).write(seconds);
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.set_time(0, 0.0);
        for (address, value) in self.globals.iter().rev() {
            // SAFETY: as when it was set.
            unsafe { (*address as *mut u64).write_unaligned(*value) };
        }
    }
}
