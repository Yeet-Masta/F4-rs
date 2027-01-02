//! The flash of a weapon, against the game's `MuzzleFlash`.

use std::{cell::Cell, ffi::c_void};

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    random::Random,
};
use f4_gameplay::projectile::flash::{self, Flash, Shown};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    assert_near, call,
    lives::LOCAL,
    rows,
    stage::{self, get, put},
};

/// The fields of the game's object.
mod at {
    pub const PAUSE: usize = 0x4;
    pub const LEFT: usize = 0x8;
    pub const MODEL: usize = 0x10;
    pub const MUZZLE: usize = 0x18;
    pub const LIGHT: usize = 0x20;
}

/// What the last frame showed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Noted {
    is_hidden: bool,
    particles: Option<bool>,
}

thread_local! {
    static NOTED: Cell<Noted> = Cell::default();
    /// The model of the arms of the player, if that is what one sees.
    static ARMS: Cell<usize> = const { Cell::new(0) };
    static MODEL_OF_OWNER: Cell<usize> = const { Cell::new(0) };
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for `SetAppCulled` of the model.
extern "win64" fn hide(_model: usize, is_hidden: bool) {
    NOTED.set(Noted { is_hidden, ..NOTED.get() });
}

extern "win64" fn add_particles() {
    NOTED.set(Noted { particles: Some(true), ..NOTED.get() });
}

extern "win64" fn remove_particles() {
    NOTED.set(Noted { particles: Some(false), ..NOTED.get() });
}

/// A model whose functions do nothing, but for the one that hides it.
fn model() -> usize {
    const FUNCTIONS: usize = 0x200;
    const HIDE: usize = 0x168;
    let model = stage::node(0);
    let functions = stage::zeros(FUNCTIONS * 8);
    (0..FUNCTIONS).for_each(|index| put(functions, index * 8, nothing as *const c_void));
    put(functions, HIDE, hide as *const c_void);
    put(model, 0, functions);
    model
}

/// A flash of the game for a projectile whose record has this duration, made by its own constructor.
fn construct(game: &Game, duration: f32) -> usize {
    const CONSTRUCT: usize = 0x140fc6ef0;
    const BASE: usize = 0xe0;
    const MODEL: usize = 0x1f0;
    const DURATION: usize = 0xf8;
    let [flash, projectile, form] = [0x40, 0x380, 0x200].map(stage::zeros);
    put(form, DURATION, duration);
    put(projectile, BASE, form);
    put(projectile, MODEL, model());
    // SAFETY: the signature of the constructor. Without somebody who holds the weapon, it has no place yet.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize, usize, usize) -> usize>(CONSTRUCT)(flash, projectile, 0);
    }
    flash
}

fn prepare(game: &mut Game) {
    const ANSWERED: [(usize, *const c_void); 9] = [
        (0x140fd0e20, nothing as *const c_void), // Projectile::GetFireNode
        (0x141d8d020, nothing as *const c_void), // bhkUtilFunctions::RemoveHavokFromSceneGraph
        (0x140fc7950, nothing as *const c_void), // MuzzleFlash::AttachLight
        (0x141ba6b50, nothing as *const c_void), // NiTimeController::StartAnimations
        (0x141ba3be0, nothing as *const c_void), // NiAVObject::Update
        (0x1403f62f0, add_particles as *const c_void),
        (0x1403f6440, remove_particles as *const c_void),
        (0x142811700, nothing as *const c_void), // ShadowSceneNode::GetLight
        (0x14280f280, nothing as *const c_void), // ShadowSceneNode::AddLight
    ];
    /// Where the game keeps the object of V.A.T.S., which does not slow down anything here.
    const VATS: usize = 0x1458e2a30;
    for (address, function) in ANSWERED {
        // SAFETY: none of them looks at more arguments than the original has.
        unsafe { game.replace(address, function) };
    }
    put(VATS, 0, stage::zeros(0x100));
}

