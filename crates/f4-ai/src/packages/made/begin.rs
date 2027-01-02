//! How people begin to watch a fight, or to flee, and through which door.

use f4_forms::{
    FormId, Link,
    cell::Cell,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Caution, Escape, Memory, Spectacle};
use crate::{
    life::LifeState,
    packages::{
        choose::{Content, MadePackage},
        inputs::older::Older,
        places::Surroundings,
        rules::{
            flags::Flags,
            kind::{Action, Kind},
        },
    },
};

/// Somebody near a fight of others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bystander {
    /// Where they are.
    pub position: Vec3,
    /// The kind of the package that they do, if it is of one.
    pub kind: Option<Kind>,
    /// What they do for their own package, and for one that they do first.
    pub actions: [Option<Action>; 2],
    /// Whether their package lets them watch fights.
    pub may_watch: bool,
    /// Whether they fight.
    pub is_in_fight: bool,
    /// Whether somebody commands them, or they wait for a command.
    pub is_commanded: bool,
    /// Whether they are [restrained](crate::life::LifeState::Restrained).
    pub is_restrained: bool,
    /// Whether the player is who they do something with.
    pub is_with_player: bool,
    /// Whether they get into furniture, or out of it.
    pub is_changing_posture: bool,
    /// Whether their kind of person has a package of its own for fights that they see.
    pub has_own_package: bool,
}

/// What somebody does about a fight that they see.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interest {
    /// They go on with what they do.
    None,
    /// They do the package that their kind of person has for it. In it, the target that stands for why it interrupts others
    /// is the one who fights.
    OwnPackage,
    /// They [watch](Spectacle) it. First they leave everything else, get up, and go no further.
    Watches,
}

impl Bystander {
    /// What they do about it.
    ///
    /// The original asks whether they are near the fight before it knows where that is. It takes the middle of the world or
    /// the room for it, so that nobody watches who is farther away from there than [`Caution::reach`] twice.
    pub fn interest(&self, caution: &Caution) -> Interest {
        let talks_to_player = self.kind == Some(Kind::InGameDialogue) && self.is_with_player;
        if self.kind == Some(Kind::Flee)
            || self.is_in_fight
            || self.is_commanded
            || self.is_restrained
            || talks_to_player
            || self.is_changing_posture
            || !self.may_watch
        {
            return Interest::None;
        }
        if self.has_own_package {
            return Interest::OwnPackage;
        }
        let is_busy = self.actions.into_iter().flatten().any(holds_attention);
        if !is_busy && Spectacle::default().reaches(self.position, caution) {
            Interest::Watches
        } else {
            Interest::None
        }
    }
}

/// Whether somebody who does this does not look at a fight.
fn holds_attention(action: Action) -> bool {
    matches!(action, Action::ObserveCombat | Action::Flee | Action::FleeWithoutCombat)
}

/// How somebody begins to flee.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flight {
    /// From whom or what. Without it, they only go to the refuge.
    pub danger: Option<ReferenceKey>,
    /// Whether they know it.
    pub knows_danger: bool,
    /// Whether it is from a fight.
    pub is_from_fight: bool,
    /// How far away they want to be, if that is not what is usual.
    pub distance: Option<f32>,
    /// To whom or what they flee.
    pub refuge: Option<ReferenceKey>,
    /// The room into which they flee. It does not count if there is a refuge.
    pub room: Option<Link<Cell>>,
    /// How near to it is near enough, if that is not what is usual.
    pub refuge_distance: Option<f32>,
}

/// Whether somebody can begin to flee.
pub fn can_flee(life: LifeState) -> bool {
    !life.is_dead() && !matches!(life, LifeState::Restrained | LifeState::Unconscious)
}

/// How many seconds are between two searches for a door. Who begins to flee without a refuge, and does not wait for the
/// next search already, waits this long for the first one.
pub const TIME_BETWEEN_DOORS: f32 = 20.0;

/// What a fight never leaves as it was in the package of somebody who flees from it.
const NOT_IN_FIGHT: Flags = Flags::CONTINUES_IN_COMBAT.union(Flags::from_bits_retain(1 << 25));

