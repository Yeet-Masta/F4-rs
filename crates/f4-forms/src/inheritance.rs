//! People as they are in the game: with what they take from their race, their class and their templates.
//!
//! Most people of the game only say how they differ from another one, or from a list of which one is chosen for each
//! that appears.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    mem,
};

use f4_core::{name::Name, random::Random};

use crate::{
    Any, Form, FormId, Forms, Link,
    class::Properties,
    combat::CombatStyle,
    draw::{Challenge, ChallengeSettings, Conditions, Draw},
    legendary::{LegendaryOdds, LegendaryRules},
    leveled::LeveledCharacter,
    levels::{LevelSettings, LevelVariation, Place},
    person::{Attacks, Person, PersonStats},
    vitals::{KnownValues, VitalSettings},
};

/// A part of a person that can come from a template.
///
/// The order is that of [`Templates::parts`](crate::person::Templates::parts) and of the bits of
/// [`PersonStats::from_templates`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonPart {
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

impl PersonPart {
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

/// The templates that were chosen for somebody who appears, for each [`PersonPart`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    /// The people. Nothing if the person has no template for a part, or if nothing was found.
    pub people: [Option<FormId>; PersonPart::COUNT],
    /// What the parts of the body depend on, if the traits come from a list.
    pub conditions: Conditions,
}

/// How templates for somebody are chosen.
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a, 'f> {
    /// What the dice depend on. The level of the player is no limit here, and which entries can be taken follows from
    /// `difficulty`.
    pub draw: &'a Draw<'f>,
    /// Where the person appears.
    pub place: Place<'a>,
    /// Numbers for the level of the place.
    pub level_settings: &'a LevelSettings,
    /// [How hard the person was placed](crate::placed::PlacedPerson::level_choice).
    pub difficulty: Option<u32>,
    /// Numbers for that.
    pub challenge_settings: &'a ChallengeSettings,
    /// How likely it is a legendary one. Nothing for those who are dead already.
    pub legendary: Option<LegendaryRules<'a>>,
    /// The person for lists that give none (the default object `FallBackLeveledActorBase`).
    pub fallback: Option<FormId>,
}

/// What goes on from one who appears to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Encounters {
    /// Who is legendary.
    pub legendary: LegendaryOdds,
    /// How the levels differ.
    pub variation: LevelVariation,
}

impl Choice<'_, '_> {
    /// Takes something from a list, for the level that is next.
    fn take(
        &self,
        list: FormId,
        is_legendary: bool,
        variation: &mut LevelVariation,
        random: &mut Random,
    ) -> Option<(FormId, Conditions)> {
        let player_level = self.draw.player_level;
        let challenge = if is_legendary {
            Challenge::new(self.place.level(player_level, self.level_settings), None, self.challenge_settings)
        } else {
            let level = variation.next_level(self.place, player_level, self.level_settings);
            Challenge::new(level, self.difficulty, self.challenge_settings)
        };
        let draw = Draw { is_limited_to_player: false, levels: challenge.levels, ..*self.draw };
        let first = draw.take(list, challenge.level, 1, random).into_iter().next()?;
        Some((first.form, first.conditions))
    }
}

/// A template of a person.
#[derive(Debug)]
enum Source<'a> {
    Person(&'a Form<Person>),
    List(Link<LeveledCharacter>),
}

/// The people of the game with what they take from race, class and templates.
#[derive(Debug)]
pub struct People<'a> {
    forms: &'a Forms,
    complete: Cow<'a, CompletePeople>,
}

/// What [`People`] works out of all forms. It can be kept without them, and somebody in it can change.
#[derive(Clone, Debug, Default)]
pub struct CompletePeople {
    people: HashMap<FormId, Form<Person>>,
    /// Who takes the place of a template that is missing.
    nobody: Form<Person>,
    known_values: KnownValues,
    vital_settings: VitalSettings,
    /// How those fight who do not say it.
    default_style: Option<Link<CombatStyle>>,
}

