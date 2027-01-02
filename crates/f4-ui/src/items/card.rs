//! The card that says what a thing is worth and does.
//!
//! A card is a list of [`Row`]s. [`Card::show`] gives it to a movie, which looks each text up in its translations, and
//! draws a picture for the kind of damage.

use std::mem::discriminant;

use f4_core::settings::settings;
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    component::Component,
    equipment::{Ammo, WeaponKind},
    instance::{MadeArmor, MadeWeapon},
    magic::{AppliedEffect, Archetype, Enchantment, Ingestible, MagicEffect, Spell},
};

use super::{
    Judge, KnownForms, Object, Thing,
    figures::{Figures, Kind, is_hidden},
};
use crate::movie::{Movie, Object as MovieObject, Value};

/// What a card says about a thing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// The rows, the first one on top.
    pub rows: Vec<Row>,
}

/// A row of a [`Card`].
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// A number with a name, such as the weight.
    Figure {
        /// The name. Those of the game begin with `$`, and are keys for translations.
        name: String,
        /// The number.
        amount: Amount,
        /// How much better or worse it is than that of what the player wears.
        change: Change,
        /// What else there is to say about it.
        detail: Detail,
    },
    /// What food or a drug does.
    Effect {
        /// What it changes.
        name: String,
        /// How strong it is.
        magnitude: f32,
        /// How long it lasts. Nothing for stimpaks, whose strength has the time in it.
        duration: Option<Duration>,
        /// Whether the strength is in percent.
        is_in_percent: bool,
    },
    /// What food or a drug does, in a sentence.
    Sentence(String),
}

/// How long an effect lasts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duration {
    /// In seconds.
    pub seconds: f32,
    /// Whether it does as much again in each second.
    pub is_each_second: bool,
}

/// A number on a card.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Amount {
    /// There is none.
    #[default]
    None,
    /// Text, such as how fast somebody swings.
    Text(String),
    /// A number, which the movie rounds.
    Number(f32),
    /// A whole number.
    Whole(i32),
}

/// How two things compare.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Change {
    /// How much more it is.
    pub difference: f32,
    /// How many marks the movie draws for it, from -3 for much worse to 3 for much better.
    pub rating: i32,
}

/// What a [`Row::Figure`] has besides its number.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Detail {
    /// Nothing.
    #[default]
    None,
    /// The kind of damage, for which there is a picture.
    Damage(Kind),
    /// It is about ammunition, for which there is a picture too.
    Ammunition,
    /// How many digits are shown after the point.
    Precision(u32),
    /// The name is a whole sentence, and the number means nothing.
    Sentence,
    /// What junk is made of.
    Components(Vec<Part>),
}

/// A component that junk is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its name.
    pub name: String,
    /// How much of it there is.
    pub count: u32,
    /// Whether the player looks for it.
    pub is_tagged: bool,
}

settings! {
    /// From which part of the old number on a new one counts as better or worse.
    pub struct Ratings {
        /// Below this, it is much worse.
        much_worse: f32 = Game("fItemCompare_Worse3Ratio", 0.6),
        /// Below this, it is worse.
        worse: f32 = Game("fItemCompare_Worse2Ratio", 0.8),
        /// Below this, it is a little worse.
        little_worse: f32 = Game("fItemCompare_Worse1Ratio", 1.0),
        /// Above this, it is a little better.
        little_better: f32 = Game("fItemCompare_Better1Ratio", 1.0),
        /// Above this, it is better.
        better: f32 = Game("fItemCompare_Better2Ratio", 1.2),
        /// Above this, it is much better.
        much_better: f32 = Game("fItemCompare_Better3Ratio", 1.4),
    }
}

impl Ratings {
    /// How many marks the movie draws for `new` compared with `old`, from -3 to 3.
    pub fn rate(&self, new: f32, old: f32) -> i32 {
        if old == 0.0 {
            return if new == 0.0 { 0 } else { 3 };
        }
        let ratio = new / old;
        if ratio < self.much_worse {
            -3
        } else if ratio < self.worse {
            -2
        } else if ratio < self.little_worse {
            -1
        } else if ratio > self.much_better {
            3
        } else if ratio > self.better {
            2
        } else if ratio > self.little_better {
            1
        } else {
            0
        }
    }
}

