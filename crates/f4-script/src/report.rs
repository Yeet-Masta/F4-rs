//! The log of scripts: what was wrong while they were linked and while they ran.

use std::sync::Arc;

use f4_core::name::Name;

pub use crate::machine::{BindProblem, Place, Refusal, Skip};
use crate::{Handle, LinkProblem, StackId, class::Comparison, native::Severity};

/// An entry of the log.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// A class cannot be used, or not all of it.
    Link(LinkProblem),
    /// The scripts of a form are not as it says.
    Bind(BindProblem),
    /// Something went wrong while a script ran. It went on after that.
    Run {
        /// How bad it is.
        severity: Severity,
        /// What was wrong.
        problem: Problem,
        /// The functions that were running, the innermost first.
        calls: Vec<Running>,
    },
    /// The game ended the wait of a stack that is not there any more.
    Gone(StackId),
    /// There is still a stack with the next number, so it gets the one after that.
    Used(StackId),
    /// There are too many stacks. What each of them does comes after this.
    Crowd(CrowdProblem),
    /// What a stack does, in several lines.
    Stack(String),
    /// What a script, or the game itself, has to say. It stands in the log as it is.
    Said {
        /// How bad it is.
        severity: Severity,
        /// The text.
        text: String,
    },
}

/// Why there are too many stacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CrowdProblem {
    /// There are more than 200.
    #[error("Count of running stacks is over our warning threshold, dumping stacks:")]
    Running,
    /// More than 100 wait for others.
    #[error("Count of suspended stacks is over our warning threshold, dumping stacks:")]
    Suspended,
    /// Both of these.
    #[error("Count of running and suspended stacks is over our warning threshold, dumping stacks:")]
    Both,
    /// Functions cannot be called, as others need all the memory.
    #[error("Out of stack memory, dumping stacks:")]
    Memory,
}

/// A function that was running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// What the script is on, or nothing if the function needs no object.
    pub target: Option<Target>,
    /// The class of the object, or of the function if there is no object.
    pub class: Name,
    /// The state that the function belongs to, or an empty name.
    pub state: Name,
    /// The function.
    pub function: Name,
    /// The name of the source.
    pub source: Arc<str>,
    /// The line there.
    pub line: Option<u16>,
}

/// An object that runs a function, which need not be on anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target(pub Option<Handle>);

impl Report {
    /// The whole entry as in the log of the original. `describe` names what scripts are on.
    pub fn text(&self, describe: impl Fn(Option<Handle>) -> String) -> String {
        let (severity, problem, calls) = match self {
            Self::Link(problem) => return problem.to_string(),
            Self::Bind(problem) => return problem.text(describe),
            Self::Gone(stack) => {
                return format!(
                    "error: Received a latent return for stack {stack}, but stack is no longer running - ignoring."
                );
            }
            Self::Used(stack) => return format!("warning: stack id {stack} already used - checking next one"),
            Self::Crowd(problem) => return problem.to_string(),
            Self::Stack(text) | Self::Said { text, .. } => return text.clone(),
            Self::Run { severity, problem, calls } => (severity, problem, calls),
        };
        let severity = match severity {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        let mut text = format!("{severity}: {problem}");
        if matches!(problem, Problem::Unbound(_)) {
            return text;
        }
        text += "\nstack:";
        if calls.is_empty() {
            text += "\n\t<empty stack>";
        }
        for call in calls {
            text += "\n\t";
            text += &call.text(&describe);
        }
        text
    }
}

impl Running {
    /// The line of the log for this function.
    pub(crate) fn text(&self, describe: impl Fn(Option<Handle>) -> String) -> String {
        format!("{} - \"{}\" {}", self.name(describe), self.source, self.place())
    }

    /// As [`text`](Self::text), without the name of the source.
    pub(crate) fn short_text(&self, describe: impl Fn(Option<Handle>) -> String) -> String {
        format!("{} - {}", self.name(describe), self.place())
    }

    fn name(&self, describe: impl Fn(Option<Handle>) -> String) -> String {
        let Self { target, class, state, function, .. } = self;
        let target = target.map_or_else(|| "<unknown self>".into(), |target| format!("[{}]", describe(target.0)));
        let state = if state.is_empty() { String::new() } else { format!("{state}.") };
        format!("{target}.{class}.{state}{function}()")
    }

