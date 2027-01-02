//! People of the owner's races who go and fly around for hundreds of frames, on ways that succeed and fail.
//!
//! The game's own functions of an actor run. Its controller is a stand-in that has the state of our
//! [`Trip`], as `tests/walker_parts` compares that one with the game's.

use std::{ffi::c_void, ptr};

use f4_ai::{
    life::Flight,
    movement::{
        controller::Errand,
        travel::{
            flight::{Journey, Maneuver},
            goer::{self, Goal, Goer, Stopping},
        },
    },
};
use f4_navigation::{
    Facing,
    controller::trip::{Answer, Following, News, Party, Trip, TripStage},
    follow::{Course, walker::Stopped},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    flights::{self, SCENE, any_flying, any_maneuver, is_same, translate},
    loaded::loaded,
    original::{Address, Choices, MANY_USERS, begin, call, get, is_complete, memory, object, put},
    requests::{self, Asked, COMPANY, Company, REQUESTS, any_goal, theirs},
    stage::{self, Actor, Did, WARPS, functions, log, made, place, process, stand_in},
};

/// Who hears of our trip.
#[derive(Default)]
struct Hearer {
    news: Vec<News<Errand, Course>>,
    /// Where they are, for a request that is brought up to date.
    searches: bool,
}

impl Party<Errand, Course> for Hearer {
    fn search(&mut self, _: &Errand, _: u32) -> bool {
        self.searches
    }

    fn complete(&mut self, _: &mut Errand) {}

    fn renew(&mut self, _: &mut Errand) -> bool {
        unreachable!("nobody asks for it")
    }

    fn begin(&mut self, _: &Errand, _: &Course) {}

    fn end(&mut self) {}

    fn arrive(&mut self, _: &Errand) {}

    fn stop(&mut self, _: bool) -> Stopped {
        unreachable!("nobody asks for it")
    }

    fn pause(&mut self) {}

    fn send(&mut self, news: News<Errand, Course>) {
        self.news.push(news);
    }
}

unsafe extern "win64" fn failed(_: Address, _: Address, _: Address) {
    log("failed", []);
}

unsafe extern "win64" fn no_mount(_: Address, _: Address) -> bool {
    false
}

unsafe extern "win64" fn sprint(_: Address, _: Address, _: bool) {}

/// Somebody in both programs.
struct Both<'g> {
    game: &'g Game,
    me: Address,
    actor: Actor,
    flying: f4_ai::movement::travel::flight::Flying,
    trip: Trip<Errand, Course>,
    maneuver: Option<Maneuver>,
    /// The request that the game has last, and whether the last one that we have is a halt or the like without a kind.
    request: Address,
}

