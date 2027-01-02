//! One look of somebody at somebody else, from what the two are like to what is noticed.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::detection::{
    BodyPart, FightReaction, Noise,
    cones::Gaze,
    look::{Aims, Deeds, Hints, Looker, Passing, Relation},
    sight::{FieldOfView, Lines, Obstacle, Viewer},
    survey::{Ambush, GroupKnowledge, Meeting, Perks, Quarry, Setting, Surveyor, Watcher, World},
};
use f4_core::formulas::{
    BodySize,
    perception::{Observer, Senses, Surroundings},
};
use f4_oracle::{
    assert_same,
    game::{Game, game},
    numbers::{number, same},
    stand_ins::{Kind, value},
};
use f4_world::{ReferenceKey, time::TimeStamp};
use glam::Vec3;
use proptest::{collection::vec, prelude::*, sample::select};
use slotmap::SlotMap;

use super::stage::{Actor, Object, Shared, replaced, set_player};

/// What the game's calls find in the world, and what they asked.
#[derive(Clone, Debug)]
struct Stage {
    watcher: usize,
    quarry: usize,
    meeting: Meeting,
    hostile: bool,
    reaction: FightReaction,
    visible_part: Option<BodyPart>,
    /// Where the eyes, head, torso and feet of the target are.
    parts: [Vec3; 4],
    veils: i32,
    clear: [bool; 3],
    sneak: [f32; 2],
    light: [f32; 2],
    motion: [f32; 2],
    hides_running: bool,
    /// What a line to a place meets, and what the target of the line is.
    lines: Vec<(Vec3, Option<Obstacle>, usize)>,
    passing: Vec<(usize, Passing)>,
    asked: Vec<[Vec3; 2]>,
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    action(STAGE.lock().unwrap_or_else(PoisonError::into_inner).as_mut().expect("a test has set it"))
}

const PERCEPTION: usize = 0x170 / 8;
const BLINDNESS: usize = 0x50 / 8;
const DEAFNESS: usize = 0xb0 / 8;
const INVISIBILITY: usize = 0x108 / 8;
const NIGHT_EYES: usize = 0x168 / 8;
const SNEAK: usize = 0x228 / 8;

/// Where the game keeps the list of actor values, once `Game::actor_value` has filled it.
static VALUES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The value of an actor, whose address is `owner` without the offset of the interface.
extern "win64" fn actor_value(owner: usize, info: usize) -> f32 {
    let values = VALUES.lock().unwrap_or_else(PoisonError::into_inner);
    let index = values.iter().position(|&other| other == info);
    stage(|stage| {
        let Meeting { watcher, quarry, .. } = &stage.meeting;
        let is_watcher = owner - 0x58 == stage.watcher;
        match (is_watcher, index) {
            (true, Some(PERCEPTION)) => watcher.senses.perception,
            (true, Some(BLINDNESS)) => watcher.senses.blindness,
            (true, Some(DEAFNESS)) => watcher.senses.deafness,
            (true, Some(NIGHT_EYES)) => f32::from(u8::from(watcher.has_night_eyes)),
            (false, Some(INVISIBILITY)) => quarry.invisibility.unwrap_or(200.0),
            (false, Some(SNEAK)) => quarry.sneak,
            (false, Some(value::AGILITY)) => quarry.agility,
            (false, Some(_)) => quarry.noise_factor,
            other => {
                eprintln!("the game asked for the value {other:?}");
                std::process::abort()
            }
        }
    })
}

macro_rules! answers {
    ($($name:ident() -> $type:ty = |$stage:ident| $answer:expr;)*) => {$(
        extern "win64" fn $name() -> $type {
            stage(|$stage| $answer)
        }
    )*};
}

