//! An actor in the game who knows nothing but their cover and one enemy. Everything that the game asks them is answered from
//! here.

use std::{
    ffi::c_void,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_ai::combat::cover::{Side, Stance};
use f4_oracle::{game::Game, records::GameForm};
use glam::Vec3;

use crate::room;

/// What the actor and the enemy are like.
#[derive(Clone, Copy, Debug)]
pub struct Answers {
    pub enemy: Vec3,
    pub eye_height: f32,
    pub looks_here: bool,
    pub stands: (Stance, Side),
    pub height: f32,
    /// Half of their width, and how long they are in front.
    pub half_width: f32,
    pub length: f32,
    pub reach: f32,
    pub can_hit: bool,
    /// The angles that the game has set.
    pub angles: Option<[f32; 2]>,
}

static ANSWERS: Mutex<Answers> = Mutex::new(Answers {
    enemy: Vec3::ZERO,
    eye_height: 0.0,
    looks_here: false,
    stands: (Stance::Standing, Side::Left),
    height: 0.0,
    half_width: 0.0,
    length: 0.0,
    reach: 0.0,
    can_hit: false,
    angles: None,
});

pub fn answers() -> Answers {
    *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn set_answers(answers: Answers) {
    *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = answers;
}

/// `CombatUtilities::CalculateAnticipatedLocation`.
unsafe extern "win64" fn anticipate(_: usize, _: f32, place: *mut [f32; 3]) {
    // SAFETY: the game gives room for a place.
    unsafe { *place = answers().enemy.into() };
}

/// `CombatState::GetTargetLocation`. It gives a place that stays, so this leaks a few bytes.
extern "win64" fn enemy_place(_: usize) -> *const [f32; 3] {
    Box::leak(Box::new(answers().enemy.to_array()))
}

/// `Actor::IsPointInAimCone`.
extern "win64" fn looks_here(_: usize, _: usize, _: f32) -> bool {
    answers().looks_here
}

extern "win64" fn eye_height(_: usize) -> f32 {
    answers().eye_height
}

/// `Actor::GetFullStance`.
unsafe extern "win64" fn stance(_: usize, stance: *mut [u8; 3]) -> *mut [u8; 3] {
    let (stands, side) = answers().stands;
    // SAFETY: the game gives room for a stance.
    unsafe { *stance = [stands as u8, 1, u8::from(side == Side::Left)] };
    stance
}

extern "win64" fn yes(_: usize) -> bool {
    true
}

/// `Actor::GetSneakHeight`.
extern "win64" fn height(_: usize, _: bool) -> f32 {
    answers().height
}

/// `Actor::GetWidth`.
extern "win64" fn width(_: usize) -> f32 {
    answers().half_width * 2.0
}

/// `Actor::GetForwardLength`.
extern "win64" fn length(_: usize) -> f32 {
    answers().length
}

/// `Actor::GetRadius`, which is another one.
extern "win64" fn radius(_: usize) -> f32 {
    answers().length
}

/// `Actor::GetRangedWeaponEquipIndex`.
unsafe extern "win64" fn weapon(_: usize, index: *mut u32) -> *mut u32 {
    // SAFETY: the game gives room for a number.
    unsafe { *index = 0 };
    index
}

/// `Actor::GetFireLocationHorizontalOffset`.
extern "win64" fn reach(_: usize, _: u32, _: usize) -> f32 {
    answers().reach
}

/// The check of an aim controller whether a place will do.
extern "win64" fn can_hit(_: usize, _: usize, _: usize) -> bool {
    answers().can_hit
}

/// `Actor::SetMaximumAimHeadingAngles`.
extern "win64" fn set_angles(_: usize, left: f32, right: f32) {
    set_answers(Answers { angles: Some([left, right]), ..answers() });
}

/// The only actor, for who asks by a handle.
static ACTOR: AtomicUsize = AtomicUsize::new(0);

/// `BSPointerHandleManagerInterface::GetSmartPointer`.
unsafe extern "win64" fn by_handle(_: usize, found: *mut usize) -> bool {
    /// Where an actor counts its users. The game takes one away when it is through.
    const USERS: usize = 0x28;
    let actor = ACTOR.load(Ordering::Relaxed);
    // SAFETY: the game gives room for an address, and the actor is there.
    unsafe {
        std::ptr::with_exposed_provenance_mut::<u32>(actor + USERS).write(9);
        *found = actor;
    }
    true
}

/// Lets the game ask here.
pub fn prepare(game: &mut Game) {
    // SAFETY: the signatures are those of the original.
    unsafe {
        game.replace(0x1_4002_3740, by_handle as *const c_void);
        game.replace(0x1_410b_2710, anticipate as *const c_void);
        game.replace(0x1_4108_d7a0, enemy_place as *const c_void);
        game.replace(0x1_40da_b700, looks_here as *const c_void);
        game.replace(0x1_40db_8e40, stance as *const c_void);
        game.replace(0x1_40d8_6eb0, yes as *const c_void);
        game.replace(0x1_40d8_6930, height as *const c_void);
        game.replace(0x1_40d8_6590, width as *const c_void);
        game.replace(0x1_40d8_6660, length as *const c_void);
        game.replace(0x1_40d8_64d0, radius as *const c_void);
        game.replace(0x1_40df_ff60, weapon as *const c_void);
        game.replace(0x1_40e0_4a80, reach as *const c_void);
        game.replace(0x1_40db_7670, set_angles as *const c_void);
    }
}

/// Room for an object whose functions are all the same one.
fn object(size: usize, function: usize) -> *mut u8 {
    let object = Box::leak(room(size)).as_mut_ptr().cast::<u8>();
    let functions = vec![function; 64].leak().as_ptr().expose_provenance();
    // SAFETY: there is room for the address.
    unsafe { object.cast::<usize>().write(functions) };
    object
}

/// Makes the actor. They are never freed.
pub fn actor() -> usize {
    const CONTROLLER: usize = 0x328;
    const STATE: usize = 0x48;
    const AIM: usize = 0xb0;
    const TARGET: usize = 0x180;
    /// Where the state says that the target is known, and suspected.
    const KNOWS: usize = 0x22;
    /// Where the part of an actor is that knows how high their eyes are.
    const MOVEMENT: usize = 0x128;
    const AIM_FLAGS: usize = 0x34;
    const AIMS_AT_TARGET: u32 = 1 << 7;
    let target = object(0x600, 0);
    let aim = object(0x100, can_hit as *const () as usize);
    let (actor, controller, state) = (object(0x600, 0), object(0x300, 0), object(0x200, 0));
    // SAFETY: there is room for all of this.
    unsafe {
        let eyes = object(8, eye_height as *const () as usize).cast::<usize>().read();
        target.add(MOVEMENT).cast::<usize>().write(eyes);
        aim.add(AIM_FLAGS).cast::<u32>().write(AIMS_AT_TARGET);
        state.add(KNOWS).cast::<[u8; 2]>().write([1, 1]);
        controller.add(STATE).cast::<usize>().write(state.expose_provenance());
        controller.add(AIM).cast::<usize>().write(aim.expose_provenance());
        controller.add(TARGET).cast::<usize>().write(target.expose_provenance());
        actor.add(CONTROLLER).cast::<usize>().write(controller.expose_provenance());
    }
    ACTOR.store(actor.expose_provenance(), Ordering::Relaxed);
    actor.expose_provenance()
}

/// Lets an actor stand like this, where the game has it among other bits.
pub fn set_stance(actor: usize, stance: Option<Stance>) {
    const STATE: usize = 0x134;
    let bits = stance.map_or(0, |stance| (stance as u32) << 11);
    // SAFETY: the actor is one of ours.
    unsafe { std::ptr::with_exposed_provenance_mut::<u32>(actor + STATE).write(bits) };
    // SAFETY: as above.
    assert_eq!(unsafe { GameForm { address: actor }.get::<u32>(STATE) }, bits);
}
