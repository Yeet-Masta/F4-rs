//! The camera of the menu of V.A.T.S.: `VATSCamera` of the game.

use std::cell::Cell;

use f4_core::maths::{AngleOrder, rotation};
use f4_gameplay::camera::{
    Eye,
    picking::{Bounds, Moment, Picked, Picking, PickingSettings, Picture},
};
use glam::Quat;

use super::*;

/// What the game knows of somebody and of the player, and whether it told that a change is over.
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    bounds: Option<Bounds>,
    eyes: Option<Vec3>,
    looks: [f32; 2],
    told: bool,
}

thread_local! {
    static ANSWERS: Cell<Answers> = Cell::default();
}

mod answer {
    use super::*;

    pub extern "win64" fn bounds(_: usize, middle: &mut Vec3, size: &mut f32) -> bool {
        let Some(bounds) = ANSWERS.get().bounds else { return false };
        (*middle, *size) = (bounds.middle, bounds.size);
        true
    }
    pub extern "win64" fn is_carried(_: usize, _: bool) -> bool {
        ANSWERS.get().eyes.is_some()
    }
    pub extern "win64" fn eyes(_: usize, out: &mut Vec3) {
        *out = ANSWERS.get().eyes.unwrap_or_default();
    }
    pub extern "win64" fn heading(_: usize) -> f32 {
        ANSWERS.get().looks[1]
    }
    pub extern "win64" fn pitch(_: usize) -> f32 {
        ANSWERS.get().looks[0]
    }
    pub extern "win64" fn is_over(_: usize) {
        ANSWERS.set(Answers { told: true, ..ANSWERS.get() });
    }
}

const FOR_PICKING: [(usize, *const c_void); 4] = [
    (0x1_4083_fac0, answer::bounds as *const c_void),
    (0x1_40d7_2ae0, answer::is_carried as *const c_void),
    (0x1_4124_9f70, answer::eyes as *const c_void),
    (0x1_40d9_8240, answer::pitch as *const c_void),
];

/// Where the parts of a picture are in the game's.
fn to_game(memory: &mut Memory, offset: usize, picture: &Picture) {
    let turn = Mat3::from_quat(picture.eye.turn).to_cols_array_2d();
    for (row, values) in turn.iter().enumerate() {
        memory.set(offset + 16 * row, *values);
        memory.set(offset + 16 * row + 12, 0.0f32);
    }
    memory.set(offset + 0x30, picture.eye.position);
    memory.set(offset + 0x3c, picture.width);
}

#[test]
#[ignore = "needs the game's executable"]
fn what_the_player_picks_in_vats() {
    let mut game = prepared();
    with_stand_ins(&mut game, &FOR_PICKING, |game| {
        for seed in 0..60 {
            pick(game, seed);
        }
    });
}

