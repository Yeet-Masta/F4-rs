//! Looking for a chair or a bed.

use f4_core::{random::Random, settings::settings};
use f4_world::{ActorKey, ReferenceKey};

use super::{CAN_SIT, CAN_SLEEP, Interactions, Scene, Seating};

settings! {
    /// How far people look for chairs and beds.
    pub struct SearchRange {
        /// How far, if their package says nothing, in game units.
        usual: f32 = Game("fAIFindBedChairsDistance", 8000.0),
    }
}

impl SearchRange {
    /// How far somebody looks. `of_package` is what their package allows: the radius of its place for those who eat, and
    /// how far it lets them look for anybody else. Without it, one that is about a whole interior allows all of that.
    pub fn for_package(&self, of_package: Option<f32>, is_about_interior: bool) -> f32 {
        of_package.unwrap_or(if is_about_interior { f32::MAX } else { self.usual })
    }
}

/// Chairs or beds that somebody found, the best first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// What they can still try.
    pub furniture: Vec<ReferenceKey>,
}

/// Finds chairs, or beds if they do not `sit`, for somebody among what is `near`, in the order in which the cells have
/// it. What belongs to them comes before what belongs to nobody, and what was found last comes first.
pub fn find_seats<S: Scene>(
    state: &Interactions,
    scene: &S,
    who: ActorKey,
    sits: bool,
    near: impl IntoIterator<Item = ReferenceKey>,
) -> Found {
    let wanted = if sits { CAN_SIT } else { CAN_SLEEP };
    let mut furniture: Vec<_> = Vec::new();
    for reference in near {
        let fits = scene.furniture(reference).is_some_and(|record| record.flags & wanted != 0);
        if fits
            && !furniture.contains(&reference)
            && scene.may_rest_on(who, reference)
            && state.has_free_place(scene, reference)
        {
            furniture.push(reference);
        }
    }
    furniture.reverse();
    put_owned_first(&mut furniture, |reference| scene.has_owner(reference));
    Found { furniture }
}

/// Puts what belongs to somebody before the rest. The order among each is that of the original, which exchanges them.
fn put_owned_first(furniture: &mut [ReferenceKey], is_owned: impl Fn(ReferenceKey) -> bool) {
    for first in 0..furniture.len() {
        let mut has_changed = false;
        for other in first..furniture.len() {
            if !is_owned(furniture[first]) && is_owned(furniture[other]) {
                furniture.swap(first, other);
                has_changed = true;
            }
        }
        if !has_changed {
            break;
        }
    }
}

/// Takes the first of what was found that has a free place, and forgets those before it. If that belongs to nobody, any of
/// those that are left does as well, and chance decides.
pub fn take_any(
    found: &mut Found,
    random: &mut Random,
    has_free_place: impl Fn(ReferenceKey) -> bool,
    is_owned: impl Fn(ReferenceKey) -> bool,
) -> Option<ReferenceKey> {
    let free = found.furniture.iter().position(|reference| has_free_place(*reference));
    found.furniture.drain(..free.unwrap_or(found.furniture.len()));
    let first = *found.furniture.first()?;
    if is_owned(first) {
        return Some(first);
    }
    let index = random.number() % found.furniture.len() as u32;
    found.furniture.get(index as usize).copied()
}

impl Interactions {
    /// Whether some furniture has a place that nobody uses or has reserved.
    fn has_free_place(&self, scene: &impl Scene, furniture: ReferenceKey) -> bool {
        let Some(record) = scene.furniture(furniture) else { return false };
        let nobody = super::Places::default();
        let places = self.places(furniture).unwrap_or(&nobody);
        places.first_free(record, None, Some(scene.now()), |_| false, |user| scene.exists(user)).is_some()
    }
}

impl<S: Scene> Seating<'_, S> {
    /// Finds chairs or beds for somebody, as [`find_seats`] does.
    pub fn find_seats(&self, who: ActorKey, sits: bool, near: impl IntoIterator<Item = ReferenceKey>) -> Found {
        find_seats(self.state, self.scene, who, sits, near)
    }
}