    fn place(&self) -> String {
        self.line.map_or_else(|| "Line ?".into(), |line| format!("Line {line}"))
    }
}

/// What can go wrong while a script runs, as the original says it.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Problem {
    /// Arithmetic with something that is no number of the right kind. It has to be cast before.
    #[error("Cannot do {0}")]
    Arithmetic(&'static str),
    /// There is no result. Numbers very close to 0 count too.
    #[error("Cannot divide by zero")]
    DivisionByZero,
    /// Only text can be joined.
    #[error("Cannot concatenate non-strings")]
    JoinedNoTexts,
    /// Values of different types were compared.
    #[error("Cannot compare non-identical types")]
    ComparedTypes,
    /// These values have no order.
    #[error("{what} cannot be {} than another", if *.less { "less" } else { "greater" })]
    NoOrder {
        /// What they are.
        what: &'static str,
        /// Whether the question was if the first is less.
        less: bool,
    },
    /// There is no way from one type to the other.
    #[error("Cannot cast from {from} to {to}")]
    Cast {
        /// The type of the value.
        from: String,
        /// The type that it should have.
        to: String,
    },
    /// The type after `is` cannot be used. The answer is no.
    #[error("Type %s unknown, cannot do an is-check, returning false")]
    UnknownType(Name),

    /// A function wants to read a variable that does not exist.
    #[error("Argument variable \"{0}\" was not successfully looked up")]
    NoVariable(Name),
    /// A function wants to change a variable that does not exist.
    #[error("Attempting to manipulate variable \"{0}\" was not successfully looked up")]
    NoVariableToSet(Name),
    /// A function without an object reads the state.
    #[error("Static functions cannot retrieve object state")]
    NoStateToGet,
    /// A function without an object changes the state.
    #[error("Static functions cannot set state")]
    NoStateToSet,
    /// A function without an object changes a variable of one.
    #[error("Static functions cannot set member variables")]
    NoMemberToSet,
    /// `self` is always the same.
    #[error("Self variable is read-only, cannot assign a value to it")]
    ReceiverIsReadOnly,
    /// States have names.
    #[error("Cannot set an object to a non-string state")]
    StateIsNoText,
    /// A variable of this name cannot have nothing. It gets 0, `false` or no text.
    #[error("Assigning None to a non-object variable named \"{0}\"")]
    AssignedNone(Name),
    /// The value does not fit the variable of this name, which stays as it was.
    #[error("Mismatched types assigning to variable named \"{0}\"")]
    AssignedType(Name),
    /// The value does not fit the array of this name, which gets nothing in its place.
    #[error("Mismatched types assigning to variable named \"{0}\" - assigning None")]
    AssignedTypeAsNone(Name),

    /// Something with an array does not work.
    #[error(transparent)]
    Array(#[from] ArrayProblem),
    /// Something with a struct does not work.
    #[error(transparent)]
    Struct(#[from] StructProblem),
    /// A function cannot be called. What waits for its result gets nothing.
    #[error(transparent)]
    Call(#[from] CallProblem),
    /// A function of the game has something to say.
    #[error("{0}")]
    Native(String),
    /// The game ended a wait, but the stack does not wait for the game.
    #[error("Received a latent return for stack {0}, but stack is not waiting on a latent - ignoring.")]
    NotLatent(StackId),
    /// The game does not have a function that a script declares.
    #[error("Unbound native function \"{0}\" called")]
    Unbound(Name),
}

/// What can go wrong with an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ArrayProblem {
    /// The length is no whole number.
    #[error("Array size must be an integer")]
    SizeType,
    /// The length is negative.
    #[error("Array size of {0} must be greater then or equal to 0")]
    TooSmall(i32),
    /// Scripts cannot make arrays as long as this.
    #[error("Array size of {0} is too large, must be {most} or smaller", most = ArrayProblem::MOST)]
    TooLarge(i32),
    /// The variable for a new array is none for arrays.
    #[error("Cannot create an array into a non-array variable")]
    CreatedElsewhere,
    /// Only arrays have a length.
    #[error("Cannot get the length of of a non-array variable")]
    NoLength,
    /// The index is no whole number.
    #[error("Array element index must be an integer")]
    IndexType,
    /// An item is read from something else.
    #[error("Variable isn't an array and cannot be indexed")]
    NotIndexed,
    /// An item of something else is changed.
    #[error("Cannot access an element of a non-array variable")]
    NoItems,
    /// There is no array.
    #[error("Cannot access an element of a None array")]
    NoneIndexed,
    /// There is no item with this index.
    #[error("Array index {index} is out of range (0-{last})")]
    OutOfRange {
        /// The index.
        index: i32,
        /// The last one that there is, or 0.
        last: usize,
    },
    /// The index to start at is no whole number.
    #[error("Array start index must be an integer")]
    StartType,
    /// Only arrays can be searched.
    #[error("Variable isn't an array and cannot be searched")]
    NotSearched,
    /// No item can be equal to this.
    #[error("Type of element to find doesn't match array element type")]
    SearchedType,
    /// The search starts outside of the array.
    #[error("Array start index {start} is out of range ({first}-{last})")]
    StartOutOfRange {
        /// Where it starts.
        start: i32,
        /// The lowest index that means something.
        first: i32,
        /// The last index.
        last: usize,
    },
    /// The number of items to add is no whole number.
    #[error("Array add count must be an integer")]
    AddType,
    /// Only arrays can get more items.
    #[error("Variable isn't an array and cannot be added to")]
    NotAdded,
    /// At least one item has to be added.
    #[error("Cannot add values to an array with a negative or zero count")]
    AddedNone,
    /// The array would become too long.
    #[error(
        "Array has {length} elements out of a maximum of {} and cannot be expanded to add {count} more items",
        ArrayProblem::MOST
    )]
    Full {
        /// How many items it has.
        length: usize,
        /// How many it should get.
        count: usize,
    },
    /// There is no array to add to.
    #[error("Cannot add elements to a None array")]
    NoneAdded,
    /// The place for a new item is no whole number.
    #[error("Array insert position must be an integer")]
    InsertType,
    /// Only arrays can get an item in between.
    #[error("Variable isn't an array and cannot be inserted into")]
    NotInserted,
    /// The place for a new item is negative.
    #[error("Cannot insert a value into an array with a negative index")]
    InsertedBefore,
    /// The array has as many items as it can.
    #[error("Array is full with {0} elements and cannot be expanded to add more items")]
    InsertedFull(usize),
    /// The place for a new item is behind the end.
    #[error("Cannot insert new item into index {index}, as it is out of range (0-{last})")]
    InsertedBehind {
        /// The place.
        index: usize,
        /// The last index that there is, or 0.
        last: usize,
    },
    /// There is no array for the new item.
    #[error("Cannot insert elements into a None array")]
    NoneInserted,
    /// The first item to remove is no whole number.
    #[error("Array remove position must be an integer")]
    RemoveType,
    /// The number of items to remove is no whole number.
    #[error("Array remove count must be an integer")]
    RemoveCountType,
    /// Only arrays can lose items.
    #[error("Variable isn't an array and cannot be removed from")]
    NotRemoved,
    /// The first item to remove has a negative index.
    #[error("Cannot remove values from an array with a negative index")]
    RemovedBefore,
    /// At least one item has to be removed.
    #[error("Cannot remove values from an array with a negative or zero count")]
    RemovedNone,
    /// The first item to remove is behind the end.
    #[error("Cannot remove item from index {index}, as it is out of range (0-{last})")]
    RemovedBehind {
        /// Its index.
        index: usize,
        /// The last index that there is, or 0.
        last: usize,
    },
    /// There is no array to remove from.
    #[error("Cannot remove elements from a None array")]
    NoneRemoved,
    /// Only arrays can lose all items.
    #[error("Variable isn't an array and cannot cleared")]
    NotCleared,
    /// There is no array to clear.
    #[error("Cannot clear a None array")]
    NoneCleared,
}

impl ArrayProblem {
    /// How many items scripts can give an array. The game can give it more.
    pub(crate) const MOST: usize = 128;
}

/// What can go wrong with a struct.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StructProblem {
    /// The variable for a new struct is none for structs.
    #[error("Cannot create a struct into a non-struct variable")]
    CreatedElsewhere,
    /// Something else has no members to read.
    #[error("Variable isn't a struct and therefore has no member variables")]
    NoMembers,
    /// Something else has no members to change.
    #[error("Cannot access a member variable of a non-struct variable")]
    NoMembersToSet,
    /// There is no member with this name.
    #[error("Struct type {structure} does not contain a variable named {member}")]
    NoMember {
        /// The type of the struct.
        structure: Name,
        /// The name.
        member: Name,
    },
    /// There is no struct.
    #[error("Cannot access a variable of a None struct")]
    None,
    /// The name of the member to search for is no text.
    #[error("Struct variable name must be a string")]
    MemberType,
    /// Items without members cannot be searched for one.
    #[error("Variable isn't an array of structs and cannot be searched")]
    NotSearched,
    /// The items have no member with this name.
    #[error("Struct does not have a variable with the name {0} and so it cannot be searched for")]
    NoSearchedMember(Arc<str>),
    /// No member can be equal to this.
    #[error("Type of variable to find doesn't match struct variable type")]
    SearchedType,
}