settings! {
    /// Numbers on cards.
    pub struct Numbers {
        /// How many digits the weight of ammunition has after the point. That of other things has one.
        ammo_weight_digits: u32 = Ini("uAmmoWeightPrecision:Interface", 3),
        /// How much charge a new fusion core has.
        battery_capacity: f32 = Game("fNewBatteryCapacity", 100.0),
    }
}

/// What cards are written with.
pub struct Writer<'a, J: ?Sized> {
    /// The player.
    pub judge: &'a J,
    /// All forms.
    pub forms: &'a Forms,
    /// Those that decide about cards.
    pub known: &'a KnownForms,
    /// When something counts as better.
    pub ratings: &'a Ratings,
    /// Numbers on cards.
    pub numbers: &'a Numbers,
    /// `sItemCardMax`, in which `%s` stands for the name of health or action points.
    pub at_most: &'a str,
}

/// What a card compares a thing with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Comparison<'a> {
    /// What the player wears of the same type: see [`worn_like`].
    pub worn: &'a [Thing<'a>],
    /// Whether the weight and price of armor are compared too. There can be several pieces, of which the first counts.
    pub includes_worth_of_armor: bool,
    /// Whether the player is at a workbench for power armor, and compares its parts without wearing it.
    pub is_at_power_armor: bool,
}

/// Those of the player's `things` that are of the same type as `object`, and worn.
///
/// As in the original, only things count of which the first stack is worn. That is where worn ones are.
pub fn worn_like<'a, 'b>(
    object: Object<'a>,
    things: &'b [Thing<'a>],
) -> impl Iterator<Item = &'b Thing<'a>> + use<'a, 'b> {
    let is_alike = move |other| discriminant(&object) == discriminant(other);
    things.iter().filter(move |thing| thing.stack == 0 && thing.is_worn() && is_alike(&thing.object))
}

/// The names of the rows that the game itself has.
mod names {
    pub const ACCURACY: &str = "$acc";
    pub const CHARGE: &str = "$charge";
    pub const DAMAGE: &str = "$dmg";
    pub const HEALTH: &str = "$health";
    pub const PRICE: &str = "$val";
    pub const RANGE: &str = "$rng";
    pub const RATE: &str = "$ROF";
    pub const RESISTANCE: &str = "$dr";
    pub const SPEED: &str = "$speed";
    pub const WEIGHT: &str = "$wt";
}

impl<'a, J: Judge + ?Sized> Writer<'a, J> {
    /// The card of a thing.
    pub fn card(&self, thing: &Thing<'a>, comparison: Comparison<'_>) -> Card {
        let mut card = Card::default();
        match thing.object {
            Object::Armor(_) => self.add_armor(&mut card, thing, comparison),
            Object::Weapon(_) => self.add_weapon(&mut card, thing, comparison),
            Object::Misc(_) => self.add_components(&mut card, thing),
            Object::Ammo(_) => self.add_charge(&mut card, thing),
            Object::Ingestible(form) => self.add_effects(&mut card, form),
            Object::Book(_) | Object::Holotape(_) | Object::Ingredient(_) | Object::Key(_) | Object::Light(_) => {}
        }
        self.add_worth(&mut card, thing, comparison);
        card
    }

    /// The card of water, for what one gets from drinking it: the last effect comes first.
    pub fn water(&self, drunk: &Form<Spell>) -> Card {
        let mut card = Card::default();
        for applied in drunk.data.magic.effects.iter().rev() {
            let Some(effect) = self.forms.get(applied.effect) else { continue };
            let magnitude = magnitude_of(applied, &effect.data);
            let magnitude = if magnitude < 1.0 { 1.0 } else { rounded(magnitude) };
            let value = self.judge.changed_value(applied).and_then(|value| self.forms.get(value));
            let name = value.and_then(|value| value.data.abbreviation.clone()).unwrap_or_default();
            card.add(self.figure(name, Amount::Number(magnitude), 0.0));
        }
        card
    }

