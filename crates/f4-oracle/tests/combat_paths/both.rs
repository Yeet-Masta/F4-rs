//! The same path in the game and here, and everything that somebody can do with it.

use f4_ai::combat::{
    controller::{Class, PathKey},
    events::PathState,
    path::{
        AskKind, CombatPath, DestinationKind, GuideKey, Kind, Pace, PathSettings, RequestState, Rules, Search, Walk,
        remove_path,
    },
};
use f4_core::random::Random;
use f4_navigation::{Hazard, HazardKind};
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    ours::{Ours, actor},
    saves::save_and_load,
    script::{Asked, Did, FIGHTER, Script, TARGET, THING, WAYS},
    stage::set_time,
    theirs::{self, Stage, call, call_with, function, slot},
    walks::{pick, place, rules, wish},
};

pub const PACES: [Pace; 8] =
    [Pace::None, Pace::Walk, Pace::FastWalk, Pace::Jog, Pace::SlowRun, Pace::Run, Pace::FastRun, Pace::Sprint];

pub fn settings(game: &Game, seed: u32) -> PathSettings {
    PathSettings {
        course: game.settings(seed),
        look: game.settings(seed),
        paces: game.settings(seed),
        share: game.settings(seed),
    }
}

/// What the tests have seen, so that one knows that they see enough.
#[derive(Debug, Default)]
pub struct Seen {
    pub frames: usize,
    pub told: [usize; 10],
    pub sends: usize,
    pub begins: usize,
    pub meetings: usize,
    pub saves: usize,
}

/// A path of the fighter in both fights. While there is one, everything that the game's path asks for has to be replaced by
/// the [stand-ins](theirs::replacements), which makes all calls into the game sound here: each has the signature of the
/// original, and the path stays.
pub struct Both<'a> {
    game: &'a mut Game,
    kind: Kind,
    seed: u32,
    frame: usize,
    random: Random,
    script: Script,
    settings: PathSettings,
    seconds: f32,
    stage: Stage,
    theirs: usize,
    ours: Ours,
    key: PathKey,
    guides: Vec<(usize, GuideKey)>,
}

/// Calls a function of the game with the path, and maybe with more.
macro_rules! theirs {
    ($function:expr, $path:expr $(, $value:expr => $kind:ty)*) => {{
        // SAFETY: see `Both`. The caller gives the kinds that the original takes.
        unsafe {
            let call: unsafe extern "win64" fn(usize $(, $kind)*) = std::mem::transmute($function);
            call($path $(, $value)*)
        }
    }};
}

impl<'a> Both<'a> {
    fn start(game: &'a mut Game, kind: Kind, seed: u32, path: CombatPath, theirs: usize, script: Script) -> Self {
        let mut random = Random::new(seed ^ 0x5a5a);
        let settings = settings(game, if random.below(4) == 0 { seed | 1 } else { 0 });
        let stage = Stage::new(game, &script);
        let mut ours = Ours::new(script.clone(), settings);
        let seconds = 100.0;
        ours.clock = set_time(game, seconds);
        ours.is_in_air = flies(kind);
        let key = ours.add(path);
        let guides = Vec::new();
        Self { game, kind, seed, frame: 0, random, script, settings, seconds, stage, theirs, ours, key, guides }
    }

