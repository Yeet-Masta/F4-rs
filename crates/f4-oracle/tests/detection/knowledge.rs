//! Pairs of people through many frames: who asks, who listens, who is looked at when, and what is remembered.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_ai::detection::{
    Awareness, BodyPart, Cause, Detection, Glance, Hearers, Knowledge, KnowledgeKey, Levels, Look, Pair, Priority,
    awareness::Memory, knowledge::Near,
};
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use proptest::{collection::vec, prelude::*, sample::select};
use slotmap::SlotMap;

use super::stage::{Actor, DISABLED, Object, offset, replaced, set_time};

const ACTORS: usize = 4;
const LISTENERS: usize = 3;
/// The listener that observers have for themselves.
const OWN: usize = 0;

const LINE_TO_PART: usize = 0x898 / 8;
const COMBAT_GROUP: usize = 0x790 / 8;

/// What happened, in an order that has to be the same in both.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Looked(usize, usize),
    Joined(usize, usize, usize),
    Heard(usize, usize, usize),
    Left(usize, usize, usize),
}

/// What the game's calls get, and what they did. Each answer is used once by each side, in the same order.
#[derive(Debug, Default)]
struct Script {
    looks: Vec<(bool, Look)>,
    answers: Vec<u32>,
    ticks: Vec<i64>,
    next_look: usize,
    next_answer: usize,
    next_tick: usize,
    time: i64,
    events: Vec<Event>,
    /// Addresses of the actors and listeners.
    actors: Vec<usize>,
    listeners: Vec<usize>,
    /// Where the visible part of a target is.
    visible_place: Vec3,
    /// Whether an observer has a reason to listen.
    matters: bool,
}

impl Script {
    fn look(&mut self, observer: usize, target: usize) -> (bool, Look) {
        self.events.push(Event::Looked(observer, target));
        let look = self.looks[self.next_look % self.looks.len()];
        self.next_look += 1;
        look
    }

    fn answer(&mut self) -> u32 {
        let answer = self.answers[self.next_answer % self.answers.len()];
        self.next_answer += 1;
        answer
    }

    fn time(&mut self) -> i64 {
        self.time += self.ticks[self.next_tick % self.ticks.len()];
        self.next_tick += 1;
        self.time
    }

    fn actor(&self, address: usize) -> usize {
        self.actors.iter().position(|&actor| actor == address).unwrap_or(usize::MAX)
    }
}

static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);

fn script<R>(action: impl FnOnce(&mut Script) -> R) -> R {
    let mut script = SCRIPT.lock().unwrap_or_else(PoisonError::into_inner);
    action(script.get_or_insert_default())
}

extern "win64" fn can_look(_manager: usize, observer: usize, target: usize) -> bool {
    script(|script| {
        let pair = (script.actor(observer), script.actor(target));
        script.look(pair.0, pair.1).0
    })
}

/// What `CalculateDetectionFormula` leaves for its caller.
unsafe extern "win64" fn calculate(_observer: usize, _target: usize, data: *mut u8) {
    script(|script| {
        let look = script.looks[(script.next_look - 1) % script.looks.len()].1;
        script.visible_place = look.visible_place;
        // SAFETY: these are fields of the data.
        unsafe {
            data.cast::<u32>().write(look.visible_part.map_or(0, part_number));
            data.add(0x64).write(u8::from(look.in_sight));
            data.add(0x65).write(u8::from(look.unobstructed));
            data.add(0x74).cast::<[f32; 3]>().write(look.noticed_place.to_array());
            data.add(0x80).cast::<[i16; 2]>().write([look.levels.sight, look.levels.sound]);
            data.add(0x84).cast::<u32>().write(look.cause as u32);
        }
    });
}

unsafe extern "win64" fn visible_place(_actor: usize, place: *mut [f32; 3], _part: u32) -> *mut [f32; 3] {
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write(script(|script| script.visible_place).to_array()) };
    place
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn precise_time() -> i64 {
    script(Script::time)
}

fn note(listener: usize, knowledge: usize, event: fn(usize, usize, usize) -> Event) {
    // SAFETY: the game's knowledge has the handles of the two here, which are their places in the list plus 1.
    let [observer, target] = unsafe { *((knowledge + 0x10) as *const [u32; 2]) };
    script(|script| {
        let listener = script.listeners.iter().position(|&other| other == listener).unwrap_or(usize::MAX);
        script.events.push(event(listener, observer as usize - 1, target as usize - 1));
    });
}