    fn add_armor(&self, card: &mut Card, thing: &Thing<'a>, comparison: Comparison<'_>) {
        let Some(armor) = thing.armor(self.forms) else { return };
        let is_power_armor = self.known.power_armor.is_some_and(|label| thing.object.labels().contains(&label));
        // Nobody wears power armor and other armor at the same time.
        let is_comparable = is_power_armor == (self.judge.is_in_power_armor() || comparison.is_at_power_armor);
        let mut worn = Figures::default();
        for other in comparison.worn.iter().filter(|other| overlaps(thing.object, other.object)) {
            worn.add_resistance(other, self.judge, self.forms);
        }
        for (kind, amount) in Figures::resistance(thing, self.judge, self.forms).iter() {
            let difference = if is_comparable { amount - worn.of(kind) } else { 0.0 };
            card.add(self.figure(names::RESISTANCE, Amount::Number(amount), difference).with(Detail::Damage(kind)));
        }

        if is_power_armor && let Some(points) = thing.item.health_points(armor.health).filter(|points| *points >= 0.0) {
            let health = format!("{}/{}", points as u32, armor.health);
            card.add(self.figure(names::HEALTH, Amount::Text(health), 0.0));
        }
        self.add_changed_values(card, &armor);
        let own = armor.form.data.equipment.enchantment;
        let own = own.or_else(|| thing.item.enchantment.map(|(enchantment, _)| enchantment));
        for enchantment in armor.additions.enchantments.iter().copied().chain(own) {
            self.add_enchantment(card, enchantment);
        }
        self.add_legend(card, thing);
    }

    /// Adds the actor values that armor changes, such as strength.
    fn add_changed_values(&self, card: &mut Card, armor: &MadeArmor<'_>) {
        for &(value, amount) in armor.actor_values.iter() {
            if let Some(name) = self.abbreviation(value) {
                card.add(self.figure(name, Amount::Number(amount as i32 as f32), 0.0));
            }
        }
    }

    fn add_enchantment(&self, card: &mut Card, enchantment: Link<Enchantment>) {
        let effects = self.forms.get(enchantment).map_or(&[][..], |enchantment| &enchantment.data.magic.effects);
        for applied in effects {
            let Some(effect) = self.forms.get(applied.effect) else { continue };
            if is_hidden(&effect.data) || !self.judge.is_affected(applied, &effect.data) {
                continue;
            }
            let magnitude = magnitude_of(applied, &effect.data);
            let name = self.judge.changed_value(applied).and_then(|value| self.abbreviation(value));
            if let Some(name) = name.filter(|_| magnitude > 0.0) {
                card.add(self.figure(name, Amount::Number(magnitude), 0.0));
            }
        }
    }

    /// Adds what a part says that makes the thing legendary.
    fn add_legend(&self, card: &mut Card, thing: &Thing<'_>) {
        let Some(part) = thing.legendary_part(self.forms) else { return };
        // The original does not clear the number of the row before.
        let amount = card.last_amount();
        let text = part.data.description.clone().unwrap_or_default();
        card.add(self.figure(text, amount, 0.0).with(Detail::Sentence));
    }

