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
    Handle, Request, StackId, Value,
    value::{Answer, Argument, Class, Object, ValueType},
};

/// What a function of the game knows about the script that called it.
#[derive(Debug)]
pub struct Call<'a> {
    stack: StackId,
    complaints: &'a mut Vec<Complaint>,
}

impl<'a> Call<'a> {
    /// A call by a script. Whatever is wrong is added to `complaints`.
    pub fn new(stack: StackId, complaints: &'a mut Vec<Complaint>) -> Self {
        Self { stack, complaints }
    }

    /// The script that called.
    pub fn stack(&self) -> StackId {
        self.stack
    }

    /// Lets the script wait, if the function also [returns](Waiting) this.
    pub fn waiting<T>(&self) -> Waiting<T> {
        Waiting::new(self.stack)
    }

    /// Writes into the log of scripts that something is wrong. The function goes on.
    pub fn complain(&mut self, severity: Severity, text: impl Into<String>) {
        self.complaints.push(Complaint { stack: self.stack, severity, text: text.into() });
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
    /// A method needs something that the script is on.
    #[error("no native object bound to the script object")]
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

type Body<E> = dyn Fn(&mut Call<'_>, &mut E, Option<Handle>, Vec<Value>) -> Result<Outcome, CallError> + Send + Sync;

/// A function of the game, as the machine sees it.
pub struct Native<E> {
    parameters: Vec<ValueType>,
    result: ValueType,
    is_method: bool,
    is_latent: bool,
    is_immediate: bool,
    body: Box<Body<E>>,
}

impl<E> Native<E> {
    /// The types of what it is given.
    pub fn parameters(&self) -> &[ValueType] {
        &self.parameters
    }

    /// The type of what it gives.
    pub fn result(&self) -> &ValueType {
        &self.result
    }

    /// Whether it is called on something. Otherwise it is global.
    pub fn is_method(&self) -> bool {
        self.is_method
    }

    /// Whether scripts have to wait for it.
    pub fn is_latent(&self) -> bool {
        self.is_latent
    }

    /// Whether the script goes on with it at once. Otherwise the call waits for the machine's next update.
    pub fn is_immediate(&self) -> bool {
        self.is_immediate
    }

    /// Calls it, with what the script is on for a method.
    ///
    /// # Errors
    ///
    /// If it could not be called, or not begin.
    pub fn call(
        &self,
        call: &mut Call<'_>,
        engine: &mut E,
        target: Option<Handle>,
        arguments: Vec<Value>,
    ) -> Result<Outcome, CallError> {
        let (wanted, given) = (self.parameters.len(), arguments.len());
        if wanted != given {
            return Err(CallError::Count { wanted, given });
        }
        (self.body)(call, engine, target, arguments)
    }
}

impl<E> fmt::Debug for Native<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Native")
            .field("parameters", &self.parameters)
            .field("result", &self.result)
            .field("is_method", &self.is_method)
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
}

impl<E> Default for Natives<E> {
    fn default() -> Self {
        Self { classes: HashMap::new() }
    }
}

impl<E> Natives<E> {
    /// The functions of a class, to add some.
    pub fn class<K: Class>(&mut self) -> ClassNatives<'_, E, K> {
        ClassNatives { functions: self.classes.entry(Name::new(K::NAME)).or_default(), class: PhantomData }
    }

    /// The function of a class with a name.
    ///
    /// It does not look at the classes that this one extends, which only the machine knows.
    pub fn get(&self, class: Name, function: Name) -> Option<&Native<E>> {
        self.classes.get(&class)?.get(&function)
    }
}

/// The functions of class `K`.
#[derive(Debug)]
pub struct ClassNatives<'a, E, K> {
    functions: &'a mut HashMap<Name, Native<E>>,
    class: PhantomData<K>,
}

impl<E, K: Class> ClassNatives<'_, E, K> {
    /// Adds a global function: `fn(&mut Call, &mut E, arguments...)`.
    pub fn function<S>(&mut self, name: &str, function: impl NativeFunction<E, S>) -> &mut Self {
        self.add(name, function.into_native())
    }

    /// Adds a function that is called on something: `fn(&mut Call, &mut E, Object<K>, arguments...)`.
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
        self.functions.insert(Name::new(name), native);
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

/// Like [`NativeFunction`], but with the [`Object`] first that it is called on.
pub trait NativeMethod<E, K, S>: Send + Sync + 'static {
    /// What the machine calls.
    fn into_native(self) -> Native<E>;
}

/// Takes the next argument. Their number was checked before.
fn take<A: Argument>(arguments: &mut impl Iterator<Item = (usize, Value)>) -> Result<A, CallError> {
    let (place, value) = arguments.next().unwrap_or_default();
    A::from_value(value).ok_or(CallError::Argument(place))
}

macro_rules! native_functions {
    ($($argument:ident)*) => {
        impl<E, F, R, $($argument,)*> NativeFunction<E, fn($($argument,)*) -> R> for F
        where
            F: Fn(&mut Call<'_>, &mut E, $($argument,)*) -> R + Send + Sync + 'static,
            R: Returned,
            $($argument: Argument,)*
        {
            fn into_native(self) -> Native<E> {
                Native {
                    parameters: vec![$($argument::value_type(),)*],
                    result: R::value_type(),
                    is_method: false,
                    is_latent: R::IS_LATENT,
                    is_immediate: false,
                    body: Box::new(move |call, engine, _, arguments| {
                        let mut _arguments = arguments.into_iter().enumerate();
                        self(call, engine, $(take::<$argument>(&mut _arguments)?,)*).outcome()
                    }),
                }
            }
        }

        impl<E, K, F, R, $($argument,)*> NativeMethod<E, K, fn($($argument,)*) -> R> for F
        where
            F: Fn(&mut Call<'_>, &mut E, Object<K>, $($argument,)*) -> R + Send + Sync + 'static,
            R: Returned,
            $($argument: Argument,)*
        {
            fn into_native(self) -> Native<E> {
                Native {
                    parameters: vec![$($argument::value_type(),)*],
                    result: R::value_type(),
                    is_method: true,
                    is_latent: R::IS_LATENT,
                    is_immediate: false,
                    body: Box::new(move |call, engine, target, arguments| {
                        let target = Object::new(target.ok_or(CallError::NoObject)?);
                        let mut _arguments = arguments.into_iter().enumerate();
                        self(call, engine, target, $(take::<$argument>(&mut _arguments)?,)*).outcome()
                    }),
                }
            }
        }
    };
}
native_functions!();
native_functions!(A1);
native_functions!(A1 A2);
native_functions!(A1 A2 A3);
native_functions!(A1 A2 A3 A4);
native_functions!(A1 A2 A3 A4 A5);
native_functions!(A1 A2 A3 A4 A5 A6);
native_functions!(A1 A2 A3 A4 A5 A6 A7);
native_functions!(A1 A2 A3 A4 A5 A6 A7 A8);
native_functions!(A1 A2 A3 A4 A5 A6 A7 A8 A9);
native_functions!(A1 A2 A3 A4 A5 A6 A7 A8 A9 A10);
native_functions!(A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11);