    /// Lets somebody want a path of a kind, with made-up numbers. Nothing if the game has no such path.
    pub fn new(game: &'a mut Game, kind: Kind, seed: u32, seen: &mut Seen) -> Option<Self> {
        let mut random = Random::new(seed);
        let mut script = Script::new(u64::from(seed));
        // The game crashes if somebody goes to their target without a fight.
        script.things[FIGHTER].is_fighting |= kind.destination == DestinationKind::Actor;
        let (ask, destination) = wish(&mut random, kind);
        let (rules, pace) = (rules(&mut random), pick(&mut random, &PACES));
        // With a partner, the game does not get over a search that it has to begin again: it calls itself until it
        // crashes.
        let patience = (!kind.walk.is_shared && random.below(2) == 0).then(|| random.between(0.0, 3.0));
        let mut path = CombatPath::new(actor(FIGHTER), ask.clone(), destination.clone(), kind.walk, rules);
        if let Some(patience) = patience {
            path.set_patience(patience);
        }
        // SAFETY: see `Both`.
        let Some(theirs) = (unsafe { theirs::create(kind.class()) }) else {
            // The game cannot make a few that its classes allow.
            assert!(kind.ask == AskKind::Covered && kind.walk != Walk::default(), "{kind:?}");
            return None;
        };
        let mut both = Self::start(game, kind, seed, path, theirs, script);
        // SAFETY: the places are those of the path's fields.
        unsafe {
            theirs::begin(theirs, FIGHTER, rules.bits());
            theirs::fill(theirs, &ask, &destination, kind);
            if kind.walk.is_shared {
                theirs::set(theirs + if kind.walk.is_covered { 0xbc } else { 0x84 }, (rules.bits() >> 32) as u32);
            }
            if let Some(patience) = patience {
                theirs::set(theirs + 0x24, patience);
            }
            theirs::ask(theirs, pace, rules);
        }
        both.ours.act(both.key, |path, scene, settings| path.ask(pace, scene, settings));
        both.compare("ask", seen);
        Some(both)
    }

    /// Lets an animation move the fighter.
    pub fn animated(game: &'a mut Game, seed: u32) -> Self {
        let mut random = Random::new(seed);
        let goal = place(&mut random).position;
        let rules = if random.below(4) == 0 { Rules::IS_SILENT } else { Rules::empty() };
        let path = CombatPath::animated(actor(FIGHTER), goal, rules);
        let kind = Kind { walk: Walk::default(), ask: AskKind::Standard, destination: DestinationKind::Location };
        let mut both = Self::start(game, kind, seed, path, 0, Script::new(u64::from(seed)));
        let (who, place) = (theirs::with(|world| world.actors[FIGHTER]), goal.to_array());
        // SAFETY: see `Both`. This is the constructor, which gets room for as much as the original has.
        both.theirs = unsafe {
            let make: unsafe extern "win64" fn(usize, usize, *const [f32; 3], u32) -> usize =
                std::mem::transmute(function::ANIMATED);
            make(theirs::room(0x50), who, &raw const place, rules.bits() as u32)
        };
        both
    }