extern "win64" fn heard(listener: usize, knowledge: usize) -> u32 {
    note(listener, knowledge, Event::Heard);
    script(Script::answer)
}

extern "win64" fn joined(listener: usize, knowledge: usize) {
    const MARK: usize = 0x1_40e6_c510;
    note(listener, knowledge, Event::Joined);
    own_listener(MARK, listener, knowledge);
}

extern "win64" fn left(listener: usize, knowledge: usize) {
    const CLEAR: usize = 0x1_40e6_c520;
    note(listener, knowledge, Event::Left);
    own_listener(CLEAR, listener, knowledge);
}

/// Calls what an observer's own listener does in the game: it keeps in the knowledge that it listens.
fn own_listener(function: usize, listener: usize, knowledge: usize) {
    if script(|script| script.listeners[OWN] == listener) {
        // SAFETY: the signature of `StandardDetectionListener::DetectionListenerAdded` and of the one for the end. The
        // game is there, as it has called this.
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(function)(listener, knowledge) };
    }
}

extern "win64" fn should_listen() -> bool {
    script(|script| script.matters)
}

fn part_number(part: BodyPart) -> u32 {
    match part {
        BodyPart::Eyes => 1,
        BodyPart::Head => 2,
        BodyPart::Torso => 3,
        BodyPart::Feet => 4,
    }
}

fn priority(number: u32) -> Option<Priority> {
    [None, Some(Priority::VeryLow), Some(Priority::Low), Some(Priority::Normal), Some(Priority::High)]
        .get(number as usize)
        .copied()
        .unwrap_or(Some(Priority::Critical))
}

/// One thing that happens to both.
#[derive(Clone, Debug)]
enum Step {
    Wait(f32),
    Request(usize, usize, u32),
    Notices(usize, usize),
    Listen(usize, usize, usize, u32),
    StopListening(usize, usize, usize),
    Run,
    Tell,
    Force(usize, usize, bool, f32),
    Hint(usize, usize, bool),
    ForgetOld(usize),
    ForgetAll(usize),
    Disable(usize, bool),
    Vanish(usize),
    LookAround(usize, usize, bool),
}

const PROCESS_LISTS: usize = 0x1_458c_ee98;
const METER: usize = 0x1_45a0_1710;
const MANAGER: usize = 0x1_45ad_4930;

/// The same people in both.
struct Both {
    game: MutexGuard<'static, Game>,
    actors: Vec<Actor>,
    listeners: Vec<Object>,
    /// Kept as long as the game knows their addresses.
    _objects: [Object; 3],
    _listener_functions: Box<[*const c_void; 8]>,
    keys: Vec<ActorKey>,
    is_there: Vec<bool>,
    ours: Detection<usize>,
    /// Our side of the script.
    script: Script,
    seconds: f32,
    clock: Clock,
}

impl Both {
    fn new(script_of_both: impl Fn() -> Script) -> Self {
        const TICKS: usize = 0x1_4384_5850;
        const MILLISECONDS: usize = 0x1_4384_5854;

        let game = game();
        // SAFETY: numbers in the image.
        unsafe {
            *game.global::<f32>(TICKS) = 1000.0;
            *game.global::<f32>(MILLISECONDS) = 0.001;
        }

        let mut actors: Vec<_> = (1..=ACTORS as u32).map(|index| Actor::new(&game, index)).collect();
        for (index, actor) in actors.iter_mut().enumerate() {
            actor.functions[LINE_TO_PART] = visible_place as *const c_void;
            actor.functions[COMBAT_GROUP] = nothing as *const c_void;
            actor.place(Vec3::new(index as f32, 10.0, -3.5));
        }
        let listener_functions = Box::new([
            ptr::null(),
            ptr::null(),
            heard as *const c_void,
            joined as *const c_void,
            left as *const c_void,
            ptr::null(),
            ptr::null(),
            ptr::null(),
        ]);
        let listeners: Vec<_> = (0..LISTENERS)
            .map(|_| {
                let mut listener = Object::new(0x10);
                listener.set(0, listener_functions.as_ptr());
                listener.set(8, 1_000_000u32);
                listener
            })
            .collect();

        let mut lists = Object::new(0x40);
        lists.set(0x30, true);
        let [manager, meter] = [Object::new(0x50), Object::new(0x100)];
        let own_listener = listeners[OWN].address();
        actors.iter_mut().for_each(|actor| actor.high.set(offset::OWN_LISTENER, own_listener));
        // SAFETY: the constructor makes a manager in memory of its size, and the other is a made-up `ProcessLists` with
        // the only field that is read.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize) -> usize>(0x140f60250)(manager.address());
            *game.global::<usize>(MANAGER) = manager.address();
            *game.global::<usize>(PROCESS_LISTS) = lists.address();
            *game.global::<usize>(METER) = meter.address();
        }

