//! What people take from their templates.
//!
//! Most people of the game only say how they differ from another one, or from a list of which one is chosen for each
//! that appears.

use std::collections::{HashMap, HashSet};

use f4_core::{name::Name, random::Random};

use crate::{
    Any, Form, FormId, Forms, Link,
    class::Properties,
    draw::{Conditions, Draw},
    leveled::LeveledCharacter,
    person::{Attacks, Person, PersonStats},
};

/// A part of a person that can come from a template.
///
/// The order is that of [`Templates::parts`](crate::person::Templates::parts) and of the bits of
/// [`PersonStats::from_templates`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Race, looks, voice, sounds and what remains of the person.
    Traits,
    /// Class, level and actor values.
    Stats,
    /// The factions.
    Factions,
    /// Spells and perks.
    Spells,
    /// How the person behaves and fights.
    Behavior,
    /// What the person does over the day.
    Packages,
    /// Not used.
    Model,
    /// Names, and flags such as whether the person can die.
    Basics,
    /// What the person has and wears.
    Contents,
    /// The scripts, which the game takes when somebody appears and not with the others.
    Scripts,
    /// Lists of packages for special moments.
    SpecialPackages,
    /// The attacks.
    Attacks,
    /// The labels.
    Keywords,
}

impl Part {
    /// How many there are.
    pub const COUNT: usize = 13;

    /// Those that are taken, in the order of the original. It matters if a template is missing, as then the one before
    /// is used.
    const TAKEN: [Self; 11] = [
        Self::Contents,
        Self::Basics,
        Self::Traits,
        Self::Keywords,
        Self::Stats,
        Self::Factions,
        Self::Spells,
        Self::Behavior,
        Self::Packages,
        Self::SpecialPackages,
        Self::Attacks,
    ];
    /// All of them, in order.
    const ALL: [Self; Self::COUNT] = [
        Self::Traits,
        Self::Stats,
        Self::Factions,
        Self::Spells,
        Self::Behavior,
        Self::Packages,
        Self::Model,
        Self::Basics,
        Self::Contents,
        Self::Scripts,
        Self::SpecialPackages,
        Self::Attacks,
        Self::Keywords,
    ];

    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// The flags that come with [`Part::Basics`].
const BASIC_FLAGS: u32 = 0x90_284a;
/// The flags that come with [`Part::Traits`].
const TRAIT_FLAGS: u32 = PersonStats::IS_FEMALE | PersonStats::HAS_OPPOSITE_ANIMATIONS;
/// The flags that come with [`Part::Stats`].
const STAT_FLAGS: u32 =
    PersonStats::DEPENDS_ON_PLAYER | PersonStats::HAS_AUTOMATIC_STATS | PersonStats::HAS_OWN_BLEEDOUT;

/// The actor values of a person about whom no file says anything.
const EMPTY_PROPERTIES: [(&str, f32); 10] = [
    ("Strength", 0.0),
    ("Perception", 0.0),
    ("Endurance", 0.0),
    ("Charisma", 0.0),
    ("Intelligence", 0.0),
    ("Agility", 0.0),
    ("Luck", 0.0),
    ("Health", 0.0),
    ("ActionPoints", 0.0),
    ("SpeedMult", 100.0),
];

/// The templates that were chosen for somebody who appears, for each [`Part`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    /// The people. Nothing if the person has no template for a part, or if nothing was found.
    pub people: [Option<FormId>; Part::COUNT],
    /// What the parts of the body depend on, if the traits come from a list.
    pub conditions: Conditions,
}

/// How templates for somebody are chosen.
#[derive(Clone, Copy)]
pub struct Choice<'a, 'f> {
    /// What the dice depend on. The level of the player is no limit here.
    pub draw: &'a Draw<'f>,
    /// The level of who appears. [`Challenge`](crate::draw::Challenge) gives it, and [`Draw::levels`].
    pub level: u16,
    /// Whether it is a legendary one, whose templates all come from [`legendary`](crate::person::Templates::legendary).
    pub is_legendary: bool,
    /// The person for lists that give none (the default object `FallBackLeveledActorBase`).
    pub fallback: Option<FormId>,
}

/// A template of a person.
enum Source<'a> {
    Person(&'a Form<Person>),
    List(Link<LeveledCharacter>),
}

/// The people of the game with what they take from their templates.
#[derive(Debug)]
pub struct People<'a> {
    forms: &'a Forms,
    /// Those with templates.
    complete: HashMap<FormId, Form<Person>>,
    /// Who takes the place of a template that is missing.
    nobody: Form<Person>,
}