impl Both<'_> {
    fn goer(&self) -> Goer {
        requests::any_goer(&Actor { flight: self.flying.flight, ..self.actor.clone() })
    }

    fn journey(&self) -> Option<Journey> {
        let errand = self.trip.request()?.clone();
        Some(Journey { errand, maneuver: self.maneuver.clone() })
    }

    /// Lets the stand-ins know how far the trip is.
    fn share(&self) {
        let stage = self.trip.stage();
        COMPANY.with_borrow_mut(|company| {
            let company = company.as_mut().expect("there is company");
            company.now = self.request;
            company.is_on_way = matches!(stage, TripStage::Searches | TripStage::Follows);
            company.has_failed = stage == TripStage::Nothing;
            company.is_done = stage == TripStage::Arrived;
        });
        SCENE.with_borrow_mut(|scene| {
            scene.request = (!self.request.is_null()).then(|| self.request.expose_provenance());
            scene.flying = self.flying.clone();
        });
    }

    /// Notes what both have asked for. The game's request stays, as the stand-in has it from now on.
    fn ask(&mut self, journey: Option<Journey>) {
        let request = REQUESTS.take().pop();
        let asked = request.map(|request| requests::read(self.game, request));
        let wanted = journey.as_ref().map(|journey| {
            let is_halt = journey.errand.terms.contains(f4_ai::movement::controller::Terms::IS_HALT);
            theirs(&journey.errand, journey.maneuver.as_ref(), (!is_halt).then(|| self.goer().keys()))
        });
        assert_eq!(asked, wanted, "{:?}", self.flying);
        if let (Some(request), Some(journey)) = (request, journey) {
            put(request, 8, MANY_USERS);
            self.set_out(request, journey);
        }
    }

    fn set_out(&mut self, request: Address, journey: Journey) {
        self.request = request;
        self.maneuver = journey.maneuver;
        let mut hearer = Hearer { searches: true, ..Hearer::default() };
        assert!(self.trip.ask(journey.errand, &mut hearer));
        assert_eq!(hearer.news, []);
    }

    /// Tells both what has become of the way, and compares what they do.
    fn hear(&mut self, news: &[News<Errand, Course>]) {
        let message = memory(0x40);
        put(message, 0x10, self.request);
        for news in news {
            let mut ours = Vec::new();
            let end = match news {
                News::Arrived { .. } => {
                    // The stand-ins for the game must not see what we have already done.
                    let flying = self.flying.clone();
                    let journey = self.journey().expect("they are on a way");
                    let deeds = self.flying.arrive(&journey);
                    ours = translate(&deeds, &mut self.flying, self.actor.plays);
                    SCENE.with_borrow_mut(|scene| scene.flying = flying);
                    call!(self.game, 0x1_40db_1db0, (Address, Address) -> u32, self.me, message);
                    ["arrived", "tell"]
                }
                News::Failed { .. } => {
                    call!(self.game, 0x1_40db_1f10, (Address, Address) -> u32, self.me, message);
                    ["failed", "tell"]
                }
                News::New { .. } | News::Fixed(_) => continue,
            };
            let works = u32::from(end[0] == "arrived");
            ours.extend([Did::Other(end[0], Vec::new()), Did::Other(end[1], vec![works])]);
            let theirs = stage::done();
            assert!(is_same(&ours, &theirs), "{ours:?} and not {theirs:?}: {:?}", self.flying);
        }
    }

    /// Both are the same after a frame.
    fn check(&mut self) {
        assert_eq!(self.flying.flight as u32, get::<u32>(self.me, place::LIFE) >> 14 & 7);
        // What the actor of the stand-ins has to follow, as the game would change it.
        let cell: Address = get(self.me, place::CELL);
        put(cell, 0x10, u32::from(self.flying.is_in_sky) << 13);
        self.share();
        let wants = self.journey().is_some_and(|journey| journey.is_take_off(self.trip.stage() == TripStage::Nothing));
        assert_eq!(call!(self.game, 0x1_40da_c6c0, (Address) -> bool, self.me), wants);
        let landing = self.journey().map_or(0, |journey| journey.landing().number());
        assert_eq!(call!(self.game, 0x1_40da_d340, (Address) -> u32, self.me), landing);
        assert!(is_complete());
    }

    /// Does one thing in both programs.
    fn frame(&mut self, choices: &mut Choices) {
        self.share();
        let goer = self.goer();
        match choices.0.below(12) {
            0 | 1 => {
                let goal = Goal { heading: None, tolerance: None, ..any_goal(choices) };
                let (at, cell) = (goal.position.to_array(), stage::cell(Some(goal.place)));
                let radius = goal.radius.unwrap_or(-1.0);
                call!(self.game, 0x1_40da_e3f0,
                    (Address, *const [f32; 3], Address, Address, f32, Address) -> bool,
                    self.me, &at, cell, ptr::null_mut(), radius, ptr::null_mut());
                self.ask(Some(Journey::to(&goer, &goal)));
            }
            2 => {
                call!(self.game, 0x1_40da_c560, (Address), self.me);
                let has_failed = self.trip.stage() == TripStage::Nothing;
                let wants = self.journey().is_some_and(|journey| journey.is_take_off(has_failed));
                self.ask((!wants).then(|| Journey::take_off(&goer)));
            }
            3 => {
                call!(self.game, 0x1_40da_eda0, (Address, f32), self.me, 1.5);
                let is_on_way = matches!(self.trip.stage(), TripStage::Searches | TripStage::Follows);
                let brakes = Stopping::of(true, self.flying.flight, None) == Stopping::Brakes
                    && goer::has_to_brake(self.trip.request(), is_on_way, false);
                self.ask(brakes.then(|| Journey { errand: goer.halt(1.5), maneuver: None }));
            }
            4 => {
                call!(self.game, 0x1_40dc_5130, (Address, bool), self.me, true);
                let is_busy = self.trip.stage() != TripStage::Arrived;
                let journey = self.journey().filter(|_| is_busy);
                self.ask_again(journey);
            }
            5 | 6 => self.go_for_maneuver(choices),
            7 | 8 => self.answer(choices.one_in(3)),
            9 | 10 => {
                let mut hearer = Hearer::default();
                let end = if choices.one_in(5) { Following::WasInterrupted } else { Following::HasArrived };
                self.trip.heed(end, &mut hearer);
                self.share();
                self.hear(&hearer.news);
            }
            _ => {
                // An animation changes how they fly.
                let flight = Flight::from_number(choices.0.below(7) as u8);
                call!(self.game, 0x1_40db_8230, (Address, u32) -> bool, self.me, flight as u32);
                let deeds = self.flying.change(flight);
                assert_eq!(translate(&deeds, &mut self.flying, true), stage::done());
            }
        }
    }

    /// The same way again. The game copies its request, and the details of a maneuver go with it.
    fn ask_again(&mut self, journey: Option<Journey>) {
        let request = REQUESTS.take().pop();
        let asked = request.map(|request| requests::read(self.game, request));
        let before = (!self.request.is_null()).then(|| requests::read(self.game, self.request));
        let here = self.goer();
        let wanted = journey.as_ref().and(before).map(|before| {
            let start = goer::anew(&journey.as_ref().unwrap().errand, here.position, here.place);
            let start = theirs(&start, None, None).start;
            Asked { start, ..before }
        });
        assert_eq!(asked, wanted);
        if let (Some(request), Some(mut journey)) = (request, journey) {
            put(request, 8, MANY_USERS);
            journey.errand = goer::anew(&journey.errand, here.position, here.place);
            self.set_out(request, journey);
        }
    }

    /// A procedure lets them land, hover or the like.
    fn go_for_maneuver(&mut self, choices: &mut Choices) {
        let (maneuver, request) = any_maneuver(self.game, choices);
        let errand = requests::any_errand(choices, &self.actor);
        let goal = errand.search.request.goal;
        let (target, kind) = match goal.facing {
            None => (Vec3::ZERO, 0),
            Some(Facing::Heading(heading)) => (Vec3::X * heading, 1),
            Some(Facing::Toward(point)) => (point, 3),
        };
        put(request, 0x48, target.to_array());
        put(request, 0x58, goal.position.to_array());
        put(request, 0x83, (kind as u8) << 2);
        call!(self.game, 0x1_40da_e310, (Address, *const Address) -> bool, self.me, &request);
        assert_eq!(REQUESTS.take(), [request]);
        self.set_out(request, Journey { errand, maneuver });
    }

    fn answer(&mut self, fails: bool) {
        let mut hearer = Hearer::default();
        let answer = if fails { Answer::Nothing } else { Answer::Found(Course::default()) };
        self.trip.answer(self.trip.round(), answer, &mut hearer);
        self.share();
        self.hear(&hearer.news);
    }
}

