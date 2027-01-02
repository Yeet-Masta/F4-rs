//! Whole fights of one person: the game's controller and ours get the same answers from everybody else, and have to
//! ask for the same things in the same order, and remember the same.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        board::{Flags, keys},
        controller::{
            AimKey, AimManner, AreaKey, Condition, DangerReport, Entry, FightSettings, Fighter, GroupId, Line, LookAt,
            Mood, Parts, Readiness, SelectorKey, Stance, StanceStep, Tick, ViewKey,
        },
        events::{Event, Listener},
        state::{Danger, Place, Report, Strengths, ThreatId, Weighing},
    },
    detection::{Awareness, BodyPart},
};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use proptest::prelude::*;
use slotmap::{Key, KeyData};

use super::{
    saves::{Saving, cases, prepare, saved_state},
    stage::{Actor, Object, Shared, replaced, set_time},
};

/// How many of each kind of part a fighter has.
const PARTS: usize = 4;
const LAST_TIME: usize = 0x1_45ac_7a0c;

/// What the fighter sees of the target: in front of them, with nothing between, which part, and two places.
type Look = (bool, bool, u32, [f32; 3], [f32; 3]);

/// What everybody else answers. Both sides get the same.
#[derive(Clone, Debug, Default)]
struct Answers {
    ready: Vec<bool>,
    stance: u32,
    gun: u32,
    is_helpless: bool,
    is_talking: bool,
    strikes: bool,
    casts: bool,
    ignores: bool,
    is_pathing: bool,
    is_dead: [bool; 3],
    attacks: [bool; 2],
    is_valid: bool,
    is_loaded: bool,
    is_active: bool,
    was_observed: bool,
    level: i32,
    flags: [bool; 5],
    detected_ago: f32,
    look: Option<Look>,
    searching: u32,
    strengths: [f32; 2],
    aggression: f32,
    confidence: f32,
    /// How long ago there was a new danger anywhere.
    danger_ago: Option<f32>,
    dangers: Vec<(u32, f32)>,
    score: f32,
    near_misses: Vec<usize>,
    may_taunt: bool,
    can_change_stance: [bool; 3],
    leaves_cover_crouched: bool,
    reach: Option<[f32; 2]>,
    race: f32,
    /// Flags, both ranks, and whether it is new.
    aims: [(u32, u32, u32, bool); PARTS],
    views: [(u32, u32); PARTS],
    /// Whether it is time, whether it is enabled and active, and its rank.
    areas: [(bool, bool, bool, u32); PARTS],
    /// Flags, rank, and whom it chooses.
    selectors: [(u32, u32, usize); PARTS],
}

impl Answers {
    fn new(random: &mut Random) -> Self {
        let mut it = |one_in: u32| random.below(one_in) == 0;
        // Most of the time somebody can fight.
        let ready = (0..8).map(|_| it(40)).collect();
        let is_helpless = it(8);
        let [is_talking, strikes, casts, ignores] = [it(8), it(4), it(8), it(8)];
        let [is_pathing, is_valid, is_loaded, is_active, was_observed, may_taunt] =
            [it(2), it(2), it(2), it(2), it(2), it(2)];
        let is_dead = [it(8), it(2), it(2)];
        let attacks = [it(3), it(3)];
        let flags = [it(2), it(2), it(2), it(2), it(2)];
        let can_change_stance = [!it(4), !it(4), !it(4)];
        let leaves_cover_crouched = it(2);
        let sees = [it(4), it(2), it(2)];
        let has_reach = it(2);
        let marks: [[bool; 4]; PARTS] = std::array::from_fn(|_| [!it(3), it(4), it(4), it(2)]);
        let mut number = |min, max| random.between(min, max);
        let place = [number(-9.0, 9.0), number(-9.0, 9.0), number(-9.0, 9.0)];
        let reach = has_reach.then(|| [number(0.0, 1.0), number(0.0, 1.0)]);
        let strengths = [number(-5.0, 50.0), number(-5.0, 50.0)];
        // One side can have nothing at all.
        let strengths = if random.below(4) == 0 { [0.0, strengths[1]] } else { strengths };
        let dangers = (0..random.below(4)).map(|_| (random.below(5) + 1, random.between(0.0, 0.4))).collect::<Vec<_>>();
        let mut dangers = dangers;
        dangers.sort_by_key(|&(id, _)| id);
        dangers.dedup_by_key(|&mut (id, _)| id);
        Self {
            ready,
            stance: random.below(6),
            gun: random.below(9),
            is_helpless,
            is_talking,
            strikes,
            casts,
            ignores,
            is_pathing,
            is_dead,
            attacks,
            is_valid,
            is_loaded,
            is_active,
            was_observed,
            level: random.integer_between(-2, 3),
            flags,
            detected_ago: random.between(0.0, 20.0),
            look: (!sees[0]).then(|| (sees[1], sees[2], random.below(5), place, [place[1], place[2], place[0]])),
            searching: random.below(2),
            strengths,
            aggression: random.below(4) as f32,
            confidence: random.between(0.0, 5.0),
            danger_ago: (random.below(3) > 0).then(|| random.between(0.0, 0.5)),
            dangers,
            score: random.unit(),
            near_misses: (0..random.below(3)).map(|_| 1 + random.below(2) as usize).collect(),
            may_taunt,
            can_change_stance,
            leaves_cover_crouched,
            reach,
            race: random.between(0.0, 3.0),
            aims: marks.map(|[active, disabled, inactive, is_new]| {
                let flags = u32::from(active) | u32::from(disabled) << 1 | u32::from(inactive) << 14;
                let flags = flags | (random.below(4) / 3) << 4 | random.below(2) << 7;
                (flags, random.below(4), random.below(4), is_new)
            }),
            views: marks.map(|[active, disabled, ..]| (u32::from(active) | u32::from(disabled) << 1, random.below(5))),
            areas: marks.map(|[enabled, _, inactive, is_time]| (is_time, enabled, !inactive, random.below(4))),
            selectors: marks.map(|[active, disabled, ..]| {
                (u32::from(active) | u32::from(disabled) << 1, random.below(4), random.below(3) as usize)
            }),
        }
    }
}

/// What the stand-ins find, and what was asked for since the last time.
#[derive(Default)]
pub struct Script {
    answers: Answers,
    pub log: String,
    actors: [usize; 3],
    controller: usize,
    now: f32,
    /// The same chance as the game has in this step.
    random: Option<Random>,
    parts: [usize; 4],
    sight: usize,
    threats: Vec<usize>,
    /// Keeps the lists that the game gets.
    lists: Vec<Box<[usize]>>,
}

static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);

