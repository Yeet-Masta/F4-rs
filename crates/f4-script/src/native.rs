//! Functions of the game that scripts can call.
//!
//! A function of the game is an ordinary Rust function. Its types say what scripts see, so nothing has to be said
//! twice. `E` is the part of the game that functions work on: one struct that owns it, so that it can be lent out.
//!
//! Each script class has a file of its own with its functions and one that adds them:
//!
//! ```
//! use f4_script::{Call, Class, Handle, Natives, Object, Request, Waiting};
//!
//! /// Stands for the game.
//! #[derive(Default)]
//! struct Engine {
//!     sleepers: Vec<(f32, Waiting<()>)>,
//! }
//!
//! /// A bed.
//! enum Bed {}
//!
//! impl Class for Bed {
//!     const NAME: &'static str = "Bed";
//! }
//!
//! fn add_to(natives: &mut Natives<Engine>) {
//!     natives.class::<Bed>().function("Count", count).method("Sleep", sleep);
//! }
//!
//! /// `int Function Count() global native`
//! fn count(_: &mut Call<'_>, engine: &mut Engine) -> i32 {
//!     engine.sleepers.len() as i32
//! }
//!
//! /// `Function Sleep(float hours) native`. The script goes on after that time.
//! fn sleep(call: &mut Call<'_>, engine: &mut Engine, _bed: Object<Bed>, hours: f32) -> Option<Waiting<()>> {
//!     let waiting = call.waiting();
//!     engine.sleepers.push((hours, waiting));
//!     Some(waiting)
//! }
//! # add_to(&mut Natives::default());
//! ```

use std::{collections::HashMap, fmt, marker::PhantomData};

use f4_core::name::Name;

use crate::{
    Request, StackId, Surroundings, Value,
    profile::Order,
    value::{Answer, Argument, Class, Reading, Receiver, Scripted, ValueType},
};

/// What a function of the game knows about the script that called it.
#[derive(Debug)]
pub struct Call<'a> {
    stack: StackId,
    complaints: &'a mut Vec<Complaint>,
    /// The result for a script that does not have to wait after all.
    answer: Option<Value>,
    orders: Vec<Order>,
}

impl<'a> Call<'a> {
    /// A call by a script. Whatever is wrong is added to `complaints`.
    pub fn new(stack: StackId, complaints: &'a mut Vec<Complaint>) -> Self {
        Self { stack, complaints, answer: None, orders: Vec::new() }
    }

    /// The script that called.
    pub fn stack(&self) -> StackId {
        self.stack
    }

    /// Lets the script wait, if the function also [returns](Waiting) this.
    pub fn waiting<T>(&self) -> Waiting<T> {
        Waiting::new(self.stack)
    }

    /// As [`waiting`](Self::waiting), for a function that takes time but has nothing to wait for: the script goes on with
    /// `result` as soon as the function returns.
    pub fn done<T: Answer>(&mut self, result: T) -> Waiting<T> {
        self.answer = Some(result.into_value());
        self.waiting()
    }

    /// What [`done`](Self::done) was given, and what is to be measured.
    pub(crate) fn into_answer(self) -> (Option<Value>, Vec<Order>) {
        (self.answer, self.orders)
    }

    /// Begins or ends measuring how long scripts take, as soon as the function returns. If that is not possible, the log
    /// says why.
    pub fn profile(&mut self, order: Order) {
        self.orders.push(order);
    }

    /// Writes into the log of scripts that something is wrong. The function goes on.
    pub fn complain(&mut self, severity: Severity, text: impl Into<String>) {
        self.write(severity, Trace::Stack, text.into());
    }

    /// Writes a text into the log of scripts as it is, without saying how bad it is or which functions run.
    pub fn say(&mut self, text: impl Into<String>) {
        self.write(Severity::Info, Trace::Nothing, text.into());
    }

    /// As [`say`](Self::say), and then what the function that called does, with its variables.
    pub fn say_with_caller(&mut self, text: impl Into<String>) {
        self.write(Severity::Info, Trace::Caller, text.into());
    }

    fn write(&mut self, severity: Severity, trace: Trace, text: String) {
        self.complaints.push(Complaint { stack: self.stack, severity, text, trace });
    }
}

