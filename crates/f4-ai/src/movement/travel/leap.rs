//! Putting somebody to another place at once, which can be in another room or world.

use f4_forms::{Link, cell::Cell, location::Location, navmesh::Place};
use glam::Vec3;

/// Where somebody is put, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leap {
    /// The position.
    pub position: Vec3,
    /// The room, or the world with any of its cells.
    pub place: Place,
    /// Which way they look there, and how far down.
    pub heading: f32,
    /// See [`Self::heading`].
    pub pitch: f32,
    /// Whether they begin anew there: they forget their path and their fight, and choose what to do.
    pub starts_anew: bool,
    /// Whether they ride. Then they do not get up.
    pub with_mount: bool,
    /// Whether they can also get to places that are closed to followers of the player.
    pub ignores_bans: bool,
}

/// Something that happens to somebody who is put elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LeapDeed {
    /// They get up from what they use, at once.
    GetUp,
    /// They stand, if something has knocked them down.
    Stand,
    /// They are at this position.
    Move(Vec3),
    /// They look there, as angles.
    Turn(Vec3),
    /// Nobody can know yet whether they can stand there. They are to get to a
    /// [safe place](super::safe_place) when the cell is there.
    DoubtPlace,
    /// They belong to this room or world.
    Enter(Place),
    /// Whoever wants to know hears that they have left a location.
    TellLocation(Option<Link<Location>>),
    /// Their model follows, into this cell.
    MoveModel(Link<Cell>),
    /// They forget the path.
    ForgetPath,
    /// They stop fighting.
    StopFighting,
    /// What has interrupted their package is over.
    EndInterruption,
    /// Time has passed for them until now.
    CatchUp,
    /// They choose what to do.
    ChoosePackage,
    /// Whoever steers them forgets what was.
    ClearController,
    /// Whoever counts how often they fail to get through begins anew.
    ForgetTrouble,
}

/// Somebody who can be put elsewhere. They are asked again after each deed.
pub trait Leaper {
    /// Does something, or lets it happen.
    fn act(&mut self, deed: LeapDeed);

    /// Whether they follow the player, and this place is closed to followers. In some areas, nobody cares.
    fn is_banned(&self, place: Place) -> bool;

    /// Whether they use furniture that stays behind.
    fn has_to_get_up(&self) -> bool;

    /// Whether they think.
    fn thinks(&self) -> bool;

    /// Whether anybody steers them.
    fn is_steered(&self) -> bool;

    /// How far they lean to the side.
    fn roll(&self) -> f32;

    /// The place where they are, and its location.
    fn surroundings(&self) -> (Option<Place>, Option<Link<Location>>);

    /// The cell of a position. In a world, this is the sky for those who are there already.
    fn cell(&self, place: Place, position: Vec3) -> Option<Link<Cell>>;

    /// Whether a cell is loaded.
    fn is_loaded(&self, cell: Link<Cell>) -> bool;

    /// Whether the player is on the way to another place.
    fn player_travels(&self) -> bool;
}

impl Leap {
    /// Puts somebody there, unless they have to stay away.
    pub fn apply(&self, who: &mut impl Leaper) {
        if !self.ignores_bans && who.is_banned(self.place) {
            return;
        }
        if !self.with_mount && who.has_to_get_up() {
            who.act(LeapDeed::GetUp);
        }
        if who.thinks() {
            who.act(LeapDeed::Stand);
        }
        let (old_place, old_location) = who.surroundings();
        who.act(LeapDeed::Move(self.position));
        let cell = who.cell(self.place, self.position);
        let roll = if who.thinks() { who.roll() } else { 0.0 };
        who.act(LeapDeed::Turn(Vec3::new(self.pitch, roll, self.heading)));
        let loaded = |who: &_| cell.filter(|cell| Leaper::is_loaded(who, *cell));
        if loaded(who).is_none() || who.player_travels() {
            who.act(LeapDeed::DoubtPlace);
        }
        who.act(LeapDeed::Enter(self.place));
        let (new_place, new_location) = who.surroundings();
        if is_same_world(old_place, new_place) && old_location != new_location {
            who.act(LeapDeed::TellLocation(old_location));
        }
        if let Some(cell) = loaded(who) {
            who.act(LeapDeed::MoveModel(cell));
        }
        if self.starts_anew {
            self.start_anew(who);
        }
        if who.is_steered() {
            who.act(LeapDeed::ForgetTrouble);
        }
    }

    fn start_anew(&self, who: &mut impl Leaper) {
        if who.thinks() {
            let deeds = [
                LeapDeed::ForgetPath,
                LeapDeed::StopFighting,
                LeapDeed::EndInterruption,
                LeapDeed::CatchUp,
                LeapDeed::ChoosePackage,
            ];
            deeds.into_iter().for_each(|deed| who.act(deed));
        }
        if who.is_steered() {
            who.act(LeapDeed::ClearController);
        }
    }
}

/// Whether both are in the same world. Rooms are in none.
fn is_same_world(first: Option<Place>, second: Option<Place>) -> bool {
    let world = |place| if let Some(Place::World { world, .. }) = place { Some(world) } else { None };
    world(first).is_some_and(|first| world(second) == Some(first))
}
