//! What a face looks like while it says a sound.

use f4_formats::face::Emotion;

use crate::faces::{EXPRESSIONS, Expressions};

/// What the face of a man or a woman looks like for each sound of speech, and for each gesture with lids and brows.
///
/// Files with computed movement only say how strong each of these is.
#[derive(Clone, Debug, PartialEq)]
pub struct Pronunciation {
    sounds: [Expressions; Self::SOUNDS],
    gestures: [Expressions; GESTURES.len()],
}

/// The sounds of speech, in the order of the files. The names are those of ARPAbet, an alphabet for American English.
/// The last three are silence, a short silence and the flap in `butter`.
const SOUNDS: [&str; Pronunciation::SOUNDS] = [
    "IY", "IH", "EH", "EY", "AE", "AA", "AW", "AY", "AH", "AO", "OY", "OW", "UH", "UW", "ER", "AX", "S", "SH", "Z",
    "ZH", "F", "TH", "V", "DH", "M", "N", "NG", "L", "R", "W", "Y", "HH", "B", "D", "JH", "G", "P", "T", "K", "CH",
    "SIL", "SHORTSIL", "FLAP",
];

/// The gestures that move the face. Files have nine more, for looking, squinting and turning the head. The original
/// never uses those.
const GESTURES: [&str; 8] = [
    "BlinkLeft",
    "BlinkRight",
    "BrowDownLeft",
    "BrowDownRight",
    "BrowInLeft",
    "BrowInRight",
    "BrowUpLeft",
    "BrowUpRight",
];

impl Pronunciation {
    /// How many sounds of speech there are.
    pub const SOUNDS: usize = 43;

    /// Takes the sounds and gestures out of what [`read_emotions`](f4_formats::face::read_emotions) has read, where they
    /// stand between the emotions. Names of those for women begin with `Female`.
    ///
    /// The face does not move for those that are not there.
    pub fn new(emotions: &[Emotion], is_female: bool) -> Self {
        let prefix = if is_female { "Female" } else { "" };
        let look = |name: &str| {
            // The last one counts if there are several, and case matters, both unlike for emotions.
            let named = emotions.iter().rfind(|emotion| emotion.name.strip_prefix(prefix) == Some(name));
            named.map_or([0.0; EXPRESSIONS], |emotion| emotion.expressions.map(|strength| strength.clamp(0.0, 1.0)))
        };
        Self { sounds: SOUNDS.map(look), gestures: GESTURES.map(look) }
    }

    /// Adds the look of sounds of these strengths to a face.
    pub(super) fn add_sounds(&self, strengths: impl Iterator<Item = f32>, shape: &mut Expressions) {
        add(&self.sounds, strengths, shape);
    }

    /// Adds the look of gestures of these strengths to a face.
    pub(super) fn add_gestures(&self, strengths: impl Iterator<Item = f32>, shape: &mut Expressions) {
        add(&self.gestures, strengths, shape);
    }
}

fn add(looks: &[Expressions], strengths: impl Iterator<Item = f32>, shape: &mut Expressions) {
    for (look, strength) in looks.iter().zip(strengths).filter(|&(_, strength)| strength > 0.0) {
        for (shown, part) in shape.iter_mut().zip(look) {
            *shown += strength * part;
        }
    }
}
