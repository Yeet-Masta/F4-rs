//! What can be wrong when a save is loaded.

use f4_core::name::Name;
use f4_save::scripts::{ArrayNumber, ObjectNumber, StructNumber};

use crate::StackId;

/// Something of a save that cannot be used as it is, in the words of the original.
///
/// Most of the time a mod is gone, or has other scripts now. The game goes on without what does not fit any more.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadProblem {
    /// A class or struct that objects in the save have does not exist.
    #[error("Unable to get type {0} referenced by the save game. Objects of this type will not be loaded.")]
    Type(Name),
    /// A variable of a class or struct is not there any more.
    #[error(
        "Variable {name} on {what} {owner} loaded from save not found within the actual object. This variable will be \
         skipped."
    )]
    Variable {
        /// Its name.
        name: Name,
        /// Whether it belongs to a `script` or a `struct`.
        what: &'static str,
        /// The class or struct.
        owner: Name,
    },
    /// A variable has a type that does not exist.
    #[error(
        "Variable {name} on {what} {owner} has an invalid type {kind} loaded from save. This variable will be skipped."
    )]
    VariableType {
        /// Its name.
        name: Name,
        /// Whether it belongs to a `script` or a `struct`.
        what: &'static str,
        /// The class or struct.
        owner: Name,
        /// The type that it had.
        kind: Name,
    },
    /// A variable has another type now.
    #[error(
        "Type of variable {name} on {what} {owner}, which is {kind}, doesn't match the type loaded in the actual \
         object. This variable will be skipped."
    )]
    OtherType {
        /// Its name.
        name: Name,
        /// Whether it belongs to a `script` or a `struct`.
        what: &'static str,
        /// The class or struct.
        owner: Name,
        /// The type that it had.
        kind: Name,
    },
    /// The class of an object does not exist.
    #[error("Unable to re-create object 0x{:016X} - a {class} object attached to {thing}", number.0)]
    Object {
        /// Its number in the save.
        number: ObjectNumber,
        /// The class.
        class: Name,
        /// What it was on, as the game describes it.
        thing: String,
    },
    /// The same, for one that was on nothing.
    #[error("Unable to re-create a {0} object which is not attached to anything")]
    DetachedObject(Name),
    /// The type of a struct does not exist.
    #[error("Unable to re-create struct 0x{:016X}", .0.0)]
    Struct(StructNumber),
    /// The type of the items of an array does not exist.
    #[error("Unable to re-create array 0x{:016X}", .0.0)]
    Array(ArrayNumber),
    /// Two things have the same number, and only the first one counts.
    #[error("Duplicate {what} handle 0x{number:016X} loaded from {what} handle table - second {what} ignored")]
    Duplicate {
        /// What they are.
        what: &'static str,
        /// The number.
        number: u64,
    },
    /// A variable has an object that is not there.
    #[error("Object handle 0x{:016X} is missing from the object table - variable value will be cleared", .0.0)]
    NoObject(ObjectNumber),
    /// A variable has an object whose class is gone. Another script on the same thing takes its place.
    #[error("Object 0x{:016X} missing from save game - substituting {class}, a script attached to {thing}", number.0)]
    Substituted {
        /// The number of the object that is gone.
        number: ObjectNumber,
        /// The class of the other one.
        class: Name,
        /// What both are on.
        thing: String,
    },
    /// A variable has a struct that is not there.
    #[error("Struct handle 0x{:016X} is missing from the struct table - variable value will be cleared", .0.0)]
    NoStruct(StructNumber),
    /// A variable has an array that is not there.
    #[error("Array handle 0x{:016X} is missing from the array table - variable value will be cleared", .0.0)]
    NoArray(ArrayNumber),
    /// A variable is for objects or structs of a type that does not exist.
    #[error("Variable {what} type {name} is unknown, data will be lost")]
    UnknownType {
        /// Whether it is for an `object` or a `struct`.
        what: &'static str,
        /// The type.
        name: Name,
    },
    /// Not all about an object, struct or array can be used. Another problem says what.
    #[error("Unable to load {what} 0x{number:016X} from save game")]
    Contents {
        /// What it is.
        what: &'static str,
        /// Its number in the save.
        number: u64,
    },
    /// A stack cannot go on, and is gone. The problems before say why.
    #[error("Unable to load stack {0} from save game")]
    Stack(StackId),
    /// A function that ran is not in its script any more. It goes on as it was.
    #[error(
        "Function {function} in stack frame {frame} in stack {stack} doesn't exist in the in-game resource files - \
         using version from save"
    )]
    FunctionGone {
        /// Its class, its state and its name.
        function: String,
        /// The number of the function in the stack, counted from the outermost.
        frame: usize,
        /// The stack.
        stack: StackId,
    },
    /// A function that ran is another one in its script now. It goes on as it was.
    #[error(
        "Function {function} in stack frame {frame} in stack {stack} differs from the in-game resource files - using \
         version from save"
    )]
    FunctionDiffers {
        /// Its class, its state and its name.
        function: String,
        /// The number of the function in the stack, counted from the outermost.
        frame: usize,
        /// The stack.
        stack: StackId,
    },
    /// A function of the game is one of a script now.
    #[error(
        "Function {function} in stack frame {frame} in stack {stack} is native in the save, but non-native in game. \
         Cannot restore function."
    )]
    FunctionNotNative {
        /// Its class, its state and its name.
        function: String,
        /// The number of the function in the stack, counted from the outermost.
        frame: usize,
        /// The stack.
        stack: StackId,
    },
    /// A variable of a function has a value of another type.
    #[error(
        "Variable {variable} in stack frame {frame} in stack {stack} loaded from save doesn't match compiled type - \
         this function will be prevented from running"
    )]
    FunctionVariable {
        /// The number of the variable.
        variable: usize,
        /// The number of the function in the stack, counted from the outermost.
        frame: usize,
        /// The stack.
        stack: StackId,
    },
    /// A call or return that a stack waited for cannot be used.
    #[error("Failed to read function call/return message from save game")]
    Errand,
    /// A stack that waited for another one cannot go on, and is gone.
    #[error("Failed to read suspended stack from save game")]
    Suspended,
    /// The result that a stack waits for cannot be used. It gets nothing.
    #[error("Failed to load return value for pending latent return to stack {0}, replacing with None")]
    Return(StackId),
}
