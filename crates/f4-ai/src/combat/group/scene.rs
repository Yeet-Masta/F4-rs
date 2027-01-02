//! What a group asks the world, and what it has done there.

use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use crate::{
    combat::{
        board::Board,
        controller::{GroupId, Line},
        events::Event,
        state::{Place, Report},
    },
    detection::{Awareness, Pair},
};

slotmap::new_key_type! {
    /// Holds on to what a group has seen already of the area that it searches.
    pub struct SeenKey;
}

/// What a group has to know of a member who has a fighter. The player has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition {
    /// The group that the fighter believes to be in.
    pub group: GroupId,
    /// Whom they fight.
    pub target: Option<ActorKey>,
    /// Whether their fight is still being prepared.
    pub is_initializing: bool,
    /// Whether they flee, and have a reason to go on with that.
    pub is_fleeing: bool,
}

/// Where somebody aims.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// The direction, in radians, clockwise from north.
    pub heading: f32,
    /// Whether they have something to look at, and do not only look ahead.
    pub has_target: bool,
}

/// Somebody who looks for a target that is lost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lookout {
    /// From where they look.
    pub place: Place,
    /// In which direction, from 0 to a full turn, in radians.
    pub heading: f32,
}

/// Knows everybody in the world, and does for a [`Squad`](super::Squad) what it wants to have done.
///
/// Questions about somebody are only asked if they [are there](Self::is_there).
pub trait Scene {
    /// Whether somebody is still in the game.
    fn is_there(&self, actor: ActorKey) -> bool;
    /// The player.
    fn player(&self) -> ActorKey;
    /// Where somebody is.
    fn place(&self, actor: ActorKey) -> Place;
    /// Whether somebody is so near the player that they look around for themselves.
    fn is_near(&self, actor: ActorKey) -> bool;
    /// Whether the cell around somebody is loaded.
    fn is_loaded(&self, actor: ActorKey) -> bool;
    /// Whether somebody fights and does not ignore it.
    fn is_active(&self, actor: ActorKey) -> bool;
    /// Whether somebody is dead.
    fn is_dead(&self, actor: ActorKey) -> bool;
    /// Whether nobody has to fight somebody any more, as they are dead, unconscious, disabled or deleted.
    fn is_out(&self, actor: ActorKey) -> bool;
    /// Whether somebody cannot be hurt.
    fn is_invulnerable(&self, actor: ActorKey) -> bool;
    /// Whether somebody flees.
    fn is_fleeing(&self, actor: ActorKey) -> bool;
    /// Whether somebody sneaks.
    fn is_sneaking(&self, actor: ActorKey) -> bool;
    /// Whether somebody is invisible.
    fn is_invisible(&self, actor: ActorKey) -> bool;
    /// Whether somebody is a companion of the player.
    fn is_companion(&self, actor: ActorKey) -> bool;
    /// Whether somebody is a guard.
    fn is_guard(&self, actor: ActorKey) -> bool;
    /// Whether somebody began their fight themselves.
    fn is_aggressor(&self, actor: ActorKey) -> bool;
    /// How somebody fights, if they have a fighter.
    fn condition(&self, actor: ActorKey) -> Option<Condition>;
    /// Whom somebody fights. The player has a target too.
    fn target(&self, actor: ActorKey) -> Option<ActorKey>;
    /// The health that somebody has left.
    fn health(&self, actor: ActorKey) -> f32;
    /// How fast somebody runs, in game units each second.
    fn running_speed(&self, actor: ActorKey) -> f32;
    /// Where somebody aims.
    fn aim(&self, actor: ActorKey) -> Aim;
    /// The direction in which somebody looks, in radians.
    fn heading(&self, actor: ActorKey) -> f32;
    /// Where the gun of somebody is who aims out of cover.
    fn gun_out_of_cover(&self, actor: ActorKey) -> Option<Vec3>;
    /// Whether somebody is on the way to a place, and the way was found or is still being looked for.
    fn is_waiting_for_path(&self, actor: ActorKey) -> bool;

    /// Whether somebody may attack another one.
    fn can_attack(&self, actor: ActorKey, target: ActorKey) -> bool;
    /// Whether two fight each other.
    fn are_fighting(&self, actor: ActorKey, other: ActorKey) -> bool;
    /// The damage that somebody does to another one each second.
    fn damage_per_second(&self, actor: ActorKey, target: ActorKey) -> f32;
    /// How strong somebody is against another one: that damage, times their own health and with all else that counts.
    fn combat_strength(&self, actor: ActorKey, target: ActorKey) -> f32;
    /// Whether the player notices somebody.
    fn is_noticed_by_player(&self, actor: ActorKey) -> bool;
    /// Whether somebody fights a target from near enough to matter to it.
    fn is_engaging(&self, actor: ActorKey, target: ActorKey) -> bool;
    /// How easily somebody is noticed from where another one is: 1 right beside them, and 0 from very far away.
    fn nearness(&self, actor: ActorKey, observer: ActorKey) -> f32;
    /// Whether a position is in the half of the world that somebody looks at.
    fn is_before(&self, actor: ActorKey, position: Vec3) -> bool;
    /// Whether somebody aims at a position, within an angle in radians.
    fn is_aiming_at(&self, actor: ActorKey, position: Vec3, angle: f32) -> bool;