#[test]
#[ignore = "needs the game"]
fn journeys_are_the_same_for_hundreds_of_frames() {
    let (loaded, mut game) = (loaded(), game());
    let _flights = flights::prepare(&mut game);
    let _others = requests::prepare(&mut game);
    let _stops = stand_in! { game,
        0x1_40e0_f2c0 => no_mount,
        0x1_4081_d3d0 => sprint,
        // The world of somebody, which both of the above have.
        0x1_4040_f290 => flights::answers::world,
    };
    let races: Vec<_> = loaded.forms.races.iter().collect();
    let all = std::env::var_os("F4_ALL_JOURNEYS").is_some();
    let mut choices = Choices::new(61);
    let mut stages = [0_u32; 7];
    for number in 0..if all { 20_000 } else { 300 } {
        begin();
        REQUESTS.take();
        let race = races[number % races.len()];
        let mut actor = Actor::of_race(race, loaded.address(race.id), &mut choices);
        actor.flight = Flight::None;
        let flying = any_flying(&mut choices, &actor);
        // The original asks its race for this, which is the owner's here.
        let flying = f4_ai::movement::travel::flight::Flying {
            dies_on_ground: actor.race.is_some_and(|(_, [_, more])| more >> 13 & 1 != 0),
            is_in_sky: false,
            ..flying
        };
        let warps = object(&[(1, failed as *const c_void), (3, flights::answers::watch as *const c_void)]);
        let [goals, paths] = requests::parts();
        COMPANY.replace(Some(Company { avoids_player: true, accepts: true, ..Company::default() }));
        let more = [(0x110 / 8, flights::answers::is_obstacle as *const c_void)];
        let me = made(&actor, &more, &[goals, paths, (WARPS, warps)]);
        put(get::<Address>(process(me), 8), 0x4ba, true);
        put(me, place::CELL, memory(0x100));
        functions(me, place::KEYWORDS, &[(1, flights::answers::has_keyword as *const c_void)]);
        let request = ptr::null_mut();
        let mut both = Both { game: &game, me, actor, flying, trip: Trip::default(), maneuver: None, request };
        for _ in 0..300 {
            both.frame(&mut choices);
            both.check();
            stages[both.flying.flight as usize] += 1;
            if choices.one_in(4) {
                // They get ahead.
                both.actor.position += choices.vector(50.0);
                both.flying.position = both.actor.position;
                put(me, place::POSITION, both.actor.position.to_array());
                let done = stage::done();
                assert_eq!(done, []);
                stage::set_actor(&both.actor);
            }
        }
    }
    assert!(stages.iter().all(|count| *count > 1000), "{stages:?}");
}
