//! The game behind a movie: it writes down what the movie calls, and answers as a test wants it.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

use f4_oracle::player::{Call, Data, Message};
use ruffle_core::{
    context::UpdateContext,
    external::{ExternalInterfaceProvider, Value},
};

use crate::{
    ear::Heard,
    texts::Texts,
    values::{decoded, encoded},
};

/// Shared by a movie and the part of Ruffle that calls the program.
#[derive(Clone, Default)]
pub struct Game {
    /// Whether `Questions.as` is there.
    pub is_asked: Rc<Cell<bool>>,
    pub calls: Rc<RefCell<Vec<Call>>>,
    pub answers: Rc<RefCell<BTreeMap<String, Data>>>,
    pub heard: Heard,
    /// What texts that begin with `$` stand for.
    pub texts: Rc<Texts>,
    /// Whether clips that cannot be seen stop. Some movies want this.
    pub is_invisible_stopped: Rc<Cell<bool>>,
}

impl ExternalInterfaceProvider for Game {
    fn call_method(&self, _: &mut UpdateContext<'_>, kind: &str, arguments: &[Value]) -> Value {
        match (kind, arguments) {
            ("game", [Value::String(name), Value::List(arguments)]) => {
                let arguments = arguments.iter().map(decoded).collect();
                self.calls.borrow_mut().push(Call { name: name.clone(), arguments });
                encoded(self.answers.borrow().get(name).unwrap_or(&Data::Nothing))
            }
            ("translate", [Value::String(key)]) => Value::String(self.texts.translated(key)),
            ("noInvisibleAdvance", []) => Value::Bool(self.is_invisible_stopped.get()),
            ("setNoInvisibleAdvance", [Value::Bool(is_stopped)]) => {
                self.is_invisible_stopped.set(*is_stopped);
                Value::Null
            }
            ("error", [Value::String(text)]) => {
                self.heard.push(Message::Error(text.clone()));
                Value::Null
            }
            // Movies can also call the page around them, which the game does not have.
            _ => Value::Null,
        }
    }

    fn on_callback_available(&self, _: &str) {
        self.is_asked.set(true);
    }

    fn get_id(&self) -> Option<String> {
        None
    }
}
