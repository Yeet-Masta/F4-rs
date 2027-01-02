//! What a script says about its source for people: groups of properties, and the order of the members of structs.

use std::collections::{HashMap, HashSet, hash_map::Entry};

use f4_core::name::Name;
use f4_formats::script::{PropertyGroup, Script};

use super::{About, Flags, LinkProblem, LinkWarning, Progress, Property};

/// Properties that the editor and the console show together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// What it is called. Properties that are in no group are in the one with an empty name.
    pub name: Name,
    /// What its script says about it, such as `CollapsedOnRef`.
    pub flags: Flags,
    /// Its properties.
    pub properties: Vec<Name>,
}

impl Group {
    /// A group without anything in it.
    fn new(name: Name) -> Self {
        Self { name, flags: Flags::default(), properties: Vec::new() }
    }
}

/// Whether the groups of parents count too, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parents {
    /// Those of parents come first. What a class says about a group goes before what its parents say.
    First,
    /// Only the class itself counts.
    Without,
    /// Those of parents come last.
    Last,
}

/// What a script says about the source of a class. What it says twice is there once.
#[derive(Debug)]
pub(super) struct Layout<'a> {
    groups: Vec<(&'a PropertyGroup, Vec<Name>)>,
    /// The members of each struct in order.
    structs: HashMap<Name, Vec<Name>>,
}

impl<'a> Layout<'a> {
    pub fn of(script: &'a Script, class: Name, problems: &mut Vec<LinkProblem>) -> Self {
        let mut warn = |warning: LinkWarning| problems.push(warning.into());
        let mut layout = Self { groups: Vec::new(), structs: HashMap::new() };
        let Some(debug) = &script.debug else { return layout };

        let mut grouped = HashSet::new();
        for group in debug.groups.iter().filter(|group| group.object == class) {
            let mut properties = Vec::with_capacity(group.properties.len());
            for &property in &group.properties {
                if grouped.insert(property) {
                    properties.push(property);
                } else {
                    warn(LinkWarning::PropertyAgain { property, group: group.name, class });
                }
            }
            // The properties of the second one do not count as being in the first.
            if layout.groups.iter().any(|(first, _)| first.name == group.name) {
                warn(LinkWarning::GroupAgain { group: group.name, class });
            } else {
                layout.groups.push((group, properties));
            }
        }

        for order in debug.structs.iter().filter(|order| order.object == class) {
            let mut members = Vec::with_capacity(order.members.len());
            for &member in &order.members {
                if members.contains(&member) {
                    warn(LinkWarning::MemberAgain { member, name: order.name, class });
                } else {
                    members.push(member);
                }
            }
            match layout.structs.entry(order.name) {
                Entry::Vacant(place) => _ = place.insert(members),
                Entry::Occupied(_) => warn(LinkWarning::OrderAgain { name: order.name, class }),
            }
        }
        layout
    }

    /// The members of a struct in the order of the source, as far as the script says it.
    pub fn members(&self, name: Name) -> &[Name] {
        self.structs.get(&name).map_or(&[], Vec::as_slice)
    }

    /// The groups of a class with these properties. Those that are in no group get one of their own.
    pub fn groups(
        &self,
        script: &Script,
        class: Name,
        properties: &HashMap<Name, Property>,
        problems: &mut Vec<LinkProblem>,
    ) -> Vec<Group> {
        let mut warn = |warning: LinkWarning| problems.push(warning.into());
        if self.groups.is_empty() {
            return Vec::new();
        }
        let mut left: HashSet<_> = properties.keys().copied().collect();
        let mut groups = Vec::with_capacity(self.groups.len());
        for (source, named) in &self.groups {
            let group = source.name;
            if named.is_empty() {
                warn(LinkWarning::EmptyGroup { group, class });
                continue;
            }
            let (known, unknown): (Vec<_>, Vec<_>) = named.iter().partition(|&name| left.remove(name));
            for property in unknown {
                warn(LinkWarning::NoProperty { property, group, class });
            }
            groups.push(Group { name: group, flags: Flags::of(source.user_flags, script), properties: known });
        }

        let left = in_order(left);
        for &property in &left {
            warn(LinkWarning::NoGroup { property, class });
        }
        if !left.is_empty() {
            add(&mut groups, Name::new("")).properties.extend(left);
        }
        groups
    }
}

impl About<'_> {
    /// The groups of properties, each once. Classes that have none have all properties in the one with an empty name.
    pub fn property_groups(&self, parents: Parents) -> Vec<Group> {
        let mut family: Vec<_> = self.family().collect();
        match parents {
            Parents::First => family.reverse(),
            Parents::Without => family.truncate(1),
            Parents::Last => {}
        }

        let (mut merged, everything_else) = (Vec::new(), Name::new(""));
        for class in family {
            if class.groups.is_empty() && !class.properties.is_empty() {
                let found = add(&mut merged, everything_else);
                // What is in a broken parent shows only if its script has groups.
                if class.progress == Progress::Linked {
                    found.properties.extend(class.properties.keys());
                }
            }
            for group in &class.groups {
                let found = add(&mut merged, group.name);
                found.properties.extend(&group.properties);
                // The original keeps no flags in the other cases.
                if parents == Parents::First {
                    found.flags = group.flags.clone();
                }
            }
        }
        for group in merged.iter_mut().filter(|group| group.name == everything_else) {
            group.properties = in_order(group.properties.drain(..));
        }
        merged
    }
}

/// The group with this name, which is added if it is not there.
fn add(groups: &mut Vec<Group>, name: Name) -> &mut Group {
    let place = groups.iter().position(|group| group.name == name).unwrap_or_else(|| {
        groups.push(Group::new(name));
        groups.len() - 1
    });
    &mut groups[place]
}

/// Sorts names without looking at their case.
fn in_order(names: impl IntoIterator<Item = Name>) -> Vec<Name> {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}