        let mut theirs = script_of_both();
        theirs.actors = actors.iter().map(|actor| actor.actor.address()).collect();
        theirs.listeners = listeners.iter().map(Object::address).collect();
        *SCRIPT.lock().unwrap_or_else(PoisonError::into_inner) = Some(theirs);

        let mut map = SlotMap::with_key();
        let keys = (0..ACTORS).map(|_| map.insert(())).collect();
        let clock = set_time(&game, 0.0);
        Self {
            game,
            actors,
            listeners,
            _objects: [lists, manager, meter],
            _listener_functions: listener_functions,
            keys,
            is_there: vec![true; ACTORS],
            ours: Detection::default(),
            script: script_of_both(),
            seconds: 0.0,
            clock,
        }
    }

    fn pair(&self, observer: usize, target: usize) -> Pair {
        Pair { observer: self.keys[observer], target: self.keys[target] }
    }

    fn know(&mut self, observer: usize, target: usize) -> Option<KnowledgeKey> {
        self.ours.know(self.pair(observer, target), FormId(0x101 + target as u32))
    }

    fn address(&self, actor: usize) -> usize {
        self.actors[actor].actor.address()
    }

    /// The game's knowledge, by the number of the target, as `AIProcess` finds it.
    fn original(&self, observer: usize, target: usize) -> usize {
        // SAFETY: the signature of `AIProcess::GetActorKnowledge`.
        unsafe {
            let find: unsafe extern "win64" fn(usize, usize) -> usize = self.game.function(0x140e46370);
            find(self.actors[observer].process.address(), self.address(target))
        }
    }

    fn apply(&mut self, step: &Step) -> Result<(), TestCaseError> {
        match *step {
            Step::Wait(seconds) => {
                self.seconds += seconds;
                self.clock = set_time(&self.game, self.seconds);
            }
            Step::Run => self.run(),
            Step::Tell => {
                // SAFETY: the signature of `ActorKnowledge::UpdateQueuedDetectionListeners`.
                unsafe { self.game.function::<unsafe extern "win64" fn()>(0x140f5d6a0)() };
                self.ours.tell(self.clock, &mut Ears { keys: &self.keys, script: &mut self.script });
            }
            Step::Disable(actor, is_disabled) => {
                self.actors[actor].actor.set(offset::FORM_FLAGS, if is_disabled { DISABLED } else { 0 });
            }
            Step::Vanish(actor) => {
                self.actors[actor].vanish(&self.game);
                self.is_there[actor] = false;
            }
            Step::Request(..) | Step::Notices(..) | Step::Listen(..) | Step::StopListening(..) => self.ask(step)?,
            _ => self.change(step),
        }
        Ok(())
    }

    /// Somebody asks or listens.
    fn ask(&mut self, step: &Step) -> Result<(), TestCaseError> {
        let clock = self.clock;
        match *step {
            Step::Request(observer, target, number) => {
                // SAFETY: the signature of `Actor::RequestDetectionState`.
                let theirs = unsafe {
                    let request: unsafe extern "win64" fn(usize, usize, u32) -> *const [i16; 0x2c] =
                        self.game.function(0x140daa340);
                    request(self.address(observer), self.address(target), number).as_ref()
                };
                let key = self.know(observer, target);
                let ours = key.and_then(|key| self.ours.request(key, priority(number)?, clock));
                let levels = theirs.map(|state| Levels { sight: state[0x26], sound: state[0x27] });
                prop_assert_eq!(ours.map(|known| known.levels), levels);
            }
            Step::Notices(observer, target) => {
                // SAFETY: the signature of `Actor::CanDetectActor`.
                let theirs = unsafe {
                    let notices: unsafe extern "win64" fn(usize, usize) -> bool = self.game.function(0x140daaa10);
                    notices(self.address(observer), self.address(target))
                };
                let key = self.know(observer, target);
                prop_assert_eq!(key.is_some_and(|key| self.ours.notices(key, clock)), theirs);
            }
            Step::Listen(observer, target, listener, number) => {
                // SAFETY: the signature of `Actor::AddDetectionListener`.
                unsafe {
                    let listen: unsafe extern "win64" fn(usize, usize, usize, u32) -> bool =
                        self.game.function(0x140daa3a0);
                    let address = self.listeners[listener].address();
                    listen(self.address(observer), self.address(target), address, number);
                }
                if let Some(key) = self.know(observer, target) {
                    let hearers = &mut Ears { keys: &self.keys, script: &mut self.script };
                    self.ours.listen(key, listener, priority(number), clock, hearers);
                }
            }
            Step::StopListening(observer, target, listener) => {
                let original = self.original(observer, target);
                if original != 0 {
                    // SAFETY: the signature of `ActorKnowledge::RemoveDetectionListener`.
                    unsafe {
                        let stop: unsafe extern "win64" fn(usize, usize) = self.game.function(0x140f5d560);
                        stop(original, self.listeners[listener].address());
                    }
                }
                let key = self.ours.find(self.pair(observer, target));
                prop_assert_eq!(key.is_some(), original != 0);
                if let Some(key) = key {
                    let hearers = &mut Ears { keys: &self.keys, script: &mut self.script };
                    self.ours.stop_listening(key, listener, hearers);
                }
            }
            _ => unreachable!("another kind of step"),
        }
        Ok(())
    }

    /// An observer learns or forgets something without a look.
    fn change(&mut self, step: &Step) {
        let clock = self.clock;
        match *step {
            Step::Force(observer, target, in_sight, seconds) => {
                let head = Vec3::new(1.0, 2.0, 3.0);
                script(|script| script.visible_place = head);
                // SAFETY: the signature of `Actor::ForceDetect`.
                unsafe {
                    let force: unsafe extern "win64" fn(usize, usize, bool, f32) = self.game.function(0x140daa730);
                    force(self.address(observer), self.address(target), in_sight, seconds);
                }
                if let Some(key) = self.know(observer, target) {
                    let seconds = if seconds >= 0.0 { seconds } else { Memory::default().forced() };
                    self.ours.force(key, place_of(target), head, in_sight, seconds, clock);
                }
            }
            Step::Hint(observer, target, is_noise) => {
                let place = Vec3::new(-7.0, 8.0, 9.5);
                let cause = if is_noise { Cause::Noise } else { Cause::Projectile };
                // SAFETY: the signature of `Actor::ForceDetectEvent`.
                unsafe {
                    let hint: unsafe extern "win64" fn(usize, usize, u32, &[f32; 3]) = self.game.function(0x140daa8d0);
                    hint(self.address(observer), self.address(target), cause as u32, &place.to_array());
                }
                if let Some(key) = self.know(observer, target) {
                    self.ours.force_hint(key, cause, place, clock);
                }
            }
            Step::ForgetOld(observer) => {
                let array = self.actors[observer].high.address() + 0x2e8;
                // SAFETY: the signature of `BSTArray::ConditionalRemove`, for the array of knowledge.
                unsafe {
                    let remove: unsafe extern "win64" fn(usize, &u64, bool) = self.game.function(0x140e66180);
                    remove(array, &0, false);
                }
                let (keys, is_there) = (&self.keys, &self.is_there);
                self.ours.forget_old(self.keys[observer], &Memory::default(), clock, |actor| {
                    keys.iter().position(|&key| key == actor).is_some_and(|index| is_there[index])
                });
            }
            Step::ForgetAll(observer) => {
                // SAFETY: the signature of `AIProcess::ClearDetection`.
                unsafe {
                    let forget: unsafe extern "win64" fn(usize) = self.game.function(0x140e46a30);
                    forget(self.actors[observer].process.address());
                }
                self.ours.forget_all(self.keys[observer]);
            }
            Step::LookAround(observer, target, matters) => {
                const SHOULD_LISTEN: usize = 0x1_40e6_4d70;

                script(|script| script.matters = matters);
                let (process, [observer_address, address]) =
                    (self.actors[observer].process.address(), [observer, target].map(|actor| self.address(actor)));
                // SAFETY: the signatures of `CheckShouldListen` and of `AIProcess::UpdateDetection` for one target.
                unsafe {
                    let update: unsafe extern "win64" fn(usize, usize, usize) = self.game.function(0x140e46930);
                    self.game.with_replaced(SHOULD_LISTEN, should_listen as *const c_void, |_| {
                        update(process, observer_address, address);
                    });
                }
                let near = Near { target: self.keys[target], id: FormId(0x101 + target as u32), matters };
                let hearers = &mut Ears { keys: &self.keys, script: &mut self.script };
                self.ours.look_around(self.keys[observer], [near], OWN, clock, hearers);
            }
            _ => unreachable!("another kind of step"),
        }
    }

    fn run(&mut self) {
        const CAN_RUN: usize = 0x1_40f6_0620;
        const CALCULATE: usize = 0x1_40da_bb50;
        const PRECISE_TIME: usize = 0x1_41b1_58f0;
        /// Keep the memory of a frame for the next one, which the heap of the test does not do.
        const KEEP_PAGES: [usize; 2] = [0x1_41b1_4720, 0x1_41b1_4730];

        let manager = self._objects[1].address();
        let functions = [
            (CAN_RUN, can_look as *const c_void),
            (CALCULATE, calculate as *const c_void),
            (PRECISE_TIME, precise_time as *const c_void),
            (KEEP_PAGES[0], nothing as *const c_void),
            (KEEP_PAGES[1], nothing as *const c_void),
        ];
        // SAFETY: the signatures of `DetectionManager::RunDetection`, and of all that it calls instead of the game's own.
        unsafe {
            let start = self.game.function::<unsafe extern "win64" fn(usize)>(0x140f5fba0);
            replaced(&mut self.game, &functions, || start(manager));
        }

        let clock = self.clock;
        let Self { ours, script, keys, actors, is_there, .. } = self;
        let start = script.time();
        let times = std::cell::RefCell::new(script);
        let index = |actor| keys.iter().position(|&key| key == actor).unwrap();
        ours.run(
            clock,
            || (times.borrow_mut().time() - start) as f32 * 0.001,
            |pair| {
                let (observer, target) = (index(pair.observer), index(pair.target));
                let is_disabled = actors[observer].actor.get::<u32>(offset::FORM_FLAGS) & DISABLED != 0;
                if !is_there[observer] || !is_there[target] || is_disabled {
                    return Glance::Gone;
                }
                let (can_look, look) = times.borrow_mut().look(observer, target);
                if can_look { Glance::Looked(Look { target: place_of(target), ..look }) } else { Glance::Skipped }
            },
        );
    }

    fn compare(&mut self) -> Result<(), TestCaseError> {
        let theirs = script(|script| std::mem::take(&mut script.events));
        prop_assert_eq!(std::mem::take(&mut self.script.events), theirs);
        for observer in 0..ACTORS {
            for target in 0..ACTORS {
                let original = self.original(observer, target);
                let ours = self.ours.find(self.pair(observer, target)).and_then(|key| self.ours.get(key));
                prop_assert_eq!(ours.is_some(), original != 0, "{} about {}", observer, target);
                if let Some(ours) = ours {
                    // SAFETY: the game's knowledge, of which nobody changes anything meanwhile.
                    unsafe { self.compare_knowledge(ours, original)? };
                }
            }
        }
        let mut unlit: Vec<_> = self.ours.take_unlit();
        unlit.sort_unstable();
        unlit.dedup();
        for (index, actor) in self.actors.iter_mut().enumerate() {
            const IS_LIGHT_WANTED: usize = 0x4ac;
            let is_wanted = actor.middle_high.get::<u8>(IS_LIGHT_WANTED) != 0;
            // Nobody finds the process of somebody who is gone.
            prop_assert_eq!(unlit.contains(&self.keys[index]) && self.is_there[index], is_wanted);
            actor.middle_high.set(IS_LIGHT_WANTED, 0u8);
        }
        Ok(())
    }

    /// # Safety
    ///
    /// `original` must be the address of an `ActorKnowledge`.
    unsafe fn compare_knowledge(&self, ours: &Knowledge<usize>, original: usize) -> Result<(), TestCaseError> {
        // SAFETY: the fields are within the object, and so are those of its state and its list.
        unsafe {
            let field = |offset: usize| original + offset;
            prop_assert_eq!(ours.is_over(), *(field(0x48) as *const u32) & 1 != 0);
            let due = ours.due().unwrap_or(TimeStamp::NEVER);
            prop_assert_eq!(due.elapsed(self.clock), self.seconds - *(field(0x4c) as *const f32));
            let count = *(field(0x40) as *const u32) as usize;
            let listeners: Vec<_> = (0..count)
                .map(|index| {
                    let address = *(*(field(0x30) as *const usize) as *const usize).add(index);
                    self.listeners.iter().position(|listener| listener.address() == address)
                })
                .collect();
            prop_assert_eq!(ours.listeners().iter().copied().map(Some).collect::<Vec<_>>(), listeners);
            let state = *(field(0x28) as *const *const State);
            prop_assert_eq!(
                ours.awareness().map(|known| State::of(known, self.clock)),
                state.as_ref().map(|state| { state.since(self.seconds) })
            );
        }
        Ok(())
    }
}

