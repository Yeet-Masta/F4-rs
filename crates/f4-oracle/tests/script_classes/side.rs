//! What is around the functions, the same for the port and for the game.
//!
//! What no function here knows itself, such as whether somebody is dead, is asked with a line of text. The answer
//! follows from that line, so both sides get the same. What they do is written down as lines, too.

use std::{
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
    /// How many conditions were looked at since the last call.
    conditions: u32,
    /// The text of the message that is shown next.
    pub text: String,
}

impl Side {
    pub fn new(seed: u32) -> Self {
        Self { seed, ..Self::default() }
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

    /// Whether the next condition is true. They are told apart by their order.
    pub fn next_condition(&mut self) -> bool {
        self.conditions += 1;
        self.ask(format!("condition {} of {}", self.conditions, self.text)).is_multiple_of(2)
    }

    /// Takes what was done and said since the last time.
    pub fn take(&mut self) -> (Vec<String>, Vec<(u32, String)>) {
        self.conditions = 0;
        (std::mem::take(&mut self.deeds), std::mem::take(&mut self.complaints))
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
