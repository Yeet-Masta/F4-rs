//! The path that somebody is on, from asking for it until they arrive.

use crate::{avoid::Verdict, follow::walker::Stopped, walk::saved::Archive};

/// How far somebody is with their path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TripStage {
    /// They have none: nobody asked for one, it failed, or it was taken from them.
    #[default]
    Nothing,
    /// It is being looked for.
    Searches,
    /// They are on it.
    Follows,
    /// They got to its end.
    Arrived,
}

/// What a request for a path says about how to treat it.
pub trait Asked: Clone + PartialEq {
    /// Whether the path can be looked for at all, as it has a start and a goal.
    fn is_valid(&self) -> bool;

    /// Whether somebody goes as far as the path leads if it does not get to the goal.
    fn takes_part_of_way(&self) -> bool;

    /// Whether the path is given and not searched for. Nobody looks after such a path, and it is never replaced.
    fn is_fixed(&self) -> bool;

    /// Whether the first trouble on the way ends it, instead of another search.
    fn gives_up_at_once(&self) -> bool;

    /// Whether the parts may add to it, as [`Party::complete`] does.
    fn takes_advice(&self) -> bool;
}

/// Those who have to do with a path: who searches for it, who follows it, who looks after it, and who wants to know.
pub trait Party<R, P> {
    /// Begins to search. The answer goes to [`Trip::answer`] with this round. Says whether the search could begin.
    fn search(&mut self, request: &R, round: u32) -> bool;

    /// Adds to a request what the parts know about the way, such as places to go around.
    fn complete(&mut self, request: &mut R);

    /// Brings a request up to date before the same way is searched for again, such as where it begins. Says whether
    /// that still makes sense.
    fn renew(&mut self, request: &mut R) -> bool;

    /// Tells all parts about a new path.
    fn begin(&mut self, request: &R, path: &P);

    /// Tells all parts that there is no path any more.
    fn end(&mut self);

    /// Tells all parts that somebody has arrived.
    fn arrive(&mut self, request: &R);

    /// Stops whoever follows the path. Who is not at the goal yet only does so if it has to be `now_or_never`.
    fn stop(&mut self, now_or_never: bool) -> Stopped;

    /// Lets somebody stand still in the next frame.
    fn pause(&mut self);

    /// Passes a message on.
    fn send(&mut self, news: News<R, P>);
}

/// What others want to know about the path of somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News<R, P> {
    /// They follow a new one.
    New {
        /// What they asked for.
        request: R,
        /// What they got.
        path: P,
    },
    /// They are at its end.
    Arrived {
        /// What they asked for.
        request: R,
        /// The path. It is not known if it was taken out of an old save.
        path: Option<P>,
    },
    /// It was not found, cannot be followed any more, or nobody wants it any more.
    ///
    /// The original has a message of its own for the last, but that goes by the name of the other one. So whoever gets
    /// it takes a path that was cancelled for one that failed.
    Failed {
        /// What they asked for.
        request: R,
        /// The path until now, if there was one.
        path: Option<P>,
    },
    /// Whether they follow a path that is [fixed](Asked::is_fixed) from now on.
    Fixed(bool),
}

/// What a search for a path gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer<P> {
    /// A path to the goal.
    Found(P),
    /// A path that ends before it, with at least two stops.
    Part(P),
    /// Nothing that leads anywhere.
    Nothing,
}

/// What somebody asked for, and what they got.
///
/// `R` is a request and `P` a path, or the keys of both.
#[derive(Clone, Debug, PartialEq)]
pub struct Trip<R, P> {
    stage: TripStage,
    request: Option<R>,
    path: Option<P>,
    /// Counts searches. Answers to earlier ones do not count any more.
    round: u32,
}

// Not derived, as that would ask for defaults of `R` and `P`.
impl<R, P> Default for Trip<R, P> {
    fn default() -> Self {
        Self { stage: TripStage::Nothing, request: None, path: None, round: 0 }
    }
}