/// The game's `DetectionState`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    unused: [u64; 2],
    places: [[f32; 3]; 4],
    times: [f32; 3],
    levels: [i16; 2],
    flags: u32,
    padding: u32,
}

const _: () = assert!(size_of::<State>() == 0x58);

impl State {
    /// Ours in its form, with ages in the place of times.
    pub fn of(known: &Awareness, clock: Clock) -> Self {
        let flags = known.cause as u32
            | u32::from(known.in_sight) << 2
            | u32::from(known.unobstructed) << 3
            | known.visible_part.map_or(0, part_number) << 4;
        Self {
            unused: [0; 2],
            places: [known.unobstructed_place, known.visible_place, known.noticed_place, known.suspicious_place]
                .map(|place| place.to_array()),
            times: [known.unobstructed_at, known.noticed_at, known.looked_at].map(|time| time.elapsed(clock)),
            levels: [known.levels.sight, known.levels.sound],
            flags,
            padding: 0,
        }
    }

    /// Puts other times in.
    pub fn set_times(&mut self, times: [f32; 3]) {
        self.times = times;
    }

    /// The same with ages in the place of times.
    pub fn since(&self, now: f32) -> Self {
        Self { unused: [0; 2], times: self.times.map(|time| now - time), flags: self.flags & 0x7f, padding: 0, ..*self }
    }
}

