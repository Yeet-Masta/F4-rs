//! What the player did, in numbers: [`Group::Log`] of the tree, and the page that shows it.

use std::collections::HashMap;

use f4_core::name::Name;

use super::{
    data::{Entry, Group, New, Source, Tree, Value},
    menu::{Host, Part},
    rows,
};
use crate::{
    menu::Reach,
    movie::{self, Movie, Object},
};

/// A group of numbers that the page has a title for.
///
/// The game counts more than these, such as the best scores of games on holotapes. No page shows that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    /// What fits nowhere else.
    General,
    /// Quests and their objectives.
    Quest,
    /// Who was killed, and how.
    Combat,
    /// What was made, and what for.
    Crafting,
    /// What is forbidden.
    Crime,
}

impl Category {
    /// All of them, in the order of the page.
    pub const ALL: [Self; 5] = [Self::General, Self::Quest, Self::Combat, Self::Crafting, Self::Crime];

    /// Its title, which the movie translates.
    pub fn title(self) -> &'static str {
        match self {
            Self::General => "$General",
            Self::Quest => "$Quest",
            Self::Combat => "$Combat",
            Self::Crafting => "$Crafting",
            Self::Crime => "$Crime",
        }
    }
}

/// One of the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Statistic<'a> {
    /// The name that scripts use, by which [changes](Deeds::changes) are told.
    pub name: Name,
    /// What the player reads.
    pub title: &'a str,
    /// The group that it is in.
    pub category: Category,
    /// How much it is.
    pub value: i32,
    /// Whether the page has a line for it also if it is 0. It does not for quests of a faction that the player may not
    /// know yet.
    pub is_shown_at_zero: bool,
}

/// What the player did, as far as the Pip-Boy shows it.
pub trait Deeds {
    /// All numbers of the groups that the page shows, in the order of the page.
    fn statistics(&self) -> Vec<Statistic<'_>>;

    /// The names of the numbers that were counted since the last frame, and how much they are now. Those of other groups
    /// can be there too.
    fn changes(&self) -> &[(Name, i32)];
}

/// Names of values in the tree. The movie calls them the same.
mod names {
    pub const TEXT: &str = "text";
    pub const LIST: &str = "statArray";
    pub const VALUE: &str = "value";
    /// The movie does not get this one.
    pub const IS_SHOWN_AT_ZERO: &str = "showIfZero";
}

/// Fills [`Group::Log`].
#[derive(Clone, Debug, Default)]
pub struct Log {
    /// Where the tree has each number.
    values: HashMap<Name, Entry>,
}

impl<E: Deeds> Source<E> for Log {
    fn group(&self) -> Group {
        Group::Log
    }

    fn fill(&mut self, tree: &mut Tree, deeds: &E, _: bool) {
        let lists = Category::ALL.map(|category| {
            let object = tree.push(tree.group(Group::Log), New::Object);
            tree.insert(object, Name::new(names::TEXT), category.title());
            tree.insert(object, Name::new(names::LIST), New::List)
        });
        for statistic in deeds.statistics() {
            let object = tree.push(lists[statistic.category as usize], New::Object);
            tree.insert(object, Name::new(names::TEXT), statistic.title);
            let value = tree.insert(object, Name::new(names::VALUE), statistic.value);
            tree.insert(object, Name::new(names::IS_SHOWN_AT_ZERO), statistic.is_shown_at_zero);
            self.values.insert(statistic.name, value);
        }
    }

    fn update(&mut self, tree: &mut Tree, deeds: &E) {
        for (name, value) in deeds.changes() {
            if let Some(entry) = self.values.get(name) {
                tree.set(*entry, *value);
            }
        }
    }

    fn clear(&mut self) {
        self.values.clear();
    }
}

/// Shows [`Group::Log`].
#[derive(Clone, Copy, Debug, Default)]
pub struct LogPage;

impl LogPage {
    /// Fills the list `GeneralStatsList` of `info` with a list for each [`Category`].
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        let movie::Value::Object(list) = movie.member(info, "GeneralStatsList") else { return };
        let mut categories = Vec::new();
        for &category in tree.items(tree.group(Group::Log)) {
            let mut lines = Vec::new();
            for &line in rows::items(tree, category, names::LIST) {
                let is_shown_at_zero = rows::value(tree, line, names::IS_SHOWN_AT_ZERO) == Some(&Value::Bool(true));
                if is_shown_at_zero || rows::value(tree, line, names::VALUE) != Some(&Value::Integer(0)) {
                    let members = [names::TEXT, names::VALUE].map(|name| (name, rows::shown(tree, line, name)));
                    lines.push(rows::create(movie, members));
                }
            }
            let lines = movie.create_array(&lines);
            let title = rows::shown(tree, category, names::TEXT);
            categories.push(rows::create(movie, [(names::TEXT, title), (names::LIST, lines)]));
        }
        rows::replace(movie, &list, categories);
    }
}

impl<E: Host> Part<E> for LogPage {
    fn group(&self) -> Group {
        Group::Log
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }
}
