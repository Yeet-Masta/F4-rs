//! What a movie says while it runs.

use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use ruffle_core::backend::log::LogBackend;

/// Something that a movie says.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Message {
    /// A script writes this with `trace`.
    Trace(String),
    /// This error ended a script. The movie goes on. Movies of the game have some too.
    Error(String),
    /// The player has found something odd in the movie.
    Warning(String),
}

/// The messages that nobody has asked for yet.
#[derive(Clone, Debug, Default)]
pub struct Heard(Rc<RefCell<VecDeque<Message>>>);

impl Heard {
    /// How many are kept if nobody asks. Some movies make an error in each frame.
    const MOST: usize = 256;

    fn push(&self, message: Message) {
        let mut messages = self.0.borrow_mut();
        if messages.len() == Self::MOST {
            messages.pop_front();
        }
        messages.push_back(message);
    }

    /// All of them, the oldest first.
    pub fn take(&self) -> Vec<Message> {
        self.0.take().into()
    }
}

impl LogBackend for Heard {
    fn avm_trace(&self, message: &str) {
        self.push(Message::Trace(message.to_owned()));
    }

    fn avm_warning(&self, message: &str) {
        self.push(Message::Warning(message.to_owned()));
    }

    fn avm_error(&self, message: &str) {
        self.push(Message::Error(message.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use ruffle_core::backend::log::LogBackend;

    use super::{Heard, Message};

    #[test]
    fn the_newest_messages_are_kept() {
        let heard = Heard::default();
        for number in 0..=Heard::MOST {
            heard.avm_trace(&number.to_string());
        }
        let messages = heard.take();
        assert_eq!(messages.len(), Heard::MOST);
        assert_eq!(messages.first(), Some(&Message::Trace("1".to_owned())));
        assert_eq!(messages.last(), Some(&Message::Trace("256".to_owned())));
        assert_eq!(heard.take(), []);
    }
}
