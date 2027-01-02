//! Others who work while the picture goes on.
//!
//! They read files and make things ready. If one of them fails with a panic, whoever takes the results ends with it too:
//! otherwise, one would wait for ever for something that never comes, or walk through a world without ground.

use std::{
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

/// Threads that do jobs, and what came of these. They go away with this, after the job that each has begun.
pub struct Crew<Job, Done> {
    jobs: Sender<Job>,
    done: Receiver<thread::Result<Done>>,
}

/// What one thread of a [`Crew`] does.
pub type Shift<'scope> = Box<dyn FnOnce() + Send + 'scope>;

impl<Job: Send, Done: Send> Crew<Job, Done> {
    /// Lets workers begin to wait for jobs, each on a thread that `spawn` makes. They are made there, so what they keep
    /// for themselves need not be able to go to another thread. A job that nobody needs any more has no result.
    pub fn new<'scope, Worker>(
        makers: impl IntoIterator<Item: FnOnce() -> Worker + Send + 'scope>,
        mut spawn: impl FnMut(Shift<'scope>),
    ) -> Self
    where
        Worker: FnMut(Job) -> Option<Done>,
        Job: 'scope,
        Done: 'scope,
    {
        let (jobs, to_do) = mpsc::channel();
        let (results, done) = mpsc::channel();
        let to_do = Arc::new(Mutex::new(to_do));
        for make in makers {
            let (to_do, results) = (Arc::clone(&to_do), results.clone());
            spawn(Box::new(move || work(make, &to_do, &results)));
        }
        Self { jobs, done }
    }

    /// Asks for a job.
    pub fn ask(&self, job: Job) {
        // If nobody is left to do it, all have failed, and that is among the results.
        _ = self.jobs.send(job);
    }

    /// Something that is done, if there is any.
    ///
    /// # Panics
    ///
    /// If somebody has failed, with the same panic.
    pub fn take(&self) -> Option<Done> {
        self.done.try_recv().ok().map(or_fail)
    }

    /// Waits until something is done. Gives nothing if nobody works any more.
    ///
    /// # Panics
    ///
    /// If somebody has failed, with the same panic.
    pub fn wait(&self) -> Option<Done> {
        self.done.recv().ok().map(or_fail)
    }
}

/// Does what there is to do until nobody can ask for more, or wants to know what came of it.
fn work<Job, Done, Worker: FnMut(Job) -> Option<Done>>(
    make: impl FnOnce() -> Worker,
    jobs: &Mutex<Receiver<Job>>,
    results: &Sender<thread::Result<Done>>,
) {
    let next = || jobs.lock().unwrap_or_else(PoisonError::into_inner).recv();
    let shift = || {
        let mut worker = make();
        while let Ok(job) = next() {
            if worker(job).is_some_and(|done| results.send(Ok(done)).is_err()) {
                break;
            }
        }
    };
    // Nobody uses the worker again after a panic. What it shares with others is only used until the program ends.
    if let Err(failure) = panic::catch_unwind(AssertUnwindSafe(shift)) {
        // Without anybody who takes results, the program ends anyway.
        _ = results.send(Err(failure));
    }
}

fn or_fail<Done>(done: thread::Result<Done>) -> Done {
    done.unwrap_or_else(|failure| panic::resume_unwind(failure))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Two workers who divide 100 by numbers, but for 1, which nobody needs.
    fn crew() -> Crew<u32, u32> {
        let make = || |number| (number != 1).then(|| 100 / number);
        Crew::new([make, make], |shift| drop(thread::spawn(shift)))
    }

    /// How waiting for all results ends. It fails if that takes too long, as it did when nobody was told of a panic.
    fn outcome(crew: Crew<u32, u32>, wait: fn(&Crew<u32, u32>) -> Vec<u32>) -> thread::Result<Vec<u32>> {
        const LONG: Duration = Duration::from_secs(20);
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || sender.send(panic::catch_unwind(AssertUnwindSafe(|| wait(&crew)))));
        receiver.recv_timeout(LONG).unwrap()
    }

    #[test]
    fn all_that_is_wanted_gets_done() {
        let crew = crew();
        [1, 2, 4, 1, 5].into_iter().for_each(|number| crew.ask(number));
        let mut done: Vec<_> = (0..3).filter_map(|_| crew.wait()).collect();
        done.sort_unstable();
        assert_eq!(done, [20, 25, 50]);
        assert_eq!(crew.take(), None);
    }

    #[test]
    fn whoever_waits_for_somebody_who_fails_fails_too() {
        let (waiting, looking) = (crew(), crew());
        for crew in [&waiting, &looking] {
            [2, 0].into_iter().for_each(|number| crew.ask(number));
        }
        let all: fn(&Crew<u32, u32>) -> Vec<u32> = |crew| std::iter::from_fn(|| crew.wait()).collect();
        // Each picture only looks whether something is there.
        let often: fn(&Crew<u32, u32>) -> Vec<u32> = |crew| {
            loop {
                _ = crew.take();
                thread::yield_now();
            }
        };
        for failure in [outcome(waiting, all), outcome(looking, often)] {
            let failure = failure.unwrap_err();
            let words = failure.downcast_ref::<&str>().copied();
            assert_eq!(words, Some("attempt to divide by zero"));
        }
    }

    #[test]
    fn one_hears_of_somebody_who_cannot_even_begin() {
        let make = || -> fn(u32) -> Option<u32> { panic!("no tools") };
        let failure = outcome(Crew::new([make], |shift| drop(thread::spawn(shift))), |crew| vec![crew.wait().unwrap()]);
        assert_eq!(failure.unwrap_err().downcast_ref::<&str>().copied(), Some("no tools"));
    }

    #[test]
    fn workers_go_home_with_the_crew() {
        let (sender, receiver) = mpsc::channel::<()>();
        // The worker has the sender, and nobody else has it.
        let make = move || move |_: u32| sender.send(()).ok();
        drop(Crew::new([make], |shift| drop(thread::spawn(shift))));
        assert_eq!(receiver.recv_timeout(Duration::from_secs(20)), Err(mpsc::RecvTimeoutError::Disconnected));
    }
}
