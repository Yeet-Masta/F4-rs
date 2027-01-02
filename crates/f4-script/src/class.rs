//! Classes of scripts, linked to each other so that they can run, and what is known about them.
//!
//! The machine gets the compiled script of a class, and then those of all classes that it names. What is wrong with them is
//! a [`LinkProblem`]. [`About`] answers questions about a class that can be used.

mod about;
mod code;
mod file;
mod layout;
mod link;
mod natives;
mod problem;
#[cfg(test)]
mod tests;
mod warning;

use std::{collections::HashMap, sync::Arc};

use f4_core::name::Name;
use f4_formats::script::FunctionKind;

pub(crate) use self::code::{Arithmetic, ArrayStep, Calculation, Callee, Comparison, Operand, Place, Search, Step};
pub(crate) use self::link::LooseFunction;
use self::natives::Signature;
pub use self::{
    about::{About, AboutFunction, AboutProperty, AboutStruct, AboutVariable, Flags},
    file::{FileProblem, read_script},
    layout::{Group, Parents},
    natives::BindProblem,
    problem::LinkProblem,
    warning::LinkWarning,
};

/// The class that all others extend.
pub(crate) const BASE: &str = "ScriptObject";

/// A class of scripts in [`Classes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClassId(usize);

/// A type of struct in [`Classes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StructId(usize);

/// The type of a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Type {
    /// That of `None` in a script, and what functions without a result return.
    None,
    /// A script of this class, or of one that extends it.
    Object(ClassId),
    /// Text.
    Text,
    /// A whole number.
    Integer,
    /// Any number.
    Number,
    /// Yes or no.
    Bool,
    /// Whatever it is given, which scripts call `Var`.
    Any,
    /// A struct.
    Struct(StructId),
    /// An array of this. There are no arrays of arrays.
    Array(Element),
}

/// The type of what an array has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    /// See [`Type::Object`].
    Object(ClassId),
    /// See [`Type::Text`].
    Text,
    /// See [`Type::Integer`].
    Integer,
    /// See [`Type::Number`].
    Number,
    /// See [`Type::Bool`].
    Bool,
    /// See [`Type::Any`].
    Any,
    /// See [`Type::Struct`].
    Struct(StructId),
}

impl From<Element> for Type {
    fn from(element: Element) -> Self {
        match element {
            Element::Object(class) => Self::Object(class),
            Element::Text => Self::Text,
            Element::Integer => Self::Integer,
            Element::Number => Self::Number,
            Element::Bool => Self::Bool,
            Element::Any => Self::Any,
            Element::Struct(id) => Self::Struct(id),
        }
    }
}

impl Type {
    /// Whether a variable of this type can have nothing in it.
    pub(crate) fn can_be_none(self) -> bool {
        match self {
            Self::None | Self::Object(_) | Self::Struct(_) | Self::Array(_) => true,
            Self::Text | Self::Integer | Self::Number | Self::Bool | Self::Any => false,
        }
    }
}

/// How far a class or a struct is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Progress {
    /// Something named it.
    #[default]
    Named,
    /// It is in the middle of it.
    Linking,
    /// It cannot be used.
    Broken,
    /// It can be used.
    Linked,
}

/// A class.
#[derive(Debug)]
pub(crate) struct Class {
    pub name: Name,
    progress: Progress,
    pub parent: Option<ClassId>,
    /// Whether its variables never change.
    pub is_const: bool,
    /// The state in which objects begin, or an empty name.
    start_state: Name,
    /// How many variables its parents have. They come first in an object.
    inherited: usize,
    /// Its own variables.
    variables: Vec<Field>,
    properties: HashMap<Name, Property>,
    /// The functions that do not need an object.
    globals: HashMap<Name, Arc<Function>>,
    /// The functions of objects. Those that belong to no state are in the one with an empty name.
    states: HashMap<Name, HashMap<Name, Arc<Function>>>,
    flags: Flags,
    /// Its own groups of properties, if its script has some.
    groups: Vec<Group>,
    /// The functions that the game has for it, until it is linked.
    natives: Vec<Signature>,
}

/// A type of struct.
#[derive(Debug)]
pub(crate) struct Struct {
    /// Its class and its own name, as `Class#Struct`.
    pub name: Name,
    progress: Progress,
    pub members: Vec<Field>,
}

/// A variable of a class, or a member of a struct.
#[derive(Debug)]
pub(crate) struct Field {
    pub name: Name,
    pub kind: Type,
    pub is_const: bool,
    /// What it begins with, if that is not what all variables of its type begin with.
    pub start: Option<Operand>,
    pub flags: Flags,
}

