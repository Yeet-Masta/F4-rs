//! What somebody remembers of a package that the game made, apart from the package.

use f4_core::settings;
use f4_forms::{FormId, package::PackageTarget};
use f4_world::ReferenceKey;

use crate::packages::{rules::kind::Kind, tree::guard::watch::Guard};

settings! {
    /// How guards warn.
    pub struct Watch {
        /// How many seconds are between two warnings.
        pause: f32 = Game("fWarningTimer", 5.0),
    }
}

/// What somebody remembers of a package that the game made.
#[derive(Clone, Debug, PartialEq)]
pub enum Duty {
    /// Whom they guard something against.
    Guard(Box<GuardDuty>),
    /// Whom they escort.
    Escort(EscortDuty),
    /// That they shoot. The game has room for more here, but keeps nothing in it.
    Shoot,
}

/// What a guard remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuardDuty {
    /// Whether they stand where they warn from, and wait until they attack.
    pub is_waiting: bool,
    /// Whom they warn.
    pub warned: Option<ReferenceKey>,
    /// How many warnings there were.
    pub warnings: i32,
    /// How many seconds ago the last one was. A guard warns at once at the beginning, as if it was long ago.
    pub since_warning: f32,
    /// What they guard.
    pub areas: Guard,
    /// Whom they suspect, if not everybody.
    pub suspects: Option<PackageTarget>,
    /// Whether the guard interrupts another package for it.
    pub interrupts: bool,
    /// Whether they wait until the animation for a warning is over.
    pub is_gesturing: bool,
}

/// What somebody remembers who escorts others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EscortDuty {
    /// The package for it. The game has a function that says it, but never calls it.
    pub package: Option<FormId>,
    /// Who follows them. The last one comes first. Saves do not have them.
    pub people: Vec<ReferenceKey>,
}

impl Duty {
    /// What somebody remembers who begins with a package of a kind. For most kinds that is nothing.
    ///
    /// Those who patrol remember their way, which is for the procedure of that name.
    pub fn new(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Guard => Some(Self::Guard(Box::new(GuardDuty::new(&Watch::default())))),
            Kind::Escort => Some(Self::Escort(EscortDuty::default())),
            Kind::UseWeapon => Some(Self::Shoot),
            _ => None,
        }
    }

    /// The kind of the packages that this is for.
    pub const fn kind(&self) -> Kind {
        match self {
            Self::Guard(_) => Kind::Guard,
            Self::Escort(_) => Kind::Escort,
            Self::Shoot => Kind::UseWeapon,
        }
    }
}

impl GuardDuty {
    /// Somebody begins to guard something, and warns nobody yet.
    pub fn new(watch: &Watch) -> Self {
        Self { since_warning: watch.pause, ..Self::default() }
    }
}

impl EscortDuty {
    /// Somebody follows from now on.
    pub fn add(&mut self, person: ReferenceKey) {
        if !self.people.contains(&person) {
            self.people.insert(0, person);
        }
    }

    /// How many of those who follow are `counted`. Who does not follow any more is taken out first, by `follows`.
    /// It gives nothing for those who are gone: they stay, and do not count.
    pub fn count(
        &mut self,
        mut follows: impl FnMut(ReferenceKey) -> Option<bool>,
        mut counted: impl FnMut(ReferenceKey) -> bool,
    ) -> usize {
        self.people.retain(|&person| follows(person) != Some(false));
        self.people.iter().filter(|&&person| follows(person).is_some() && counted(person)).count()
    }
}
