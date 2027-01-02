//! What works on the player: food, drugs, what they wear, diseases and so on, by what each comes from.

use std::{borrow::Cow, collections::HashMap};

use f4_core::name::Name;
use f4_forms::{
    FormId,
    magic::{AppliedEffect, Archetype, MagicEffect},
};

use super::{EffectChange, Person, create, shown, strength::own_strength, value};
use crate::{
    items::Judge,
    movie::{Movie, Object},
    pipboy::data::{Entry, New, Tree},
};

/// Which effect it is, among all that work or worked on the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectKey(pub u32);

/// An effect that works on the player.
#[derive(Clone, Debug)]
pub struct LastingEffect<'a> {
    /// Which one.
    pub key: EffectKey,
    /// What it comes from, such as food.
    pub magic: FormId,
    /// The name of that.
    pub magic_title: &'a str,
    /// The kind of that, if it is one that the figure on the page shows.
    pub cause: Option<Cause>,
    /// The drug that it is an addiction to, if it is one.
    pub drug: Option<FormId>,
    /// Strength and duration, as that says.
    pub applied: &'a AppliedEffect,
    /// The effect.
    pub base: &'a MagicEffect,
    /// Whether its conditions are true.
    pub is_active: bool,
    /// Whether it was cast at once, as food is when one eats it, and not by a hand or by what one wears.
    pub is_instant: bool,
    /// The short name of the actor value that it changes, or nothing.
    pub label: Cow<'a, str>,
}

/// A cause of effects that one can see at the figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// A drug on which one can depend.
    AddictiveDrug,
    /// An addiction.
    Addiction,
}

impl LastingEffect<'_> {
    /// Whether menus do not show it, whatever it does.
    pub fn is_hidden(&self) -> bool {
        const IS_HIDDEN: u32 = 1 << 15;
        self.base.flags & IS_HIDDEN != 0
    }

    /// The number of the picture that the movie has for what it comes from. An addiction has the one of the drug.
    pub fn icon(&self, person: &impl Person) -> u32 {
        match self.cause {
            Some(Cause::Addiction) => self.drug.map_or(NO_ICON, |drug| person.magic_icon(drug)),
            Some(Cause::AddictiveDrug) | None => person.magic_icon(self.magic),
        }
    }

    /// Whether the list of effects has it, also while it is not active.
    pub fn is_listed(&self, person: &impl Person) -> bool {
        !self.is_hidden() && self.icon(person) != NO_ICON
    }

    /// Whether the player sees it now, if it lasts for so many seconds.
    pub fn is_shown(&self, seconds: f32) -> bool {
        let is_endless = self.base.flags & MagicEffect::HAS_NO_DURATION != 0;
        self.is_active && (!self.is_instant || seconds > 0.0 || is_endless)
    }
}

/// The number that stands for no picture.
pub const NO_ICON: u32 = 59;

/// The effects in the tree, in a list for each source of some.
#[derive(Debug)]
pub(super) struct Effects {
    /// The list with an object for each source.
    list: Entry,
    sources: HashMap<FormId, Source>,
    effects: HashMap<EffectKey, Shown>,
}

/// What the tree has for something that effects come from.
#[derive(Clone, Copy, Debug)]
struct Source {
    object: Entry,
    icon: Entry,
    /// The list of its effects.
    effects: Entry,
}

/// What the tree has for an effect.
#[derive(Clone, Copy, Debug)]
struct Shown {
    magic: FormId,
    object: Entry,
    is_shown: Entry,
}

/// Adds a member to an object of the tree.
fn insert(tree: &mut Tree, object: Entry, name: &str, new: impl Into<New>) -> Entry {
    tree.insert(object, Name::new(name), new)
}

impl Effects {
    /// Adds all that works on the player to the object of the tree for the player's state.
    pub fn new(tree: &mut Tree, stats: Entry, person: &impl Person) -> Self {
        let list = insert(tree, stats, "ActiveEffects", New::List);
        let mut effects = Self { list, sources: HashMap::new(), effects: HashMap::new() };
        for effect in person.effects() {
            effects.add_if_visible(tree, &effect, person);
        }
        effects
    }

    /// Takes over what happened to an effect.
    pub fn change(&mut self, tree: &mut Tree, key: EffectKey, change: EffectChange, person: &impl Person) {
        if change == EffectChange::Ended {
            self.remove(tree, key);
            return;
        }
        // What ended since then is not there any more, which the next news say.
        let all = person.effects();
        let Some(effect) = all.iter().find(|effect| effect.key == key) else { return };
        match self.effects.get(&key) {
            Some(shown) if change == EffectChange::Switched => {
                if !effect.is_listed(person) {
                    return;
                }
                if let Some(source) = self.sources.get(&effect.magic) {
                    tree.set(source.icon, effect.icon(person));
                }
                let [_, seconds] = person.effect(effect.magic, effect.applied, effect.base);
                tree.set(shown.is_shown, effect.is_shown(seconds));
            }
            _ => self.add_if_visible(tree, effect, person),
        }
    }

