//! Where things are on the compass and on the screen, and how wide the crosshair is.

use std::{ffi::c_void, sync::Mutex};

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_ui::hud::{
    compass::{AtEdge, Scale, Strip},
    crosshair::{Lens, Measure, Spread},
    markers::{Area, View},
};
use glam::{Vec3, Vec4};

use super::{
    player::Replaced,
    world::{Address, call, get, lock, memory, set},
};

/// What the game wanted to do with something in a movie.
static SHOWN: Mutex<(Option<bool>, Option<f32>)> = Mutex::new((None, None));

extern "win64" fn nothing() {}

/// `BSGFxDisplayObjectScopedUpdate::SetVisible`
extern "win64" fn set_visible(_: Address, is_visible: bool) {
    lock(&SHOWN).0 = Some(is_visible);
}

/// `BSGFxDisplayObjectScopedUpdate::SetX`
extern "win64" fn set_x(_: Address, x: f32) {
    lock(&SHOWN).1 = Some(x);
}

/// `BSGFxObject::SetMemberFloat`
extern "win64" fn set_number(_: Address, _: Address, number: f32) {
    lock(&SHOWN).1 = Some(number);
}

/// Where a made-up marker has its answers.
const ANSWERS: usize = 0x100;

extern "win64" fn answer<const INDEX: usize>(marker: Address) -> bool {
    get(marker, ANSWERS + INDEX)
}

extern "win64" fn heading(marker: Address) -> f32 {
    get(marker, ANSWERS + 0x8)
}

#[test]
#[ignore = "needs the game's executable"]
fn directions_are_at_the_same_places() {
    let mut game = game();
    // SAFETY: the signatures, as far as arguments are looked at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4210_dbe0, nothing as *const c_void),
                (0x1_4210_dd70, nothing as *const c_void),
                (0x1_4210_dfb0, set_visible as *const c_void),
                (0x1_4210_ddb0, set_x as *const c_void),
            ],
        )
    };
    let (marker, table) = (memory(0x120), memory(0x40));
    set(marker, 0, table);
    set(table, 0x10, answer::<0> as *const c_void);
    set(table, 0x18, heading as *const c_void);
    set(table, 0x20, answer::<1> as *const c_void);
    set(table, 0x28, answer::<2> as *const c_void);
    set(marker, ANSWERS, true);
    // SAFETY: the global of 50 degrees.
    let reach = unsafe { *game.global::<f32>(0x1_45a6_0a00) };

    let mut random = Random::new(5);
    let mut counts = [0; 2];
    for round in 0..200_000_u32 {
        let strip: Strip = if round % 1_000 == 0 { game.settings(round / 1_000) } else { continue_with() };
        set_strip(strip);
        let half_width = random.unit() * 400.0;
        let turn = if round % 3 == 0 { 1.2 } else { 9.0 };
        let (direction, mine) = (random.signed_unit() * turn, random.signed_unit() * turn);
        // Sometimes it is just at the edge.
        let mine = if round % 50 == 0 { direction - reach * [1.0, -1.0][round as usize / 50 % 2] } else { mine };
        let at_edge = [AtEdge::Stays, AtEdge::Leaves, AtEdge::Goes][random.below(3) as usize];
        set(marker, ANSWERS + 1, [at_edge == AtEdge::Stays, at_edge == AtEdge::Goes]);
        set(marker, ANSWERS + 0x8, mine);
        *lock(&SHOWN) = (None, None);
        call!(0x1_40a2_1260, (Address, f32, f32, f32), marker, half_width, direction, reach);
        let (is_visible, x) = *lock(&SHOWN);
        let ours = Scale { half_width, beyond: strip.beyond_edge }.place(direction - mine, at_edge);
        assert_eq!(is_visible, Some(ours.is_some()), "{direction} {mine} {at_edge:?}");
        assert_eq!(ours.map(f32::to_bits), x.map(f32::to_bits), "{direction} {mine} {at_edge:?}");
        counts[usize::from(ours.is_some())] += 1;
    }
    assert!(counts.iter().all(|count| *count > 30_000), "{counts:?}");
    let _: Strip = game.settings(0);
}

static STRIP: Mutex<Option<Strip>> = Mutex::new(None);

fn set_strip(strip: Strip) {
    *lock(&STRIP) = Some(strip);
}

/// The settings of the last round.
fn continue_with() -> Strip {
    lock(&STRIP).expect("the first round has set them")
}

