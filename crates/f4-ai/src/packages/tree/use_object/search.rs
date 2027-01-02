//! To find objects, such as something to eat, for the steps that come after.

use std::mem;

use f4_formats::Result;
use f4_forms::{
    Any, Link,
    keyword::Keyword,
    package::{PackageTarget, TargetChoice},
};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::{Given, User, keep_area};
use crate::packages::{
    places::{Area, Nearness, Surroundings},
    rules::objects::ObjectKind,
    targets::found::{Access, Found, FoundObjects},
    tree::{Outcome, Turn},
};

/// Somebody who can look for objects.
pub trait Seeker: User {
    /// Whether so much happens in the scene that nobody looks for anything.
    fn is_scene_busy(&self) -> bool;
    /// Whether another search is allowed in this frame.
    fn may_search(&self) -> bool;
    /// Counts a search in this frame, whether it was allowed or not.
    fn count_search(&mut self);

    /// What the person found so far. Nothing if the step has no input for it.
    fn found(&mut self) -> Option<&mut FoundObjects>;
    /// The reference that a target stands for, as [`Finder::target`](crate::packages::places::Finder::target) finds it.
    fn stands_for(&self, target: &PackageTarget) -> Option<ReferenceKey>;
    /// All references that are loaded and in the radius around the middle of an area, in the order of their cells.
    fn references_in(&self, area: &Area) -> Vec<ReferenceKey>;

    /// Whether the person is a child.
    fn is_child(&self) -> bool;
    /// What is known of something that the person may take or use.
    fn candidate(&self, reference: ReferenceKey) -> Candidate;
    /// Whether an object is of a kind.
    fn is_of_kind(&self, object: Link<Any>, kind: ObjectKind) -> bool;
    /// Whether a reference has a keyword.
    fn has_keyword(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool;
    /// Whether somebody is a member of a faction. Nothing if the form is no faction.
    fn is_member(&self, who: ReferenceKey, faction: Link<Any>) -> Option<bool>;
    /// Whether the person can use an activator or furniture: it stands upright, and its conditions are true for them.
    fn can_interact(&self, reference: ReferenceKey) -> bool;
    /// Whether some furniture has a place for the person that nobody else uses or has reserved.
    fn has_free_place(&self, reference: ReferenceKey) -> bool;
    /// What is inside of a reference, or what somebody has.
    fn items(&self, reference: ReferenceKey) -> Vec<Item>;
    /// How many of an object are inside of a reference.
    fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32;
}

/// What is known of something that somebody may take or use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// Whether it is deleted, disabled from the beginning, or only there for a moment.
    pub is_absent: bool,
    /// What it is one of.
    pub base: Option<Link<Any>>,
    /// Out of which list it was chosen, if it is somebody whom a leveled list gave.
    pub leveled_base: Option<Link<Any>>,
    /// What it is for whoever looks for something.
    pub sort: Sort,
    /// Whether it has an owner, and the person counts as that.
    pub is_own: bool,
    /// Whether the person may take it without stealing, as it is theirs or nobody's.
    pub is_free: bool,
    /// Whether a child may use it.
    pub suits_child: bool,
    /// How many there are.
    pub count: i32,
    /// How far away it is from the person.
    pub distance: f32,
    /// Whether it can have something inside.
    pub holds_items: bool,
    /// Whether the person is a member of the faction that owns it, if one does.
    pub shares_faction: Option<bool>,
}

/// What something is for whoever looks for something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// Somebody.
    Actor {
        /// Whether they are dead.
        is_dead: bool,
        /// Whether they are the player.
        is_player: bool,
    },
    /// A light.
    Light {
        /// Whether one can take it.
        can_be_taken: bool,
    },
    /// A book or a note.
    Book {
        /// Whether one can take it.
        can_be_taken: bool,
    },
    /// Furniture or a terminal.
    Furniture,
    /// Something to open, with items inside.
    Container,
    /// Anything else.
    Other,
}

/// Something that is inside of something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// What it is.
    pub object: Link<Any>,
    /// Whether whoever has it wears it or holds it.
    pub is_worn: bool,
}

/// What somebody is to look for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    /// What they want. Nothing if the step does not say it, and then it cannot be done.
    pub wanted: Option<PackageTarget>,
    /// Whether they look at what they have themselves, too.
    pub looks_at_own: bool,
    /// Whether the best one is not always the first.
    pub mixes: bool,
    /// Whether only what belongs to them counts.
    pub only_own: bool,
}

impl From<Given<'_>> for Order {
    fn from(given: Given<'_>) -> Self {
        Self {
            wanted: given.number(1).and_then(|number| given.inputs.wanted(number)),
            looks_at_own: given.bool(3).unwrap_or(true),
            mixes: given.is_on(4),
            only_own: given.is_on(5),
        }
    }
}

/// What is remembered of somebody who looks for something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Search {
    /// Where they look.
    pub area: Option<Area>,
    /// How many seconds they wait before they look around again.
    pub seconds_left: f32,
    /// Whether they have to find something at once, as the game puts them where their package would have led them.
    pub is_urgent: bool,
}

