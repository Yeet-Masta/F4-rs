//! What makes an item another one than its base says, in the world and in a container.

use f4_core::name::Name;
use f4_forms::{
    Any, FormId, Link,
    magic::{Enchantment, Ingestible},
    message::Message,
    quest::Quest,
};

use crate::{
    ReferenceKey, References,
    tags::{self, Tag},
};
use f4_save::ObjectChanges;

/// What a single item, or a pile of the same ones, has of its own.
///
/// A reference has at most one of these, and something that lies in a container has one for each pile. Its
/// modifications will come with the slice about them.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    count: i16,
    health: Option<f32>,
    /// How many rounds are in it, if somebody filled or emptied it.
    pub rounds: Option<u32>,
    /// How much its enchantment can still do, if not all.
    pub charge: Option<f32>,
    /// For how many more seconds it burns.
    pub time_left: Option<f32>,
    /// What it is poisoned with, and for how many hits.
    pub poison: Option<(Link<Ingestible>, u32)>,
    /// An enchantment that its base does not have, and how much that can do.
    pub enchantment: Option<(Link<Enchantment>, u16)>,
    /// The leveled list that it comes from.
    pub leveled_list: Option<FormId>,
    /// The outfit that it belongs to.
    pub outfit: Option<FormId>,
    /// The key for using it at once, or -1 for a favorite without one.
    pub favorite_key: Option<i8>,
    /// Whether whoever has it may not wear it.
    pub is_not_to_wear: bool,
    /// Whether whoever has it has to wear it.
    pub is_to_wear: bool,
    /// Another name than that of its base.
    pub name: Option<GivenName>,
}

impl Default for Item {
    /// One item that is as its base says.
    fn default() -> Self {
        Self {
            count: 1,
            health: None,
            rounds: None,
            charge: None,
            time_left: None,
            poison: None,
            enchantment: None,
            leveled_list: None,
            outfit: None,
            favorite_key: None,
            is_not_to_wear: false,
            is_to_wear: false,
            name: None,
        }
    }
}

impl Item {
    /// How many there are.
    ///
    /// More than 32,767 count as less than none, as in the original.
    pub fn count(&self) -> i16 {
        self.count
    }

    /// Makes it so many. None at all counts as one, so whoever takes the last one has to remove the item.
    pub fn set_count(&mut self, count: i16) {
        self.count = if count == 0 { 1 } else { count };
    }

    /// What part of its health is left, if it ever was anything but all. Some items have more than all.
    pub fn health(&self) -> Option<f32> {
        self.health
    }

    /// Leaves it this part of its health. Both 1 and -1 stand for an item that has nothing of its own here.
    pub fn set_health(&mut self, health: f32) {
        self.health = Some(health).filter(|health| ![1.0, -1.0].contains(health));
    }

    /// How many points of health it has, if one like it has `full`, or nothing if such things have no health.
    pub fn health_points(&self, full: u32) -> Option<f32> {
        (full != 0).then(|| full as f32 * self.health.unwrap_or(1.0))
    }

    /// Leaves it so many points of health, if one like it has `full`. Does nothing if such things have no health.
    pub fn set_health_points(&mut self, points: f32, full: u32) {
        if full != 0 {
            self.set_health(points / full as f32);
        }
    }

    /// Whether nothing is left of its health.
    pub fn is_broken(&self) -> bool {
        self.health.is_some_and(|health| health <= 0.0)
    }

    /// Whether a part of its health is gone.
    pub fn is_damaged(&self) -> bool {
        self.health.is_some_and(|health| health < 1.0)
    }

    /// Gives it a name that somebody wrote.
    ///
    /// Nothing happens without a name, or if a quest or a message gave it one.
    pub fn rename(&mut self, name: &str) {
        let is_free =
            self.name.as_ref().is_none_or(|old| matches!(old.source, NameSource::Written(_) | NameSource::Base));
        if !name.is_empty() && is_free {
            self.name.get_or_insert_default().source = NameSource::Written(name.to_owned());
        }
    }
}

/// Another name for an item than that of its base.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GivenName {
    /// Where the name comes from.
    pub source: NameSource,
    /// What the quest gives, if the name is that of a quest: the running one that counts for the tags of its text.
    pub quest: Option<(Link<Quest>, u32)>,
    /// Forms for `<Token.Member=Label>` in the text, by label.
    pub tokens: Vec<(Name, Link<Any>)>,
}

/// Where a [`GivenName`] comes from.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum NameSource {
    /// From its base. Only the tags in it are replaced.
    #[default]
    Base,
    /// Somebody wrote it.
    Written(String),
    /// From the title of a message, where `<BaseName>` stands for the name of its base.
    Message(Link<Message>),
}

impl GivenName {
    /// The form for a label, whose case does not matter.
    pub fn token(&self, label: Name) -> Option<Link<Any>> {
        self.tokens.iter().find(|(known, _)| *known == label).map(|&(_, form)| form)
    }

    /// Lets a label stand for a form.
    pub fn set_token(&mut self, label: Name, form: Link<Any>) {
        match self.tokens.iter_mut().find(|(known, _)| *known == label) {
            Some((_, old)) => *old = form,
            None => self.tokens.push((label, form)),
        }
    }

    /// The name as menus show it, except for the tags of quests and [tokens](Self::tokens): what those stand for, other
    /// parts of the game know. [`tags::replace`] puts that in, for the quest first.
    ///
    /// `message_title` finds the title of the message that the name comes from.
    pub fn text<'a>(
        &'a self,
        base_name: &'a str,
        message_title: impl FnOnce(Link<Message>) -> Option<&'a str>,
    ) -> String {
        match &self.source {
            NameSource::Base => base_name.to_owned(),
            NameSource::Written(name) => name.clone(),
            &NameSource::Message(message) => {
                let is_base = |tag: Tag<'_>| !base_name.is_empty() && tag.name.eq_ignore_ascii_case("BaseName");
                tags::replace(message_title(message).unwrap_or_default(), |tag| {
                    is_base(tag).then_some(base_name.into())
                })
            }
        }
    }
}

impl References {
    /// How many items a reference stands for.
    pub fn count(&self, key: ReferenceKey) -> i16 {
        self.extra.items.get(key).map_or(1, Item::count)
    }

    /// What a reference has of its own as an item, to change it. Notes that it has to be saved.
    pub fn item_mut(&mut self, key: ReferenceKey) -> Option<&mut Item> {
        self.get_mut(key)?.note_change(ObjectChanges::ITEM);
        Some(self.extra.items.entry(key)?.or_default())
    }
}
