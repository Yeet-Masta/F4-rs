//! Who waits for a path: the same people are turned away, the others are served in the same order, and hear the same.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::{
    controller::{Errand, Guides, Terms},
    travel::{
        goer::Keys,
        line::{Guide, Purpose, Seat, Wanted, answer, dismiss},
    },
};
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    Destination, Outcome, Path, Start, Stop, Walker,
    avoid::others::{self, Courtesy},
    controller::trip::Answer,
    follow::{Course, Manner, Task},
    requests::{RequestSettings, Requests, Ticket, Urgency},
    walk::steering::Usual,
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::original::{
    Address, Choices, MANY_USERS, begin, call, get, is_complete, memory, object, part, put, replace,
};

/// What a search finds for the request with a number: the whole way, a part of it with so many stops, or nothing.
fn found(number: u32) -> (Outcome, usize) {
    match number.wrapping_mul(0x9e37_79b1) >> 28 {
        0..=7 => (Outcome::Complete, 2),
        8..=10 => (Outcome::Incomplete, 3),
        11 | 12 => (Outcome::Incomplete, 1),
        _ => (Outcome::Nowhere, 0),
    }
}

thread_local! {
    /// The requests that the game has searched for, in this order.
    static SERVED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// Where a request of this test has its number, which the game does not look at.
const NUMBER: usize = 0x150;
/// Where a path has how many stops it has, and whether it ends early.
const STOPS: usize = 0x80;
const IS_INCOMPLETE: usize = 0xac;

/// Stands in for `BSPathing::BuildPath`, which looks for a path and says whether it is a whole one.
unsafe extern "win64" fn search(_: Address, request: *const Address, path: *const Address) -> bool {
    // SAFETY: the game gives two smart pointers.
    let (number, path) = unsafe { (get(*request, NUMBER), *path) };
    SERVED.with_borrow_mut(|served| served.push(number));
    let (outcome, stops) = found(number);
    put(path, STOPS, stops as u32);
    put(path, IS_INCOMPLETE, outcome == Outcome::Incomplete);
    outcome == Outcome::Complete
}

/// The game's only `BSPathManager`.
struct Manager<'g> {
    game: &'g Game,
    place: Address,
}

/// What somebody hears from the game: a whole path, a part of one, or that there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Found,
    Part,
    Nothing,
}

impl<'g> Manager<'g> {
    /// Lets the game begin anew. Its thread for searches does not run here, so this test lets it work.
    fn new(game: &'g Game) -> Self {
        /// Where the object is, and the variable that says that it is made.
        const PLACE: usize = 0x1_458c_d0a8;
        const IS_MADE: usize = 0x1_458c_d0c8;
        /// Where the game has who knows a path that failed.
        const MOVEMENT: usize = 0x1_4659_3dc0;
        let place = game.global::<c_void>(PLACE);
        // SAFETY: these are variables of the game.
        unsafe {
            *game.global::<u32>(IS_MADE) = 1;
            *game.global::<Address>(MOVEMENT) = memory(0x200);
        }
        put(place, 0, [0_u128; 2]);
        call!(game, 0x1_424a_48e0, (Address) -> bool, place);
        Self { game, place }
    }

    /// The part that does the work.
    fn inner(&self) -> Address {
        get(self.place, 0)
    }

    /// Asks for a path, and gives the queue for the answer.
    fn ask(&self, request: Address) -> (bool, Address) {
        let queue = memory(0x40);
        call!(self.game, 0x1_4000_d3a0, (Address) -> Address, queue);
        put(queue, 0, MANY_USERS);
        let pointers = memory(0x10);
        put(pointers, 0, [request, queue]);
        let is_asked = call!(
            self.game,
            0x1_424a_4ab0,
            (Address, Address, Address, bool) -> bool,
            self.place,
            pointers,
            part(pointers, 8),
            true
        );
        (is_asked, queue)
    }

    /// Searches for all paths that are waited for.
    fn serve_all(&self) {
        call!(self.game, 0x1_424a_5210, (Address), self.place);
    }