impl Drop for Both {
    fn drop(&mut self) {
        /// How much knowledge waits for its listeners in the game.
        const WAITING: usize = 0x1_45ad_4900;

        // SAFETY: a number in the image. Nothing is freed by it, but the next case does not find what is gone by then.
        unsafe { *self.game.global::<u32>(WAITING) = 0 };
    }
}

fn place_of(actor: usize) -> Vec3 {
    Vec3::new(actor as f32, 10.0, -3.5)
}

/// The listeners on our side.
struct Ears<'a> {
    keys: &'a [ActorKey],
    script: &'a mut Script,
}

impl Ears<'_> {
    fn note(&mut self, listener: usize, pair: Pair, event: fn(usize, usize, usize) -> Event) {
        let index = |actor| self.keys.iter().position(|&key| key == actor).unwrap();
        self.script.events.push(event(listener, index(pair.observer), index(pair.target)));
    }
}

impl Hearers<usize> for Ears<'_> {
    fn hear(&mut self, listener: usize, knowledge: &Knowledge<usize>) -> Option<Priority> {
        self.note(listener, knowledge.pair(), Event::Heard);
        priority(self.script.answer())
    }

    fn joined(&mut self, listener: usize, pair: Pair) {
        self.note(listener, pair, Event::Joined);
    }

    fn left(&mut self, listener: usize, pair: Pair) {
        self.note(listener, pair, Event::Left);
    }
}