pub fn script<R>(action: impl FnOnce(&mut Script) -> R) -> R {
    action(SCRIPT.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// Notes what happens. The same line has to come from both sides.
macro_rules! log {
    ($($part:tt)*) => {{
        let line = format!($($part)*);
        script(|script| {
            script.log.push_str(&line);
            script.log.push('\n');
        });
    }};
}

fn answers<R>(action: impl FnOnce(&Answers) -> R) -> R {
    script(|script| action(&script.answers))
}

/// Number of somebody by address.
fn who(address: usize) -> usize {
    script(|script| script.actors.iter().position(|&actor| actor == address).unwrap_or(9))
}

/// Size of each part, whichever it is.
const PART_SIZE: usize = 0x80;

/// Which one of a kind of parts an address is.
fn part(kind: usize, address: usize) -> usize {
    script(|script| (address - script.parts[kind]) / PART_SIZE)
}

// What the game's functions call instead of each other.
mod theirs {
    use super::{Answers, KIND_AIM, KIND_AREA, KIND_SELECTOR, KIND_VIEW, answers, part, ptr, script, who};

    pub extern "win64" fn nothing() {}
    pub extern "win64" fn one() -> f32 {
        1.0
    }
    pub extern "win64" fn ready_sits() -> u32 {
        answers(|it| u32::from(it.ready[2]))
    }
    pub extern "win64" fn in_combat_furniture() -> bool {
        answers(|it| it.ready[3])
    }
    pub extern "win64" fn is_fading() -> bool {
        answers(|it| it.ready[4])
    }
    pub extern "win64" fn is_helpless() -> bool {
        answers(|it| it.is_helpless)
    }
    pub extern "win64" fn is_talking() -> bool {
        answers(|it| it.is_talking)
    }
    pub extern "win64" fn casts() -> bool {
        answers(|it| it.casts)
    }
    pub extern "win64" fn ignores() -> bool {
        answers(|it| it.ignores)
    }
    pub extern "win64" fn is_pathing() -> bool {
        answers(|it| it.is_pathing)
    }
    pub extern "win64" fn is_dead(actor: usize) -> bool {
        let who = who(actor);
        answers(|it| it.is_dead[who])
    }
    pub extern "win64" fn starts_attack() -> bool {
        answers(|it| it.attacks[0])
    }
    pub extern "win64" fn is_mid_attack() -> bool {
        answers(|it| it.attacks[1])
    }
    pub extern "win64" fn is_valid(_actor: usize, target: usize) -> bool {
        target != 0 && answers(|it| it.is_valid)
    }
    pub extern "win64" fn is_loaded() -> bool {
        answers(|it| it.is_loaded)
    }
    pub extern "win64" fn is_active() -> bool {
        answers(|it| it.is_active)
    }
    pub extern "win64" fn was_observed() -> bool {
        answers(|it| it.was_observed)
    }
    pub extern "win64" fn level() -> i32 {
        answers(|it| it.level)
    }
    pub extern "win64" fn is_bashing() -> bool {
        false
    }
    pub extern "win64" fn actor_value(_owner: usize, value: usize) -> f32 {
        answers(|it| if value == super::CONFIDENCE { it.confidence } else { it.aggression })
    }
    pub unsafe extern "win64" fn report(
        _group: usize,
        _actor: usize,
        level: *mut i32,
        time: *mut f32,
        known: *mut bool,
        lost: *mut bool,
        suspected: *mut bool,
        investigated: *mut bool,
        confirmed: *mut bool,
    ) -> bool {
        script(|script| {
            let Answers { flags, detected_ago, level: answer, .. } = &script.answers;
            // SAFETY: the caller gives places for the results.
            unsafe {
                level.write(*answer);
                time.write(script.now - detected_ago);
                for (place, flag) in [known, lost, suspected, investigated, confirmed].into_iter().zip(flags) {
                    place.write(*flag);
                }
            }
        });
        true
    }
    pub extern "win64" fn look() -> usize {
        script(|script| if script.answers.look.is_some() { script.sight } else { 0 })
    }
    pub unsafe extern "win64" fn find_dangers(
        _map: usize,
        _actor: usize,
        _from: f32,
        _until: f32,
        list: *mut usize,
        _source: usize,
    ) -> f32 {
        script(|script| {
            let list_of_threats: Box<[usize]> =
                script.answers.dangers.iter().map(|&(id, _)| script.threats[id as usize]).collect();
            // SAFETY: the caller gives an array: where its memory is, and its length behind that.
            unsafe {
                list.add(1).write(list_of_threats.as_ptr() as usize);
                list.add(3).cast::<u32>().write(list_of_threats.len() as u32);
                // The game counts references to them.
                for &threat in &list_of_threats {
                    *(threat as *mut u32).add(2) += 1;
                }
            }
            script.lists.push(list_of_threats);
            script.answers.score
        })
    }
    pub extern "win64" fn near_misses(_state: usize) {
        let (misses, controller) = script(|script| {
            // Without any danger nothing flies past.
            let near = script.answers.danger_ago.and(Some(&script.answers.near_misses));
            let misses: Vec<_> = near.into_iter().flatten().map(|&who| script.actors[who]).collect();
            (misses, script.controller)
        });
        for attacker in misses {
            // SAFETY: `CombatController::AttackedBy`, which the function that this stands for calls as well.
            unsafe {
                std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(0x1_4089_da50)(
                    controller, attacker,
                );
            }
        }
    }
    pub extern "win64" fn may_taunt() -> bool {
        answers(|it| it.may_taunt)
    }
    pub extern "win64" fn say(
        _manager: usize,
        _controller: usize,
        _kind: u32,
        line: u32,
        interrupts: bool,
        after: f32,
    ) -> bool {
        log!("say {line} {interrupts} {after}");
        false
    }
    pub extern "win64" fn postpone(
        _manager: usize,
        _controller: usize,
        _kind: u32,
        line: u32,
        _said: bool,
        seconds: f32,
    ) {
        log!("postpone {line} {seconds}");
    }
    pub extern "win64" fn stop_moving() {
        log!("stop moving");
    }
    pub extern "win64" fn announce(_actor: usize, mood: u32) {
        log!("announce {mood}");
    }
    pub extern "win64" fn announce_active(_actor: usize, is_active: bool) {
        log!("active {is_active}");
    }
    pub extern "win64" fn count(_group: usize, target: usize) {
        log!("attacks {}", who(target));
    }
    pub extern "win64" fn count_off(_group: usize, target: usize) {
        log!("attacks no longer {}", who(target));
    }
    pub extern "win64" fn member_attacked(_group: usize, _member: usize, attacker: usize) {
        log!("attacked by {}", who(attacker));
    }
    pub extern "win64" fn prepare_weapons() {
        log!("prepare weapons");
    }
    pub extern "win64" fn update_weapons() {
        log!("weapons");
    }
    pub extern "win64" fn update_tree() {
        log!("tree");
    }
    pub extern "win64" fn restart_tree() {
        // Beginning anew right after breaking off is one step here.
        script(|script| {
            if !script.log.ends_with("restart\n") {
                script.log.push_str("restart\n");
            }
        });
    }
    pub extern "win64" fn hit() {
        log!("event Hit");
    }
    pub extern "win64" fn area_changed() {
        log!("event AreaChanged");
    }
    pub extern "win64" fn new_threat() {
        log!("event NewThreat");
    }
    pub extern "win64" fn unreachable() {
        log!("event UnreachableTarget");
    }
    pub unsafe extern "win64" fn max_angles(_actor: usize, left: *mut f32, right: *mut f32) -> bool {
        answers(|it| {
            if let Some(reach) = it.reach {
                // SAFETY: the caller gives places for the results.
                unsafe {
                    left.write(reach[0]);
                    right.write(reach[1]);
                }
            }
            it.reach.is_some()
        })
    }
    pub extern "win64" fn turn_to(_actor: usize, left: f32, right: f32, place: usize, speed: f32, acceleration: f32) {
        // The place is in the aim.
        log!("turn {} {left} {right} {speed} {acceleration}", part(KIND_AIM, place - 0x18));
    }
    pub extern "win64" fn turn_nowhere() {
        log!("turn nowhere");
    }
    pub extern "win64" fn same_rank(_aim: usize, rank: u32) -> u32 {
        rank
    }
    pub extern "win64" fn renew_aim(aim: usize) {
        log!("renew aim {}", part(KIND_AIM, aim));
    }
    pub extern "win64" fn update_aim(aim: usize) {
        log!("aim {}", part(KIND_AIM, aim));
    }
    pub extern "win64" fn teleport() -> usize {
        1
    }
    pub extern "win64" fn end_aim(aim: usize) {
        log!("end aim {}", part(KIND_AIM, aim));
    }
    pub extern "win64" fn end_view(view: usize) {
        log!("end view {}", part(KIND_VIEW, view));
    }
    pub extern "win64" fn end_area(area: usize) {
        log!("end area {}", part(KIND_AREA, area));
    }
    pub extern "win64" fn end_selector(selector: usize) {
        log!("end selector {}", part(KIND_SELECTOR, selector));
    }
    pub extern "win64" fn end_tree() {
        log!("end tree");
    }
    pub extern "win64" fn strike(_controller: usize, event: &[usize; 2]) {
        assert_eq!(event[0], script(|script| script.actors[0]));
        log!("event MeleeAttack {}", who(event[1]));
    }
    pub extern "win64" fn update_view(view: usize) {
        log!("view {}", part(KIND_VIEW, view));
    }
    pub extern "win64" fn update_area(area: usize) {
        log!("area {}", part(KIND_AREA, area));
    }
    pub extern "win64" fn update_selector(selector: usize) {
        log!("selector {}", part(KIND_SELECTOR, selector));
    }
    pub unsafe extern "win64" fn select(selector: usize, target: *mut u32) -> *mut u32 {
        let index = part(KIND_SELECTOR, selector);
        log!("select {index}");
        // Handles are the numbers of people plus 1, and 0 is nobody, who stands for the fighter here.
        let who = answers(|it| it.selectors[index].2);
        // SAFETY: the caller gives the place for the result.
        unsafe { target.write(if who == 0 { 0 } else { who as u32 + 1 }) };
        target
    }
    /// Plays an animation to stand otherwise.
    pub extern "win64" fn animate(_actor: usize, action: u32, _input: u32) -> bool {
        const STOP_IDLE: u32 = 0x28;
        let step = usize::from(action != STOP_IDLE);
        log!("{}", ["stop idle", "crouch"][step]);
        answers(|it| it.can_change_stance[step])
    }
    pub extern "win64" fn leave_cover(_actor: usize) {
        log!("leave cover");
        let (controller, is_crouched) = script(|script| (script.controller, script.answers.leaves_cover_crouched));
        let stance: u32 = if is_crouched { 2 } else { 1 };
        // SAFETY: both stances in the controller.
        unsafe { ptr::with_exposed_provenance_mut::<[u32; 2]>(controller + 0x74).write([stance; 2]) };
    }
}

const KIND_AIM: usize = 0;
const KIND_VIEW: usize = 1;
const KIND_AREA: usize = 2;
const KIND_SELECTOR: usize = 3;
/// What the game asks an actor for. Only the address matters.
const CONFIDENCE: usize = 0x77;

/// Our side of the same.
pub struct Mock;

pub fn actor(who: usize) -> ActorKey {
    KeyData::from_ffi((1 << 32) | (who as u64 + 1)).into()
}

fn number(key: impl Key) -> usize {
    (key.data().as_ffi() as u32 - 1) as usize
}

fn key<K: Key>(index: usize) -> K {
    KeyData::from_ffi((1 << 32) | (index as u64 + 1)).into()
}

fn after(seconds: Option<f32>) -> f32 {
    seconds.unwrap_or(-1.0)
}

fn report(now: f32) -> Report {
    answers(|it| Report {
        is_detected: it.level > 0,
        is_known: it.flags[0],
        is_lost: it.flags[1],
        is_suspected: it.flags[2],
        is_investigated: it.flags[3],
        is_confirmed: it.flags[4],
        detected_at: clock_at(now - it.detected_ago),
    })
}

fn clock_at(seconds: f32) -> TimeStamp {
    TimeStamp::from_now(seconds, Clock::default())
}

fn body_part(number: u32) -> Option<BodyPart> {
    [None, Some(BodyPart::Eyes), Some(BodyPart::Head), Some(BodyPart::Torso), Some(BodyPart::Feet)][number as usize]
}

impl Parts for Mock {
    fn readiness(&self, _: &Fighter) -> Readiness {
        answers(|it| Readiness {
            is_processed: !it.ready[0],
            is_present: !it.ready[1],
            is_seated: it.ready[2] && !it.ready[3],
            is_knocked_out: it.ready[5],
            is_paralyzed: it.ready[6],
            is_fading: it.ready[4],
            is_held_by_scene: it.ready[7],
        })
    }
    fn condition(&self, _: &Fighter) -> Condition {
        answers(|it| Condition {
            is_behind_cover: (2..6).contains(&it.stance) && it.gun != 6 && it.gun != 8,
            is_helpless: it.is_helpless,
            is_busy: it.is_talking || it.strikes || it.casts || it.ignores,
        })
    }
    fn confidence(&self, _: &Fighter) -> f32 {
        answers(|it| it.confidence)
    }
    fn is_pathing(&self, _: &Fighter) -> bool {
        answers(|it| it.is_pathing)
    }
    fn is_dead(&self, actor: ActorKey) -> bool {
        answers(|it| it.is_dead[number(actor)])
    }
    fn is_attacking(&self, _: &Fighter) -> bool {
        answers(|it| it.attacks[0] || it.attacks[1])
    }
    fn is_striking(&self, _: &Fighter) -> bool {
        answers(|it| it.is_loaded && it.strikes)
    }
    fn is_in_active_combat(&self, _: &Fighter) -> bool {
        answers(|it| it.is_active)
    }
    fn is_crouching(&self, _: &Fighter) -> bool {
        answers(|it| it.stance == 1)
    }
    fn stop_moving(&mut self, _: &mut Fighter) {
        log!("stop moving");
    }
    fn follow_path(&mut self, _: &mut Fighter) {
        log!("follow path");
    }
    fn change_stance(&mut self, fighter: &mut Fighter, step: StanceStep) -> bool {
        let index = match step {
            StanceStep::StopIdle => 0,
            StanceStep::ToggleCrouch => 1,
            StanceStep::LeaveCover => 2,
        };
        log!("{}", ["stop idle", "crouch", "leave cover"][index]);
        if step == StanceStep::LeaveCover {
            let is_crouched = answers(|it| it.leaves_cover_crouched);
            fighter.stances.force(if is_crouched { Stance::Crouched } else { Stance::Normal });
        }
        answers(|it| it.can_change_stance[index])
    }
    fn turn_to(&mut self, _: &Fighter, look_at: Option<LookAt>) {
        match look_at {
            Some(LookAt { aim, tolerance: [left, right], speed, acceleration }) => {
                log!("turn {} {left} {right} {speed} {acceleration}", number(aim));
            }
            None => log!("turn nowhere"),
        }
    }
    fn announce(&mut self, _: &Fighter, mood: Mood) {
        log!("announce {}", mood as u32);
    }
    fn announce_active(&mut self, _: &Fighter, is_active: bool) {
        log!("active {is_active}");
    }
    fn say(&mut self, _: &mut Fighter, line: Line, interrupts: bool, quiet_for: Option<f32>) -> bool {
        log!("say {} {interrupts} {}", line as u32, after(quiet_for));
        false
    }
    fn is_quiet(&self, _: &Fighter, _: Line) -> bool {
        answers(|it| !it.may_taunt)
    }
    fn postpone(&mut self, _: &mut Fighter, line: Line, [min, max]: [f32; 2]) {
        let seconds = script(|script| script.random.as_mut().unwrap().between(min, max));
        log!("postpone {} {seconds}", line as u32);
    }
    fn report(&self, _: &Fighter, _: ActorKey) -> Report {
        report(script(|script| script.now))
    }
    fn look(&mut self, _: &Fighter, _: ActorKey) -> Option<Awareness> {
        answers(|it| it.look).map(|(in_sight, unobstructed, part, place, visible)| Awareness {
            in_sight,
            unobstructed,
            visible_part: body_part(part),
            unobstructed_place: place.into(),
            visible_place: visible.into(),
            ..Awareness::default()
        })
    }
    fn was_observed(&self, _: &Fighter, _: ActorKey) -> bool {
        answers(|it| it.was_observed)
    }
    fn is_searching(&self, _: &Fighter) -> bool {
        answers(|it| it.searching > 0)
    }
    fn weigh(&mut self, _: &Fighter) -> Weighing {
        let [own, targets] = answers(|it| it.strengths);
        Weighing { strengths: Strengths { own, targets }, is_frenzied: answers(|it| it.aggression == 3.0) }
    }
    fn count_attacker(&mut self, _: &Fighter, target: ActorKey, attacks: bool) {
        log!("{} {}", if attacks { "attacks" } else { "attacks no longer" }, number(target));
    }
    fn tell_group_of_attack(&mut self, _: &Fighter, attacker: ActorKey) {
        log!("attacked by {}", number(attacker));
    }
    fn has_dangers(&self) -> bool {
        answers(|it| it.danger_ago.is_some())
    }
    fn dangers_changed_at(&self) -> TimeStamp {
        script(|script| clock_at(script.now - script.answers.danger_ago.unwrap_or(0.0)))
    }
    fn find_dangers(&mut self, _: &Fighter) -> DangerReport {
        script(|script| {
            let now = script.now;
            let dangers = &script.answers.dangers;
            DangerReport {
                dangers: dangers
                    .iter()
                    .map(|&(id, ago)| Danger { id: ThreatId(id), began_at: clock_at(now - ago) })
                    .collect(),
                score: script.answers.score,
                near_misses: script.answers.near_misses.iter().map(|&who| actor(who)).collect(),
            }
        })
    }
    fn prepare_weapons(&mut self, _: &mut Fighter) {
        log!("prepare weapons");
    }
    fn update_weapons(&mut self, _: &mut Fighter) {
        log!("weapons");
    }
    fn renew_weapons(&mut self, _: &mut Fighter, has_new_style: bool) {
        log!("renew weapons {has_new_style}");
    }
    fn update_tree(&mut self, _: &mut Fighter) {
        log!("tree");
    }
    fn restart_tree(&mut self, _: &mut Fighter) {
        log!("restart");
    }
    fn end_tree(&mut self, _: &mut Fighter) {
        log!("end tree");
    }
    fn end_aim(&mut self, _: &Fighter, aim: AimKey) {
        log!("end aim {}", number(aim));
    }
    fn end_view(&mut self, _: &Fighter, view: ViewKey) {
        log!("end view {}", number(view));
    }
    fn end_area(&mut self, _: &Fighter, area: AreaKey) {
        log!("end area {}", number(area));
    }
    fn end_selector(&mut self, _: &Fighter, selector: SelectorKey) {
        log!("end selector {}", number(selector));
    }
    fn abort_tree(&mut self, _: &mut Fighter, tree: Name) {
        log!("abort {tree}");
    }
    fn update_area(&mut self, _: &mut Fighter, area: AreaKey) -> Option<u32> {
        let index = number(area);
        let (is_time, is_enabled, is_active, rank) = answers(|it| it.areas[index]);
        if is_time && is_enabled {
            log!("area {index}");
        }
        (is_enabled && is_active).then_some(rank)
    }
    fn update_selector(&mut self, _: &mut Fighter, selector: SelectorKey) -> u32 {
        let index = number(selector);
        let (flags, rank, _) = answers(|it| it.selectors[index]);
        if flags & 2 == 0 {
            log!("selector {index}");
        }
        rank
    }
    fn select(&mut self, _: &Fighter, selector: SelectorKey) -> Option<ActorKey> {
        let index = number(selector);
        let (flags, _, who) = answers(|it| it.selectors[index]);
        if flags & 3 != 1 {
            return None;
        }
        log!("select {index}");
        (who > 0).then(|| actor(who))
    }
    fn is_valid_target(&self, _: &Fighter, _: ActorKey) -> bool {
        answers(|it| it.is_valid)
    }
    fn update_aim(&mut self, _: &mut Fighter, aim: AimKey) {
        // Time is over for each whose flags allow it.
        if answers(|it| it.aims[number(aim)].0) & 2 == 0 {
            log!("aim {}", number(aim));
        }
    }
    fn rank_aim(&self, aim: AimKey) -> Option<[u32; 2]> {
        let (flags, general, current, _) = answers(|it| it.aims[number(aim)]);
        (flags & 0x4003 == 1).then_some([general, current])
    }
    fn renew_aim(&mut self, _: &Fighter, aim: AimKey) {
        log!("renew aim {}", number(aim));
    }
    fn is_aim_new(&self, aim: AimKey, _: Clock) -> bool {
        answers(|it| it.aims[number(aim)].3)
    }
    fn aim_manner(&self, _: &Fighter, aim: AimKey) -> AimManner {
        answers(|it| match (it.aims[number(aim)].0, it.reach) {
            (flags, _) if flags >> 4 & 1 != 0 => AimManner::Free,
            (flags, Some(angles)) if flags >> 7 & 1 != 0 => AimManner::Reach(angles),
            _ => AimManner::Race(it.race),
        })
    }
    fn update_view(&mut self, _: &mut Fighter, view: ViewKey) -> Option<u32> {
        let index = number(view);
        let (flags, rank) = answers(|it| it.views[index]);
        if flags & 2 == 0 {
            log!("view {index}");
        }
        (flags & 3 == 1).then_some(rank)
    }
    fn hold_view(&mut self, _: &Fighter) {
        log!("hold view");
    }
    fn hear(&mut self, _: &mut Fighter, _: Listener, event: &Event) {
        match event {
            Event::MeleeAttack { target, .. } => log!("event MeleeAttack {}", target.map_or(0, number)),
            _ => log!("event {:?}", event.kind()),
        }
    }
}

/// All functions that are replaced while a fight goes on.
fn stand_ins() -> Vec<(usize, *const c_void)> {
    macro_rules! list {
        ($($address:literal => $function:ident),* $(,)?) => {
            vec![$(($address, theirs::$function as *const c_void)),*]
        };
    }
    list![
        0x1_40e7_5ff0 => in_combat_furniture, 0x1_40e4_4af0 => is_fading, 0x1_410b_74a0 => is_helpless,
        0x1_40e1_3750 => casts, 0x1_40df_f300 => ignores, 0x1_40da_f800 => is_pathing,
        0x1_40e0_0b50 => starts_attack, 0x1_40e0_0c50 => is_mid_attack, 0x1_410a_2b30 => is_valid,
        0x1_403f_4d70 => is_loaded, 0x1_40e0_0d10 => is_bashing, 0x1_40df_f2b0 => is_active,
        0x1_4102_87b0 => was_observed, 0x1_4102_8210 => level, 0x1_4102_8280 => report, 0x1_40da_a340 => look,
        0x1_4102_e5f0 => nothing, 0x1_410a_86e0 => find_dangers, 0x1_4108_dda0 => near_misses,
        0x1_41b1_14b0 => nothing, 0x1_4102_33b0 => may_taunt, 0x1_4102_2d00 => say, 0x1_4102_3410 => postpone,
        0x1_40da_eda0 => stop_moving, 0x1_40df_e540 => announce, 0x1_40d9_05c0 => announce_active,
        0x1_4102_6d20 => count, 0x1_4102_6d70 => count_off, 0x1_4102_91b0 => member_attacked,
        0x1_4103_e3e0 => prepare_weapons, 0x1_4103_e680 => update_weapons, 0x1_410b_f7e0 => update_tree,
        0x1_410b_fa50 => restart_tree, 0x1_408a_2680 => restart_tree, 0x1_4102_ef00 => nothing,
        0x1_408a_5b50 => hit, 0x1_408a_5d40 => area_changed, 0x1_4109_0510 => new_threat,
        0x1_4109_0700 => unreachable, 0x1_40db_76c0 => max_angles, 0x1_40d8_75d0 => one,
        0x1_40da_fb20 => turn_to, 0x1_40da_fed0 => turn_nowhere, 0x1_40fe_f520 => same_rank,
        0x1_40ff_0a80 => renew_aim, 0x1_40ff_a0d0 => animate, 0x1_4101_0fa0 => leave_cover,
        0x1_4008_fbc0 => nothing, 0x1_40d5_b990 => nothing, 0x1_408a_5f30 => strike,
        0x1_4047_fc20 => teleport,
    ]
}

/// A fighter of the game and everything around them.
struct Theirs {
    controller: Object,
    state: Object,
    inventory: Object,
    group: Object,
    board: Object,
    threat_map: Object,
    sight: Object,
    parts: [Object; 4],
    _values: Box<[*const c_void; 8]>,
    _seat: Box<[*const c_void; 64]>,
    _scene: Object,
    _race: Object,
    _threats: Vec<Object>,
    /// A door, and what it is.
    doors: [Object; 2],
    people: [Actor; 3],
}

const THREAT_MAP: usize = 0x1_458d_3478;
const VALUES: usize = 0x1_4006_b1f0;

static VALUE_LIST: [usize; 0x40] = {
    let mut values = [0; 0x40];
    values[0x98 / 8] = CONFIDENCE;
    values
};

extern "win64" fn value_list() -> *const usize {
    VALUE_LIST.as_ptr()
}

extern "win64" fn scene() -> usize {
    script(|script| if script.answers.ready[7] { script.parts[0] + PART_SIZE * PARTS } else { 0 })
}

impl Theirs {
    fn new(game: &Game, seed: u32) -> Self {
        let mut people = [1, 2, 3].map(|index| Actor::new(game, index));
        let mut values: Box<[*const c_void; 8]> = Box::new([ptr::null(); 8]);
        values[1] = theirs::actor_value as *const c_void;
        let mut seat: Box<[*const c_void; 64]> = Box::new([ptr::null(); 64]);
        seat[0x120 / 8] = theirs::ready_sits as *const c_void;
        let race = Object::new(0x400);
        for person in &mut people {
            person.functions[0x270 / 8] = theirs::is_talking as *const c_void;
            person.functions[0x600 / 8] = theirs::is_dead as *const c_void;
            person.functions[0x2e0 / 8] = scene as *const c_void;
            person.actor.set(0x58, values.as_ptr());
            person.actor.set(0x128, seat.as_ptr());
            person.actor.set(0x418, race.address());
        }
        let threats: Vec<_> = (0..6_u32)
            .map(|id| {
                let mut threat = Object::new(0x80);
                threat.set(8, 1000_u32);
                threat.set(0x10, id);
                threat
            })
            .collect();
        // One more behind the aims is the scene that holds somebody.
        let mut parts = [PARTS + 1, PARTS, PARTS, PARTS].map(|count| Object::new(count * PART_SIZE));
        let [controller, state, inventory, group, board, threat_map, sight] =
            [0x190, 0xc0, 0x200, 0x130, 0x50, 0x80, 0x60].map(Object::new);
        // Each kind has one table of functions.
        let tables = [
            kept_table(&[(0x68, theirs::update_aim as *const c_void), (0x70, theirs::end_aim as _)]),
            kept_table(&[(0x28, theirs::update_view as *const c_void), (0x30, theirs::end_view as _)]),
            kept_table(&[(0x60, theirs::update_area as *const c_void), (0x68, theirs::end_area as _)]),
            kept_table(&[
                (0x28, theirs::update_selector as *const c_void),
                (0x30, theirs::select as _),
                (0x38, theirs::end_selector as _),
            ]),
        ];
        for (kind, part) in parts.iter_mut().enumerate() {
            for index in 0..PARTS {
                part.set(index * PART_SIZE, tables[kind]);
                // Somebody else holds on to it too.
                part.set(index * PART_SIZE + 8, 1000_u32);
            }
        }
        script(|script| {
            *script = Script::default();
            script.actors = people.each_ref().map(Actor::address);
            script.controller = controller.address();
            script.parts = parts.each_ref().map(Object::address);
            script.sight = sight.address();
            script.threats = threats.iter().map(Object::address).collect();
        });
        let mut this = Self {
            controller,
            state,
            inventory,
            group,
            board,
            threat_map,
            sight,
            parts,
            _values: values,
            _seat: seat,
            _scene: Object::new(0x40),
            _race: race,
            _threats: threats,
            doors: [0x100, 0x20].map(Object::new),
            people,
        };
        this.doors[0].set(0xe0, this.doors[1].address());
        this.begin(game, seed);
        this
    }

    fn begin(&mut self, game: &Game, seed: u32) {
        // SAFETY: the constructors of `CombatEventSource` and `CombatState`, for memory that is large enough.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_408a_7270)(self.controller.address());
            for (offset, part) in
                [(0x40, &self.group), (0x48, &self.state), (0x50, &self.inventory), (0x58, &self.board)]
            {
                self.controller.set(offset, part.address());
            }
            game.function::<unsafe extern "win64" fn(usize)>(0x1_4100_1430)(self.board.address());
            self.controller.set(0x60, 1_usize);
            self.controller.set(0x68, self.people[0].handle());
            self.controller.set(0x74, [1_u32, 1]);
            game.random(seed);
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4108_c6b0)(
                self.state.address(),
                self.controller.address(),
            );
        }
        for (kind, (offset, size)) in [(0x98, 0xa8), (0xc0, 0xd0), (0xe0, 0xf0), (0x100, 0x110)].into_iter().enumerate()
        {
            let list: Box<[usize]> = (0..PARTS).map(|index| self.parts[kind].address() + index * PART_SIZE).collect();
            self.controller.set(offset, Box::leak(list).as_ptr());
            self.controller.set(offset + 8, PARTS as u32);
            self.controller.set(size, PARTS as u32);
        }
    }

    /// Puts the answers where the game looks for them itself.
    fn arrange(&mut self, game: &Game, answers: &Answers, now: f32, before: f32) {
        let it = answers;
        let fighter = &mut self.people[0];
        let bit = |is_set: bool, bit: u32| u32::from(is_set) << bit;
        fighter.actor.set(0x2d0, bit(!it.ready[0], 1) | bit(it.ready[6], 31));
        fighter.actor.set(0xf0, usize::from(!it.ready[1]));
        // Somebody of the lowest level is as good as not there without the other.
        fighter.process.set(0xdf, 0_u8);
        fighter.actor.set(0x130, bit(it.ready[5], 21) | bit(it.strikes, 25));
        fighter.actor.set(0x134, it.stance << 11 | it.gun << 14);
        fighter.actor.set(0x440, bit(it.ready[7], 3));
        self._race.set(0x1c8, it.race);
        self.group.set(0x98, it.searching);
        self.group.set(0x88, it.strengths[0]);
        self.group.set(0x94, it.strengths[1]);

        // As many entries of the map as are free, or not.
        self.threat_map.set(0x14, [8_u32, 8 - u32::from(it.danger_ago.is_some())]);
        self.threat_map.set(0x40, now - it.danger_ago.unwrap_or(0.0));
        for &(id, ago) in &it.dangers {
            self._threats[id as usize].set(0x48, now - ago);
        }
        if let Some((in_sight, unobstructed, part, place, visible)) = it.look {
            self.sight.set(0x10, place);
            self.sight.set(0x1c, visible);
            self.sight.set(0x50, bit(in_sight, 2) | bit(unobstructed, 3) | part << 4);
        }
        for index in 0..PARTS {
            let at = index * PART_SIZE;
            let (flags, general, current, is_new) = it.aims[index];
            self.parts[KIND_AIM].set(at + 0x28, [general, current]);
            self.parts[KIND_AIM].set(at + 0x34, flags);
            // Times are over, and the start says when it was brought up to date.
            self.parts[KIND_AIM].set(at + 0x38, [if is_new { now } else { now - 5.0 }, -1.0]);
            self.parts[KIND_VIEW].set(at + 0x28, [it.views[index].1, it.views[index].0]);
            let (is_time, is_enabled, is_active, rank) = it.areas[index];
            self.parts[KIND_AREA].set(at + 0x20, [now, if is_time { -1.0 } else { 1.0 }]);
            self.parts[KIND_AREA].set(at + 0x28, rank);
            self.parts[KIND_AREA].set(at + 0x2c, [is_enabled, is_active]);
            self.parts[KIND_SELECTOR].set(at + 0x1c, [it.selectors[index].1, it.selectors[index].0]);
        }
        // SAFETY: a number and a pointer of the game.
        unsafe {
            *game.global::<f32>(LAST_TIME) = before;
            *game.global::<usize>(THREAT_MAP) = self.threat_map.address();
        }
    }

    /// When somebody fled through a door, if they did.
    fn door(&self, game: &Game) -> Option<TimeStamp> {
        type Read = unsafe extern "win64" fn(usize, &mut (usize, f32), usize) -> *const (usize, f32);
        const DOOR: usize = 0x1_45ad_94e0;

        let mut found = (0, 0.0);
        // SAFETY: `CombatBlackboard::GetValue`, which fills `found`.
        unsafe { game.function::<Read>(0x1_4114_2560)(self.board.address(), &mut found, DOOR) };
        (found.0 != 0).then(|| TimeStamp::from_now(found.1, Clock::default()))
    }

    /// Which part of a kind the controller has chosen.
    fn chosen(&self, offset: usize, kind: usize) -> Option<usize> {
        let address: usize = self.controller.get(offset);
        (address != 0).then(|| (address - self.parts[kind].address()) / PART_SIZE)
    }
}