answers! {
    nothing() -> usize = |_stage| 0;
    is_exterior() -> bool = |stage| stage.meeting.setting.is_exterior;
    is_alert() -> bool = |stage| stage.meeting.watcher.senses.alert;
    has_seen() -> bool = |stage| stage.meeting.group.has_seen;
    suspects_place() -> bool = |stage| stage.meeting.group.suspects_place;
    suspects() -> bool = |stage| stage.meeting.group.suspects;
    is_in_combat() -> bool = |stage| stage.meeting.watcher.is_in_combat;
    sleep_state() -> u32 = |stage| if stage.meeting.watcher.senses.asleep { 7 } else { 3 };
    is_inside_ambush() -> bool = |stage| stage.meeting.watcher.ambush == Ambush::Inside;
    height() -> f32 = |stage| stage.meeting.quarry.height;
    visible_part() -> u32 = |stage| stage.visible_part.map_or(0, |part| part as u32 + 1);
    is_mounted() -> bool = |stage| stage.meeting.quarry.is_mounted;
    is_running() -> bool = |stage| stage.meeting.quarry.is_running;
    is_in_power_armor() -> bool = |stage| stage.meeting.quarry.is_in_power_armor;
    speed() -> f32 = |stage| if stage.meeting.quarry.is_moving { 5.0 } else { 4.9 };
    clearness() -> f32 = |stage| stage.meeting.setting.clearness;
    veils() -> i32 = |stage| stage.veils;
    is_hostile() -> bool = |stage| stage.hostile;
    reaction() -> u32 = |stage| stage.reaction as u32;
    body_heading() -> f32 = |stage| stage.meeting.quarry.leans_to.unwrap_or(0.3);
    aim_heading() -> f32 = |stage| stage.meeting.watcher.heading;
}

extern "win64" fn yes() -> bool {
    true
}

extern "win64" fn itself(this: usize) -> usize {
    this
}

unsafe extern "win64" fn no_furniture(_process: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the caller gives the place for the result.
    unsafe { handle.write(0) };
    handle
}

unsafe extern "win64" fn instance(this: *mut [usize; 2], form: usize, _data: usize) -> *mut [usize; 2] {
    // SAFETY: the caller gives the place for the new object.
    unsafe { this.write([form, 0]) };
    this
}

unsafe extern "win64" fn eye_angles(_actor: usize, heading: *mut f32, pitch: *mut f32) {
    let gaze = stage(|stage| stage.meeting.watcher.gaze);
    // SAFETY: the caller gives the places for the results.
    unsafe {
        heading.write(gaze.heading);
        pitch.write(gaze.pitch);
    }
}

unsafe extern "win64" fn part(actor: usize, place: *mut [f32; 3], part: u32) -> *mut [f32; 3] {
    let result =
        stage(
            |stage| {
                if actor == stage.watcher { stage.meeting.watcher.gaze.eyes } else { stage.parts[part as usize - 1] }
            },
        );
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write(result.to_array()) };
    place
}

unsafe extern "win64" fn is_clear(_from: usize, _to: usize, start: &[f32; 3], end: &[f32; 3]) -> bool {
    let line = [*start, *end].map(Vec3::from_array);
    stage(|stage| {
        stage.asked.push(line);
        stage.clear[stage.asked.len() - 1]
    })
}

/// Stands in for `BGSEntryPoint::HandleEntryPoint`.
unsafe extern "win64" fn perk(entry_point: u32, _owner: usize, first: *mut f32, second: *mut f32) {
    // SAFETY: each caller puts the value there.
    unsafe {
        stage(|stage| match entry_point {
            0x39 => *second = change(stage.sneak, *second),
            0x2f => *second = change(stage.light, *second),
            0x30 => *second = change(stage.motion, *second),
            0xf => *first = f32::from(u8::from(stage.hides_running)),
            other => {
                eprintln!("the game asked about entry point {other}");
                std::process::abort()
            }
        });
    }
}

fn change([factor, bonus]: [f32; 2], value: f32) -> f32 {
    value * factor + bonus
}

