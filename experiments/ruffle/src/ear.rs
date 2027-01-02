//! Listens to what Ruffle writes down: `trace` of scripts, errors, and what it lacks.

use std::{
    fmt::{self, Write},
    sync::{Arc, Mutex, PoisonError},
};

use f4_oracle::player::Message;
use ruffle_core::backend::log::LogBackend;
use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span,
};

/// The messages that nobody has asked for yet.
#[derive(Clone, Default)]
pub struct Heard(Arc<Mutex<Vec<Message>>>);

impl Heard {
    pub fn push(&self, message: Message) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(message);
    }

    pub fn take(&self) -> Vec<Message> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl LogBackend for Heard {
    fn avm_trace(&self, message: &str) {
        self.push(Message::Trace(message.to_owned()));
    }

    fn avm_warning(&self, message: &str) {
        self.push(Message::Player(message.to_owned()));
    }
}

/// Ruffle has no other way to tell a program of errors in scripts than its own log.
impl Subscriber for Heard {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= Level::WARN
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}

    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        struct Text(String);
        impl Visit for Text {
            fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
                if field.name() == "message" {
                    write!(self.0, "{value:?}").expect("text can always grow");
                }
            }
        }

        let mut text = Text(String::new());
        event.record(&mut text);
        let is_script = event.metadata().target().starts_with("ruffle_core::avm2");
        self.push(match *event.metadata().level() {
            Level::ERROR if is_script => Message::Error(text.0),
            _ => Message::Player(text.0),
        });
    }

    fn enter(&self, _: &span::Id) {}

    fn exit(&self, _: &span::Id) {}
}
