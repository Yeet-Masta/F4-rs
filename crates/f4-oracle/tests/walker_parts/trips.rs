//! The path that somebody is on: both programs look for it, lose it, look for it again, and tell the same people.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::movement::agents::saved::kind;
use f4_navigation::{
    avoid::{Trouble, Verdict},
    controller::trip::{Answer, Asked, Following, News, Party, Trip, TripStage},
    follow::walker::Stopped,
};
use f4_oracle::game::{Game, game};

use super::original::{
    Address, Choices, MANY_USERS, begin, call, get, is_complete, memory, object, part, put, registry, replace,
};

/// What somebody asks for. The number tells one request from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    number: u32,
    is_valid: bool,
    takes_part: bool,
    is_fixed: bool,
    gives_up: bool,
    takes_advice: bool,
}

impl Asked for Request {
    fn is_valid(&self) -> bool {
        self.is_valid
    }

    fn takes_part_of_way(&self) -> bool {
        self.takes_part
    }

    fn is_fixed(&self) -> bool {
        self.is_fixed
    }

    fn gives_up_at_once(&self) -> bool {
        self.gives_up
    }

    fn takes_advice(&self) -> bool {
        self.takes_advice
    }
}

/// What the party was asked and told, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Did {
    Searched(u32),
    Completed(u32),
    Renewed(u32),
    Began(u32, u32),
    Ended,
    Arrived(u32),
    Stopped(bool),
    Paused,
    /// The kind of a message, with the request and the path, or whether the path is fixed.
    Sent(u32, [u32; 2]),
    Avoided([u32; 4]),
}

/// How the party answers.
#[derive(Clone, Debug)]
struct Crowd {
    can_search: bool,
    makes_sense: bool,
    stopped: Stopped,
    following: Following,
    verdicts: Vec<Verdict>,
    did: Vec<Did>,
}

impl Party<Request, u32> for Crowd {
    fn search(&mut self, request: &Request, _: u32) -> bool {
        self.did.push(Did::Searched(request.number));
        self.can_search
    }

    fn complete(&mut self, request: &mut Request) {
        self.did.push(Did::Completed(request.number));
    }

    fn renew(&mut self, request: &mut Request) -> bool {
        self.did.push(Did::Renewed(request.number));
        self.makes_sense
    }

    fn begin(&mut self, request: &Request, path: &u32) {
        self.did.push(Did::Began(request.number, *path));
    }

    fn end(&mut self) {
        self.did.push(Did::Ended);
    }

    fn arrive(&mut self, request: &Request) {
        self.did.push(Did::Arrived(request.number));
    }

    fn stop(&mut self, now_or_never: bool) -> Stopped {
        self.did.push(Did::Stopped(now_or_never));
        self.stopped
    }

    fn pause(&mut self) {
        self.did.push(Did::Paused);
    }

    fn send(&mut self, news: News<Request, u32>) {
        let (name, about) = match news {
            News::New { request, path } => ("MovementMessageNewPath", [request.number, path]),
            News::Arrived { request, path } => {
                ("MovementMessagePathComplete", [request.number, path.unwrap_or_default()])
            }
            News::Failed { request, path } => ("MovementMessagePathFailed", [request.number, path.unwrap_or_default()]),
            News::Fixed(is_fixed) => ("MovementMessageSetStaticPath", [is_fixed.into(), 0]),
        };
        self.did.push(Did::Sent(kind(name), about));
    }
}

thread_local! {
    static CROWD: RefCell<Option<Crowd>> = const { RefCell::new(None) };
    /// The queue of the last search, and the answer that is in it.
    static QUEUE: RefCell<(usize, Option<(u32, Address)>)> = const { RefCell::new((0, None)) };
}

fn with<R>(action: impl FnOnce(&mut Crowd) -> R) -> R {
    CROWD.with_borrow_mut(|crowd| match crowd {
        Some(crowd) => action(crowd),
        None => std::process::abort(),
    })
}

fn did(what: Did) {
    with(|crowd| crowd.did.push(what));
}

/// Where requests and paths have their number here. The game does not look at it.
const NUMBER: usize = 0x150;

