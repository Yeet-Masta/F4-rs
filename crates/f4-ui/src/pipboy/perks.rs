//! The perks that the player has.

use f4_core::name::Name;
use f4_forms::{Form, Forms, Link, perk::Perk};

use super::{
    data::{Entry, Group, New, Source, Tree},
    menu::{Host, Part},
    person::{News, Person, create, replace_items},
};
use crate::{
    menu::Reach,
    movie::{self, Movie, Object, Value},
};

/// Fills [`Group::Perks`] with all perks that players can have, also with those that this one does not have.
#[derive(Clone, Debug, Default)]
pub struct Perks {
    /// Each perk, by its lowest rank.
    listed: Vec<Listed>,
}

/// What the tree has for a perk.
#[derive(Clone, Copy, Debug)]
struct Listed {
    lowest: Link<Perk>,
    /// The highest rank that the player has.
    rank: Entry,
}

/// Adds a perk with all its ranks to the tree, if players can have it.
fn add(tree: &mut Tree, perk: &Form<Perk>, listed: &[Listed], person: &impl Person) -> Option<Listed> {
    let forms: &Forms = person.forms();
    let ranks = person.ranks(perk);
    let lowest = *ranks.perks.first()?;
    let form = forms.get(lowest)?;
    let is_listed = listed.iter().any(|other| other.lowest == lowest);
    if ranks.count == 0 || form.data.is_hidden || is_listed || !person.suits(form) {
        return None;
    }

    let object = tree.push(tree.group(Group::Perks), New::Object);
    let mut insert = |name, new: New| tree.insert(object, Name::new(name), new);
    insert("Name", form.data.title.as_deref().unwrap_or_default().into());
    insert("MaxRank", ranks.count.into());
    insert("Clip", lowest.id.0.into());
    insert("SWFFile", form.data.movie.as_deref().unwrap_or_default().into());
    insert("ListVisible", (!person.is_training(form)).into());
    let rank = insert("Rank", ranks.held.into());
    let descriptions = insert("Perks", New::List);
    for place in 0..ranks.count as usize {
        // A perk alone has all its ranks itself.
        let perk = ranks.perks.get(place).or(ranks.perks.last()).and_then(|perk| forms.get(*perk));
        let description = perk.and_then(|perk| perk.data.description.as_deref()).unwrap_or_default();
        let object = tree.push(descriptions, New::Object);
        tree.insert(object, Name::new("Description"), description);
    }
    Some(Listed { lowest, rank })
}

impl<E: Person> Source<E> for Perks {
    fn group(&self) -> Group {
        Group::Perks
    }

    fn fill(&mut self, tree: &mut Tree, person: &E, _: bool) {
        self.listed.clear();
        for perk in person.forms().perks.iter().filter(|perk| !perk.is_deleted()) {
            self.listed.extend(add(tree, perk, &self.listed, person));
        }
    }

    fn update(&mut self, tree: &mut Tree, person: &E) {
        for news in person.news() {
            let News::Rank(perk) = news else { continue };
            let Some(perk) = person.forms().get(*perk) else { continue };
            let ranks = person.ranks(perk);
            let listed = self.listed.iter().find(|listed| Some(&listed.lowest) == ranks.perks.first());
            if let Some(listed) = listed {
                tree.set(listed.rank, ranks.held);
            }
        }
    }

    fn clear(&mut self) {
        self.listed.clear();
    }
}

/// Hands [`Group::Perks`] to the movie.
#[derive(Clone, Copy, Debug, Default)]
pub struct PerksPage;

impl PerksPage {
    /// Fills the list `PerksList` of `info` with the perks that the player has, but for those that only train an
    /// attribute.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        let member = |object, name| tree.member(object, Name::new(name));
        replace_items(movie, info, "PerksList", |movie| {
            let mut shown = Vec::new();
            for &perk in tree.items(tree.group(Group::Perks)) {
                let value =
                    |name| member(perk, name).and_then(|entry| tree.value(entry)).map_or(Value::Undefined, Value::from);
                let [rank, most] = ["Rank", "MaxRank"].map(|name| value(name).unsigned());
                if rank == 0 || !value("ListVisible").is_true() {
                    continue;
                }
                let descriptions: Vec<Value> = member(perk, "Perks")
                    .map_or(&[][..], |list| tree.items(list))
                    .iter()
                    .filter_map(|rank| tree.value(member(*rank, "Description")?))
                    .map(movie::Value::from)
                    .collect();
                let descriptions = movie.create_array(&descriptions);
                shown.push(create(
                    movie,
                    [
                        ("clipName", value("Clip")),
                        ("SWFFile", value("SWFFile")),
                        ("rank", rank.into()),
                        ("maxRank", most.into()),
                        ("text", value("Name")),
                        ("available", (rank < most).into()),
                        ("descriptions", descriptions),
                    ],
                ));
            }
            shown
        });
    }
}

impl<E: Host> Part<E> for PerksPage {
    fn group(&self) -> Group {
        Group::Perks
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }
}
