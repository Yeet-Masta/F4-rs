//! The game behind a movie: it writes down what the movie calls, and answers as a test wants it.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    ffi::c_void,
    mem::ManuallyDrop,
    ptr::NonNull,
    slice,
};

use super::value::{Player, Raw, Value};
use crate::{
    game::Game,
    player::{Action, Answer, Answers, Call, Start, Target},
};

/// A `GFx::FunctionHandler`, which stands for the game behind a movie.
#[repr(C)]
pub(super) struct Functions<'a> {
    table: *const FunctionsTable,
    /// How many functions of scripts use it, and one more.
    users: Cell<u32>,
    game: &'a Game,
    /// The numbers of functions are places in this list.
    names: RefCell<Vec<String>>,
    calls: RefCell<Vec<Call>>,
    /// The answers to come for each function. The last one is never taken out.
    answers: RefCell<BTreeMap<String, VecDeque<Answer>>>,
    /// Objects of the movie that the game keeps, by the names of [`Action::Keep`].
    kept: RefCell<BTreeMap<String, Value<'a>>>,
    /// Why parts of answers could not be given. A panic cannot pass through the game, so that it has to wait.
    failures: RefCell<Vec<String>>,
}

#[repr(C)]
struct FunctionsTable {
    destroy: extern "win64" fn(),
    call: unsafe extern "win64" fn(&Functions, &Parameters),
}

/// `FunctionHandler::Params`
#[repr(C)]
struct Parameters {
    result: *mut Raw,
    movie: *mut c_void,
    this: *const Raw,
    arguments_with_this: *const Raw,
    arguments: *const Raw,
    count: u32,
    /// The number that the function was made with.
    function: usize,
}

static FUNCTIONS: FunctionsTable = FunctionsTable { destroy: nothing, call: answer_call };

extern "win64" fn nothing() {}

/// Writes down a call from the movie, and gives it the answer that the test wants.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn answer_call(functions: &Functions, parameters: &Parameters) {
    let player = Player { game: functions.game, movie: parameters.movie, functions: NonNull::from(functions).cast() };
    let arguments = match parameters.count {
        0 => &[],
        // SAFETY: the game gives so many arguments.
        count => unsafe { slice::from_raw_parts(parameters.arguments, count as usize) },
    };
    // The game owns the arguments, so that they are not released here.
    let arguments: Vec<_> = arguments.iter().map(|raw| ManuallyDrop::new(player.own(*raw))).collect();
    let name = functions.names.borrow()[parameters.function].clone();
    // Written down first, as the answer can make the movie call something else.
    let call = Call { name: name.clone(), arguments: arguments.iter().map(|argument| argument.data()).collect() };
    functions.calls.borrow_mut().push(call);

    let Some(answer) = functions.next_answer(&name) else { return };
    for action in &answer.actions {
        if let Err(failure) = functions.perform(player, &arguments, action) {
            functions.failures.borrow_mut().push(format!("the answer to {name}: {failure}"));
        }
    }
    // SAFETY: the game gives a place for the result, which has none yet.
    unsafe { parameters.result.write(player.value(&answer.result).into_raw()) };
}

impl<'a> Functions<'a> {
    /// Gives a new one, which is freed with [`Self::release`].
    pub fn new(game: &'a Game) -> NonNull<Self> {
        let functions = Self {
            table: &FUNCTIONS,
            users: Cell::new(1),
            game,
            names: RefCell::default(),
            calls: RefCell::default(),
            answers: RefCell::default(),
            kept: RefCell::default(),
            failures: RefCell::default(),
        };
        NonNull::from(Box::leak(Box::new(functions)))
    }

    /// Frees it. If a function of a script is still there, it has to stay.
    ///
    /// # Safety
    ///
    /// It must come from [`Self::new`], and nobody but scripts may use it after this.
    pub unsafe fn release(functions: NonNull<Self>) {
        // SAFETY: the caller vouches for it.
        unsafe {
            if functions.as_ref().users.get() == 1 {
                drop(Box::from_raw(functions.as_ptr()));
            }
        }
    }

    /// The number of a function, which gets one if it is new.
    pub fn number(&self, name: &str) -> usize {
        let mut names = self.names.borrow_mut();
        names.iter().position(|known| known == name).unwrap_or_else(|| {
            names.push(name.to_owned());
            names.len() - 1
        })
    }

    pub fn answer(&self, answers: &Answers) {
        let in_turn = answers.in_turn.iter().cloned().collect();
        self.answers.borrow_mut().insert(answers.function.clone(), in_turn);
    }

    fn next_answer(&self, function: &str) -> Option<Answer> {
        let mut answers = self.answers.borrow_mut();
        let in_turn = answers.get_mut(function)?;
        if in_turn.len() > 1 { in_turn.pop_front() } else { in_turn.front().cloned() }
    }

    pub fn take_calls(&self) -> Vec<Call> {
        self.calls.take()
    }

    pub fn take_failures(&self) -> Vec<String> {
        self.failures.take()
    }

    /// Lets go of all objects of the movie.
    pub fn forget(&self) {
        drop(self.kept.take());
    }

    /// Does something with objects of the movie. `arguments` are those of the call that is being answered.
    pub fn perform(
        &self,
        player: Player<'a>,
        arguments: &[ManuallyDrop<Value<'a>>],
        action: &Action,
    ) -> Result<(), String> {
        let find = |target| {
            self.find(player, arguments, target)
                .filter(Value::is_object)
                .ok_or_else(|| format!("there is no object at {target:?}"))
        };
        match action {
            Action::Keep { object, name } => {
                let object = find(object)?;
                // Letting go of the object before can run scripts, which may call the game again.
                let before = self.kept.borrow_mut().insert(name.clone(), object);
                drop(before);
            }
            Action::Set { object, variables } => {
                let object = find(object)?;
                for (name, value) in variables {
                    if !object.set_member(name, &player.value(value)) {
                        return Err(format!("the object has no place for {name}"));
                    }
                }
            }
            Action::Fill { list, items } => {
                let list = find(list)?;
                if !list.is_list() {
                    return Err(format!("what is to be filled is no list but {:?}", list.data()));
                }
                list.clear();
                for item in items {
                    list.push(&player.value(item));
                }
            }
            Action::Call { object, function, arguments } => {
                find(object)?
                    .call(function, arguments)
                    .ok_or_else(|| format!("{function} is missing or ended with an error"))?;
            }
        }
        Ok(())
    }

    fn find(&self, player: Player<'a>, arguments: &[ManuallyDrop<Value<'a>>], target: &Target) -> Option<Value<'a>> {
        let start = match &target.start {
            Start::Movie => return player.variable(&target.path),
            Start::Argument(index) => Value::clone(arguments.get(*index)?),
            Start::Kept(name) => self.kept.borrow().get(name)?.clone(),
        };
        start.at(&target.path)
    }
}
