//! Asks several observers about somebody, and says when enough of them have answered.

/// Collects what observers noticed, for whoever wants to know it once, such as who saw a theft.
///
/// It listens to some knowledge, by [`join`](Self::join), and is [started](Self::start) when it listens to all that it
/// should. Then it is done when everybody has answered, or, if [one is enough](Self::until_noticed), as soon as somebody
/// noticed the target.
#[derive(Clone, Debug)]
pub struct Collector<T> {
    answers: Vec<T>,
    asked: usize,
    is_started: bool,
    is_done: bool,
    is_noticed: bool,
    is_one_enough: bool,
}

impl<T> Collector<T> {
    /// One that waits for all answers.
    pub fn of_all() -> Self {
        Self {
            answers: Vec::new(),
            asked: 0,
            is_started: false,
            is_done: false,
            is_noticed: false,
            is_one_enough: false,
        }
    }

    /// One that is done as soon as somebody noticed the target.
    pub fn until_noticed() -> Self {
        Self { is_one_enough: true, ..Self::of_all() }
    }

    /// Counts one more observer who will answer.
    pub fn join(&mut self) {
        self.asked += 1;
    }

    /// Says that nobody else will join. Returns whether it is done by that.
    pub fn start(&mut self) -> bool {
        let is_done = self.is_enough();
        self.is_done |= is_done;
        self.is_started = true;
        is_done
    }

    /// Takes an answer, with the observer's [highest level](super::Levels::highest). Returns whether it is done by that.
    /// What comes later is not taken.
    ///
    /// Each observer answers once: the listener stops to listen afterwards.
    pub fn take(&mut self, answer: T, highest_level: i16) -> bool {
        if self.is_done {
            return false;
        }
        self.answers.push(answer);
        self.is_noticed |= highest_level > 0;
        self.is_done = self.is_started && self.is_enough();
        self.is_done
    }

    /// The answers so far, in the order in which they came.
    pub fn answers(&self) -> &[T] {
        &self.answers
    }

    /// Whether somebody noticed the target.
    pub fn is_noticed(&self) -> bool {
        self.is_noticed
    }

    /// Whether it takes no more answers.
    pub fn is_done(&self) -> bool {
        self.is_done
    }

    fn is_enough(&self) -> bool {
        self.answers.len() == self.asked || self.is_noticed && self.is_one_enough
    }
}
