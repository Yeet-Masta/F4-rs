//! Cards in the tree: how the Pip-Boy writes them, and how it compares them with what the player wears.

use f4_forms::{
    FormId,
    actor_value::ActorValue,
    equipment::Ammo,
    magic::{AppliedEffect, Archetype, MagicEffect},
};

use super::{Stock, body, line::Line, names};
use crate::{
    items::{
        KnownForms, Object, Thing,
        card::{Amount, Card, Comparison, Detail, Numbers, Part, Ratings, Row, Writer, is_thrown},
        figures::Kind,
    },
    pipboy::data::{Entry, New, Tree, Value},
};

/// The names of the rows that are sorted by or compared.
pub(super) mod rows {
    pub const RATE: &str = "$ROF";
    pub const RANGE: &str = "$rng";
    pub const ACCURACY: &str = "$acc";
    pub const PRICE: &str = "$val";
    pub const WEIGHT: &str = "$wt";
}

/// The number that a row has for the picture of ammunition, where others have a [`Kind`].
pub(super) const AMMUNITION: u32 = 10;

/// What decides about cards.
#[derive(Clone, Debug)]
pub struct Rules {
    /// When something counts as better.
    pub ratings: Ratings,
    /// Numbers on cards.
    pub numbers: Numbers,
    /// `sItemCardMax`, in which `%s` stands for the name of health or action points.
    pub at_most: String,
}

/// Writes the card of a thing into its line, in place of an old one.
pub(super) fn write(
    tree: &mut Tree,
    line: Entry,
    thing: &Thing<'_>,
    stock: &dyn Stock,
    rules: &Rules,
    known: &KnownForms,
) {
    let writer = Writer {
        judge: stock.judge(),
        forms: stock.forms(),
        known,
        ratings: &rules.ratings,
        numbers: &rules.numbers,
        at_most: &rules.at_most,
    };
    tree.remove(line, *names::COMPONENTS);
    let list = tree.insert(line, *names::CARD, New::List);
    for row in rewrite(writer.card(thing, Comparison::default()), thing, stock) {
        if let Row::Figure { detail: Detail::Components(parts), .. } = &row {
            write_components(tree, line, parts);
        } else {
            write_row(tree, list, &row);
        }
    }
    let gain = health_gain(thing, stock, known);
    // A stimpak that takes no time gives no number.
    if gain == 0.0 || gain.is_nan() {
        tree.remove(line, *names::HEALTH_GAIN);
    } else {
        tree.insert(line, *names::HEALTH_GAIN, gain);
    }
}

/// Changes what the Pip-Boy writes in another way than other menus.
///
/// How much ammunition there is and the actor values that armor changes are whole numbers, ammunition that nobody can
/// have is missing, and a sentence about something legendary has the number 0.
fn rewrite(card: Card, thing: &Thing<'_>, stock: &dyn Stock) -> Vec<Row> {
    let forms = stock.forms();
    let has_short_name = |value: &ActorValue| value.abbreviation.as_ref().is_some_and(|name| !name.is_empty());
    let changed = thing.armor(forms).map_or(0, |armor| {
        let values = armor.actor_values.iter().filter_map(|(value, _)| forms.get(*value));
        values.filter(|value| has_short_name(&value.data)).count()
    });
    let ammo = thing.weapon(forms).and_then(|weapon| forms.get(weapon.stats.ammo?));
    let is_playable = ammo.is_none_or(|ammo| ammo.data.flags & Ammo::IS_NOT_PLAYABLE == 0);

    // The values that armor changes come before those of its magic.
    let mut whole = changed;
    let rows = card.rows.into_iter().filter_map(|mut row| {
        let Row::Figure { amount, detail, .. } = &mut row else { return Some(row) };
        match (&*detail, &*amount) {
            (Detail::Sentence, _) => *amount = Amount::Whole(0),
            (Detail::None, Amount::Number(value)) if whole > 0 => {
                whole -= 1;
                *amount = Amount::Whole(*value as i32);
            }
            (Detail::Ammunition, Amount::Text(text)) if let Ok(count) = text.parse::<u32>() => {
                if !is_playable {
                    return None;
                }
                *amount = Amount::Whole(count.cast_signed());
            }
            _ => {}
        }
        Some(row)
    });
    rows.collect()
}

fn write_components(tree: &mut Tree, line: Entry, parts: &[Part]) {
    let list = tree.insert(line, *names::COMPONENTS, New::List);
    for part in parts {
        let component = tree.push(list, New::Object);
        tree.insert(component, *names::TEXT, part.name.as_str());
        tree.insert(component, *names::COUNT, part.count);
        tree.insert(component, *names::IS_TAGGED, part.is_tagged);
    }
}

/// How the value of a row is written, by the number that the tree has for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValueKind {
    Whole,
    Text,
    Number,
}

