//! What can be wrong with the scripts that forms have.

use f4_core::name::Name;

use crate::{Handle, native::Severity};

/// Why a script, or a property of one, is not as a form says it.
#[derive(Clone, Debug, PartialEq)]
pub enum BindProblem {
    /// Scripts of this class cannot be on such a thing.
    WrongKind {
        /// The class.
        class: Name,
        /// The thing.
        target: Handle,
    },
    /// The form has a value for a property that the script does not have.
    NoProperty {
        /// The property.
        property: Name,
        /// The class of the script.
        class: Name,
        /// What the script is on.
        target: Option<Handle>,
    },
    /// The value cannot be used.
    Value {
        /// Where it is.
        place: Place,
        /// The property.
        property: Name,
        /// The class of the script.
        class: Name,
        /// What the script is on.
        target: Option<Handle>,
        /// What is wrong with it.
        refusal: Refusal,
    },
    /// The property cannot be set.
    Skipped {
        /// The property.
        property: Name,
        /// The class of the script.
        class: Name,
        /// Why not.
        skip: Skip,
    },
}

/// Which value of a property is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The property itself.
    Property,
    /// An item of its array.
    Item,
    /// A member of its struct.
    Member,
}

/// What is wrong with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It is of another type.
    Type,
    /// The object does not have such a script, and cannot get one.
    Object(Handle),
    /// The script for the object cannot be used.
    BrokenObject(Name),
    /// The type of the struct cannot be used.
    Struct(Name),
    /// The struct does not have this member. All others are used.
    NoMember {
        /// The name of the member.
        member: Name,
        /// The type of the struct.
        structure: Name,
    },
}

/// Why a property keeps what it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// It can only be read.
    ReadOnly,
    /// Its class or one that it extends cannot be used.
    BrokenObject,
}

impl BindProblem {
    /// How bad it is.
    pub fn severity(&self) -> Severity {
        match self {
            Self::NoProperty { .. }
            | Self::Value { refusal: Refusal::NoMember { .. }, .. }
            | Self::Skipped { skip: Skip::ReadOnly, .. } => Severity::Warning,
            Self::WrongKind { .. } | Self::Value { .. } | Self::Skipped { skip: Skip::BrokenObject, .. } => {
                Severity::Error
            }
        }
    }

    /// What the log of the original says. `describe` names things.
    pub(crate) fn text(&self, describe: impl Fn(Option<Handle>) -> String) -> String {
        match *self {
            Self::WrongKind { class, target } => {
                let target = describe(Some(target));
                format!("error: Unable to bind script {class} to {target} because their base types do not match")
            }
            Self::NoProperty { property, class, target } => {
                let target = describe(target);
                format!(
                    "warning: Property {property} on script {class} attached to {target} cannot be initialized because \
                     the script no longer contains that property"
                )
            }
            Self::Value { place, property, class, target, refusal } => {
                let place = match place {
                    Place::Property => "Property",
                    Place::Item => "Element of array in property",
                    Place::Member => "Struct variable of property",
                };
                // The original says twice that the last one is a warning.
                let start = format!("{place} {property} on script {class} attached to {}", describe(target));
                match refusal {
                    Refusal::Type => {
                        format!("error: {start} cannot be initialized because the value is the incorrect type")
                    }
                    Refusal::Object(object) => {
                        let object = describe(Some(object));
                        format!("error: {start} cannot be bound because {object} is not the right type")
                    }
                    Refusal::BrokenObject(class) => {
                        format!("error: {start} cannot be bound because an object of type {class} could not be created")
                    }
                    Refusal::Struct(name) => {
                        format!("error: {start} cannot be bound because a struct of type {name} could not be created")
                    }
                    Refusal::NoMember { member, structure } => format!(
                        "warning: warning: {start} has a value for variable {member} on struct {structure}, but the \
                         struct no longer contains that variable. Skipping."
                    ),
                }
            }
            Self::Skipped { property, class, skip: Skip::ReadOnly } => {
                format!("Property {property} on object {class} is read-only, property skipped.")
            }
            Self::Skipped { property, class, skip: Skip::BrokenObject } => format!(
                "error: Cannot set property {property} on object {class} because the object is flagged as invalid, \
                 property skipped."
            ),
        }
    }
}