/// Something for the log of scripts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Complaint {
    /// The script that runs.
    pub stack: StackId,
    /// How bad it is.
    pub severity: Severity,
    /// What is wrong.
    pub text: String,
    /// What the log says about the functions that run.
    pub trace: Trace,
}

/// What the log says about the functions that run, besides a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trace {
    /// All of them, and how bad it is.
    Stack,
    /// Only the one that called the game, with its variables.
    Caller,
    /// Nothing.
    Nothing,
}

/// How bad something is for a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Good to know.
    Info,
    /// It may not do what was meant.
    Warning,
    /// It does not do what was meant.
    Error,
}

/// A script that waits for the end of a function, which gives a `T`.
///
/// A function that takes time, which Papyrus calls latent, returns `Option<Waiting<T>>`. It keeps a copy where the
/// game finds it later, and nothing means that it could not begin. The script stands still until somebody puts
/// [`Waiting::done`] into the list of requests. In a save, a wait is its [`StackId`].
#[must_use = "the script stands still until somebody has this"]
pub struct Waiting<T> {
    stack: StackId,
    result: PhantomData<fn(T)>,
}

impl<T> Waiting<T> {
    /// A script that waits, as a save says.
    pub fn new(stack: StackId) -> Self {
        Self { stack, result: PhantomData }
    }

    /// The script that waits.
    pub fn stack(self) -> StackId {
        self.stack
    }
}

impl<T: Answer> Waiting<T> {
    /// Lets the script go on with `result`.
    #[must_use = "the script goes on when the machine gets this"]
    pub fn done(self, result: T) -> Request {
        Request::Return { stack: self.stack, value: result.into_value() }
    }
}

// Derived ones would need `T` to have the same trait.
impl<T> Clone for Waiting<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Waiting<T> {}

impl<T> fmt::Debug for Waiting<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Waiting").field(&self.stack).finish()
    }
}

/// What came out of a call.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The function is done.
    Done(Value),
    /// The script has to wait for [`Request::Return`].
    Waiting,
}

/// Why a function of the game could not be called. The script goes on with nothing in the place of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// A method needs something that the script is on, which is of the right kind and still there.
    #[error("no native object bound to the script object, or object is of incorrect type")]
    NoObject,
    /// An argument has another type than the function wants.
    #[error("argument {0} has the wrong type")]
    Argument(usize),
    /// There are more or fewer arguments than the function wants.
    #[error("{given} arguments instead of {wanted}")]
    Count {
        /// How many the function wants.
        wanted: usize,
        /// How many there were.
        given: usize,
    },
    /// A function that takes time could not begin.
    #[error("latent function did not successfully start")]
    NotStarted,
}

/// What a function of the game can return: an [`Answer`], or `Option<Waiting<T>>` if it takes time.
pub trait Returned {
    /// Whether scripts have to wait for it.
    const IS_LATENT: bool;

    /// The type of the result that scripts see.
    fn value_type() -> ValueType;

    /// What came out of the call.
    ///
    /// # Errors
    ///
    /// If it takes time and did not begin.
    fn outcome(self) -> Result<Outcome, CallError>;
}

impl<T: Answer> Returned for T {
    const IS_LATENT: bool = false;

    fn value_type() -> ValueType {
        T::value_type()
    }

    fn outcome(self) -> Result<Outcome, CallError> {
        Ok(Outcome::Done(self.into_value()))
    }
}

impl<T: Answer> Returned for Option<Waiting<T>> {
    const IS_LATENT: bool = true;

    fn value_type() -> ValueType {
        T::value_type()
    }

    fn outcome(self) -> Result<Outcome, CallError> {
        self.map(|_| Outcome::Waiting).ok_or(CallError::NotStarted)
    }
}

/// What the function needs to read its arguments, before it gets the game for itself.
type World<E> = fn(&E) -> &dyn Surroundings;