/// The number of a request or a path, to which the game has a pointer.
unsafe fn number(pointer: *const Address) -> u32 {
    // SAFETY: a smart pointer to something that this test has made, or to nothing.
    let thing = unsafe { pointer.read() };
    if thing.is_null() { 0 } else { get(thing, NUMBER) }
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn is_valid(request: Address) -> bool {
        get(request, NUMBER + 4)
    }

    pub unsafe extern "win64" fn search(_: Address, request: *const Address, queue: *const usize, _: bool) -> bool {
        // SAFETY: smart pointers of the game.
        unsafe {
            did(Did::Searched(number(request)));
            QUEUE.set((queue.read(), None));
        }
        with(|crowd| crowd.can_search)
    }

    /// Takes the answer out of a queue, if it is the right one.
    pub unsafe extern "win64" fn answer(queue: usize, message: Address) -> bool {
        let found = QUEUE.with_borrow_mut(|(expected, answer)| if *expected == queue { answer.take() } else { None });
        let Some((kind, path)) = found else { return false };
        put(message, 0, kind);
        put(message, 0x10, path);
        true
    }

    pub unsafe extern "win64" fn renew(_: Address, request: *const Address) -> bool {
        // SAFETY: a smart pointer of the game, here and below.
        did(Did::Renewed(unsafe { number(request) }));
        with(|crowd| crowd.makes_sense)
    }

    pub unsafe extern "win64" fn begin(_: Address, request: *const Address, path: *const Address) {
        // SAFETY: as above.
        unsafe { did(Did::Began(number(request), number(path))) };
    }

    /// Gives the verdict that is next.
    pub unsafe extern "win64" fn judge(part: Address, _: Address, place: Address) {
        let verdict = with(|crowd| crowd.verdicts[get::<u32>(part, 0x20) as usize]);
        put(place, 0, super::verdict_number(verdict));
        if let Verdict::Fail(Some(Trouble { position, radius })) = verdict {
            put(place, 8, position);
            put(place, 0x32, get::<u8>(place, 0x32) & !2);
            put(place, 0x38, radius);
        }
    }

    pub unsafe extern "win64" fn complete(_: Address, request: *const Address) {
        // SAFETY: as above.
        did(Did::Completed(unsafe { number(request) }));
    }

    pub unsafe extern "win64" fn arrive(_: Address, request: *const Address) {
        // SAFETY: as above.
        did(Did::Arrived(unsafe { number(request) }));
    }

    pub unsafe extern "win64" fn end(_: Address) {
        did(Did::Ended);
    }

    /// Does nothing, for the second of two parts.
    pub unsafe extern "win64" fn nothing(_: Address) {}

    pub unsafe extern "win64" fn stop(_: Address, if_arrived: u32) -> u32 {
        did(Did::Stopped(if_arrived == 0));
        match with(|crowd| crowd.stopped) {
            Stopped::Not => 0,
            Stopped::AtGoal => 1,
            Stopped::OnTheWay => 2,
        }
    }

    pub unsafe extern "win64" fn pause(_: Address) {
        did(Did::Paused);
    }

    pub unsafe extern "win64" fn has_arrived(_: Address) -> bool {
        with(|crowd| crowd.following == Following::HasArrived)
    }

    pub unsafe extern "win64" fn was_interrupted(_: Address) -> bool {
        with(|crowd| crowd.following == Following::WasInterrupted)
    }

    pub unsafe extern "win64" fn send(_: Address, message: *const Address) {
        // SAFETY: the third function of a message gives its kind, and its request and path come behind its head.
        unsafe {
            let message = message.read();
            let kind: unsafe extern "win64" fn(Address) -> u32 = get(get(message, 0), 16);
            let kind = kind(message);
            let about = if kind == super::kind("MovementMessageSetStaticPath") {
                [u32::from(get::<bool>(message, 0x10)), 0]
            } else {
                [0x10, 0x18].map(|place| number(part(message, place).cast()))
            };
            did(Did::Sent(kind, about));
        }
    }

    pub unsafe extern "win64" fn avoid(_: Address, place: Address, radius: f32, _: u32) {
        let [x, y, z]: [f32; 3] = get(place, 0);
        did(Did::Avoided([x, y, z, radius].map(f32::to_bits)));
    }
}

fn verdict_number(verdict: Verdict) -> u32 {
    match verdict {
        Verdict::Continue => 0,
        Verdict::Stop => 1,
        Verdict::Wait => 2,
        Verdict::Repath => 3,
        Verdict::Fail(_) => 4,
    }
}

/// The game's `MovementPathManagerArbiter`.
struct Original<'g> {
    game: &'g Game,
    stage: Address,
}

/// The part of it that takes orders.
const ORDERS: usize = 0x18;
const STAGE: usize = 0x48;
const REQUEST: usize = 0x50;
const PATH: usize = 0x58;

/// Something of the game with a number of its own.
fn numbered(number: u32) -> Address {
    let thing = memory(0x180);
    put(thing, NUMBER, number);
    thing
}

