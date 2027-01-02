//! What the Pip-Boy always shows: health, load, caps, level and date, and what weapons and armor do.

use std::{collections::BTreeMap, ops::RangeInclusive};

use f4_core::name::Name;
use f4_forms::{
    FormId, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    keyword::Keyword,
};

use super::{
    Load, News, Person, Time, create,
    figure::{Place, places, share},
    replace_items, shown, value,
};
use crate::{
    items::{
        Object as Item, Thing,
        figures::{Figures, Kind},
    },
    menu::Reach,
    movie::{Movie, Object, Value},
    pipboy::{
        data::{self, Entry, Group, New, Source, Tree},
        menu::{Host, Part},
    },
};

/// Fills [`Group::PlayerInfo`].
#[derive(Clone, Debug, Default)]
pub struct Info {
    /// What the tree has, while a game runs.
    entries: Option<Entries>,
    /// Whether the player got health back when the last effect began or ended. Until the next one does, one has to look
    /// again in each frame.
    is_healing: bool,
}

#[derive(Clone, Debug)]
struct Entries {
    health: Meter,
    action_points: Meter,
    weight: Entry,
    most_weight: Entry,
    caps: Entry,
    perk_points: Entry,
    level: Entry,
    level_share: Entry,
    name: Entry,
    month: Entry,
    day: Entry,
    year: Entry,
    hour: Entry,
    health_gain: Entry,
    /// What weapons do, by kind.
    damage: Entry,
    /// What protects the player in all, by kind.
    resistance: Entry,
    /// What protects each place of the figure, by kind.
    places: Entry,
    /// The label of the frame of power armor: `PowerArmorFrameKeyword_DO`.
    frame: Option<Link<Keyword>>,
}

/// The pictures of grenades and mines.
const THROWN: RangeInclusive<u32> = 30..=40;

/// An actor value that goes down and comes back.
#[derive(Clone, Copy, Debug)]
struct Meter {
    value: FormId,
    now: Entry,
    /// What it would be without damage.
    most: Entry,
}

impl Meter {
    /// How much there is, and how much there can be.
    fn read(value: FormId, person: &impl Person) -> [f32; 2] {
        let value = Link::new(value);
        let now = person.value(value);
        [now, now - person.changes(value).damage]
    }

    fn add(tree: &mut Tree, value: FormId, names: [&str; 2], person: &impl Person) -> Self {
        let info = tree.group(Group::PlayerInfo);
        let [now, most] = Self::read(value, person);
        let [now, most] =
            [(names[0], now), (names[1], most)].map(|(name, new)| tree.insert(info, Name::new(name), new));
        Self { value, now, most }
    }

    fn update(self, tree: &mut Tree, person: &impl Person) {
        let [now, most] = Self::read(self.value, person);
        tree.set(self.now, now);
        tree.set(self.most, most);
    }
}

impl Entries {
    /// Adds everything, in the order of the original.
    fn new(tree: &mut Tree, person: &impl Person) -> Self {
        let info = tree.group(Group::PlayerInfo);
        fn insert(tree: &mut Tree, info: Entry, name: &str, new: impl Into<New>) -> Entry {
            tree.insert(info, Name::new(name), new)
        }
        let Load { weight, most } = person.load();
        let Time { year, month, day, hour } = person.time();
        let entries = Self {
            health: Meter::add(tree, value::HEALTH, ["CurrHP", "MaxHP"], person),
            weight: insert(tree, info, "CurrWeight", weight),
            most_weight: insert(tree, info, "MaxWeight", most),
            caps: insert(tree, info, "Caps", person.caps()),
            perk_points: insert(tree, info, "PerkPoints", u32::from(person.perk_points())),
            action_points: Meter::add(tree, value::ACTION_POINTS, ["CurrAP", "MaxAP"], person),
            level: insert(tree, info, "XPLevel", person.level()),
            level_share: insert(tree, info, "XPProgressPct", person.level_share()),
            name: insert(tree, info, "PlayerName", person.name()),
            month: insert(tree, info, "DateMonth", month),
            day: insert(tree, info, "DateDay", day),
            year: insert(tree, info, "DateYear", year),
            hour: insert(tree, info, "TimeHour", hour),
            health_gain: insert(tree, info, "CurrentHPGain", 0.0),
            damage: insert(tree, info, "TotalDamages", New::List),
            resistance: insert(tree, info, "TotalResists", New::List),
            places: insert(tree, info, "SlotResists", New::List),
            frame: frame_label(person.forms()),
        };
        tree.set(entries.health_gain, person.health_gain());
        entries.update_weapons(tree, person);
        entries.update_armor(tree, person);
        entries
    }

