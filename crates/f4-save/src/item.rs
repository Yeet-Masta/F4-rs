//! What changed about things and furnishings, and things that the game made.

use bitflags::bitflags;
use f4_formats::save::Kind;
use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Result, Text, fields, read_part, write_part},
    form::changed,
    reference::FormFlags,
};

bitflags! {
    /// What can change about a thing that somebody can carry, or about something in the world.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ItemChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// What it is worth. Nothing is saved for it, unless it is a [`ChangedItem`] or a [`ChangedBook`].
        const VALUE = 1 << 1;
        /// Its name. Nothing is saved for it, unless it is a [`ChangedActivator`].
        const NAME = 1 << 2;

        const _ = !0;
    }

    /// What can change about a book, next to [`ItemChanges`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct BookChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// What it is worth.
        const VALUE = 1 << 1;
        /// Whether it still teaches something.
        const TEACHES = 1 << 5;
        /// The player read it.
        const READ = 1 << 6;

        const _ = !0;
    }

    /// What can change about an activator that talks, next to [`ItemChanges`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct TalkingActivatorChanges: u32 {
        /// Who speaks through it.
        const SPEAKER = 1 << 23;

        const _ = !0;
    }

    /// What can change about an ingredient.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct IngredientChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// What the player knows about it.
        const USES = 1 << 31;

        const _ = !0;
    }
}

changed! {
    /// What a save says about a thing with a value. Each part is there if its bit is, see [`ItemChanges`].
    pub struct ChangedItem if ItemChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// What it is worth.
        pub value: i32 => VALUE,
    }
}

changed! {
    /// What a save says about an ingredient. Each part is there if its bit is, see [`IngredientChanges`].
    pub struct ChangedIngredient if IngredientChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// What the player knows about it.
        pub uses: IngredientUses => USES,
    }
}

/// What a save says about a book. Each part is there if its bit is, see [`BookChanges`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedBook {
    /// The flags of the form.
    pub form_flags: Option<FormFlags>,
    /// What it is worth.
    pub value: Option<i32>,
    /// What it does when somebody reads it, and whether the player did. The bits are those of its record. It is there
    /// for both [`BookChanges::TEACHES`] and [`BookChanges::READ`].
    pub flags: Option<u8>,
}

impl ChangedBook {
    pub(crate) fn read(changes: BookChanges, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            form_flags: read_part(reader, changes.contains(BookChanges::FORM_FLAGS))?,
            value: read_part(reader, changes.contains(BookChanges::VALUE))?,
            flags: read_part(reader, changes.intersects(BookChanges::TEACHES | BookChanges::READ))?,
        })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        write_part(&self.value, writer);
        write_part(&self.flags, writer);
    }
}

/// What a save says about something that can be activated, such as a terminal. Each part is there if its bit is, see
/// [`ItemChanges`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedActivator {
    /// The flags of the form.
    pub form_flags: Option<FormFlags>,
    /// What it is called.
    pub name: Option<Text>,
    /// Who speaks through it, if it is one that talks (`TACT`). See [`TalkingActivatorChanges`].
    pub speaker: Option<FormId>,
}

impl ChangedActivator {
    pub(crate) fn read(kind: Kind, changes: u32, reader: &mut Reader<'_>) -> Result<Self> {
        let item = ItemChanges::from_bits_retain(changes);
        let talks = kind.tag().0 == *b"TACT"
            && TalkingActivatorChanges::from_bits_retain(changes).contains(TalkingActivatorChanges::SPEAKER);
        Ok(Self {
            form_flags: read_part(reader, item.contains(ItemChanges::FORM_FLAGS))?,
            name: read_part(reader, item.contains(ItemChanges::NAME))?,
            speaker: read_part(reader, talks)?,
        })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        write_part(&self.name, writer);
        write_part(&self.speaker, writer);
    }
}

fields! {
    /// What the player knows about an ingredient.
    pub struct IngredientUses {
        /// Has a bit for each of its effects that the player found.
        pub known_effects: u16,
        /// How often the player used it.
        pub count: u16,
    }

    /// Magic that the game made ([`Part::CreatedObjects`](crate::Part::CreatedObjects)).
    pub struct CreatedMagic {
        /// Enchantments of weapons.
        pub weapon_enchantments: Vec<CreatedMagicItem>,
        /// Enchantments of armor.
        pub armor_enchantments: Vec<CreatedMagicItem>,
        /// What was brewed to drink.
        pub potions: Vec<CreatedMagicItem>,
        /// What was brewed to harm.
        pub poisons: Vec<CreatedMagicItem>,
    }

    /// An enchantment or a potion that the game made.
    pub struct CreatedMagicItem {
        /// The number that it has.
        pub form: FormId,
        /// How many things use it.
        pub uses: u32,
        /// What it does.
        pub effects: Vec<MagicEffect>,
    }

    /// One thing that magic does.
    pub struct MagicEffect {
        /// What kind of effect it is.
        pub effect: FormId,
        /// How strong it is.
        pub magnitude: f32,
        /// How long it lasts, in seconds.
        pub duration: u32,
        /// How far it reaches around.
        pub area: u32,
        /// What it costs.
        pub cost: f32,
    }
}