fn request(request: &Request) -> Address {
    let thing = numbered(request.number);
    put(thing, 8, MANY_USERS);
    put(thing, NUMBER + 4, request.is_valid);
    put(thing, 0xba, u8::from(request.takes_part));
    let flags = [(8, request.gives_up), (9, !request.takes_advice), (11, request.is_fixed)];
    put(thing, 0xd8, flags.iter().map(|&(bit, is_set)| u32::from(is_set) << bit).sum::<u32>());
    thing
}

/// A path with its number, which gets to the goal or not, and has so many stops.
fn path(number: u32, is_part: bool, stops: u32) -> Address {
    let thing = numbered(number);
    put(thing, 0, MANY_USERS);
    put(thing, 0xac, is_part);
    put(thing, 0x80, stops);
    thing
}

impl<'g> Original<'g> {
    fn new(game: &'g Game) -> Self {
        use answers as it;
        /// The names of who follows a path, for who changes that, and for who asks.
        const FOLLOWER: usize = 0x1_4659_48d8;
        const FOLLOWING: usize = 0x1_4659_48e0;
        const PLANNER: usize = 0x1_4659_4c48;
        const MESSAGES: usize = 0x1_4659_46a0;
        /// Where the game has who remembers places to avoid.
        const AVOIDED: usize = 0x1_459d_75b8;
        /// Where a stage has its parts.
        const PARTS: usize = 0x28;
        let stage = memory(0x90);
        call!(game, 0x1_424f_ef00, (Address) -> Address, stage);
        put(stage, 0x10, object(&[(25, it::renew as *const c_void)]));
        let parts = [registry(&[
            (FOLLOWER, object(&[(1, it::stop as *const c_void)])),
            (FOLLOWING, object(&[(1, it::has_arrived as *const c_void), (2, it::was_interrupted as *const c_void)])),
            (PLANNER, object(&[(4, it::pause as *const c_void)])),
            (MESSAGES, object(&[(2, it::send as *const c_void), (3, it::nothing as *const c_void)])),
        ])];
        put(stage, 0x40, parts[0]);
        let nothing = it::nothing as *const c_void;
        let first = object(&[
            (2, it::begin as *const c_void),
            (3, it::judge as *const c_void),
            (4, it::complete as *const c_void),
            (5, it::arrive as *const c_void),
            (6, it::end as *const c_void),
        ]);
        let second = object(&[
            (2, nothing),
            (3, it::judge as *const c_void),
            (4, nothing),
            (5, nothing),
            (6, nothing),
        ]);
        put(first, 0x20, 0u32);
        put(second, 0x20, 1u32);
        let list = memory(16);
        put(list, 0, first);
        put(list, 8, second);
        put(stage, PARTS, list);
        put(stage, PARTS + 0x10, 2u32);
        // SAFETY: the game has a pointer to it there.
        unsafe { *game.global::<Address>(AVOIDED) = object(&[(1, it::avoid as *const c_void)]) };
        Self { game, stage }
    }

    /// Does something for which the crowd answers, and gives what it was asked.
    fn act(&self, crowd: &Crowd, action: impl FnOnce(&Game, Address)) -> Vec<Did> {
        CROWD.set(Some(Crowd { did: Vec::new(), ..crowd.clone() }));
        action(self.game, self.stage);
        CROWD.take().unwrap().did
    }

    fn state(&self) -> (u32, [u32; 2]) {
        // SAFETY: smart pointers of the game.
        let about = [REQUEST, PATH].map(|place| unsafe { number(part(self.stage, place).cast()) });
        (get(self.stage, STAGE), about)
    }
}

/// Lets the game call these instead of its own functions.
fn prepare(game: &mut Game) {
    replace! {
        game,
        0x1_424c_2a70 => answers::is_valid,
        0x1_424a_4ab0 => answers::search,
        0x1_424a_4760 => answers::answer,
    }
}

fn any_verdict(choices: &mut Choices) -> Verdict {
    match choices.0.below(12) {
        0 => Verdict::Stop,
        1 => Verdict::Wait,
        2 | 3 => Verdict::Repath,
        4 => Verdict::Fail(None),
        5 => Verdict::Fail(Some(Trouble { position: choices.vector(900.0), radius: choices.between(1.0, 90.0) })),
        _ => Verdict::Continue,
    }
}