/// `Actor::CalculateLOS` for a place: gives what the line met, here the number of the line.
unsafe extern "win64" fn line(_actor: usize, to: &[f32; 3], hit: *mut [f32; 3]) -> usize {
    stage(|stage| {
        let index = stage.lines.iter().position(|(place, ..)| place.to_array() == *to).expect("a place of the test");
        match stage.lines[index].1 {
            Some(obstacle) => {
                // SAFETY: the caller gives the place for the result.
                unsafe { hit.write(obstacle.place.to_array()) };
                index + 1
            }
            None => 0,
        }
    })
}

extern "win64" fn owner_of_hit(hit: usize) -> usize {
    stage(|stage| match stage.lines[hit - 1] {
        (_, Some(Obstacle { is_target: true, .. }), target) => target,
        _ => 0,
    })
}

unsafe extern "win64" fn closest_place(projectile: usize, _head: usize, _seconds: f32, place: *mut [f32; 3]) {
    let found =
        stage(|stage| stage.passing.iter().find(|(address, _)| *address == projectile).expect("a projectile").1);
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write(found.place.to_array()) };
}

extern "win64" fn projectile_loudness(projectile: usize) -> i32 {
    stage(|stage| stage.passing.iter().find(|(address, _)| *address == projectile).expect("a projectile").1.loudness)
}

/// The functions of the game that only give what the stage has.
const REPLACED: [(usize, *const c_void); 28] = [
    (0x140e0f2c0, nothing as *const c_void),
    (0x14065c2b0, is_exterior as *const c_void),
    (0x140dff2b0, is_alert as *const c_void),
    (0x1410287b0, has_seen as *const c_void),
    (0x141028db0, suspects_place as *const c_void),
    (0x141028440, suspects as *const c_void),
    (0x140e75370, no_furniture as *const c_void),
    (0x1402f7b50, instance as *const c_void),
    (0x140e39da0, is_inside_ambush as *const c_void),
    (0x140d86a10, height as *const c_void),
    (0x140daabe0, visible_part as *const c_void),
    (0x140024370, is_mounted as *const c_void),
    (0x140d72290, is_running as *const c_void),
    (0x1409cc980, is_in_power_armor as *const c_void),
    (0x140560d00, perk as *const c_void),
    (0x140128cb0, nothing as *const c_void),
    (0x14064ca90, clearness as *const c_void),
    (0x14012ad40, nothing as *const c_void),
    (0x1401b9100, veils as *const c_void),
    (0x140d91080, is_hostile as *const c_void),
    (0x1410b1af0, is_clear as *const c_void),
    (0x140da2fb0, reaction as *const c_void),
    (0x140fc91c0, yes as *const c_void),
    (0x1410b02e0, closest_place as *const c_void),
    (0x140dab180, line as *const c_void),
    (0x140408580, owner_of_hit as *const c_void),
    (0x140fce280, itself as *const c_void),
    (0x1402fad10, projectile_loudness as *const c_void),
];

/// The game's `DetectionData`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Data {
    visible_part: u32,
    time: f32,
    ambush: i32,
    size: i32,
    loudness: i32,
    light: f32,
    modified_light: f32,
    sight_range: f32,
    hearing_range: f32,
    perception: f32,
    base_perception: f32,
    blindness: f32,
    deafness: f32,
    distance: f32,
    angle: f32,
    vertical_angle: f32,
    agility: f32,
    sneak: f32,
    base_stealth: f32,
    equipped_weight: f32,
    noise_factor: f32,
    stealth: f32,
    visibility: f32,
    sight: f32,
    sound: f32,
    in_sight: bool,
    unobstructed: bool,
    exterior: bool,
    alert: bool,
    asleep: bool,
    night_eyes: bool,
    moving: bool,
    running: bool,
    sneaking: bool,
    invisible: bool,
    in_cover: bool,
    observed: bool,
    fights_target: bool,
    flying: bool,
    noticed_place: [f32; 3],
    levels: [i16; 2],
    cause: u32,
}

const _: () = assert!(size_of::<Data>() == 0x88);