type Body<E> =
    dyn Fn(&mut Call<'_>, &mut E, World<E>, Option<Scripted>, Vec<Value>) -> Result<Outcome, CallError> + Send + Sync;

/// A function of the game, as the machine sees it.
pub struct Native<E> {
    parameters: Vec<ValueType>,
    readings: Vec<Reading>,
    result: ValueType,
    receiver: Option<Reading>,
    is_latent: bool,
    is_immediate: bool,
    body: Box<Body<E>>,
}

impl<E> Native<E> {
    /// The types of what it is given.
    pub fn parameters(&self) -> &[ValueType] {
        &self.parameters
    }

    /// How it reads each of them.
    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }

    /// How it reads the script that it is called on. Nothing means that it is global.
    pub fn receiver(&self) -> Option<Reading> {
        self.receiver
    }

    /// The type of what it gives.
    pub fn result(&self) -> &ValueType {
        &self.result
    }

    /// Whether it is called on something. Otherwise it is global.
    pub fn is_method(&self) -> bool {
        self.receiver.is_some()
    }

    /// Whether scripts have to wait for it.
    pub fn is_latent(&self) -> bool {
        self.is_latent
    }

    /// Whether the script goes on with it at once. Otherwise the call waits for the machine's next update.
    pub fn is_immediate(&self) -> bool {
        self.is_immediate
    }

    /// Calls it, for a method on a script.
    ///
    /// # Errors
    ///
    /// If it could not be called, or not begin.
    pub fn call(
        &self,
        call: &mut Call<'_>,
        engine: &mut E,
        script: Option<Scripted>,
        arguments: Vec<Value>,
    ) -> Result<Outcome, CallError>
    where
        E: Surroundings,
    {
        let (wanted, given) = (self.parameters.len(), arguments.len());
        if wanted != given {
            return Err(CallError::Count { wanted, given });
        }
        (self.body)(call, engine, |engine| engine, script, arguments)
    }
}

impl<E> fmt::Debug for Native<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Native")
            .field("parameters", &self.parameters)
            .field("readings", &self.readings)
            .field("result", &self.result)
            .field("receiver", &self.receiver)
            .field("is_latent", &self.is_latent)
            .field("is_immediate", &self.is_immediate)
            .finish_non_exhaustive()
    }
}

/// All functions of the game that scripts can call, by class and name.
///
/// It is filled before the first script is linked. What is added later takes the place of what has the same name, so
/// extenders of scripts can add functions and repair those of the game.
#[derive(Debug)]
pub struct Natives<E> {
    classes: HashMap<Name, HashMap<Name, Native<E>>>,
    /// The class and the name of each function, in the order in which they came.
    order: Vec<(Name, Name)>,
}

impl<E> Default for Natives<E> {
    fn default() -> Self {
        Self { classes: HashMap::new(), order: Vec::new() }
    }
}

impl<E> Natives<E> {
    /// The functions of a class, to add some.
    pub fn class<K: Class>(&mut self) -> ClassNatives<'_, E, K> {
        let Self { classes, order } = self;
        ClassNatives { functions: classes.entry(Name::new(K::NAME)).or_default(), order, class: PhantomData }
    }

    /// The function of a class with a name.
    ///
    /// It does not look at the classes that this one extends, which only the machine knows.
    pub fn get(&self, class: Name, function: Name) -> Option<&Native<E>> {
        self.classes.get(&class)?.get(&function)
    }

    /// All functions, each with its class and its name, in the order in which they were added. One that takes the place
    /// of another has its place here too.
    pub fn iter(&self) -> impl Iterator<Item = (Name, Name, &Native<E>)> {
        self.order.iter().filter_map(|&(class, function)| Some((class, function, self.get(class, function)?)))
    }
}

/// The functions of class `K`.
#[derive(Debug)]
pub struct ClassNatives<'a, E, K> {
    functions: &'a mut HashMap<Name, Native<E>>,
    order: &'a mut Vec<(Name, Name)>,
    class: PhantomData<K>,
}

impl<E, K: Class> ClassNatives<'_, E, K> {
    /// Adds a global function: `fn(&mut Call, &mut E, arguments...)`.
    pub fn function<S>(&mut self, name: &str, function: impl NativeFunction<E, S>) -> &mut Self {
        self.add(name, function.into_native())
    }

    /// Adds a function that is called on something: `fn(&mut Call, &mut E, Object<K>, arguments...)`, or with another
    /// [`Receiver`] in the place of the object.
    pub fn method<S>(&mut self, name: &str, method: impl NativeMethod<E, K, S>) -> &mut Self {
        self.add(name, method.into_native())
    }

    /// Lets scripts go on with functions of this class [at once](Native::is_immediate).
    ///
    /// This decides how much a script gets done in one frame, so it has to be as in the original.
    pub fn immediate(&mut self, names: &[&str]) -> &mut Self {
        for name in names {
            if let Some(native) = self.functions.get_mut(&Name::new(name)) {
                native.is_immediate = true;
            }
        }
        self
    }

    fn add(&mut self, name: &str, native: Native<E>) -> &mut Self {
        let name = Name::new(name);
        if self.functions.insert(name, native).is_none() {
            self.order.push((Name::new(K::NAME), name));
        }
        self
    }
}

