//! Inputs in saves.

use f4_formats::{Error, Result};
use f4_forms::{
    Link,
    package::{Package, PackagePlace, PackageTarget, TargetChoice},
};
use f4_save::{Reader, Writer};

use super::{Inputs, Value, what_counts};
use crate::packages::{
    places::{
        Area, Surroundings,
        saves::{load_place, save_place},
    },
    targets::{found::FoundObjects, load_target, save_target},
};

/// What saves call the types of inputs.
mod names {
    pub(super) const BOOL: &str = "Bool";
    pub(super) const INT: &str = "Int";
    pub(super) const FLOAT: &str = "Float";
    pub(super) const PLACE: &str = "Location";
    pub(super) const AREA: &str = "LocWrapper";
    pub(super) const REFERENCE: &str = "SingleRef";
    pub(super) const TARGET: &str = "TargetSelector";
    pub(super) const TOPIC: &str = "Topic";
    pub(super) const OBJECTS: &str = "ObjectList";
}

/// Whether inputs from a save with this version of a package still fit it.
///
/// The version is that of the package that it is based on, if that exists, and else its own. `find` finds packages.
pub fn is_current<'a>(
    package: &'a Package,
    saved_version: u32,
    find: impl FnOnce(Link<Package>) -> Option<&'a Package>,
) -> bool {
    let template = package.based_on.and_then(find).unwrap_or(package);
    saved_version >= u32::from(template.version)
}

impl Inputs {
    /// Writes the inputs that are not as the package has them. A package that the game made is not in the save, so
    /// without one all are written.
    ///
    /// What to look for and what people say are only mentioned, without their value, as in the original. Nothing
    /// changes them, so that matters only for packages that the game made.
    pub fn save(&self, package: Option<&Self>, world: &impl Surroundings, writer: &mut Writer<'_>) {
        let differs = |number, value: &Value| {
            package.and_then(|package| package.get(number)).is_none_or(|original| value.differs(original))
        };
        let changed: Vec<_> = self.iter().filter(|&(number, value)| differs(number, value)).collect();
        // There are not more than 65,535, as the record has room for.
        writer.count(changed.len() as u32);
        for (number, value) in changed {
            writer.bytes([number]);
            writer.text(value.type_name().as_bytes());
            value.save(world, writer);
        }
    }

    /// Reads inputs, which replace those with the same numbers.
    ///
    /// # Errors
    ///
    /// If the data ends too early, names a form that the save does not know, or has a type that there is not.
    pub fn load(&mut self, world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<()> {
        for _ in 0..reader.count()? {
            let number = reader.read()?;
            let value = Value::load(world, reader)?;
            self.set(number, value);
        }
        Ok(())
    }
}

impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Self::Bool(_) => names::BOOL,
            Self::Int(_) => names::INT,
            Self::Float(_) => names::FLOAT,
            Self::Place(_) => names::PLACE,
            Self::Area(_) => names::AREA,
            Self::Reference(_) => names::REFERENCE,
            Self::Target(_) => names::TARGET,
            Self::Topic(_) => names::TOPIC,
            Self::Objects(_) => names::OBJECTS,
        }
    }

    /// Whether it has to be written, as it is not the same as in the package.
    fn differs(&self, original: &Self) -> bool {
        match (self, original) {
            // Areas are never compared.
            (Self::Area(_), _) => true,
            (Self::Place(place), Self::Place(original)) => what_counts(place) != what_counts(original),
            (Self::Reference(target), Self::Reference(original)) | (Self::Target(target), Self::Target(original)) => {
                // Which subject it is does not count, as in the original.
                let plain = |target: &PackageTarget| match target.who {
                    TargetChoice::Interrupt(_) => PackageTarget { who: TargetChoice::Interrupt(0), ..*target },
                    _ => *target,
                };
                plain(target) != plain(original)
            }
            _ => self != original,
        }
    }

    fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        match self {
            Self::Bool(value) => writer.bytes([u8::from(*value)]),
            Self::Int(value) => writer.bytes(value.to_le_bytes()),
            Self::Float(value) => writer.bytes(value.to_le_bytes()),
            Self::Place(place) => save_place(place, writer),
            Self::Area(area) => Area::save(Some(area), world, writer),
            Self::Reference(target) => save_target(target, writer),
            Self::Target(_) | Self::Topic(_) => {}
            Self::Objects(objects) => objects.save(world, writer),
        }
    }

    fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        /// What a target means before anybody says it.
        const UNSET: PackageTarget = PackageTarget { who: TargetChoice::Kind(0), value: 0 };

        let name = String::from_utf8_lossy(reader.text()?);
        Ok(match &*name {
            names::BOOL => Self::Bool(reader.read::<u8>()? != 0),
            names::INT => Self::Int(reader.read()?),
            names::FLOAT => Self::Float(reader.read()?),
            names::PLACE => Self::Place(load_place(&PackagePlace::default(), reader)?),
            names::AREA => Self::Area(Area::load(world, reader)?.ok_or_else(|| invalid("an input without its area"))?),
            names::REFERENCE => Self::Reference(load_target(reader)?),
            names::TARGET => Self::Target(UNSET),
            names::TOPIC => Self::Topic(Default::default()),
            names::OBJECTS => {
                // The save does not say how near to come to them.
                let mut objects = FoundObjects::default();
                objects.load(world, reader)?;
                Self::Objects(objects)
            }
            other => return Err(invalid(format!("there is no type of input called {other}"))),
        })
    }
}

fn invalid(problem: impl Into<String>) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.into() }
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link, package::Package};

    use super::is_current;

    #[test]
    fn the_template_says_which_version_counts() {
        let (mut template, mut package) = (Package::default(), Package::default());
        (template.version, package.version) = (3, 1);
        package.based_on = Some(Link::new(FormId(0x800)));
        assert_eq!([2, 3].map(|saved| is_current(&package, saved, |_| Some(&template))), [false, true]);
        assert_eq!([0, 1].map(|saved| is_current(&package, saved, |_| None)), [false, true]);
    }
}