impl Perks for &Stage {
    fn sneak(&self, value: f32) -> f32 {
        change(self.sneak, value)
    }
    fn light(&self, value: f32) -> f32 {
        change(self.light, value)
    }
    fn hides_running(&self) -> bool {
        self.hides_running
    }
    fn motion(&self, value: f32) -> f32 {
        change(self.motion, value)
    }
}

/// Our side of the stage.
struct Ours<'a> {
    stage: &'a Stage,
    asked: Vec<[Vec3; 2]>,
}

impl World for Ours<'_> {
    fn visible_part(&mut self) -> Option<BodyPart> {
        self.stage.visible_part
    }
    fn veils(&mut self, _part: BodyPart, _most: i32) -> i32 {
        self.stage.veils
    }
    fn head(&mut self) -> Vec3 {
        self.stage.parts[1]
    }
    fn is_clear(&mut self, from: Vec3, to: Vec3) -> bool {
        self.asked.push([from, to]);
        self.stage.clear[self.asked.len() - 1]
    }
    fn is_hostile(&mut self) -> bool {
        self.stage.hostile
    }
}

impl Aims for Ours<'_> {
    fn part(&mut self, part: BodyPart) -> Vec3 {
        self.stage.parts[part as usize]
    }
    fn to_projectile(&mut self, index: usize) -> impl Lines {
        let obstacle = self.stage.lines[index + 1].1;
        move |_, _| obstacle
    }
    fn to_noise(&mut self) -> impl Lines {
        let obstacle = self.stage.lines[0].1;
        move |_, _| obstacle
    }
}

fn place() -> impl Strategy<Value = Vec3> {
    let place = |size: f32| [-size..size, -size..size, -size * 0.25..size * 0.25].prop_map(Vec3::from_array);
    prop_oneof![place(200.0), place(1000.0), place(4000.0)]
}

fn angle() -> impl Strategy<Value = f32> {
    0.0f32..6.25
}

fn percent() -> impl Strategy<Value = f32> {
    prop_oneof![3 => Just(0.0f32), 1 => Just(100.0), 2 => 0.0f32..120.0]
}

prop_compose! {
    fn watcher()(
        position in place(),
        eyes in [-20.0f32..20.0, -20.0f32..20.0, 50.0f32..120.0],
        [heading, aim] in [angle(), angle()],
        pitch in -1.5f32..1.5,
        perception in 0.0f32..12.0,
        [blindness, deafness] in [percent(), percent()],
        [alert, asleep, fights_target, has_night_eyes, is_in_combat, is_searching] in any::<[bool; 6]>(),
        ambush in select(vec![Ambush::None, Ambush::None, Ambush::Inside, Ambush::Outside]),
    ) -> Watcher {
        Watcher {
            position,
            gaze: Gaze { eyes: position + Vec3::from_array(eyes), heading, pitch },
            heading: aim,
            senses: Observer { perception, blindness, deafness, alert, asleep, fights_target: alert && fights_target },
            has_night_eyes,
            is_in_combat,
            is_searching,
            ambush,
        }
    }
}

prop_compose! {
    fn quarry()(
        is_player: bool,
        position in place(),
        height in 10.0f32..200.0,
        size in select(vec![BodySize::Small, BodySize::Medium, BodySize::Large, BodySize::VeryLarge]),
        light in number(),
        loudness in prop_oneof![Just(0i32), 0i32..300],
        [noise_factor, agility] in [0.0f32..2.0, 0.0f32..12.0],
        [equipped_weight, sneak] in [0.0f32..200.0, 0.0f32..100.0],
        invisibility in prop::option::weighted(0.3, prop_oneof![Just(100.0f32), 0.0f32..110.0]),
        [is_moving, is_running, is_crouching, is_swimming, is_in_power_armor, is_mounted] in any::<[bool; 6]>(),
        leans_to in prop::option::weighted(0.3, angle()),
    ) -> Quarry {
        Quarry {
            is_player, position, height, size, light, loudness, noise_factor, equipped_weight, agility, sneak,
            invisibility, is_moving, is_running, is_crouching, is_swimming, is_in_power_armor,
            is_mounted: is_mounted && is_swimming, leans_to,
        }
    }
}