    fn update_value(&self, tree: &mut Tree, changed: Link<ActorValue>, person: &impl Person) {
        match changed.id {
            value::HEALTH => self.health.update(tree, person),
            value::ACTION_POINTS => self.action_points.update(tree, person),
            value::EXPERIENCE => tree.set(self.level_share, person.level_share()),
            value::CARRY_WEIGHT => self.update_load(tree, person),
            value::STRENGTH | value::ATTACK_DAMAGE => self.update_weapons(tree, person),
            _ => {
                let form = person.forms().get(changed);
                if form.is_some_and(|form| form.data.kind == ActorValueKind::Resistance) {
                    self.update_armor(tree, person);
                }
            }
        }
    }

    /// Takes over that the player has more or less of a thing.
    fn update_count(&self, tree: &mut Tree, thing: FormId, person: &impl Person) {
        if Item::find(person.forms(), thing).is_some_and(Item::is_money) {
            tree.set(self.caps, person.caps());
        }
        self.update_load(tree, person);
    }

    /// Takes over that a thing is not as it was, such as worn now.
    fn update_thing(&self, tree: &mut Tree, thing: FormId, person: &impl Person) {
        self.update_count(tree, thing, person);
        match Item::find(person.forms(), thing) {
            Some(Item::Weapon(_)) => self.update_weapons(tree, person),
            Some(Item::Armor(_)) => self.update_armor(tree, person),
            _ => {}
        }
    }

    fn update_load(&self, tree: &mut Tree, person: &impl Person) {
        let Load { weight, most } = person.load();
        tree.set(self.weight, weight);
        tree.set(self.most_weight, most);
    }

    /// Takes over the time once in each minute of the calendar.
    fn update_time(&self, tree: &mut Tree, time: Time) {
        let Some(&data::Value::Number(shown)) = tree.value(self.hour) else { return };
        if minute(shown) != minute(time.hour) {
            tree.set(self.month, time.month);
            tree.set(self.day, time.day);
            tree.set(self.year, time.year);
            tree.set(self.hour, time.hour);
        }
    }

    /// Lists what the player's weapons do, or else their fists. Grenades and mines do not count.
    fn update_weapons(&self, tree: &mut Tree, person: &impl Person) {
        let worn = worn_kinds(person);
        let is_wielded =
            |thing: &&Thing<'_>| matches!(thing.object, Item::Weapon(_)) && !THROWN.contains(&person.icon(thing));
        let weapons: Vec<_> = worn.iter().filter(is_wielded).collect();
        let mut amounts = Amounts::default();
        for weapon in &weapons {
            amounts.add_figures(Figures::damage(weapon, person, person.forms()), 1.0);
        }
        if weapons.is_empty() {
            amounts.add(Kind::Physical as u32, person.unarmed_damage());
        }
        tree.clear(self.damage);
        amounts.list(tree, self.damage);
    }

