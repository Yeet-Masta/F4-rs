//! What graphs know about somebody from the start.

use std::{cell::RefCell, collections::BTreeMap, f32::consts::PI, ffi::c_void};

use f4_core::random::Random;
use f4_gameplay::graphs::{Moving, parts::View, start::Build};
use f4_oracle::{game::game, numbers::same, shading::Memory};

use super::{
    Replaced, channels,
    original::{Address, Text, functions},
};

thread_local! {
    static SOMEBODY: RefCell<Option<(Build, Moving)>> = const { RefCell::new(None) };
    /// What the game has set, by the addresses of the names.
    static TOLD: RefCell<Vec<(Address, u32)>> = const { RefCell::new(Vec::new()) };
}

fn somebody<R>(question: impl FnOnce(&Build, &Moving) -> R) -> R {
    SOMEBODY.with_borrow(|somebody| {
        let (build, moving) = somebody.as_ref().expect("there is somebody");
        question(build, moving)
    })
}

extern "win64" fn scale(_: Address) -> f32 {
    somebody(|_, moving| moving.scale)
}
/// Who rides has no speed of their own, which is 0 in [`Moving`] then.
extern "win64" fn is_on_mount(_: Address) -> bool {
    false
}
extern "win64" fn speed(_: Address) -> f32 {
    somebody(|_, moving| moving.speed)
}
extern "win64" fn direction(_: Address) -> f32 {
    somebody(|_, moving| moving.direction)
}
extern "win64" fn sex(_: Address) -> u32 {
    somebody(|build, _| build.is_female.into())
}
unsafe extern "win64" fn weight(_: Address, _: Address, weight: *mut [f32; 3]) {
    // SAFETY: the game gives a place for a `NiPoint3`.
    unsafe { *weight = somebody(|build, _| build.weight) };
}
unsafe extern "win64" fn turn(_: Address, turn: *mut [f32; 3]) {
    // SAFETY: as above.
    unsafe { *turn = [0.0, 0.0, somebody(|_, moving| moving.turn)] };
}
extern "win64" fn no_perks() {}
unsafe extern "win64" fn set_bool(_: Address, name: *const Address, value: bool) {
    // SAFETY: the game gives one of its names.
    TOLD.with_borrow_mut(|told| told.push((unsafe { *name }, value.into())));
}
unsafe extern "win64" fn set_whole(_: Address, name: *const Address, value: u32) {
    // SAFETY: as above.
    TOLD.with_borrow_mut(|told| told.push((unsafe { *name }, value)));
}
unsafe extern "win64" fn set_real(_: Address, name: *const Address, value: f32) {
    // SAFETY: as above.
    TOLD.with_borrow_mut(|told| told.push((unsafe { *name }, value.to_bits())));
}

const REPLACED: [(Address, *const c_void); 10] = [
    (0x1_403f_8540, scale as *const c_void),
    (0x1_4002_4370, is_on_mount as *const c_void),
    (0x1_40e7_3970, speed as *const c_void),
    (0x1_40e7_3a10, direction as *const c_void),
    (0x1_40d7_4630, sex as *const c_void),
    (0x1_405b_a7a0, weight as *const c_void),
    (0x1_4056_0d00, no_perks as *const c_void),
    (0x1_4162_6a00, set_bool as *const c_void),
    (0x1_4162_6a10, set_real as *const c_void),
    (0x1_4162_6a20, set_whole as *const c_void),
];

/// Every variable that somebody begins with is the same, whoever they are and whatever they do.
#[test]
#[ignore = "needs the game and its files"]
fn graphs_begin_with_the_same_variables() {
    let mut game = game();
    let behaviors = game.behaviors();
    let missing = [
        "FemaleOffset",
        "bHumanoidFootIKEnable",
        "fScale",
        "iSyncForwardState",
        "iSyncStrafeState",
        "iSyncWeaponDrawState",
    ];
    let graph = channels::with_variables(behaviors, r"Actors\Character\RaiderProject.hkx", &missing);
    // SAFETY: the signatures of the game's functions, as far as they read their arguments.
    let _replaced = unsafe { Replaced::new(&mut game, &REPLACED) };
    let random = &mut Random::new(4);
    let mut actor = Memory::new();
    let mut compared = BTreeMap::new();
    for round in 0..2000 {
        const FLAGS: usize = 0x130;
        let mut moving = channels::somebody(random);
        if round % 3 == 0 {
            moving.direction = [0.0, PI, -PI, PI / 2.0, -PI / 2.0][random.below(5) as usize];
        }
        let corners = [random.unit(), random.unit(), random.unit()];
        let sum: f32 = corners.iter().sum();
        let mut is = || random.below(2) == 0;
        let build = Build {
            is_player: false,
            is_female: is(),
            weight: corners.map(|corner| corner / sum),
            is_crippled: is(),
            is_sneaking: is(),
            is_sighted: is(),
            puts_feet_down: true,
        };
        let knocked = if build.is_crippled { 7 } else { random.below(7) };
        let stance = if build.is_sneaking { 1 } else { [0, 2, 3][random.below(3) as usize] };
        let gun =
            if build.is_sighted { [6, 8][random.below(2) as usize] } else { [0, 3, 5, 7][random.below(4) as usize] };
        actor.set(FLAGS, knocked << 21);
        actor.set(FLAGS + 4, gun << 14 | stance << 11);
        actor.set(0x128, functions(&[(0x40, turn as *const c_void)]).as_ptr());
        actor.set(0x300, 1_usize);
        SOMEBODY.set(Some((build, moving)));
        TOLD.take();
        let pointer = 1_usize;
        // SAFETY: the signature of `InitializeAnimationGraphVariables`, which the game calls for the part of an actor with
        // the graph. It hands the graph on.
        unsafe {
            let tell: unsafe extern "win64" fn(Address, *const usize) -> bool = game.function(0x1_40db_b570);
            assert!(tell(actor.address() + 0x48, &raw const pointer));
        }
        let mut ours = graph.clone();
        build.tell(&mut ours, View::Outside, &moving);
        for (name, expected) in TOLD.take() {
            // SAFETY: a name of the game, which is the address of its letters.
            let name = unsafe { std::mem::transmute::<Address, Text>(name) }.read(&game);
            let value = ours.integer(&name).unwrap_or_else(|| panic!("there is no {name}")).cast_unsigned();
            let is_same = value == expected || same(f32::from_bits(value), f32::from_bits(expected));
            assert!(is_same, "{name} is {value:x} and not {expected:x}: {build:?}, {moving:?}");
            *compared.entry(name).or_insert(0) += 1;
        }
    }
    assert!(compared.len() == 20 && compared.values().all(|&count| count == 2000), "{compared:?}");
}