/// Why a function cannot be called.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CallProblem {
    /// What to call, or with what, is not known.
    #[error("Unable to obtain function call information - returning None")]
    Unknown,
    /// Functions call each other without end.
    #[error("Stack too deep (infinite recursion likely) - aborting call and returning None")]
    TooDeep,
    /// The class of the object is broken.
    #[error("{class}.{function}() being called on an invalid object, aborting function call")]
    BrokenObject {
        /// The class.
        class: Name,
        /// The function.
        function: Name,
    },
    /// There is no object.
    #[error("Cannot call {0}() on a None object, aborting function call")]
    NoObject(Name),
    /// The class of the object has no such function.
    #[error("Method {function} not found on {class}. Aborting call and returning None")]
    NoMethod {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// The class has no such function that needs no object.
    #[error("Static function {function} not found on object {class}. Aborting call and returning None")]
    NoGlobal {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// The class of the object has no such property.
    #[error("Property {property} not found on {class}. Aborting call and returning None")]
    NoProperty {
        /// The property.
        property: Name,
        /// The class.
        class: Name,
    },
    /// The property can only be read, or only be changed.
    #[error("Property {access} for property {property} not found on {class}. Aborting call and returning None")]
    NoAccess {
        /// What is missing: `getter` or `setter`.
        access: &'static str,
        /// The property.
        property: Name,
        /// The class.
        class: Name,
    },
    /// Arguments do not fit. Some of these only warn.
    #[error("{0}")]
    Arguments(String),
}

impl Comparison {
    /// Whether it asks if the first is less, and not greater.
    pub(crate) fn asks_for_less(self) -> bool {
        matches!(self, Self::Less | Self::LessOrEqual)
    }
}