/// A table with these functions in it.
fn kept_table(functions: &[(usize, *const c_void)]) -> usize {
    let mut table: Box<[*const c_void; 32]> = Box::new([ptr::null(); 32]);
    functions.iter().for_each(|&(offset, function)| table[offset / 8] = function);
    Box::leak(table).as_ptr() as usize
}

/// What can happen to a fighter.
#[derive(Clone, Copy, Debug)]
enum Step {
    Update,
    UpdateFar,
    UpdateTarget,
    SetTarget(usize),
    Hit(usize),
    Stand(u32),
    Pause,
    Resume,
    ComeNear(bool, bool),
    ShouldStop,
    SetInactive(bool),
    Disarmed,
    Unreachable {
        who: usize,
        x: f32,
        distance: f32,
        grows: bool,
    },
    Flee(bool),
    Hide(bool),
    Hurt(f32),
    Shoot,
    Strike(usize),
    /// Takes an aim (0), a view (1) or a selector (3) away, or puts it back.
    Toggle {
        kind: usize,
        index: usize,
    },
    /// Whether it leads to another place.
    Door(bool),
}

impl Step {
    fn new(random: &mut Random) -> Self {
        let coin = |random: &mut Random| random.below(2) == 0;
        match random.below(28) {
            0..8 => Self::Update,
            8 | 9 => Self::UpdateFar,
            10 | 11 => Self::UpdateTarget,
            12 | 13 => Self::SetTarget(random.below(3) as usize),
            14 => Self::Hit(1 + random.below(2) as usize),
            15 => Self::Stand(random.below(6)),
            16 => {
                if coin(random) {
                    Self::Pause
                } else {
                    Self::Resume
                }
            }
            17 => Self::ComeNear(coin(random), coin(random)),
            18 => Self::ShouldStop,
            19 => Self::SetInactive(coin(random)),
            20 => {
                if coin(random) {
                    Self::Disarmed
                } else {
                    Self::Shoot
                }
            }
            21 => Self::Unreachable {
                who: random.below(3) as usize,
                x: random.unit(),
                distance: random.below(4) as f32,
                grows: coin(random),
            },
            22 => {
                if coin(random) {
                    Self::Flee(coin(random))
                } else {
                    Self::Hide(coin(random))
                }
            }
            23 => Self::Strike(1 + random.below(2) as usize),
            24 => Self::Door(coin(random)),
            25 | 26 => Self::Toggle {
                kind: [KIND_AIM, KIND_VIEW, KIND_SELECTOR][random.below(3) as usize],
                index: random.below(PARTS as u32) as usize,
            },
            _ => Self::Hurt(random.below(3) as f32),
        }
    }
}

