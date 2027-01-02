//! Questions about what somebody or something has in it, and about what an item is.

use f4_ai::conditions::{
    ParameterKind::{Form, Number},
    Question,
};
use f4_formats::plugin::Tag;
use f4_forms::{Any, Link, equipment::Armor, keyword::Keyword};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Function, form, means, number,
    objects::{Objects, base, base_type},
    one, subject,
};
use crate::inventory::moving::CAPS;

/// What these questions have to know.
pub trait Items: Objects {
    /// Whether something can have anything in it, as people and containers do.
    fn can_hold_items(&self, holder: ReferenceKey) -> bool;

    /// What somebody or something has, and how many of each. If nobody has looked yet, it is what the base has.
    fn items(&self, holder: ReferenceKey) -> Vec<(Link<Any>, u32)>;

    /// How many pieces of a component are in all that somebody has.
    fn components(&self, holder: ReferenceKey, component: Option<Link<Any>>) -> u32;

    /// How many items with a keyword somebody or something has.
    fn count_labeled(&self, holder: ReferenceKey, keyword: Link<Keyword>, among: Among) -> u32;

    /// Whether anything that somebody wears or holds has a keyword.
    fn wears_labeled(&self, holder: ReferenceKey, keyword: Link<Keyword>) -> bool;

    /// The armor that somebody wears.
    fn worn_armor(&self, actor: ActorKey) -> Vec<Link<Armor>>;

    /// Whether armor covers a part of the body, by its number from 0.
    fn covers(&self, armor: Link<Armor>, body_part: u32) -> bool;

    /// What all that somebody or something has is worth, in caps.
    fn worth(&self, holder: ReferenceKey) -> i32;

    /// What the clothes of a person are worth.
    fn worth_of_clothes(&self, whose: ReferenceKey) -> f32;

    /// How many shots are left in the weapon that somebody uses.
    fn loaded_ammo(&self, actor: ActorKey) -> u32;

    /// Whether somebody carries too much.
    fn is_overloaded(&self, actor: ActorKey) -> bool;

    /// Whether one can carry what is of this type.
    fn is_carryable(&self, kind: Tag) -> bool;

    /// Whether the player has read a book.
    fn is_read(&self, book: Link<Any>) -> bool;

    /// What kind of holotape or note something is, as a number of its record.
    fn kind_of_note(&self, note: Link<Any>) -> i8;

    /// Whether something is magic that is a poison.
    fn is_poison(&self, item: Link<Any>) -> bool;

    /// Whether the item that the player changes at a workbench has a keyword.
    fn changed_item_has(&self, keyword: Link<Keyword>) -> bool;
}

/// Which items are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Among {
    /// All.
    All,
    /// Armor and clothes that are worn.
    WornArmor,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Items>(id: u16) -> Option<Function<W>> {
    about_contents(id).or_else(|| about_item(id))
}

fn about_contents<W: Items>(id: u16) -> Option<Function<W>> {
    Some(match id {
        41 => Function::<W>::asked("GetClothingValue", |world, question| {
            let person = question.subject.filter(|_| base_type(world, question.subject) == Some(Tag(*b"NPC_")));
            person.map_or(0.0, |person| world.worth_of_clothes(person))
        }),
        47 => Function::<W>::asked("GetItemCount", count).with(one(Form)),
        48 => Function::<W>::asked("GetGold", |world, question| {
            holder(world, question).map_or(0.0, |holder| count_of(world, holder, CAPS.link()))
        }),
        142 => Function::<W>::asked("GetComponentCount", |world, question| {
            holder(world, question).map_or(0.0, |holder| world.components(holder, form(question, 0)) as f32)
        })
        .with(one(Form)),
        465 => {
            Function::<W>::asked("GetKeywordItemCount", |world, question| count_labeled(world, question, Among::All))
                .with(one(Form))
        }
        510 => Function::<W>::asked("DialogueGetItemCount", count).with(one(Form)).without_subject(),
        682 => Function::<W>::whether_asked("WornHasKeyword", wears_labeled).with(one(Form)),
        722 => Function::<W>::asked("WornApparelHasKeywordCount", |world, question| {
            count_labeled(world, question, Among::WornArmor)
        })
        .with(one(Form)),
        756 => Function::<W>::how_much("GetLoadedAmmoCount", |world, actor| world.loaded_ammo(actor) as f32),
        769 => Function::<W>::whether("IsOverEncumbered", W::is_overloaded),
        776 => Function::<W>::whether_asked("WornCoversBipedSlot", covers_body_part).with(one(Number)),
        777 => Function::<W>::asked("GetInventoryValue", |world, question| {
            question.subject.map_or(0.0, |holder| world.worth(holder) as f32)
        }),
        _ => return None,
    })
}

