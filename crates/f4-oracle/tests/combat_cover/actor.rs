//! An actor in the game who knows nothing but their cover and one enemy. Everything that the game asks them is answered from
//! here.

use std::{
    ffi::c_void,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_ai::combat::{
    cover::{Build, Side, Stance},
    state::TargetSight,
};
use f4_oracle::{game::Game, records::GameForm};
use f4_world::time::Clock;
use glam::Vec3;

use crate::{fighting::NOW, room, seekers::GameSeeker};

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
    pub build: Build,
    pub knows: Knows,
    pub can_hit: bool,
    /// The angles that the game has set.
    pub angles: Option<[f32; 2]>,
}

/// What a fighter and their group know of the enemy.
#[derive(Clone, Copy, Debug)]
pub struct Knows {
    pub suspected: Option<Vec3>,
    pub seen_by_group: Option<Vec3>,
    pub aim_offset: Vec3,
}

const NOBODY: Build = Build {
    tall: [0.0; 6],
    hovers: 0.0,
    width: 0.0,
    length: 0.0,
    speed: 0.0,
    can_lean: false,
    weapon: [0.0; 6],
    head: [None; 6],
};

static ANSWERS: Mutex<Answers> = Mutex::new(Answers {
    enemy: Vec3::ZERO,
    eye_height: 0.0,
    looks_here: false,
    stands: (Stance::Standing, Side::Left),
    height: 0.0,
    half_width: 0.0,
    length: 0.0,
    reach: 0.0,
    build: NOBODY,
    knows: Knows { suspected: None, seen_by_group: None, aim_offset: Vec3::ZERO },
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

/// What a fighter is asked when they look for cover.
mod asked {
    use super::{Vec3, answers};

    /// `Actor::GetFireLocationHorizontalOffset`, and the same for the height.
    pub unsafe extern "win64" fn weapon(_: usize, _: u32, stance: *const u8) -> f32 {
        // SAFETY: the game gives a stance.
        answers().build.weapon[usize::from(unsafe { *stance })]
    }

    /// `Actor::GetStanceLocationOffset`.
    pub unsafe extern "win64" fn head(_: usize, part: u32, stance: *const u8, place: *mut [f32; 3]) -> bool {
        assert_eq!(part, 0);
        // SAFETY: the game gives a stance, and room for a place.
        unsafe {
            let Some(head) = answers().build.head[usize::from(*stance)] else { return false };
            *place = [head; 3];
        }
        true
    }

    /// `Actor::CanEnterCover`, and whether they fly, which is a function of their class.
    pub extern "win64" fn can_lean(_: usize) -> bool {
        answers().build.can_lean
    }

    pub extern "win64" fn flies(_: usize) -> bool {
        answers().build.hovers > 0.0
    }

    /// `Actor::GetFloatHeight`.
    pub extern "win64" fn hovers(_: usize) -> f32 {
        answers().build.hovers
    }

    /// `CombatPath::CalculateSpeed`.
    pub extern "win64" fn speed(_: usize, _: u32) -> f32 {
        answers().build.speed
    }

    /// `Actor::GetStanceHeights`. The list has room for six in itself.
    pub unsafe extern "win64" fn tall(_: usize, list: *mut u8) {
        // SAFETY: the game gives such a list.
        unsafe { list.add(8).cast::<[f32; 6]>().write(answers().build.tall) };
    }

    /// `CombatState::GetTargetLastSuspectedLocation`.
    pub unsafe extern "win64" fn suspected(_: usize, place: *mut [f32; 3]) -> bool {
        let suspected = answers().knows.suspected;
        if let Some(suspected) = suspected {
            // SAFETY: the game gives room for a place.
            unsafe { *place = suspected.into() };
        }
        suspected.is_some()
    }

    /// `CombatGroup::GetTargetLastVisibleLocation`.
    pub unsafe extern "win64" fn seen_by_group(_: usize, _: usize, place: *mut [f32; 3], _: f32) -> bool {
        let seen = answers().knows.seen_by_group;
        if let Some(seen) = seen {
            // SAFETY: as above.
            unsafe { *place = seen.into() };
        }
        seen.is_some()
    }

    /// `CombatGroup::BuildTargetLastSeenLocationArray`, without anybody else.
    pub extern "win64" fn others(_: usize, _: usize, _: f32, _: usize) {}

    /// `CombatUtilities::GetTargetAttackOffset`.
    pub unsafe extern "win64" fn aim_offset(place: *mut [f32; 3], _: usize, _: u32) -> *mut [f32; 3] {
        let offset: Vec3 = answers().knows.aim_offset;
        // SAFETY: as above.
        unsafe { *place = offset.into() };
        place
    }
}

/// Lets the game make a `CombatCoverSearchData` from an actor here. The flags are what the state knows from 0x20 on.
pub fn search_data(
    game: &mut Game,
    wishes: u32,
    ranges: [[f32; 2]; 2],
    (sight, now): (&TargetSight, Clock),
    places: [Vec3; 2],
) -> GameSeeker {
    const CREATE: usize = 0x1_4100_90e0;
    const PLACE: usize = 0xd0;
    /// Where a controller has the state, the fighter and the target.
    const STATE: usize = 0x48;
    const PEOPLE: usize = 0x178;
    /// Where the state has what is known, and where and when the target was seen.
    const REPORT: usize = 0x20;
    const SEEN: usize = 0x3c;
    type Create = unsafe extern "win64" fn(*mut GameSeeker, usize, u32, *const [f32; 2], *const [f32; 2]) -> usize;
    let people = places.map(|place| {
        let person = object(0x600, asked::flies as *const () as usize);
        // SAFETY: there is room for this.
        unsafe { person.add(PLACE).cast::<[f32; 3]>().write(place.into()) };
        person.expose_provenance()
    });
    let (controller, state) = (object(0x300, 0), object(0x200, 0));
    let report = &sight.report;
    let stand_ins: [(usize, *const c_void); 11] = [
        (0x1_40e0_4a80, asked::weapon as *const c_void),
        (0x1_40e0_4b60, asked::weapon as *const c_void),
        (0x1_40e0_4ce0, asked::head as *const c_void),
        (0x1_40e0_4140, asked::can_lean as *const c_void),
        (0x1_40d8_6820, asked::hovers as *const c_void),
        (0x1_411d_ac00, asked::speed as *const c_void),
        (0x1_40d8_6c70, asked::tall as *const c_void),
        (0x1_4108_d640, asked::suspected as *const c_void),
        (0x1_4102_8af0, asked::seen_by_group as *const c_void),
        (0x1_4102_8eb0, asked::others as *const c_void),
        (0x1_410a_ed20, asked::aim_offset as *const c_void),
    ];
    let mut data = std::mem::MaybeUninit::<GameSeeker>::zeroed();
    // SAFETY: there is room for all of this, and the signatures are those of the original.
    unsafe {
        state.add(REPORT).cast::<[bool; 4]>().write([
            report.is_detected,
            report.is_lost,
            report.is_known,
            report.is_suspected,
        ]);
        state.add(SEEN).cast::<[f32; 3]>().write(sight.visible_place.into());
        state.add(SEEN + 0xc).cast::<f32>().write(NOW - sight.seen_at.elapsed(now));
        controller.add(STATE).cast::<usize>().write(state.expose_provenance());
        controller.add(PEOPLE).cast::<[usize; 2]>().write(people);
        for (address, function) in stand_ins {
            game.replace(address, function);
        }
        let create: Create = game.function(CREATE);
        create(data.as_mut_ptr(), controller.expose_provenance(), wishes, &ranges[0], &ranges[1]);
        // Others ask for one reach only.
        game.replace(0x1_40e0_4a80, reach as *const c_void);
        data.assume_init()
    }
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
    let functions = vec![function; 128].leak().as_ptr().expose_provenance();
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
