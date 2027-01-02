//! A made-up world: a few people and things, what filters can name, and what can be known about all of them. The port asks
//! for that through its traits, and the game through stand-ins for its own functions.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_script::{
    Handle,
    registrations::{Eyes, FilterKind, Look, Nature, Nodes, Places, Spot},
};

pub const fn form(number: u32) -> FormId {
    FormId(number)
}

const fn alias(quest: u32, alias: u16) -> Handle {
    Handle::Alias { quest: FormId(quest), alias }
}

/// References. The first three are people.
pub const THINGS: [FormId; 5] = [form(0x100), form(0x101), form(0x102), form(0x103), form(0x104)];
/// How many of them are people.
pub const PEOPLE: usize = 3;
/// What people are made from.
pub const BASES: [FormId; 2] = [form(0x200), form(0x201)];
/// Weapons.
pub const WEAPONS: [FormId; 2] = [form(0x210), form(0x211)];
/// A miscellaneous item.
pub const ITEM: FormId = form(0x218);
/// Projectiles.
pub const PROJECTILES: [FormId; 2] = [form(0x220), form(0x221)];
/// Effects of magic.
pub const EFFECTS: [FormId; 2] = [form(0x230), form(0x231)];
/// A message.
pub const MESSAGE: FormId = form(0x240);
pub const KEYWORDS: [FormId; 2] = [form(0x300), form(0x301)];
pub const FACTION: FormId = form(0x310);
pub const COMPONENT: FormId = form(0x320);
/// Lists, with what is in them.
pub const LISTS: [(FormId, &[FormId]); 2] = [
    (form(0x330), &[THINGS[1], KEYWORDS[1], WEAPONS[1], PROJECTILES[0], BASES[1]]),
    (form(0x331), &[FACTION, EFFECTS[0], ITEM, COMPONENT]),
];
pub const QUESTS: [FormId; 2] = [form(0x400), form(0x401)];
/// Aliases. The last one is for many references.
pub const ALIASES: [Handle; 3] = [alias(0x400, 0), alias(0x400, 1), alias(0x401, 0)];
/// Something that has handles like a form, and that nobody finds.
pub const GONE: FormId = form(0x999);

/// The number that the original has for the type of a form.
pub fn type_of(form: FormId) -> u32 {
    match form.0 {
        0x100..0x103 => 0x41,
        0x103..0x110 => 0x40,
        0x200..0x210 => 0x2d,
        0x210..0x218 => 0x2b,
        0x218 => 0x23,
        0x220..0x230 => 0x33,
        0x230..0x240 => 0x15,
        0x240 => 0x6c,
        0x300..0x310 => 0x4,
        0x310 => 0xe,
        0x320 => 0x8,
        0x330..0x340 => 0x5e,
        0x400..0x410 => 0x50,
        _ => 0,
    }
}

pub fn all_forms() -> Vec<FormId> {
    let single = [ITEM, MESSAGE, FACTION, COMPONENT];
    let lists = LISTS.map(|(list, _)| list);
    [&THINGS[..], &BASES, &WEAPONS, &PROJECTILES, &EFFECTS, &KEYWORDS, &QUESTS, &single, &lists].concat()
}

/// Whether a form can have references.
pub fn is_bound(form: FormId) -> bool {
    matches!(type_of(form), 0x2d | 0x2b | 0x23 | 0x33)
}

/// Whether a form can be in an inventory.
pub fn is_item(form: FormId) -> bool {
    matches!(type_of(form), 0x2b | 0x23)
}

pub fn is_reference(form: FormId) -> bool {
    THINGS.contains(&form)
}

/// What is true in the world now.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Forms that are gone for now.
    pub gone: HashSet<FormId>,
    /// Which forms have which keywords.
    pub keywords: HashSet<(FormId, FormId)>,
    /// People in the faction.
    pub members: HashSet<FormId>,
    /// What each reference is made from, and what it was before a list of leveled people chose that.
    pub bases: HashMap<FormId, [Option<FormId>; 2]>,
    /// What is in each alias.
    pub filled: HashMap<Handle, Vec<FormId>>,
    /// The squares of the distances from one thing to another. Others cannot be measured.
    pub distances: HashMap<(FormId, FormId), f32>,
    /// What people and things see.
    pub looks: HashMap<(FormId, FormId), Look>,
    /// References with animations.
    pub animated: HashSet<FormId>,
    /// Whether the item contains the component.
    pub has_component: bool,
    /// How many looks were taken, for each side.
    pub looked: u32,
}