/// A Rust function with up to eleven [`Argument`]s, as many as the original has at most.
///
/// `S` only tells functions with different types apart.
pub trait NativeFunction<E, S>: Send + Sync + 'static {
    /// What the machine calls.
    fn into_native(self) -> Native<E>;
}

/// Like [`NativeFunction`], but with the [`Receiver`] first that it is called on.
pub trait NativeMethod<E, K, S>: Send + Sync + 'static {
    /// What the machine calls.
    fn into_native(self) -> Native<E>;
}

/// Takes the next argument. Their number was checked before.
fn take<A: Argument>(
    arguments: &mut impl Iterator<Item = (usize, Value)>,
    world: &dyn Surroundings,
) -> Result<A, CallError> {
    let (place, value) = arguments.next().unwrap_or_default();
    A::from_value(value, world).ok_or(CallError::Argument(place))
}

macro_rules! native_functions {
    ($($argument:ident $value:ident)*) => {
        impl<E, F, R, $($argument,)*> NativeFunction<E, fn($($argument,)*) -> R> for F
        where
            F: Fn(&mut Call<'_>, &mut E, $($argument,)*) -> R + Send + Sync + 'static,
            R: Returned,
            $($argument: Argument,)*
        {
            fn into_native(self) -> Native<E> {
                Native {
                    parameters: vec![$($argument::value_type(),)*],
                    readings: vec![$($argument::READING,)*],
                    result: R::value_type(),
                    receiver: None,
                    is_latent: R::IS_LATENT,
                    is_immediate: false,
                    body: Box::new(move |call, engine, world, _, arguments| {
                        let (_world, mut _arguments) = (world(engine), arguments.into_iter().enumerate());
                        $(let $value = take::<$argument>(&mut _arguments, _world)?;)*
                        self(call, engine, $($value,)*).outcome()
                    }),
                }
            }
        }

        impl<E, K, F, T, R, $($argument,)*> NativeMethod<E, K, fn(T, $($argument,)*) -> R> for F
        where
            F: Fn(&mut Call<'_>, &mut E, T, $($argument,)*) -> R + Send + Sync + 'static,
            T: Receiver<K>,
            R: Returned,
            $($argument: Argument,)*
        {
            fn into_native(self) -> Native<E> {
                Native {
                    parameters: vec![$($argument::value_type(),)*],
                    readings: vec![$($argument::READING,)*],
                    result: R::value_type(),
                    receiver: Some(T::READING),
                    is_latent: R::IS_LATENT,
                    is_immediate: false,
                    body: Box::new(move |call, engine, world, script, arguments| {
                        let (world, mut _arguments) = (world(engine), arguments.into_iter().enumerate());
                        let receiver = script.and_then(|script| T::from_script(script, world));
                        let receiver = receiver.ok_or(CallError::NoObject)?;
                        $(let $value = take::<$argument>(&mut _arguments, world)?;)*
                        self(call, engine, receiver, $($value,)*).outcome()
                    }),
                }
            }
        }
    };
}
native_functions!();
native_functions!(A1 a1);
native_functions!(A1 a1 A2 a2);
native_functions!(A1 a1 A2 a2 A3 a3);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5 A6 a6);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5 A6 a6 A7 a7);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5 A6 a6 A7 a7 A8 a8);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5 A6 a6 A7 a7 A8 a8 A9 a9);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5 A6 a6 A7 a7 A8 a8 A9 a9 A10 a10);
native_functions!(A1 a1 A2 a2 A3 a3 A4 a4 A5 a5 A6 a6 A7 a7 A8 a8 A9 a9 A10 a10 A11 a11);