fn place() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-500.0f32..500.0).prop_map(Vec3::from_array)
}

fn level() -> impl Strategy<Value = i16> {
    prop_oneof![Just(-1000i16), Just(0), Just(1), -1000i16..1000]
}

prop_compose! {
    fn look()(
        levels in [level(), level()],
        cause in select(vec![Cause::Target, Cause::Projectile, Cause::Noise]),
        [in_sight, unobstructed] in any::<[bool; 2]>(),
        part in select(vec![BodyPart::Eyes, BodyPart::Head, BodyPart::Torso, BodyPart::Feet]),
        [visible_place, noticed_place] in [place(), place()],
    ) -> Look {
        Look {
            levels: Levels { sight: levels[0], sound: levels[1] },
            cause,
            in_sight: in_sight && unobstructed,
            unobstructed,
            visible_part: unobstructed.then_some(part),
            target: Vec3::ZERO,
            visible_place,
            noticed_place,
        }
    }
}

fn step() -> impl Strategy<Value = Step> {
    let who = || 0..ACTORS;
    prop_oneof![
        4 => select(vec![0.0f32, 0.1, 0.25, 0.4, 0.5, 1.0, 1.5, 4.5]).prop_map(Step::Wait),
        1 => Just(Step::Wait(31.0)),
        4 => (who(), who(), 1u32..=5).prop_map(|(a, b, priority)| Step::Request(a, b, priority)),
        1 => (who(), who()).prop_map(|(a, b)| Step::Notices(a, b)),
        3 => (who(), who(), 1..LISTENERS, 0u32..=5).prop_map(|(a, b, who, priority)| Step::Listen(a, b, who, priority)),
        1 => (who(), who(), 1..LISTENERS).prop_map(|(a, b, who)| Step::StopListening(a, b, who)),
        6 => Just(Step::Run),
        4 => Just(Step::Tell),
        1 => (who(), who(), any::<bool>(), -1.0f32..3.0).prop_map(|(a, b, los, time)| Step::Force(a, b, los, time)),
        1 => (who(), who(), any::<bool>()).prop_map(|(a, b, is_noise)| Step::Hint(a, b, is_noise)),
        3 => (who(), who(), any::<bool>())
            .prop_filter("nobody listens for themselves", |(a, b, _)| a != b)
            .prop_map(|(a, b, matters)| Step::LookAround(a, b, matters)),
        2 => who().prop_map(Step::ForgetOld),
        1 => who().prop_map(Step::ForgetAll),
        1 => (who(), any::<bool>()).prop_map(|(actor, is_disabled)| Step::Disable(actor, is_disabled)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    /// The steps of the brief: made-up pairs and times give the same levels and the same memories.
    #[test]
    #[ignore = "needs the game's executable"]
    fn frames(
        steps in vec(step(), 1..60),
        looks in vec((prop::bool::weighted(0.8), look()), 1..20),
        answers in vec(0u32..=5, 1..20),
        ticks in vec(select(vec![0i64, 100, 100, 200, 400, 900, 2100]), 1..20),
        gone in prop::option::of((0..ACTORS, 0usize..60)),
    ) {
        let script = || Script {
            looks: looks.clone(),
            answers: answers.clone(),
            ticks: ticks.clone(),
            ..Script::default()
        };
        let mut both = Both::new(script);
        for (number, step) in steps.iter().enumerate() {
            let is_about = |actor| match *step {
                Step::Request(a, b, _) | Step::Notices(a, b) | Step::Listen(a, b, ..) | Step::StopListening(a, b, _) => a == actor || b == actor,
                Step::Force(a, b, ..) | Step::Hint(a, b, _) | Step::LookAround(a, b, _) => a == actor || b == actor,
                _ => false,
            };
            match gone {
                // Nobody can name somebody who is gone.
                Some((actor, since)) if since < number && is_about(actor) => continue,
                Some((actor, since)) if since == number => both.apply(&Step::Vanish(actor))?,
                _ => {}
            }
            both.apply(step)?;
            both.compare()?;
        }
        // Empties the game's list for the next case.
        both.apply(&Step::Tell)?;
        both.compare()?;
    }
}
