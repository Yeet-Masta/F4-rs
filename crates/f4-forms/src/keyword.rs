//! Labels that other forms carry.

pub mod call;
mod usual;

use f4_formats::plugin::Tag;

use crate::{FormType, Forms, Link, record::Field};

/// A label. Its form's name says what it is for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keyword {
    /// The name that players see, for the few that have one.
    pub title: Option<String>,
    /// What it labels.
    pub kind: KeywordKind,
    /// How people are drawn to an object with this label.
    pub attraction: Option<Link<AttractionRule>>,
}

impl Keyword {
    /// The flag of the record of a keyword that only counts if something names it: parts and templates with it are never
    /// taken unless a leveled list asks for it.
    pub const IS_RESTRICTED: u32 = 1 << 15;
}

/// What a keyword labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the original has only these names")]
#[repr(u32)]
pub enum KeywordKind {
    #[default]
    None,
    ComponentTechLevel,
    AttachPoint,
    ComponentProperty,
    InstantiationFilter,
    ModAssociation,
    Sound,
    AnimArchetype,
    FunctionCall,
    RecipeFilter,
    AttractionType,
    DialogueSubtype,
    QuestTarget,
    AnimFlavor,
    AnimGender,
    AnimFaceArchetype,
    QuestGroup,
    AnimInjured,
    DispelEffect,
}

impl KeywordKind {
    const ALL: [Self; 19] = [
        Self::None,
        Self::ComponentTechLevel,
        Self::AttachPoint,
        Self::ComponentProperty,
        Self::InstantiationFilter,
        Self::ModAssociation,
        Self::Sound,
        Self::AnimArchetype,
        Self::FunctionCall,
        Self::RecipeFilter,
        Self::AttractionType,
        Self::DialogueSubtype,
        Self::QuestTarget,
        Self::AnimFlavor,
        Self::AnimGender,
        Self::AnimFaceArchetype,
        Self::QuestGroup,
        Self::AnimInjured,
        Self::DispelEffect,
    ];
}

/// The labels of a form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keywords(pub Vec<Link<Keyword>>);

impl Keywords {
    /// Leaves out labels that do not exist.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.0.retain(|&label| forms.has(label));
    }

    /// Takes what a field says if it is about labels.
    pub fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            // How many there are, which the next field shows too.
            b"KSIZ" => field.skip(),
            b"KWDA" => self.0 = field.links().into_iter().flatten().collect(),
            _ => {}
        }
    }
}

impl FormType for Keyword {
    const TAG: Tag = Tag(*b"KYWD");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            // Never translated.
            b"NNAM" => self.title = Some(field.text()),
            b"TNAM" => {
                let kind = field.number::<u32>().and_then(|kind| KeywordKind::ALL.get(kind as usize));
                self.kind = kind.copied().unwrap_or_default();
            }
            b"DATA" => self.attraction = field.link(),
            // Colour and notes, for the editor.
            b"CNAM" | b"DNAM" => field.skip(),
            _ => {}
        }
    }
}

macro_rules! like_keyword {
    ($($(#[$doc:meta])* $name:ident = $tag:literal;)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name(pub Keyword);

        impl FormType for $name {
            const TAG: Tag = Tag(*$tag);

            fn read(&mut self, field: &mut Field<'_>) {
                self.0.read(field);
            }
        }
    )*};
}
like_keyword! {
    /// What an object or person is for a place, such as its boss.
    LocationRefType = b"LCRT";
    /// Something that an animation can be asked for.
    Action = b"AACT";
}

/// How people are drawn to an object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttractionRule {
    /// How near they must be.
    pub radius: f32,
    /// The shortest time to wait.
    pub min_delay: f32,
    /// The longest time to wait.
    pub max_delay: f32,
    /// Whether they must see it.
    pub needs_sight: bool,
    /// Whether it is a target in combat.
    pub is_combat_target: bool,
}

impl FormType for AttractionRule {
    const TAG: Tag = Tag(*b"AORU");

    // The original resets nothing.
    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        let numbers = [&mut self.radius, &mut self.min_delay, &mut self.max_delay];
        match &field.tag.0 {
            b"AOR2" => {
                numbers.into_iter().for_each(|number| field.set(number));
                field.set_bool(&mut self.needs_sight);
                field.set_bool(&mut self.is_combat_target);
                // Two unused bytes.
                field.skip();
            }
            // As older versions had it.
            b"AORD" => numbers.into_iter().for_each(|number| field.set(number)),
            _ => {}
        }
    }
}
