//! What can be wrong with classes.

use f4_core::name::Name;

use super::{BindProblem, LinkWarning};

/// Something that is wrong with a compiled script, as the original says it.
///
/// The class cannot be used then, but for [`NoVariable`](Self::NoVariable), [`Odd`](Self::Odd) and
/// [`Native`](Self::Native).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LinkProblem {
    /// Something does not fit that is only there for people.
    #[error(transparent)]
    Odd(#[from] LinkWarning),
    /// A function of the game and the script do not fit each other.
    #[error(transparent)]
    Native(#[from] BindProblem),
    /// There is no script for a class.
    #[error("Cannot open store for class \"{0}\", missing file?")]
    Missing(Name),
    /// The file of a class is no compiled script.
    #[error("{class}: {reason}")]
    Broken {
        /// The class.
        class: Name,
        /// What is wrong with the file, as the original says it.
        reason: String,
    },
    /// The file of a class does not have it.
    #[error("Unable to find object \"{0}\"")]
    WrongFile(Name),
    /// A class has two things of the same kind and name.
    #[error("Duplicate {what} \"{name}\" in object \"{class}\"")]
    Duplicate {
        /// What there are two of.
        what: &'static str,
        /// What they are called.
        name: Name,
        /// Their class.
        class: Name,
    },
    /// A struct has two members of the same name.
    #[error("Duplicate variable \"{member}\" in struct \"{name}\" in object \"{class}\"")]
    DuplicateMember {
        /// What both are called.
        member: Name,
        /// The struct.
        name: Name,
        /// Its class.
        class: Name,
    },
    /// A state has two functions of the same name.
    #[error("Duplicate function \"{function}\" in state \"{state}\"")]
    DuplicateFunction {
        /// What both are called.
        function: Name,
        /// The state.
        state: Name,
    },
    /// A variable begins with the value of another one.
    #[error("Variable \"{name}\" in object \"{class}\" cannot have a non-constant initial value")]
    StartIsVariable {
        /// The variable.
        name: Name,
        /// Its class.
        class: Name,
    },
    /// A member of a struct begins with the value of a variable.
    #[error(
        "Variable \"{member}\" in struct \"{name}\" in object \"{class}\" cannot have a non-constant initial value"
    )]
    MemberStartIsVariable {
        /// The member.
        member: Name,
        /// The struct.
        name: Name,
        /// Its class.
        class: Name,
    },
    /// A function that needs no object is in a state.
    #[error("Static functions may only exist in the empty state")]
    GlobalInState,
    /// The functions without a state are missing.
    #[error("Object \"{0}\" must have at least the empty state")]
    NoEmptyState(Name),
    /// Two functions of a class that need no object have the same name.
    #[error("Duplicate static function \"{0}\"")]
    DuplicateGlobal(Name),
    /// A class has the functions without a state twice.
    #[error("Duplicate empty state in object \"{0}\"")]
    DuplicateEmptyState(Name),
    /// A function of the game has variables.
    #[error("Native function\"{0}\" cannot have locals")]
    NativeLocals(Name),
    /// A function of the game has code.
    #[error("Native function \"{0}\" cannot have code")]
    NativeCode(Name),
    /// A function takes or gives something else in another state.
    #[error("Function \"{function}\" in {state} does not match signature in {other}")]
    StatesDiffer {
        /// The function.
        function: Name,
        /// The state with the second one.
        state: String,
        /// The state with the first one.
        other: String,
    },
    /// A class extends itself.
    #[error(
        "Error: Class \"{parent}\" found more then once in objects derived from \"{class}\" - circular inheritance \
         isn't allowed."
    )]
    Circle {
        /// The class that comes again.
        parent: Name,
        /// The class that extends it.
        class: Name,
    },
    /// The parent of a class cannot be used.
    #[error("Error: Unable to link \"{parent}\" - the parent of \"{class}\".")]
    BrokenParent {
        /// The parent.
        parent: Name,
        /// The class.
        class: Name,
    },
    /// The type of a variable cannot be used.
    #[error("Error: Unable to link type of variable {0}")]
    VariableType(Variable),
    /// A variable begins with a value of another type.
    #[error("Error: Initial value for variable {0} does not match variable's type")]
    StartType(Variable),
    /// A class whose variables never change has one that does.
    #[error(
        "Error: Variable \"{name}\" on object \"{class}\" is not const. Const objects may not have non-const variables."
    )]
    NotConst {
        /// The variable.
        name: Name,
        /// Its class.
        class: Name,
    },
    /// A class whose variables never change has states.
    #[error("Error: State \"{state}\" cannot be defined in unlinked class \"{class}\" because the class is const.")]
    StateOfConst {
        /// The state.
        state: Name,
        /// Its class.
        class: Name,
    },
    /// The type of a property cannot be used.
    #[error("Error: Unable to link type of property \"{property}\" on object \"{class}\"")]
    PropertyType {
        /// The property.
        property: Name,
        /// Its class.
        class: Name,
    },
    /// A property has another type than its variable.
    #[error(
        "Error: Auto Property \"{property}\" on object \"{class}\" uses variable \"{variable}\" whose type does not \
         match the property."
    )]
    PropertyVariableType {
        /// The property.
        property: Name,
        /// Its class.
        class: Name,
        /// The variable.
        variable: Name,
    },
    /// The variable of a property is missing.
    #[error(
        "Error: Auto Property \"{property}\" on object \"{class}\" uses variable \"{variable}\" which does not exist."
    )]
    NoPropertyVariable {
        /// The property.
        property: Name,
        /// Its class.
        class: Name,
        /// The variable.
        variable: Name,
    },
    /// The function that reads or changes a property takes or gives something else.
    #[error(
        "Error: Property {access} function for property \"{property}\" in object \"{class}\" does not have the correct \
         form."
    )]
    PropertyFunction {
        /// What it does: `get` or `set`.
        access: &'static str,
        /// The property.
        property: Name,
        /// Its class.
        class: Name,
    },
    /// A type in the signature or the variables of a global function cannot be used.
    #[error("Error: Unable to link types associated with static function \"{function}\" on object \"{class}\".")]
    GlobalTypes {
        /// The function.
        function: Name,
        /// Its class.
        class: Name,
    },
    /// A type in the signature or the variables of a function cannot be used.
    #[error(
        "Error: Unable to link types associated with function \"{function}\" in state \"{state}\" on object \
         \"{class}\"."
    )]
    FunctionTypes {
        /// The function.
        function: Name,
        /// Its state.
        state: Name,
        /// Its class.
        class: Name,
    },
    /// The game does what should read or change a property.
    #[error("error: {class}.{function}() is flagged as a non-normal function. Native functions must be normal.")]
    NativeProperty {
        /// The class of the property.
        class: Name,
        /// The property.
        function: Name,
    },
    /// A function uses a variable that does not exist. It still runs, up to there.
    #[error("error: Failed to find variable {variable} used in {class}.{function}()")]
    NoVariable {
        /// The variable.
        variable: Name,
        /// The class of the function.
        class: Name,
        /// The function.
        function: Name,
    },
    /// A function takes or gives something else than that of a parent.
    #[error(
        "Error: Overridden function \"{function}\" in object \"{class}\" does not have the same signature as in parent \
         object \"{parent}\"."
    )]
    ParentDiffers {
        /// The function.
        function: Name,
        /// Its class.
        class: Name,
        /// The class that this one extends.
        parent: Name,
    },
    /// A function in a state is not there without the state, or takes or gives something else.
    #[error(
        "Error: State function \"{function}\" in state \"{state}\" in object \"{class}\" is either missing or mismatched \
         from the empty state."
    )]
    OnlyInState {
        /// The function.
        function: Name,
        /// Its state.
        state: Name,
        /// Its class.
        class: Name,
    },
}

/// A variable of a class or a struct, as messages name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Variable {
    /// One of a class.
    #[error("\"{0}\" on object \"{1}\"")]
    Class(Name, Name),
    /// One of a struct.
    #[error("\"{0}\" on struct \"{1}\"")]
    Struct(Name, Name),
}
