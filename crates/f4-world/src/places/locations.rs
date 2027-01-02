//! Locations while the game runs: what was cleared, what scripts wrote down, and who was added.

use std::{collections::HashMap, iter, mem};

use bitflags::bitflags;
use f4_core::name::Name;
use f4_forms::{
    Form, FormId, Forms, Link,
    faction::Faction,
    keyword::{Keyword, LocationRefType},
    list::FormList,
    music::MusicType,
    world_location::WorldLocation,
};
use f4_save::ReferenceChanges;

use super::fates::{Count, Witness};
use crate::{ActorKey, Reference, ReferenceKey, References, extra::Role};

/// A location and the ones around it, from the inside out.
pub fn outwards(location: Link<WorldLocation>, forms: &Forms) -> impl Iterator<Item = &Form<WorldLocation>> {
    let around = |inner: &&Form<WorldLocation>| forms.get(inner.data.parent?);
    // The original never comes back from locations that are in each other.
    iter::successors(forms.get(location), around).take(forms.locations.len())
}

/// Whether a location is the other one, or somewhere inside it.
pub fn is_within(location: Link<WorldLocation>, other: Link<WorldLocation>, forms: &Forms) -> bool {
    outwards(location, forms).any(|location| location.id == other.id)
}

/// Whether a location itself has a keyword.
pub fn has_keyword(location: Link<WorldLocation>, keyword: Link<Keyword>, forms: &Forms) -> bool {
    forms.get(location).is_some_and(|location| has_any(location, Some(keyword)))
}

/// Whether a location has a keyword. It always has what is not asked for.
fn has_any(location: &Form<WorldLocation>, keyword: Option<Link<Keyword>>) -> bool {
    keyword.is_none_or(|keyword| location.data.keywords.0.contains(&keyword))
}

/// The nearest location with a keyword, from this one outwards. Without a keyword, it is the location itself.
pub fn nearest_with(
    location: Link<WorldLocation>,
    keyword: Option<Link<Keyword>>,
    forms: &Forms,
) -> Option<Link<WorldLocation>> {
    outwards(location, forms).find(|location| has_any(location, keyword)).map(|location| Link::new(location.id))
}

/// Whether something with a keyword is around both locations. Neither of the two counts itself.
pub fn have_common_parent(locations: [Link<WorldLocation>; 2], keyword: Option<Link<Keyword>>, forms: &Forms) -> bool {
    let [around, around_other] = locations.map(|location| {
        let around = outwards(location, forms).skip(1).filter(|location| has_any(location, keyword));
        around.map(|location| location.id).collect::<Vec<_>>()
    });
    around.iter().any(|location| around_other.contains(location))
}

/// The faction that a crime in this location is against if nobody reported it.
pub fn crime_faction(location: Link<WorldLocation>, forms: &Forms) -> Option<Link<Faction>> {
    outwards(location, forms).find_map(|location| location.data.crime_faction.filter(|&it| forms.get(it).is_some()))
}

/// The music of a location, or of the nearest one around it that has some.
pub fn music(location: Link<WorldLocation>, forms: &Forms) -> Option<Link<MusicType>> {
    outwards(location, forms).find_map(|location| location.data.music.filter(|&it| forms.get(it).is_some()))
}

bitflags! {
    /// What of a [`LocationState`] has to be saved, with the same bits as in files.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct LocationChanges: u32 {
        /// Objects that the game made and that have a role there.
        const SPECIAL = 1 << 28;
        /// Objects that the game made and that stay loaded with it.
        const PERSISTENT = 1 << 29;
        /// What scripts wrote down.
        const VALUES = 1 << 30;
        /// Whether it is cleared.
        const CLEARED = 1 << 31;
    }
}

/// What can change about a location.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocationState {
    /// What of it has to be saved.
    pub changes: LocationChanges,
    is_cleared: bool,
    was_ever_cleared: bool,
    /// When the game last looked whether it is cleared, in hours since its beginning.
    checked_at: u32,
    /// Numbers that scripts wrote down for keywords.
    values: Vec<(Link<Keyword>, f32)>,
    /// Objects that the game made, and what they are for here.
    special: Vec<(Link<LocationRefType>, FormId)>,
    /// Objects that the game made and that stay loaded with this location.
    persistent: Vec<FormId>,
    /// How many loaded cells are in it or in locations inside it.
    loaded_cells: u32,
}

/// What [`LocationState::check`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    /// Whether the location is cleared now.
    pub is_cleared: bool,
    /// Whether scripts hear of it. They do even if it was as before.
    pub was_decided: bool,
    /// Whether it was not cleared before. Then there is music, if it is a place that counts as one to clear.
    pub is_news: bool,
}

