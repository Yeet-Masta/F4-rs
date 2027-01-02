//! What people do for single steps: each function of the game runs with stand-ins for what it asks others to do.

use std::ffi::c_void;

use f4_ai::packages::{
    made::{Caution, Eviction},
    old::{
        aside::{ArmorUse, Diver, Leader, Room, Seeker, StepAside, clear_power_armor_exit, surface, wait_for_room},
        deeds::{Deed, Remark, Retreat, Walk},
        warn::{Patience, Settlement, TakeBack, Victim, Warned, warn},
        watch_fight::{Onlooker, watch_fight},
    },
    rules::kind::Kind,
    tree::guard::{Stage, Way, WayId},
};
use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    spectacle,
    stage::{
        ME, Object, PEOPLE, PLAYER, World, apply, call, chance, key, one_of, position, read, room, seeds, stage,
        things, write,
    },
    stubs::{Call, answer, calls, fake, pointing, reset, stub, stubs, with_stubs},
};

/// Functions of a made-up class. Their numbers stand for no address.
pub mod own {
    pub const GET_UP: usize = 1;
    pub const SET_WEAPON_STATE: usize = 2;
    pub const IS_THERE: usize = 3;
    pub const POSTURE: usize = 4;
    pub const FIND_WARPER: usize = 5;
    pub const WARP: usize = 6;
    pub const DRAW_WEAPON: usize = 7;
    pub const IS_DEAD: usize = 8;
    pub const PUT_PACKAGE: usize = 9;
    pub const IS_IN_FIGHT: usize = 10;
    pub const FLEE: usize = 11;
    pub const CASTER: usize = 12;
}

pub const GO_ON: usize = 0x1_40e2_a800;
pub const END_INTERRUPTION: usize = 0x1_40d8_92e0;
pub const END_SHORT_INTERRUPTION: usize = 0x1_40e7_2c50;
pub const FIND_TARGET: usize = 0x1_40e6_fe70;
pub const FIND_PLACE: usize = 0x1_40e2_9280;
pub const SET_OUT: usize = 0x1_40e2_d190;
pub const ANIMATE: usize = 0x1_40e3_bc40;
pub const TAKE_TARGET: usize = 0x1_40e2_a2a0;
pub const RUNNING_PACKAGE: usize = 0x1_40e2_a710;
pub const IS_ON_WAY: usize = 0x1_40da_f800;
pub const IS_WAY_DONE: usize = 0x1_40da_f7c0;
pub const HAS_WAY_FAILED: usize = 0x1_40da_f860;
pub const HALT: usize = 0x1_40da_eda0;
pub const SAY: usize = 0x1_40e3_a4d0;
pub const SET_PACE: usize = 0x1_40e2_2fe0;
pub const RETREAT: usize = 0x1_40da_e680;
pub const WALK: usize = 0x1_40da_e310;
pub const BUILD_WALK: usize = 0x1_40da_f050;
pub const WATCH: usize = 0x1_40e4_5250;
pub const STOP_WATCHING: usize = 0x1_40e4_54a0;
pub const PLAY_ACTION: usize = 0x1_40f9_21f0;
pub const IS_BUSY_WITH_OTHER: usize = 0x1_4081_1870;
pub const STOP_IDLE: usize = 0x1_40e3_58c0;
pub const TAKE: usize = 0x1_40e3_52d0;
pub const TURN: usize = 0x1_40da_e940;
pub const TRAVEL: usize = 0x1_40e2_ad80;
pub const FOLLOW: usize = 0x1_40e2_a9e0;
pub const FIGHT: usize = 0x1_40df_ed60;
pub const USES_FURNITURE: usize = 0x1_40d7_9b00;
pub const IS_MOVING: usize = 0x1_424c_bac0;
pub const HAS_TAKEN: usize = 0x1_40e2_a210;
pub const FACES_PLAYER: usize = 0x1_40d7_3430;
pub const THEFTS: usize = 0x1_4008_b7d0;
pub const PACKAGE_BEFORE: usize = 0x1_4008_b6a0;
pub const HOLD_LOOK: usize = 0x1_40da_fb70;
pub const RELEASE_LOOK: usize = 0x1_40da_fed0;
pub const CURRENT_WAY: usize = 0x1_40da_e8e0;
pub const MARK_PACKAGE: usize = 0x1_4071_7d00;
pub const MOVER: usize = 0x1_40da_dbf0;
pub const CAN_BREATHE: usize = 0x1_40d7_18d0;
pub const ARMOR_STATE: usize = 0x1_4009_9c90;
pub const FOLLOWS: usize = 0x1_40da_6f10;
pub const CHOOSE_PACKAGE: usize = 0x1_40e2_8f80;
pub const LOOK_AT: usize = 0x1_40e6_2ec0;
pub const STOP_LOOKING: usize = 0x1_40e4_5650;
pub const KEEP_TALKING: usize = 0x1_40e2_aaa0;
pub const AIM: usize = 0x1_40e4_6aa0;
pub const NOTICE: usize = 0x1_40da_a730;
pub const GUARD_THING: usize = 0x1_4009_75b0;
pub const LEAVE_ARMOR: usize = 0x1_409c_ee60;