/// A value of a class that others can use.
#[derive(Debug)]
pub(crate) struct Property {
    pub kind: Type,
    /// The place of its variable in an object, if it has one.
    pub variable: Option<usize>,
    pub can_read: bool,
    pub can_write: bool,
    pub get: Option<Arc<Function>>,
    pub set: Option<Arc<Function>>,
    pub flags: Flags,
}

/// A function.
#[derive(Debug)]
pub(crate) struct Function {
    pub name: Name,
    /// The class that has it in its script.
    pub class: ClassId,
    pub state: Name,
    /// What it is for. Those of a property have its name.
    pub kind: FunctionKind,
    pub returns: Type,
    pub is_global: bool,
    pub parameters: Vec<(Name, Type)>,
    pub flags: Flags,
    pub body: Body,
}

/// What a function does.
#[derive(Debug)]
pub(crate) enum Body {
    /// What its script says.
    Script(Code),
    /// The game does it.
    Native,
    /// Gives the variable of an object that has this place.
    Get(usize),
    /// Changes the variable of an object that has this place.
    Set(usize),
}

/// A function in a script.
#[derive(Debug)]
pub(crate) struct Code {
    /// Its variables without the parameters, which come first in a [frame](crate::machine).
    pub locals: Vec<(Name, Type)>,
    pub steps: Vec<Step>,
    /// The line in the source for each step, if it is known.
    pub lines: Vec<u16>,
    /// The name of the source.
    pub source: Arc<str>,
}

impl Function {
    /// The name of one of its variables, parameters first.
    pub fn variable_name(&self, index: usize) -> Option<Name> {
        self.parameters.iter().chain(self.locals()).nth(index).map(|&(name, _)| name)
    }

    /// The variables that are no parameters. Only functions in scripts have some.
    pub fn locals(&self) -> &[(Name, Type)] {
        if let Body::Script(code) = &self.body { &code.locals } else { &[] }
    }

    /// Whether others that call the one can call the other.
    fn has_signature_of(&self, other: &Self) -> bool {
        let types = |function: &Self| function.parameters.iter().map(|&(_, kind)| kind).collect::<Vec<_>>();
        self.returns == other.returns && self.is_global == other.is_global && types(self) == types(other)
    }
}

/// All classes that were needed so far, and their structs.
#[derive(Debug, Default)]
pub(crate) struct Classes {
    classes: Vec<Class>,
    class_ids: HashMap<Name, ClassId>,
    structs: Vec<Struct>,
    struct_ids: HashMap<Name, StructId>,
}

impl Classes {
    /// The class.
    pub fn class(&self, id: ClassId) -> &Class {
        // Only `name_class` makes these numbers, and no class ever goes away.
        &self.classes[id.0]
    }

    /// The type of struct.
    pub fn structure(&self, id: StructId) -> &Struct {
        // As for classes.
        &self.structs[id.0]
    }

    /// Whether a class can be used.
    pub fn is_linked(&self, id: ClassId) -> bool {
        self.class(id).progress == Progress::Linked
    }

    /// Whether linking a class is done, for good or bad.
    pub fn is_settled(&self, id: ClassId) -> bool {
        matches!(self.class(id).progress, Progress::Linked | Progress::Broken)
    }

    /// Whether a type of struct can be used.
    pub fn is_struct_linked(&self, id: StructId) -> bool {
        self.structure(id).progress == Progress::Linked
    }

    /// The class with this name, if something named it before.
    pub fn find(&self, name: Name) -> Option<ClassId> {
        self.class_ids.get(&name).copied()
    }

    /// The type of struct with this name, as `Class#Struct`, if something named it before.
    pub fn find_struct(&self, name: Name) -> Option<StructId> {
        self.struct_ids.get(&name).copied()
    }

    /// A class and all that it extends, itself first.
    pub fn family(&self, id: ClassId) -> impl Iterator<Item = (ClassId, &Class)> {
        std::iter::successors(Some(id), |&id| self.class(id).parent).map(|id| (id, self.class(id)))
    }

    /// Whether a class is `other` or extends it.
    pub fn extends(&self, id: ClassId, other: ClassId) -> bool {
        self.family(id).any(|(id, _)| id == other)
    }

    /// The function that an object of a class runs in a state. What the state has goes before what belongs to none, also
    /// if only a parent has the state.
    pub fn method(&self, id: ClassId, state: Name, name: Name) -> Option<(ClassId, &Arc<Function>)> {
        let find = |state| {
            let mut linked = self.family(id).filter(|(_, class)| class.progress == Progress::Linked);
            linked.find_map(|(id, class)| Some((id, class.states.get(&state)?.get(&name)?)))
        };
        find(state).or_else(|| find(Name::new("")))
    }

