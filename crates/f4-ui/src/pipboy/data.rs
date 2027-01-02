//! The tree of named values that its pages and its movie read.
//!
//! Each of the eleven [groups](Group) is filled by one part of the game, which changes single values when something
//! happens. The tree knows which groups are [different](Tree::take_changes) since somebody asked last, so that the
//! menu hands only those to its movie.
//!
//! ```
//! use f4_core::name::Name;
//! use f4_ui::pipboy::data::{Group, New, Tree};
//!
//! let mut tree = Tree::default();
//! let quest = tree.push(tree.group(Group::Quests), New::Object);
//! let is_active = tree.insert(quest, Name::new("active"), false);
//! tree.take_changes();
//!
//! tree.set(is_active, true);
//! assert!(tree.take_changes().eq([Group::Quests]));
//! ```

use std::{cmp::Ordering, collections::HashMap, mem, sync::Arc};

use f4_core::name::Name;

use crate::movie;

/// Something in a [`Tree`]: a value, a list, or an object.
///
/// Its [number](Self::number) is never given to anything else. What is gone has no value, no members and no items, and
/// changing it or adding to it does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Entry(u32);

impl Entry {
    /// What the movie and the game call it when they talk about a marker, for example.
    pub fn number(self) -> u32 {
        self.0
    }

    /// The entry that has a number. There may be none in the tree.
    pub fn from_number(number: u32) -> Self {
        Self(number)
    }
}

/// A single value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Yes or no.
    Bool(bool),
    /// A whole number.
    Integer(i32),
    /// A whole number that is not negative, such as the number of a form.
    Unsigned(u32),
    /// Any number.
    Number(f32),
    /// Text.
    Text(Arc<str>),
}

impl Value {
    /// Whether the movie has to hear of this after `old`.
    ///
    /// What is no number (NaN) differs from nothing, as in the original.
    fn differs_from(&self, old: &Self) -> bool {
        match (self, old) {
            (Self::Number(new), Self::Number(old)) => new.partial_cmp(old).is_some_and(Ordering::is_ne),
            _ => self != old,
        }
    }
}

macro_rules! value_from {
    ($($type:ty => $kind:ident),*) => {$(
        impl From<$type> for Value {
            fn from(value: $type) -> Self {
                Self::$kind(value.into())
            }
        }
    )*};
}
value_from!(bool => Bool, i32 => Integer, u32 => Unsigned, f32 => Number, &str => Text, Arc<str> => Text);

impl From<&Value> for movie::Value {
    fn from(value: &Value) -> Self {
        match *value {
            Value::Bool(value) => value.into(),
            Value::Integer(value) => value.into(),
            Value::Unsigned(value) => value.into(),
            Value::Number(value) => value.into(),
            Value::Text(ref value) => Arc::clone(value).into(),
        }
    }
}

/// What is added to a [`Tree`].
#[derive(Clone, Debug, PartialEq)]
pub enum New {
    /// A single value.
    Value(Value),
    /// A list without items.
    List,
    /// An object without members.
    Object,
}

impl<T: Into<Value>> From<T> for New {
    fn from(value: T) -> Self {
        Self::Value(value.into())
    }
}

/// A part of the [`Tree`] that changes on its own, and that one page or a part of it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Limbs, and effects that last.
    Stats,
    /// Strength, perception and so on.
    Special,
    /// The player's perks.
    Perks,
    /// The player's things.
    Inventory,
    /// Quests and their objectives.
    Quests,
    /// Settlements.
    Workshops,
    /// What is counted, such as locks that were picked.
    Log,
    /// Both maps, with their markers.
    Map,
    /// Stations.
    Radio,
    /// What is always shown, such as health and the date.
    PlayerInfo,
    /// Whether the player can use the Pip-Boy now.
    Status,
}

impl Group {
    /// All of them, in the order in which they are filled and handed to the movie.
    pub const ALL: [Self; 11] = [
        Self::Stats,
        Self::Special,
        Self::Perks,
        Self::Inventory,
        Self::Quests,
        Self::Workshops,
        Self::Log,
        Self::Map,
        Self::Radio,
        Self::PlayerInfo,
        Self::Status,
    ];