fn pick(game: &Game, seed: u32) {
    let settings: PickingSettings = made_up(game, seed, |_| true);
    // The angles of the last frame are read out of its rotation. What that rounds goes into the speed, which a spring that
    // does not pull never slows down.
    let tolerance = if settings.turn_spring == 0.0 { 5e-3 } else { 3e-4 };
    let mut walk = Walk::new(seed);
    let (camera, player) = (kept(Memory::new()), kept(Memory::new()));
    // Somebody whose references are counted, and who knows their heading.
    let person = kept(Memory::new());
    person.set(0, functions(&[(0x638, answer::heading as *const c_void)]));
    person.set(0x20, functions(&[]));
    person.set(0x28, 1_000_000);
    // A part of them: `NiAVObject`.
    let part = kept(Memory::new());
    part.set(0, functions(&[]));
    part.set(8, 1_000_000);
    let listener = kept(Memory::new());
    listener.set(0, functions(&[(0, answer::is_over as *const c_void), (8, nothing as *const c_void)]));

    // SAFETY: the signatures of the constructor of `VATSCamera::Camera`, `ActivateState` for the two states that the
    // menu uses, and `BaseCamera::Update`. The numbers are the width and the height of the screen.
    let (construct, look_at, look_like, update, screen) = unsafe {
        *game.global(0x1_45aa_4388) = player.address();
        *game.global(shots::PLAYER_CAMERA) = camera.address();
        (
            game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_4083_dff0),
            game.function::<unsafe extern "win64" fn(usize, usize, f32)>(0x1_40bd_ffa0),
            game.function::<unsafe extern "win64" fn(usize, usize, f32)>(0x1_40bd_ff30),
            game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_4083_d820),
            game.global::<[u32; 2]>(0x1_4654_1f68),
        )
    };
    // SAFETY: `camera` has more room than the class.
    unsafe { construct(camera.address()) };
    camera.set(0x88, listener.address());

    let picture = |walk: &mut Walk| Picture {
        eye: Eye {
            position: walk.vector(300.0),
            turn: Quat::from_mat3(&rotation::from_angles(
                AngleOrder::Zxy,
                Vec3::new(
                    walk.random.between(-1.4, 1.4),
                    walk.random.between(-0.3, 0.3),
                    walk.random.between(-4.0, 4.0),
                ),
            )),
        },
        width: walk.random.between(20.0, 90.0),
    };
    let first = picture(&mut walk);
    to_game(camera, 0, &first);
    to_game(camera, 0x40, &first);
    let mut ours = Picking::new(first);
    // SAFETY: two numbers of the game.
    unsafe { *screen = [1000 + 97 * seed, 1400] };
    let shape = (1000 + 97 * seed) as f32 / 1400.0;

    let mut bounds = Bounds { middle: walk.vector(800.0), size: 150.0 };
    let (mut place, mut looks, mut kind) = (walk.vector(800.0), [0.0; 2], 0);
    for frame in 0..400 {
        bounds.middle += walk.vector(8.0);
        bounds.size = (bounds.size + walk.random.between(-5.0, 5.0)).max(31.0);
        place += walk.vector(8.0);
        looks = [walk.random.between(-1.5, 1.5), looks[1] + walk.random.between(-0.2, 0.2)];
        let eyes = walk.chance(20).then(|| walk.vector(200.0));
        ANSWERS.set(Answers { bounds: (!walk.chance(5)).then_some(bounds), eyes, looks, told: false });
        part.set(0xa0, place);
        player.set(0xd0, Vec3::ZERO);
        let is_change = frame == 0 || walk.chance(4);
        if is_change {
            kind = walk.random.below(4);
        }
        let picked = match kind {
            0 => Picked::Nothing,
            1 => Picked::Whole(ANSWERS.get().bounds),
            2 => Picked::Part(place),
            _ => Picked::SameAs { pitch: looks[0], heading: looks[1] },
        };
        if is_change {
            let base = if walk.chance(30) { ours.shown() } else { picture(&mut walk) };
            let length = if walk.chance(30) { 0.0 } else { walk.random.between(0.1, 0.9) };
            let [mut state, mut data] = [0; 2].map(|_: u32| Memory::new());
            to_game(&mut state, 0, &base);
            ours.pick(picked, base, length);
            // SAFETY: what the two read: whom or what to look at, and the picture to begin with.
            unsafe {
                if kind == 3 {
                    data.set(0x20, person.address());
                    data.set(0, data.address() + 0x20);
                    data.set(8, state.address());
                    look_like(camera.address(), data.address(), length);
                } else {
                    data.set(0, if kind == 1 { person.address() } else { 0 });
                    data.set(8, if kind == 2 { part.address() } else { 0 });
                    data.set(0x10, state.address());
                    look_at(camera.address(), data.address(), length);
                }
            }
        }
        let seconds = walk.random.between(0.005, 0.05);
        let has_ended = ours.update(&settings, &Moment { seconds, picked, shape, carried_eyes: eyes });
        // SAFETY: a camera that the game has set up.
        unsafe { update(camera.address(), seconds) };
        let shown = ours.shown();
        let here = format!("seed {seed}, frame {frame}, {picked:?}");
        assert_eq!(has_ended, ANSWERS.get().told, "{here}");
        let (position, width): (Vec3, f32) = (camera.get(0x30), camera.get(0x3c));
        assert!(shown.eye.position.abs_diff_eq(position, 1e-3), "{here}: {}, {position}", shown.eye.position);
        assert!((shown.width - width).abs() < 1e-3, "{here}: {}, {width}", shown.width);
        let (turn, theirs) = (Mat3::from_quat(shown.eye.turn), rotation(camera, 0));
        assert!(turn.abs_diff_eq(theirs, tolerance), "{here}: {turn} here, {theirs} in the game");
    }
}
