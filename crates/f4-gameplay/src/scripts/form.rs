//! Functions of `Form`, which everything has that plugins or the game itself define.

use f4_forms::{FormId, Forms, Link, instance::Assembly, keyword, list};
use f4_script::{Call, Natives, Object, native::Severity};

use super::{
    classes::{Form, FormList, Keyword},
    form_list::{self, ChangingLists},
    link, number, whole,
};
use crate::{crafting, inventory::worth::Carried};

/// What is known about forms and things in the world, beyond their records.
pub trait FormFacts: ChangingLists {
    /// What something in the world is one of, and its parts. Nothing if there is no such thing.
    fn thing(&self, thing: FormId) -> Option<(FormId, Option<&Assembly>)>;

    /// Whether something in the world has a keyword, with all that scripts changed.
    fn thing_has_keyword(&self, thing: FormId, keyword: Link<keyword::Keyword>) -> bool;

    /// Whether the player knows a form, such as the effect of an ingredient or a word.
    fn player_knows(&self, form: FormId) -> bool;

    /// What the magic of a spell, a drug and the like costs for nobody in particular.
    fn magic_cost(&self, magic: FormId) -> f32;
}

/// Adds the functions of this class.
pub fn add_to<W: FormFacts>(natives: &mut Natives<W>) {
    natives
        .class::<Form>()
        .method("GetFormID", form_id)
        .method("GetGoldValue", gold_value)
        .method("HasKeyword", has_keyword)
        .method("HasKeywordInFormList", has_keyword_in_form_list)
        .method("PlayerKnows", player_knows)
        .method("StartObjectProfiling", refuse_to_measure)
        .method("StopObjectProfiling", refuse_to_measure)
        .immediate(&["GetFormID", "HasKeyword", "StartObjectProfiling", "StopObjectProfiling"]);
}

/// `int Function GetFormID() native`. Many are negative, as scripts only have numbers with a sign.
fn form_id<W: FormFacts>(_: &mut Call<'_>, _: &mut W, form: Object<Form>) -> u32 {
    number(form).map_or(0, |form| form.0)
}

/// `int Function GetGoldValue() native`, which is -1 for what has no price.
fn gold_value<W: FormFacts>(_: &mut Call<'_>, world: &mut W, form: Object<Form>) -> i32 {
    number(form).map_or(NO_PRICE, |form| price(world, form))
}

const NO_PRICE: i32 = -1;

fn price(world: &impl FormFacts, form: FormId) -> i32 {
    let (base, assembly) = world.thing(form).unwrap_or((form, None));
    let (forms, magic_cost) = (world.forms(), |magic| world.magic_cost(magic));
    if let Some(object) = Carried::find(forms, base) {
        return object.price(assembly, magic_cost, forms);
    }
    if let Some(recipe) = forms.recipes.get(base) {
        return crafting::worth(recipe, &magic_cost, forms);
    }
    if let Some(component) = forms.components.get(base) {
        return component.data.value;
    }
    let is_magic = forms.spells.get(base).is_some() || forms.enchantments.get(base).is_some();
    if is_magic { whole(magic_cost(base)) } else { NO_PRICE }
}

/// `bool Function HasKeyword(Keyword akKeyword) native`
fn has_keyword<W: FormFacts>(
    call: &mut Call<'_>,
    world: &mut W,
    form: Object<Form>,
    keyword: Option<Object<Keyword>>,
) -> bool {
    let Some(keyword) = link(keyword) else {
        call.complain(Severity::Error, "Cannot check for a None keyword");
        return false;
    };
    has_any(world, form, &[keyword])
}

/// `bool Function HasKeywordInFormList(FormList akKeywordList) native`, which is true if it has one of them.
fn has_keyword_in_form_list<W: FormFacts>(
    call: &mut Call<'_>,
    world: &mut W,
    form: Object<Form>,
    list: Option<Object<FormList>>,
) -> bool {
    let Some(list) = link::<_, list::FormList>(list) else {
        call.complain(Severity::Error, "Cannot check for keywords in a None form list");
        return false;
    };
    let keywords: Vec<_> = form_list::forms_in(world, list)
        .filter(|&form| world.forms().keywords.get(form).is_some())
        .map(Link::new)
        .collect();
    has_any(world, form, &keywords)
}

fn has_any(world: &impl FormFacts, form: Object<Form>, keywords: &[Link<keyword::Keyword>]) -> bool {
    let Some(form) = number(form) else { return false };
    if let Some(own) = keywords_of(world.forms(), form) {
        return keywords.iter().any(|keyword| own.contains(keyword));
    }
    world.thing(form).is_some() && keywords.iter().any(|&keyword| world.thing_has_keyword(form, keyword))
}

/// The keywords of a form, if forms of its type can have some.
pub fn keywords_of(forms: &Forms, form: FormId) -> Option<&[Link<keyword::Keyword>]> {
    /// Looks for the form in some tables.
    macro_rules! find {
        ($($table:ident => |$data:ident| $keywords:expr;)*) => {
            None$(.or_else(|| forms.$table.get(form).map(|form| { let $data = &form.data; &$keywords })))*
        };
    }
    let keywords: Option<&keyword::Keywords> = find! {
        weapons => |weapon| weapon.equipment.keywords;
        armor => |armor| armor.equipment.keywords;
        people => |person| person.keywords;
        misc_items => |item| item.item.keywords;
        ammo => |ammo| ammo.item.keywords;
        books => |book| book.item.keywords;
        keys => |key| key.0.item.keywords;
        ingestibles => |drug| drug.magic.keywords;
        ingredients => |ingredient| ingredient.magic.keywords;
        spells => |spell| spell.magic.keywords;
        enchantments => |enchantment| enchantment.magic.keywords;
        magic_effects => |effect| effect.keywords;
        races => |race| race.keywords;
        activators => |activator| activator.keywords;
        talking_activators => |activator| activator.activator.keywords;
        flora => |plant| plant.activator.keywords;
        furniture => |furniture| furniture.activator.keywords;
        terminals => |terminal| terminal.furniture.activator.keywords;
        doors => |door| door.keywords;
        containers => |container| container.keywords;
        movable_statics => |object| object.keywords;
        idle_markers => |marker| marker.keywords;
        lights => |light| light.keywords;
        art_objects => |object| object.keywords;
        locations => |location| location.keywords;
    };
    keywords.map(|keywords| keywords.0.as_slice())
}

/// `bool Function PlayerKnows() native`
fn player_knows<W: FormFacts>(_: &mut Call<'_>, world: &mut W, form: Object<Form>) -> bool {
    number(form).is_some_and(|form| world.player_knows(form))
}

/// `Function StartObjectProfiling() native` and `Function StopObjectProfiling() native`, as if measuring scripts were
/// turned off in the settings. The port cannot do it.
fn refuse_to_measure<W: FormFacts>(call: &mut Call<'_>, _: &mut W, _: Object<Form>) {
    call.complain(Severity::Warning, "Script profiling is disabled - profiling request ignored");
}
