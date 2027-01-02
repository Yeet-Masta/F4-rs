//! Texts of quests, with names and numbers in them.
//!
//! A text can have tags: `<Alias=Victim>` is the name of whom the alias `Victim` stands for, `<Global=Payment>` the value of
//! a variable, and `<Relationship.Player=Victim>` what somebody is to the player. What a quest began with stays in its
//! texts, also when the quest has ended and begins anew with somebody else. So each time has texts of its own.

use f4_core::name::Name;
use f4_forms::{
    FormId, Forms,
    alias::{Alias, AliasKind},
    quest::Quest,
};

use super::{
    Quests, State, Surroundings,
    flags::AliasFlags,
    state::{objective_place, stage_place},
    without_fraction,
    world::{PLAYER_PERSON, World},
};

/// The texts of a quest: one for each time that it began and that is still needed.
#[derive(Clone, Debug, Default)]
pub struct Texts {
    instance: u32,
    all: Vec<TextData>,
}

/// What the texts of a quest say that began once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextData {
    /// Which time it is.
    instance: u32,
    /// The forms whose names stand for aliases, by the number of the alias.
    names: Vec<(u32, FormId)>,
    /// The values of variables.
    values: Vec<(FormId, f32)>,
    /// The stage and its entry that the journal shows.
    pub(super) entry: (u16, u8),
}

impl Texts {
    /// Which time it is that the quest goes on, from 1.
    pub fn instance(&self) -> u32 {
        self.instance
    }

    /// What the texts of a certain time say.
    pub fn get(&self, instance: u32) -> Option<&TextData> {
        self.all.iter().find(|text| text.instance == instance)
    }

    pub(super) fn current_mut(&mut self) -> Option<&mut TextData> {
        self.all.iter_mut().find(|text| text.instance == self.instance)
    }

    /// Throws away what the texts say now.
    pub(super) fn forget_current(&mut self) {
        if let Some(place) = self.all.iter().position(|text| text.instance == self.instance) {
            self.all.remove(place);
        }
    }
}

impl TextData {
    /// The form whose name stands for an alias.
    pub fn name(&self, alias: u32) -> Option<FormId> {
        self.names.iter().find(|name| name.0 == alias).map(|name| name.1)
    }

    /// The forms whose names stand for aliases, by the number of the alias.
    pub fn names(&self) -> &[(u32, FormId)] {
        &self.names
    }

    /// The variables that the texts know, with their values.
    pub fn values(&self) -> &[(FormId, f32)] {
        &self.values
    }

    /// The stage and which of its entries the journal shows.
    pub fn entry(&self) -> (u16, u8) {
        self.entry
    }

    /// The value that the texts have for a variable.
    pub fn value(&self, variable: FormId) -> Option<f32> {
        self.values.iter().find(|value| value.0 == variable).map(|value| value.1)
    }

    /// Lets a form stand for an alias. A name that is there can become none, but none is not added.
    pub(super) fn set_name(&mut self, alias: u32, form: Option<FormId>) {
        match (self.names.iter_mut().find(|name| name.0 == alias), form) {
            (Some(name), form) => name.1 = form.unwrap_or_default(),
            (None, Some(form)) => self.names.push((alias, form)),
            (None, None) => {}
        }
    }
}

impl State {
    /// What the texts of the quest say.
    pub fn texts(&self) -> &Texts {
        &self.texts
    }

    /// The form whose name stands for an alias.
    pub(super) fn form_with_name(&self, record: &Quest, alias: &Alias, world: &dyn World) -> Option<FormId> {
        match alias.kind {
            AliasKind::Location => self.place(alias.number),
            AliasKind::Reference | AliasKind::References(_) => {
                self.reference(record, alias.number).and_then(|reference| world.named_form(reference))
            }
        }
    }