impl CompletePeople {
    /// The person with this number.
    pub fn get(&self, id: FormId) -> Option<&Form<Person>> {
        self.people.get(&id)
    }

    /// The person with this number, to change what they are for everybody who is made from them.
    pub fn get_mut(&mut self, id: FormId) -> Option<&mut Form<Person>> {
        self.people.get_mut(&id)
    }

    /// Calculates health and action points anew for everybody who has automatic ones, after the player got to another
    /// level.
    pub fn follow_player(&mut self, player_level: u16, forms: &Forms) {
        let mut people = mem::take(&mut self.people);
        for person in people.values_mut() {
            self.take_vitals(person, player_level, forms);
        }
        self.people = people;
    }

    /// Calculates health and action points for somebody who has automatic ones.
    pub fn take_vitals(&self, person: &mut Form<Person>, player_level: u16, forms: &Forms) {
        let level = person.data.stats.level_beside(player_level);
        if let Some(vitals) = self.known_values.vitals(person, level, &self.vital_settings, forms) {
            (person.data.stats.health, person.data.stats.action_points) = (vitals.health, vitals.action_points);
        }
    }
}

impl<'a> People<'a> {
    /// Gives all people what comes from race and class, and then from their templates, as far as those are people.
    ///
    /// Who is a template of his own, by way of others, takes what they had before. The original would never end.
    /// `player_level` is for those whose level follows that of the player.
    pub fn new(forms: &'a Forms, player_level: u16, vital_settings: VitalSettings) -> Self {
        let default_style = forms.default_object_lists.iter().last().and_then(|objects| {
            let id = (*objects.data.forms.get(b"CSTY")?)?.id;
            forms.combat_styles.get(id).map(|style| Link::new(style.id))
        });
        let complete = CompletePeople {
            people: HashMap::new(),
            nobody: nobody(forms),
            known_values: KnownValues::new(forms),
            vital_settings,
            default_style,
        };
        let mut people = Self { forms, complete: Cow::Owned(complete) };
        let heads = forms.races.iter().flat_map(|race| &race.data.heads);
        let presets: HashSet<_> = heads.flat_map(|head| &head.presets).map(|person| person.id).collect();
        for person in &forms.people {
            let mut new = person.clone();
            if presets.contains(&person.id) {
                new.data.stats.flags |= PersonStats::HAS_OWN_FACE;
            }
            people.take_from_race_and_class(&mut new, player_level);
            people.complete.to_mut().people.insert(person.id, new);
        }
        let mut done = HashSet::new();
        for person in &forms.people {
            people.complete(person.id, player_level, &mut done);
        }
        people
    }

    /// The same people again, from what [`into_complete`](Self::into_complete) gave for the same forms.
    pub fn from_complete(forms: &'a Forms, complete: &'a CompletePeople) -> Self {
        Self { forms, complete: Cow::Borrowed(complete) }
    }

    /// What was worked out, without the forms.
    pub fn into_complete(self) -> CompletePeople {
        self.complete.into_owned()
    }

    /// Calculates health and action points anew for everybody who has automatic ones, after the player got to another
    /// level.
    pub fn follow_player(&mut self, player_level: u16) {
        self.complete.to_mut().follow_player(player_level, self.forms);
    }

    /// The person with this number.
    pub fn get(&self, id: FormId) -> Option<&Form<Person>> {
        self.complete.get(id)
    }

