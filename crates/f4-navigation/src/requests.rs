//! Who waits for a path, and what is asked of the meshes beside paths.
//!
//! Searches take long, so nobody searches for themselves. They [ask](Requests::ask), and a stage of the frame
//! [serves](Requests::serve) the first ones, several at once. The answers come in the order in which the paths were asked
//! for, whichever was found first. So a frame gives the same result each time.
//!
//! Meshes come and go only between two calls of [`Requests::serve`], as that borrows them. Who waited when they changed is
//! served with what is there then.

mod join;
mod nearby;
mod room;
mod stand;

use std::collections::VecDeque;

use f4_core::settings::settings;
use rayon::prelude::*;

pub use self::{
    nearby::{Pick, Roads, Stroll},
    room::Room,
};

settings! {
    /// How many can wait for a path.
    pub struct RequestSettings {
        /// Whoever asks while so many wait gets none, unless it is [urgent](Urgency::Urgent).
        most_waiting: u32 = Ini("iMaxQueuedPathingRequests:Pathfinding", 50),
    }
}

/// How soon somebody needs their path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Urgency {
    /// They wait for their turn, or are turned away if too many wait.
    #[default]
    Usual,
    /// They wait for their turn, however many wait.
    Urgent,
}

/// Tells one request from all others, also from those of the same person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ticket(u64);

#[derive(Clone, Debug)]
struct Waiting<T> {
    ticket: Ticket,
    wanted: T,
}

/// An answer to a request.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply<T, A> {
    /// The request that it is for.
    pub ticket: Ticket,
    /// What was asked for.
    pub wanted: T,
    /// The answer.
    pub answer: A,
}

/// Those who wait for a path. `T` says what they want and who they are.
#[derive(Clone, Debug)]
pub struct Requests<T> {
    waiting: VecDeque<Waiting<T>>,
    next: u64,
}

// Not derived, as that would ask for a default of `T`.
impl<T> Default for Requests<T> {
    fn default() -> Self {
        Self { waiting: VecDeque::new(), next: 0 }
    }
}

impl<T> Requests<T> {
    /// Puts a request at the end of the line. Gives nothing if too many wait already.
    pub fn ask(&mut self, wanted: T, urgency: Urgency, settings: &RequestSettings) -> Option<Ticket> {
        if urgency == Urgency::Usual && self.waiting.len() >= settings.most_waiting as usize {
            return None;
        }
        let ticket = Ticket(self.next);
        self.next += 1;
        self.waiting.push_back(Waiting { ticket, wanted });
        Some(ticket)
    }

    /// Forgets a request. Says whether it still waited.
    pub fn cancel(&mut self, ticket: Ticket) -> bool {
        let place = self.place(ticket);
        place.and_then(|place| self.waiting.remove(place)).is_some()
    }

    /// Whether a request still waits.
    pub fn waits(&self, ticket: Ticket) -> bool {
        self.place(ticket).is_some()
    }

    /// The tickets only ever grow along the line.
    fn place(&self, ticket: Ticket) -> Option<usize> {
        self.waiting.binary_search_by_key(&ticket, |waiting| waiting.ticket).ok()
    }

    /// How many wait.
    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// Whether nobody waits.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Takes everybody out of the line, the first first, as the game does before it loads another place. Each of them
    /// has to hear that there is no path.
    pub fn dismiss(&mut self) -> impl Iterator<Item = (Ticket, T)> {
        self.waiting.drain(..).map(|Waiting { ticket, wanted }| (ticket, wanted))
    }
}

impl<T: Send + Sync> Requests<T> {
    /// Serves at most so many of those who wait, the first first. `search` is called for several at once, so it may only
    /// depend on what it gets. The answers are in the order of the requests.
    pub fn serve<A: Send>(&mut self, most: usize, search: impl Fn(&T) -> A + Sync) -> Vec<Reply<T, A>> {
        let count = most.min(self.waiting.len());
        let served: Vec<_> = self.waiting.drain(..count).collect();
        let answers = served.into_par_iter().map(|Waiting { ticket, wanted }| {
            let answer = search(&wanted);
            Reply { ticket, wanted, answer }
        });
        answers.collect()
    }
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use super::*;

    fn line(count: u32) -> (Requests<u32>, Vec<Ticket>) {
        let (mut requests, settings) = (Requests::default(), RequestSettings::default());
        let tickets = (0..count).map(|number| requests.ask(number, Urgency::Usual, &settings).unwrap()).collect();
        (requests, tickets)
    }

    #[test]
    fn answers_come_in_the_order_of_the_requests() {
        let (mut requests, tickets) = line(12);
        // The first ones take longest.
        let slowly = |number: &u32| {
            thread::sleep(Duration::from_millis(u64::from(12 - number)));
            number * 10
        };
        let replies = requests.serve(8, slowly);
        let answers: Vec<_> = replies.iter().map(|reply| (reply.ticket, reply.answer)).collect();
        let expected: Vec<_> = (0..8).map(|number| (tickets[number], number as u32 * 10)).collect();
        assert_eq!(answers, expected);
        assert_eq!(requests.len(), 4);
        // Fewer wait than could be served.
        assert_eq!(requests.serve(8, slowly).len(), 4);
        assert!(requests.is_empty());
    }

    #[test]
    fn whoever_comes_when_fifty_wait_is_turned_away() {
        let (mut requests, _) = line(50);
        let settings = RequestSettings::default();
        assert_eq!(requests.ask(50, Urgency::Usual, &settings), None);
        assert!(requests.ask(51, Urgency::Urgent, &settings).is_some());
        assert_eq!(requests.len(), 51);
        requests.serve(2, |_| ());
        assert!(requests.ask(52, Urgency::Usual, &settings).is_some());
    }

    #[test]
    fn who_gives_up_makes_room_for_the_next() {
        let (mut requests, tickets) = line(4);
        assert!(requests.cancel(tickets[1]));
        assert!(!requests.cancel(tickets[1]));
        assert_eq!(tickets.iter().map(|&ticket| requests.waits(ticket)).collect::<Vec<_>>(), [true, false, true, true]);
        let served = requests.serve(2, |number| *number);
        assert_eq!(served.iter().map(|reply| reply.answer).collect::<Vec<_>>(), [0, 2]);
        assert_eq!(requests.dismiss().collect::<Vec<_>>(), [(tickets[3], 3)]);
        assert!(!requests.waits(tickets[3]));
    }
}