    /// What it is called in the tree, and whether it is an object or a list.
    fn describe(self) -> (&'static str, New) {
        match self {
            Self::Stats => ("Stats", New::Object),
            Self::Special => ("Special", New::List),
            Self::Perks => ("Perks", New::List),
            Self::Inventory => ("Inventory", New::Object),
            Self::Quests => ("Quests", New::List),
            Self::Workshops => ("Workshop", New::List),
            Self::Log => ("Log", New::List),
            Self::Map => ("Map", New::Object),
            Self::Radio => ("Radio", New::List),
            Self::PlayerInfo => ("PlayerInfo", New::Object),
            Self::Status => ("Status", New::Object),
        }
    }
}

/// All that the Pip-Boy shows.
#[derive(Debug)]
pub struct Tree {
    /// By their number. Their order here means nothing.
    nodes: HashMap<Entry, Node>,
    next: u32,
    root: Entry,
    groups: [Entry; Group::ALL.len()],
}

#[derive(Debug)]
struct Node {
    /// What it is in. Only the root is in nothing.
    parent: Option<Entry>,
    /// Whether it, or something in it, is different since the last [`Tree::take_changes`].
    is_changed: bool,
    content: Content,
}

#[derive(Debug)]
enum Content {
    Value(Value),
    List(Vec<Entry>),
    /// In the order in which they were added. Objects have few members, so nothing better is needed to find one.
    Object(Vec<(Name, Entry)>),
}

impl From<New> for Content {
    fn from(new: New) -> Self {
        match new {
            New::Value(value) => Self::Value(value),
            New::List => Self::List(Vec::new()),
            New::Object => Self::Object(Vec::new()),
        }
    }
}

impl Default for Tree {
    /// A tree with all groups, which are empty.
    fn default() -> Self {
        let mut tree = Self { nodes: HashMap::new(), next: 0, root: Entry(0), groups: [Entry(0); _] };
        tree.root = tree.create(None, New::Object);
        tree.groups = Group::ALL.map(|group| {
            let (name, new) = group.describe();
            tree.insert(tree.root, Name::new(name), new)
        });
        tree
    }
}

impl Tree {
    /// The object that has all groups as its members.
    pub fn root(&self) -> Entry {
        self.root
    }

    /// The object or list of a group. It is always the same one.
    pub fn group(&self, group: Group) -> Entry {
        self.groups[group as usize]
    }

    /// The value of an entry, if it is a single one.
    pub fn value(&self, entry: Entry) -> Option<&Value> {
        match &self.nodes.get(&entry)?.content {
            Content::Value(value) => Some(value),
            Content::List(_) | Content::Object(_) => None,
        }
    }

    /// The items of a list. What is no list has none.
    pub fn items(&self, list: Entry) -> &[Entry] {
        match self.nodes.get(&list).map(|node| &node.content) {
            Some(Content::List(items)) => items,
            _ => &[],
        }
    }

    /// The members of an object, in the order in which they were added. What is no object has none.
    pub fn members(&self, object: Entry) -> &[(Name, Entry)] {
        match self.nodes.get(&object).map(|node| &node.content) {
            Some(Content::Object(members)) => members,
            _ => &[],
        }
    }

    /// The member of an object that has a name.
    pub fn member(&self, object: Entry, name: Name) -> Option<Entry> {
        self.members(object).iter().find(|(other, _)| *other == name).map(|(_, member)| *member)
    }

    /// Whether an entry, or something in it, is different since the last [`take_changes`](Self::take_changes).
    pub fn is_changed(&self, entry: Entry) -> bool {
        self.nodes.get(&entry).is_some_and(|node| node.is_changed)
    }

    /// Changes a single value. Lists and objects stay as they are.
    pub fn set(&mut self, entry: Entry, value: impl Into<Value>) {
        let value = value.into();
        if let Some(Node { content: Content::Value(old), .. }) = self.nodes.get_mut(&entry)
            && value.differs_from(old)
        {
            *old = value;
            self.mark(entry);
        }
    }