    /// Chooses people from the leveled lists that somebody has as templates.
    ///
    /// Gives nothing if there are no such lists. Then the person can appear as is. Otherwise, the dice can make it a
    /// legendary one, whose templates all come from [`legendary`](crate::person::Templates::legendary).
    pub fn choose(
        &self,
        person: &Person,
        choice: &Choice<'_, '_>,
        encounters: &mut Encounters,
        random: &mut Random,
    ) -> Option<Chosen> {
        let templates = &person.templates;
        let lists = [templates.base].into_iter().chain(templates.parts.into_iter().flatten());
        let has_list = lists.flatten().any(|link| matches!(self.source(link), Some(Source::List(_))));
        if person.stats.from_templates == 0 || !has_list {
            return None;
        }
        let legendary = templates.legendary.filter(|link| self.source(*link).is_some());
        let chance = templates.legendary_chance.and_then(choice.draw.globals);
        let is_legendary =
            choice.legendary.is_some_and(|rules| encounters.legendary.is_next(legendary.and(chance), rules, random));
        let legendary = legendary.filter(|_| is_legendary);
        let is_each_anew = person.stats.flags & PersonStats::CHOOSES_FOR_EACH_PART != 0;
        let mut known = HashMap::new();
        let mut chosen = Chosen::default();
        for (part, place) in PersonPart::ALL.into_iter().zip(&mut chosen.people) {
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
            let taken = choice.take(list, is_legendary, &mut encounters.variation, random);
            let found = taken.as_ref().map(|(form, _)| *form).filter(|id| self.forms.people.get(*id).is_some());
            *place = found.or(choice.fallback);
            if !is_each_anew && place.is_some() {
                known.insert(list, *place);
            }
            if let (PersonPart::Traits, Some((_, conditions))) = (part, taken) {
                chosen.conditions = conditions;
            }
        }
        Some(chosen)
    }

    /// Makes the person who appears, with the templates that were chosen.
    ///
    /// The number is still that of `person`. `player_level` is that of this moment.
    pub fn appear(&self, person: &Form<Person>, chosen: &Chosen, player_level: u16) -> Form<Person> {
        let mut new = person.clone();
        new.data.looks.face_of = Some(Link::new(person.id));
        // This copies the list of items once more, see below.
        new.data.contents.items.reverse();
        // The original forgets these, and only has the first two again if the traits are from a template.
        (new.bounds, new.sound_tags) = (None, None);
        new.data.activate_text = None;
        take_sounds(&mut new.data, &person.data);
        self.take_parts(&mut new, Some(chosen), player_level);
        new
    }

    /// Does what the original does with everybody before it looks at templates.
    fn take_from_race_and_class(&self, person: &mut Form<Person>, player_level: u16) {
        let sounds_of = person.data.sounds_of.and_then(|other| self.forms.get(other));
        // Who takes the sounds of somebody with a template makes none.
        person.data.sounds_of = sounds_of
            .filter(|other| other.id != person.id && !uses_template(&other.data))
            .map(|other| Link::new(other.id));
        person.data.take_looks_of_race(self.forms);
        self.complete.take_vitals(person, player_level, self.forms);
        self.take_style(&mut person.data);
    }

    /// Gives those a way to fight who have none.
    fn take_style(&self, person: &mut Person) {
        let own = person.combat_style.filter(|style| self.forms.get(*style).is_some());
        person.combat_style = own.or(self.complete.default_style);
    }

    /// Completes a person, after the templates.
    fn complete(&mut self, id: FormId, player_level: u16, done: &mut HashSet<FormId>) {
        let Some(person) = self.get(id) else { return };
        let templates = &person.data.templates;
        let links: Vec<_> =
            [templates.base].into_iter().chain(templates.parts.into_iter().flatten()).flatten().collect();
        let from_templates = person.data.stats.from_templates;
        if from_templates == 0
            || from_templates & PersonStats::IS_COMPLETE != 0
            || links.iter().all(|link| self.source(*link).is_none())
            || !done.insert(id)
        {
            return;
        }
        let mut new = person.clone();
        for template in links {
            self.complete(template.id, player_level, done);
        }
        self.take_parts(&mut new, None, player_level);
        self.complete.to_mut().people.insert(id, new);
    }