    fn add_if_visible(&mut self, tree: &mut Tree, effect: &LastingEffect<'_>, person: &impl Person) {
        if effect.is_listed(person) {
            self.add(tree, effect, person);
        }
    }

    fn add(&mut self, tree: &mut Tree, effect: &LastingEffect<'_>, person: &impl Person) {
        let list = self.list;
        let source = *self.sources.entry(effect.magic).or_insert_with(|| {
            let object = tree.push(list, New::Object);
            insert(tree, object, "Source", effect.magic_title);
            let icon = insert(tree, object, "Type", effect.icon(person));
            Source { object, icon, effects: insert(tree, object, "Effects", New::List) }
        });

        let object = tree.push(source.effects, New::Object);
        let [strength, seconds] = person.effect(effect.magic, effect.applied, effect.base);
        let label = Label::of(effect, person);
        if label.is_own_name {
            insert(tree, object, "CustomDesc", true);
        }
        insert(tree, object, "Name", &*label.text);
        insert(tree, object, "Value", strength);
        if effect.base.archetype != Some(Archetype::Stimpak) {
            insert(tree, object, "Duration", seconds);
        }
        insert(tree, object, "ShowAsPercent", label.is_in_percent);
        let is_shown = insert(tree, object, "IsActive", effect.is_shown(seconds));
        self.effects.insert(effect.key, Shown { magic: effect.magic, object, is_shown });
    }

    fn remove(&mut self, tree: &mut Tree, key: EffectKey) {
        let Some(shown) = self.effects.remove(&key) else { return };
        let Some(source) = self.sources.get(&shown.magic).copied() else { return };
        remove_item(tree, source.effects, shown.object);
        if tree.items(source.effects).is_empty() {
            remove_item(tree, self.list, source.object);
            self.sources.remove(&shown.magic);
        }
    }
}

fn remove_item(tree: &mut Tree, list: Entry, item: Entry) {
    if let Some(index) = tree.items(list).iter().position(|other| *other == item) {
        tree.remove_at(list, index);
    }
}

/// What stands in front of the strength of an effect.
struct Label<'a> {
    text: Cow<'a, str>,
    /// Whether the strength is so many percent.
    is_in_percent: bool,
    /// Whether nothing short is known, so that it is the name of the effect.
    is_own_name: bool,
}

impl<'a> Label<'a> {
    fn of(effect: &LastingEffect<'a>, judge: &impl Judge) -> Self {
        let mut text = effect.label.clone();
        let changes_experience = effect.base.value.is_some_and(|changed| changed.id == value::EXPERIENCE);
        let mut is_in_percent = effect.base.archetype == Some(Archetype::Stimpak) || changes_experience;
        if text.is_empty() && !is_in_percent {
            let description = judge.description(effect.applied, own_strength(effect.applied, effect.base));
            // Descriptions that begin so are the name of a number.
            is_in_percent = description.starts_with('%');
            if let Some(name) = description.strip_prefix(['$', '%']) {
                text = Cow::Owned(name.to_owned());
            }
        }
        let is_own_name = text.is_empty();
        if is_own_name {
            text = Cow::Borrowed(effect.base.title.as_deref().unwrap_or_default());
        }
        Self { text, is_in_percent, is_own_name }
    }
}

/// Makes the list of the movie with all effects that one sees, in the order of the tree.
pub(super) fn show(tree: &Tree, stats: Entry, info: &Object, movie: &mut dyn Movie) {
    let member = |object, name| tree.member(object, Name::new(name));
    let items = |object, name| member(object, name).map_or(&[][..], |list| tree.items(list));

    super::replace_items(movie, info, "ActiveEffects", |movie| {
        let mut sources = Vec::new();
        for &source in items(stats, "ActiveEffects") {
            let mut effects = Vec::new();
            for &effect in items(source, "Effects") {
                let value = |name| shown(tree, member(effect, name));
                if value("IsActive").is_true() {
                    effects.push(create(
                        movie,
                        [
                            ("text", value("Name")),
                            ("value", value("Value")),
                            ("duration", value("Duration")),
                            ("showAsPercent", value("ShowAsPercent")),
                            ("usesCustomDesc", value("CustomDesc")),
                        ],
                    ));
                }
            }
            if !effects.is_empty() {
                let effects = movie.create_array(&effects);
                let value = |name| shown(tree, member(source, name));
                sources.push(create(movie, [("text", value("Source")), ("type", value("Type")), ("effects", effects)]));
            }
        }
        sources
    });
}