/// Who takes the place of others in these tests.
const OTHERS: &[(usize, *const c_void)] = stubs! {
    0x1_40e2_a800 0x1_40d8_92e0 0x1_40e7_2c50 0x1_40e6_fe70 0x1_40e2_a710 0x1_40da_f800 0x1_40da_f7c0
    0x1_40da_f860 0x1_40da_eda0 0x1_40e3_a4d0 0x1_40e2_2fe0 0x1_40e4_5250 0x1_40e4_54a0
    0x1_40f9_21f0 0x1_4081_1870 0x1_40e3_58c0 0x1_40e3_52d0 0x1_40da_e940 0x1_40e2_ad80 0x1_40e2_a9e0 0x1_40df_ed60
    0x1_40d7_9b00 0x1_424c_bac0 0x1_40e2_a210 0x1_40e2_a1f0 0x1_40d7_3430 0x1_4008_b7d0 0x1_4008_b6a0 0x1_40da_fb70
    0x1_40da_fed0 0x1_4071_7d00 0x1_40da_dbf0 0x1_40d7_18d0 0x1_4009_9c90 0x1_409c_ee60 0x1_40d7_1b70
    0x1_424c_28b0 0x1_4016_a990 0x1_4016_a880 0x1_4006_b2a0 0x1_403f_a2b0 0x1_40f0_abb0 0x1_40f5_01a0
    0x1_40d8_9db0 0x1_4040_f290 0x1_40da_f770 0x1_409c_cb90
};

/// The stand-ins that need more than to write down their arguments.
pub mod instead {
    use std::sync::Mutex;

    use super::*;
    use crate::stage::lock;

    /// Where the last way leads, and how near is near enough.
    pub static GOAL: Mutex<([f32; 3], f32)> = Mutex::new(([0.0; 3], 0.0));
    /// The height of the water, the hour, how fast time goes, and the position that is found.
    pub static NUMBERS: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);
    pub static FOUND: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

    pub extern "win64" fn location_of(_: Object, location: Object, _: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        location
    }
    pub extern "win64" fn build_walk(_: Object, _: Object, position: &[f32; 3], _: Object, _: Object, radius: f32) {
        *lock(&GOAL) = (*position, radius);
    }
    pub extern "win64" fn water_height(_: Object) -> f32 {
        lock(&NUMBERS)[0]
    }
    pub extern "win64" fn hour(_: Object) -> f32 {
        lock(&NUMBERS)[1]
    }
    pub extern "win64" fn time_scale(_: Object) -> f32 {
        lock(&NUMBERS)[2]
    }
    pub extern "win64" fn position_on_actor(person: Object) -> Object {
        person + 0xd0
    }
    pub extern "win64" fn find_position(
        _: Object,
        _: Object,
        _: Object,
        _: Object,
        reach: f32,
        found: &mut [f32; 3],
    ) -> bool {
        assert_eq!(reach, 200.0);
        *found = *lock(&FOUND);
        true
    }
    /// Gives no way for who has none, and otherwise one that the test made.
    pub extern "win64" fn current_way(_: Object, way: &mut Object) -> bool {
        *way = lock(&WAY).unwrap_or(0);
        if *way != 0 {
            write(*way, 8, read::<u32>(*way, 8) + 1);
        }
        *way != 0
    }
    pub static WAY: Mutex<Option<Object>> = Mutex::new(None);
    pub extern "win64" fn is_valid_way(_: Object) -> bool {
        true
    }
    /// Turns a direction by an angle.
    pub extern "win64" fn rotation(_: Object, angles: &mut [f32; 3]) {
        *angles = *lock(&FOUND);
    }
    /// What the last one who began to flee was told: from whom, two switches, whether from a fight, a room, a refuge, and
    /// two distances.
    pub type Told = (Object, [bool; 3], [Object; 2], [f32; 2]);
    pub static FLIGHT: Mutex<Option<Told>> = Mutex::new(None);
    pub extern "win64" fn flee(
        _: Object,
        danger: Object,
        is_first: bool,
        knows_danger: bool,
        is_from_fight: bool,
        room: Object,
        refuge: Object,
        distance: f32,
        refuge_distance: f32,
    ) {
        let switches = [is_first, knows_danger, is_from_fight];
        *lock(&FLIGHT) = Some((danger, switches, [room, refuge], [distance, refuge_distance]));
        stub::<{ own::FLEE }>(0, 0, 0, 0, 0, 0, 0, 0);
    }
    /// Where the person looks.
    pub static HEADING: Mutex<f32> = Mutex::new(0.0);
    pub extern "win64" fn heading(_: Object) -> f32 {
        *lock(&HEADING)
    }
    /// Gives something that stands for how somebody usually moves.
    pub extern "win64" fn usual(_: Object, usual: &mut Object) {
        let object = fake(4, &[]);
        write(object, 8, 1_u32);
        *usual = object;
    }
    /// Notes the request for a way, and keeps it for the test.
    pub extern "win64" fn set_out<const AT: usize>(person: Object, request: &Object) -> usize {
        write(*request, 8, read::<u32>(*request, 8) + 1);
        stub::<AT>(person, *request, 0, 0, 0, 0, 0, 0)
    }
}

