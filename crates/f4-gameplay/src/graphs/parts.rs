//! Which graphs somebody has beside their own: one for walking, one for the weapon, and one for the chair.
//!
//! The graph of a person can do little by itself. What they do on foot or with a weapon comes from others, each with the
//! folders of its animations, which [`Races`] knows. When somebody draws another weapon, the new graph is
//! [asked for](Parts::change) first. They keep the old one until it has been read, and then it [goes](Parts::exchange).
//!
//! The player has two graphs of their own, one for each [`View`], and both get the same kinds of parts.

mod roots;

use f4_animation::{
    graph::{Behavior, Graph},
    library::{AnimationSet, GraphId, LabelKind, Races, Role},
};
use f4_core::name::Name;
use f4_forms::{
    FormId, Forms, Link,
    keyword::{Keyword, KeywordKind},
};

pub use self::roots::{Root, Roots};

/// Through whose eyes one sees what a graph does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    /// Those of others.
    Outside,
    /// Those of the player.
    Own,
}

/// What can change while its old graph goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// How somebody walks and stands. It changes with their labels, as when they are hurt or afraid.
    Movement,
    /// What they do with the weapon that they hold.
    Weapon,
}

/// What decides which graphs somebody gets.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    /// Their race.
    pub race: FormId,
    /// Their labels, with those of their race and of their base form.
    pub labels: &'a [FormId],
    /// The labels of all weapons that they hold, with what their parts change, or those of their fists if they hold none.
    pub weapon_labels: &'a [FormId],
}

/// Reads graphs.
pub trait Library {
    /// The graph of a set with its animations, or nothing while it is still being read. It is asked for in every frame until
    /// it is there.
    fn behavior(&mut self, set: &AnimationSet<FormId>) -> Option<Behavior>;
}

/// The graphs of somebody, and where others come from.
pub struct Bodies<'a> {
    /// Their own graphs: what others see, and for the player also what they see of themselves.
    pub graphs: &'a mut [Graph],
    /// The sets of all races.
    pub races: &'a Races<FormId, FormId>,
    /// Where graphs are read.
    pub library: &'a mut dyn Library,
}

/// A graph that somebody has, or will have when it has been read.
#[derive(Clone, Debug)]
struct Held {
    view: View,
    set: AnimationSet<FormId>,
    behavior: Option<Behavior>,
}

/// What somebody has now, and what will take its place.
#[derive(Clone, Debug, Default)]
struct Place {
    now: Vec<Held>,
    next: Vec<Held>,
}

/// The graphs that somebody has beside their own.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    movement: Place,
    weapon: Place,
    furniture: Place,
    /// What the player does with the Pip-Boy.
    pip_boy: Vec<Held>,
    roots: Roots,
}

impl View {
    const ALL: [Self; 2] = [Self::Outside, Self::Own];

    /// The place of its graph among those of somebody.
    pub(super) fn index(self) -> usize {
        match self {
            Self::Outside => 0,
            Self::Own => 1,
        }
    }
}

impl Kind {
    fn role(self) -> Role {
        match self {
            Self::Movement => Role::Movement,
            Self::Weapon => Role::Weapon,
        }
    }
}

/// The sets of animations that the records of races have, each for the race that it belongs to.
pub fn sets_of_races(forms: &Forms) -> Races<FormId, FormId> {
    let labels = |links: &[Option<Link<Keyword>>]| -> Vec<FormId> {
        links.iter().flatten().filter(|link| forms.get(**link).is_some()).map(|link| link.id).collect()
    };
    let kind = |label| match forms.keywords.get(label).map(|label| label.data.kind) {
        Some(KeywordKind::AnimArchetype) => LabelKind::Archetype,
        Some(KeywordKind::AnimGender) => LabelKind::Gender,
        _ => LabelKind::Other,
    };
    let mut races = Races::default();
    for race in &forms.races {
        let animations = &race.data.animations;
        let other = animations.shared_with.map(|other| other.id);
        if let Some(other) = other {
            races.uses(race.id, other);
        }
        let owner = other.filter(|_| animations.are_for_other).unwrap_or(race.id);
        for set in &animations.sets {
            let Some(role) = Role::from_number(set.role) else { continue };
            let set = AnimationSet {
                behavior: Name::new(&set.behavior),
                role,
                is_first_person: set.is_first_person,
                labels: labels(&set.keywords),
                target_labels: labels(&set.target_keywords),
                folders: set.folders.clone(),
            };
            races.add(owner, race.id, set, kind);
        }
    }
    races
}

