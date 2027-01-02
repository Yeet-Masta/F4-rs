//! Goes back to how somebody looked before.

use f4_forms::person::{BoneShape, Tint};

use super::{
    choices::Choices,
    editor::{Editor, Old},
    tints,
};

/// What the player is about to change, by the numbers of the movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Work {
    /// How thin, muscular and large somebody is.
    Build,
    /// The bones of a region.
    Sculpting,
    /// The color of the hair.
    HairColor,
    /// The hair.
    HairStyle,
    /// The beard.
    Beard,
    /// Scars, make-up and the like.
    Details,
    /// The color of the skin or of the eyes.
    Color,
    /// Which change of a region is chosen.
    Shape,
}

impl Work {
    /// The work with a number of the movie.
    pub fn from_number(number: i32) -> Option<Self> {
        const ALL: [Work; 8] = [
            Work::Build,
            Work::Sculpting,
            Work::HairColor,
            Work::HairStyle,
            Work::Beard,
            Work::Details,
            Work::Color,
            Work::Shape,
        ];
        ALL.get(usize::try_from(number).ok()?).copied()
    }
}

/// How something was, so that it can be again.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Before {
    /// Nothing is known.
    #[default]
    Nothing,
    /// The weights.
    Build([f32; 3]),
    /// The bones of a region, and all changes of the face.
    Sculpting(u32, BoneShape, Vec<(u32, f32)>),
    /// The place of the color of the hair.
    HairColor(Option<usize>),
    /// The place of the part of a kind.
    Part(u32, Option<usize>),
    /// All tints.
    Details(Vec<Tint>),
    /// The place of the color of the skin.
    Skin(Option<usize>),
    /// All changes of the face.
    Shapes(Vec<(u32, f32)>),
}

/// A place that does not exist.
const NOWHERE: usize = usize::MAX;

impl Editor {
    /// Remembers what some work in a region is about to change.
    pub fn remember(&self, work: Work, region: u32) -> Before {
        let looks = &self.looks;
        match work {
            Work::Build => Before::Build(looks.weight),
            Work::Sculpting => Before::Sculpting(region, self.bones(region), looks.face_shapes.clone()),
            Work::HairColor => Before::HairColor(self.hair_color()),
            Work::HairStyle => Before::Part(Choices::HAIR, self.part(Choices::HAIR)),
            Work::Beard => Before::Part(Choices::BEARD, self.part(Choices::BEARD)),
            Work::Details => Before::Details(looks.tints.clone()),
            Work::Color if self.is_about_eyes(region) => Before::Part(Choices::EYES, self.part(Choices::EYES)),
            Work::Color => Before::Skin(self.skin()),
            Work::Shape => Before::Shapes(looks.face_shapes.clone()),
        }
    }

    /// Whether a region is that of the eyes. If the race has none for them, this is so for no region at all
    /// (`u32::MAX`).
    fn is_about_eyes(&self, region: u32) -> bool {
        self.choices.region_of_part(Choices::EYES).unwrap_or(u32::MAX) == region
    }

    /// Makes something be as it was.
    pub fn go_back(&mut self, before: &Before) {
        match before {
            Before::Nothing => {}
            Before::Build(weight) => self.set_weight(*weight),
            Before::Sculpting(region, bones, shapes) => {
                // There is one size for all axes.
                self.set_bones(*region, BoneShape { scale: [bones.scale[0], 0.0, 0.0], ..*bones });
                if are_same(&self.looks.face_shapes, shapes) {
                    self.old |= Old::BONES;
                } else {
                    self.looks.face_shapes.clone_from(shapes);
                    self.old |= Old::EVERYTHING;
                }
            }
            Before::HairColor(place) => self.set_hair_color(place.unwrap_or(NOWHERE)),
            Before::Part(kind, place) => self.set_part(*kind, place.unwrap_or(NOWHERE)),
            Before::Details(before) => {
                self.looks.tints.clear();
                for tint in before {
                    let (strength, color) = (tints::strength(tint), tints::color(tint));
                    self.choices.set_tint(&mut self.looks.tints, tint.id, strength, color);
                }
                self.old |= Old::TEXTURES;
            }
            Before::Skin(place) => self.set_skin(place.unwrap_or(NOWHERE)),
            Before::Shapes(shapes) => {
                self.looks.face_shapes.clone_from(shapes);
                self.old |= Old::EVERYTHING;
            }
        }
    }
}

/// Whether both have the same amounts, in any order.
fn are_same(some: &[(u32, f32)], others: &[(u32, f32)]) -> bool {
    some.len() == others.len() && some.iter().all(|shape| others.contains(shape))
}
