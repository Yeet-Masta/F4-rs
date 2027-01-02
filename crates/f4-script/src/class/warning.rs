//! What is odd about classes that can be used all the same.

use f4_core::name::Name;

/// Something in a compiled script that does not fit the rest, as the original says it. The class can be used.
///
/// All of them are about what a script says for people: how the editor shows its properties, and the order of its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LinkWarning {
    /// A property is in a group for the second time, and only the first one counts.
    #[error(
        "Warning: Property \"{property}\" in group info \"{group}\" appears in a different group for object \
         \"{class}\". Ignoring second appearance"
    )]
    PropertyAgain {
        /// The property.
        property: Name,
        /// The second group.
        group: Name,
        /// Their class.
        class: Name,
    },
    /// A class has two groups of the same name, and only the first one counts.
    #[error(
        "Warning: Property group \"{group}\" appears more then once in object \"{class}\". Ignoring second appearance"
    )]
    GroupAgain {
        /// What both are called.
        group: Name,
        /// Their class.
        class: Name,
    },
    /// A member is in the order of its struct for the second time.
    #[error(
        "Warning: Var \"{member}\" in struct order info \"{name}\" for object \"{class}\" appears more then once. \
         Ignoring second appearance"
    )]
    MemberAgain {
        /// The member.
        member: Name,
        /// The struct.
        name: Name,
        /// Its class.
        class: Name,
    },
    /// A struct has two orders, and only the first one counts.
    #[error(
        "Warning: Struct order info \"{name}\" appears more then once in object \"{class}\". Ignoring second appearance"
    )]
    OrderAgain {
        /// The struct.
        name: Name,
        /// Its class.
        class: Name,
    },
    /// The order of a struct has a member that the struct does not have. `name` is `Class#Struct`.
    #[error("Order information contains var \"{member}\" but struct \"{name}\" does not")]
    NoMember {
        /// The member.
        member: Name,
        /// The struct.
        name: Name,
    },
    /// A group has no properties, and is left out.
    #[error("Warning: Property group \"{group}\" in object \"{class}\" is empty.")]
    EmptyGroup {
        /// The group.
        group: Name,
        /// Its class.
        class: Name,
    },
    /// A group has a property that its class does not have.
    #[error("Warning: Property \"{property}\" in group \"{group}\" does not exist in object \"{class}\".")]
    NoProperty {
        /// The property.
        property: Name,
        /// The group.
        group: Name,
        /// Its class.
        class: Name,
    },
    /// A class has groups, but this property is in none.
    #[error("Warning: Property \"{property}\" in object \"{class}\" is missing from the property group info.")]
    NoGroup {
        /// The property.
        property: Name,
        /// Its class.
        class: Name,
    },
}