impl Bodies<'_> {
    /// The sets for somebody who uses something with labels, one for each view.
    fn find(&self, look: &Look, role: Role, target_labels: &[FormId]) -> Vec<Held> {
        let views = View::ALL.into_iter().zip(&*self.graphs).filter(|(_, graph)| graph.takes_others());
        let found = views.filter_map(|(view, _)| {
            let has = |label| look.labels.contains(&label);
            let target_has = |label| target_labels.contains(&label);
            let set = self.races.find(look.race, role, view == View::Own, has, target_has)?;
            Some(Held { view, set: set.clone(), behavior: None })
        });
        found.collect()
    }

    /// Takes away a graph that somebody had.
    fn take_away(&mut self, held: &Held) {
        if let (Some(graph), Some(behavior)) = (self.graphs.get_mut(held.view.index()), &held.behavior) {
            graph.remove(behavior);
        }
    }
}

impl Look<'_> {
    fn find(&self, kind: Kind, bodies: &Bodies) -> Vec<Held> {
        let target_labels = match kind {
            Kind::Movement => &[],
            Kind::Weapon => self.weapon_labels,
        };
        bodies.find(self, kind.role(), target_labels)
    }
}

/// Whether two lists have the same sets, in any order.
fn are_same(one: &[Held], other: &[Held]) -> bool {
    one.len() == other.len() && one.iter().all(|held| other.iter().any(|other| other.set.id() == held.set.id()))
}

fn is_ready(held: &[Held]) -> bool {
    held.iter().all(|held| held.behavior.is_some())
}

impl Parts {
    /// Asks for what somebody needs at first: to walk, to use their weapon, and to sit if they already do. `furniture` has
    /// the labels of what they sit on or work with. What they had before goes.
    pub fn begin(&mut self, look: &Look, furniture: Option<&[FormId]>, bodies: &mut Bodies) {
        self.clear(bodies);
        for kind in [Kind::Movement, Kind::Weapon] {
            let found = look.find(kind, bodies);
            let (place, roots) = self.place_mut(kind);
            place.now = roots.ask_for(found);
        }
        if let Some(labels) = furniture {
            self.furniture.now = self.roots.ask_for(bodies.find(look, Role::Furniture, labels));
        }
    }

    /// Asks for what the player needs for the Pip-Boy, which they keep.
    pub fn add_pip_boy(&mut self, look: &Look, bodies: &mut Bodies) {
        let found = self.roots.ask_for(bodies.find(look, Role::PipBoy, &[]));
        self.pip_boy.extend(found);
    }

    /// Takes away everything.
    pub fn clear(&mut self, bodies: &mut Bodies) {
        let (all, roots) = self.all_mut();
        all.for_each(|held| roots.release(held, bodies));
    }

    /// Lets what has been read become a part of the graphs, and looks at which parts play. This belongs in front of each
    /// step.
    pub fn update(&mut self, bodies: &mut Bodies) {
        let (all, roots) = self.all_mut();
        for held in all.flatten().filter(|held| held.behavior.is_none()) {
            let Some(graph) = bodies.graphs.get_mut(held.view.index()) else { continue };
            if let Some(behavior) = bodies.library.behavior(&held.set) {
                graph.add(&behavior);
                roots.arrived(held.set.id(), &behavior);
                held.behavior = Some(behavior);
            }
        }
        roots.look(bodies.graphs);
    }

    /// Asks for the graph that somebody needs after their weapon or their labels changed. Gives `true` if it has to be waited
    /// for, until [`is_ready`](Self::is_ready) and [`exchange`](Self::exchange), and `false` if nothing is to change or
    /// there is no graph for this.
    pub fn change(&mut self, kind: Kind, look: &Look, bodies: &mut Bodies) -> bool {
        let wanted = look.find(kind, bodies);
        let (place, roots) = self.place_mut(kind);
        if are_same(&place.now, &wanted) {
            return false;
        }
        if !place.next.is_empty() {
            if are_same(&place.next, &wanted) {
                return true;
            }
            roots.release(&mut place.next, bodies);
        }
        place.next = roots.ask_for(wanted);
        !place.next.is_empty()
    }

    /// Whether everything that was asked for because of a change has been read.
    #[must_use]
    pub fn is_ready(&self, kind: Kind) -> bool {
        let next = &self.place(kind).next;
        !next.is_empty() && is_ready(next)
    }