    /// The function that a class itself has for objects in no state.
    pub fn own_method(&self, id: ClassId, name: Name) -> Option<&Arc<Function>> {
        let class = self.class(id);
        if class.progress != Progress::Linked {
            return None;
        }
        class.states.get(&Name::new(""))?.get(&name)
    }

    /// A function of a class that needs no object. Those of its parents do not count.
    pub fn global(&self, id: ClassId, name: Name) -> Option<&Arc<Function>> {
        self.class(id).globals.get(&name)
    }

    /// A property of a class or of one that it extends, with the class that has it.
    pub fn property(&self, id: ClassId, name: Name) -> Option<(ClassId, &Property)> {
        let mut linked = self.family(id).filter(|(_, class)| class.progress == Progress::Linked);
        linked.find_map(|(id, class)| Some((id, class.properties.get(&name)?)))
    }

    /// All variables of an object of a class, in their order there.
    pub fn variables(&self, id: ClassId) -> Vec<&Field> {
        let mut family: Vec<_> = self.family(id).map(|(_, class)| &class.variables).collect();
        family.reverse();
        family.into_iter().flatten().collect()
    }

    /// The place of a variable in objects of a class. One of the class itself hides that of a parent.
    pub fn variable(&self, id: ClassId, name: Name) -> Option<usize> {
        self.family(id).find_map(|(_, class)| {
            let place = class.variables.iter().rposition(|variable| variable.name == name)?;
            Some(class.inherited + place)
        })
    }

    /// The variable with this place in objects of a class.
    pub fn variable_at(&self, id: ClassId, place: usize) -> Option<&Field> {
        self.family(id).find_map(|(_, class)| class.variables.get(place.checked_sub(class.inherited)?))
    }

    /// The state in which objects of a class begin.
    pub fn start_state(&self, id: ClassId) -> Name {
        let mut states = self.family(id).map(|(_, class)| class.start_state);
        states.find(|state| !state.is_empty()).unwrap_or_else(|| Name::new(""))
    }

    /// What scripts call a type.
    pub fn type_name(&self, kind: Type) -> String {
        match kind {
            Type::None => "None".into(),
            Type::Object(class) => self.class(class).name.to_string(),
            Type::Text => "String".into(),
            Type::Integer => "Int".into(),
            Type::Number => "Float".into(),
            Type::Bool => "Bool".into(),
            Type::Any => "Var".into(),
            Type::Struct(id) => self.structure(id).name.to_string(),
            Type::Array(element) => self.type_name(element.into()) + "[]",
        }
    }

    /// The class with this name, which need not be linked yet.
    fn name_class(&mut self, name: Name) -> (ClassId, bool) {
        if let Some(id) = self.find(name) {
            return (id, false);
        }
        let id = ClassId(self.classes.len());
        self.classes.push(Class {
            name,
            progress: Progress::Named,
            parent: None,
            is_const: false,
            start_state: Name::new(""),
            inherited: 0,
            variables: Vec::new(),
            properties: HashMap::new(),
            globals: HashMap::new(),
            states: HashMap::new(),
            flags: Flags::default(),
            groups: Vec::new(),
            natives: Vec::new(),
        });
        self.class_ids.insert(name, id);
        (id, true)
    }

    /// The type of struct with this name, which need not be linked yet.
    fn name_struct(&mut self, name: Name) -> StructId {
        *self.struct_ids.entry(name).or_insert_with(|| {
            self.structs.push(Struct { name, progress: Progress::Named, members: Vec::new() });
            StructId(self.structs.len() - 1)
        })
    }
}

/// Takes the name of a type apart: what it is without the brackets of an array, and whether it had them.
pub(crate) fn element_name(name: &str) -> (&str, bool) {
    match name.strip_suffix("[]") {
        Some(element) if !element.is_empty() => (element, true),
        _ => (name, false),
    }
}

/// The types that are not classes or structs.
pub(crate) fn plain_type(name: &str, is_array: bool) -> Option<Type> {
    const ELEMENTS: [(&str, Element); 5] = [
        ("String", Element::Text),
        ("Int", Element::Integer),
        ("Float", Element::Number),
        ("Bool", Element::Bool),
        ("Var", Element::Any),
    ];
    if name.eq_ignore_ascii_case("None") {
        // There are no arrays of nothing.
        return Some(Type::None);
    }
    let (_, element) = ELEMENTS.into_iter().find(|(known, _)| name.eq_ignore_ascii_case(known))?;
    Some(if is_array { Type::Array(element) } else { element.into() })
}

/// The class that a struct belongs to, by the name of its type.
pub(crate) fn class_of_struct(name: &str) -> Option<&str> {
    name.split_once('#').map(|(class, _)| class).filter(|class| !class.is_empty())
}