    /// What a link to a template leads to.
    fn source(&self, link: Link<Any>) -> Option<Source<'_>> {
        if let Some(person) = self.get(link.id) {
            return Some(Source::Person(person));
        }
        self.forms.leveled_characters.get(link.id).map(|list| Source::List(Link::new(list.id)))
    }

    /// The template for a part, if the person takes that from one.
    fn template(&self, person: &Person, part: PersonPart) -> Option<Source<'_>> {
        if person.stats.from_templates & part.bit() == 0 {
            return None;
        }
        let own = person.templates.parts.and_then(|parts| parts[part as usize]);
        own.and_then(|link| self.source(link)).or_else(|| self.source(person.templates.base?))
    }

    /// The list from which a part comes, maybe by way of other people.
    fn list_for(&self, person: &Person, part: PersonPart) -> Option<Link<LeveledCharacter>> {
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

    fn take_parts(&self, person: &mut Form<Person>, chosen: Option<&Chosen>, player_level: u16) {
        let mut last = None;
        for part in PersonPart::TAKEN {
            if let Some(Source::Person(template)) = self.template(&person.data, part) {
                last = Some(template);
            }
            if let Some(template) = chosen.and_then(|chosen| self.get(chosen.people[part as usize]?)) {
                last = Some(template);
            }
            let is_taken = person.data.stats.from_templates & part.bit() != 0;
            if is_taken {
                take_part(person, part, last.unwrap_or(&self.complete.nobody));
                if part == PersonPart::Attacks {
                    person.data.attacks = attacks(&person.data, last);
                }
            }
            if part == PersonPart::Traits && person.data.sounds.is_none() && person.data.sounds_of.is_none() {
                take_sounds(&mut person.data, &last.unwrap_or(&self.complete.nobody).data);
            }
        }
        self.complete.take_vitals(person, player_level, self.forms);
        self.take_style(&mut person.data);
        // So that the lists of others are known when this person appears.
        for part in PersonPart::ALL {
            if let Some(list) = self.list_for(&person.data, part) {
                person.data.templates.parts.get_or_insert_default()[part as usize] = Some(Link::new(list.id));
            }
        }
    }
}

