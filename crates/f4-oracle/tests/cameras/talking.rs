//! The player turns to somebody who talks, and sees less of everything else: functions of the game's
//! `PlayerCharacter`.

use std::cell::Cell;

use f4_gameplay::camera::{
    field_of_view::Widths,
    talking::{Narrowing, TalkingSettings, Turning, looks_beside},
};

use super::*;

/// What the game knows of the scene, and what it told.
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    eyes: [Vec3; 2],
    sits: bool,
    scene: [f32; 2],
    speaker: usize,
    turned: Vec2,
}

thread_local! {
    static ANSWERS: Cell<Answers> = Cell::default();
}

fn change(action: impl FnOnce(&mut Answers)) {
    let mut answers = ANSWERS.get();
    action(&mut answers);
    ANSWERS.set(answers);
}

mod answer {
    use super::*;

    pub extern "win64" fn eyes(person: &Memory, out: &mut Vec3) -> *const Vec3 {
        *out = ANSWERS.get().eyes[usize::from(person.get::<u32>(own::HANDLE) != PLAYER)];
        out
    }
    pub extern "win64" fn others_seat(_: usize) -> u32 {
        u32::from(ANSWERS.get().sits)
    }
    pub extern "win64" fn no_seat(_: usize) -> u32 {
        0
    }
    pub extern "win64" fn turn(_: usize, heading: f32) {
        change(|answers| answers.turned.x = heading);
    }
    pub extern "win64" fn look(_: usize, pitch: f32) {
        change(|answers| answers.turned.y = pitch);
    }
    pub extern "win64" fn speaker() -> usize {
        ANSWERS.get().speaker
    }
    pub extern "win64" fn scene(_: usize) -> usize {
        usize::from(ANSWERS.get().scene != [0.0; 2])
    }
    pub extern "win64" fn width(_: usize, step: &mut f32) -> f32 {
        let [width, steps] = ANSWERS.get().scene;
        *step = steps;
        width
    }
}

const FOR_TALKING: [(usize, *const c_void); 6] = [
    (0x1_40d7_20c0, answer::turn as *const c_void),
    (0x1_40d9_82c0, answer::look as *const c_void),
    (0x1_40ca_3110, answer::speaker as *const c_void),
    (0x1_40ee_3230, answer::width as *const c_void),
    (0x1_40ca_3080, nothing as *const c_void),
    (0x1_40ca_47a0, nothing as *const c_void),
];

/// What the game remembers of how the player turns, and whether they still do.
const IS_OVER: usize = 0x1_4379_60cc;

#[test]
#[ignore = "needs the game's executable"]
fn the_player_looks_at_who_talks() {
    let mut game = prepared();
    with_stand_ins(&mut game, &FOR_TALKING, |game| {
        for seed in 0..60 {
            turn_and_look(game, seed);
        }
    });
}