    /// Writes down the names and values for the time that begins now. A quest without any of them, and without entries
    /// for the journal, goes on with those from before.
    pub(super) fn collect_texts(&mut self, record: &Quest, world: &dyn World) {
        let stores = |alias: &&Alias| AliasFlags::from_bits_retain(alias.flags).contains(AliasFlags::STORES_NAME);
        let aliases: Vec<_> = record.aliases.iter().filter(stores).collect();
        let has_entry = record.stages.iter().flat_map(|stage| &stage.entries).any(|entry| entry.text.is_some());
        if aliases.is_empty() && record.text_globals.is_empty() && !has_entry {
            return;
        }
        let name = |alias: &&Alias| Some((alias.number, self.form_with_name(record, alias, world)?));
        let names = aliases.iter().filter_map(name).collect();
        let values = record.text_globals.iter().map(|variable| (variable.id, world.global(variable.id))).collect();
        self.texts.instance += 1;
        self.texts.all.push(TextData { instance: self.texts.instance, names, values, entry: (0, 0) });
    }
}

impl Quests {
    /// Lets the texts of a quest say the value that a variable has now. Says whether they had one before.
    pub fn update_value(&mut self, quest: FormId, variable: FormId, with: &Surroundings<'_>) -> bool {
        let Some((state, record)) = self.both(quest, with.forms) else { return false };
        let Some(text) = state.texts.current_mut() else { return false };
        let value = with.world.global(variable);
        let known = text.values.iter_mut().find(|known| known.0 == variable);
        let is_known = known.is_some();
        if let Some(known) = known {
            known.1 = value;
        } else if record.data.text_globals.iter().any(|global| global.id == variable) {
            text.values.push((variable, value));
        }
        self.requests.push(super::Request::NamesChanged(quest));
        is_known
    }

    /// The entry of the journal that stands for how far a quest was at a certain [time](Texts::instance).
    pub fn journal_text(&self, quest: FormId, instance: u32, with: &Surroundings<'_>) -> Option<String> {
        let record = &with.forms.quests.get(quest)?.data;
        let (stage, entry) = self.get(quest)?.texts.get(instance)?.entry;
        let stage = &record.stages[stage_place(record, stage)?];
        let text = stage.entries.get(usize::from(entry)).and_then(|entry| entry.text.as_deref());
        Some(self.complete_text(text.unwrap_or_default(), quest, instance, with))
    }

    /// The text of an objective at a certain [time](Texts::instance).
    pub fn objective_text(
        &self,
        quest: FormId,
        objective: u16,
        instance: u32,
        with: &Surroundings<'_>,
    ) -> Option<String> {
        let record = &with.forms.quests.get(quest)?.data;
        let text = record.objectives[objective_place(record, objective)?].text.as_deref();
        Some(self.complete_text(text.unwrap_or_default(), quest, instance, with))
    }

    /// A text of a quest with names and values for its tags.
    pub fn complete_text(&self, text: &str, quest: FormId, instance: u32, with: &Surroundings<'_>) -> String {
        let Some((state, record)) = self.get(quest).zip(with.forms.quests.get(quest)) else { return text.to_owned() };
        let words = Words {
            state,
            record: &record.data,
            data: state.texts.get(instance),
            forms: with.forms,
            world: with.world,
        };
        replace_tags(text, |tag| words.for_tag(tag))
    }
}

/// What is between `<` and `>`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tag<'a> {
    name: &'a str,
    /// What follows a dot.
    member: Option<&'a str>,
    /// What follows an equals sign.
    label: Option<&'a str>,
}

impl<'a> Tag<'a> {
    fn new(text: &'a str) -> Self {
        let (dot, equals) = (text.find('.'), text.find('='));
        let part = |start: Option<usize>, other: Option<usize>| {
            let start = start?;
            let end = other.filter(|&other| other > start).unwrap_or(text.len());
            Some(&text[start + 1..end])
        };
        let end = dot.into_iter().chain(equals).min().unwrap_or(text.len());
        Self { name: &text[..end], member: part(dot, equals), label: part(equals, dot) }
    }
}