    /// Whether everything that somebody began with has been read. Until then the original does not show them.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        [&self.movement, &self.weapon, &self.furniture].into_iter().all(|place| is_ready(&place.now))
    }

    /// Whether a change is still going on.
    #[must_use]
    pub fn is_changing(&self, kind: Kind) -> bool {
        !self.place(kind).next.is_empty()
    }

    /// Lets the new graph take the place of the old one, which goes, though it plays on until an event ends it. If somebody
    /// has changed again meanwhile, the new one goes instead.
    pub fn exchange(&mut self, kind: Kind, look: &Look, bodies: &mut Bodies) {
        let wanted = look.find(kind, bodies);
        let (place, roots) = self.place_mut(kind);
        if place.next.is_empty() {
            return;
        }
        if are_same(&place.next, &wanted) {
            std::mem::swap(&mut place.now, &mut place.next);
        }
        roots.release(&mut place.next, bodies);
    }

    /// Asks for the graph for furniture that somebody goes to. One for other furniture that they wanted to go to goes.
    pub fn go_to_furniture(&mut self, look: &Look, labels: &[FormId], bodies: &mut Bodies) {
        self.roots.release(&mut self.furniture.next, bodies);
        self.furniture.next = self.roots.ask_for(bodies.find(look, Role::Furniture, labels));
    }

    /// Somebody begins to use the furniture that they went to. What they used before goes.
    pub fn use_furniture(&mut self, bodies: &mut Bodies) {
        std::mem::swap(&mut self.furniture.now, &mut self.furniture.next);
        self.roots.release(&mut self.furniture.next, bodies);
    }

    /// Somebody is to use furniture at once, without a way there. Gives `false` if there is no graph for it.
    pub fn use_furniture_at_once(&mut self, look: &Look, labels: &[FormId], bodies: &mut Bodies) -> bool {
        self.leave_furniture(bodies);
        self.furniture.now = self.roots.ask_for(bodies.find(look, Role::Furniture, labels));
        !self.furniture.now.is_empty()
    }

    /// Somebody neither uses furniture any more nor goes to any.
    pub fn leave_furniture(&mut self, bodies: &mut Bodies) {
        for held in [&mut self.furniture.next, &mut self.furniture.now] {
            self.roots.release(held, bodies);
        }
    }

    /// Whether the graph for the furniture in use has been read.
    #[must_use]
    pub fn can_use_furniture(&self) -> bool {
        !self.furniture.now.is_empty() && is_ready(&self.furniture.now)
    }

    /// The numbers of the graphs that somebody has now for something, in the order in which they were asked for.
    pub fn of(&self, role: Role) -> impl Iterator<Item = (View, GraphId)> {
        let held: &[Held] = match role {
            Role::Movement => &self.movement.now,
            Role::Weapon => &self.weapon.now,
            Role::Furniture => &self.furniture.now,
            Role::PipBoy => &self.pip_boy,
            Role::Idle => &[],
        };
        held.iter().map(|held| (held.view, held.set.id()))
    }

    /// All graphs, also those that play although they were given back.
    #[must_use]
    pub fn roots(&self) -> &Roots {
        &self.roots
    }

    fn place(&self, kind: Kind) -> &Place {
        match kind {
            Kind::Movement => &self.movement,
            Kind::Weapon => &self.weapon,
        }
    }

    fn place_mut(&mut self, kind: Kind) -> (&mut Place, &mut Roots) {
        let place = match kind {
            Kind::Movement => &mut self.movement,
            Kind::Weapon => &mut self.weapon,
        };
        (place, &mut self.roots)
    }

    /// Everything that somebody has or waits for, and the list of it.
    fn all_mut(&mut self) -> (impl Iterator<Item = &mut Vec<Held>>, &mut Roots) {
        let Self { movement, weapon, furniture, pip_boy, roots } = self;
        let places = [movement, weapon, furniture].into_iter().flat_map(|place| [&mut place.now, &mut place.next]);
        (places.chain([pip_boy]), roots)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, load_order::Slot};

    use super::sets_of_races;
    use crate::dialogue::tests::{forms_in, numbers, record};

    #[test]
    fn only_some_races_bring_sets_for_another() {
        const OTHER: u32 = 0x800;
        const SHARES: u32 = 0x801;
        const GIVES: u32 = 0x802;
        let race = |id, shared: &'static [u8; 4], behavior: &[u8]| {
            let fields = [(shared, numbers(&[OTHER])), (b"SGNM", behavior.to_vec()), (b"SRAF", vec![0; 4])];
            record(*b"RACE", 0, id, &fields)
        };
        let records = [
            record(*b"RACE", 0, OTHER, &[]),
            race(SHARES, b"SRAC", b"Ignored.hkx\0"),
            race(GIVES, b"SADD", b"Given.hkx\0"),
        ];
        let races = sets_of_races(&forms_in(Slot::Normal(0), &records));
        for race in [OTHER, SHARES, GIVES] {
            let behaviors: Vec<&str> = races.sets_of(FormId(race)).map(|set| &*set.behavior).collect();
            assert_eq!(behaviors, ["Given.hkx"], "{race:x}");
        }
    }
}