const NOWHERE: Place = Place { position: Vec3::ZERO, space: None };

fn theirs_do(game: &Game, step: Step, theirs: &mut Theirs) {
    type Plain = unsafe extern "win64" fn(usize);
    type With = unsafe extern "win64" fn(usize, usize);
    type WithFlag = unsafe extern "win64" fn(usize, bool);

    let it = theirs.controller.address();
    let people = theirs.people.each_ref().map(Actor::address);
    let somebody = |who: usize| if who == 0 { 0 } else { people[who] };
    // SAFETY: the signatures of the methods of `CombatController` and `CombatState` that the steps are named after.
    unsafe {
        let plain = |address: usize| game.function::<Plain>(address)(it);
        match step {
            Step::Update => plain(0x1_4089_d3b0),
            Step::UpdateFar => plain(0x1_4089_d540),
            Step::UpdateTarget => plain(0x1_4089_e7d0),
            Step::SetTarget(who) => game.function::<With>(0x1_4089_e440)(it, somebody(who)),
            Step::Hit(who) => game.function::<With>(0x1_4089_d990)(it, people[who]),
            Step::Stand(stance) => {
                let has_worked =
                    game.function::<unsafe extern "win64" fn(usize, u32) -> bool>(0x1_4089_ed40)(it, stance);
                log!("stands {has_worked}");
            }
            Step::Pause => plain(0x1_4089_ff80),
            Step::Resume => plain(0x1_4089_ffb0),
            Step::ComeNear(before, now) => {
                let level = |is_near| u32::from(!is_near);
                game.function::<unsafe extern "win64" fn(usize, u32, u32)>(0x1_4089_d760)(
                    it,
                    level(before),
                    level(now),
                );
            }
            Step::ShouldStop => {
                let stops = game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_4089_e290)(it);
                log!("stops {stops}");
            }
            Step::SetInactive(is_inactive) => game.function::<WithFlag>(0x1_408a_0000)(it, is_inactive),
            Step::Disarmed => plain(0x1_4089_db20),
            Step::Unreachable { who, x, distance, grows } => {
                let place = [x.to_bits(), 0, 0, 0, 0, 0];
                game.function::<unsafe extern "win64" fn(usize, usize, *const u32, f32, bool)>(0x1_4108_e9c0)(
                    theirs.state.address(),
                    somebody(who),
                    place.as_ptr(),
                    distance,
                    grows,
                );
            }
            Step::Flee(flees) => theirs.state.set(0x6d, flees),
            Step::Hide(hides) => {
                let hiding: u32 = *game.global(0x1_45ad_94f8);
                theirs.board.set(0x48, if hides { hiding } else { 0 });
            }
            Step::Hurt(damage) => game.function::<unsafe extern "win64" fn(usize, usize, f32)>(0x1_4108_cdf0)(
                theirs.state.address(),
                people[1],
                damage,
            ),
            Step::Shoot => game.function::<Plain>(0x1_4108_cd30)(theirs.state.address()),
            Step::Strike(who) => game.function::<With>(0x1_4089_dcd0)(it, people[who]),
            Step::Toggle { kind, index } => {
                let part = theirs.parts[kind].address() + index * PART_SIZE;
                let (list, add, remove) = match kind {
                    KIND_AIM => (0x98, 0x1_408a_00c0, 0x1_408a_0170),
                    KIND_VIEW => (0xc0, 0x1_408a_0a00, 0x1_408a_0a70),
                    _ => (0x100, 0x1_4089_e960, 0x1_4089_e9d0),
                };
                let parts: *const usize = theirs.controller.get(list);
                let count = theirs.controller.get::<u32>(list + 0x10) as usize;
                let is_there = std::slice::from_raw_parts(parts, count).contains(&part);
                game.function::<With>(if is_there { remove } else { add })(it, part);
            }
            Step::Door(leads_on) => {
                theirs.doors[1].set(0x1a, if leads_on { 0x20_u8 } else { 0x1f });
                game.function::<With>(0x1_4108_ce70)(theirs.state.address(), theirs.doors[0].address());
            }
        }
    }
    // What the game does without a call.
    if theirs.inventory.get::<f32>(0x1ac) == -1.0 {
        theirs.inventory.set(0x1ac, 5.0_f32);
        log!("renewed weapons");
    }
    if theirs.people[0].actor.get::<u32>(0x43c) & 0x20000 != 0 {
        theirs.people[0].actor.set(0x43c, 0_u32);
        log!("held view");
    }
}

