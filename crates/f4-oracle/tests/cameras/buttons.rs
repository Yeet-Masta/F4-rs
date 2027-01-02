//! Buttons that change the view, as the game's own views take them.

use super::*;

/// Where each view has `HandleEvent` for buttons.
const FIRST_PERSON: usize = 0x1_4124_3ea0;
const THIRD_PERSON: usize = 0x1_4125_23e0;
const MOUNTED: usize = 0x1_4124_7800;

mod answer {
    /// The name of an event is right behind what the game asks for.
    pub extern "win64" fn name(event: *const u8) -> *const u8 {
        event.wrapping_add(0x100)
    }
    pub extern "win64" fn is_menu_open() -> bool {
        false
    }
}

/// What the first person asks about menus, which are all closed here.
const FOR_BUTTONS: [(usize, *const c_void); 4] = [
    (0x1_4204_2160, answer::is_menu_open as *const c_void),
    (0x1_4204_c1b0, nothing as *const c_void),
    (0x1_40b1_4510, nothing as *const c_void),
    (0x1_4282_01f0, nothing as *const c_void),
];
const PIP_BOY: usize = 0x1_459d_9dd0;

/// Presses a button on both sides.
pub fn press(both: &mut Both<'_>, press: Press) {
    let (state, function) = match both.ours.view() {
        View::FirstPerson => (0, FIRST_PERSON),
        View::ThirdPerson => (8, THIRD_PERSON),
        View::Seated => (9, THIRD_PERSON),
        View::Mounted => (10, MOUNTED),
        _ => return,
    };
    let (name, button) = match press {
        Press::Toggle(button) => (c"TogglePOV", button),
        Press::ZoomIn => (c"ZoomIn", Button { is_down: true, held: 0.0 }),
        Press::ZoomOut => (c"ZoomOut", Button { is_down: true, held: 0.0 }),
    };
    let event = kept(Memory::new());
    event.set(0, functions(&[(0x10, answer::name as *const c_void)]));
    event.set(0x38, [if button.is_down { 1.0 } else { 0.0 }, button.held]);
    both.show();
    both.changes.push(function);
    let index = both.index();
    both.with_ours_for(index, |ours, settings, around| ours.press(settings, around, press));
    // SAFETY: the signatures of the constructor of a string and of `HandleEvent`.
    unsafe {
        let string: unsafe extern "win64" fn(*mut u8, *const u8) = both.game.function(0x1_41b4_1d40);
        string(ptr::from_mut(event).cast::<u8>().add(0x100), name.as_ptr().cast());
        let handle: unsafe extern "win64" fn(*mut Memory, *mut Memory) = both.game.function(function);
        handle(both.state(state), event);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn buttons_change_the_view() {
    let mut game = prepared();
    with_stand_ins(&mut game, &FOR_BUTTONS, |game| {
        // SAFETY: the address of the pointer to the Pip-Boy, which is closed.
        unsafe { *game.global(PIP_BOY) = kept(Memory::new()).address() };
        let mut held = None;
        let mut seen = [0; 13];
        compare_in(game, 150, 400, 1e-3, |both, walk, frame| {
            if frame == 0 {
                held = None;
            }
            walk.animate(&mut both.now);
            if walk.chance(1) {
                both.now.can_change_view = !both.now.can_change_view;
            }
            if walk.chance(1) {
                both.now.is_vanity_allowed = !both.now.is_vanity_allowed;
            }
            if walk.chance(1) {
                both.now.is_knocked_down = !both.now.is_knocked_down;
            }
            if walk.chance(1) {
                let sits = !both.now.doing.is_seated;
                (both.now.doing.is_seated, both.now.sit_state) = (sits, if sits { 3 } else { 0 });
            }
            if walk.chance(5) {
                both.now.look = walk.vector(1.0).truncate();
            }
            match &mut held {
                Some(time) => {
                    *time += both.now.seconds;
                    let is_down = !walk.chance(10);
                    let button = Button { is_down, held: *time };
                    if !is_down {
                        held = None;
                    }
                    both.now.is_toggle_held = is_down && button.held > 0.3;
                    press(both, Press::Toggle(button));
                }
                None if walk.chance(5) => {
                    held = Some(0.0);
                    press(both, Press::Toggle(Button { is_down: true, held: 0.0 }));
                }
                None if walk.chance(15) => {
                    press(both, if walk.chance(50) { Press::ZoomIn } else { Press::ZoomOut });
                }
                None => both.now.is_toggle_held = false,
            }
            seen[both.ours.view() as usize] += 1;
        });
        for view in [View::FirstPerson, View::ThirdPerson] {
            assert!(seen[view as usize] > 5000, "{} frames in {view:?}", seen[view as usize]);
        }
    });
}