prop_compose! {
    fn meeting()(
        watcher in watcher(),
        quarry in quarry(),
        [has_seen, suspects_place, suspects, is_exterior, is_flying] in any::<[bool; 5]>(),
        clearness in prop_oneof![Just(1.0f32), 0.0f32..1.0],
    ) -> Meeting {
        Meeting {
            watcher,
            quarry,
            group: GroupKnowledge { has_seen, suspects_place, suspects },
            setting: Setting { is_exterior, is_flying, clearness },
        }
    }
}

fn obstacle() -> impl Strategy<Value = Option<Obstacle>> {
    prop::option::of((any::<bool>(), place()).prop_map(|(is_target, place)| Obstacle { is_target, place }))
}

fn changes() -> impl Strategy<Value = [f32; 2]> {
    prop_oneof![Just([1.0f32, 0.0]), [0.0f32..2.0, -5.0f32..5.0]]
}

prop_compose! {
    fn made_up()(
        meeting in meeting(),
        [hostile, hides_running] in any::<[bool; 2]>(),
        reaction in select(vec![
            FightReaction::Neutral, FightReaction::Enemy, FightReaction::Ally, FightReaction::Friend,
        ]),
        visible_part in prop::option::weighted(0.7, select(vec![
            BodyPart::Eyes, BodyPart::Head, BodyPart::Torso, BodyPart::Feet,
        ])),
        parts in prop::array::uniform4([-20.0f32..20.0, -20.0f32..20.0, 0.0f32..400.0]),
        veils in 0i32..5,
        clear in any::<[bool; 3]>(),
        [sneak, light, motion] in [changes(), changes(), changes()],
        noise in obstacle(),
        passing in vec((place(), prop::bool::weighted(0.8), 0i32..300, obstacle()), 0..4),
    ) -> Stage {
        let position = meeting.quarry.position;
        let mut lines = vec![(Vec3::ZERO, noise, 0)];
        let eyes = meeting.watcher.gaze.eyes;
        let passing = passing.into_iter().map(|(place, is_from_target, loudness, obstacle)| {
            // Near the observer, where somebody can notice it.
            let place = eyes + place * 0.3;
            lines.push((place, obstacle, 0));
            (0, Passing { is_from_target, place, loudness })
        }).collect();
        Stage {
            watcher: 0,
            quarry: 0,
            hostile, reaction, visible_part,
            parts: parts.map(|part| position + Vec3::from_array(part)),
            veils, clear, sneak, light, motion, hides_running, lines, passing,
            asked: Vec::new(),
            meeting,
        }
    }
}

/// The two in the game, and everything that has to stay there as long as it looks at them.
struct Cast {
    watcher: Actor,
    quarry: Actor,
    /// What only has to stay.
    _rest: Vec<Object>,
    #[expect(clippy::vec_box, reason = "the game has their addresses")]
    _functions: Vec<Box<[*const c_void; 0x40]>>,
}

