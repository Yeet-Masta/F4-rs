//! Questions about a fight that is in the middle, and about places.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        controller::{InCluster, PlaceChecks, PlaceJudge, SideSettings, StraightPath, StraightPathSettings},
        state::{
            ConfidenceLevels, DamageSettings, Engagement, FleeFacts, HideFacts, HideSettings, Place, Trace, Traces,
            VisibilitySettings,
        },
    },
    detection::BodyPart,
    packages::places::Space,
};
use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_oracle::game::game;
use f4_world::time::TimeStamp;
use glam::Vec3;
use proptest::prelude::*;

use super::{
    saves::{LoadedState, NEWEST, cases, saved_state},
    stage::{Actor, Object, Shared, replaced, set_time},
};

/// What the stand-ins answer.
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    visible_place: Vec3,
    last_known: Option<Vec3>,
    /// Where the game finds the traces, if there are any.
    traces: usize,
    is_child: bool,
    best_damage: f32,
    target_range: f32,
    angle: f32,
    extents: f32,
    distance_squared: f32,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn answers() -> Answers {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).unwrap_or_default()
}

unsafe extern "win64" fn visible_place(_actor: usize, place: *mut [f32; 3], part: u32) -> *mut [f32; 3] {
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write((answers().visible_place + part as f32).to_array()) };
    place
}

unsafe extern "win64" fn last_known(_group: usize, _actor: usize, place: *mut [f32; 3], _age: f32) -> bool {
    let known = answers().last_known;
    if let Some(known) = known {
        // SAFETY: the caller gives the place for the result.
        unsafe { place.write(known.to_array()) };
    }
    known.is_some()
}

extern "win64" fn traces() -> usize {
    answers().traces
}
extern "win64" fn is_child() -> bool {
    answers().is_child
}
extern "win64" fn best_damage() -> f32 {
    answers().best_damage
}
extern "win64" fn target_range() -> f32 {
    answers().target_range
}
extern "win64" fn angle() -> f32 {
    answers().angle
}
extern "win64" fn extents() -> f32 {
    answers().extents
}
extern "win64" fn distance_squared() -> f32 {
    answers().distance_squared
}

const ESSENTIAL_DOWN: u32 = 7;