fn about_item<W: Items>(id: u16) -> Option<Function<W>> {
    Some(match id {
        129 => Function::<W>::whether_asked("HasBeenRead", |world, question| {
            base_of_type(world, question, *b"BOOK").is_some_and(|book| world.is_read(book))
        }),
        487 => Function::<W>::whether_asked("IsCarryable", |world, question| {
            base_type(world, question.subject).is_some_and(|kind| world.is_carryable(kind))
        }),
        721 => Function::<W>::whether_asked("IsPoison", |world, question| {
            base(world, question.subject).is_some_and(|item| world.is_poison(item))
        }),
        749 => Function::<W>::whether_asked("ModdedItemHasKeyword", |world, question| {
            form(question, 0).is_some_and(|keyword| world.changed_item_has(keyword))
        })
        .with(one(Form))
        .without_subject(),
        787 => Function::<W>::asked("GetNoteType", |world, question| {
            base_of_type(world, question, *b"NOTE").map_or(-1.0, |note| world.kind_of_note(note).into())
        }),
        _ => return None,
    })
}

/// What the subject is one of, if that is of a type.
fn base_of_type(world: &impl Items, question: &Question<'_>, tag: [u8; 4]) -> Option<Link<Any>> {
    base(world, question.subject).filter(|_| base_type(world, question.subject) == Some(Tag(tag)))
}

/// The subject, if it can have anything in it.
fn holder(world: &impl Items, question: &Question<'_>) -> Option<ReferenceKey> {
    question.subject.filter(|&holder| world.can_hold_items(holder))
}

/// How many the subject has of an item, or of all in a list.
fn count(world: &impl Items, question: &Question<'_>) -> f32 {
    holder(world, question).map_or(0.0, |holder| count_of(world, holder, form(question, 0)))
}

fn count_of(world: &impl Items, holder: ReferenceKey, named: Option<Link<Any>>) -> f32 {
    let Some(named) = named else { return 0.0 };
    let found = world.items(holder).into_iter().filter(|&(item, _)| means(world, named, item));
    found.fold(0_u32, |sum, (_, count)| sum.wrapping_add(count)) as f32
}

fn count_labeled(world: &impl Items, question: &Question<'_>, among: Among) -> f32 {
    let asked = holder(world, question).zip(form(question, 0));
    asked.map_or(0.0, |(holder, keyword)| world.count_labeled(holder, keyword, among) as f32)
}

/// The condition names a keyword, or a list of which any counts.
fn wears_labeled(world: &impl Items, question: &Question<'_>) -> bool {
    let Some((whose, named)) = question.subject.zip(form(question, 0)) else { return false };
    let wears = |keyword: Link<Any>| world.wears_labeled(whose, Link::new(keyword.id));
    if world.type_of(named) == Some(Tag(*b"FLST")) {
        let is_keyword = |&form: &Link<Any>| world.type_of(form) == Some(Tag(*b"KYWD"));
        world.forms_in(named).into_iter().filter(is_keyword).any(wears)
    } else {
        wears(named)
    }
}

/// The condition may have the number of the part of the body as the editor shows it, from 30, or from 0.
fn covers_body_part(world: &impl Items, question: &Question<'_>) -> bool {
    const FIRST: u32 = 30;

    let part = number(question, 0);
    let part = part.checked_sub(FIRST).unwrap_or(part);
    subject(world, question)
        .is_some_and(|actor| world.worn_armor(actor).into_iter().any(|armor| world.covers(armor, part)))
}