    fn add_weapon(&self, card: &mut Card, thing: &Thing<'a>, comparison: Comparison<'_>) {
        let Some(weapon) = thing.weapon(self.forms) else { return };
        let is_thrown = is_thrown(thing.object);
        let other = comparison.worn.iter().rfind(|other| is_thrown == self::is_thrown(other.object));
        let other_weapon = other.and_then(|other| other.weapon(self.forms));
        let other_weapon = other_weapon.as_ref();
        if let Some(ammo) = weapon.stats.ammo.and_then(|ammo| self.forms.get(ammo)) {
            self.add_shots(card, ammo);
        }
        if is_melee(thing.object) {
            let speed = |weapon: &MadeWeapon<'_>| weapon.form.data.melee_speed;
            let difference = other_weapon.map_or(0.0, |other| (speed(&weapon) as i32 - speed(other) as i32) as f32);
            let name = melee_speed_name(speed(&weapon));
            card.add(self.figure(names::SPEED, Amount::Text(name.to_owned()), difference));
        } else {
            for (name, number) in [
                (names::RATE, Judge::rate as fn(&J, &MadeWeapon<'_>) -> f32),
                (names::RANGE, Judge::range),
                (names::ACCURACY, Judge::accuracy),
            ] {
                let amount = number(self.judge, &weapon);
                let difference = other_weapon.map_or(0.0, |other| amount - number(self.judge, other));
                card.add(self.figure(name, Amount::Number(amount), difference));
            }
        }

        let figures = Figures::damage(thing, self.judge, self.forms);
        let [total, old] =
            [figures.total(), other.map_or(0.0, |other| Figures::damage(other, self.judge, self.forms).total())];
        // All kinds together say whether a weapon is better.
        let change = Change { difference: total - old, rating: self.ratings.rate(total, old) };
        for (kind, amount) in figures.iter() {
            let (name, amount) = (names::DAMAGE.to_owned(), Amount::Number(amount));
            card.add(Row::Figure { name, amount, change, detail: Detail::Damage(kind) });
        }
        self.add_legend(card, thing);
    }

    /// Adds how much ammunition of a weapon the player has.
    fn add_shots(&self, card: &mut Card, ammo: &Form<Ammo>) {
        let is_thing = self.known.loaded_ammo.iter().flatten().any(|thing| thing.id == ammo.id);
        let shots = if is_thing && self.judge.has_loaded_things() {
            "-".to_owned()
        } else {
            self.judge.shots(Link::new(ammo.id)).to_string()
        };
        let name = ammo.data.short_title.clone().unwrap_or_default();
        card.add(self.figure(name, Amount::Text(shots), 0.0).with(Detail::Ammunition));
    }

    /// Adds what junk is made of.
    fn add_components(&self, card: &mut Card, thing: &Thing<'_>) {
        let parts = thing.object.components().iter().map(|&(link, count)| Part {
            name: self.component_name(link),
            count,
            is_tagged: self.judge.is_tagged(link),
        });
        card.add(self.figure("", Amount::None, 0.0).with(Detail::Components(parts.collect())));
    }

    fn component_name(&self, component: Link<Component>) -> String {
        self.forms.get(component).and_then(|component| component.data.title.clone()).unwrap_or_default()
    }

    /// Adds how full a fusion core is.
    fn add_charge(&self, card: &mut Card, thing: &Thing<'_>) {
        if !self.known.battery.is_some_and(|label| thing.object.labels().contains(&label)) {
            return;
        }
        let charge = thing.item.health().filter(|charge| *charge >= 0.0).unwrap_or(1.0);
        let full = self.numbers.battery_capacity;
        let text = format!("{}/{}", (charge * full) as u32, full as u32);
        card.add(self.figure(names::CHARGE, Amount::Text(text), 0.0).with(Detail::Ammunition));
    }

    fn add_effects(&self, card: &mut Card, form: &Form<Ingestible>) {
        // Who is hit by a syringe is not known yet, so that conditions do not count.
        let is_for_others = self.known.syringer_ammo.is_some_and(|label| form.data.magic.keywords.0.contains(&label));
        for applied in &form.data.magic.effects {
            let Some(effect) = self.forms.get(applied.effect) else { continue };
            if !is_hidden(&effect.data) && (is_for_others || self.judge.is_affected(applied, &effect.data)) {
                card.rows.extend(self.effect(form.id, applied, &effect.data));
            }
        }
    }

    /// What a card says about an effect of food or a drug, if it says anything.
    fn effect(&self, magic: FormId, applied: &AppliedEffect, effect: &MagicEffect) -> Option<Row> {
        /// The actor value for experience.
        const EXPERIENCE: FormId = FormId(0x2c9);
        /// The flag of an effect that is undone when it ends.
        const RECOVERS: u32 = 1 << 1;

        let value = self.judge.changed_value(applied);
        let strength @ [magnitude, seconds] = self.judge.effect(magic, applied, effect);
        let is_stimpak = effect.archetype == Some(Archetype::Stimpak);
        let mut is_in_percent = is_stimpak || value.is_some_and(|value| value.id == EXPERIENCE);
        let mut name = self.effect_name(effect, value);
        if name.is_empty() && !is_in_percent {
            let description = self.judge.description(applied, strength);
            // Descriptions that begin so are the name of a number.
            is_in_percent = description.starts_with('%');
            match description.strip_prefix(['%', '$']) {
                Some(rest) if !rest.is_empty() => name = rest.to_owned(),
                _ => return (!description.is_empty()).then_some(Row::Sentence(description)),
            }
        }
        if name.is_empty() {
            return None;
        }
        let changes_value = effect.archetype == Some(Archetype::ValueModifier);
        let is_each_second = changes_value && seconds > 0.0 && effect.flags & RECOVERS == 0;
        let duration = (!is_stimpak).then_some(Duration { seconds, is_each_second });
        Some(Row::Effect { name, magnitude, duration, is_in_percent })
    }

    /// The short name of what an effect changes.
    fn effect_name(&self, effect: &MagicEffect, value: Option<Link<ActorValue>>) -> String {
        /// The actor values for action points and health, of which an effect can raise the highest amount.
        const METERS: [FormId; 2] = [FormId(0x2d5), FormId(0x2d4)];

        let Some(value) = value.and_then(|value| self.forms.get(value)) else { return String::new() };
        let name = value.data.abbreviation.as_deref().unwrap_or_default();
        if effect.archetype == Some(Archetype::PeakValueModifier) && METERS.contains(&value.id) {
            self.at_most.replacen("%s", name, 1)
        } else {
            name.to_owned()
        }
    }

    fn add_worth(&self, card: &mut Card, thing: &Thing<'_>, comparison: Comparison<'_>) {
        let is_armor = matches!(thing.object, Object::Armor(_));
        let other = comparison.worn.first().filter(|_| !is_armor || comparison.includes_worth_of_armor);
        let old = other.map_or(thing.load, |other| other.load);
        // To weigh less is better.
        let change = Change { difference: old - thing.load, rating: self.ratings.rate(old, thing.load) };
        let digits = if matches!(thing.object, Object::Ammo(_)) { self.numbers.ammo_weight_digits } else { 1 };
        card.add(Row::Figure {
            name: names::WEIGHT.to_owned(),
            amount: Amount::Number(thing.load),
            change,
            detail: Detail::Precision(digits),
        });
        let difference = other.map_or(0.0, |other| thing.price.wrapping_sub(other.price) as f32);
        card.add(self.figure(names::PRICE, Amount::Whole(thing.price), difference));
    }

    /// The short name of an actor value, if it has one.
    fn abbreviation(&self, value: Link<ActorValue>) -> Option<String> {
        self.forms.get(value)?.data.abbreviation.clone().filter(|name| !name.is_empty())
    }

    /// A row whose number is rated by itself.
    fn figure(&self, name: impl Into<String>, amount: Amount, difference: f32) -> Row {
        let rating = match amount {
            Amount::None | Amount::Text(_) => 0,
            Amount::Number(amount) => self.ratings.rate(amount, amount - difference),
            Amount::Whole(amount) => self.ratings.rate(amount as f32, amount as f32 - difference),
        };
        Row::Figure { name: name.into(), amount, change: Change { difference, rating }, detail: Detail::None }
    }
}

impl Row {
    fn with(mut self, more: Detail) -> Self {
        if let Self::Figure { detail, .. } = &mut self {
            *detail = more;
        }
        self
    }
}

impl Card {
    fn add(&mut self, row: Row) {
        self.rows.push(row);
    }

    fn last_amount(&self) -> Amount {
        self.rows.last().map_or(Amount::None, |row| match row {
            Row::Figure { amount, .. } => amount.clone(),
            Row::Effect { .. } | Row::Sentence(_) => Amount::None,
        })
    }

    /// Gives the card to the entry of a movie's list, in place of the one that it has.
    pub fn show(&self, movie: &mut dyn Movie, entry: &MovieObject) {
        let mut rows = Vec::with_capacity(self.rows.len());
        for row in &self.rows {
            // Entries that have a list of components of their own get them there.
            if let Row::Figure { detail: Detail::Components(parts), .. } = row
                && matches!(movie.member(entry, "components"), Value::Object(_))
            {
                let parts = show_components(parts, movie);
                movie.set_member(entry, "components", parts);
            } else {
                rows.push(row.show(movie));
            }
        }
        let rows = movie.create_array(&rows);
        movie.set_member(entry, "ItemCardInfoList", rows);
    }
}

fn show_components(parts: &[Part], movie: &mut dyn Movie) -> Value {
    let parts: Vec<_> = parts
        .iter()
        .map(|part| {
            create(
                movie,
                [
                    ("text", text(&part.name)),
                    ("count", Value::Unsigned(part.count)),
                    ("taggedForSearch", Value::Bool(part.is_tagged)),
                ],
            )
        })
        .collect();
    movie.create_array(&parts)
}

impl Row {
    /// Makes the object that a movie gets for it.
    fn show(&self, movie: &mut dyn Movie) -> Value {
        match self {
            Self::Figure { name, amount, change, detail } => {
                let more = match detail {
                    Detail::None => None,
                    Detail::Damage(kind) => Some(("damageType", Value::Unsigned(*kind as u32))),
                    Detail::Ammunition => Some(("damageType", Value::Unsigned(AMMUNITION))),
                    Detail::Precision(digits) => Some(("precision", Value::Unsigned(*digits))),
                    Detail::Sentence => Some(("showAsDescription", Value::Bool(true))),
                    Detail::Components(parts) => Some(("components", show_components(parts, movie))),
                };
                let amount = match amount {
                    Amount::None => Value::Undefined,
                    Amount::Text(amount) => text(amount),
                    Amount::Number(amount) => number(*amount),
                    Amount::Whole(amount) => Value::Integer(*amount),
                };
                let usual = [
                    ("text", text(name)),
                    ("value", amount),
                    ("difference", number(change.difference)),
                    ("diffRating", Value::Integer(change.rating)),
                ];
                create(movie, usual.into_iter().chain(more))
            }
            Self::Effect { name, magnitude, duration, is_in_percent } => {
                let duration = duration.map(|duration| {
                    let Duration { seconds, is_each_second } = duration;
                    [("duration", number(seconds)), ("scaleWithDuration", Value::Bool(is_each_second))]
                });
                let usual = [("text", text(name)), ("value", number(*magnitude))];
                let percent = ("showAsPercent", Value::Bool(*is_in_percent));
                create(movie, usual.into_iter().chain(duration.into_iter().flatten()).chain([percent]))
            }
            Self::Sentence(sentence) => {
                create(movie, [("text", text(sentence)), ("showAsDescription", Value::Bool(true))])
            }
        }
    }
}

/// The number that a card has for the picture of ammunition, where others have a [`Kind`].
const AMMUNITION: u32 = 10;

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

fn number(number: f32) -> Value {
    Value::Number(number.into())
}

/// Makes an object with these members.
pub(super) fn create(movie: &mut dyn Movie, members: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let created = movie.create_object(None);
    if let Value::Object(object) = &created {
        for (name, value) in members {
            movie.set_member(object, name, value);
        }
    }
    created
}

/// Whether nobody can wear both, as they are on the same part of the body.
pub(super) fn overlaps(one: Object<'_>, other: Object<'_>) -> bool {
    one.body_parts() & other.body_parts() != 0
}

/// Whether it is a grenade or a mine.
pub(super) fn is_thrown(object: Object<'_>) -> bool {
    matches!(object, Object::Weapon(form) if matches!(form.data.stats.kind, Some(WeaponKind::Grenade | WeaponKind::Mine)))
}

/// Whether it is a weapon for hitting others with.
pub(super) fn is_melee(object: Object<'_>) -> bool {
    use WeaponKind::{Dagger, HandToHand, Mace, OneHandAxe, OneHandSword, TwoHandAxe, TwoHandSword};
    let Object::Weapon(form) = object else { return false };
    match form.data.stats.kind {
        None | Some(HandToHand | OneHandSword | Dagger | OneHandAxe | Mace | TwoHandSword | TwoHandAxe) => true,
        Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine) => false,
    }
}

/// How fast one swings a weapon, as a key for translations.
fn melee_speed_name(speed: u32) -> &'static str {
    const NAMES: [&str; 5] = ["$VERY SLOW", "$SLOW", "$MEDIUM", "$FAST", "$VERY FAST"];
    NAMES.get(speed as usize).copied().unwrap_or_default()
}

fn magnitude_of(applied: &AppliedEffect, effect: &MagicEffect) -> f32 {
    if effect.flags & MagicEffect::HAS_NO_MAGNITUDE == 0 { applied.magnitude } else { 0.0 }
}

/// The nearest whole number. A half goes up.
pub(super) fn rounded(number: f32) -> f32 {
    let whole = number.trunc();
    if number - whole >= 0.5 { whole + 1.0 } else { whole }
}
