//! Somebody watches a fight for [`ObserveCombat`](super::steps::Step::ObserveCombat).

use f4_core::random::Random;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::deeds::{Deed, Remark, Retreat};
use crate::packages::made::{Caution, Fighters, Spectacle};

/// What an onlooker is like in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Onlooker {
    /// Who it is.
    pub person: ReferenceKey,
    /// Where they are.
    pub position: Vec3,
    /// Whether they are on a way.
    pub is_on_way: bool,
    /// Whether they say something.
    pub is_speaking: bool,
    /// How many seconds the frame took.
    pub seconds: f32,
    /// The time, in milliseconds.
    pub now: u64,
}

/// Watches for a frame. Who is too close to the fight looks for a way out now and then, and who is far enough away stops
/// to watch.
pub fn watch_fight(
    spectacle: &mut Spectacle,
    onlooker: &Onlooker,
    fighters: &mut impl Fighters,
    random: &mut Random,
    caution: &Caution,
) -> Vec<Deed> {
    /// So many milliseconds are between two ways.
    const PAUSE: u64 = 1500;
    /// People keep so much farther away than they have to.
    const MARGIN: f32 = 128.0;
    const GOAL_RADIUS: f32 = 64.0;

    if spectacle.is_complete() {
        return vec![Deed::EndInterruption];
    }
    let &Onlooker { person, position, is_on_way, is_speaking, seconds, now } = onlooker;
    spectacle.update(person, now, fighters, caution);
    let is_close = spectacle.reaches(position, caution);

    let mut deeds = vec![spectacle.attraction(fighters).map_or(Deed::StopWatching, Deed::Watch)];
    let about = spectacle.comment(is_speaking, seconds, random, fighters, caution);
    deeds.extend(about.map(|about| Deed::Say(Remark::ObservesCombat, about)));
    if !is_on_way && now > spectacle.sought_way_at.wrapping_add(PAUSE) {
        spectacle.sought_way_at = now;
        deeds.push(Deed::Run);
        if is_close {
            deeds.push(Deed::Retreat(Retreat {
                distance: spectacle.radius + MARGIN,
                radius: GOAL_RADIUS,
                hazards: spectacle.hazards(),
                faces: Some(spectacle.center),
                runs: true,
            }));
        }
    }
    if !is_close {
        deeds.push(Deed::EndInterruption);
    }
    deeds
}