    /// Turns away all who wait, as the game does before it loads a save. It waits for its thread then, so this does what
    /// the thread would do.
    fn dismiss_all(&self) {
        const STATE: usize = 0x98;
        const IS_CANCELLED: usize = 0xac;
        const PAUSING: u32 = 1;
        let inner = self.inner();
        put(inner, STATE, PAUSING);
        put(inner, IS_CANCELLED, true);
        call!(self.game, 0x1_424a_c560, (Address, bool), inner, true);
        call!(self.game, 0x1_424a_8280, (Address), inner);
        put(inner, IS_CANCELLED, false);
        put(inner, STATE, 0_u32);
    }

    /// Takes an answer out of a queue.
    fn hear(&self, queue: Address) -> Option<Heard> {
        let message = memory(0x20);
        call!(self.game, 0x1_424a_4430, (Address) -> Address, message);
        if !call!(self.game, 0x1_424a_4760, (Address, Address) -> bool, queue, message) {
            return None;
        }
        let path: Address = get(message, 0x10);
        let has_part = !path.is_null() && get::<bool>(path, IS_INCOMPLETE) && get::<u32>(path, STOPS) >= 2;
        Some(match get::<i32>(message, 0) {
            0 => Heard::Found,
            _ if has_part => Heard::Part,
            _ => Heard::Nothing,
        })
    }
}

/// A request of the game with a number. Urgent ones can wait however many wait.
fn request(number: u32, is_urgent: bool) -> Address {
    const SEARCH_FLAGS: usize = 0xba;
    const IS_URGENT: u16 = 1 << 6;
    let request = object(&[]);
    put(request, NUMBER, number);
    put(request, SEARCH_FLAGS, if is_urgent { IS_URGENT } else { 0 });
    request
}

fn place() -> Place {
    Place::World { world: Link::new(FormId(0x3c)), x: 0, y: 0 }
}

/// An errand that has its number as the height of its goal.
fn errand(number: u32) -> Errand {
    let goal = Destination::new(Vec3::Z * number as f32, place());
    let start = Start { position: Vec3::ZERO, place: place(), heading: None };
    let task = Task {
        start: start.position,
        goal,
        is_open: false,
        is_soft: false,
        facing_tolerance: 1.0,
        end_pace: 0.0,
        usual: Usual { pace: 1.0, acceleration: 1.0 },
        deceleration: 1.0,
        radius: 35.0,
        float_height: None,
        cuts_corners: false,
        manner: Manner::default(),
    };
    Errand {
        search: f4_ai::movement::agents::warp::Search {
            request: f4_navigation::Request::new(start, goal),
            walker: Walker::default(),
        },
        task,
        others: others::Errand { courtesy: Courtesy::Usual, pace: None },
        turn: Vec3::ONE,
        turn_acceleration: 1.0,
        terms: Terms::empty(),
    }
}

fn number(errand: &Errand) -> u32 {
    errand.task.goal.position.z as u32
}

/// What our search finds for an errand.
fn our_answer(wanted: &Wanted) -> Answer<Course> {
    let (outcome, stops) = found(number(&wanted.errand));
    answer(Path { stops: vec![Stop::at(Vec3::ZERO, place()); stops], outcome, ..Path::default() })
}

fn heard(answer: &Answer<Course>) -> Heard {
    match answer {
        Answer::Found(_) => Heard::Found,
        Answer::Part(_) => Heard::Part,
        Answer::Nothing => Heard::Nothing,
    }
}

/// Somebody in both programs.
struct Person {
    seat: Seat,
    request: Address,
    queue: Address,
    number: u32,
    round: u32,
    /// Whether they wait for an answer.
    waits: bool,
}

struct Town<'g> {
    manager: Manager<'g>,
    line: Requests<Wanted>,
    people: Vec<Person>,
    /// How many wait in the game whom nobody would hear any more. Ours have left the line.
    lost: usize,
}