/// Which objects of a location are asked for.
#[derive(Clone, Copy, Debug)]
pub enum Roles<'a> {
    /// Those with this one.
    One(Link<LocationRefType>),
    /// Those with one of these.
    AnyOf(&'a FormList),
}

impl Roles<'_> {
    fn contains(self, role: Link<LocationRefType>) -> bool {
        match self {
            Self::One(wanted) => wanted == role,
            Self::AnyOf(list) => list.forms.iter().flatten().any(|form| form.id == role.id),
        }
    }
}

impl LocationState {
    /// Whether all its bosses were dead when the game last looked, or a script said so.
    pub fn is_cleared(&self) -> bool {
        self.is_cleared
    }

    /// Whether it was ever cleared.
    pub fn was_ever_cleared(&self) -> bool {
        self.was_ever_cleared
    }

    /// Says whether it is cleared. Scripts hear of it in any case, and quests if it is.
    ///
    /// That it is not cleared any more is no reason to save it, as in the original.
    pub fn set_cleared(&mut self, is_cleared: bool) {
        self.is_cleared = is_cleared;
        if is_cleared {
            self.was_ever_cleared = true;
            self.changes |= LocationChanges::CLEARED;
        }
    }

    /// Looks whether all `bosses` of `location` are dead. Those that are not there for now do not count, and without
    /// any, it stays as it was. In the same hour, the game only looks again if it `must`.
    pub fn check<F: Fn(ActorKey) -> bool>(
        &mut self,
        location: &WorldLocation,
        bosses: &FormList,
        must: bool,
        witness: &Witness<'_, F>,
    ) -> Check {
        let unchanged = |state: &Self| Check { is_cleared: state.is_cleared, was_decided: false, is_news: false };
        if !must && self.checked_at == witness.now {
            return unchanged(self);
        }
        self.checked_at = witness.now;
        let Count { all, dead } = self.count_dead(location, Roles::AnyOf(bosses), true, witness);
        if all == 0 {
            return unchanged(self);
        }
        let was_cleared = self.is_cleared;
        self.set_cleared(dead == all);
        Check { is_cleared: self.is_cleared, was_decided: true, is_news: self.is_cleared && !was_cleared }
    }

    /// The objects with a role here, first those of the plugins.
    pub fn special_objects<'a>(
        &'a self,
        location: &'a WorldLocation,
    ) -> impl Iterator<Item = (Link<LocationRefType>, FormId)> + 'a {
        let of_plugins = location.special_references.iter();
        // One without a number is none that could be found.
        let of_plugins = of_plugins.map(|it| (it.kind, it.reference.reference.map_or(FormId(0), |link| link.id)));
        of_plugins.chain(self.special.iter().copied())
    }

    /// How many objects with these roles there are, and how many of them are dead.
    pub fn count_dead<F: Fn(ActorKey) -> bool>(
        &self,
        location: &WorldLocation,
        roles: Roles<'_>,
        ignore_disabled: bool,
        witness: &Witness<'_, F>,
    ) -> Count {
        let mut count = Count::default();
        for (role, object) in self.special_objects(location) {
            if roles.contains(role) && !(ignore_disabled && witness.is_disabled(object)) {
                count.all += 1;
                count.dead += u32::from(witness.is_dead(object));
            }
        }
        count
    }

    /// The objects with a role that are there and not dead, and that no quest `reserved`.
    ///
    /// Scripts and conditions ask whether there is one. Where the original counts them, it counts all with the role.
    pub fn available<'a, F: Fn(ActorKey) -> bool>(
        &'a self,
        location: &'a WorldLocation,
        role: Link<LocationRefType>,
        reserved: impl Fn(FormId) -> bool + 'a,
        witness: &'a Witness<'_, F>,
    ) -> impl Iterator<Item = FormId> + 'a {
        let objects = self.special_objects(location).filter(move |&(other, _)| other == role);
        let objects = objects.map(|(_, object)| object);
        objects.filter(move |&object| !reserved(object) && !witness.is_disabled(object) && !witness.is_dead(object))
    }

    /// The number that scripts wrote down for a keyword, or 0.
    pub fn value(&self, keyword: Link<Keyword>) -> f32 {
        self.values.iter().find(|(other, _)| *other == keyword).map_or(0.0, |&(_, value)| value)
    }

    /// All numbers that scripts wrote down, in the order of their keywords' first ones that were not 0.
    pub fn values(&self) -> &[(Link<Keyword>, f32)] {
        &self.values
    }

    /// Writes down a number for a keyword.
    pub fn set_value(&mut self, keyword: Link<Keyword>, value: f32) {
        match self.values.iter_mut().find(|(other, _)| *other == keyword) {
            Some((_, old)) => *old = value,
            None if value != 0.0 => self.values.push((keyword, value)),
            None => {}
        }
        self.changes |= LocationChanges::VALUES;
    }

    /// The objects that the game made and that stay loaded with this location.
    pub fn persistent_objects(&self) -> &[FormId] {
        &self.persistent
    }

    /// Takes a role of an object that the game made.
    fn forget_role(&mut self, object: FormId) {
        if let Some(place) = self.special.iter().position(|&(_, other)| other == object) {
            self.special.swap_remove(place);
            self.changes |= LocationChanges::SPECIAL;
        }
    }

    /// Whether a cell in it is loaded.
    pub fn is_loaded(&self) -> bool {
        self.loaded_cells > 0
    }
}