thread_local! {
    pub static FACTS: RefCell<Facts> = RefCell::default();
}

/// Reads something that is true now.
pub fn facts<T>(read: impl FnOnce(&Facts) -> T) -> T {
    FACTS.with_borrow(read)
}

impl Facts {
    pub fn is_there(&self, form: FormId) -> bool {
        type_of(form) != 0 && !self.gone.contains(&form)
    }

    /// The aliases that a reference fills, in the order of [`ALIASES`].
    pub fn aliases_of(&self, reference: FormId) -> Vec<Handle> {
        let fills = |alias: &Handle| self.filled.get(alias).is_some_and(|all| all.contains(&reference));
        ALIASES.into_iter().filter(fills).collect()
    }

    pub fn look(&self, viewer: FormId, target: FormId) -> Look {
        self.looks.get(&(viewer, target)).copied().unwrap_or(Look { is_seen: false, took_ray: false })
    }

    /// The square of a distance, as the original has it.
    pub fn distance(&self, one: FormId, other: FormId) -> f32 {
        self.distances.get(&(one, other)).copied().unwrap_or(f32::MAX)
    }
}

/// The world, as the port asks it.
pub struct World;

fn reference(handle: Handle) -> Option<FormId> {
    match handle {
        Handle::Form(form) if is_reference(form) && facts(|facts| facts.is_there(form)) => Some(form),
        _ => None,
    }
}

impl Places for World {
    fn spot(&self, thing: Handle) -> Spot {
        if let Some(reference) = reference(thing) {
            return Spot::Reference(reference);
        }
        // The last alias is for many, which distances do not know.
        if !ALIASES[..2].contains(&thing) {
            return Spot::Gone;
        }
        let fills = facts(|facts| facts.filled.get(&thing).and_then(|all| all.first().copied()));
        fills.map_or(Spot::Empty, Spot::Reference)
    }

    fn distance_squared(&self, one: FormId, other: FormId) -> f32 {
        facts(|facts| facts.distance(one, other))
    }
}

impl Eyes for World {
    fn detects(&mut self, viewer: Handle, target: Handle) -> Option<Look> {
        let (viewer, target) = (reference(viewer)?, reference(target)?);
        THINGS[..PEOPLE].contains(&viewer).then(|| facts(|facts| facts.look(viewer, target)))
    }

    fn sees(&mut self, viewer: Handle, target: Handle, nodes: Nodes) -> Option<Look> {
        let (viewer, target) = (reference(viewer)?, reference(target)?);
        let look = facts(|facts| facts.look(target, viewer));
        // With the names, so that one notices if they are mixed up.
        Some(Look { is_seen: look.is_seen ^ (nodes.viewer == Name::new("Head") && nodes.target.is_empty()), ..look })
    }
}

impl Nature for World {
    fn kind(&self, filter: FormId) -> Option<FilterKind> {
        facts(|facts| facts.is_there(filter)).then(|| match type_of(filter) {
            0x4 => FilterKind::Keyword,
            0xe => FilterKind::Faction,
            0x8 => FilterKind::Component,
            0x5e => FilterKind::List,
            _ => FilterKind::Other,
        })
    }

    fn items(&self, list: FormId) -> Vec<FormId> {
        LISTS.iter().filter(|(other, _)| *other == list).flat_map(|(_, items)| *items).copied().collect()
    }

    fn has_keyword(&self, form: FormId, keyword: FormId) -> bool {
        facts(|facts| facts.keywords.contains(&(form, keyword)))
    }

    fn is_member(&self, person: FormId, _: FormId) -> bool {
        facts(|facts| facts.members.contains(&person))
    }

    fn is_made_from(&self, reference: FormId, base: FormId) -> bool {
        facts(|facts| facts.bases.get(&reference).is_some_and(|bases| bases.contains(&Some(base))))
    }

    fn contains(&self, item: FormId, _: FormId) -> bool {
        item == ITEM && facts(|facts| facts.has_component)
    }

    fn fills(&self, reference: FormId, alias: Handle) -> bool {
        facts(|facts| facts.filled.get(&alias).is_some_and(|all| all.contains(&reference)))
    }
}
