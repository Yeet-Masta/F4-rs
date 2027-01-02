//! Questions about what an entry of a perk is about, and about templates of objects.

use f4_ai::conditions::{ParameterKind::Form, Question};
use f4_formats::plugin::Tag;
use f4_forms::{Link, keyword::Keyword};

use super::{Function, form, objects::Objects, one};

/// What these questions have to know.
pub trait Perks: Objects {
    /// Whether the damage is only worked out to show it, and nobody is hit.
    fn is_estimating_damage(&self) -> bool;

    /// Whether the player makes a poison.
    fn is_making_poison(&self) -> bool;

    /// Whether the effect has a keyword that the player mixes now.
    fn mixed_effect_has(&self, keyword: Link<Keyword>) -> bool;

    /// The template that the game looks at for the question.
    fn template(&self, question: &Question<'_>) -> Option<TemplateNow>;
}

/// A template that the game looks at, as far as conditions ask for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TemplateNow {
    /// Its keywords, and those of the templates that it is based on.
    pub keywords: Vec<Link<Keyword>>,
    /// Whether it has any [by itself](f4_forms::template::Template::keywords).
    pub has_own_keywords: bool,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Perks>(id: u16) -> Option<Function<W>> {
    Some(
        match id {
            500 => Function::<W>::whether_asked("EPAlchemyGetMakingPoison", |world, _| world.is_making_poison()),
            501 => Function::<W>::whether_asked("EPAlchemyEffectHasKeyword", |world, question| {
                form(question, 0).is_some_and(|keyword| world.mixed_effect_has(keyword))
            })
            .with(one(Form)),
            736 => Function::<W>::whether_asked("EPIsDamageType", has_damage_type).with(one(Form)),
            741 => Function::<W>::whether_asked("ObjectTemplateItem_HasKeyword", |world, question| {
                template_with_keyword(world, question).is_some_and(|template| template.has_own_keywords)
            })
            .with(one(Form)),
            742 => Function::<W>::whether_asked("ObjectTemplateItem_HasUniqueKeyword", |world, question| {
                template_with_keyword(world, question).is_some()
            })
            .with(one(Form)),
            813 => Function::<W>::whether_asked("EPIsCalculatingBaseDamage", |world, _| world.is_estimating_damage()),
            _ => return None,
        }
        .without_subject(),
    )
}

/// Whether the entry is about damage of this type.
fn has_damage_type(world: &impl Perks, question: &Question<'_>) -> bool {
    form(question, 0).is_some_and(|kind| {
        world.type_of(kind) == Some(Tag(*b"DMGT")) && question.scope.other_forms.as_slice().contains(&kind.id)
    })
}

/// The template, if it has the keyword in the parameter.
fn template_with_keyword(world: &impl Perks, question: &Question<'_>) -> Option<TemplateNow> {
    let keyword = form(question, 0)?;
    world.template(question).filter(|template| template.keywords.contains(&keyword))
}