    /// Lists what protects the player: in all by their actor values, and for each place of the figure by what is worn.
    fn update_armor(&self, tree: &mut Tree, person: &impl Person) {
        let forms = person.forms();
        let mut total = Amounts::default();
        for form in forms.actor_values.iter() {
            let is_used = form.data.flags & ActorValue::DISABLED == 0;
            if form.data.kind == ActorValueKind::Resistance && is_used {
                let amount = person.value(Link::new(form.id));
                if amount != 0.0 {
                    total.add(picture_of(form.id), amount);
                }
            }
        }
        let mut by_place = Place::ALL.map(|_| Amounts::default());
        for thing in worn_kinds(person).iter().filter(|thing| matches!(thing.object, Item::Armor(_))) {
            let share = share(places(thing.object, self.frame));
            let figures = Figures::resistance(thing, person, forms);
            for place in places(thing.object, self.frame) {
                by_place[place as usize].add_figures(figures, share);
            }
        }

        tree.clear(self.resistance);
        tree.clear(self.places);
        total.list(tree, self.resistance);
        for amounts in by_place {
            let list = tree.push(self.places, New::List);
            amounts.list(tree, list);
        }
    }
}

/// What the player wears and holds, where two stacks of the same kind of thing count once.
fn worn_kinds(person: &impl Person) -> Vec<Thing<'_>> {
    let mut worn = person.worn();
    worn.dedup_by_key(|thing| thing.object.id());
    worn
}

/// The label of the frame of power armor, if there is one.
fn frame_label(forms: &Forms) -> Option<Link<Keyword>> {
    let object = forms.default_objects.get(forms.named(Name::new("PowerArmorFrameKeyword_DO"))?)?;
    forms.keywords.get(object.data.form?.id).map(|label| Link::new(label.id))
}

/// The number of the picture for what an actor value protects from. Values of plugins have none, for which the original has
/// this number.
fn picture_of(value: FormId) -> u32 {
    Kind::of_resistance(value).map_or(u32::MAX, |kind| kind as u32)
}

/// The minute of an hour that has the minutes as parts of it.
fn minute(hour: f32) -> i32 {
    /// A little less than 60, so that there is no minute 60.
    const MINUTES: f32 = 60.0_f32.next_down();
    super::whole(((hour - hour.floor()) * MINUTES).floor())
}

/// How much there is of each kind of damage, or of what protects from it, by the number of its picture.
#[derive(Clone, Debug, Default)]
struct Amounts(BTreeMap<u32, f32>);

impl Amounts {
    fn add(&mut self, picture: u32, amount: f32) {
        self.0.entry(picture).and_modify(|sum| *sum += amount).or_insert(amount);
    }

    /// Adds a part of what a thing does. All kinds are listed then, also where it does nothing.
    fn add_figures(&mut self, figures: Figures, share: f32) {
        for (kind, amount) in figures.iter() {
            self.add(kind as u32, amount * share);
        }
    }

    /// Adds an object for each kind to a list of the tree.
    fn list(&self, tree: &mut Tree, list: Entry) {
        for (picture, amount) in &self.0 {
            let object = tree.push(list, New::Object);
            tree.insert(object, Name::new("type"), *picture);
            tree.insert(object, Name::new("value"), *amount);
        }
    }
}

impl<E: Person> Source<E> for Info {
    fn group(&self) -> Group {
        Group::PlayerInfo
    }

    fn fill(&mut self, tree: &mut Tree, person: &E, _: bool) {
        self.entries = Some(Entries::new(tree, person));
    }