impl<'a> People<'a> {
    /// Gives all people what comes from their templates, as far as those are people.
    ///
    /// Who is a template of his own, by way of others, takes what they had before. The original would never end.
    /// Health and action points that follow from class and level are not calculated anew.
    pub fn new(forms: &'a Forms) -> Self {
        let mut nobody = Form::<Person>::default();
        let values = EMPTY_PROPERTIES.into_iter().filter_map(|(name, value)| {
            let id = forms.named(Name::new(name))?;
            Some((Link::new(id), value))
        });
        nobody.data.properties = Properties(values.collect());
        // The original takes the first ones that it has read.
        nobody.data.race = forms.races.iter().next().map(|race| Link::new(race.id));
        nobody.data.class = forms.classes.iter().next().map(|class| Link::new(class.id));
        let mut people = Self { forms, complete: HashMap::new(), nobody };
        let mut open = HashSet::new();
        for person in &forms.people {
            people.complete(person, &mut open);
        }
        people
    }

    /// The person with this number.
    pub fn get(&self, id: FormId) -> Option<&Form<Person>> {
        self.complete.get(&id).or_else(|| self.forms.people.get(id))
    }

    /// Chooses people from the leveled lists that somebody has as templates.
    ///
    /// Gives nothing if there are no such lists. Then the person can appear as is.
    pub fn choose(&self, person: &Person, choice: Choice<'_, '_>, random: &mut Random) -> Option<Chosen> {
        let templates = &person.templates;
        let lists = [templates.base].into_iter().chain(templates.parts.into_iter().flatten());
        let has_list = lists.flatten().any(|link| matches!(self.source(link), Some(Source::List(_))));
        if person.stats.from_templates == 0 || !has_list {
            return None;
        }
        let legendary = templates.legendary.filter(|_| choice.is_legendary);
        let is_each_anew = person.stats.flags & PersonStats::CHOOSES_FOR_EACH_PART != 0;
        let draw = Draw { is_limited_to_player: false, ..*choice.draw };
        let mut known = HashMap::new();
        let mut chosen = Chosen::default();
        for (part, place) in Part::ALL.into_iter().zip(&mut chosen.people) {
            let source = legendary.and_then(|link| self.source(link)).or_else(|| self.template(person, part));
            let list = match source {
                Some(Source::List(list)) => list.id,
                Some(Source::Person(person)) => {
                    *place = Some(person.id);
                    continue;
                }
                None => continue,
            };
            if let Some(&same) = known.get(&list) {
                *place = same;
                continue;
            }
            let taken = draw.take(list, choice.level, 1, random);
            let first = taken.into_iter().next();
            let found = first.as_ref().map(|first| first.form).filter(|id| self.forms.people.get(*id).is_some());
            *place = found.or(choice.fallback);
            if !is_each_anew && place.is_some() {
                known.insert(list, *place);
            }
            if let (Part::Traits, Some(first)) = (part, first) {
                chosen.conditions = first.conditions;
            }
        }
        Some(chosen)
    }

    /// Makes the person who appears, with the templates that were chosen.
    ///
    /// The number is still that of `person`.
    pub fn appear(&self, person: &Form<Person>, chosen: &Chosen) -> Form<Person> {
        let mut new = person.clone();
        new.data.looks.face_of = Some(Link::new(person.id));
        // This copies the list of items once more, see below.
        new.data.contents.items.reverse();
        // The original forgets these, and only has the first two again if the traits are from a template.
        (new.bounds, new.sound_tags) = (None, None);
        new.data.activate_text = None;
        self.take_parts(&mut new, Some(chosen));
        new
    }

    /// Completes a person, after the templates.
    fn complete(&mut self, person: &Form<Person>, open: &mut HashSet<FormId>) {
        let templates = &person.data.templates;
        let all = || [templates.base].into_iter().chain(templates.parts.into_iter().flatten()).flatten();
        let from_templates = person.data.stats.from_templates;
        if from_templates == 0
            || from_templates & PersonStats::IS_COMPLETE != 0
            || all().all(|link| self.source(link).is_none())
            || self.complete.contains_key(&person.id)
            || !open.insert(person.id)
        {
            return;
        }
        let forms = self.forms;
        for template in all().filter_map(|link| forms.people.get(link.id)) {
            self.complete(template, open);
        }
        let mut new = person.clone();
        self.take_parts(&mut new, None);
        self.complete.insert(person.id, new);
    }