impl Search {
    /// Goes on for a frame, which took `seconds`.
    ///
    /// It succeeds once there is something in the list. Until then, people look around every few
    /// seconds. Without an area, they wait until there is one.
    pub fn go_on(
        &mut self,
        order: &Order,
        nearness: &Nearness,
        seconds: f32,
        person: &mut impl Seeker,
        turn: &mut Turn,
    ) -> Outcome {
        if person.is_scene_busy() && !self.is_urgent {
            return Outcome::Continues;
        }
        let is_anywhere = keep_area(&mut self.area, person);
        let outcome = match self.area.filter(|_| is_anywhere) {
            None => Outcome::Continues,
            Some(area) => {
                if self.seconds_left > 0.0 {
                    self.seconds_left -= seconds;
                }
                self.look(&area, order, nearness, person, turn)
            }
        };
        self.is_urgent = false;
        outcome
    }

    /// Fills the list of what was found anew.
    fn look(
        &mut self,
        area: &Area,
        order: &Order,
        nearness: &Nearness,
        person: &mut impl Seeker,
        turn: &mut Turn,
    ) -> Outcome {
        let (Some(wanted), Some(list)) = (order.wanted, person.found()) else { return Outcome::Failed };
        let mut list = mem::take(list);
        list.clear();
        let mut looks_at_own = order.looks_at_own;
        let mut looked_around = false;
        let search = Wanted { target: wanted, area, only_own: order.only_own, nearness };
        match wanted.who {
            TargetChoice::Reference(_)
            | TargetChoice::Linked(_)
            | TargetChoice::Alias(_)
            | TargetChoice::Aliases(_) => {
                if let Some(reference) = person.stands_for(&wanted) {
                    search.consider(reference, false, person, &mut list);
                }
                looks_at_own = false;
            }
            TargetChoice::Myself => {
                let reference = person.me();
                let access = Access::Own;
                list.add(Found { reference, item: None, count: 1, access, distance: 0.0, radius: 0.0 }, nearness);
            }
            TargetChoice::Object(_) | TargetChoice::Kind(_) | TargetChoice::Keyword(_) => {
                let is_near = person.closeness().is_none_or(|closeness| closeness.is_near());
                if self.is_urgent || is_near && self.seconds_left <= 0.0 && person.may_search() {
                    looked_around = is_near;
                    person.count_search();
                    for reference in person.references_in(area) {
                        search.consider(reference, search.can_be_inside(), person, &mut list);
                    }
                }
            }
            TargetChoice::Interrupt(_) | TargetChoice::Nobody => {}
        }
        if looks_at_own {
            search.look_inside(person.me(), true, person, &mut list);
        }

        let outcome = if list.objects().is_empty() {
            if looked_around && self.seconds_left <= 0.0 {
                self.seconds_left = person.random().between(3.0, 5.0);
            }
            Outcome::Continues
        } else {
            if order.mixes {
                list.shuffle(person.random());
            }
            turn.goes_on_at_once |= self.is_urgent;
            Outcome::Succeeded
        };
        if let Some(found) = person.found() {
            *found = list;
        }
        outcome
    }

    /// Writes what is remembered.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        Area::save(self.area.as_ref(), world, writer);
        writer.bytes(self.seconds_left.to_le_bytes());
    }

    /// Reads what is remembered.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { area: Area::load(world, reader)?, seconds_left: reader.read()?, is_urgent: false })
    }
}

/// What a search is for, and what counts.
struct Wanted<'a> {
    target: PackageTarget,
    area: &'a Area,
    only_own: bool,
    nearness: &'a Nearness,
}