impl<R: Asked, P: Clone> Trip<R, P> {
    /// How far they are.
    pub fn stage(&self) -> TripStage {
        self.stage
    }

    /// What they asked for at last. It stays when the path is gone.
    pub fn request(&self) -> Option<&R> {
        self.request.as_ref()
    }

    /// The number of the last search, which [`Self::answer`] wants to have.
    pub fn round(&self) -> u32 {
        self.round
    }

    /// How far they are with this request, or nothing if they have another one.
    pub fn stage_of(&self, request: &R) -> Option<TripStage> {
        (self.request.as_ref() == Some(request)).then_some(self.stage)
    }

    /// The path that they got.
    pub fn path(&self) -> Option<&P> {
        self.path.as_ref()
    }

    /// Asks for a path, instead of what was asked for before. Says whether the search could begin. Nothing changes if
    /// the request is not valid.
    pub fn ask(&mut self, request: R, party: &mut impl Party<R, P>) -> bool {
        if !request.is_valid() {
            return false;
        }
        self.path = None;
        let is_busy = matches!(self.stage, TripStage::Searches | TripStage::Follows);
        if is_busy && self.is_fixed() {
            party.send(News::Fixed(false));
        }
        let request = self.request.insert(request);
        if request.takes_advice() {
            party.complete(request);
        }
        self.search(party)
    }

    /// Searches for what was asked for. If that is not possible, the path has failed.
    fn search(&mut self, party: &mut impl Party<R, P>) -> bool {
        self.stage = TripStage::Searches;
        self.round = self.round.wrapping_add(1);
        let begins = self.request.as_ref().is_some_and(|request| party.search(request, self.round));
        if !begins {
            self.fail(party);
        }
        begins
    }

    /// Takes a path that somebody else has found, with the request that it is for.
    pub fn take(&mut self, request: R, path: P, party: &mut impl Party<R, P>) {
        self.request = Some(request);
        self.follow(path, party);
        if self.is_fixed() {
            party.send(News::Fixed(true));
        }
    }

    /// Takes the answer to a search. One to an earlier search is ignored.
    pub fn answer(&mut self, round: u32, answer: Answer<P>, party: &mut impl Party<R, P>) {
        if self.stage != TripStage::Searches || round != self.round {
            return;
        }
        let takes_part = self.request.as_ref().is_some_and(Asked::takes_part_of_way);
        match answer {
            Answer::Found(path) => self.follow(path, party),
            Answer::Part(path) if takes_part => self.follow(path, party),
            Answer::Part(_) | Answer::Nothing => self.fail(party),
        }
    }

    fn follow(&mut self, path: P, party: &mut impl Party<R, P>) {
        self.stage = TripStage::Follows;
        self.path = Some(path.clone());
        if let Some(request) = &self.request {
            party.begin(request, &path);
            party.send(News::New { request: request.clone(), path });
        }
    }

    /// Searches again for the same request, as something has changed on the way. Who has arrived only forgets the path.
    pub fn ask_again(&mut self, party: &mut impl Party<R, P>) {
        match self.stage {
            TripStage::Nothing => {}
            TripStage::Searches | TripStage::Follows => self.renew(party),
            TripStage::Arrived => self.path = None,
        }
    }

    fn renew(&mut self, party: &mut impl Party<R, P>) {
        let Some(request) = &mut self.request else { return };
        let makes_sense = party.renew(request);
        if request.takes_advice() {
            party.complete(request);
        }
        self.path = None;
        if makes_sense {
            self.search(party);
        } else {
            self.fail(party);
        }
    }

    /// Forgets what somebody asked for.
    pub fn cancel(&mut self, party: &mut impl Party<R, P>) {
        self.fail(party);
        self.request = None;
    }

    /// Ends the path.
    pub fn fail(&mut self, party: &mut impl Party<R, P>) {
        if self.stage == TripStage::Nothing {
            return;
        }
        party.end();
        self.stage = TripStage::Nothing;
        let path = self.path.take();
        if let Some(request) = self.request.clone() {
            party.send(News::Failed { request, path });
        }
        if self.is_fixed() {
            party.send(News::Fixed(false));
        }
    }