/// The person who takes the place of a template that is missing.
fn nobody(forms: &Forms) -> Form<Person> {
    /// The actor values of a person about whom no file says anything.
    const PROPERTIES: [(&str, f32); 10] = [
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

    let mut nobody = Form::<Person>::default();
    let values = PROPERTIES.into_iter().filter_map(|(name, value)| {
        let id = forms.named(Name::new(name))?;
        Some((Link::new(id), value))
    });
    nobody.data.properties = Properties(values.collect());
    // The original takes the first ones that it has read.
    nobody.data.race = forms.races.iter().next().map(|race| Link::new(race.id));
    nobody.data.class = forms.classes.iter().next().map(|class| Link::new(class.id));
    nobody
}

/// Whether somebody takes anything from a template, as the record says it.
fn uses_template(person: &Person) -> bool {
    let Person { templates, stats, .. } = person;
    let mut links = [templates.base].into_iter().chain(templates.parts.into_iter().flatten());
    stats.from_templates != 0 && links.any(|link| link.is_some())
}

/// Takes all that belongs to a part, but for attacks.
fn take_part(person: &mut Form<Person>, part: PersonPart, template: &Form<Person>) {
    /// The flags that come with [`PersonPart::Basics`]. What the last three mean is not known yet.
    const BASIC_FLAGS: u32 = PersonStats::IS_ESSENTIAL
        | PersonStats::RESPAWNS
        | PersonStats::IS_NOT_ON_STEALTH_METER
        | PersonStats::IS_PROTECTED
        | 1 << 13
        | 1 << 20
        | 1 << 23;
    /// The flags that come with [`PersonPart::Stats`].
    const STAT_FLAGS: u32 =
        PersonStats::DEPENDS_ON_PLAYER | PersonStats::HAS_AUTOMATIC_STATS | PersonStats::HAS_OWN_BLEEDOUT;

    let (new, old) = (&mut person.data, &template.data);
    match part {
        PersonPart::Contents => {
            new.contents = old.contents.clone();
            // The original fills its list from the end. What dice give for the items depends on their order.
            new.contents.items.reverse();
            new.power_armor = old.power_armor;
            new.outfit = old.outfit;
            new.sleep_outfit = old.sleep_outfit;
            new.stats.shown_weapons = old.stats.shown_weapons;
        }
        PersonPart::Basics => {
            new.title.clone_from(&old.title);
            new.short_title.clone_from(&old.short_title);
            new.terminal = old.terminal;
            take_flags(new, old, BASIC_FLAGS);
        }
        PersonPart::Traits => {
            take_traits(new, old, template.id);
            person.bounds = template.bounds;
            person.sound_tags = template.sound_tags;
            person.templates.clone_from(&template.templates);
        }
        PersonPart::Keywords => new.keywords.clone_from(&old.keywords),
        PersonPart::Stats => {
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
        PersonPart::Factions => {
            new.factions.clone_from(&old.factions);
            new.crime_faction = old.crime_faction;
        }
        PersonPart::Spells => {
            new.spells.clone_from(&old.spells);
            new.perks.clone_from(&old.perks);
        }
        PersonPart::Behavior => {
            new.behavior = old.behavior;
            new.combat_style = old.combat_style;
            new.gifts = old.gifts;
        }
        PersonPart::Packages => new.packages.clone_from(&old.packages),
        PersonPart::SpecialPackages => new.special_packages = old.special_packages,
        PersonPart::Attacks | PersonPart::Model | PersonPart::Scripts => {}
    }
}

fn take_flags(new: &mut Person, old: &Person, flags: u32) {
    new.stats.flags = new.stats.flags & !flags | old.stats.flags & flags;
}

fn take_traits(new: &mut Person, old: &Person, id: FormId) {
    /// The flags that come with [`PersonPart::Traits`].
    const TRAIT_FLAGS: u32 = PersonStats::IS_FEMALE | PersonStats::HAS_OPPOSITE_ANIMATIONS;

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
    // Some people have the flag without sounds. Then it does not come with them.
    new.stats.flags &= !PersonStats::HAS_OWN_SOUNDS;
    if new.sounds.is_some() {
        new.stats.flags |= PersonStats::HAS_OWN_SOUNDS;
    }
}

/// The attacks that a person has from a template, which may be those of its race.
fn attacks(person: &Person, template: Option<&Form<Person>>) -> Attacks {
    let Some(template) = template.map(|template| &template.data) else { return Attacks::default() };
    let mut attacks = template.attacks.clone();
    if attacks == Attacks::default() {
        attacks.default_race = template.race;
    }
    // Those of the own race are there anyway.
    let are_own = attacks.attacks.is_empty() && attacks.default_race == person.race;
    if are_own { Attacks::default() } else { attacks }
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;
    use crate::{
        FormType,
        added::AddedEntries,
        draw::{DrawSettings, Levels},
        item::MiscItem,
        made_up::{forms, numbers, record},
        race::Race,
    };

    static LEVELS: LazyLock<LevelSettings> = LazyLock::new(LevelSettings::default);
    static CHALLENGE: LazyLock<ChallengeSettings> = LazyLock::new(ChallengeSettings::default);
    const LIST: u32 = 0x800;
    const ITEMS: [u32; 2] = [0x900, 0x901];

    /// A person with a level, templates and bits for the parts that come from them.
    fn person(
        id: u32,
        level: u16,
        flags: u32,
        parts: &[PersonPart],
        base: u32,
        others: &[(PersonPart, u32)],
    ) -> Vec<u8> {
        let bits = parts.iter().map(|part| part.bit()).sum::<u16>();
        let stats = [numbers(&[flags, u32::from(level) << 16, 0]), vec![35, 0], bits.to_le_bytes().into(), vec![0; 4]];
        let mut links = [0; PersonPart::COUNT];
        others.iter().for_each(|&(part, id)| links[part as usize] = id);
        let fields = [(b"ACBS", stats.concat()), (b"TPLT", numbers(&[base])), (b"TPTA", numbers(&links))];
        let items = ITEMS.map(|item| (b"CNTO", numbers(&[item, level.into()])));
        record(Person::TAG, id, &[&fields[..], &items].concat())
    }

    fn with_list(people: &[Vec<u8>], entries: &[u32]) -> Forms {
        let entries: Vec<_> = entries.iter().map(|&id| (b"LVLO", numbers(&[1, id, 1]))).collect();
        let items = ITEMS.map(|id| record(MiscItem::TAG, id, &[])).concat();
        forms(&[items, people.concat(), record(LeveledCharacter::TAG, LIST, &entries)])
    }

    /// What counts for somebody who is not legendary, anywhere.
    fn choice<'a, 'f>(draw: &'a Draw<'f>) -> Choice<'a, 'f> {
        Choice {
            draw,
            place: Place::Anywhere,
            level_settings: &LEVELS,
            difficulty: None,
            challenge_settings: &CHALLENGE,
            legendary: None,
            fallback: None,
        }
    }

    fn level(people: &People<'_>, id: u32) -> u16 {
        people.get(FormId(id)).unwrap().data.stats.level
    }

    #[test]
    fn parts_come_from_templates_of_templates() {
        let forms = with_list(
            &[
                person(1, 10, 0, &[PersonPart::Stats, PersonPart::Contents], 2, &[]),
                person(2, 20, PersonStats::DEPENDS_ON_PLAYER | 2, &[PersonPart::Stats], 3, &[(PersonPart::Stats, 4)]),
                person(3, 30, 0, &[], 0, &[]),
                person(4, 40, PersonStats::DEPENDS_ON_PLAYER | 2, &[], 0, &[]),
            ],
            &[],
        );
        let people = People::new(&forms, 1, VitalSettings::default());
        assert_eq!([1, 2, 3, 4].map(|id| level(&people, id)), [40, 40, 30, 40]);
        let first = &people.get(FormId(1)).unwrap().data;
        // Only the flags of the part come with it, and the level of the player asks for automatic stats.
        assert_eq!(first.stats.flags, PersonStats::DEPENDS_ON_PLAYER | PersonStats::HAS_AUTOMATIC_STATS);
        let items: Vec<_> = first.contents.items.iter().map(|item| (item.item.unwrap().id.0, item.count)).collect();
        assert_eq!(items, [(ITEMS[1], 20), (ITEMS[0], 20)]);
    }

    #[test]
    fn a_missing_template_is_the_one_before_or_nobody() {
        let parts = [PersonPart::Contents, PersonPart::Stats];
        let forms = with_list(
            &[
                person(1, 10, 0, &parts, 0, &[(PersonPart::Contents, 3)]),
                person(2, 10, 0, &parts, 0, &[(PersonPart::Stats, LIST)]),
                person(3, 30, 0, &[], 0, &[]),
            ],
            &[3],
        );
        let people = People::new(&forms, 1, VitalSettings::default());
        assert_eq!([1, 2].map(|id| level(&people, id)), [30, 1]);
        let second = &people.get(FormId(2)).unwrap().data;
        assert!(second.contents.items.is_empty());
        assert_eq!(second.properties.0.last(), Some(&(Link::new(FormId(730)), 100.0)));
    }

    #[test]
    fn templates_in_a_circle_end() {
        let forms = with_list(
            &[person(1, 10, 0, &[PersonPart::Stats], 2, &[]), person(2, 20, 0, &[PersonPart::Stats], 1, &[])],
            &[],
        );
        let people = People::new(&forms, 1, VitalSettings::default());
        assert_eq!([1, 2].map(|id| level(&people, id)), [10, 10]);
    }

    #[test]
    fn attacks_can_be_those_of_another_race() {
        let races = [0x700, 0x701];
        let with_race = |id, race, parts: &[PersonPart], base| {
            let person = person(id, 1, 0, parts, base, &[]);
            let fields = &person[24..];
            let race = [&b"RNAM"[..], &[4, 0], &numbers(&[race])].concat();
            let size = (fields.len() + race.len()) as u32;
            [&person[..4], &numbers(&[size]), &person[8..24], fields, &race].concat()
        };
        let forms = forms(&[
            races.map(|id| record(Race::TAG, id, &[])).concat(),
            with_race(1, races[0], &[PersonPart::Attacks], 3),
            with_race(2, races[0], &[PersonPart::Attacks, PersonPart::Traits], 3),
            with_race(3, races[1], &[], 0),
        ]);
        let people = People::new(&forms, 1, VitalSettings::default());
        let race_of = |id| people.get(FormId(id)).unwrap().data.attacks.default_race.map(|race| race.id.0);
        assert_eq!([1, 2].map(race_of), [Some(races[1]), None]);
    }

    #[test]
    fn a_list_gives_the_same_person_for_all_parts() {
        let parts = [PersonPart::Traits, PersonPart::Stats, PersonPart::Factions, PersonPart::Contents];
        let people = |flags| {
            let choosing = person(1, 10, flags, &parts, LIST, &[(PersonPart::Factions, 5)]);
            let others = [2, 3, 4, 5].map(|id| person(id, 20 + id as u16, 0, &[], 0, &[]));
            with_list(&[vec![choosing], others.to_vec()].concat(), &[2, 3, 4])
        };
        let different = |flags| {
            let forms = people(flags);
            let people = People::new(&forms, 1, VitalSettings::default());
            let draw = Draw {
                forms: &forms,
                added: &AddedEntries::new(),
                globals: &|_| None,
                settings: DrawSettings::default(),
                special_keyword: None,
                player_level: 1,
                is_limited_to_player: false,
                levels: Levels::OfList,
            };
            let original = people.get(FormId(1)).unwrap();
            let mut different = 0;
            for seed in 1..=50 {
                let choice = choice(&draw);
                let chosen =
                    people.choose(&original.data, &choice, &mut Encounters::default(), &mut Random::new(seed)).unwrap();
                let of = |part| chosen.people[part as usize];
                assert_eq!([of(PersonPart::Factions), of(PersonPart::Keywords)], [Some(FormId(5)), None]);
                let appeared = people.appear(original, &chosen, 1);
                assert_eq!(u32::from(appeared.data.stats.level), 20 + of(PersonPart::Stats).unwrap().0);
                assert_eq!(appeared.data.looks.face_of.map(|face| face.id), of(PersonPart::Traits));
                different += u32::from(of(PersonPart::Traits) != of(PersonPart::Stats));
            }
            different
        };
        assert_eq!(different(0), 0);
        assert_ne!(different(PersonStats::CHOOSES_FOR_EACH_PART), 0);
    }

    #[test]
    fn only_people_with_lists_choose() {
        let forms = with_list(
            &[
                person(1, 10, 0, &[PersonPart::Stats], 2, &[]),
                person(2, 20, 0, &[PersonPart::Stats], LIST, &[]),
                person(3, 30, 0, &[], LIST, &[]),
            ],
            &[3],
        );
        let people = People::new(&forms, 1, VitalSettings::default());
        let draw = Draw {
            forms: &forms,
            added: &AddedEntries::new(),
            globals: &|_| None,
            settings: DrawSettings::default(),
            special_keyword: None,
            player_level: 1,
            is_limited_to_player: false,
            levels: Levels::OfList,
        };
        let choice = choice(&draw);
        let chosen = [1, 2, 3].map(|id| {
            let person = &people.get(FormId(id)).unwrap().data;
            people
                .choose(person, &choice, &mut Encounters::default(), &mut Random::new(1))
                .map(|chosen| chosen.people[PersonPart::Stats as usize])
        });
        // The first one knows the list of the template.
        assert_eq!(chosen, [Some(Some(FormId(3))), Some(Some(FormId(3))), None]);
    }
}