impl Wanted<'_> {
    /// The kind of objects that is wanted. Nothing if any will do.
    fn kind(&self) -> Option<u32> {
        if let TargetChoice::Kind(kind) = self.target.who { Some(kind).filter(|&kind| kind != 0) } else { None }
    }

    /// Whether what is wanted can be inside of something else. A spell or a bed cannot.
    fn can_be_inside(&self) -> bool {
        use ObjectKind as Kind;
        self.kind().is_none_or(|kind| {
            ObjectKind::from_number(kind).is_some_and(|kind| match kind {
                Kind::Armor
                | Kind::Book
                | Kind::Ingredient
                | Kind::Light
                | Kind::Misc
                | Kind::Flora
                | Kind::Weapon
                | Kind::Ammo
                | Kind::Key
                | Kind::Ingestible
                | Kind::Food
                | Kind::Clothing
                | Kind::Equipment
                | Kind::MeleeWeapon
                | Kind::RangedWeapon
                | Kind::LookMarker => true,
                Kind::Activator
                | Kind::Container
                | Kind::Door
                | Kind::Furniture
                | Kind::NoWeapon
                | Kind::Spell
                | Kind::RangedSpell
                | Kind::TouchSpell
                | Kind::SelfSpell
                | Kind::Person
                | Kind::Bed
                | Kind::Chair
                | Kind::Shout => false,
            })
        })
    }

    fn is_wanted_kind(&self, object: Option<Link<Any>>, person: &impl Seeker) -> bool {
        let Some(kind) = self.kind() else { return true };
        ObjectKind::from_number(kind).zip(object).is_some_and(|(kind, object)| person.is_of_kind(object, kind))
    }

    /// Adds a reference to the list if it is wanted, and with `looks_inside` what is inside of it.
    fn consider(&self, reference: ReferenceKey, looks_inside: bool, person: &impl Seeker, list: &mut FoundObjects) {
        if reference == person.me() {
            return;
        }
        let candidate = person.candidate(reference);
        if candidate.is_absent || self.only_own && !candidate.is_own || person.is_child() && !candidate.suits_child {
            return;
        }
        if self.fits(reference, &candidate, person) && is_usable(reference, &candidate, person) {
            // Those around a position were chosen by their distance already.
            let is_in_area = match self.area {
                Area::Around(_) | Area::Fixed(_) => true,
                Area::Cell { .. } | Area::Trigger(_) => self.area.contains(reference, person),
            };
            if !is_in_area {
                return;
            }
            let access = if candidate.is_free { Access::Free } else { Access::Theft };
            let Candidate { count, distance, .. } = candidate;
            list.add(Found { reference, item: None, count, access, distance, radius: 0.0 }, self.nearness);
        }
        let can_look = matches!(candidate.sort, Sort::Container | Sort::Actor { is_player: false, .. });
        if looks_inside && can_look {
            self.look_inside(reference, false, person, list);
        }
    }

    /// Whether a reference is what the target says.
    fn fits(&self, reference: ReferenceKey, candidate: &Candidate, person: &impl Seeker) -> bool {
        let is_actor = matches!(candidate.sort, Sort::Actor { .. });
        match self.target.who {
            TargetChoice::Object(Some(object)) => match person.is_member(reference, object) {
                Some(is_member) => is_actor && is_member,
                None => candidate.base == Some(object) || is_actor && candidate.leveled_base == Some(object),
            },
            TargetChoice::Kind(_) => self.is_wanted_kind(candidate.base, person),
            TargetChoice::Keyword(Some(keyword)) => person.has_keyword(reference, Link::new(keyword.id)),
            TargetChoice::Reference(_)
            | TargetChoice::Linked(_)
            | TargetChoice::Alias(_)
            | TargetChoice::Aliases(_) => true,
            TargetChoice::Object(None)
            | TargetChoice::Keyword(None)
            | TargetChoice::Interrupt(_)
            | TargetChoice::Myself
            | TargetChoice::Nobody => false,
        }
    }

    /// Adds wanted items that are inside of a reference, or only the first one.
    fn look_inside(&self, holder: ReferenceKey, only_first: bool, person: &impl Seeker, list: &mut FoundObjects) {
        let candidate = person.candidate(holder);
        for item in person.items(holder) {
            let is_wanted = match self.target.who {
                TargetChoice::Object(object) => object == Some(item.object),
                TargetChoice::Kind(_) => self.is_wanted_kind(Some(item.object), person),
                // The original asks for the keywords of whatever the item is in.
                TargetChoice::Keyword(Some(keyword)) => person.has_keyword(holder, Link::new(keyword.id)),
                _ => false,
            };
            if !is_wanted {
                continue;
            }
            let is_mine = holder == person.me();
            let found = Found {
                reference: holder,
                item: Some(item.object),
                count: if candidate.holds_items { person.count_items(holder, item.object) } else { 1 },
                access: if is_mine { Access::Own } else { access_inside(&candidate, item.is_worn) },
                distance: if is_mine { 0.0 } else { candidate.distance },
                radius: 0.0,
            };
            list.add(found, self.nearness);
            if only_first {
                return;
            }
        }
    }
}

/// Whether the person can use or take something, if it is what they want.
fn is_usable(reference: ReferenceKey, candidate: &Candidate, person: &impl Seeker) -> bool {
    match candidate.sort {
        Sort::Light { can_be_taken } | Sort::Book { can_be_taken } => can_be_taken,
        Sort::Furniture => person.can_interact(reference) && person.has_free_place(reference),
        Sort::Actor { .. } | Sort::Container | Sort::Other => true,
    }
}

/// What the person has to do to get an item out of something.
fn access_inside(candidate: &Candidate, is_worn: bool) -> Access {
    let stolen = if is_worn { Access::TheftWorn } else { Access::TheftInside };
    match (candidate.sort, candidate.shares_faction) {
        (Sort::Actor { is_dead: true, .. }, _) => Access::FreeInside,
        (Sort::Actor { .. }, _) | (_, Some(false)) => stolen,
        (_, Some(true)) if is_worn => stolen,
        (_, Some(true)) => Access::FreeInside,
        (_, None) if candidate.holds_items => Access::FreeInside,
        (_, None) => Access::Free,
    }
}