pub fn all_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    let special = [
        (RETREAT, it::set_out::<RETREAT> as *const c_void),
        (WALK, it::set_out::<WALK> as *const c_void),
        (0x1_40da_f5f0, it::usual as *const c_void),
        (0x1_40da_f470, it::usual as *const c_void),
        (0x1_40d7_0650, it::rotation as *const c_void),
        (FOLLOWS, stub::<FOLLOWS> as *const c_void),
        (TAKE_TARGET, pointing::<TAKE_TARGET> as *const c_void),
        (0x1_4076_8570, it::location_of as *const c_void),
        (BUILD_WALK, it::build_walk as *const c_void),
        (0x1_4041_0b80, it::water_height as *const c_void),
        (0x1_40d1_dae0, it::hour as *const c_void),
        (0x1_40d1_dc90, it::time_scale as *const c_void),
        (0x1_40d7_04e0, it::position_on_actor as *const c_void),
        (0x1_4076_8c10, it::find_position as *const c_void),
        (CURRENT_WAY, it::current_way as *const c_void),
        (0x1_424c_2a70, it::is_valid_way as *const c_void),
    ];
    OTHERS.iter().copied().chain(special).collect()
}

/// The parts of the person that the game looks at closely.
pub struct Me {
    pub object: Object,
    pub process: Object,
    pub high: Object,
}

/// Lets the person have a made-up class and process for a test, as these functions call others through it.
pub fn as_made_up(action: impl FnOnce(&Me)) {
    /// What changes in the person, besides what each test sets.
    const CHANGED: [usize; 5] = [0, 0x58, 0x128, 0x300, 0x418];

    let object = things().objects[ME];
    let functions = [
        (0x7c8, stub::<{ own::GET_UP }> as *const c_void),
        (0x7d0, stub::<{ own::PUT_PACKAGE }> as *const c_void),
        (0x7c0, instead::flee as *const c_void),
        (0x7f0, stub::<{ own::IS_IN_FIGHT }> as *const c_void),
        (0x600, stub::<{ own::IS_DEAD }> as *const c_void),
        (0x308, stub::<0x1_5000_0004> as *const c_void),
        (0x290, stub::<0x1_5000_0005> as *const c_void),
        (0x3e0, stub::<{ own::CASTER }> as *const c_void),
        (0x638, instead::heading as *const c_void),
        (0x648, stub::<{ own::DRAW_WEAPON }> as *const c_void),
    ];
    let state = [
        (0x110, stub::<{ own::SET_WEAPON_STATE }> as *const c_void),
        (0x120, stub::<{ own::POSTURE }> as *const c_void),
    ];
    let old = CHANGED.map(|at| read::<Object>(object, at));
    let (class, state_class): (Object, Object) = (read(fake(1, &functions), 0), read(fake(1, &state), 0));
    let (process, high) = (room(0x40), room(0xb8));
    write(process, 0, [room(1), room(0x98), high]);
    write(object, 0, class);
    write(object, 0x128, state_class);
    write(object, 0x300, process);
    write(object, 0x418, room(0x80));
    action(&Me { object, process, high });
    for (at, value) in CHANGED.into_iter().zip(old) {
        write(object, at, value);
    }
}

pub fn vector(position: [f32; 3]) -> Vec3 {
    Vec3::from_array(position)
}

/// What a call of the game means, if it is something that somebody does.
pub fn deed(call: &Call) -> Option<Deed> {
    let [_, second, third, fourth, fifth, ..] = call.arguments;
    let person = |object: Object| key(things().place_of(object));
    Some(match call.function {
        GO_ON => Deed::GoOn(third as i32),
        END_INTERRUPTION => Deed::EndInterruption,
        END_SHORT_INTERRUPTION => Deed::EndShortInterruption,
        MARK_PACKAGE => Deed::MarkPackage,
        FIND_TARGET => Deed::FindTarget,
        FIND_PLACE => Deed::FindPlace,
        SET_OUT => Deed::SetOut,
        ANIMATE if third as u32 == 0x81 => Deed::Run,
        TAKE_TARGET => Deed::TakeTarget(things().key_of_handle(call.pointed).unwrap()),
        WATCH => Deed::Watch(person(third)),
        LOOK_AT if fifth == 0 => Deed::StopLooking,
        LOOK_AT => Deed::LookAt(person(fifth)),
        STOP_LOOKING => Deed::StopLooking,
        KEEP_TALKING => Deed::KeepTalking((second != 0).then(|| person(second))),
        AIM => Deed::AimAt(person(third)),
        NOTICE => Deed::Notice(person(second)),
        own::DRAW_WEAPON if second as u8 != 0 => Deed::DrawWeapon,
        own::DRAW_WEAPON => Deed::LowerWeapon,
        STOP_WATCHING => Deed::StopWatching,
        HOLD_LOOK => Deed::HoldLook,
        RELEASE_LOOK => Deed::ReleaseLook,
        TURN => Deed::TurnTo(things_position(PLAYER)),
        SAY => {
            let remark = match (third as u32, fourth as u32) {
                (7, _) => Remark::ObservesCombat,
                (3, 0x31) => Remark::Pickpocket,
                (3, 0x2e) => Remark::Theft,
                (3, 0x39) => Remark::Trespass,
                other => panic!("nobody says {other:x?}"),
            };
            Deed::Say(remark, person(fifth))
        }
        PLAY_ACTION => Deed::Gesture,
        TAKE => Deed::Take(key(PLAYER)),
        STOP_IDLE => Deed::StopIdle,
        SET_PACE if second as u16 == 0x80 => Deed::Run,
        HALT => Deed::Halt,
        LEAVE_ARMOR => Deed::LeavePowerArmor,
        own::GET_UP => Deed::GetUp,
        own::SET_WEAPON_STATE => Deed::PutWeaponAway,
        TRAVEL => Deed::Travel { runs: fifth as u32 == 0x81 },
        FOLLOW => Deed::Follow,
        FIGHT => Deed::Fight(person(second)),
        _ => return None,
    })
}

