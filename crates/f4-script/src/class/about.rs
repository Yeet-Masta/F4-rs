//! Questions about classes, by name. Names that a class does not have give nothing.

use f4_core::name::Name;
use f4_formats::script::Script;

use super::{Body, Class, Classes, Field, Function, Operand, Progress, Property, Struct, Type};
use crate::{Value, ValueType};

/// What a script says about something with words behind its name, such as `Conditional` or `Hidden`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags(Box<[Name]>);

impl Flags {
    /// The flags whose bits are set. The script names the bits.
    pub(super) fn of(bits: u32, script: &Script) -> Self {
        let is_set = |bit: u8| bits.checked_shr(bit.into()).is_some_and(|bits| bits & 1 == 1);
        Self(script.user_flags.iter().filter(|flag| is_set(flag.bit)).map(|flag| flag.name).collect())
    }

    /// Whether this flag is among them.
    pub fn has(&self, flag: Name) -> bool {
        self.0.contains(&flag)
    }
}

/// A class that can be used.
#[derive(Clone, Copy, Debug)]
pub struct About<'a> {
    classes: &'a Classes,
    class: &'a Class,
}

/// A variable of a class, or a member of a struct.
#[derive(Clone, Debug, PartialEq)]
pub struct AboutVariable<'a> {
    /// The type.
    pub kind: ValueType,
    /// Whether it never changes.
    pub is_const: bool,
    /// What its script says that it begins with. [`Value::None`] if the script says nothing.
    pub start: Value,
    /// What its script says about it.
    pub flags: &'a Flags,
}

/// A property of a class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutProperty<'a> {
    /// The type.
    pub kind: ValueType,
    /// Whether others may read it.
    pub can_read: bool,
    /// Whether others may change it.
    pub can_write: bool,
    /// What its script says about it.
    pub flags: &'a Flags,
}

/// A function of a class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutFunction<'a> {
    /// The type of the result.
    pub returns: ValueType,
    /// Names and types of what it takes.
    pub parameters: Vec<(Name, ValueType)>,
    /// Whether the game does it, and not the script.
    pub is_native: bool,
    /// What its script says about it.
    pub flags: &'a Flags,
}

/// A struct that can be used.
#[derive(Clone, Copy, Debug)]
pub struct AboutStruct<'a> {
    classes: &'a Classes,
    structure: &'a Struct,
}

impl Classes {
    /// A class that is linked and can be used.
    pub fn about(&self, name: Name) -> Option<About<'_>> {
        let id = self.find(name).filter(|&id| self.is_linked(id))?;
        Some(About { classes: self, class: self.class(id) })
    }

    /// A struct that is linked and can be used, by its name as `Class#Struct`.
    pub fn about_struct(&self, name: Name) -> Option<AboutStruct<'_>> {
        let id = self.find_struct(name).filter(|&id| self.is_struct_linked(id))?;
        Some(AboutStruct { classes: self, structure: self.structure(id) })
    }

    /// What functions of the game call a type.
    pub fn value_type(&self, kind: Type) -> ValueType {
        match kind {
            Type::None => ValueType::None,
            Type::Object(class) => ValueType::Object(self.class(class).name),
            Type::Text => ValueType::Text,
            Type::Integer => ValueType::Integer,
            Type::Number => ValueType::Number,
            Type::Bool => ValueType::Bool,
            Type::Any => ValueType::Any,
            Type::Struct(id) => ValueType::Struct(self.structure(id).name),
            Type::Array(element) => ValueType::List(Box::new(self.value_type(element.into()))),
        }
    }

    fn about_variable<'a>(&self, field: &'a Field) -> AboutVariable<'a> {
        let start = match &field.start {
            Some(Operand::Text(text)) => Value::Text(text.clone()),
            Some(Operand::Integer(number)) => Value::Integer(*number),
            Some(Operand::Number(number)) => Value::Number(*number),
            Some(Operand::Bool(yes)) => Value::Bool(*yes),
            Some(Operand::None | Operand::Variable(_)) | None => Value::None,
        };
        AboutVariable { kind: self.value_type(field.kind), is_const: field.is_const, start, flags: &field.flags }
    }
}

impl<'a> About<'a> {
    /// What it is called.
    pub fn name(&self) -> Name {
        self.class.name
    }

    /// What its script says about it.
    pub fn flags(&self) -> &'a Flags {
        &self.class.flags
    }

    /// The class itself and all that it extends.
    pub(super) fn family(&self) -> impl Iterator<Item = &'a Class> {
        let classes = self.classes;
        let parent = move |class: &&'a Class| class.parent.map(|id| classes.class(id));
        std::iter::successors(Some(self.class), parent)
    }

    /// The names of all variables, those of parents first. A parent that cannot be used has none, and neither have its
    /// own.
    pub fn variable_names(&self) -> Vec<Name> {
        let mut family: Vec<_> = self.family().take_while(|class| class.progress == Progress::Linked).collect();
        family.reverse();
        family.into_iter().flat_map(|class| &class.variables).map(|variable| variable.name).collect()
    }

    /// A variable of the class itself.
    pub fn variable(&self, name: Name) -> Option<AboutVariable<'a>> {
        let field = self.class.variables.iter().find(|variable| variable.name == name)?;
        Some(self.classes.about_variable(field))
    }

    /// A property of the class itself.
    pub fn property(&self, name: Name) -> Option<AboutProperty<'a>> {
        let &Property { kind, can_read, can_write, ref flags, .. } = self.class.properties.get(&name)?;
        Some(AboutProperty { kind: self.classes.value_type(kind), can_read, can_write, flags })
    }

    /// Whether the class itself has functions in a state. All have the one with an empty name.
    pub fn has_state(&self, state: Name) -> bool {
        state.is_empty() || self.class.states.contains_key(&state)
    }

    /// A function that the class itself has in a state, or in none if that name is empty.
    pub fn method(&self, state: Name, name: Name) -> Option<AboutFunction<'a>> {
        Some(self.about_function(self.class.states.get(&state)?.get(&name)?))
    }

    /// A function of the class itself that needs no object.
    pub fn global(&self, name: Name) -> Option<AboutFunction<'a>> {
        Some(self.about_function(self.class.globals.get(&name)?))
    }

    fn about_function(&self, function: &'a Function) -> AboutFunction<'a> {
        let parameters = function.parameters.iter();
        AboutFunction {
            returns: self.classes.value_type(function.returns),
            parameters: parameters.map(|&(name, kind)| (name, self.classes.value_type(kind))).collect(),
            is_native: matches!(function.body, Body::Native),
            flags: &function.flags,
        }
    }
}

impl<'a> AboutStruct<'a> {
    /// The names of its members, in the order of its source if that is known.
    pub fn member_names(&self) -> Vec<Name> {
        self.structure.members.iter().map(|member| member.name).collect()
    }

    /// A member.
    pub fn member(&self, name: Name) -> Option<AboutVariable<'a>> {
        let field = self.structure.members.iter().find(|member| member.name == name)?;
        Some(self.classes.about_variable(field))
    }
}