proptest! {
    #![proptest_config(cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn questions_about_a_state(seed: u32) {
        type Ask = unsafe extern "win64" fn(usize) -> bool;
        type Find = unsafe extern "win64" fn(usize, *mut [f32; 3]) -> bool;

        let mut game = game();
        let mut random = Random::new(seed);
        let clock = set_time(&game, 100.0);
        let mut shared = Shared::default();
        let varied = if seed.is_multiple_of(2) { seed } else { 0 };
        let visibility: VisibilitySettings = shared.vary(&game, varied);
        let engagement: Engagement = shared.vary(&game, varied);
        let mut levels: ConfidenceLevels = shared.vary(&game, 0);
        let hiding: HideSettings = shared.vary(&game, 0);
        let damage: DamageSettings = shared.vary(&game, 0);
        shared.adjust(&mut levels);
        let mut state = LoadedState::new(&mut game, &mut random, NEWEST, clock);

        let mut place = |size: f32| Vec3::from_array([(); 3].map(|()| random.between(-size, size)));
        let (target, visible, known, attacked) = (place(60.0), place(9.0), place(9.0), place(9.0));
        let mut coin = || random.below(2) == 0;
        let [is_known, has_traces, is_child, is_down, is_hiding, is_in_cover] = [coin(), coin(), coin(), coin(), coin(), coin()];
        let (is_child, is_down) = (is_child && coin(), is_down && coin());
        let times = [(); 2].map(|()| if random.below(3) == 0 { f32::MIN } else { random.below(4) as f32 });
        let mut trace = Object::new(0xd0);
        trace.set(0x18, known.to_array());
        trace.set(0x78, attacked.to_array());
        trace.set(0xb0, times);
        let reaches = [random.between(0.0, 300.0), random.between(0.0, 20.0), random.between(0.0, 300.0)];
        let script = Answers {
            visible_place: visible,
            last_known: is_known.then_some(known),
            traces: if has_traces { trace.address() } else { 0 },
            is_child,
            best_damage: random.below(3) as f32,
            target_range: random.between(0.0, 3000.0),
            angle: random.between(0.0, 1.0),
            extents: random.between(0.0, 100.0),
            distance_squared: random.between(0.0, 5000.0).powi(2),
        };
        *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(script);

        // What the game finds around the state.
        let (group, mut board, mut inventory) = (Object::new(0x130), Object::new(0x50), Object::new(0x200));
        board.set(0x48, u32::from(is_hiding) << 1);
        inventory.set(0x1bc, reaches[1]);
        inventory.set(0x1d0, [reaches[0], reaches[2]]);
        for (offset, part) in [(0x40, &group), (0x50, &inventory), (0x58, &board)] {
            state.controller.set(offset, part.address());
        }
        state.controller.set(0x68, [1_u32, 2]);
        state.controller.set(0x74, if is_in_cover { 3_u32 } else { 1 });
        let [fighter, other, _] = &mut state.forms.people;
        for person in [&mut *fighter, &mut *other] {
            person.functions[0x3f0 / 8] = is_child_function();
            person.functions[0x898 / 8] = visible_place as *const c_void;
        }
        fighter.actor.set(0x130, if is_down { ESSENTIAL_DOWN << 17 } else { 0 });
        other.place(target);

        let theirs = state.theirs.address();
        let pointer = ptr::from_ref(&*game);
        let stand_ins = [
            (0x1_4102_8950, last_known as *const c_void), (0x1_4102_b690, traces as _),
            (0x1_4103_efd0, best_damage as _), (0x1_410b_82a0, target_range as _), (0x1_40da_b4d0, angle as _),
            (0x1_410a_e940, extents as _), (0x1_410b_6a90, distance_squared as _),
        ];
        // SAFETY: the signatures of the methods of `CombatState` whose names stand behind them, and stand-ins for what
        // they ask others.
        let (found, [is_engaged, was_seen, flees, hides], believed) = unsafe {
            replaced(&mut game, &stand_ins, || {
                let game = &*pointer;
                let find = |address: usize| {
                    let mut place = [0.0; 3];
                    game.function::<Find>(address)(theirs, &mut place).then_some(place)
                };
                // GetTargetLastVisibleLocation, GetTargetLastKnownLocation, GetTargetLastSuspectedLocation.
                let found = [0x1_4108_d250, 0x1_4108_d4e0, 0x1_4108_d640].map(find);
                // CheckTargetEngaged, CheckTargetRecentlySeen, CheckShouldFlee, CheckShouldHide.
                let asked = [0x1_4108_d8d0, 0x1_4108_d9f0, 0x1_4108_e3a0, 0x1_4108_e4d0]
                    .map(|address| game.function::<Ask>(address)(theirs));
                // GetTargetLocation.
                let believed = *game.function::<unsafe extern "win64" fn(usize) -> *const [f32; 3]>(0x1_4108_d7a0)(theirs);
                (found, asked, believed)
            })
        };

        let trace = |place, at: f32| Trace {
            place,
            at: if at == f32::MIN { TimeStamp::NEVER } else { TimeStamp::from_now(at, f4_world::time::Clock::default()) },
        };
        let our_traces = has_traces.then(|| Traces { known: trace(known, times[0]), attacked: trace(attacked, times[1]) });
        let ours = &mut state.ours;
        let part = |part| match part {
            None => 0.0,
            Some(BodyPart::Eyes) => 1.0,
            Some(BodyPart::Head) => 2.0,
            Some(BodyPart::Torso) => 3.0,
            Some(BodyPart::Feet) => 4.0,
        };
        let our_found = [
            ours.target.last_visible_place(|it| Some(visible + part(it)), &visibility, clock),
            ours.target.known_place(target, script.last_known),
            ours.target.suspected_place(target, our_traces.as_ref()),
        ];
        prop_assert_eq!(our_found.map(|place| place.map(|place| place.to_array())), found);
        prop_assert_eq!(ours.target.place(target, our_traces.as_ref()).to_array(), believed);
        prop_assert_eq!(ours.target.is_engaged(is_in_cover, target, &engagement, clock), is_engaged);
        prop_assert_eq!(ours.target.was_seen_recently(clock), was_seen);
        let facts = FleeFacts { is_essential_down: is_down, is_child, best_damage: script.best_damage };
        prop_assert_eq!(ours.courage.should_flee(&facts, &levels), flees, "{:?}", ours.courage);
        let facts = HideFacts {
            reach: reaches[0] + reaches[1],
            needed_reach: reaches[2],
            target_range: script.target_range,
            angle_in_view: script.angle,
            distance_squared: script.distance_squared,
            extents: script.extents,
        };
        prop_assert_eq!(is_hiding || hiding.should_hide(&facts, &ours.past, clock), hides, "{:?}", facts);

        // What changes it.
        // SAFETY: GetContinuousDamageTaken and BoostConfidence.
        let (recent, boosted) = unsafe {
            (
                game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_4108_e370)(theirs),
                game.function::<Ask>(0x1_4108_e1f0)(theirs),
            )
        };
        prop_assert_eq!(ours.past.recent_damage(&damage, clock), recent);
        prop_assert_eq!(ours.courage.boost(&levels), boosted);
        prop_assert_eq!(saved_state(ours, clock), state.their_save(&game));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_out_of_reach(seed: u32, count in 1_usize..12) {
        let mut game = game();
        let mut random = Random::new(seed);
        let mut now = 100.0;
        let mut clock = set_time(&game, now);
        let mut state = LoadedState::new(&mut game, &mut random, NEWEST, clock);
        for _ in 0..count {
            now += random.between(0.0, 5.0);
            clock = set_time(&game, now);
            let position = Vec3::from_array([(); 3].map(|()| random.between(-60.0, 60.0)));
            let is_outdoors = random.below(2) == 0;
            let radius = [-1.0, 0.0, 30.0, 90.0][random.below(4) as usize];
            #[repr(C)]
            struct WorldPlace([f32; 3], usize);
            let theirs = WorldPlace(position.to_array(), if is_outdoors { state.forms.world() } else { 0 });
            let space = is_outdoors.then(|| Space::World(Link::new(FormId(0x200))));
            let ours = Place { position, space };
            let it = state.theirs.address();
            if random.below(2) == 0 {
                // SAFETY: AddUnreachableLocation.
                unsafe { game.function::<unsafe extern "win64" fn(usize, &WorldPlace)>(0x1_4108_e080)(it, &theirs) };
                state.ours.reach.add_place(ours, clock);
            } else {
                // SAFETY: IsLocationUnreachable.
                let expected = unsafe {
                    game.function::<unsafe extern "win64" fn(usize, &WorldPlace, f32) -> bool>(0x1_4108_e0e0)(it, &theirs, radius)
                };
                let radius = (radius >= 0.0).then_some(radius);
                prop_assert_eq!(state.ours.reach.is_unreachable(&ours, radius, clock), expected);
            }
            prop_assert_eq!(saved_state(&state.ours, clock), state.their_save(&game));
        }
    }
}

