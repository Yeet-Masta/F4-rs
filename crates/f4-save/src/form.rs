//! What a save says about any changed form, whatever its kind.

use bitflags::bitflags;
use f4_formats::{Result, save::Kind};
use f4_forms::FormId;

use crate::{
    BaseActorChanges, ChangedActor, ChangedObject, Reader, ReferenceChanges, Writer,
    base_actor::ChangedBaseActor,
    cell::ChangedCell,
    faction::{ChangedFaction, ChangedRelationship},
    fields::{self, Field},
    item::{ChangedActivator, ChangedBook, ChangedIngredient, ChangedItem},
    list::{ChangedFormList, ChangedLeveledList, NamingRules},
    location::{ChangedEncounterZone, ChangedLocation},
    projectile::{ChangedHazard, ChangedProjectile},
    quest::{ChangedQuest, QuestNode},
    reference::{FormFlags, check_layout},
    scene::ChangedScene,
};

/// Declares what changed about a kind of forms: parts in the order of the file, each there if its bit is set.
macro_rules! changed {
    ($(#[$about:meta])* pub struct $name:ident if $changes:ident {
        $($(#[$part_about:meta])* pub $part:ident: $type:ty => $bit:ident,)*
    }) => {
        $(#[$about])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name { $($(#[$part_about])* pub $part: Option<$type>,)* }

        impl $name {
            pub(crate) fn read(changes: $changes, reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                Ok(Self { $($part: $crate::fields::read_part(reader, changes.contains($changes::$bit))?,)* })
            }

            pub(crate) fn write(&self, writer: &mut $crate::Writer<'_>) {
                $($crate::fields::write_part(&self.$part, writer);)*
            }
        }
    };
}
pub(crate) use changed;

bitflags! {
    /// What can change about a form of which a save has only its flags. The same bit means this for all kinds.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct FormChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;

        const _ = !0;
    }

    /// What can change about a line of dialogue. The bits are all that a save has of it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct LineChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// The running game marked it in its record's flags. What for is not known yet.
        const MARKED = 1 << 30;
        /// It was said once.
        const SAID = 1 << 31;

        const _ = !0;
    }

    /// What can change about a note. The bits are all that a save has of it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct NoteChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// The player read it.
        const READ = 1 << 31;

        const _ = !0;
    }

    /// What can change about a package of a plugin. The bits are all that a save has of it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct PackageChanges: u32 {
        /// The flags of the form. Unlike for other kinds, nothing is saved for it.
        const FORM_FLAGS = 1;
        /// Somebody waits with it.
        const WAITING = 1 << 30;
        /// It never ran.
        const NEVER_RUN = 1 << 31;

        const _ = !0;
    }
}

changed! {
    /// What a save says about forms of which it only has the flags, and of which the bits say the rest.
    pub struct ChangedFlags if FormChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
    }
}

/// What a save says about a form.
#[derive(Clone, Debug, PartialEq)]
pub enum ChangedForm {
    /// An object in the world (`REFR`).
    Object(Box<ChangedObject>),
    /// An actor (`ACHR`).
    Actor(Box<ChangedActor>),
    /// Something that was shot or thrown, or a beam (`PMIS`, `PGRE`, `PBEA`, `PFLA`, `PBAR`, `PCON`, `PARW`).
    Projectile(Box<ChangedProjectile>),
    /// Something dangerous that stays at a place, such as fire (`PHZD`).
    Hazard(Box<ChangedHazard>),
    /// The base of an actor, such as a person (`NPC_`).
    BaseActor(Box<ChangedBaseActor>),
    /// A quest (`QUST`).
    Quest(Box<ChangedQuest>),
    /// Quests of which one is started when something happens (`SMQN`).
    QuestNode(QuestNode),
    /// A scene that plays (`SCEN`).
    Scene(Box<ChangedScene>),
    /// A cell (`CELL`).
    Cell(ChangedCell),
    /// A location (`LCTN`).
    Location(ChangedLocation),
    /// An area with enemies (`ECZN`).
    EncounterZone(ChangedEncounterZone),
    /// A faction (`FACT`).
    Faction(ChangedFaction),
    /// How two people stand to each other (`RELA`).
    Relationship(ChangedRelationship),
    /// A list of forms (`FLST`).
    FormList(ChangedFormList),
    /// A leveled list (`LVLI`, `LVLN`, `LVSP`).
    LeveledList(ChangedLeveledList),
    /// Rules for naming things (`INNR`).
    NamingRules(NamingRules),
    /// Something with a value (`MISC`, `KEYM`, `LIGH`, `AMMO`).
    Item(ChangedItem),
    /// A book (`BOOK`).
    Book(ChangedBook),
    /// An ingredient (`INGR`).
    Ingredient(ChangedIngredient),
    /// Something that can be activated, such as a terminal (`ACTI`, `TACT`, `FURN`, `TERM`).
    Activator(ChangedActivator),
    /// A form of any other kind, such as a line of dialogue or a door. See [`LineChanges`], [`NoteChanges`] and
    /// [`PackageChanges`].
    Flags(ChangedFlags),
    /// A package that the game made (`PACK`). What is in it is not known yet.
    CreatedPackage(Vec<u8>),
}