/// All locations that something changed about.
#[derive(Clone, Debug, Default)]
pub struct Locations {
    states: HashMap<Link<WorldLocation>, LocationState>,
}

impl Locations {
    /// What changed about a location, if something did.
    pub fn get(&self, location: Link<WorldLocation>) -> Option<&LocationState> {
        self.states.get(&location)
    }

    /// What is known of a location, to change it.
    pub fn get_or_add(&mut self, location: Link<WorldLocation>) -> &mut LocationState {
        self.states.entry(location).or_default()
    }

    /// Whether a location is cleared, as far as the game looked.
    pub fn is_cleared(&self, location: Option<Link<WorldLocation>>) -> bool {
        location.and_then(|location| self.get(location)).is_some_and(LocationState::is_cleared)
    }

    /// Notes that a cell in a location was loaded, and gives the locations that are loaded now and were not before,
    /// from the inside out. What is always there in them has to be loaded, and their quests wake up.
    pub fn load_cell(&mut self, location: Link<WorldLocation>, forms: &Forms) -> Vec<Link<WorldLocation>> {
        let mut new = Vec::new();
        for location in outwards(location, forms).map(|location| Link::new(location.id)) {
            let state = self.get_or_add(location);
            state.loaded_cells += 1;
            if state.loaded_cells == 1 {
                new.push(location);
            }
        }
        new
    }

    /// Notes that a cell in a location is not loaded any more, and gives the locations of which nothing is loaded now.
    pub fn unload_cell(&mut self, location: Link<WorldLocation>, forms: &Forms) -> Vec<Link<WorldLocation>> {
        let mut gone = Vec::new();
        for location in outwards(location, forms).map(|location| Link::new(location.id)) {
            let state = self.get_or_add(location);
            if state.loaded_cells == 1 {
                gone.push(location);
            }
            state.loaded_cells = state.loaded_cells.saturating_sub(1);
        }
        gone
    }

    /// Lets an object that the game made stay loaded with a location, and no longer with the one that it belonged to.
    /// Nothing happens to objects of plugins.
    pub fn keep_loaded(&mut self, key: ReferenceKey, location: Link<WorldLocation>, references: &mut References) {
        let Some((object, role)) = made_by_game(key, references) else { return };
        let old = role.location.replace(location);
        let new = self.get_or_add(location);
        new.persistent.push(object);
        new.changes |= LocationChanges::PERSISTENT;
        // If it is the same location, this takes out the older one of the two.
        if let Some(old) = old.and_then(|old| self.states.get_mut(&old))
            && let Some(place) = old.persistent.iter().position(|&other| other == object)
        {
            old.persistent.remove(place);
        }
    }

    /// Gives an object that the game made a role in a location. In the one that it belonged to, it has none any more.
    /// Nothing happens to objects of plugins.
    pub fn give_role(
        &mut self,
        key: ReferenceKey,
        kind: Link<LocationRefType>,
        location: Link<WorldLocation>,
        references: &mut References,
    ) {
        self.take_role(key, references);
        let Some((object, role)) = made_by_game(key, references) else { return };
        if !role.kinds.contains(&kind) {
            role.kinds.push(kind);
        }
        role.location = Some(location);
        let state = self.get_or_add(location);
        if !state.special.contains(&(kind, object)) {
            state.special.push((kind, object));
        }
        state.changes |= LocationChanges::SPECIAL;
    }

