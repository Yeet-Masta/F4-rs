//! What scripts and the game added to lists of forms.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields},
    form::changed,
    reference::FormFlags,
};

bitflags! {
    /// What can change about a list of forms, or about a leveled list.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ListChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// What scripts added.
        const ADDED = 1 << 31;

        const _ = !0;
    }

    /// What can change about rules for naming things. The sources are saved whatever the bits are.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct NamingRulesChanges: u32 {
        /// The flags of the form. Unlike for other kinds, nothing is saved for it.
        const FORM_FLAGS = 1;
        /// The game put them together from others.
        const SOURCES = 1 << 31;

        const _ = !0;
    }
}

changed! {
    /// What a save says about a list of forms. Each part is there if its bit is, see [`ListChanges`].
    pub struct ChangedFormList if ListChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// What scripts added. Forms that were gone when the game was loaded are among them.
        pub added: LongList<FormId> => ADDED,
    }
}

changed! {
    /// What a save says about a leveled list. Each part is there if its bit is, see [`ListChanges`].
    pub struct ChangedLeveledList if ListChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// What scripts added.
        pub added: AddedEntries => ADDED,
    }
}

fields! {
    /// Something that a script added to a leveled list.
    pub struct AddedEntry {
        /// What it is.
        pub form: FormId,
        /// From which level on it is there.
        pub level: u16,
        /// How many it gives.
        pub count: u16,
    }

    /// Rules for naming things that the game put together from others.
    pub struct NamingRules {
        /// Those others.
        pub sources: Vec<FormId>,
    }
}

/// What scripts added to a leveled list, at most 255 entries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddedEntries(pub Vec<AddedEntry>);

impl Field for AddedEntries {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let count: u8 = Field::read(reader)?;
        (0..count).map(|_| Field::read(reader)).collect::<Result<_>>().map(Self)
    }

    /// Entries for which there is no room are left out.
    fn write(&self, writer: &mut Writer<'_>) {
        let count = u8::try_from(self.0.len()).unwrap_or(u8::MAX);
        count.write(writer);
        self.0.iter().take(count.into()).for_each(|entry| entry.write(writer));
    }
}