    fn is_fixed(&self) -> bool {
        self.request.as_ref().is_some_and(Asked::is_fixed)
    }

    /// Notes what whoever follows the path says about it: that they are at its end, or cannot go on.
    pub fn heed(&mut self, follower: Following, party: &mut impl Party<R, P>) {
        if self.stage != TripStage::Follows {
            return;
        }
        match follower {
            Following::GoesOn => {}
            Following::HasArrived => self.arrive(party),
            Following::WasInterrupted => self.fail(party),
        }
    }

    fn arrive(&mut self, party: &mut impl Party<R, P>) {
        self.stage = TripStage::Arrived;
        if let Some(request) = &self.request {
            party.arrive(request);
            party.send(News::Arrived { request: request.clone(), path: self.path.clone() });
        }
        if self.is_fixed() {
            party.send(News::Fixed(false));
        }
    }

    /// Does what the parts that look after the path want: the gravest of their verdicts counts. Says whether somebody
    /// gives up. Then others are to avoid the places that are in the verdicts.
    pub fn judge(&mut self, verdicts: &[Verdict], party: &mut impl Party<R, P>) -> bool {
        if self.stage != TripStage::Follows || self.is_fixed() {
            return false;
        }
        let gravest = verdicts.iter().max_by_key(|verdict| gravity(verdict));
        match gravest.copied().unwrap_or_default() {
            Verdict::Continue => false,
            Verdict::Stop => {
                party.stop(false);
                false
            }
            Verdict::Wait => {
                party.pause();
                false
            }
            Verdict::Repath => self.replace(party),
            Verdict::Fail(_) => self.give_up(party),
        }
    }

    /// Searches for another path, unless they are at the goal already. Says whether they give up instead.
    fn replace(&mut self, party: &mut impl Party<R, P>) -> bool {
        let stopped = party.stop(false);
        if stopped == Stopped::AtGoal {
            return false;
        }
        if self.request.as_ref().is_some_and(Asked::gives_up_at_once) {
            return stopped == Stopped::Not && self.give_up(party);
        }
        self.renew(party);
        false
    }

    fn give_up(&mut self, party: &mut impl Party<R, P>) -> bool {
        let gives_up = party.stop(true) == Stopped::OnTheWay;
        if gives_up {
            self.fail(party);
        }
        gives_up
    }

    /// Shows all values to a save. `request` and `path` show one of each. After reading, [`Self::resume`] has to follow.
    pub fn visit<T: Archive>(
        &mut self,
        archive: &mut T,
        request: impl FnOnce(&mut Option<R>, &mut T),
        path: impl FnOnce(&mut Option<P>, &mut T),
    ) {
        let mut number = self.stage as u32;
        archive.whole(&mut number);
        let all = [TripStage::Nothing, TripStage::Searches, TripStage::Follows, TripStage::Arrived];
        self.stage = all.get(number as usize).copied().unwrap_or_default();
        request(&mut self.request, archive);
        path(&mut self.path, archive);
    }

    /// Goes on after a save was read: searches are not in there, and begin anew. A path that does not lead anywhere, as
    /// `is_valid` says, has failed.
    pub fn resume(&mut self, is_valid: impl FnOnce(&P) -> bool, party: &mut impl Party<R, P>) {
        if self.path.as_ref().is_some_and(|path| !is_valid(path)) {
            self.fail(party);
        }
        if self.stage == TripStage::Searches {
            self.search(party);
        }
    }
}

/// What whoever follows a path says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Following {
    /// They are still on the way.
    GoesOn,
    /// They are at its end.
    HasArrived,
    /// They cannot go on.
    WasInterrupted,
}

/// How grave a verdict is. The graver one of two counts.
fn gravity(verdict: &Verdict) -> u8 {
    match verdict {
        Verdict::Continue => 0,
        Verdict::Stop => 1,
        Verdict::Wait => 2,
        Verdict::Repath => 3,
        Verdict::Fail(_) => 4,
    }
}
