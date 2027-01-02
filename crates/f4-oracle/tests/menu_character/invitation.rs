//! When the chart of perks can be opened, and when the player is asked to open it.

use std::{ffi::c_void, sync::Mutex};

use f4_ui::{
    menus::level_up::{Invitation, Situation, is_prompted},
    names::{GameMenu, Named},
};

use super::{
    stage::{Done, note, nothing, take_done, with_menus, words_of},
    world::{Address, Given, World, call, lock, memory, set, text},
};

/// The menu that is open.
static OPEN: Mutex<Option<GameMenu>> = Mutex::new(None);
static CAN_OPEN_PIPBOY: Mutex<bool> = Mutex::new(false);

/// `UI::GetMenuOpen`
unsafe extern "win64" fn is_open(_: Address, menu: *const usize) -> bool {
    // SAFETY: the game gives a name.
    let menu = text(unsafe { *menu });
    lock(&OPEN).is_some_and(|open| open.text() == menu)
}

/// `BSInputEnableManager::UserEventEnabled`
extern "win64" fn is_allowed(_: Address, action: u32) -> bool {
    assert_eq!(action, f4_platform::input::layers::Actions::PIPBOY.bits());
    *lock(&CAN_OPEN_PIPBOY)
}

/// `BSUIMessageData::SendUIBoolMessage`
unsafe extern "win64" fn send(menu: *const usize, kind: u32, is_from_pipboy: bool) {
    assert_eq!(kind, 1, "it opens");
    // SAFETY: the game gives a name.
    note(format!("opens {} {is_from_pipboy}", text(unsafe { *menu })));
}

extern "win64" fn prompt(_: Address) {
    note("asks");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_chart_opens_at_the_same_times() {
    const NEW_LEVEL: usize = 0x1_45a6_7330;
    const MENUS: [Option<GameMenu>; 7] = [
        None,
        Some(GameMenu::Workshop),
        Some(GameMenu::Examine),
        Some(GameMenu::Dialogue),
        Some(GameMenu::PowerArmorMod),
        Some(GameMenu::Pipboy),
        Some(GameMenu::Barter),
    ];

    let functions = [
        (0x1_4204_2160, is_open as *const c_void),
        (0x1_41b2_0ce0, is_allowed as *const c_void),
        (0x1_4204_fb60, send as *const c_void),
        (0x1_40ba_9540, prompt as *const c_void),
        (0x1_40b3_b450, nothing as *const c_void),
    ];
    with_menus(functions, || {
        let mut world = World::new(Given::default());
        let (stack, vats) = (memory(0x400), memory(0x100));
        world.set_global(0x1_458d_0898, stack as u64);
        world.set_global(0x1_458e_2a30, vats as u64);
        world.set_global(NEW_LEVEL, 0);
        take_done();
        let mut opened = [0; 2];
        for number in 0..MENUS.len() * 32 {
            let open = MENUS[number / 32];
            let [is_asked, uses_vats, can_open_pipboy, is_from_pipboy, has_new_level] =
                std::array::from_fn(|bit| number >> bit & 1 != 0);
            set(stack, 0x1e0, u32::from(is_asked));
            set(vats, 0x40, u32::from(uses_vats));
            *lock(&OPEN) = open;
            *lock(&CAN_OPEN_PIPBOY) = can_open_pipboy;

            let mut invitation = Invitation::default();
            if has_new_level {
                invitation.level_reached();
            }
            // SAFETY: a byte in the image, which nobody else uses meanwhile.
            unsafe { (NEW_LEVEL as *mut bool).write(has_new_level) };
            call!(0x1_40b3_a610, (bool), is_from_pipboy);
            let situation = Situation { is_asked, uses_vats, builds: open == Some(GameMenu::Workshop) };
            let mut done = Done::default();
            if let Some(([vignette, chart], has_music)) = invitation.accept(is_from_pipboy, situation) {
                assert_eq!(&*chart.menu, GameMenu::LevelUp.text());
                done.messages = words_of(vec![vignette]);
                done.deeds.push(format!("opens LevelUpMenu {is_from_pipboy}"));
                if has_music {
                    done.deeds.push(format!("plays {}", Invitation::MUSIC));
                }
                opened[0] += 1;
            }
            assert_eq!(done, take_done(), "{open:?} {number:#b}");

            call!(0x1_40b3_a6c0, (),);
            let is_asked_now = is_prompted(is_asked, can_open_pipboy, |menu| open == Some(menu));
            assert_eq!(is_asked_now, !take_done().deeds.is_empty(), "{open:?} {number:#b}");
            opened[1] += usize::from(is_asked_now);
        }
        assert!(opened.iter().all(|count| *count > 20), "{opened:?}");
    });
}