fn ours_do(step: Step, fighter: &mut Fighter, settings: &FightSettings, tick: Tick) {
    let (parts, clock) = (&mut Mock, tick.clock);
    let somebody = |who: usize| (who > 0).then(|| actor(who));
    match step {
        Step::Update => fighter.update(parts, settings, tick),
        Step::UpdateFar => fighter.update_far(parts, settings, tick),
        Step::UpdateTarget => fighter.update_target(parts, settings, clock),
        Step::SetTarget(who) => fighter.set_target(somebody(who), parts, settings, clock),
        Step::Hit(who) => {
            fighter.be_hit(actor(who), parts, settings, clock);
        }
        Step::Stand(stance) => {
            let stance =
                [Stance::Any, Stance::Normal, Stance::Crouched, Stance::Cover, Stance::Idle, Stance::CoverIdle]
                    [stance as usize];
            let has_worked = fighter.stand(stance, parts);
            log!("stands {has_worked}");
        }
        Step::Pause => fighter.pause(parts),
        Step::Resume => fighter.resume(parts),
        Step::ComeNear(before, now) => {
            fighter.change_distance(before, now, None, parts, &settings.turning);
        }
        Step::ShouldStop => {
            let stops = fighter.should_stop(parts);
            log!("stops {stops}");
        }
        Step::SetInactive(is_inactive) => fighter.set_inactive(is_inactive, parts),
        Step::Disarmed => fighter.lose_weapon(&settings.disarming, clock),
        Step::Unreachable { who, x, distance, grows } => {
            let place = Place { position: Vec3::X * x, ..NOWHERE };
            fighter.cannot_reach(somebody(who), place, distance, grows, parts, clock);
        }
        Step::Flee(flees) => fighter.state.is_fleeing = flees,
        Step::Hide(hides) => fighter.board.flags.set(Flags::HIDING, hides),
        Step::Hurt(damage) => fighter.state.past.be_attacked(damage, &settings.damage, clock),
        Step::Shoot => fighter.begin_shooting(parts, settings, clock),
        Step::Strike(who) => {
            let event = Event::MeleeAttack { attacker: actor(0), target: Some(actor(who)) };
            fighter.attack(&event, parts, clock);
        }
        Step::Toggle { kind: KIND_AIM, index } => {
            if fighter.aims.all().contains(&key(index)) {
                fighter.remove_aim(key(index), parts, &settings.turning, clock);
            } else {
                fighter.aims.add(key(index));
            }
        }
        Step::Toggle { kind: KIND_VIEW, index } => {
            if !fighter.views.all().contains(&key(index)) {
                fighter.views.add(key(index));
            } else if fighter.views.remove(key(index)) {
                fighter.views.choose(|view| {
                    let (flags, rank) = answers(|it| it.views[number(view)]);
                    (flags & 3 == 1).then_some(rank)
                });
            }
        }
        Step::Toggle { index, .. } => {
            if fighter.selectors.all().contains(&key(index)) {
                fighter.selectors.remove(key(index));
            } else {
                fighter.selectors.add(key(index));
            }
        }
        Step::Door(true) => fighter.use_door(key(0), clock),
        Step::Door(false) => {}
    }
}