    /// Adds a member to an object, in the place of the one that had the name.
    pub fn insert(&mut self, object: Entry, name: Name, new: impl Into<New>) -> Entry {
        self.remove(object, name);
        let member = self.create(Some(object), new.into());
        if let Some(Content::Object(members)) = self.content(object) {
            members.push((name, member));
            self.mark(object);
        } else {
            self.forget(member);
        }
        member
    }

    /// Adds an item at the end of a list.
    pub fn push(&mut self, list: Entry, new: impl Into<New>) -> Entry {
        self.insert_at(list, self.items(list).len(), new)
    }

    /// Adds an item to a list, before the one that is at `index` now, or else at the end.
    pub fn insert_at(&mut self, list: Entry, index: usize, new: impl Into<New>) -> Entry {
        let item = self.create(Some(list), new.into());
        if let Some(Content::List(items)) = self.content(list) {
            items.insert(index.min(items.len()), item);
            self.mark(list);
        } else {
            self.forget(item);
        }
        item
    }

    /// Removes a member of an object, if there is one with that name.
    pub fn remove(&mut self, object: Entry, name: Name) {
        if let Some(Content::Object(members)) = self.content(object)
            && let Some(index) = members.iter().position(|(other, _)| *other == name)
        {
            let (_, member) = members.remove(index);
            self.forget(member);
            self.mark(object);
        }
    }

    /// Removes the item of a list at `index`, if there is one.
    pub fn remove_at(&mut self, list: Entry, index: usize) {
        if let Some(Content::List(items)) = self.content(list)
            && index < items.len()
        {
            let item = items.remove(index);
            self.forget(item);
            self.mark(list);
        }
    }

    /// Removes all items of a list, or all members of an object.
    pub fn clear(&mut self, entry: Entry) {
        let removed = self.content(entry).map_or_else(Vec::new, take_children);
        if !removed.is_empty() {
            removed.into_iter().for_each(|child| self.forget(child));
            self.mark(entry);
        }
    }

    /// The groups that are different since this was called last, in their order.
    pub fn take_changes(&mut self) -> impl Iterator<Item = Group> + use<> {
        let changed = Group::ALL.map(|group| self.is_changed(self.group(group)));
        self.unmark(self.root);
        Group::ALL.into_iter().zip(changed).filter(|(_, is_changed)| *is_changed).map(|(group, _)| group)
    }

    /// Whether the values mean something now. They do not while a game is loaded.
    pub fn is_available(&self) -> bool {
        let status = self.group(Group::Status);
        let flag = self.member(status, Name::new("IsDataUnavailable"));
        flag.and_then(|flag| self.value(flag)) != Some(&Value::Bool(true))
    }

    fn content(&mut self, entry: Entry) -> Option<&mut Content> {
        self.nodes.get_mut(&entry).map(|node| &mut node.content)
    }

    /// Makes a node that is not in its parent's list yet.
    fn create(&mut self, parent: Option<Entry>, new: New) -> Entry {
        let entry = Entry(self.next);
        self.next = self.next.wrapping_add(1);
        self.nodes.insert(entry, Node { parent, is_changed: true, content: new.into() });
        entry
    }

    /// Removes a node that is in no list any more, with all that is in it.
    fn forget(&mut self, entry: Entry) {
        if let Some(mut node) = self.nodes.remove(&entry) {
            take_children(&mut node.content).into_iter().for_each(|child| self.forget(child));
        }
    }

    /// Notes that an entry is different, and so is what it is in.
    fn mark(&mut self, entry: Entry) {
        let mut next = Some(entry);
        while let Some(node) = next.and_then(|entry| self.nodes.get_mut(&entry))
            && !mem::replace(&mut node.is_changed, true)
        {
            next = node.parent;
        }
    }

    fn unmark(&mut self, entry: Entry) {
        let Some(node) = self.nodes.get_mut(&entry) else { return };
        if mem::replace(&mut node.is_changed, false) {
            let children = match &node.content {
                Content::Value(_) => return,
                Content::List(items) => items.clone(),
                Content::Object(members) => members.iter().map(|(_, member)| *member).collect(),
            };
            children.into_iter().for_each(|child| self.unmark(child));
        }
    }
}