fn write_row(tree: &mut Tree, list: Entry, row: &Row) {
    let entry = tree.push(list, New::Object);
    // What there is to compare is only known later.
    tree.insert(entry, *names::DIFFERENCE, 0.0);
    tree.insert(entry, *names::RATING, 0);
    let (text, value) = match row {
        Row::Figure { name, amount, .. } => (name, value_of(amount)),
        Row::Effect { name, magnitude, .. } => (name, (ValueKind::Number, (*magnitude).into())),
        Row::Sentence(text) => (text, (ValueKind::Whole, 0.into())),
    };
    tree.insert(entry, *names::TEXT, text.as_str());
    write_value(tree, entry, value);
    match row {
        Row::Figure { detail: Detail::Damage(kind), .. } => {
            tree.insert(entry, *names::DAMAGE_KIND, *kind as u32);
        }
        Row::Figure { detail: Detail::Ammunition, .. } => {
            tree.insert(entry, *names::DAMAGE_KIND, AMMUNITION);
        }
        Row::Figure { detail: Detail::Precision(digits), .. } => {
            tree.insert(entry, *names::PRECISION, *digits);
        }
        Row::Figure { detail: Detail::Sentence, .. } | Row::Sentence(_) => {
            tree.insert(entry, *names::IS_SENTENCE, true);
        }
        Row::Figure { detail: Detail::None | Detail::Components(_), .. } => {}
        Row::Effect { duration, is_in_percent, .. } => {
            if let Some(duration) = duration {
                tree.insert(entry, *names::DURATION, duration.seconds);
            }
            tree.insert(entry, *names::IS_IN_PERCENT, *is_in_percent);
            tree.insert(entry, *names::IS_EACH_SECOND, duration.is_some_and(|duration| duration.is_each_second));
        }
    }
}

fn value_of(amount: &Amount) -> (ValueKind, Value) {
    match amount {
        Amount::None => (ValueKind::Whole, 0.into()),
        Amount::Text(text) => (ValueKind::Text, text.as_str().into()),
        Amount::Number(number) => (ValueKind::Number, (*number).into()),
        Amount::Whole(number) => (ValueKind::Whole, (*number).into()),
    }
}

/// Writes the value of a row, or changes it, and says of which kind it is.
fn write_value(tree: &mut Tree, row: Entry, (kind, value): (ValueKind, Value)) {
    let parts = [(*names::VALUE, value), (*names::VALUE_KIND, (kind as u32).into())];
    for (name, value) in parts {
        match tree.member(row, name) {
            Some(old) => tree.set(old, value),
            None => {
                tree.insert(row, name, value);
            }
        }
    }
}

/// Changes how much of some ammunition a weapon has on its card, if it shoots that.
pub(super) fn write_shots(tree: &mut Tree, weapon: Entry, ammo: &str, shots: Option<u32>) {
    let rows = Line::new(tree, weapon).parts(*names::CARD).filter(|row| row.text() == ammo);
    let rows: Vec<_> = rows.map(|row| row.entry).collect();
    for row in rows {
        let amount = match shots {
            Some(shots) => Amount::Whole(shots.cast_signed()),
            None => Amount::Text("-".to_owned()),
        };
        write_value(tree, row, value_of(&amount));
    }
}

/// How much of their health food or a drug gives back to the player, where 1 is all of it.
fn health_gain(thing: &Thing<'_>, stock: &dyn Stock, known: &KnownForms) -> f32 {
    /// The flag of an effect that menus do not show.
    const IS_HIDDEN: u32 = 1 << 15;

    let Object::Ingestible(form) = thing.object else { return 0.0 };
    let (forms, judge) = (stock.forms(), stock.judge());
    // Who is hit by a syringe is not known yet, so that conditions do not count.
    let is_for_others = known.syringer_ammo.is_some_and(|label| thing.object.labels().contains(&label));
    let effects =
        form.data.magic.effects.iter().filter_map(|applied| Some((applied, &forms.get(applied.effect)?.data)));
    let shown = effects.filter(|(applied, effect)| {
        effect.flags & IS_HIDDEN == 0 && (is_for_others || judge.is_affected(applied, effect))
    });
    shown.fold(0.0, |sum, (applied, effect)| effect_gain(form.id, applied, effect, stock) + sum)
}

fn effect_gain(magic: FormId, applied: &AppliedEffect, effect: &MagicEffect, stock: &dyn Stock) -> f32 {
    /// The actor value for health.
    const HEALTH: FormId = FormId(0x2d4);
    /// The flag of an effect that is undone when it ends.
    const RECOVERS: u32 = 1 << 1;
    const PERCENT: f32 = 0.01;

    let judge = stock.judge();
    let [magnitude, seconds] = judge.effect(magic, applied, effect);
    let in_all = magnitude * seconds;
    if effect.archetype == Some(Archetype::Stimpak) {
        return in_all / seconds * PERCENT;
    }
    let is_each_second =
        effect.archetype == Some(Archetype::ValueModifier) && seconds > 0.0 && effect.flags & RECOVERS == 0;
    let heals = is_each_second && judge.changed_value(applied).is_some_and(|value| value.id == HEALTH);
    let health = if heals { stock.unhurt_health() } else { 0.0 };
    if health == 0.0 { 0.0 } else { in_all / health }
}

