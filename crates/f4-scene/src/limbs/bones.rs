//! Which bones go with a limb that is cut off.
//!
//! The limb gets a small skeleton of its own: the bones that move its triangles, what holds them together, and bodies
//! for physics from the cut on. Limbs that come off as they are in the mesh take the bone with all that is below it.

use std::collections::HashSet;

use f4_core::{maths::Transform, name::Name};

/// The node of a model that holds the limbs that came off. Nothing below it is a bone of the body.
pub const LIMB_NODE: &str = "Severed Limbs";

/// A bone of the body, or another node of its model.
#[derive(Clone, Debug)]
pub struct Bone {
    /// What it is called.
    pub name: Name,
    /// The one above it, which comes before it in the list.
    pub parent: Option<usize>,
    /// Its place in the one above.
    pub place: Transform,
    /// Whether physics has a body for it.
    pub has_body: bool,
    /// Whether it is the root of a model, which is never copied just to hold bones together.
    pub is_model: bool,
}

/// A bone of a limb, copied from the body.
#[derive(Clone, Debug, PartialEq)]
pub struct LimbBone {
    /// Which one of the body's it is.
    pub bone: usize,
    /// Its place in the one above, as it is in the body, but never mirrored.
    pub place: Transform,
    /// Whether it gets a copy of the body that physics has for it.
    pub has_body: bool,
    /// The bones below it. Some between them can be left out.
    pub children: Vec<LimbBone>,
}

/// Copies the bones that a limb needs. `moved` are those that move its triangles, and `cut` is the one that was cut.
///
/// The names count, so bones of the same name are copied together. Nothing is copied if the limb needs none of them, or
/// if the list is not in order.
pub fn limb_bones(body: &[Bone], moved: &HashSet<Name>, cut: Name) -> Option<LimbBone> {
    let mut children = vec![Vec::new(); body.len()];
    let mut roots = Vec::new();
    for (index, bone) in body.iter().enumerate() {
        match bone.parent {
            // Without this, bones in a circle would never end.
            Some(parent) if parent >= index => return None,
            Some(parent) => children[parent].push(index),
            None => roots.push(index),
        }
    }
    let &root = roots.first()?;
    let skeleton = Skeleton { body, children, moved };
    let top = skeleton.top(root);
    Copying { skeleton: &skeleton, top, cut, is_above_top: false, has_bodies: false }.copy(root, false, false)
}

/// The bones of a body as a tree.
struct Skeleton<'a> {
    body: &'a [Bone],
    /// The bones below each.
    children: Vec<Vec<usize>>,
    moved: &'a HashSet<Name>,
}

impl Skeleton<'_> {
    fn is_moved(&self, bone: usize) -> bool {
        self.moved.contains(&self.body[bone].name)
    }

    /// The bone that holds all others together that are moved.
    fn top(&self, root: usize) -> Option<usize> {
        // The last one that fits is the uppermost one.
        let (mut top, mut moved_below_top) = (None, 0);
        for bone in self.upwards_to(root) {
            let moved_below = self.children[bone].iter().filter(|&&child| self.is_moved(child)).count();
            if self.is_moved(bone) || moved_below > 1 || moved_below == 1 && moved_below_top == 0 {
                (top, moved_below_top) = (Some(bone), moved_below);
            }
        }
        top
    }

    /// A bone and all below it, each after those below it.
    fn upwards_to(&self, bone: usize) -> Vec<usize> {
        let below = self.children[bone].iter().flat_map(|&child| self.upwards_to(child));
        below.chain([bone]).collect()
    }
}

/// The state while bones are copied from the lowest to the root.
struct Copying<'a> {
    skeleton: &'a Skeleton<'a>,
    top: Option<usize>,
    cut: Name,
    /// Whether the uppermost bone that is needed is done.
    is_above_top: bool,
    /// Whether a bone that was copied has a body for physics.
    has_bodies: bool,
}

impl Copying<'_> {
    /// Copies a bone with those below it, or only these if it is not needed.
    fn copy(&mut self, bone: usize, is_below_moved: bool, is_below_cut: bool) -> Option<LimbBone> {
        let original = &self.skeleton.body[bone];
        if original.name == Name::new(LIMB_NODE) {
            return None;
        }
        let needs_body = is_below_cut || original.name == self.cut;
        let mut is_needed = self.skeleton.is_moved(bone);
        let below = &self.skeleton.children[bone];
        let is_below_moved_too = is_below_moved || is_needed;
        let mut children: Vec<_> =
            below.iter().filter_map(|&child| self.copy(child, is_below_moved_too, needs_body)).collect();
        if !children.is_empty() && !original.is_model {
            self.has_bodies |= children.iter().any(|child| child.has_body);
            // Goes on upwards until there is a body to move the limb with.
            is_needed |= !self.is_above_top || !self.has_bodies;
        }
        self.is_above_top |= Some(bone) == self.top;
        if is_needed || is_below_moved && !children.is_empty() || children.len() > 1 {
            let place = Transform { scale: original.place.scale.abs(), ..original.place };
            return Some(LimbBone { bone, place, has_body: needs_body && original.has_body, children });
        }
        children.pop()
    }
}

#[cfg(test)]
mod tests {
    use f4_core::{maths::Transform, name::Name};

    use super::{Bone, LIMB_NODE, LimbBone, limb_bones};

    /// A body of bones that follow each other, each with its name, the one above it, and whether physics has a body.
    fn body(bones: &[(&str, Option<usize>, bool)]) -> Vec<Bone> {
        let bone = |&(name, parent, has_body): &(&str, _, _)| Bone {
            name: Name::new(name),
            parent,
            place: Transform { scale: -1.0, ..Transform::IDENTITY },
            has_body,
            is_model: parent.is_none(),
        };
        bones.iter().map(bone).collect()
    }

    /// The names of bones, each with those below it, and with a star if they have a body.
    fn names(body: &[Bone], limb: &LimbBone) -> String {
        let star = if limb.has_body { "*" } else { "" };
        let below: Vec<_> = limb.children.iter().map(|child| names(body, child)).collect();
        let name = format!("{}{star}", body[limb.bone].name);
        if below.is_empty() { name } else { format!("{name}({})", below.join(" ")) }
    }

    #[test]
    fn a_limb_has_what_holds_it_together() {
        let body = body(&[
            ("Root", None, false),
            ("Spine", Some(0), true),
            ("Arm", Some(1), true),
            ("Twist", Some(2), false),
            ("Hand", Some(3), true),
            ("Thumb", Some(4), false),
            ("Finger", Some(4), false),
            ("Leg", Some(0), true),
            (LIMB_NODE, Some(0), false),
            ("Foot", Some(8), false),
        ]);
        let limb = |moved: &[&str], cut| {
            let limb = limb_bones(&body, &moved.iter().map(|name| Name::new(name)).collect(), Name::new(cut))?;
            assert_eq!(limb.place.scale, 1.0);
            Some(names(&body, &limb))
        };
        // What was cut has a body, and so has what is below it. The bone above holds the arm.
        assert_eq!(limb(&["Arm", "Hand"], "Arm").as_deref(), Some("Spine(Arm*(Twist(Hand*)))"));
        // Nothing above the hand is needed, as the hand holds both, and the cut is there.
        assert_eq!(limb(&["Thumb", "Finger"], "Hand").as_deref(), Some("Hand*(Thumb Finger)"));
        // One is not there, and the other is off already.
        assert_eq!([limb(&["Tail"], "Arm"), limb(&["Foot"], "Foot")], [None, None]);
    }
}