/// The game changes its weapons without a call, so their place among the others is not known.
fn normalized(log: &str) -> Vec<String> {
    let mut lines: Vec<_> = log.lines().filter(|line| !line.starts_with("renew weapons")).map(str::to_owned).collect();
    lines.retain(|line| line != "hold view" && line != "event Hit");
    if log.contains("renew weapons") {
        lines.push("renewed weapons".to_owned());
    }
    if log.contains("hold view") {
        lines.push("held view".to_owned());
    }
    lines
}

fn theirs_normalized(log: &str) -> Vec<String> {
    log.lines().filter(|line| *line != "event Hit").map(str::to_owned).collect()
}

/// Ends the fight on both sides. What the game only does to its own memory is left out.
fn end(
    game: &mut Game,
    fighter: Fighter,
    theirs: &Theirs,
    mut replacements: Vec<(usize, *const c_void)>,
) -> Result<(), TestCaseError> {
    /// The game's main object, which has a flag for the end of the program.
    const MAIN: usize = 0x1_458c_f080;

    let program = Object::new(0x1010);
    // SAFETY: a pointer of the game, for as long as `program` is there.
    let previous = unsafe { game.global::<usize>(MAIN).replace(program.address()) };
    replacements.extend([
        (0x1_410b_f690, theirs::end_tree as *const c_void),
        (0x1_4102_6770, theirs::nothing as _),
        (0x1_4108_c860, theirs::nothing as _),
        (0x1_4103_e1f0, theirs::nothing as _),
        (0x1_4100_1480, theirs::nothing as _),
        (0x1_408a_7890, theirs::nothing as _),
        (0x1_408a_7700, theirs::nothing as _),
        (0x1_41b0_f2e0, theirs::nothing as _),
        (0x1_41b1_11f0, theirs::nothing as _),
        (0x1_41b1_1be0, theirs::nothing as _),
    ]);
    let pointer = ptr::from_ref(&*game);
    // SAFETY: the destructor of `CombatController`, without what gives memory back, and stand-ins as before.
    unsafe {
        replaced(game, &replacements, || {
            (*pointer).function::<unsafe extern "win64" fn(usize)>(0x1_4089_cc70)(theirs.controller.address());
        });
        *game.global::<usize>(MAIN) = previous;
    }
    let their_log = script(|script| std::mem::take(&mut script.log));
    fighter.end(&mut Mock);
    let our_log = script(|script| std::mem::take(&mut script.log));
    prop_assert_eq!(normalized(&our_log), theirs_normalized(&their_log), "end");
    Ok(())
}