    /// What a link to a template leads to.
    fn source(&self, link: Link<Any>) -> Option<Source<'_>> {
        if let Some(person) = self.get(link.id) {
            return Some(Source::Person(person));
        }
        self.forms.leveled_characters.get(link.id).map(|list| Source::List(Link::new(list.id)))
    }

    /// The template for a part, if the person takes that from one.
    fn template(&self, person: &Person, part: Part) -> Option<Source<'_>> {
        if person.stats.from_templates & part.bit() == 0 {
            return None;
        }
        let own = person.templates.parts.and_then(|parts| parts[part as usize]);
        own.and_then(|link| self.source(link)).or_else(|| self.source(person.templates.base?))
    }

    /// The list from which a part comes, maybe by way of other people.
    fn list_for(&self, person: &Person, part: Part) -> Option<Link<LeveledCharacter>> {
        let mut source = self.template(person, part)?;
        // Not more often than there are people, as their templates may lead in a circle.
        for _ in 0..=self.forms.people.len() {
            match source {
                Source::List(list) => return Some(list),
                Source::Person(person) => source = self.template(&person.data, part)?,
            }
        }
        None
    }

    fn take_parts(&self, person: &mut Form<Person>, chosen: Option<&Chosen>) {
        let mut last = None;
        for part in Part::TAKEN {
            if let Some(Source::Person(template)) = self.template(&person.data, part) {
                last = Some(template);
            }
            if let Some(template) = chosen.and_then(|chosen| self.get(chosen.people[part as usize]?)) {
                last = Some(template);
            }
            let is_taken = person.data.stats.from_templates & part.bit() != 0;
            if is_taken {
                take_part(person, part, last.unwrap_or(&self.nobody));
                if part == Part::Attacks {
                    person.data.attacks = attacks(&person.data, last);
                }
            }
            if part == Part::Traits && person.data.sounds.is_none() && person.data.sounds_of.is_none() {
                take_sounds(&mut person.data, &last.unwrap_or(&self.nobody).data);
            }
        }
        // So that the lists of others are known when this person appears.
        for part in Part::ALL {
            if let Some(list) = self.list_for(&person.data, part) {
                person.data.templates.parts.get_or_insert_default()[part as usize] = Some(Link::new(list.id));
            }
        }
    }
}

/// Takes all that belongs to a part, but for attacks.
fn take_part(person: &mut Form<Person>, part: Part, template: &Form<Person>) {
    let (new, old) = (&mut person.data, &template.data);
    match part {
        Part::Contents => {
            new.contents = old.contents.clone();
            // The original fills its list from the end. What dice give for the items depends on their order.
            new.contents.items.reverse();
            new.power_armor = old.power_armor;
            new.outfit = old.outfit;
            new.sleep_outfit = old.sleep_outfit;
            new.stats.shown_weapons = old.stats.shown_weapons;
        }
        Part::Basics => {
            new.title.clone_from(&old.title);
            new.short_title.clone_from(&old.short_title);
            new.terminal = old.terminal;
            take_flags(new, old, BASIC_FLAGS);
        }
        Part::Traits => {
            take_traits(new, old, template.id);
            person.bounds = template.bounds;
            person.sound_tags = template.sound_tags;
            person.templates.clone_from(&template.templates);
        }
        Part::Keywords => new.keywords.clone_from(&old.keywords),
        Part::Stats => {
            new.class = old.class;
            new.properties.clone_from(&old.properties);
            take_flags(new, old, STAT_FLAGS);
            if new.stats.flags & PersonStats::DEPENDS_ON_PLAYER != 0 {
                new.stats.flags |= PersonStats::HAS_AUTOMATIC_STATS;
            }
            let (new, old) = (&mut new.stats, &old.stats);
            new.level = old.level;
            new.least_level = old.least_level;
            new.highest_level = old.highest_level;
            new.experience = old.experience;
            new.bleedout = old.bleedout;
        }
        Part::Factions => {
            new.factions.clone_from(&old.factions);
            new.crime_faction = old.crime_faction;
        }
        Part::Spells => {
            new.spells.clone_from(&old.spells);
            new.perks.clone_from(&old.perks);
        }
        Part::Behavior => {
            new.behavior = old.behavior;
            new.combat_style = old.combat_style;
            new.gifts = old.gifts;
        }
        Part::Packages => new.packages.clone_from(&old.packages),
        Part::SpecialPackages => new.special_packages = old.special_packages,
        Part::Attacks | Part::Model | Part::Scripts => {}
    }
}

fn take_flags(new: &mut Person, old: &Person, flags: u32) {
    new.stats.flags = new.stats.flags & !flags | old.stats.flags & flags;
}

fn take_traits(new: &mut Person, old: &Person, id: FormId) {
    new.death_items = old.death_items;
    new.voice = old.voice;
    take_flags(new, old, TRAIT_FLAGS);
    new.race = old.race;
    new.skin = old.skin;
    new.far_skin = old.far_skin;
    new.stats.far_distance = old.stats.far_distance;
    new.destructible.clone_from(&old.destructible);
    take_sounds(new, old);
    new.loudness = old.loudness;
    // The original forgets these two.
    let (body_shapes, face_bones_factor) = (new.looks.body_shapes, new.looks.face_bones_factor);
    new.looks.clone_from(&old.looks);
    (new.looks.body_shapes, new.looks.face_bones_factor) = (body_shapes, face_bones_factor);
    new.looks.face_of = id.link();
    new.attach_points.clone_from(&old.attach_points);
}

fn take_sounds(new: &mut Person, old: &Person) {
    new.sounds.clone_from(&old.sounds);
    new.sounds_of = old.sounds_of;
    take_flags(new, old, PersonStats::HAS_OWN_SOUNDS);
}

/// The attacks that a person has from a template, which may be those of its race.
fn attacks(person: &Person, template: Option<&Form<Person>>) -> Attacks {
    let mut attacks = template.map(|template| template.data.attacks.clone()).unwrap_or_default();
    if let Some(template) = template
        && attacks == Attacks::default()
        && template.data.race != person.race
    {
        attacks.default_race = template.data.race;
    }
    attacks
}