    /// Whether the cell of a place is loaded.
    fn is_place_loaded(&self, place: &Place) -> bool;
    /// Whether one can walk at a place.
    fn is_walkable(&self, place: &Place) -> bool;
    /// The height of the nearest ground on which one can walk.
    fn ground(&self, place: &Place) -> Option<f32>;
    /// Whether the ground between somebody and a position has no gap and nothing that one has to go around.
    fn is_open_ground(&self, actor: ActorKey, position: Vec3) -> bool;
    /// Whether the area that somebody stays in, and what they cannot reach, let them go that near to a place.
    fn may_go(&self, actor: ActorKey, place: &Place, radius: f32) -> bool;
    /// Whether nothing is known that keeps somebody from a place.
    fn can_reach(&self, actor: ActorKey, place: &Place) -> bool;
    /// Whether somebody can move at all.
    fn can_move(&self, actor: ActorKey) -> bool;
    /// Whether there will be a danger for somebody at a position, if they come there after so many seconds.
    fn is_threatened(&self, actor: ActorKey, position: Vec3, seconds: f32) -> bool;

    /// The doors around a place that lead somewhere else, in an order that does not change.
    fn doors(&self, place: &Place, radius: f32) -> Vec<ReferenceKey>;
    /// The door at the other end of one.
    fn other_side(&self, door: ReferenceKey) -> Option<ReferenceKey>;
    /// Where a door is, if it is still there.
    fn door_place(&self, door: ReferenceKey) -> Option<Place>;
    /// Whether somebody could be where a door leads.
    fn can_follow(&self, actor: ActorKey, door: ReferenceKey) -> bool;

    /// How much of its area a group has seen, from 0 to 1.
    fn seen_part(&self, seen: SeenKey) -> f32;
    /// Lets everything count as not seen.
    fn forget_seen(&mut self, seen: SeenKey);
    /// Begins to note what is seen of an area, or changes the area for which that is done. `sight` is how far one can
    /// see there. Without ground near the middle nothing changes.
    fn watch_area(&mut self, seen: Option<SeenKey>, middle: &Place, radius: f32, sight: f32) -> Option<SeenKey>;
    /// Notes what people see at this moment.
    fn see(&mut self, seen: SeenKey, lookouts: &[Lookout]);
    /// The same for another group, which goes on from there.
    fn copy_seen(&mut self, seen: SeenKey) -> SeenKey;
    /// Nobody needs it any more.
    fn drop_seen(&mut self, seen: SeenKey);

    /// Lets a member who is near the player look at a target from now on, again and again. The group
    /// [hears](super::Squad::hear) what comes of it, for as long as both belong to it.
    fn watch(&mut self, pair: Pair, group: GroupId);
    /// Lets a member look at a target, if what they know is too old, and gives what they know.
    fn look(&mut self, member: ActorKey, target: ActorKey) -> Option<Awareness>;
    /// Tells a member what is known of their own target.
    fn learn(&mut self, member: ActorKey, target: ActorKey, report: Report, awareness: &Awareness);
    /// Lets a member say something about somebody, if it is time for it. `board` is that of the group. Says whether
    /// they did.
    fn say(&mut self, line: Line, speaker: ActorKey, about: Option<ActorKey>, board: &mut Board) -> bool;
    /// The same, but only if the speaker sees the one whom it is about.
    fn say_if_seen(&mut self, line: Line, speaker: ActorKey, about: ActorKey, board: &mut Board) -> bool;
    /// Lets a member glance at somebody, after `delay` and for `seconds`.
    fn glance(&mut self, member: ActorKey, at: ActorKey, delay: f32, seconds: f32);
    /// Tells a member what happened.
    fn tell(&mut self, member: ActorKey, event: &Event);
    /// A member searches from now on.
    fn begin_search(&mut self, member: ActorKey);
    /// A member fights again, as a target was found.
    fn end_search(&mut self, member: ActorKey);
    /// Somebody is in another group from now on.
    fn change_group(&mut self, member: ActorKey, group: GroupId);
}
