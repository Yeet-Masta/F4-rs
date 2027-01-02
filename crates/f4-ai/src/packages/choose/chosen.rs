//! Packages that people have, from plugins or from the game itself.

use std::sync::Arc;

use f4_forms::{
    FormId, Forms, Link,
    package::{Package, PlaceChoice},
};

use crate::packages::{
    inputs::{Inputs, made::Made, older::Older},
    made::Memory,
    rules::{
        flags::{Flags, Manner},
        kind::{Action, Kind},
    },
};

/// A package that somebody has or can have. Two are the same if they have the same number.
#[derive(Clone, Debug)]
pub enum Chosen {
    /// One of a plugin.
    Record(Link<Package>),
    /// One that the game made.
    Made(Arc<MadePackage>),
}

impl PartialEq for Chosen {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Chosen {
    /// Its number.
    pub fn id(&self) -> FormId {
        match self {
            Self::Record(link) => link.id,
            Self::Made(made) => made.id,
        }
    }

    /// What it says. Nothing if no plugin has it any more.
    pub fn package<'a>(&'a self, forms: &'a Forms) -> Option<&'a Package> {
        match self {
            Self::Record(link) => forms.get(*link).map(|form| &form.data),
            Self::Made(made) => Some(&made.package),
        }
    }

    /// The package to change what it remembers, if the game made it.
    ///
    /// If others hold on to it too, they keep it as it was. Only a package to send somebody away is for several people,
    /// and what it remembers is best kept with the trespasser.
    pub fn made_mut(&mut self) -> Option<&mut MadePackage> {
        if let Self::Made(made) = self { Some(Arc::make_mut(made)) } else { None }
    }
}

/// A package that the game made, for example to let somebody flee.
#[derive(Clone, Debug, PartialEq)]
pub struct MadePackage {
    /// Its number, which no plugin has.
    pub id: FormId,
    /// What it says. It has the kind and the flags, but neither steps nor inputs.
    pub package: Package,
    /// What people do for it. It does not always follow from the kind.
    pub action: Action,
    /// What they do it with.
    pub content: Content,
    /// What it remembers, if it is of a kind that does.
    pub memory: Option<Memory>,
}

/// What people do a package with that the game made.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// Steps, with what they need.
    Steps(Made),
    /// What packages of its older kind have.
    Older(Older),
}

impl MadePackage {
    /// One with steps, such as to [keep an eye on somebody](Action::KeepAnEyeOn).
    pub fn with_steps(id: FormId, action: Action, made: Made) -> Self {
        Self { id, package: of_kind(Kind::Custom), action, content: Content::Steps(made), memory: None }
    }

    /// One of an older kind.
    pub fn older(id: FormId, older: Older, action: Action) -> Self {
        let mut package = of_kind(older.kind());
        (package.flags, package.kind_flags) = (older.flags.bits(), older.kind_flags);
        let memory = Memory::new(older.kind());
        Self { id, package, action, content: Content::Older(older), memory }
    }

    /// Takes over from the package that it interrupts how people do it.
    #[must_use]
    pub fn inherit(mut self, interrupted: &Package) -> Self {
        let mut manner = Manner::from(&self.package);
        manner.inherit(&Manner::from(interrupted));
        (self.package.flags, self.package.behavior) = (manner.flags.bits(), manner.behavior.bits());
        self.package.speed = interrupted.speed;
        self.package.combat_style = interrupted.combat_style;
        self
    }

    /// What its steps work with.
    pub(super) fn inputs(&self) -> Option<&Inputs> {
        if let Content::Steps(made) = &self.content { Some(&made.inputs) } else { None }
    }

    /// Whether what people do for it is about where they begin with it.
    pub(super) fn uses_start(&self) -> bool {
        match &self.content {
            Content::Steps(made) => made.inputs.uses_start(),
            Content::Older(older) => older.place.is_some_and(|place| place.at == PlaceChoice::Here),
        }
    }

    /// Marks it as one that interrupts others, and that nobody has again once it ended.
    pub(super) fn set_created(&mut self) {
        self.package.flags |= Flags::IS_CREATED.bits();
    }
}

fn of_kind(kind: Kind) -> Package {
    let mut package = Package::default();
    package.kind = kind.number();
    package
}
