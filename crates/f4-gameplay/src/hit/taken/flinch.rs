//! How the body bends where something hit it.

use f4_core::maths::{direction, rotation::blend};
use f4_forms::body::{BodyPart, BodyParts, HitReaction};
use glam::{Mat3, Quat, Vec3};

use super::{super::Touch, Deed, Involved};

/// What is set in the [flags](f4_forms::body::BodyPartNumbers::flags) of a part that bends in its own way.
const HAS_OWN_REACTION: u8 = 1 << 1;

/// How many kinds of parts a body can have.
const KINDS: u8 = 26;

/// The bones of somebody, as they are in the world now.
pub trait Skeleton {
    /// What one bone is for this skeleton.
    type Bone: PartialEq;

    /// The bone with this name.
    fn bone(&self, name: &str) -> Option<Self::Bone>;

    /// The bone that was hit if no limb is known: the nearest one to this place.
    fn nearest(&self, place: Vec3) -> Option<Self::Bone>;

    /// The bones from this one up to the root, without the root.
    fn way_up(&self, bone: Self::Bone) -> Vec<Self::Bone>;

    /// Where a bone is, and how it is turned.
    fn place(&self, bone: &Self::Bone) -> (Vec3, Mat3);
}

/// Bones that bend together: where they begin and end, and how the middle is turned.
#[derive(Clone, Copy, Debug)]
struct Chain {
    start: Vec3,
    end: Vec3,
    right: Vec3,
}

impl Chain {
    /// How far the chain bends about each axis, in degrees.
    fn bend(&self, touch: &Touch) -> [f32; 3] {
        const MOST: f32 = -90.0;

        let along = direction(self.end - self.start);
        let lateral = along.cross(self.right);
        let vertical = along.cross(lateral);
        let twist = along.cross(touch.normal);
        // A hit at the start of the chain bends nothing, and one at its end everything.
        let share = direction(touch.place - self.start).dot(along).clamp(0.0, 1.0);
        let nearest = self.start + (self.end - self.start) * share;
        let amount =
            [touch.normal.dot(lateral), touch.normal.dot(vertical), direction(touch.place - nearest).dot(twist)];
        amount.map(|amount| amount * MOST * share)
    }
}

/// What bends if a bone between the two is hit: the bones, and how the names of the variables begin.
fn names(reaction: &HitReaction) -> Option<[&str; 3]> {
    fn name(name: Option<&String>) -> Option<&str> {
        name.map(String::as_str).filter(|name| !name.is_empty())
    }
    let variables = reaction.variables.as_deref().unwrap_or_default();
    Some([name(reaction.first_bone.as_ref())?, name(reaction.last_bone.as_ref())?, variables])
}

/// What each part of the body does that bends: its variables and the angles.
fn bends<'a>(
    body: &'a BodyParts,
    limb: Option<u8>,
    touch: &Touch,
    skeleton: &impl Skeleton,
) -> Vec<(&'a str, [f32; 3])> {
    let hit = match limb.and_then(|limb| body.part(limb)) {
        Some(BodyPart { bone, .. }) => bone.as_deref().and_then(|bone| skeleton.bone(bone)),
        None => skeleton.nearest(touch.place),
    };
    let way_up = hit.map_or_else(Vec::new, |hit| skeleton.way_up(hit));
    let parts = (0..KINDS).filter_map(|kind| body.part(kind));
    parts
        .filter_map(|part| {
            let is_own = part.numbers.flags & HAS_OWN_REACTION != 0;
            let [first, last, variables] = names(if is_own { &part.reaction } else { &body.reaction })?;
            let (first, last) = (skeleton.bone(first)?, skeleton.bone(last)?);
            if first == last || !way_up.contains(&first) {
                return None;
            }
            let [(start, turned_first), (end, turned_last)] = [&first, &last].map(|bone| skeleton.place(bone));
            let turned = blend(Quat::from_mat3(&turned_first), Quat::from_mat3(&turned_last), 0.5);
            Some((variables, Chain { start, end, right: turned * Vec3::X }.bend(touch)))
        })
        .collect()
}

impl<W: Involved> super::Encounter<'_, '_, W> {
    /// Lets the part of the body twitch that was hit.
    pub(super) fn flinch(&mut self) {
        let Some(body) = self.target.body.filter(|_| self.target.can_flinch) else { return };
        let bends = self.world.skeleton().map(|skeleton| bends(body, self.hit.limb, &self.hit.touch, &skeleton));
        for (variables, angles) in bends.into_iter().flatten() {
            self.world.act(Deed::Flinch);
            if !variables.is_empty() {
                for (axis, angle) in ["XTwist", "YTwist", "ZTwist"].into_iter().zip(angles) {
                    self.world.act(Deed::Bend { variables, axis, angle });
                }
            }
            self.world.act(Deed::HoldFlinches(self.rules.taken.flinch_seconds));
        }
    }
}