impl ChangedForm {
    /// Reads all contents of a changed form of this kind. What the bits of `changes` mean depends on the kind, such as
    /// [`BaseActorChanges`] for the base of an actor.
    ///
    /// # Errors
    ///
    /// If the data is broken, or older than [`OLDEST_LAYOUT`](crate::reference::OLDEST_LAYOUT).
    pub fn read(kind: Kind, form: FormId, changes: u32, mut reader: Reader<'_>) -> Result<Self> {
        check_layout(&reader)?;
        let bits = ReferenceChanges::from_bits_retain(changes);
        let tag = kind.tag().0;
        // These two check by themselves that nothing is left.
        match &tag {
            b"REFR" => return ChangedObject::read(form, bits, reader).map(Box::new).map(Self::Object),
            b"ACHR" => return ChangedActor::read(form, bits, reader).map(Box::new).map(Self::Actor),
            _ => {}
        }
        let read = match &tag {
            b"PMIS" | b"PGRE" | b"PBEA" | b"PFLA" | b"PBAR" | b"PCON" | b"PARW" => {
                Self::Projectile(Box::new(ChangedProjectile::read(kind, form, bits, &mut reader)?))
            }
            b"PHZD" => Self::Hazard(Box::new(ChangedHazard::read(form, bits, &mut reader)?)),
            b"NPC_" => Self::BaseActor(Box::new(ChangedBaseActor::read(
                BaseActorChanges::from_bits_retain(changes),
                &mut reader,
            )?)),
            b"QUST" => Self::Quest(Box::new(read_as(ChangedQuest::read, changes, &mut reader)?)),
            b"SMQN" => Self::QuestNode(read_as(QuestNode::read, changes, &mut reader)?),
            b"SCEN" => Self::Scene(Box::new(read_as(ChangedScene::read, changes, &mut reader)?)),
            b"CELL" => Self::Cell(read_as(ChangedCell::read, changes, &mut reader)?),
            b"LCTN" => Self::Location(read_as(ChangedLocation::read, changes, &mut reader)?),
            b"ECZN" => Self::EncounterZone(read_as(ChangedEncounterZone::read, changes, &mut reader)?),
            b"FACT" => Self::Faction(read_as(ChangedFaction::read, changes, &mut reader)?),
            b"RELA" => Self::Relationship(ChangedRelationship::read(form, changes, &mut reader)?),
            b"FLST" => Self::FormList(read_as(ChangedFormList::read, changes, &mut reader)?),
            b"LVLI" | b"LVLN" | b"LVSP" => Self::LeveledList(read_as(ChangedLeveledList::read, changes, &mut reader)?),
            b"INNR" => Self::NamingRules(Field::read(&mut reader)?),
            b"MISC" | b"KEYM" | b"LIGH" | b"AMMO" => Self::Item(read_as(ChangedItem::read, changes, &mut reader)?),
            b"BOOK" => Self::Book(read_as(ChangedBook::read, changes, &mut reader)?),
            b"INGR" => Self::Ingredient(read_as(ChangedIngredient::read, changes, &mut reader)?),
            b"ACTI" | b"TACT" | b"FURN" | b"TERM" => {
                Self::Activator(ChangedActivator::read(kind, changes, &mut reader)?)
            }
            b"PACK" if is_created(form) => Self::CreatedPackage(reader.rest().to_vec()),
            b"PACK" => Self::Flags(ChangedFlags::default()),
            _ => Self::Flags(read_as(ChangedFlags::read, changes, &mut reader)?),
        };
        reader.finish()?;
        Ok(read)
    }

    /// Writes it. Whoever does that also says which bits are set, and each bit needs its part.
    pub fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Object(object) => object.write(writer),
            Self::Actor(actor) => actor.write(writer),
            Self::Projectile(projectile) => projectile.write(writer),
            Self::Hazard(hazard) => hazard.write(writer),
            Self::BaseActor(base) => base.write(writer),
            Self::Quest(quest) => quest.write(writer),
            Self::QuestNode(node) => node.write(writer),
            Self::Scene(scene) => scene.write(writer),
            Self::Cell(cell) => cell.write(writer),
            Self::Location(location) => location.write(writer),
            Self::EncounterZone(zone) => zone.write(writer),
            Self::Faction(faction) => faction.write(writer),
            Self::Relationship(relationship) => relationship.write(writer),
            Self::FormList(list) => list.write(writer),
            Self::LeveledList(list) => list.write(writer),
            Self::NamingRules(rules) => rules.write(writer),
            Self::Item(item) => item.write(writer),
            Self::Book(book) => book.write(writer),
            Self::Ingredient(ingredient) => ingredient.write(writer),
            Self::Activator(activator) => activator.write(writer),
            Self::Flags(flags) => flags.write(writer),
            Self::CreatedPackage(contents) => writer.bytes(contents),
        }
    }
}

/// Whether the game itself made a form, so that there is no record.
pub(crate) fn is_created(form: FormId) -> bool {
    form.0 >> 24 == 0xff
}

/// Reads something whose bits have a type of their own.
fn read_as<C: bitflags::Flags<Bits = u32>, T>(
    read: impl FnOnce(C, &mut Reader<'_>) -> fields::Result<T>,
    changes: u32,
    reader: &mut Reader<'_>,
) -> fields::Result<T> {
    read(C::from_bits_retain(changes), reader)
}