#[test]
#[ignore = "needs the game's executable"]
fn the_camera_sees_the_same() {
    let mut random = Random::new(3);
    let (_game, camera) = (game(), memory(0x1a0));
    let mut counts = [0; 4];
    for _ in 0..100_000 {
        let mut number = |size: f32| random.signed_unit() * size;
        let mut row = |size| Vec4::new(number(size), number(size), number(size), number(size * 50.0));
        let view = View {
            world_to_screen: [row(2.0), row(2.0), row(1.0), row(1.0)],
            port: [random.unit() * 0.2, 1.0 - random.unit() * 0.2, 1.0 - random.unit() * 0.2, random.unit() * 0.2],
        };
        let mut number = |size: f32| random.signed_unit() * size;
        let mut place = Vec3::new(number(900.0), number(900.0), number(300.0));
        if number(1.0) > 0.9 {
            // Right at the camera.
            let ahead = view.world_to_screen[3];
            place = Vec3::new(-ahead.w / ahead.x, 0.0, 0.0);
        }
        set(camera, 0x120, view.world_to_screen.map(|row| row.to_array()));
        set(camera, 0x184, view.port);

        // `HUDMenuUtils::CacheWorldToScreenMatrix` and `HUDMenuUtils::WorldPtToScreenPt3`, which says nothing if it has
        // no answer.
        let mut theirs = [f32::NAN; 3];
        call!(0x1_40ae_2790, (Address), camera);
        call!(0x1_40ae_2840, (*const Vec3, *mut [f32; 3]), &place, &mut theirs);
        let ours = view.place(place);
        let expected = (!theirs[0].is_nan()).then_some(theirs);
        assert_eq!(ours.map(|at| at.to_array().map(f32::to_bits)), expected.map(|at| at.map(f32::to_bits)), "{view:?}");
        counts[usize::from(ours.is_some())] += 1;

        // `NiCamera::WorldPtToScreenPt`
        let (mut x, mut y) = (0.0_f32, 0.0_f32);
        let is_seen = call!(0x1_41ba_d780, (Address, *const Vec3, *mut f32, *mut f32, f32) -> bool,
            camera, &place, &mut x, &mut y, 1e-5);
        assert_eq!(view.is_on_screen(place), is_seen, "{view:?} {place}");
        counts[2 + usize::from(is_seen)] += 1;
    }
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}

/// `Actor::GetAimModel`, whose result only the next two get.
extern "win64" fn aim_model(_: Address) -> Address {
    lock(&SPREAD).0 as Address
}

/// The `AimModel` and what it says.
static SPREAD: Mutex<(usize, [f32; 3])> = Mutex::new((0, [0.0; 3]));

/// `AimModel::GetFireConeRadiusExtents`
unsafe extern "win64" fn limits(_: Address, most: *mut f32, least: *mut f32) {
    let [now_least, now_most, _] = lock(&SPREAD).1;
    // SAFETY: the game gives two places for numbers.
    unsafe {
        most.write(now_most);
        least.write(now_least);
    }
}

/// `AimModel::GetFireConeRadius`
extern "win64" fn radius(_: Address) -> f32 {
    lock(&SPREAD).1[2]
}

#[test]
#[ignore = "needs the game's executable"]
fn the_crosshair_is_as_wide() {
    const PICTURE_WIDTH: usize = 0x1_4654_1f68;
    const WORLD_ROOT: usize = 0x1_45aa_4358;
    let mut game = game();
    // SAFETY: the signatures, as far as arguments are looked at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_40e0_1600, aim_model as *const c_void),
                (0x1_4084_2c40, limits as *const c_void),
                (0x1_4084_2f40, radius as *const c_void),
                (0x1_420f_1280, set_number as *const c_void),
            ],
        )
    };
    let (crosshair, root) = (memory(0x640), memory(0x200));
    // The name of the picture with lines: `nsFlashCrosshair::QCSStandard`.
    let standard = call!(0x1_40a2_43f0, () -> *const usize,);
    // SAFETY: the game gives the address of a name. The other two are globals, which get their old values back.
    let old = unsafe {
        set(crosshair, 0x600, standard.read());
        (*game.global::<u32>(PICTURE_WIDTH), *game.global::<Address>(WORLD_ROOT))
    };

    let mut random = Random::new(8);
    let mut has_offset = 0;
    for round in 0..50_000 {
        let least = random.unit() * 0.1;
        let most = least + random.signed_unit() * 0.02 + 0.015;
        let spread = Spread { least, most, now: least + (most - least) * (random.unit() * 1.5 - 0.25) };
        let lens = Lens { picture_width: 640 + random.below(4_000), field_of_view: 20.0 + random.unit() * 100.0 };
        let left = if random.below(2) == 0 { 0.0 } else { random.signed_unit() * 200.0 };
        has_offset += u32::from(left != 0.0);
        let area = Area { first: [left, 0.0], last: [1280.0 - left, 720.0] };
        let measure = Measure { screen_width: (640 + random.below(4_000)) as f32, area };
        *lock(&SPREAD) = (1, [spread.least, spread.most, spread.now]);
        // SAFETY: as above.
        unsafe {
            *game.global::<u32>(PICTURE_WIDTH) = lens.picture_width;
            *game.global::<Address>(WORLD_ROOT) = root;
        }
        set(root, 0x15c, lens.field_of_view);
        set(crosshair, 0x608, [area.first, area.last]);
        set(crosshair, 0x618, measure.screen_width);
        set(crosshair, 0x624, -1.0_f32);
        *lock(&SHOWN) = (None, None);
        // `HUDCrosshair::UpdateSpreadReticleRadius`
        call!(0x1_40a2_4010, (Address), crosshair);
        let theirs = lock(&SHOWN).1.expect("the movie is told");
        assert_eq!(
            measure.radius(&spread, &lens).to_bits(),
            theirs.to_bits(),
            "{round} {spread:?} {lens:?} {measure:?}"
        );
        assert_eq!(lens.pixels(spread.now).to_bits(), get::<f32>(crosshair, 0x624).to_bits());
    }
    assert!(has_offset > 20_000);
    // SAFETY: as above.
    unsafe {
        *game.global::<u32>(PICTURE_WIDTH) = old.0;
        *game.global::<Address>(WORLD_ROOT) = old.1;
    }
}
