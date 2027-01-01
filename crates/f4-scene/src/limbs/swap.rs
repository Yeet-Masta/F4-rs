//! Limbs that come off as they are in the mesh, and the gore that is shown where they were.
//!
//! This is how creatures and robots lose limbs, and how the trunk of anybody bursts. What is in a mesh without segments
//! is not changed. The original decides for each model that hangs on an actor: if any of its shapes has triangles of the
//! limb, all of them are copied for the limb.

use super::{
    Limb,
    segments::{ShownSegments, Slot},
};

/// Takes a limb off a shape, and gives the shape that the limb has from now on.
pub fn sever(body: &mut ShownSegments, segment: usize) -> ShownSegments {
    let mut limb = body.clone();
    body.hide(segment);
    show_gore(body, segment, Slot::BODY_CAP);
    for other in (0..limb.len()).filter(|&other| other != segment) {
        limb.hide(other);
    }
    show_gore(&mut limb, segment, Slot::LIMB_CAP);
    limb
}

/// Takes a limb off a shape of which nothing is left. Says whether the shape is still there: if the trunk bursts, all
/// shapes that have a part of it vanish with everything else that they show.
#[must_use]
pub fn burst(body: &mut ShownSegments, segment: usize, limb: Limb) -> bool {
    body.hide(segment);
    if limb == Limb::TORSO {
        return false;
    }
    show_gore(body, segment, Slot::BODY_CAP);
    true
}

/// Shows the gore of one kind at a limb. The end of a limb replaces the wound that it had when it was crippled.
pub fn show_gore(shape: &mut ShownSegments, segment: usize, gore: Slot) {
    let replaces_wound = [Slot::LIMB_CAP, Slot::BODY_CAP].contains(&gore);
    for (part, slot) in numbered(shape, segment) {
        if slot == gore {
            shape.show_part(segment, part);
        } else if replaces_wound && slot == Slot::WOUND {
            shape.hide_part(segment, part);
        }
    }
    hide_other_ends(shape, segment, gore);
}

/// Shows only the parts of a limb that are for one thing, and nothing of segments without parts.
///
/// The original does this with the head of somebody who lost it, where only the end of the neck stays.
pub fn show_only(shape: &mut ShownSegments, segment: usize, wanted: Slot) {
    for other in 0..shape.len() {
        if shape.slots(other).len() == 0 {
            shape.hide(other);
        }
    }
    for (part, slot) in numbered(shape, segment) {
        if slot == wanted {
            shape.show_part(segment, part);
        } else {
            shape.hide_part(segment, part);
        }
    }
    hide_other_ends(shape, segment, wanted);
}

/// Hides the wound of a limb that is not crippled any more.
pub fn heal(shape: &mut ShownSegments, segment: usize) {
    for (part, slot) in numbered(shape, segment) {
        if slot == Slot::WOUND {
            shape.hide_part(segment, part);
        }
    }
}

/// On a limb that came off, hides the ends that the body has where other limbs were.
fn hide_other_ends(shape: &mut ShownSegments, segment: usize, shown: Slot) {
    if shown != Slot::LIMB_CAP {
        return;
    }
    for other in (0..shape.len()).filter(|&other| other != segment) {
        for (part, slot) in numbered(shape, other) {
            if slot == Slot::BODY_CAP {
                shape.hide_part(other, part);
            }
        }
    }
}

fn numbered(shape: &ShownSegments, segment: usize) -> Vec<(usize, Slot)> {
    shape.slots(segment).enumerate().collect()
}
