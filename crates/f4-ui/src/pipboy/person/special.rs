//! The seven attributes: S.P.E.C.I.A.L.

use f4_core::name::Name;
use f4_forms::{FormId, Link, actor_value::ActorValue};

use super::{News, Person, shown, value, whole};
use crate::{
    menu::Reach,
    movie::{Movie, Object, Value},
    pipboy::{
        data::{Entry, Group, New, Source, Tree},
        menu::{Host, Part},
    },
};

const COUNT: u32 = 7;

/// The actor values of the attributes, which follow each other.
fn attributes() -> impl Iterator<Item = Link<ActorValue>> {
    (0..COUNT).map(|place| Link::new(FormId(value::STRENGTH.0 + place)))
}

/// Fills [`Group::Special`].
#[derive(Clone, Debug, Default)]
pub struct Special {
    attributes: Vec<Attribute>,
}

/// What the tree has for an attribute.
#[derive(Clone, Copy, Debug)]
struct Attribute {
    attribute: Link<ActorValue>,
    now: Entry,
    /// What effects and the like add to it.
    modifier: Entry,
}

impl Attribute {
    fn update(&self, tree: &mut Tree, person: &impl Person) {
        tree.set(self.now, whole(person.value(self.attribute)));
        tree.set(self.modifier, whole(person.changes(self.attribute).total()));
    }
}

impl<E: Person> Source<E> for Special {
    fn group(&self) -> Group {
        Group::Special
    }

    fn fill(&mut self, tree: &mut Tree, person: &E, _: bool) {
        let list = tree.group(Group::Special);
        self.attributes = attributes()
            .map(|attribute| {
                let form = person.forms().get(attribute);
                let title = form.and_then(|form| form.data.title.as_deref()).unwrap_or_default();
                let description = form.and_then(|form| form.data.description.as_deref()).unwrap_or_default();
                let object = tree.push(list, New::Object);
                let mut insert = |name, new: New| tree.insert(object, Name::new(name), new);
                insert("Name", title.into());
                let [now, modifier] = ["Value", "Modifier"].map(|name| insert(name, 0.into()));
                insert("Description", description.into());
                let attribute = Attribute { attribute, now, modifier };
                attribute.update(tree, person);
                attribute
            })
            .collect();
    }

    fn update(&mut self, tree: &mut Tree, person: &E) {
        for news in person.news() {
            if let News::Value(changed) = news
                && let Some(attribute) = self.attributes.iter().find(|other| other.attribute == *changed)
            {
                attribute.update(tree, person);
            }
        }
    }

    fn clear(&mut self) {
        self.attributes.clear();
    }
}

/// Hands [`Group::Special`] to the movie.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpecialPage;

impl SpecialPage {
    /// Changes the objects that the list `SPECIALList` of `info` has already, one for each attribute.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        let Value::Object(list) = movie.member(info, "SPECIALList") else { return };
        let places = movie.elements(&list);
        for (place, &attribute) in places.iter().zip(tree.items(tree.group(Group::Special))) {
            let Value::Object(place) = place else { continue };
            for (name, member) in
                [("text", "Name"), ("value", "Value"), ("modifier", "Modifier"), ("description", "Description")]
            {
                movie.set_member(place, name, shown(tree, tree.member(attribute, Name::new(member))));
            }
        }
    }
}

impl<E: Host> Part<E> for SpecialPage {
    fn group(&self) -> Group {
        Group::Special
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }
}