    /// Takes the role of an object that the game made from the location that it belongs to. The object itself still says
    /// that it has it, as in the original.
    ///
    /// If it [moved](Self::keep_loaded) in between, it can have more than one there. The original only takes the first.
    pub fn take_role(&mut self, key: ReferenceKey, references: &References) {
        let Some(object) = references.get(key).map(Reference::id).filter(|&id| is_made_by_game(id)) else { return };
        let location = references.extra.roles.get(key).and_then(|role| role.location);
        if let Some(state) = location.and_then(|location| self.states.get_mut(&location)) {
            state.forget_role(object);
        }
    }

    /// Takes all roles of an object that the game made from the location that it belongs to, and gives its number.
    /// As in the original, it is not noted that this has to be saved.
    pub(super) fn forget_made(&mut self, key: ReferenceKey, references: &References) -> Option<FormId> {
        let object = references.get(key).map(Reference::id).filter(|&id| is_made_by_game(id))?;
        let location = references.extra.roles.get(key).and_then(|role| role.location);
        if let Some(state) = location.and_then(|location| self.states.get_mut(&location)) {
            // The order is that of the original, which puts the last one into each gap.
            while let Some(place) = state.special.iter().position(|&(_, other)| other == object) {
                state.special.swap_remove(place);
            }
        }
        Some(object)
    }

    /// Takes an object that the game made out of all locations but the one that it belongs to.
    ///
    /// The original does not note that this has to be saved.
    pub fn forget_elsewhere(&mut self, key: ReferenceKey, references: &References) {
        let Some(object) = references.get(key).map(Reference::id).filter(|&id| is_made_by_game(id)) else { return };
        let location = references.extra.roles.get(key).and_then(|role| role.location);
        for (_, state) in self.states.iter_mut().filter(|(other, _)| Some(**other) != location) {
            state.special.retain(|&(_, other)| other != object);
            if let Some(place) = state.persistent.iter().position(|&other| other == object) {
                state.persistent.remove(place);
            }
        }
    }
}

/// Whether the game made something, and not a plugin.
fn is_made_by_game(object: FormId) -> bool {
    const FIRST: FormId = FormId(0xff00_0000);
    object >= FIRST
}

/// The number of an object that the game made, and what it is for.
fn made_by_game(key: ReferenceKey, references: &mut References) -> Option<(FormId, &mut Role)> {
    let reference = references.get_mut(key).filter(|reference| is_made_by_game(reference.id()))?;
    reference.changes |= ReferenceChanges::CREATED;
    let object = reference.id();
    Some((object, references.extra.roles.entry(key)?.or_default()))
}

/// The location that the player is in, as the game remembers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerLocation(pub Option<Link<WorldLocation>>);

/// Somebody went from one location to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocationChange {
    /// The one before.
    pub from: Option<Link<WorldLocation>>,
    /// The one where they are now.
    pub to: Option<Link<WorldLocation>>,
}

impl PlayerLocation {
    /// Notes where the player is now. Scripts and quests hear of it if that is another location.
    pub fn enter(&mut self, to: Option<Link<WorldLocation>>) -> Option<LocationChange> {
        let from = mem::replace(&mut self.0, to);
        (from != to).then_some(LocationChange { from, to })
    }
}

/// Whether something with these roles counts as a boss.
pub fn is_boss(roles: impl IntoIterator<Item = Link<LocationRefType>>, bosses: &FormList) -> bool {
    roles.into_iter().any(|role| Roles::AnyOf(bosses).contains(role))
}