fn things_position(place: usize) -> Vec3 {
    vector(read(things().objects[place], 0xd0))
}

/// What the game wants to do, without what only reads something.
pub fn deeds(calls: &[Call]) -> Vec<Deed> {
    calls.iter().filter_map(deed).collect()
}

/// A way that the game asked for, as far as ours says something about it.
fn retreat(request: Object) -> Retreat {
    const USUAL: usize = 0x100;
    const HAS_POINT_TO_FACE: u8 = 8;
    let nodes: Object = read(request, 0x98);
    let faces = read::<u8>(request, 0x83) & HAS_POINT_TO_FACE != 0;
    Retreat {
        distance: read(request, 0x140),
        radius: read(request, 0x8c),
        hazards: if nodes == 0 { Vec::new() } else { spectacle::hazards(nodes) },
        faces: faces.then(|| vector(read(request, 0x48))),
        runs: read::<Object>(request, USUAL) != 0,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_watch_fights_the_same() {
    const WATCH_FIGHT: usize = 0x1_40e3_abd0;
    const SET_SEED: usize = 0x1_41b1_2b10;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    const IS_SPEAKING: usize = 0x570;
    let mut game = stage();
    let caution = Caution::default();
    let (mut ways, mut ends) = (0, 0);
    with_stubs(&mut game, &all_stubs(), |game| {
        as_made_up(|me| {
            for seed in seeds(300) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                let (mut ours, package) = (spectacle::ours(), super::stage::package(game, Kind::Spectator.number()));
                let mut dice = Random::new(seed);
                call!(game, SET_SEED, fn(u32), seed);
                for step in 0..40 {
                    world.change(&mut random);
                    // The made-up class cannot say that its person is dead.
                    (world.has_process, world.things[ME].life) = (true, f4_ai::life::LifeState::Alive);
                    apply(&world);
                    write(me.object, 0x300, me.process);
                    reset();
                    let attacker = 2 + random.below(PEOPLE as u32 - 2) as usize;
                    if !world.things[attacker].is_gone && (step == 0 || chance(&mut random, 8)) {
                        spectacle::watch(game, package, attacker);
                        ours.watch(key(attacker), world.milliseconds, &world, &caution);
                    }
                    let (is_on_way, is_speaking) = (chance(&mut random, 3), chance(&mut random, 3));
                    let seconds = random.between(0.0, 3.0);
                    answer(RUNNING_PACKAGE, package);
                    answer(IS_ON_WAY, is_on_way.into());
                    write(me.high, IS_SPEAKING, is_speaking);
                    write(FRAME_SECONDS, 0, seconds);
                    calls();
                    call!(game, WATCH_FIGHT, fn(Object, Object), me.process, me.object);
                    let calls = calls();
                    let mut theirs = deeds(&calls);
                    if let Some(call) = calls.iter().find(|call| call.function == RETREAT) {
                        let place = theirs.iter().position(|deed| *deed == Deed::Run).unwrap() + 1;
                        theirs.insert(place, Deed::Retreat(retreat(call.arguments[1])));
                        ways += 1;
                    }
                    ends += usize::from(theirs.last() == Some(&Deed::EndInterruption));
                    let position = world.things[ME].position;
                    let now = world.milliseconds;
                    let onlooker = Onlooker { person: key(ME), position, is_on_way, is_speaking, seconds, now };
                    let deeds = watch_fight(&mut ours, &onlooker, &mut world.clone(), &mut dice, &caution);
                    assert_eq!(deeds, theirs, "seed {seed}, step {step}");
                    assert_eq!(ours.sought_way_at, spectacle::theirs(package).sought_way_at);
                }
            }
        });
    });
    assert!(ways > 500 && ends > 500, "{ways} {ends}");
}

/// Our person who steps aside.
struct Ours {
    target: Option<ReferenceKey>,
    /// Whom they find as their target.
    found: Option<ReferenceKey>,
    way: Option<Way>,
    deeds: Vec<Deed>,
}

/// The number of a way that ours asks for.
const OWN_WAY: WayId = WayId(7);

impl Seeker for Ours {
    fn act(&mut self, deed: Deed) {
        if deed == Deed::FindTarget {
            self.target = self.found;
        }
        self.deeds.push(deed);
    }
    fn target(&self) -> Option<ReferenceKey> {
        self.target
    }
    fn way(&self) -> Option<Way> {
        self.way
    }
    fn retreat(&mut self, retreat: Retreat) -> WayId {
        self.deeds.push(Deed::Retreat(retreat));
        OWN_WAY
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_step_aside_the_same() {
    const STEP_ASIDE: usize = 0x1_40e5_b800;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    const WAIT: usize = 0x2d8;
    const WAY: usize = 0x4d0;
    const TARGET: usize = 0xbc;
    /// The game finds the target that the test chose.
    extern "win64" fn find_target(process: Object, _: Object) -> bool {
        calls_note(FIND_TARGET);
        write(process, TARGET, *super::stage::lock(&FOUND_TARGET));
        true
    }
    static FOUND_TARGET: std::sync::Mutex<u32> = std::sync::Mutex::new(0);

    let mut game = stage();
    let room_around = Room::default();
    let (mut ways, mut ends) = (0, 0);
    let mut stand_ins = all_stubs();
    stand_ins.push((FIND_TARGET, find_target as *const c_void));
    with_stubs(&mut game, &stand_ins, |game| {
        as_made_up(|me| {
            for seed in seeds(4000) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                let mut close = |place: usize| world.things[place].position *= 0.05;
                (0..PEOPLE).for_each(&mut close);
                apply(&world);
                write(me.object, 0x300, me.process);
                let anybody =
                    |random: &mut Random| (!chance(random, 4)).then(|| 1 + random.below(PEOPLE as u32 - 1) as usize);
                let (target, found) = (anybody(&mut random), anybody(&mut random));
                let handle = |place: Option<usize>| place.map_or(0, |place| things().handles[place]);
                write(me.process, TARGET, handle(target));
                *super::stage::lock(&FOUND_TARGET) = handle(found);
                let stage = one_of(&mut random, &[None, Some(Stage::Going), Some(Stage::Failed)]);
                let (is_own, seconds) = (chance(&mut random, 2), random.between(0.0, 1.0));
                let wait = one_of(&mut random, &[0.0, 0.0, 0.5, 3.0]);
                // A way of somebody else, or the one from before.
                let way = stage.map(|stage| Way {
                    id: if is_own { OWN_WAY } else { WayId(1) },
                    stage,
                    distance_left: 0.0,
                    is_grab: false,
                });
                let (request, other) = (fake(0x30, &[]), fake(0x30, &[]));
                write(request, 8, 100_u32);
                write(other, 8, 100_u32);
                *super::stage::lock(&instead::WAY) = way.map(|_| if is_own { request } else { other });
                let has_asked = is_own && way.is_some() || chance(&mut random, 2);
                write(me.high, WAY, if has_asked { request } else { 0 });
                write(me.high, WAIT, wait);
                write(FRAME_SECONDS, 0, seconds);
                reset();
                answer(IS_ON_WAY, (stage.is_some()).into());
                answer(HAS_WAY_FAILED, (stage == Some(Stage::Failed)).into());

                call!(game, STEP_ASIDE, fn(Object, Object), me.process, me.object);
                let calls = calls();
                let mut theirs = deeds(&calls);
                if calls.iter().any(|call| call.function == WALK) {
                    theirs.push(Deed::Retreat(retreat(read(me.high, WAY))));
                    ways += 1;
                }
                ends += usize::from(theirs.contains(&Deed::GoOn(1)));
                let to_key = |place: Option<usize>| place.map(key);
                let mut ours = Ours { target: to_key(target), found: to_key(found), way, deeds: Vec::new() };
                let mut aside = StepAside { way: has_asked.then_some(OWN_WAY), wait };
                aside.go_on(key(ME), seconds, &world, &room_around, &mut ours);
                assert_eq!(ours.deeds, theirs, "seed {seed}: {world:?}");
                assert_eq!(aside.wait.to_bits(), read::<u32>(me.high, WAIT));
            }
        });
    });
    assert!(ways > 300 && ends > 300, "{ways} {ends}");
}

/// Notes a call of a stand-in that does more than that.
fn calls_note(function: usize) {
    assert_eq!(function, FIND_TARGET);
    stub::<FIND_TARGET>(0, 0, 0, 0, 0, 0, 0, 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_wait_as_long() {
    const WAIT: usize = 0x1_40e8_17d0;
    const NEAR: usize = 8;
    /// Where somebody has the hour when they began with a package, and with one that they do first.
    const SINCE: usize = 0x38;
    const SINCE_FIRST: usize = 0x80;
    /// Where the part for those who are near has the package that they do first.
    const FIRST: usize = 0x68;
    let mut game = stage();
    let around = Room::default();
    let mut ended = 0;
    with_stubs(&mut game, &all_stubs(), |game| {
        let mut random = Random::new(3);
        for _ in seeds(5000) {
            let hour = random.between(0.0, 24.0);
            let since = one_of(&mut random, &[hour, hour - 0.02, hour - 0.019, hour - 1.0, hour - 23.9]);
            let time_scale = one_of(&mut random, &[20.0, 20.0, 0.0, 1.0]);
            *super::stage::lock(&instead::NUMBERS) = [0.0, hour, time_scale];
            let (process, near, package) = (room(0x20), room(0x98), room(0x20));
            write(process, 0x20, package);
            let does_first = chance(&mut random, 2);
            if does_first {
                write(process, NEAR, near);
                write(near, FIRST, package);
                write(near, SINCE_FIRST, since);
            } else {
                write(process, SINCE, since);
            }
            reset();
            call!(game, WAIT, fn(Object, Object), process, 0);
            let theirs = deeds(&calls());
            let ours = wait_for_room(hour, since, time_scale, &around);
            assert_eq!(ours, theirs, "{hour} since {since}, {time_scale}");
            ended += usize::from(!ours.is_empty());
        }
    });
    assert!(ended > 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_come_up_the_same() {
    const SURFACE: usize = 0x1_40e5_aa80;
    const SWIMS: u16 = 0x400;
    const PACE: usize = 0x130;
    let mut game = stage();
    let mut appeared = 0;
    with_stubs(&mut game, &all_stubs(), |game| {
        as_made_up(|me| {
            /// A position for ways, and the angles there.
            extern "win64" fn warp(_: Object, place: &[f32; 3], _: Object) {
                *super::stage::lock(&instead::GOAL) = (*place, 0.0);
                stub::<{ own::WARP }>(0, 0, 0, 0, 0, 0, 0, 0);
            }
            let warper = fake(1, &[(8, warp as *const c_void)]);
            let controller = fake(1, &[(0x18, stub::<{ own::FIND_WARPER }> as *const c_void)]);
            let holder = room(1);
            write(holder, 0, controller);
            for seed in seeds(3000) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                apply(&world);
                write(me.object, 0x300, me.process);
                let way = one_of(&mut random, &[None, Some(Stage::Going), Some(Stage::Failed), Some(Stage::Failed)]);
                let (needs_air, follows, swims) =
                    (!chance(&mut random, 4), world.things[ME].follows(), chance(&mut random, 2));
                let height = random.between(-100.0, 900.0);
                let player = things().objects[PLAYER];
                let pace: u32 = read(player, PACE);
                write(player, PACE, pace & !0x3fff | if swims { u32::from(SWIMS) } else { 0 });
                let angle = random.between(-3.0, 3.0);
                *super::stage::lock(&instead::NUMBERS) = [height, 0.0, 0.0];
                *super::stage::lock(&instead::FOUND) = [0.0, 0.0, angle];
                reset();
                answer(CAN_BREATHE, (!needs_air).into());
                answer(IS_ON_WAY, way.is_some().into());
                answer(HAS_WAY_FAILED, (way == Some(Stage::Failed)).into());
                answer(FOLLOWS, follows.into());
                answer(MOVER, holder);
                answer(own::FIND_WARPER, warper);
                call!(game, SURFACE, fn(Object, Object), me.process, me.object);
                let calls = calls();
                let mut theirs = deeds(&calls);
                let (goal, radius) = *super::stage::lock(&instead::GOAL);
                if calls.iter().any(|call| call.function == own::WARP) {
                    theirs.insert(0, Deed::Appear(vector(goal)));
                    appeared += 1;
                }
                if calls.iter().any(|call| call.function == WALK) {
                    theirs.push(Deed::Walk(Walk { position: vector(goal), radius: Some(radius), walks: false }));
                }
                let position = |place: usize| world.things[place].position;
                let heading = Vec3::new(angle.sin(), angle.cos(), 0.0);
                let leader = follows.then_some(Leader { position: position(PLAYER), heading, swims });
                let diver = Diver { position: position(ME), needs_air, water_height: height, way, leader };
                let ours = surface(&diver);
                // How the game turns a direction is for the one who gives it here, and differs in the last bits.
                match (&ours[..], &theirs[..]) {
                    ([Deed::Appear(ours), ..], [Deed::Appear(theirs), ..]) => {
                        assert!(ours.distance(*theirs) < 0.01, "{ours} {theirs}");
                    }
                    _ => assert_eq!(ours, theirs, "seed {seed}"),
                }
                assert_eq!(ours.len(), theirs.len());
            }
        });
    });
    assert!(appeared > 100, "{appeared}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_leave_their_armor_the_same() {
    const CLEAR: usize = 0x1_40e5_b540;
    const HAS_ROOM: usize = 0x1_409c_cb90;
    let mut game = stage();
    with_stubs(&mut game, &all_stubs(), |game| {
        as_made_up(|me| {
            let mut random = Random::new(9);
            let world = World::new(&mut random);
            apply(&world);
            write(me.object, 0x300, me.process);
            for _ in seeds(500) {
                let state = random.below(8);
                let (has_room, is_done, has_failed) =
                    (chance(&mut random, 2), chance(&mut random, 3), chance(&mut random, 3));
                let request = (!chance(&mut random, 3)).then(|| fake(0x30, &[]));
                let found = position(&mut random);
                *super::stage::lock(&instead::FOUND) = found.to_array();
                *super::stage::lock(&instead::WAY) = request;
                reset();
                answer(ARMOR_STATE, state as usize);
                answer(HAS_ROOM, has_room.into());
                answer(IS_WAY_DONE, is_done.into());
                answer(HAS_WAY_FAILED, has_failed.into());
                call!(game, CLEAR, fn(Object, Object), me.process, me.object);
                let calls = calls();
                let mut theirs = deeds(&calls);
                if calls.iter().any(|call| call.function == WALK) {
                    let (goal, radius) = *super::stage::lock(&instead::GOAL);
                    assert_eq!(radius, -1.0);
                    theirs.push(Deed::Walk(Walk { position: vector(goal), radius: None, walks: true }));
                }
                let armor = match state {
                    0 | 6 | 7 => ArmorUse::Left,
                    1 | 2 => ArmorUse::Worn,
                    _ => ArmorUse::Changing,
                };
                let on_way = request.is_some() && !is_done && !has_failed;
                let ours = clear_power_armor_exit(armor, on_way, || has_room, || found);
                assert_eq!(ours, theirs, "{state}");
            }
        });
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_warn_the_same() {
    const WARN: usize = 0x1_40e5_e6f0;
    const TARGET: usize = 0xbc;
    const KIND: usize = 0x24;
    const UNTIL_WARNING: usize = 0xc8;
    const WARNINGS: usize = 0xcc;
    const TRESPASSES: u32 = 1 << 12;
    /// Whether the part for those who are near is ready for an animation.
    const IS_READY: usize = 0x571;
    let mut game = stage();
    let patience = Patience::default();
    let mut warned = 0;
    with_stubs(&mut game, &all_stubs(), |game| {
        as_made_up(|me| {
            write(me.object, 0x2d0, 0_u32);
            for seed in seeds(2000) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                apply(&world);
                write(me.object, 0x300, me.process);
                let person = 1 + random.below(PEOPLE as u32 - 1) as usize;
                if world.things[person].is_gone {
                    continue;
                }
                let kind =
                    one_of(&mut random, &[Kind::Trespass, Kind::Trespass, Kind::StealWarning, Kind::PickpocketWarning]);
                let package = super::stage::package(game, kind.number());
                assert_eq!(read::<i8>(package, KIND), kind.number());
                let is_trespassing = !chance(&mut random, 4);
                let until_warning = one_of(&mut random, &[0.0, -0.1, 3.0]);
                let warnings = random.integer_between(0, 3);
                if kind == Kind::Trespass {
                    write(package, UNTIL_WARNING, until_warning);
                    write(package, WARNINGS, warnings);
                }
                let object = things().objects[person];
                let flags: u32 = read(object, 0x43c);
                write(object, 0x43c, flags & !TRESPASSES | if is_trespassing { TRESPASSES } else { 0 });
                write(me.process, TARGET, things().handles[person]);
                let (is_busy, posture) = (chance(&mut random, 4), random.below(9));
                let is_ready = !chance(&mut random, 4);
                write(me.high, IS_READY, is_ready);
                reset();
                answer(RUNNING_PACKAGE, package);
                answer(IS_BUSY_WITH_OTHER, is_busy.into());
                answer(own::POSTURE, posture as usize);
                answer(0x1_4006_b2a0, room(0x400));
                call!(game, WARN, fn(Object, Object), me.process, me.object);
                let theirs = deeds(&calls());

                let mut eviction = Eviction { until_warning, warnings, ..Eviction::default() };
                let state = &world.things[ME];
                let lies = state.knocked_down as u8 != 0;
                let is_down = state.life == f4_ai::life::LifeState::Restrained || state.is_paralyzed || lies;
                let can_gesture = is_ready && !is_busy && matches!(posture, 0 | 3 | 7) && !is_down;
                let warned_person = Warned { person: key(person), is_trespassing };
                let of_trespasser = (kind == Kind::Trespass).then_some(&mut eviction);
                let ours = warn(Some(kind), of_trespasser, warned_person, key(PLAYER), can_gesture, &patience);
                assert_eq!(ours, theirs, "seed {seed}: {kind:?}, posture {posture}, {state:?}");
                if kind == Kind::Trespass {
                    assert_eq!(eviction.until_warning, read::<f32>(package, UNTIL_WARNING));
                    assert_eq!(eviction.warnings, read::<i32>(package, WARNINGS));
                    warned += usize::from(ours.contains(&Deed::Gesture));
                }
            }
        });
    });
    assert!(warned > 50, "{warned}");
}

/// The game's list of the crimes that somebody knows of, from their kinds, and the crimes in it.
fn known_crimes(game: &Game, kinds: &[u32]) -> (Object, Vec<Object>) {
    const KIND: usize = 4;
    const TAKE_MEMORY: usize = 0x1_41b0_efd0;
    const POOL: Object = 0x1_4673_4800;

    let crimes: Vec<Object> = kinds
        .iter()
        .map(|&kind| {
            let crime = room(0x20);
            write(crime, KIND, kind);
            crime
        })
        .collect();
    let list = if crimes.is_empty() { 0 } else { room(2) };
    let mut node = list;
    for (place, &crime) in crimes.iter().enumerate() {
        if place > 0 {
            // The game frees what it takes out.
            let next = call!(game, TAKE_MEMORY, fn(Object, usize, u32, bool) -> Object, POOL, 0x10, 0, false);
            write(next, 0, [0_usize; 2]);
            write(node, 8, next);
            node = next;
        }
        write(node, 0, crime);
    }
    (list, crimes)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_take_things_back_the_same() {
    const TAKE_BACK: usize = 0x1_40e5_e190;
    const TARGET: usize = 0xbc;
    const LEFT: usize = 0x2cc;
    const DISTANCE: usize = 0x344;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    /// What the game's time is at the beginning.
    const UNSET: f32 = -1.0;
    const IS_TAKEN_OVER: usize = 0x74;
    const GIVE_BACK: usize = 0x1_403f_a2b0;
    const FORGET: usize = 0x1_40f0_abb0;

    let mut game = stage();
    let patience = Patience::default();
    let (mut settled, mut fights) = (0, 0);
    with_stubs(&mut game, &all_stubs(), |game| {
        as_made_up(|me| {
            for seed in seeds(3000) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                apply(&world);
                write(me.object, 0x300, me.process);
                let mut one_in = |count| chance(&mut random, count);
                let (uses_furniture, is_there, faces_player, is_moving, follows_after, has_taken) =
                    (one_in(3), !one_in(4), !one_in(4), one_in(3), one_in(3), one_in(3));
                let target = (!one_in(4)).then(|| 1 + random.below(super::stage::COUNT as u32 - 1) as usize);
                let target = target.filter(|&place| !world.things[place].is_gone);
                let seconds = random.between(0.0, 2.0);
                let left = one_of(&mut random, &[None, Some(0.5), Some(9.0), Some(1.0)]);
                let distance_squared_to_player = one_of(&mut random, &[249_999.0, 250_000.0, 250_001.0]);
                // The kinds of crimes that they know of, by their numbers.
                let crimes: Vec<u32> = (0..random.below(4)).map(|_| random.below(5)).collect();
                let knows_theft = crimes.iter().any(|&kind| kind <= 1);
                let (list, objects) = known_crimes(game, &crimes);
                let package = fake(0x20, &[(0x260, stub::<{ own::IS_THERE }> as *const c_void)]);
                let before = fake(0x20, &[]);
                write(before, 0x24, if follows_after { 4_u8 } else { 6 });
                write(me.process, TARGET, target.map_or(0, |target| things().handles[target]));
                write(me.high, LEFT, left.unwrap_or(UNSET));
                write(me.high, DISTANCE, distance_squared_to_player);
                write(FRAME_SECONDS, 0, seconds);
                reset();
                for (question, is_so) in [
                    (USES_FURNITURE, uses_furniture),
                    (own::IS_THERE, is_there),
                    (FACES_PLAYER, faces_player),
                    (IS_MOVING, is_moving),
                    (HAS_TAKEN, has_taken),
                ] {
                    answer(question, is_so.into());
                }
                answer(RUNNING_PACKAGE, package);
                answer(THEFTS, list);
                answer(PACKAGE_BEFORE, before);
                call!(game, TAKE_BACK, fn(Object, Object), me.process, me.object);
                let calls = calls();
                let theirs = deeds(&calls);
                let count = |function| calls.iter().filter(|call| call.function == function).count();

                let victim = Victim {
                    uses_furniture,
                    target: target.map(|place| (key(place), place < PEOPLE)),
                    is_there,
                    distance_squared_to_player,
                    faces_player,
                    is_moving,
                    knows_theft,
                    follows_after,
                    seconds,
                };
                let mut take = TakeBack { left, has_taken };
                let (ours, settlement) = take.go_on(&victim, (key(PLAYER), world.things[PLAYER].position), &patience);
                assert_eq!(ours, theirs, "seed {seed}: {victim:?}");
                assert_eq!(take.left.unwrap(), read::<f32>(me.high, LEFT));
                let is_remembered = objects.iter().any(|&crime| read(crime, IS_TAKEN_OVER));
                assert_eq!(settlement == Settlement::Remembers, is_remembered);
                let thefts = crimes.iter().filter(|&&kind| kind <= 1).count();
                let expected = if settlement == Settlement::Settled { thefts } else { 0 };
                assert_eq!((count(GIVE_BACK), count(FORGET)), (expected, expected), "seed {seed}");
                settled += expected;
                fights += usize::from(is_remembered);
            }
        });
    });
    assert!(settled > 100 && fights > 100, "{settled} {fights}");
}