/// Compares the card of a line with those of what the player wears of the same kind. Only weapons and armor have
/// anything to compare.
pub(super) fn compare(
    tree: &mut Tree,
    line: Entry,
    object: Object<'_>,
    worn: &[(Object<'_>, Entry)],
    ratings: &Ratings,
) {
    let changes = match object {
        Object::Weapon(_) => compare_weapon(tree, line, object, worn, ratings),
        Object::Armor(_) => compare_armor(tree, line, object, worn, ratings),
        _ => return,
    };
    for Difference { row, difference, rating } in changes {
        let parts = [(*names::DIFFERENCE, Value::from(difference)), (*names::RATING, rating.into())];
        for (name, value) in parts {
            if let Some(entry) = tree.member(row, name) {
                tree.set(entry, value);
            }
        }
    }
}

/// How a row compares.
struct Difference {
    row: Entry,
    difference: f32,
    /// How many marks the movie draws for it, from -3 for much worse to 3 for much better.
    rating: i32,
}

/// Compares with the weapon in the player's hands, or with the grenade or mine that they have ready.
fn compare_weapon(
    tree: &Tree,
    line: Entry,
    object: Object<'_>,
    worn: &[(Object<'_>, Entry)],
    ratings: &Ratings,
) -> Vec<Difference> {
    let own = Line::new(tree, line);
    let other = worn.iter().rfind(|(other, _)| is_thrown(*other) == is_thrown(object));
    let other = other.map(|(_, entry)| Line::new(tree, *entry));
    let value = |row: Option<Line<'_>>| row.map_or(0.0, |row| row.number(*names::VALUE));

    let mut changes = Vec::new();
    for name in [rows::WEIGHT, rows::PRICE, rows::ACCURACY, rows::RANGE, rows::RATE] {
        let Some(row) = own.row(name) else { continue };
        let (new, old) = (value(Some(row)), value(other.and_then(|other| other.row(name))));
        let (difference, rating) = (new - old, ratings.rate(new, old));
        // To weigh less is better.
        let (difference, rating) = if name == rows::WEIGHT { (-difference, -rating) } else { (difference, rating) };
        changes.push(Difference { row: row.entry, difference, rating });
    }

    // All kinds of damage together say whether a weapon is better.
    let total =
        |line: &Line<'_>| Kind::ALL.into_iter().fold(0.0, |sum, kind| sum + value(line.damage_row(kind as u32)));
    let (new, old) = (total(&own), other.as_ref().map_or(0.0, total));
    let damage = Kind::ALL.into_iter().filter_map(|kind| own.damage_row(kind as u32));
    let (difference, rating) = (new - old, ratings.rate(new, old));
    changes.extend(damage.map(|row| Difference { row: row.entry, difference, rating }));
    changes
}

/// Compares with all that the player could not wear at the same time.
fn compare_armor(
    tree: &Tree,
    line: Entry,
    object: Object<'_>,
    worn: &[(Object<'_>, Entry)],
    ratings: &Ratings,
) -> Vec<Difference> {
    let own = Line::new(tree, line);
    let overlaps = |other: Object<'_>| body::parts(object) & body::parts(other) != 0;
    let replaced: Vec<_> =
        worn.iter().filter(|(other, _)| overlaps(*other)).map(|(_, entry)| Line::new(tree, *entry)).collect();
    let rows = Kind::ALL.into_iter().filter_map(|kind| Some((kind as u32, own.damage_row(kind as u32)?)));
    let differences = rows.map(|(kind, row)| {
        let value = row.number(*names::VALUE);
        let olds = replaced.iter().map(|old| old.damage_row(kind).map_or(0.0, |row| row.number(*names::VALUE)));
        let difference = olds.fold(value, |rest, old| rest - old);
        Difference { row: row.entry, difference, rating: ratings.rate(value, value - difference) }
    });
    differences.collect()
}

/// The name of some ammunition on the cards of weapons.
pub(super) fn ammo_title(object: Object<'_>) -> Option<&str> {
    let Object::Ammo(form) = object else { return None };
    Some(form.data.short_title.as_deref().unwrap_or_default())
}

/// Whether it is what the Junk Jet or the Syringer shoot, which are things and no bullets.
pub(super) fn is_loaded_thing(object: Object<'_>, known: &KnownForms) -> bool {
    known.loaded_ammo.iter().flatten().any(|ammo| ammo.id == object.id())
}