fn turn_and_look(game: &Game, seed: u32) {
    let mut both = Both::new(game, seed);
    let settings: TalkingSettings = made_up(game, seed, |_| true);
    let widths: Widths = game.settings(seed);
    let menu = kept(Memory::new());
    // SAFETY: the addresses of two pointers, and the tables of functions that the test has made.
    unsafe {
        *game.global(0x1_458c_eb30) = menu.address();
        *game.global(shots::PLAYER_CAMERA) = both.theirs.address();
        let table = both.people[1].get::<usize>(0);
        *((table + 0x3d8) as *mut *const c_void) = answer::eyes as *const c_void;
        *((table + 0x2e0) as *mut *const c_void) = answer::scene as *const c_void;
    }
    both.people[PLAYER as usize].set(STATE, functions(&[(0x120, answer::no_seat as *const c_void)]));
    both.people[STRANGER as usize].set(STATE, functions(&[(0x120, answer::others_seat as *const c_void)]));
    let player = both.people[PLAYER as usize].address();
    let stranger = both.people[STRANGER as usize].address();
    change(|answers| answers.speaker = stranger);
    // SAFETY: the signatures of `StartDialogueRotation`, `UpdateDialogueRotation`, `StopRotation`,
    // `GetDialogueViewingOffsetAngle` and `UpdateDialogueMenuFOV`.
    let (begin, update, stop, beside, narrow) = unsafe {
        (
            game.function::<unsafe extern "win64" fn(usize, usize, bool)>(0x1_40ea_2360),
            game.function::<unsafe extern "win64" fn(usize)>(0x1_40ea_2710),
            game.function::<unsafe extern "win64" fn(usize)>(0x1_40ea_3ae0),
            game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_40ea_28c0),
            game.function::<unsafe extern "win64" fn(usize, bool) -> bool>(0x1_40eb_91e0),
        )
    };
    let mut ours = Turning::default();
    let mut narrowing = Narrowing::new(&settings);
    let mut walk = Walk::new(seed);
    // Where the width is as always, the game takes the usual step.
    let mut width = widths.first_person;
    both.theirs.set(0x168, width);
    let is_done = narrowing.update(&settings, &mut width, [0.0; 2], widths.first_person, true);
    // SAFETY: see above.
    let is_done_in_game = unsafe { narrow(player, true) };
    assert!(is_done && is_done_in_game);
    let mut closing = true;
    // SAFETY: a flag of the game: nobody turns yet.
    unsafe { *game.global(IS_OVER) = true };
    for frame in 0..400 {
        walk.step(&mut both.now);
        let clock = both.now.clock + 25 * frame;
        both.now.people[0].pitch = walk.random.between(-1.0, 1.0);
        let is_open = walk.chance(50);
        let now = both.now.people[0];
        let eyes = [now.position + Vec3::Z * 110.0, now.position + walk.vector(200.0)];
        let sits = walk.chance(50);
        change(|answers| (answers.eyes, answers.sits) = (eyes, sits));
        both.show();
        menu.set(0x4c, is_open);
        // SAFETY: the address of the game's clock.
        unsafe { *game.global(place::CLOCK) = clock };
        if walk.chance(3) {
            // While the menu is open, the player counts as standing where they are, but as tall as they are.
            let from = if is_open { now.position.with_z(eyes[0].z) } else { eyes[0] };
            ours.begin(&settings, clock, [now.heading, now.looking()], from, eyes[1], sits);
            // SAFETY: see above.
            unsafe { begin(player, stranger, true) };
        } else if walk.chance(2) {
            let heading = walk.random.between(-3.0, 9.0);
            both.theirs.set(0x194, heading);
            ours.stop(clock, Vec2::new(heading, now.looking()));
            // SAFETY: see above.
            unsafe { stop(player) };
        }
        // SAFETY: a flag of the game.
        let is_over = unsafe { *game.global::<bool>(IS_OVER) };
        assert_eq!(ours.is_on(), !is_over, "seed {seed}, frame {frame}");
        if is_over && is_open {
            let heading = walk.random.between(-12.0, 12.0);
            both.theirs.set(0x194, heading);
            let ours = looks_beside(eyes[0], eyes[1], heading).unwrap();
            // SAFETY: see above.
            let theirs = unsafe { beside(player) };
            assert!((ours - theirs).abs() < 1e-5, "seed {seed}, frame {frame}: {ours} here, {theirs} in the game");
        }
        change(|answers| answers.turned = Vec2::MAX);
        // SAFETY: see above.
        unsafe { update(player) };
        let (ours, theirs) = (ours.update(clock).unwrap_or(Vec2::MAX), ANSWERS.get().turned);
        assert!(ours.abs_diff_eq(theirs, 1e-5), "seed {seed}, frame {frame}: {ours} here, {theirs} in the game");

        if walk.chance(3) {
            closing = !closing;
        }
        if walk.chance(3) {
            let scene = [walk.random.between(20.0, 90.0), walk.random.between(-1.0, 3.0)];
            change(|answers| answers.scene = if scene[1] < 0.0 { [0.0; 2] } else { scene });
        }
        let usual = if both.ours.view() == View::FirstPerson { widths.first_person } else { widths.world };
        let ours = narrowing.update(&settings, &mut width, ANSWERS.get().scene, usual, closing);
        // SAFETY: see above.
        let theirs = unsafe { narrow(player, closing) };
        assert_eq!((ours, width), (theirs, both.theirs.get(0x168)), "seed {seed}, frame {frame}");
    }
}