fn is_child_function() -> *const c_void {
    is_child as *const c_void
}

/// Answers about places that only depend on where they are.
struct Judge {
    seed: u32,
    aim: Option<(Vec3, f32)>,
    /// How much is left of a way that was cut: for the area, those who are near, and obstacles.
    cuts: [Option<f32>; 3],
    is_far_enough: bool,
}

impl Judge {
    fn is_so(&self, place: Vec3, question: u32) -> bool {
        // The same place has the same answer, and about half of them are yes.
        let bits = place.to_array().iter().fold(self.seed ^ question.wrapping_mul(0x9e37_79b9), |bits, number| {
            (bits ^ number.to_bits()).wrapping_mul(0x0100_0193).rotate_left(13)
        });
        bits >> 7 & 1 == 1
    }

    fn cut(&self, which: usize, start: Vec3, end: &mut Vec3) -> bool {
        if let Some(part) = self.cuts[which] {
            *end = start + (*end - start) * part;
        }
        self.cuts[which].is_some()
    }

    fn height(&self, place: Vec3) -> Option<f32> {
        (!self.is_so(Vec3::new(place.x, place.y, 0.0), 7)).then_some(place.z + 1.0)
    }
}

impl PlaceJudge for Judge {
    fn is_in_line_of_fire(&self, place: Vec3) -> bool {
        self.is_so(place, 1)
    }
    fn is_in_ally_line_of_fire(&self, place: Vec3) -> bool {
        self.is_so(place, 2)
    }
    fn is_threatened(&self, place: Vec3, seconds: f32) -> bool {
        self.is_so(place + seconds, 3)
    }
    fn can_aim_from(&self, place: Vec3) -> bool {
        self.is_so(place, 4)
    }
    fn aim(&self) -> Option<(Vec3, f32)> {
        self.aim
    }
    fn cut_at_area(&self, start: Vec3, end: &mut Vec3) -> bool {
        self.cut(0, start, end)
    }
    fn cut_at_cluster(&self, start: Vec3, end: &mut Vec3) -> bool {
        self.cut(1, start, end)
    }
    fn cut_at_obstacle(&self, start: Vec3, end: &mut Vec3, _: f32, _: f32) -> bool {
        self.cut(2, start, end);
        self.is_far_enough
    }
    fn ground(&self, place: Vec3) -> Option<f32> {
        self.height(place)
    }
}