impl Flight {
    /// A new package for somebody who does not flee yet.
    pub fn package(id: FormId) -> Option<MadePackage> {
        let mut older = Older::new(Kind::Flee)?;
        older.flags |= Flags::MUST_REACH_PLACE | Flags::MUST_COMPLETE;
        Some(MadePackage::older(id, older, Action::Flee))
    }

    /// Lets somebody flee. `package` is what they do, if that is to flee already, or else a new one.
    pub fn begin(&self, package: &mut MadePackage, world: &impl Surroundings) {
        let link = |reference: ReferenceKey| world.id(reference).map(Link::new);
        let Content::Older(older) = &mut package.content else { return };
        let Some(Memory::Escape(escape)) = &mut package.memory else { return };
        if let Some(danger) = self.danger {
            escape.add(danger);
        }
        let danger = self.danger.and_then(link);
        if older.place.is_none() && self.danger.is_some() {
            older.place = Some(PackagePlace { at: PlaceChoice::Reference(danger), ..PackagePlace::default() });
        }
        let target = older.target.get_or_insert(PackageTarget { who: TargetChoice::Kind(0), value: 0 });
        if self.danger.is_some() || matches!(target.who, TargetChoice::Reference(_)) {
            target.who = TargetChoice::Reference(danger);
        }
        if let Some(distance) = self.distance {
            target.value = distance as i32;
        }
        let radius = self.refuge_distance.map_or(0, |radius| radius as u32);
        let goal = match (self.refuge, self.room) {
            (Some(refuge), _) => Some((PlaceChoice::Reference(link(refuge)), radius)),
            // Whole rooms have no radius.
            (None, Some(room)) => Some((PlaceChoice::Cell(Some(Link::new(room.id))), 0)),
            (None, None) => None,
        };
        if let Some((at, radius)) = goal {
            older.place = Some(PackagePlace { at, radius, ..PackagePlace::default() });
            escape.finds_own_goal = false;
        }
        escape.refuge = self.refuge.or(escape.refuge);
        escape.knows_danger = self.knows_danger;
        escape.is_from_fight = self.is_from_fight;
        escape.has_escaped = false;
        escape.safe_seconds *= 0.0;
        package.action = Action::Flee;
        if self.is_from_fight {
            older.flags.remove(NOT_IN_FIGHT);
            package.package.flags &= !NOT_IN_FIGHT.bits();
        }
    }
}

/// A door near somebody who flees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    /// The door.
    pub reference: ReferenceKey,
    /// Where it is.
    pub position: Vec3,
    /// Whether it leads to another room or world, and nobody took it away or locked prisoners in behind it.
    pub leads_away: bool,
    /// Whether it is locked, and they neither own it nor have the key.
    pub is_barred: bool,
}

impl Escape {
    /// Doors farther away than this do not count, in game units.
    pub const DOOR_REACH: f32 = 4000.0;

    /// Looks for a door through which to flee, and returns whether there is one. The first one counts that is far from the
    /// danger, or farther from it than from the one who flees, and to which they `can_go`.
    ///
    /// Nobody looks for one if the package says where to flee. `danger` is where it is, and whether that is in a room.
    pub fn find_door(
        &mut self,
        runner: Vec3,
        danger: Option<(Vec3, bool)>,
        doors: impl IntoIterator<Item = Door>,
        mut can_go: impl FnMut(ReferenceKey) -> bool,
    ) -> bool {
        const FAR_IN_ROOM: f32 = 128.0;
        const FAR_OUTDOORS: f32 = 800.0;

        let Some((danger, is_in_room)) = danger.filter(|_| self.finds_own_goal) else { return false };
        let far = if is_in_room { FAR_IN_ROOM } else { FAR_OUTDOORS };
        let door = doors.into_iter().find(|door| {
            let distance = door.position.distance_squared(danger);
            let is_safe = distance > far * far || distance > door.position.distance_squared(runner);
            door.leads_away && is_safe && !door.is_barred && can_go(door.reference)
        });
        self.door = door.map(|door| door.reference);
        door.is_some()
    }
}