fn take_children(content: &mut Content) -> Vec<Entry> {
    match content {
        Content::Value(_) => Vec::new(),
        Content::List(items) => mem::take(items),
        Content::Object(members) => mem::take(members).into_iter().map(|(_, member)| member).collect(),
    }
}

/// Fills one [`Group`], and keeps it as the game is.
///
/// `E` is the part of the game that it reads. Whatever it needs to find its entries again is up to it.
pub trait Source<E> {
    /// The group that it fills.
    fn group(&self) -> Group;

    /// Fills the group, which is empty. This happens when a game begins or was loaded.
    fn fill(&mut self, tree: &mut Tree, engine: &E, is_new_game: bool);

    /// Takes over what has changed in the game since the last frame.
    fn update(&mut self, tree: &mut Tree, engine: &E);

    /// Forgets all that it knows. The tree forgets its group by itself.
    fn clear(&mut self) {}
}

/// Empties all groups, and fills them again.
pub(super) fn refill<E>(sources: &mut [Box<dyn Source<E>>], tree: &mut Tree, engine: &E, is_new_game: bool) {
    for source in sources.iter_mut().rev() {
        source.clear();
        tree.clear(tree.group(source.group()));
    }
    for source in sources {
        source.fill(tree, engine, is_new_game);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Entry, Group, New, Tree, Value};

    fn changes(tree: &mut Tree) -> Vec<Group> {
        tree.take_changes().collect()
    }

    #[test]
    fn all_groups_are_new_once() {
        let mut tree = Tree::default();
        assert_eq!(changes(&mut tree), Group::ALL);
        assert_eq!(changes(&mut tree), []);
        assert_eq!(tree.members(tree.root()).len(), Group::ALL.len());
    }

    #[test]
    fn what_is_gone_changes_nothing() {
        let mut tree = Tree::default();
        let list = tree.push(tree.group(Group::Log), New::List);
        let item = tree.push(list, 1);
        tree.clear(tree.group(Group::Log));
        changes(&mut tree);

        tree.set(item, 2);
        let added = tree.push(list, 3);
        tree.remove_at(list, 0);
        tree.insert(item, Name::new("text"), "no object");
        assert_eq!([item, added].map(|entry| tree.value(entry).cloned()), [None, None]);
        assert_eq!(changes(&mut tree), []);
        assert_eq!(tree.nodes.len(), 1 + Group::ALL.len(), "nothing is left behind");
    }

    #[test]
    fn lists_and_objects_have_no_value_to_set() {
        let mut tree = Tree::default();
        let map = tree.group(Group::Map);
        let member = tree.insert(map, Name::new("Local"), New::Object);
        changes(&mut tree);
        tree.set(map, 7);
        tree.push(map, 7);
        tree.insert(tree.group(Group::Radio), Name::new("Local"), 7);
        assert_eq!((tree.member(map, Name::new("Local")), changes(&mut tree)), (Some(member), vec![]));
    }

    #[test]
    fn an_index_that_is_too_high_is_the_end() {
        let mut tree = Tree::default();
        let list = tree.group(Group::Radio);
        for (index, number) in [(0, 1), (9, 3), (1, 2)] {
            tree.insert_at(list, index, number);
        }
        tree.remove_at(list, 3);
        let numbers: Vec<_> = tree.items(list).iter().filter_map(|item| tree.value(*item).cloned()).collect();
        assert_eq!(numbers, [1, 2, 3].map(Value::Integer));
    }

    #[test]
    fn entries_are_found_by_the_number_that_a_movie_has() {
        let mut tree = Tree::default();
        let marker = tree.push(tree.group(Group::Quests), 5_u32);
        assert_eq!(tree.value(Entry::from_number(marker.number())), Some(&Value::Unsigned(5)));
        assert_eq!(tree.value(Entry::from_number(u32::MAX)), None);
    }
}