impl Cast {
    fn new(game: &Game, stage: &mut Stage, is_fighting: [bool; 2]) -> Self {
        let Meeting { watcher, quarry, setting, .. } = stage.meeting;
        let mut functions = Vec::new();
        let mut table = |entries: &[(usize, *const c_void)]| {
            let mut table = Box::new([std::ptr::null(); 0x40]);
            entries.iter().for_each(|&(index, function)| table[index] = function);
            functions.push(table);
            functions[functions.len() - 1].as_ptr()
        };
        let value_functions = table(&[(1, actor_value as *const c_void)]);
        let state_functions = table(&[(0x120 / 8, sleep_state as *const c_void)]);
        let speed_functions = table(&[(1, speed as *const c_void), (3, itself as *const c_void)]);

        let [mut observer, mut target] = [Actor::new(game, 1), Actor::new(game, 2)];
        for actor in [&mut observer, &mut target] {
            actor.functions[0x638 / 8] = body_heading as *const c_void;
            actor.functions[0x728 / 8] = aim_heading as *const c_void;
            actor.functions[0x730 / 8] = eye_angles as *const c_void;
            actor.functions[0x790 / 8] = yes as *const c_void;
            actor.functions[0x7f0 / 8] = is_in_combat as *const c_void;
            actor.functions[0x898 / 8] = part as *const c_void;
            actor.actor.set(0x58, value_functions);
            actor.actor.set(0x128, state_functions);
        }
        observer.place(watcher.position);
        target.place(quarry.position);

        const SEARCHING: u32 = 1 << 14;
        const FLYING: u32 = 2 << 14;
        const CROUCHING: u32 = 1 << 11;
        const LEANING: u32 = 3 << 11;
        const SWIMMING: u32 = 0x400;
        observer.actor.set(0x2d0, if watcher.is_searching { SEARCHING } else { 0 });
        observer.actor.set(0x380, if watcher.senses.fights_target { target.handle() } else { 7 });
        observer.actor.set(0x328, usize::from(is_fighting[0]));
        target.actor.set(0x328, usize::from(is_fighting[1]));
        let mut state = if setting.is_flying { FLYING } else { 0 };
        if quarry.is_swimming {
            state |= SWIMMING;
        }
        target.actor.set(0x130, state);
        target.actor.set(0x120, if quarry.invisibility.is_some() { 2u8 } else { 0 });
        target.actor.set(0x39c, quarry.loudness);
        target.actor.set(0x3ac, quarry.equipped_weight);
        target.high.set(0x490, quarry.light);

        // Who crouches does not lean, except for the player, who has another way to do it.
        target.actor.set(
            0x134,
            match (quarry.is_crouching, quarry.leans_to) {
                (true, _) => CROUCHING,
                (false, Some(_)) => LEANING,
                (false, None) => 0,
            },
        );
        target.actor.set(0x6b0, -1.0f32);
        target.actor.set(0x6bc, u32::from(quarry.is_crouching && quarry.leans_to.is_some()));

        let mut race = Object::new(0x200);
        race.set(0x1ac, quarry.size as u32);
        target.actor.set(0x418, race.address());
        let mut package = Object::new(0x30);
        package.set(0x24, 9u8);
        if watcher.ambush != Ambush::None {
            observer.process.set(0x20, package.address());
        }
        let mut movement = Object::new(0x10);
        movement.set(0, speed_functions);
        target.actor.set(0x318, movement.address());

        set_player(game, if quarry.is_player { target.address() } else { 8 });
        stage.watcher = observer.address();
        stage.quarry = target.address();
        Self { watcher: observer, quarry: target, _rest: vec![race, package, movement], _functions: functions }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, ..ProptestConfig::default() })]

    /// The whole of one look: the survey, the formulas, and projectiles and noises if the target is not noticed.
    #[test]
    #[ignore = "needs the game's executable"]
    fn looks(
        seed in prop_oneof![Just(0u32), any::<u32>()],
        mut stage_of_both in made_up(),
        is_fighting in any::<[bool; 2]>(),
        noise in prop::option::of((place(), prop_oneof![Just(200i32), 0i32..300], any::<bool>())),
        wanted in -50.0f32..50.0,
    ) {
        type Detect = unsafe extern "win64" fn(usize, usize, *mut Data);

        /// The list of projectiles that are not pooled, and the lock of the list.
        const PROJECTILES: usize = 0x1_458d_32f0;
        /// What the formula asks for the items of the target. They have none.
        const SHOOTER: usize = 0x1a8;

        let mut game = game();
        let mut shared = Shared::default();
        let mut surveyor = Surveyor {
            range: shared.vary(&game, seed),
            visibility: shared.vary(&game, seed),
            edges: shared.vary(&game, seed),
            hiding: shared.vary(&game, seed),
            view: shared.vary(&game, seed),
        };
        let mut senses: Senses = shared.vary(&game, seed);
        if !is_defined(&senses) {
            senses = shared.vary(&game, 0);
        }
        let hints: Hints = shared.vary(&game, seed);
        shared.adjust(&mut surveyor.range);
        shared.adjust(&mut surveyor.visibility);
        shared.adjust(&mut senses);
        game.actor_value(0, Kind::Plain);
        // SAFETY: the signature of `ActorValue::QInstance`, whose list `actor_value` has filled.
        *VALUES.lock().unwrap_or_else(PoisonError::into_inner) = unsafe {
            (*game.function::<unsafe extern "win64" fn() -> *const [usize; 143]>(0x14006b1f0)()).to_vec()
        };

        // Only the player can crouch and lean at the same time.
        if stage_of_both.meeting.quarry.is_crouching && !stage_of_both.meeting.quarry.is_player {
            stage_of_both.meeting.quarry.leans_to = None;
        }
        let cast = Cast::new(&game, &mut stage_of_both, is_fighting);

        // What the target did.
        let eyes = stage_of_both.meeting.watcher.gaze.eyes;
        let mut projectiles = Vec::new();
        for (index, (address, passing)) in stage_of_both.passing.iter_mut().enumerate() {
            let mut projectile = Object::new(0x200);
            projectile.set(SHOOTER, if passing.is_from_target { cast.quarry.handle() } else { 9 });
            *address = projectile.address();
            stage_of_both.lines[index + 1].2 = projectile.address();
            projectiles.push(projectile);
        }
        let mut list = Object::new(8 * 8);
        stage_of_both.passing.iter().enumerate().for_each(|(index, (address, _))| list.set(index * 8, *address));
        let mut manager = Object::new(0x80);
        manager.set(8, list.address());
        manager.set(0x18, projectiles.len() as u32);

        let mut source = Actor::new(&game, 3);
        source.place(Vec3::ZERO);
        let mut noise_of_target = Object::new(0x18);
        let noise = noise.map(|(place, loudness, has_source)| {
            let place = eyes + place * 0.3;
            stage_of_both.lines[0].0 = place;
            stage_of_both.lines[0].2 = source.address();
            noise_of_target.set(0, loudness);
            noise_of_target.set(4, place.to_array());
            noise_of_target.set(0x14, if has_source { source.handle() } else { 0 });
            let key = SlotMap::<ReferenceKey, ()>::with_key().insert(());
            Noise { loudness, place, source: has_source.then_some(key), made_at: TimeStamp::NEVER }
        });
        let Cast { watcher: watching, quarry: mut target, _rest, _functions } = cast;
        if noise.is_some() {
            target.high.set(0x4b8, noise_of_target.address());
        }

        *STAGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(stage_of_both.clone());
        let data = Object::new(size_of::<Data>());
        // SAFETY: the signatures of the constructor of the data, of `Actor::CalculateDetectionFormula`, and of all that
        // is replaced.
        let theirs = unsafe {
            *game.global::<usize>(PROJECTILES) = manager.address();
            game.function::<unsafe extern "win64" fn(usize) -> usize>(0x140f5f5d0)(data.address());
            let detect = game.function::<Detect>(0x140dabb50);
            let (watching, target, address) = (watching.address(), target.address(), data.address() as *mut Data);
            replaced(&mut game, &REPLACED, || detect(watching, target, address));
            data.get::<Data>(0)
        };
        let asked = stage(|stage| std::mem::take(&mut stage.asked));

        let stage = &stage_of_both;
        let Meeting { watcher, quarry, .. } = &stage.meeting;
        let mut ours = Ours { stage, asked: Vec::new() };
        let survey = surveyor.survey(&stage.meeting, &mut ours, &stage);
        prop_assert_eq!(&ours.asked, &asked);
        let around = survey.around;
        prop_assert_eq!([around.in_sight, around.unobstructed], [theirs.in_sight, theirs.unobstructed]);
        prop_assert_eq!(survey.visible_part.map_or(0, |part| part as u32 + 1), theirs.visible_part);
        for (name, ours, theirs) in [
            ("distance", around.distance, theirs.distance),
            ("sight", around.sight_range, theirs.sight_range),
            ("hearing", around.hearing_range, theirs.hearing_range),
        ] {
            prop_assert!(same(ours, theirs), "{}: {} here, {} in the game", name, ours, theirs);
        }
        if let Some(target) = survey.target {
            for (name, ours, theirs) in [
                ("angle", around.angle, theirs.angle),
                ("light", around.light, theirs.modified_light),
                ("sneak", target.sneak_skill, theirs.sneak),
                ("weight", target.equipped_weight, theirs.equipped_weight),
                ("noise", target.noise_factor, theirs.noise_factor),
            ] {
                prop_assert!(same(ours, theirs), "{}: {} here, {} in the game", name, ours, theirs);
            }
            prop_assert_eq!([around.ambush, around.sound], [theirs.ambush, theirs.loudness]);
            prop_assert_eq!(
                [target.moving, target.running, target.sneaking, target.invisible],
                [theirs.moving, theirs.running, theirs.sneaking, theirs.invisible]
            );
        }

        let passing: Vec<_> = stage.passing.iter().map(|&(_, passing)| passing).collect();
        let looker = Looker {
            senses: &senses,
            hints: &hints,
            view: &surveyor.view,
            viewer: Viewer {
                position: watcher.position,
                heading: watcher.heading,
                eyes: watcher.gaze.eyes,
                is_loaded: true,
            },
        };
        let relation = Relation {
            reaction: stage.reaction,
            is_observer_fighting: is_fighting[0],
            is_target_fighting: is_fighting[1],
            is_player: quarry.is_player,
            is_hostile: stage.hostile,
        };
        let deeds = Deeds { projectiles: &passing, noise: noise.as_ref() };
        let look = looker.look(&survey, relation, deeds, quarry.position, &mut ours, &stage);
        prop_assert_eq!([look.levels.sight, look.levels.sound], theirs.levels);
        prop_assert_eq!(look.cause as u32, theirs.cause);
        prop_assert_eq!(look.noticed_place.to_array(), theirs.noticed_place);

        // SAFETY: the signature of `Actor::CalculateDetectionRange`, and of all that is replaced.
        let range = unsafe {
            let range: unsafe extern "win64" fn(usize, usize, f32) -> f32 = game.function(0x140dac090);
            let (watching, target) = (watching.address(), target.address());
            replaced(&mut game, &REPLACED, || range(watching, target, wanted))
        };
        let ours = surveyor.sight_distance(&senses, &stage.meeting, &stage, wanted);
        // The game's answer for somebody who sees nothing is the lowest number.
        assert_same!(ours.unwrap_or(f32::MIN), range);
    }
}

/// Whether the formula for noises gives numbers. With a factor of 0 or a negative exponent in the settings, it can be 0 / 0
/// instead, and the game takes that for noticed in one place and for unnoticed in another.
fn is_defined(senses: &Senses) -> bool {
    let observer =
        Observer { perception: 5.0, blindness: 0.0, deafness: 0.0, alert: false, asleep: false, fights_target: false };
    let is_defined = |distance, hearing_range, exterior| {
        let around = Surroundings {
            distance,
            exterior,
            angle: 0.0,
            light: 100.0,
            sound: 1,
            sight_range: hearing_range,
            hearing_range,
            in_sight: true,
            unobstructed: true,
            ambush: 0,
        };
        senses.detect_event(observer, around).iter().all(|level| level.abs() < 1e20)
    };
    [0.0, 1.0, 50.0, 1e3, 1e6].into_iter().all(|distance| {
        [-5e3, -500.0, -1.0, 1.0, 100.0, 500.0, 5e3]
            .into_iter()
            .all(|range| [false, true].into_iter().all(|exterior| is_defined(distance, range, exterior)))
    })
}

#[test]
fn settings_have_a_view() {
    assert!(FieldOfView::default().has(1.6) && !FieldOfView::default().has(1.7));
}