    /// Somebody does something with the path. Gives what that was.
    pub fn act(&mut self, frame: usize, seen: &mut Seen) -> &'static str {
        self.frame = frame;
        match if frame == 0 { self.random.below(2) } else { self.random.below(60) } {
            step @ 0..=8 => self.lead(step),
            step @ 9..=12 => self.drive(step),
            13 => self.add_guide(),
            14 if !self.guides.is_empty() => {
                let (one, other) = self.guides.swap_remove(self.random.below(self.guides.len() as u32) as usize);
                theirs!(function::REMOVE_GUIDE, self.theirs, one => usize);
                self.ours.act(self.key, |path, scene, _| path.remove_guide(other, scene));
                "remove a guide"
            }
            15 if self.is_new() => {
                // SAFETY: see `Both`.
                let found = unsafe {
                    let search = theirs::virtual_function::<unsafe extern "win64" fn(usize) -> bool>;
                    search(self.theirs, slot::SEARCH_NOW)(self.theirs)
                };
                assert_eq!(self.ours.act(self.key, |path, scene, _| path.search_now(scene)), found);
                "search now"
            }
            16 | 17 => self.save(seen),
            18 => self.set_way(),
            19 => self.change_order(),
            _ => "nothing",
        }
    }

    /// Whether nobody has looked for a way or a partner yet, if one comes along.
    fn is_new(&self) -> bool {
        matches!(self.stage(), None | Some(PathState::None))
    }

    fn stage(&self) -> Option<PathState> {
        Some(self.path().sharing()?.stage())
    }

    fn path(&self) -> &CombatPath {
        self.ours.paths.get(self.key).expect("nobody removed it")
    }

    /// Starts and stops the path.
    fn lead(&mut self, step: u32) -> &'static str {
        let (state, stage) = (self.path().state(), self.stage());
        let has_way =
            self.path().sharing().is_some_and(|sharing| sharing.way().is_some()) && self.path().found().is_some();
        let (path, key) = (self.theirs, self.key);
        match step {
            // With a partner, the game calls itself until it crashes if there is no way to begin with. And an order that is
            // made anew does not belong to a way that was found before.
            0 | 2
                if !matches!(stage, None | Some(PathState::None | PathState::Following))
                    && (step == 2 || stage != Some(PathState::Built) || !has_way) =>
            {
                "nothing, as the game would crash"
            }
            0 => {
                // SAFETY: see `Both`.
                unsafe { call(path, slot::START) };
                self.ours.act(key, |path, scene, settings| path.start(scene, settings));
                "start"
            }
            // Who is through would get what the last search found, in the game for an order that nobody has any more.
            1 if !matches!(state, PathState::Completed | PathState::Failed) && self.is_new() => {
                // SAFETY: see `Both`.
                unsafe { call(path, slot::QUEUE) };
                self.ours.act(key, |path, scene, _| path.queue(scene));
                "queue"
            }
            2 => {
                theirs!(function::RESTART, path);
                self.ours.act(key, |path, scene, settings| path.restart(scene, settings));
                "restart"
            }
            3 => {
                theirs!(function::STOP, path);
                self.ours.act(key, |path, scene, settings| path.stop(scene, settings));
                "stop"
            }
            4 => {
                theirs!(function::PAUSE, path);
                self.ours.act(key, |path, scene, settings| path.pause(scene, settings));
                "pause"
            }
            5 => {
                theirs!(function::SUSPEND, path);
                self.ours.act(key, |path, scene, _| path.suspend(scene));
                "suspend"
            }
            // Nobody takes up again what has failed.
            6 | 7 if stage.is_none_or(|stage| stage != PathState::Failed && state == PathState::Paused) => {
                theirs!(function::RESUME, path);
                self.ours.act(key, |path, scene, _| path.resume(scene));
                "resume"
            }
            8 => {
                theirs!(function::FAIL, path);
                self.ours.act(key, |path, scene, settings| path.fail(scene, settings));
                "fail"
            }
            _ => "nothing",
        }
    }

    /// Changes how fast the fighter goes.
    fn drive(&mut self, step: u32) -> &'static str {
        let (path, key) = (self.theirs, self.key);
        match step {
            9 => {
                let pace = pick(&mut self.random, &PACES);
                // SAFETY: see `Both`.
                unsafe {
                    let set_pace = theirs::virtual_function::<unsafe extern "win64" fn(usize, u32)>;
                    set_pace(path, slot::SET_PACE)(path, pace as u32);
                }
                self.ours.act(key, |path, scene, settings| path.set_pace(pace, scene, settings));
                "pace"
            }
            10 => {
                let speed = self.random.between(-10.0, 700.0);
                // SAFETY: see `Both`.
                unsafe { call_with(path, slot::SET_SPEED, [speed, 0.0]) };
                self.ours.act(key, |path, scene, settings| path.set_speed(speed, scene, settings));
                "speed"
            }
            11 => {
                theirs!(function::RESET_SPEED, path);
                self.ours.act(key, |path, scene, settings| path.reset_speed(scene, settings));
                "reset speed"
            }
            _ => {
                let factors = [0, 1].map(|_| (self.random.below(2) == 0).then(|| self.random.between(0.0, 3.0)));
                // SAFETY: see `Both`.
                unsafe { call_with(path, slot::SET_QUICKNESS, factors.map(|factor| factor.unwrap_or(-1.0))) };
                self.ours.act(key, |path, scene, _| path.set_quickness(factors[0], factors[1], scene));
                "quickness"
            }
        }
    }

    fn add_guide(&mut self) -> &'static str {
        let number = 1000 + self.guides.len() as u32;
        let (one, other) = (theirs::make_guide(number), self.ours.make_guide(number));
        theirs!(function::ADD_GUIDE, self.theirs, one => usize);
        self.ours.act(self.key, |path, scene, _| path.add_guide(other, scene));
        self.guides.push((one, other));
        for number in 1000..=number + 1 {
            // SAFETY: see `Both`.
            let theirs = unsafe {
                let find: unsafe extern "win64" fn(usize, u32) -> usize = std::mem::transmute(function::GUIDE);
                find(self.theirs, number)
            };
            let place = self.guides.iter().position(|(guide, _)| *guide == theirs);
            let found = self.ours.act(self.key, |path, scene, _| path.guide(Class(number), scene));
            assert_eq!(found, place.map(|place| self.guides[place].1));
        }
        "add a guide"
    }

    /// Goes on with what comes out of a save.
    pub fn save(&mut self, seen: &mut Seen) -> &'static str {
        if !self.guides.is_empty() {
            return "nothing, as guides have formats of their own";
        }
        let when = format!("{:?} after {:?}", self.kind, (self.seed, self.frame));
        // SAFETY: see `Both`.
        (self.theirs, self.key) =
            unsafe { save_and_load(self.game, (self.theirs, self.key, self.kind), &mut self.ours, &when) };
        seen.saves += 1;
        "save and load"
    }

    /// Gives the path a way.
    fn set_way(&mut self) -> &'static str {
        if !self.is_new() || !takes_ways(self.kind) || self.path().order().is_none() {
            return "nothing";
        }
        let number = self.random.below(WAYS as u32) as usize;
        let way = theirs::with(|world| world.solutions[number]);
        theirs!(function::SET_WAY, self.theirs, &raw const way => *const usize);
        let way = self.script.ways[number].clone();
        self.ours.act(self.key, |path, scene, _| path.set_way(way, scene));
        "a way"
    }

    /// Changes what the order says about the way.
    fn change_order(&mut self) -> &'static str {
        if self.path().order().is_none() {
            return "nothing";
        }
        let random = &mut self.random;
        let (farthest, longest) = (random.between(0.0, 900.0), random.between(0.0, 900.0));
        let hazard = Hazard {
            position: place(random).position,
            radius: random.between(5.0, 50.0),
            cost: random.between(1.0, 50.0),
            kind: HazardKind::Blocked,
        };
        let Vec3 { x, y, z } = hazard.position;
        let node = [x, y, z, 0.0, 0.0, 0.0, hazard.radius, hazard.cost, f32::from_bits(2)];
        theirs!(function::SET_FARTHEST, self.theirs, farthest => f32);
        theirs!(function::SET_LONGEST, self.theirs, longest => f32);
        theirs!(function::AVOID, self.theirs, &raw const node => *const [f32; 9]);
        self.ours.act(self.key, |path, _, _| {
            let request = &mut path.order_mut().unwrap().request;
            (request.farthest, request.longest) = (farthest, longest);
            request.path.hazards.push(hazard);
        });
        "limits"
    }

    /// The rest of the world goes on until the next frame.
    pub fn pass_time(&mut self) {
        // Whoever searches says which goal it is.
        if matches!(self.kind.ask, AskKind::MultiGoal | AskKind::WeightedMultiGoal)
            && self.script.answer(Asked::Chosen, 0, 5) == 0
        {
            let goal = self.script.answer(Asked::Chosen, 1, 3);
            // SAFETY: a request has the number at this place.
            unsafe { theirs::set(theirs::request(self.theirs) + 0x198, goal) };
            self.ours.act(self.key, |path, _, _| path.order_mut().unwrap().chosen = Some(goal as usize));
        }
        // The partner does something with the request.
        if self.random.below(6) == 0 {
            use RequestState::{Active, Done, Failed};
            let state = pick(&mut self.random, &[Some(Active), Some(Active), Some(Done), Some(Failed), None]);
            theirs::answer_request(state);
            self.ours.answer_request(state);
        }
        self.script.next_frame();
        if self.random.below(300) == 0 {
            self.script.things[pick(&mut self.random, &[1, 2, TARGET, THING])].is_there = false;
        }
        self.stage.follow(self.game, &self.script);
        self.ours.script = self.script.clone();
        self.seconds += self.random.between(0.01, 0.4);
        self.ours.clock = set_time(self.game, self.seconds);
    }

    /// Goes on with the path. Says whether it makes sense to go on with both.
    pub fn update(&mut self, seen: &mut Seen) -> bool {
        // SAFETY: see `Both`.
        let orders = unsafe {
            let before = theirs::request(self.theirs);
            call(self.theirs, slot::UPDATE);
            [before, theirs::request(self.theirs)]
        };
        self.ours.act(self.key, |path, scene, settings| path.update(scene, settings));
        self.compare("update", seen);
        // If somebody could not go to their partner for a moment, the game makes another order, but sets out with the old
        // one, which the path does not know any more. Ours sets out with the new one.
        orders[0] == orders[1] || self.stage() != Some(PathState::Built)
    }

    /// Nobody needs it any more.
    pub fn end(mut self) {
        // SAFETY: see `Both`.
        unsafe {
            let delete = theirs::virtual_function::<unsafe extern "win64" fn(usize, u32)>;
            delete(self.theirs, slot::DELETE)(self.theirs, 1);
        }
        remove_path(&mut self.ours, self.key, &self.settings);
        let when = format!("the end of {:?} with seed {}", self.kind, self.seed);
        assert_eq!(self.ours.log, theirs::with(|world| std::mem::take(&mut world.log)), "{when}");
        assert_eq!(self.ours.last_request(), theirs::last_request(), "{when}");
        assert_eq!(self.ours.takes_requests[FIGHTER], self.stage.takes_requests(FIGHTER), "{when}");
    }

    /// Compares everything that both sides did and that one can see of the path.
    pub fn compare(&mut self, what: &str, seen: &mut Seen) {
        let kind = self.kind;
        let when = format!("ours and theirs, {kind:?} after {:?}", (self.seed, what, self.frame));
        let mut log = theirs::with(|world| std::mem::take(&mut world.log));
        let mut our_log = std::mem::take(&mut self.ours.log);
        if flies(kind) {
            // The game gives who flies a copy of the order, as it was when the way was searched. Ours is up to date.
            // After loading, the game also searches with that copy.
            for did in log.iter_mut().chain(&mut our_log) {
                forget_route(did, what == "save and load");
            }
        }
        assert_eq!(our_log, log, "{when}");
        let mut partner = 0;
        // SAFETY: see `Both`. The first function writes a handle.
        let their_look = unsafe {
            let get: unsafe extern "win64" fn(*mut u32, usize) = std::mem::transmute(function::PARTNER);
            get(&raw mut partner, self.theirs);
            theirs::look(self.theirs, kind)
        };
        let our_partner = self.path().sharing().and_then(|sharing| sharing.partner()).map(Into::into);
        assert_eq!(theirs::handle(our_partner), partner, "{when}");
        let look = self.ours.look(self.key);
        assert!(look == their_look, "{when}: {look:#?} and {their_look:#?}");
        for (who, takes) in self.ours.takes_requests.iter().enumerate() {
            assert_eq!(*takes, self.stage.takes_requests(who), "{when}");
        }

        seen.frames += 1;
        for did in &log {
            match did {
                Did::Told(_, _, to) => seen.told[*to as usize] += 1,
                Did::Send(_) => seen.sends += 1,
                Did::Begin => seen.begins += 1,
                _ => {}
            }
        }
        seen.meetings += usize::from(look.sharing.is_some_and(|sharing| sharing.parts[0].is_some()));
    }
}

/// Whether the game can be given a way for such a path. It loses the way of who flies, and who looks for cover wants to tell
/// that to a search that there is not.
fn takes_ways(kind: Kind) -> bool {
    use Search::{FindCover, FindFlankCover, InvestigateLocation};
    !flies(kind) && !matches!(kind.ask, AskKind::Search(FindCover | FindFlankCover | InvestigateLocation))
}

fn flies(kind: Kind) -> bool {
    use AskKind::{Flight, FlyingAttack, Hover, Landing, Orbit};
    matches!(kind.ask, Flight | FlyingAttack | Hover | Landing | Orbit)
}

fn forget_route(did: &mut Did, also_searches: bool) {
    match did {
        Did::Follow(_, route, _) => **route = Default::default(),
        Did::Search(route) if also_searches => **route = Default::default(),
        _ => {}
    }
}