/// Puts words in place of tags. A tag without one stays. `Cap` in a tag makes the first letter a capital one.
fn replace_tags(text: &str, word: impl Fn(&Tag<'_>) -> Option<String>) -> String {
    const CAPITAL: &str = "Cap";

    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, from_tag)) = rest.split_once('<') {
        result.push_str(before);
        let Some((inside, after)) = from_tag.split_once('>') else {
            result.push('<');
            rest = from_tag;
            continue;
        };
        let mut tag = Tag::new(inside);
        let capital = tag.member.and_then(|member| member.find(CAPITAL));
        if let Some((member, place)) = tag.member.zip(capital) {
            tag.member = Some(&member[..place]);
        }
        if let Some(word) = word(&tag) {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) if capital.is_some() => {
                    result.push(first.to_ascii_uppercase());
                    result.push_str(letters.as_str());
                }
                _ => result.push_str(&word),
            }
            rest = after;
        } else {
            result.push('<');
            // The original cuts the text off at this `Cap`, as it forgets to put back what it wrote there.
            let cut = capital.zip(inside.find('.')).map(|(place, dot)| dot + 1 + place);
            rest = cut.map_or(from_tag, |cut| &from_tag[..cut]);
        }
    }
    result.push_str(rest);
    result
}

/// Finds words for the tags in the texts of a quest.
struct Words<'a> {
    state: &'a State,
    record: &'a Quest,
    data: Option<&'a TextData>,
    forms: &'a Forms,
    world: &'a dyn World,
}

impl Words<'_> {
    /// The words for a tag, or nothing if this is not one of those that quests know.
    fn for_tag(&self, tag: &Tag<'_>) -> Option<String> {
        /// `sInvalidTagString`: what stands for a tag that says nothing.
        const NOTHING: &str = "[...]";

        let label = tag.label?;
        let is = |name: &str| tag.name.eq_ignore_ascii_case(name);
        let words = match tag.member {
            _ if is("Alias") => self.for_alias(tag.member, label),
            _ if is("Global") => self.for_variable(tag.member, label),
            Some(other) if is("Relationship") => self.for_relationship(other, label),
            _ => return None,
        };
        Some(words.unwrap_or_else(|| NOTHING.to_owned()))
    }

    fn alias(&self, name: &str) -> Option<&Alias> {
        let has_name = |alias: &&Alias| alias.name.as_ref().is_some_and(|found| found.eq_ignore_ascii_case(name));
        self.record.aliases.iter().find(has_name)
    }

    /// The form whose name stands for an alias or for the player, with the alias.
    fn form(&self, name: &str) -> (Option<FormId>, Option<&Alias>) {
        if is_player(name) {
            return (Some(PLAYER_PERSON), None);
        }
        let alias = self.data.and_then(|_| self.alias(name));
        let form = alias.zip(self.data).and_then(|(alias, data)| data.name(alias.number));
        (form.filter(|&form| form != FormId::default()), alias)
    }

    fn for_alias(&self, member: Option<&str>, name: &str) -> Option<String> {
        let (form, alias) = self.form(name);
        let alias = alias.filter(|alias| alias.kind != AliasKind::Location);
        let special = match (member, alias) {
            (None, Some(alias)) => {
                let message = alias.gifts.name.and_then(|message| self.forms.get(message));
                message.map(|message| replace_tags(&self.world.name_from(&message.data, form), |tag| self.for_tag(tag)))
            }
            (Some(member), Some(alias)) if member.eq_ignore_ascii_case("CurrentName") => {
                let reference = self.state.reference(self.record, alias.number);
                reference.and_then(|reference| self.world.name_now(reference))
            }
            _ => None,
        };
        special.or_else(|| self.world.text_of(form?, member.unwrap_or_default()))
    }

    fn for_variable(&self, member: Option<&str>, name: &str) -> Option<String> {
        /// Numbers that are this close above a whole one are shown without a fraction.
        const NEARLY_WHOLE: f32 = 0.001;

        let variable = self.forms.named(Name::new(name)).filter(|&id| self.forms.globals.get(id).is_some())?;
        let value = self.data?.value(variable)?;
        Some(match member {
            Some(member) => self.world.date(member, value).unwrap_or_default(),
            None if value - value.floor() < NEARLY_WHOLE => without_fraction(value.floor()).to_string(),
            None => format!("{value:.2}"),
        })
    }

    fn for_relationship(&self, first: &str, second: &str) -> Option<String> {
        self.world.relationship(self.form(first).0?, self.form(second).0?)
    }
}

fn is_player(name: &str) -> bool {
    name.eq_ignore_ascii_case("Player")
}