impl Town<'_> {
    /// Lets somebody ask. Says whether they could.
    fn ask(&mut self, who: usize, is_same_again: bool, next: u32, is_urgent: bool) -> bool {
        let settings = RequestSettings::default();
        let person = &mut self.people[who];
        self.lost += usize::from(person.waits);
        if !is_same_again {
            (person.number, person.request) = (next, request(next, is_urgent));
        }
        person.round += 1;
        let (theirs, queue) = self.manager.ask(person.request);
        person.queue = queue;
        let mut wish = errand(person.number);
        let mut guide = Guide {
            line: &mut self.line,
            settings: &settings,
            seat: &mut person.seat,
            who: FormId(who as u32),
            keys: Keys::Own,
            urgency: if is_urgent { Urgency::Urgent } else { Urgency::Usual },
            position: Vec3::ZERO,
            place: place(),
            heading: 0.0,
            adviser: None,
            listener: None,
        };
        if is_same_again {
            assert!(guide.renew(&mut wish));
        }
        let ours = guide.search(&wish, person.round);
        assert_eq!(ours, theirs, "{who} asks for {next}, and {} wait", self.line.len());
        // Who is turned away hears at once that there is no path.
        let at_once = self.manager.hear(queue);
        assert_eq!(at_once, (!theirs).then_some(Heard::Nothing));
        person.waits = theirs;
        theirs
    }

    /// Compares what all hear who waited, and the order in which they were served.
    fn compare(&mut self, replies: Vec<(Ticket, Wanted, Answer<Course>)>, was_served: bool) {
        let mut theirs = SERVED.take();
        theirs.retain(|number| self.people.iter().any(|person| person.waits && person.number == *number));
        let ours: Vec<_> = replies.iter().map(|(_, wanted, _)| number(&wanted.errand)).collect();
        assert_eq!(ours, if was_served { theirs } else { ours.clone() });
        for (_, wanted, answer) in replies {
            let person = &mut self.people[wanted.who.0 as usize];
            assert_eq!(wanted.purpose, Purpose::Now(person.round));
            assert_eq!(Some(heard(&answer)), self.manager.hear(person.queue), "{}", person.number);
            person.waits = false;
        }
        assert!(self.people.iter().all(|person| !person.waits));
        self.lost = 0;
    }
}

#[test]
#[ignore = "needs the game"]
fn people_are_served_in_the_same_order() {
    const PEOPLE: usize = 70;
    let mut game = game();
    begin();
    replace! { game, 0x1_4248_c870 => search, }
    let mut choices = Choices::new(7);
    let (mut refused, mut repeated, mut dismissed, mut served) = (0, 0, 0, 0);
    let mut next = 0;
    for number in 0..80 {
        // In every second town, people wait until they are served, and there the line gets full.
        let is_patient = number % 2 == 0;
        begin();
        let nobody = |_| Person {
            seat: Seat::default(),
            request: ptr::null_mut(),
            queue: ptr::null_mut(),
            number: u32::MAX,
            round: 0,
            waits: false,
        };
        let mut town = Town {
            manager: Manager::new(&game),
            line: Requests::default(),
            people: (0..PEOPLE).map(nobody).collect(),
            lost: 0,
        };
        for _ in 0..300 {
            let who = choices.0.below(PEOPLE as u32) as usize;
            let waits = town.people[who].waits;
            // Those who change their mind still count for the game, and not for us. So nobody does if the line is long.
            let is_long = town.line.len() + town.lost > 40;
            next += 1;
            if !waits && (is_patient || !is_long) {
                let is_urgent = choices.one_in(12);
                refused += u32::from(!town.ask(who, false, next, is_urgent));
            } else if waits && !is_patient && !is_long {
                let is_same_again = choices.one_in(2);
                repeated += u32::from(is_same_again);
                town.ask(who, is_same_again, next, false);
            }
            if choices.one_in(if is_patient { 150 } else { 60 }) {
                town.manager.serve_all();
                let replies = town.line.serve(usize::MAX, our_answer);
                served += replies.len();
                let replies = replies.into_iter().map(|reply| (reply.ticket, reply.wanted, reply.answer)).collect();
                town.compare(replies, true);
            } else if choices.one_in(200) {
                town.manager.dismiss_all();
                let replies = dismiss(&mut town.line);
                dismissed += replies.len();
                let replies = replies.into_iter().map(|reply| (reply.ticket, reply.wanted, reply.answer)).collect();
                town.compare(replies, false);
            }
        }
        assert!(is_complete());
    }
    println!("{refused} refused, {repeated} repeated, {dismissed} dismissed, {served} served");
    assert!(refused > 100 && repeated > 100 && dismissed > 100 && served > 1000);
}