/// All settings of the frame, the same on both sides.
fn vary_settings(game: &Game, seed: u32) -> FightSettings {
    let mut shared = Shared::default();
    FightSettings {
        visibility: shared.vary(game, seed),
        courage: shared.vary(game, seed),
        dangers: shared.vary(game, 0),
        damage: shared.vary(game, 0),
        lines: shared.vary(game, 0),
        far: shared.vary(game, 0),
        turning: shared.vary(game, seed),
        disarming: shared.vary(game, seed),
    }
}

/// Compares everything that both remember.
fn compare(
    game: &Game,
    fighter: &Fighter,
    theirs: &Theirs,
    settings: &FightSettings,
    clock: Clock,
    now: f32,
) -> Result<(), TestCaseError> {
    let mut buffer = Saving::new();
    // SAFETY: `CombatState::SaveGame`.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize, *mut Saving)>(0x1_4108_ec60)(
            theirs.state.address(),
            &mut buffer,
        );
    }
    prop_assert_eq!(saved_state(&fighter.state, clock), buffer.written());
    let it = &theirs.controller;
    let handle = |actor: Option<ActorKey>| actor.map_or(0, |actor| number(actor) as u32 + 1);
    prop_assert_eq!([handle(fighter.target()), handle(fighter.last_target)], it.get::<[u32; 2]>(0x6c));
    let stances = [fighter.stances.current, fighter.stances.wanted].map(|stance| stance as u32);
    prop_assert_eq!(stances, it.get::<[u32; 2]>(0x74));
    let flags = [fighter.must_stop, fighter.is_paused(), fighter.is_inactive()];
    prop_assert_eq!(flags, [0x189, 0x18b, 0x18c].map(|offset| it.get::<bool>(offset)));
    // It is a difference of two times, and the game rounds each.
    let rounding = 2.0 * now.max(2.0 * settings.far.interval) * f32::EPSILON;
    let walked = [fighter.walk_seconds, it.get(0x90)];
    prop_assert!((walked[0] - walked[1]).abs() <= rounding, "{:?}", walked);
    let ours = [
        fighter.aims.best().map(number),
        fighter.current_aim().map(number),
        fighter.views.best().map(number),
        fighter.areas.best().map(number),
        fighter.selectors.best().map(number),
    ];
    let places = [(0xb0, KIND_AIM), (0xb8, KIND_AIM), (0xd8, KIND_VIEW), (0xf8, KIND_AREA), (0x120, KIND_SELECTOR)];
    prop_assert_eq!(ours, places.map(|(offset, kind)| theirs.chosen(offset, kind)));
    // SAFETY: `IsFighting` and `IsHiding` only read, and `GetUnreachableTargetDistance` looks somebody up.
    let (asked, distances) = unsafe {
        let ask = |address, it| game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(it);
        let state = theirs.state.address();
        (
            [ask(0x1_4089_e230, it.address()), ask(0x1_4108_e4b0, state)],
            [1, 2].map(|who| {
                let who = theirs.people[who].address();
                game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(0x1_4108_e920)(state, who)
            }),
        )
    };
    prop_assert_eq!([fighter.is_fighting(), fighter.is_hiding()], asked);
    prop_assert_eq!([1, 2].map(|who| fighter.state.reach.distance(actor(who))), distances);
    prop_assert_eq!(fighter.board.get(keys::FLEE_DOOR).map(|door| door.used_at), theirs.door(game));
    Ok(())
}