#[test]
#[ignore = "needs the game's executable"]
fn flashes_go_on_and_off_the_same() {
    /// `MuzzleFlash::Enable` and `Update`.
    const FIRE: usize = 0x140fc7920;
    const UPDATE: usize = 0x140fc7320;
    /// How bright a light is.
    const DIMMER: usize = 0x144;

    let mut game = game();
    prepare(&mut game);
    let mut random = Random::new(31);
    let (mut on, mut refused) = (0, 0);
    for number in 0..300 {
        let duration = [0.0, 0.1, random.between(0.0, 0.5)][random.below(3) as usize];
        let theirs = construct(&game, duration);
        let mut ours = Flash::new(duration);
        // The light is made with the model, and is off at first.
        let light = stage::node(0);
        const NEVER: f32 = -1.0;
        put(light, DIMMER, NEVER);
        put(theirs, at::LIGHT, light);
        for frame in 0..200 {
            if random.below(6) == 0 {
                let was_on = ours.is_on();
                call(&game, FIRE, theirs);
                ours.fire();
                refused += usize::from(!was_on && !ours.is_on());
            }
            let seconds = [1.0 / 60.0, random.between(0.001, 0.1)][random.below(2) as usize];
            NOTED.take();
            // SAFETY: the signature of `Update`. Nobody holds the weapon.
            unsafe { game.function::<unsafe extern "win64" fn(usize, f32, usize)>(UPDATE)(theirs, seconds, 0) };
            let Shown { is_visible, particles, light: brightness } = ours.update(seconds);
            let case = format!("flash {number} of {duration} s, frame {frame}");
            assert_eq!(Noted { is_hidden: !is_visible, particles }, NOTED.get(), "{case}");
            assert_eq!(brightness.unwrap_or(NEVER), get::<f32>(light, DIMMER), "{case}");
            assert_eq!(ours.is_on(), get::<bool>(theirs, 0), "{case}");
            let times = [at::PAUSE, at::LEFT].map(|offset| get::<f32>(theirs, offset));
            assert_eq!(ours.times(), times, "{case}");
            on += usize::from(is_visible);
        }
    }
    assert!(on > 1_000 && refused > 100, "{on} frames with a flash, {refused} were refused");
}

extern "win64" fn model_of_owner() -> usize {
    MODEL_OF_OWNER.get()
}

extern "win64" fn is_seen_from_outside() -> bool {
    ARMS.get() == 0
}

extern "win64" fn arms() -> usize {
    ARMS.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn flashes_are_in_the_same_place() {
    /// `MuzzleFlash::Position3D`.
    const PLACE: usize = 0x140fc7460;
    const WORLD: usize = 0x70;
    const PARENT: usize = 0x28;
    const CELL: usize = 0xb8;
    const PLAYER: usize = 0x145aa4388;
    /// The places of these among the functions of the player.
    const MODEL: usize = 0x460;
    const IS_SEEN: usize = 0x470;
    const VIEW: usize = 0x458;

    let mut game = game();
    prepare(&mut game);
    let mut random = Random::new(32);
    let owner = stage::node(0);
    let functions = stage::zeros(0x1000);
    (0..0x200).for_each(|index| put(functions, index * 8, nothing as *const c_void));
    put(functions, MODEL, model_of_owner as *const c_void);
    put(functions, IS_SEEN, is_seen_from_outside as *const c_void);
    put(functions, VIEW, arms as *const c_void);
    put(owner, 0, functions);
    put(owner, CELL, stage::cell());
    MODEL_OF_OWNER.set(stage::node(0));
    let theirs = construct(&game, 0.1);
    let (muzzle, view) = (stage::node(0), stage::node(0));
    put(theirs, at::MUZZLE, muzzle);
    let before: usize = get(PLAYER, 0);
    put(PLAYER, 0, owner);
    for number in 0..10_000 {
        let mut any = |scale: f32| {
            let angles = Vec3::from_array([(); 3].map(|()| random.between(-1.5, 1.5)));
            Transform {
                rotation: rotation::from_angles(AngleOrder::Zxy, angles),
                translation: Vec3::from_array([(); 3].map(|()| random.between(-5_000.0, 5_000.0))),
                scale,
            }
        };
        let (at_muzzle, of_arms) = (any(1.0), any(1.0));
        let is_own_view = number % 2 == 0;
        ARMS.set(if is_own_view { view } else { 0 });
        for (node, transform) in [(muzzle, at_muzzle), (view, of_arms)] {
            put(node, WORLD, rows(&transform.rotation));
            put(node, WORLD + 0x30, transform.translation.extend(transform.scale).to_array());
        }
        let model: usize = get(theirs, at::MODEL);
        // It hangs where it should already, so nothing has to be moved in the scene.
        put(model, PARENT, if is_own_view { view } else { 0 });
        // SAFETY: the signature of `Position3D`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize, bool)>(PLACE)(theirs, owner, true) };
        let ours = flash::place(&at_muzzle, is_own_view.then_some(&of_arms));
        let place: [[f32; 4]; 4] = get(model, LOCAL);
        let case = format!("{number}: {at_muzzle:?}, {of_arms:?}");
        let theirs_place = [place[0], place[1], place[2]];
        assert_near("rotation", &rows(&ours.rotation).concat(), &masked(theirs_place).concat(), 1e-6, &case);
        assert_near("place", &ours.translation.to_array(), &place[3][..3], 1e-6, &case);
        assert_eq!(ours.scale, place[3][3], "{case}");
    }
    put(PLAYER, 0, before);
}

/// The axes without what is behind them.
fn masked(rows: [[f32; 4]; 3]) -> [[f32; 4]; 3] {
    rows.map(|[x, y, z, _]| [x, y, z, 0.0])
}