/// Does in both what can happen to somebody on a path.
fn act(
    choices: &mut Choices,
    crowd: &mut Crowd,
    (ours, original): (&mut Trip<Request, u32>, &Original<'_>),
    next: &mut u32,
) -> (u32, Vec<Did>) {
    *next += 1;
    let number = *next;
    let what = choices.0.below(10);
    let orders = |stage: Address| part(stage, ORDERS);
    let wanted = Request {
        number,
        is_valid: !choices.one_in(8),
        takes_part: choices.one_in(2),
        is_fixed: choices.one_in(5),
        gives_up: choices.one_in(3),
        takes_advice: !choices.one_in(5),
    };
    let theirs = match what {
        0 | 1 => {
            let is_asked = ours.ask(wanted, crowd);
            let mut answer = false;
            let theirs = original.act(crowd, |game, stage| {
                let request = request(&wanted);
                answer = call!(game, 0x1_424f_f5d0, (Address, *const Address) -> bool, orders(stage), &request);
            });
            assert_eq!(is_asked, answer);
            theirs
        }
        2 => {
            ours.take(wanted, number, crowd);
            original.act(crowd, |game, stage| {
                let (request, path) = (request(&wanted), path(number, false, 5));
                call!(
                    game,
                    0x1_424f_fb50,
                    (Address, *const Address, *const Address),
                    orders(stage),
                    &path,
                    &request
                );
            })
        }
        3 if choices.one_in(3) => {
            ours.cancel(crowd);
            original.act(crowd, |game, stage| call!(game, 0x1_424f_f830, (Address), orders(stage)))
        }
        4 if choices.one_in(2) => {
            ours.ask_again(crowd);
            original.act(crowd, |game, stage| call!(game, 0x1_424f_f960, (Address), orders(stage)))
        }
        5 if choices.one_in(3) => {
            ours.fail(crowd);
            original.act(crowd, |game, stage| call!(game, 0x1_424f_fb30, (Address), orders(stage)))
        }
        _ => frame(choices, crowd, (ours, original), number),
    };
    (what, theirs)
}

/// A frame, in which the answer to a search can be there.
fn frame(
    choices: &mut Choices,
    crowd: &mut Crowd,
    (ours, original): (&mut Trip<Request, u32>, &Original<'_>),
    number: u32,
) -> Vec<Did> {
    if choices.one_in(2) {
        let stops = choices.one_of(&[1, 2, 7]);
        let (answer, kind, is_part) = match choices.0.below(4) {
            0 => (Answer::Nothing, 1, false),
            1 => (if stops >= 2 { Answer::Part(number) } else { Answer::Nothing }, 1, true),
            _ => (Answer::Found(number), 0, false),
        };
        // An answer that comes too late is for a search that counts no more.
        ours.answer(ours.round(), answer, crowd);
        let path = path(number, is_part, stops);
        QUEUE.with_borrow_mut(|queue| queue.1 = Some((kind, path)));
    }
    ours.heed(crowd.following, crowd);
    let verdicts = crowd.verdicts.clone();
    if ours.judge(&verdicts, crowd) {
        for verdict in &verdicts {
            if let Verdict::Fail(Some(Trouble { position, radius })) = verdict {
                let [x, y, z] = position.to_array();
                crowd.did.push(Did::Avoided([x, y, z, *radius].map(f32::to_bits)));
            }
        }
    }
    original.act(crowd, |game, stage| {
        let frame = memory(0x10);
        call!(game, 0x1_4250_0330, (Address, Address), stage, frame);
    })
}

#[test]
#[ignore = "needs the game's executable"]
fn trips_are_the_same() {
    let mut game = game();
    prepare(&mut game);
    let mut stages = [0; 4];
    for seed in 0..4_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let (mut ours, original) = (Trip::default(), Original::new(&game));
        let mut next = 0;
        for step in 0..40 {
            let mut crowd = Crowd {
                can_search: !choices.one_in(6),
                makes_sense: !choices.one_in(6),
                stopped: choices.one_of(&[Stopped::Not, Stopped::AtGoal, Stopped::OnTheWay]),
                following: match choices.0.below(8) {
                    0 => Following::HasArrived,
                    1 => Following::WasInterrupted,
                    _ => Following::GoesOn,
                },
                verdicts: vec![any_verdict(choices), any_verdict(choices)],
                did: Vec::new(),
            };
            let (what, theirs) = act(choices, &mut crowd, (&mut ours, &original), &mut next);
            let when = format!("{seed} {step}: {what}, {crowd:?}");
            assert_eq!(crowd.did, theirs, "{when}");
            let about = [ours.request().map_or(0, |request| request.number), ours.path().copied().unwrap_or(0)];
            assert_eq!((ours.stage() as u32, about), original.state(), "{when}");
            stages[ours.stage() as usize] += 1;
        }
        assert!(is_complete(), "{seed}");
    }
    println!("{stages:?}");
    assert!(stages.iter().all(|&count| count > 5_000), "{stages:?}");
    assert_eq!(Trip::<Request, u32>::default().stage(), TripStage::Nothing);
}
