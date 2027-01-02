//! Whom somebody keeps away from.

use f4_world::ReferenceKey;

use super::{Others, distance_squared};
use crate::packages::places::Presence;

/// Whom somebody keeps away from, in the order in which the package names them. Nobody is in it twice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avoided(Vec<ReferenceKey>);

impl FromIterator<ReferenceKey> for Avoided {
    fn from_iter<I: IntoIterator<Item = ReferenceKey>>(references: I) -> Self {
        let mut avoided = Self::default();
        for reference in references {
            if !avoided.0.contains(&reference) {
                avoided.0.push(reference);
            }
        }
        avoided
    }
}

impl Avoided {
    /// All of them.
    pub fn references(&self) -> &[ReferenceKey] {
        &self.0
    }

    /// Takes a list as it is, as from a save.
    pub(super) fn from_saved(references: Vec<ReferenceKey>) -> Self {
        Self(references)
    }

    /// Takes out everybody who is gone, and the dead if they no longer count.
    pub(super) fn forget(&mut self, forgets_dead: bool, world: &impl Others) {
        self.0.retain(|&reference| !is_gone(reference, forgets_dead, world));
    }

    /// Who is closest to somebody, if anybody is in the same space.
    ///
    /// The first one who is gone is taken out, and ends the search for this time, as in the original. So those behind
    /// them do not count until the next frame.
    pub(super) fn closest(
        &mut self,
        person: &Presence,
        forgets_dead: bool,
        world: &impl Others,
    ) -> Option<(ReferenceKey, Presence)> {
        let gone = self.0.iter().position(|&reference| is_gone(reference, forgets_dead, world));
        let mut closest = None;
        let mut least = f32::MAX;
        for &reference in &self.0[..gone.unwrap_or(self.0.len())] {
            let Some(presence) = world.presence(reference) else { continue };
            // From the reference to the person: it is the person who must not be absent.
            if let Some(distance) = distance_squared(&presence, person, world).filter(|&distance| distance < least) {
                (closest, least) = (Some((reference, presence)), distance);
            }
        }
        if let Some(gone) = gone {
            self.0.remove(gone);
        }
        closest
    }
}

fn is_gone(reference: ReferenceKey, forgets_dead: bool, world: &impl Others) -> bool {
    world.presence(reference).is_none_or(|presence| presence.is_absent) || (forgets_dead && world.is_dead(reference))
}
