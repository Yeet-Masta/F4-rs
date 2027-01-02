//! What is around the things, the same for the port and for the game.
//!
//! What no function here knows itself, such as whether somebody is dead, is asked with a line of text. The answer
//! follows from that line, so both sides get the same. What they do is written down as lines, too.

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// What one side did, and was told.
#[derive(Clone, Debug, Default)]
pub struct Side {
    seed: u32,
    /// What it did outside, in this order.
    pub deeds: Vec<String>,
    /// What it wrote into the log: how bad it is, and the text.
    pub complaints: Vec<(u32, String)>,
    asked: HashMap<String, u32>,
    /// Whether aliases link things already.
    pub has_aliases: bool,
}

impl Side {
    pub fn new(seed: u32) -> Self {
        Self { seed, has_aliases: true, ..Self::default() }
    }

    /// Writes down that something is done.
    pub fn does(&mut self, deed: impl Display) {
        self.deeds.push(deed.to_string());
    }

    /// A question whose answer does not change.
    pub fn ask(&self, question: impl Display) -> u32 {
        let text = format!("{} {question}", self.seed);
        // FNV-1a, and a last step that mixes the high bits into the low ones.
        let hash = text.bytes().fold(0x811c_9dc5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
        (hash ^ hash >> 15).wrapping_mul(0x2c1b_3c6d) >> 8
    }

    /// An actor value. It is another one each time, as if something had happened in between.
    pub fn value(&mut self, question: impl Display) -> f32 {
        const VALUES: [f32; 8] = [0.0, 0.0, -1.0, -20.5, 5.0, 100.5, 3.0, f32::NAN];
        let question = question.to_string();
        let count = self.asked.entry(question.clone()).or_default();
        *count += 1;
        let answer = format!("{question} {count}");
        self.does(&question);
        VALUES[self.ask(answer) as usize % VALUES.len()]
    }

    /// One of some forms, or nothing.
    pub fn one_of<T: Copy>(&self, forms: &[T], question: impl Display) -> Option<T> {
        forms.get(self.ask(question) as usize % (forms.len() + 1)).copied()
    }

    /// How one prints a number so that one sees each bit.
    pub fn number(number: f32) -> String {
        if number.is_nan() { "none".to_owned() } else { format!("{:08x}", number.to_bits()) }
    }
}

/// What the game did. Its stand-ins are functions without a place for this.
static GAME: Mutex<Option<Side>> = Mutex::new(None);

/// The side of the game.
pub fn theirs() -> MutexGuard<'static, Option<Side>> {
    GAME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does something with the side of the game.
pub fn with_theirs<R>(action: impl FnOnce(&mut Side) -> R) -> R {
    action(theirs().get_or_insert_default())
}