/// Fights with this many steps.
fn fight(seed: u32, steps: usize) -> Result<(), TestCaseError> {
    let mut game = game();
    let mut random = Random::new(seed);
    let settings = vary_settings(&game, seed);
    prepare(&mut game);

    let mut replacements = stand_ins();
    replacements.push((VALUES, value_list as *const c_void));
    let mut now = 1.0;
    let mut theirs = {
        let clock = set_time(&game, now);
        let mut made = None;
        let pointer = ptr::from_ref(&*game);
        // SAFETY: stand-ins with the signatures of what they replace. The constructor asks for a timer of taunts.
        unsafe { replaced(&mut game, &replacements, || made = Some(Theirs::new(&*pointer, seed))) };
        script(|script| script.log.clear());
        (made.unwrap(), clock)
    };
    let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
    let mut fighter = Fighter::new(actor(0), GroupId(1), entry, &settings, &mut Random::new(seed), theirs.1);
    for index in 0..PARTS {
        fighter.aims.add(key(index));
        fighter.views.add(key(index));
        fighter.areas.add(key(index));
        fighter.selectors.add(key(index));
    }
    for kind in [
        f4_ai::combat::events::EventKind::AreaChanged,
        f4_ai::combat::events::EventKind::NewThreat,
        f4_ai::combat::events::EventKind::MeleeAttack,
        f4_ai::combat::events::EventKind::UnreachableTarget,
    ] {
        fighter.listeners.listen(kind, Listener::Tree);
    }
    let theirs = &mut theirs.0;
    // The low timer of the game begins in its controller, which was not constructed here.
    theirs.controller.set(0x88, [now, settings.far.interval]);

    for index in 0..steps {
        // After two minutes an attack is forgotten.
        let seconds = if random.below(24) == 0 { 120.0 } else { [0.0, 0.05, 0.3, 2.0][random.below(4) as usize] };
        let before: f32 = now;
        now += seconds;
        // The game only knows both times, which are rounded.
        let seconds = now - before;
        let clock = set_time(&game, now);
        let answers = Answers::new(&mut random);
        let step = match Step::new(&mut random) {
            // Without a target the game notes that it cannot reach nobody.
            Step::Unreachable { who: 0, x, distance, grows } if fighter.target().is_none() => {
                Step::Unreachable { who: 1, x, distance, grows }
            }
            step => step,
        };
        theirs.arrange(&game, &answers, now, before);
        script(|script| {
            (script.answers, script.now) = (answers, now);
            script.random = Some(game.random(seed.wrapping_add(index as u32)));
            script.log.clear();
        });
        let pointer = ptr::from_ref(&*game);
        // SAFETY: as above.
        unsafe { replaced(&mut game, &replacements, || theirs_do(&*pointer, step, theirs)) };
        let their_log = script(|script| std::mem::take(&mut script.log));
        ours_do(step, &mut fighter, &settings, Tick { clock, seconds });
        let our_log = script(|script| std::mem::take(&mut script.log));
        prop_assert_eq!(normalized(&our_log), theirs_normalized(&their_log), "{}: {:?}", index, step);

        if matches!(step, Step::Disarmed) {
            prop_assert_eq!(fighter.board.value(keys::DISARMED), TimeStamp::now(clock));
        }
        compare(&game, &fighter, theirs, &settings, clock, now)
            .map_err(|error| TestCaseError::fail(format!("{index}: {step:?}: {error}")))?;
    }
    end(&mut game, fighter, theirs, replacements)
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn whole_fights_go_the_same_way(seed: u32, steps in 1_usize..60) {
        fight(seed, steps)?;
    }
}
