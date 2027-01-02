//! Writes materials as the original does for its tools, and gives shapes what a material says about seeing through them.

use encoding_rs::WINDOWS_1252;
use f4_core::name::Name;
use glam::{Vec2, Vec3};

use super::{Blend, Common, DEFAULT_ROOT, Effect, Falloff, Surface, Texture, Tiling, VERSION};
use crate::nif::{Link, material::Alpha, object::Object};

/// Something in a material file.
pub(super) trait Stored {
    /// Adds it to a binary file.
    fn store(&self, file: &mut Vec<u8>);
}

impl Surface {
    /// The material as a binary file.
    pub fn write(&self) -> Vec<u8> {
        let mut file = start(b"BGSM");
        self.common.to_binary(&mut file);
        let mut parts = self.parts.clone();
        // What a material has without naming one is not written.
        if parts.root_material == Name::new(DEFAULT_ROOT) {
            parts.root_material = Name::new("");
        }
        parts.to_binary(&mut file);
        file
    }

    /// How one can see through a shape with this material. Nothing if one cannot, or if it bends what is behind it.
    pub fn alpha_property(&self) -> Option<Alpha> {
        /// Editors take the threshold from here.
        const FOR_EDITORS: u16 = 1 << 15;
        let for_editors = if self.parts.editor_alpha_threshold { FOR_EDITORS } else { 0 };
        let alpha = self.common.alpha_property()?;
        Some(Alpha { flags: alpha.flags | for_editors, ..alpha })
    }
}

impl Effect {
    /// The material as a binary file.
    pub fn write(&self) -> Vec<u8> {
        let mut file = start(b"BGEM");
        self.common.to_binary(&mut file);
        self.parts.to_binary(&mut file);
        file
    }

    /// As [`Surface::alpha_property`].
    pub fn alpha_property(&self) -> Option<Alpha> {
        self.common.alpha_property()
    }
}

fn start(signature: &[u8; 4]) -> Vec<u8> {
    [*signature, VERSION.to_le_bytes()].concat()
}

impl Common {
    fn alpha_property(&self) -> Option<Alpha> {
        const BLENDS: u16 = 1;
        const FIRST_OF_SOURCE: u32 = 1;
        const FIRST_OF_DESTINATION: u32 = 5;
        const TESTS: u16 = 1 << 9;
        /// Only what has more alpha than the threshold is drawn.
        const GREATER: u16 = 4 << 10;
        if self.refraction || self.blend.is_none() && !self.alpha_test {
            return None;
        }
        let Blend { source, destination } = self.blend.unwrap_or(Blend::STANDARD);
        let blends = if self.blend.is_some() { BLENDS } else { 0 };
        let tests = if self.alpha_test { TESTS } else { 0 };
        let factors = (source as u16) << FIRST_OF_SOURCE | (destination as u16) << FIRST_OF_DESTINATION;
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
        Some(Alpha { object, flags: blends | tests | factors | GREATER, threshold: self.alpha_threshold })
    }
}

impl Blend {
    /// The mode of a new material: by alpha.
    pub const STANDARD: Self = Self { source: 6, destination: 7 };
}

impl Stored for bool {
    fn store(&self, file: &mut Vec<u8>) {
        file.push(u8::from(*self));
    }
}

impl Stored for u8 {
    fn store(&self, file: &mut Vec<u8>) {
        file.push(*self);
    }
}

impl Stored for f32 {
    fn store(&self, file: &mut Vec<u8>) {
        file.extend(self.to_le_bytes());
    }
}

impl Stored for Vec2 {
    fn store(&self, file: &mut Vec<u8>) {
        self.to_array().iter().for_each(|number| number.store(file));
    }
}

impl Stored for Vec3 {
    fn store(&self, file: &mut Vec<u8>) {
        self.to_array().iter().for_each(|number| number.store(file));
    }
}

impl Stored for Option<Vec3> {
    fn store(&self, file: &mut Vec<u8>) {
        self.is_some().store(file);
        self.iter().for_each(|color| color.store(file));
    }
}

impl Stored for Tiling {
    fn store(&self, file: &mut Vec<u8>) {
        let mode = u32::from(self.u) << 1 | u32::from(self.v);
        file.extend(mode.to_le_bytes());
    }
}

impl Stored for Option<Blend> {
    fn store(&self, file: &mut Vec<u8>) {
        self.is_some().store(file);
        let Blend { source, destination } = self.unwrap_or(Blend::STANDARD);
        file.extend([source, destination].iter().flat_map(|factor| factor.to_le_bytes()));
    }
}

impl Stored for Falloff {
    fn store(&self, file: &mut Vec<u8>) {
        [self.start, self.stop, self.start_alpha, self.stop_alpha].iter().for_each(|number| number.store(file));
    }
}

impl Stored for Name {
    fn store(&self, file: &mut Vec<u8>) {
        store_text(self, file);
    }
}

impl Stored for Texture {
    fn store(&self, file: &mut Vec<u8>) {
        store_text(&self.0, file);
    }
}

/// Texts have their length with the 0 at their end.
fn store_text(text: &str, file: &mut Vec<u8>) {
    let (text, ..) = WINDOWS_1252.encode(text);
    file.extend((text.len() as u32 + 1).to_le_bytes());
    file.extend(&*text);
    file.push(0);
}
