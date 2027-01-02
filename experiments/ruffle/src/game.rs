//! The game behind a movie: it writes down what the movie calls, and answers as a test wants it.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};

use f4_oracle::player::{Answer, Answers, Call, Data, Message};
use ruffle_core::{
    context::UpdateContext,
    external::{ExternalInterfaceProvider, Value},
};

use crate::{
    ear::Heard,
    texts::Texts,
    values::{answer, decoded, encoded},
};

/// Shared by a movie and the part of Ruffle that calls the program.
#[derive(Clone, Default)]
pub struct Game {
    /// Whether `Questions.as` is there.
    pub is_asked: Rc<Cell<bool>>,
    pub calls: Rc<RefCell<Vec<Call>>>,
    /// The answers to come for each function. The last one is never taken out.
    pub answers: Rc<RefCell<BTreeMap<String, VecDeque<Answer>>>>,
    /// Why parts of answers could not be given.
    pub failures: Rc<RefCell<Vec<String>>>,
    pub heard: Heard,
    /// What texts that begin with `$` stand for.
    pub texts: Rc<Texts>,
    /// What the script extender F4SE puts at the root of the movie, if it is there.
    pub extender: Option<Rc<Data>>,
    /// Whether clips that cannot be seen stop. Some movies want this.
    pub is_invisible_stopped: Rc<Cell<bool>>,
}

impl Game {
    /// Settles what a function answers from now on.
    pub fn answer(&self, answers: &Answers) {
        self.answers.borrow_mut().insert(answers.function.clone(), answers.in_turn.iter().cloned().collect());
    }

    /// Without an answer, a function does nothing and gives nothing.
    fn next_answer(&self, function: &str) -> Answer {
        let mut answers = self.answers.borrow_mut();
        let Some(in_turn) = answers.get_mut(function) else { return Answer::default() };
        let next = if in_turn.len() > 1 { in_turn.pop_front() } else { in_turn.front().cloned() };
        next.unwrap_or_default()
    }
}

impl ExternalInterfaceProvider for Game {
    fn call_method(&self, _: &mut UpdateContext<'_>, kind: &str, arguments: &[Value]) -> Value {
        match (kind, arguments) {
            ("game", [Value::String(name), Value::List(arguments)]) => {
                let arguments = arguments.iter().map(decoded).collect();
                self.calls.borrow_mut().push(Call { name: name.clone(), arguments });
                answer(&self.next_answer(name))
            }
            ("failure", [Value::String(name), Value::String(failure)]) => {
                self.failures.borrow_mut().push(format!("the answer to {name}: {failure}"));
                Value::Null
            }
            ("extender", []) => self.extender.as_deref().map_or(Value::Null, encoded),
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