    fn update(&mut self, tree: &mut Tree, person: &E) {
        const NEXT_TO_NOTHING: f32 = 0.0001;
        let Some(entries) = &self.entries else { return };
        let mut has_other_effects = false;
        for news in person.news() {
            match *news {
                News::Value(changed) => entries.update_value(tree, changed, person),
                News::Count(thing) => entries.update_count(tree, thing, person),
                News::Thing(thing) => entries.update_thing(tree, thing, person),
                News::Load => entries.update_load(tree, person),
                News::Name => tree.set(entries.name, person.name()),
                News::Level => tree.set(entries.level, person.level()),
                News::PerkPoints => tree.set(entries.perk_points, u32::from(person.perk_points())),
                News::PerkEffects => {
                    entries.update_load(tree, person);
                    entries.update_armor(tree, person);
                    entries.update_weapons(tree, person);
                }
                News::Effect(..) => has_other_effects = true,
                News::Rank(_) => {}
            }
        }
        entries.update_time(tree, person.time());
        if has_other_effects || self.is_healing {
            let gain = person.health_gain();
            tree.set(entries.health_gain, gain);
            if has_other_effects {
                self.is_healing = gain.abs() > NEXT_TO_NOTHING;
            }
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Hands [`Group::PlayerInfo`] to the movie.
#[derive(Clone, Copy, Debug, Default)]
pub struct InfoPage;

impl InfoPage {
    /// Changes the members of `info` that are about this group. They have the same names as in the tree.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        // Not by the names in the tree: those do not tell capital letters from small ones, and movies do.
        #[rustfmt::skip]
        const VALUES: [&str; 16] = [
            "PlayerName", "CurrHP", "MaxHP", "CurrAP", "MaxAP", "CurrWeight", "MaxWeight", "Caps", "PerkPoints",
            "XPLevel", "XPProgressPct", "DateMonth", "DateDay", "DateYear", "TimeHour", "CurrentHPGain",
        ];
        const LISTS: [&str; 2] = ["TotalDamages", "TotalResists"];
        const PLACES: &str = "SlotResists";

        let group = tree.group(Group::PlayerInfo);
        for name in VALUES {
            movie.set_member(info, name, shown(tree, tree.member(group, Name::new(name))));
        }
        let items = |name| tree.member(group, Name::new(name)).map_or(&[][..], |list| tree.items(list));
        for name in LISTS {
            replace_items(movie, info, name, |movie| show_amounts(tree, items(name), movie));
        }
        replace_items(movie, info, PLACES, |movie| {
            let mut places = Vec::with_capacity(Place::ALL.len());
            for place in items(PLACES) {
                let amounts = show_amounts(tree, tree.items(*place), movie);
                places.push(movie.create_array(&amounts));
            }
            places
        });
    }
}

fn show_amounts(tree: &Tree, amounts: &[Entry], movie: &mut dyn Movie) -> Vec<Value> {
    let members = |amount| ["type", "value"].map(|name| (name, shown(tree, tree.member(amount, Name::new(name)))));
    amounts.iter().map(|amount| create(movie, members(*amount))).collect()
}

impl<E: Host> Part<E> for InfoPage {
    fn group(&self) -> Group {
        Group::PlayerInfo
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }
}

#[cfg(test)]
mod tests {
    use super::{Amounts, FormId, Tree, minute, picture_of};
    use crate::pipboy::data::{Group, Value};

    #[test]
    fn no_hour_has_a_minute_60() {
        assert_eq!([0.0, 7.51, 12.999_999, 23.99, 24.0].map(minute), [0, 30, 59, 59, 0]);
    }

    #[test]
    fn values_of_plugins_have_no_picture() {
        assert_eq!([0x2e3, 0x2e7, 0x0100_0800].map(|value| picture_of(FormId(value))), [1, 5, u32::MAX]);
    }

    #[test]
    fn kinds_are_listed_by_their_picture() {
        let mut amounts = Amounts::default();
        for (picture, amount) in [(u32::MAX, 1.0), (4, 2.5), (1, 3.0), (4, 0.5)] {
            amounts.add(picture, amount);
        }
        let mut tree = Tree::default();
        let list = tree.group(Group::Log);
        amounts.list(&mut tree, list);
        let listed: Vec<_> = tree
            .items(list)
            .iter()
            .flat_map(|object| tree.members(*object).iter().filter_map(|(_, entry)| tree.value(*entry).cloned()))
            .collect();
        let expected: [Value; 6] = [1_u32.into(), 3.0.into(), 4_u32.into(), 3.0.into(), u32::MAX.into(), 1.0.into()];
        assert_eq!(listed, expected);
    }
}