static JUDGE: Mutex<Option<Judge>> = Mutex::new(None);

fn judge<R>(action: impl FnOnce(&Judge) -> R) -> R {
    action(JUDGE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().expect("a case is going on"))
}

/// Cuts a way for the game, which wants to know whether all of it is left.
unsafe fn cut(which: usize, start: *const [f32; 3], end: *mut [f32; 3]) -> bool {
    // SAFETY: the caller gives two places.
    unsafe {
        let mut cut = Vec3::from_array(end.read());
        let was_cut = judge(|judge| judge.cut(which, start.read().into(), &mut cut));
        end.write(cut.to_array());
        was_cut
    }
}

unsafe extern "win64" fn cut_at_area(_area: usize, start: *const [f32; 3], end: *mut [f32; 3]) -> bool {
    // SAFETY: the game gives two places.
    unsafe { !cut(0, start, end) }
}
unsafe extern "win64" fn cut_at_cluster(_cluster: usize, start: *const [f32; 3], end: *mut [f32; 3]) -> bool {
    // SAFETY: as above.
    unsafe { !cut(1, start, end) }
}
unsafe extern "win64" fn cut_at_obstacle(_actor: usize, start: *const [f32; 3], end: *mut [f32; 3]) -> bool {
    // SAFETY: as above.
    unsafe { cut(2, start, end) };
    judge(|judge| judge.is_far_enough)
}
unsafe extern "win64" fn is_safe(_map: usize, _actor: usize, place: *const [f32; 3]) -> bool {
    // SAFETY: as above.
    judge(|judge| !judge.is_in_line_of_fire(unsafe { place.read() }.into()))
}
unsafe extern "win64" fn is_out_of_the_way(_map: usize, _actor: usize, place: *const [f32; 3]) -> bool {
    // SAFETY: as above.
    judge(|judge| !judge.is_in_ally_line_of_fire(unsafe { place.read() }.into()))
}
unsafe extern "win64" fn is_threatened(
    _map: usize,
    _actor: usize,
    place: *const [f32; 3],
    _radius: f32,
    seconds: f32,
) -> bool {
    // SAFETY: as above.
    judge(|judge| judge.is_threatened(unsafe { place.read() }.into(), seconds))
}
unsafe extern "win64" fn can_aim_from(_controller: usize, _stance: usize, place: *const [f32; 3]) -> bool {
    // SAFETY: as above.
    judge(|judge| judge.can_aim_from(unsafe { place.read() }.into()))
}
/// A place on a mesh is only a position here.
unsafe extern "win64" fn make_location(location: *mut [f32; 3], place: *const [f32; 3], _near: usize) -> usize {
    // SAFETY: the game gives room for more than that.
    unsafe { location.write(place.read()) };
    location as usize
}
unsafe extern "win64" fn ground(_pathing: usize, location: *const [f32; 3], height: *mut f32) -> bool {
    // SAFETY: as above.
    unsafe {
        let found = judge(|judge| judge.height(location.read().into()));
        if let Some(found) = found {
            height.write(found);
        }
        found.is_some()
    }
}
extern "win64" fn nothing() {}
extern "win64" fn some_cluster() -> usize {
    CLUSTER.as_ptr() as usize
}
static CLUSTER: [u64; 0x40] = [0; 0x40];