/// The roles that the game counts as bosses, as the plugins say.
pub fn bosses(forms: &Forms) -> Option<&FormList> {
    let name = Name::new("BossLocRefTypeList_DO");
    let object = forms.default_objects.get(forms.named(name)?)?;
    Some(&forms.lists.get(object.data.form?.id)?.data)
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link, list::FormList, zone_state::RespawnSettings};

    use super::{
        super::{Atlas, Fates, fates::Witness, made_up::*},
        LocationChange, LocationState, Locations, PlayerLocation, have_common_parent, is_boss, is_within, nearest_with,
    };
    use crate::{Reference, References};

    /// A room in a house in a town, which alone has the keyword.
    fn room_house_town() -> f4_forms::Forms {
        forms(&[
            record(b"LCTN", 0x900, 0, &[field(b"KWDA", &[0x800])]),
            record(b"LCTN", 0x901, 0, &[field(b"PNAM", &[0x900])]),
            record(b"LCTN", 0x902, 0, &[field(b"PNAM", &[0x901])]),
            record(b"LCTN", 0x903, 0, &[field(b"PNAM", &[0x900])]),
        ])
    }

    #[test]
    fn locations_are_inside_of_others() {
        let forms = room_house_town();
        let [town, house, room, other] = [0x900, 0x901, 0x902, 0x903].map(link);
        assert!(is_within(room, town, &forms) && is_within(room, room, &forms) && !is_within(house, room, &forms));
        assert_eq!(nearest_with(room, Some(link(0x800)), &forms), Some(town));
        assert_eq!(nearest_with(room, Some(link(0x801)), &forms), None);
        assert!(have_common_parent([room, other], Some(link(0x800)), &forms));
        assert!(!have_common_parent([town, other], None, &forms));
    }

    #[test]
    fn a_location_in_itself_does_not_take_forever() {
        let forms = forms(&[record(b"LCTN", 0x900, 0, &[field(b"PNAM", &[0x900])])]);
        assert!(!is_within(link(0x900), link(0x901), &forms));
    }

    #[test]
    fn a_location_is_loaded_as_long_as_something_in_it_is() {
        let forms = room_house_town();
        let [town, house, room] = [0x900, 0x901, 0x902].map(link);
        let mut locations = Locations::default();
        assert_eq!(locations.load_cell(room, &forms), [room, house, town]);
        assert_eq!(locations.load_cell(house, &forms), []);
        assert_eq!(locations.unload_cell(room, &forms), [room]);
        assert_eq!(locations.unload_cell(house, &forms), [house, town]);
        assert!(!locations.get(town).is_some_and(LocationState::is_loaded));
    }

    #[test]
    fn a_location_is_cleared_once_all_bosses_are_dead() {
        const BOSS: u32 = 0x810;
        let special = [BOSS, 0xa00, 0, 0, BOSS, 0xa01, 0, 0, 0x811, 0xa02, 0, 0];
        let forms = forms(&[record(b"LCTN", 0x900, 0, &[field(b"LCSR", &special)])]);
        let location = &forms.locations.get(FormId(0x900)).unwrap().data;
        let bosses = FormList { title: None, forms: vec![Some(link(BOSS))] };
        assert!(is_boss([link(BOSS)], &bosses) && !is_boss([link(0x811)], &bosses));

        let (atlas, references, respawn) = (Atlas::default(), References::default(), RespawnSettings::default());
        let mut fates = Fates::default();
        let mut state = LocationState::default();
        let mut check = |fates: &Fates, now: u32| {
            let witness = Witness {
                fates,
                atlas: &atlas,
                references: &references,
                respawn: &respawn,
                factors: None,
                now,
                comes_back: |_| false,
            };
            state.check(location, &bosses, false, &witness).is_cleared
        };
        let kill = |fates: &mut Fates, object: u32| {
            fates.set_dead(FormId(object), true, &atlas, &references);
            fates.set_last_seen(FormId(object), 10, &atlas, &references);
        };
        kill(&mut fates, 0xa00);
        assert!(!check(&fates, 11));
        kill(&mut fates, 0xa01);
        // The game does not look twice in an hour.
        assert!(!check(&fates, 11));
        assert!(check(&fates, 12));
        // They come back after 144 hours.
        assert!(check(&fates, 10 + 144) && !check(&fates, 10 + 145));
    }

    #[test]
    fn only_what_the_game_made_gets_roles() {
        let mut references = References::default();
        let [of_plugin, made] = [0xa00, 0xff00_0000].map(|id| references.add(Reference::object(FormId(id))).unwrap());
        let mut locations = Locations::default();
        let (town, house) = (link(0x900), link(0x901));
        locations.give_role(of_plugin, link(0x810), town, &mut references);
        assert!(locations.get(town).is_none());
        locations.give_role(made, link(0x810), town, &mut references);
        locations.give_role(made, link(0x811), house, &mut references);
        let roles = |location| locations.get(location).unwrap().special.clone();
        assert_eq!((roles(town), roles(house)), (vec![], vec![(link(0x811), FormId(0xff00_0000))]));
    }

    #[test]
    fn numbers_for_keywords_begin_with_0() {
        let mut state = LocationState::default();
        state.set_value(link(0x800), 0.0);
        assert!(state.values().is_empty());
        state.set_value(link(0x800), 2.5);
        assert_eq!([0x800, 0x801].map(|keyword| state.value(link(keyword))), [2.5, 0.0]);
    }

    #[test]
    fn the_player_only_enters_other_locations() {
        let town = Some(Link::new(FormId(0x900)));
        let mut player = PlayerLocation::default();
        assert_eq!(player.enter(town), Some(LocationChange { from: None, to: town }));
        assert_eq!(player.enter(town), None);
    }
}