proptest! {
    #![proptest_config(cases(4_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn ways_straight_ahead(seed: u32, checks in 0_u32..64, is_reversed: bool) {
        type Check = unsafe extern "win64" fn(usize, *mut [f32; 3], f32, f32, u32) -> bool;

        let mut game = game();
        let mut random = Random::new(seed);
        let settings: StraightPathSettings = game.settings(0);
        let checks = checks | u32::from(is_reversed) << 31;
        let mut place = |size: f32| Vec3::from_array([(); 3].map(|()| random.between(-size, size)));
        let (start, end, aim) = (place(80.0), place(80.0), place(100.0));
        let range = random.between(50.0, 250.0);
        let cuts = [(); 3].map(|()| (random.below(3) == 0).then(|| random.unit()));
        let (speed, min_distance) = (random.between(10.0, 400.0), [-1.0, 0.0, 0.5, 20.0, 70.0][random.below(5) as usize]);
        let ours = Judge { seed, aim: Some((aim, range)), cuts, is_far_enough: random.below(5) > 0 };
        let way = StraightPath { start, end, speed, min_distance };
        let expected = way.goal(PlaceChecks::from_bits_retain(checks), &settings, &ours);
        *JUDGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(ours);

        let mut fighter = Actor::new(&game, 1);
        fighter.place(start);
        let (mut controller, mut inventory) = (Object::new(0x190), Object::new(0x200));
        let (mut area, mut aiming) = (Object::new(0x40), Object::new(0x40));
        let mut table = [ptr::null::<c_void>(); 16];
        table[0x40 / 8] = cut_at_area as *const c_void;
        area.set(0, table.as_ptr());
        aiming.set(0x18, aim.to_array());
        inventory.set(0x1b0, range);
        controller.set(0x50, inventory.address());
        controller.set(0x68, fighter.handle());
        controller.set(0xb0, aiming.address());
        controller.set(0xf8, area.address());
        let stand_ins = [
            (0x1_4102_b300, some_cluster as *const c_void), (0x1_4102_5280, cut_at_cluster as _),
            (0x1_410b_4950, cut_at_obstacle as _), (0x1_408b_fe00, is_safe as _), (0x1_408c_0200, is_out_of_the_way as _),
            (0x1_410a_90d0, is_threatened as _), (0x1_40d8_64d0, nothing as _), (0x1_408a_04e0, can_aim_from as _),
            (0x1_4076_8570, nothing as _), (0x1_4248_9110, make_location as _), (0x1_4248_91c0, nothing as _),
            (0x1_4249_0190, ground as _),
        ];
        let mut goal = end.to_array();
        let pointer = ptr::from_ref(&*game);
        // SAFETY: CheckStraightPath, and stand-ins for what it asks others.
        let is_found = unsafe {
            replaced(&mut game, &stand_ins, || {
                (*pointer).function::<Check>(0x1_408a_1450)(controller.address(), &mut goal, speed, min_distance, checks)
            })
        };
        prop_assert_eq!(expected.map(|place| place.to_array()), is_found.then_some(goal), "{:?}", way);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn sides_to_go_around(seed: u32, has_cluster: bool, probability in 0.0_f32..=1.0) {
        type Prefer = unsafe extern "win64" fn(usize, &[f32; 3], &[f32; 3], f32) -> bool;

        unsafe extern "win64" fn part_of_way(_cluster: usize, part: *mut [f32; 3], _place: usize) -> *mut [f32; 3] {
            // SAFETY: the game gives the place for the result.
            unsafe { part.write(judge(|judge| judge.aim.unwrap().0).to_array()) };
            part
        }
        extern "win64" fn cluster() -> usize {
            judge(|judge| judge.seed) as usize * CLUSTER.as_ptr() as usize
        }

        let mut game = game();
        let settings: SideSettings = game.settings(seed);
        let mut random = Random::new(seed);
        let mut place = |size: f32| Vec3::from_array([(); 3].map(|()| random.between(-size, size)));
        let (first, second, part, stands) = (place(1.0), place(1.0), place(1.2), place(50.0));
        *JUDGE.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Judge { seed: has_cluster.into(), aim: Some((part, 0.0)), cuts: [None; 3], is_far_enough: true });
        let mut fighter = Actor::new(&game, 1);
        fighter.place(stands);
        let mut controller = Object::new(0x190);
        controller.set(0x68, fighter.handle());
        let mut chance = game.random(seed);
        let pointer = ptr::from_ref(&*game);
        let stand_ins = [(0x1_4102_b300, cluster as *const c_void), (0x1_4102_5390, part_of_way as _)];
        // SAFETY: ChooseBestMoveDirection, and stand-ins for what it asks others.
        let expected = unsafe {
            replaced(&mut game, &stand_ins, || {
                (*pointer).function::<Prefer>(0x1_408a_2120)(
                    controller.address(), &first.to_array(), &second.to_array(), probability,
                )
            })
        };
        // Its middle is at the middle of the world.
        let in_cluster = has_cluster.then_some(InCluster { part, offset: stands });
        prop_assert_eq!(settings.takes_second([first, second], probability, in_cluster, &mut chance), expected);
    }
}
