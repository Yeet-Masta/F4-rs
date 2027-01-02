//! What happens where something hits a surface.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    explosion::Explosion,
    explosion::Hazard,
    material::{Decal, TextureSet},
    model::Model,
    physics::MaterialType,
    record::Field,
    sound::SoundLevel,
};

/// What happens where something hits one kind of surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Impact {
    /// The effect that is shown.
    pub model: Model,
    /// How long the effect is shown, in seconds.
    pub duration: f32,
    /// Where the effect points to.
    pub direction: ImpactDirection,
    /// The greatest angle between the surfaces that a decal is on.
    pub angle: f32,
    /// How far around the place that was hit there can be a decal.
    pub radius: f32,
    /// How far others hear it.
    pub sound_level: SoundLevel,
    /// Whether the texture sets have their own values for the decal, and those here do not count.
    pub uses_decal_of_textures: bool,
    /// What becomes of the thing that hits, as a number. 0 leaves it as it is.
    pub result: u8,
    /// The textures of the decal.
    pub textures: Option<Link<TextureSet>>,
    /// Other textures for the decal.
    pub other_textures: Option<Link<TextureSet>>,
    /// The sounds.
    pub sounds: [Option<Link<Any>>; 2],
    /// What it leaves behind.
    pub hazard: Option<Link<Hazard>>,
    /// What NAM3 links to. None of the game's own forms have it.
    pub explosion: Option<Link<Any>>,
    /// How the decal looks.
    pub decal: Decal,
    /// How far away the camera can be for particles of steps to be shown.
    pub step_distance: f32,
}

/// Where the effect of an impact points to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImpactDirection {
    /// Away from the surface.
    Surface,
    /// Back to where the thing came from.
    Path,
    /// Where the thing would go if it bounced.
    #[default]
    Reflection,
}

impl Default for Impact {
    fn default() -> Self {
        Self {
            model: Model::default(),
            duration: 0.25,
            direction: ImpactDirection::Reflection,
            angle: 15.0,
            radius: 16.0,
            sound_level: SoundLevel::Normal,
            uses_decal_of_textures: false,
            result: 0,
            textures: None,
            other_textures: None,
            sounds: [None; 2],
            hazard: None,
            explosion: None,
            decal: Decal::default(),
            step_distance: 0.0,
        }
    }
}

impl FormType for Impact {
    const TAG: Tag = Tag(*b"IPCT");

    /// The original does not put back how the decal looks.
    fn again(&self) -> Self {
        Self { decal: self.decal.clone(), ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            // Before version 10, the decal was here too.
            b"DATA" if field.version >= 10 => {
                self.duration = field.number().unwrap_or(0.0);
                self.direction = match field.number().unwrap_or(0) {
                    1u32 => ImpactDirection::Path,
                    2 => ImpactDirection::Reflection,
                    _ => ImpactDirection::Surface,
                };
                self.angle = field.number().unwrap_or(0.0);
                self.radius = field.number().unwrap_or(0.0);
                self.sound_level = SoundLevel::from(field.number::<u32>().unwrap_or(0));
                self.uses_decal_of_textures = field.number::<u8>().unwrap_or(0) & 1 != 0;
                self.result = field.number().unwrap_or(0);
                // The last two bytes have no use.
                field.skip();
            }
            b"DODT" => self.decal.read(field),
            b"FNAM" => field.set(&mut self.step_distance),
            b"DNAM" => self.textures = field.link(),
            b"ENAM" => self.other_textures = field.link(),
            b"SNAM" => self.sounds[0] = field.link(),
            b"NAM1" => self.sounds[1] = field.link(),
            b"NAM2" => self.hazard = field.link(),
            b"NAM3" => self.explosion = field.link(),
            b"MODL" | b"MODT" => self.model.read(field),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.sounds.iter_mut().for_each(|sound| forms.link_sound(sound));
        forms.only(&mut self.explosion, &[Explosion::TAG]);
        if self.uses_decal_of_textures {
            let textures = self.textures.and_then(|textures| forms.get(textures));
            self.decal = textures.and_then(|textures| textures.data.decal.clone()).unwrap_or_default();
        }
    }
}

/// What happens where something hits a surface, for each kind of surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImpactSet {
    /// The kinds of surfaces and what happens there. Of several for the same one, the last counts.
    pub impacts: Vec<(Link<MaterialType>, Link<Impact>)>,
}

impl ImpactSet {
    /// What happens for this kind of surface.
    pub fn impact(&self, material: Link<MaterialType>) -> Option<Link<Impact>> {
        self.impacts.iter().rfind(|(from, _)| *from == material).map(|&(_, impact)| impact)
    }
}

impl FormType for ImpactSet {
    const TAG: Tag = Tag(*b"IPDS");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"PNAM"
            && let (Some(material), Some(impact)) = (field.link(), field.link())
        {
            self.impacts.push((material, impact));
        }
    }

    fn link(&mut self, forms: &Forms) {
        for (material, impact) in std::mem::take(&mut self.impacts) {
            if forms.has(material) && forms.has(impact) {
                self.impacts.retain(|(other, _)| *other != material);
                self.impacts.push((material, impact));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Header;

    use super::*;
    use crate::{
        FormId,
        load_order::{Plugin, Slot},
        record::Origin,
    };

    #[test]
    fn the_last_impact_for_a_material_counts() {
        let plugin =
            Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
        let mut set = ImpactSet::default();
        for [material, impact] in [[0x801, 0x802], [0x803, 0x804], [0x801, 0x805], [0, 0x806], [0x807, 0]] {
            let data = [material, impact].map(u32::to_le_bytes);
            let origin = Origin { plugin: &plugin, texts: None };
            set.read(&mut Field::new(Tag(*b"PNAM"), data.as_flattened(), 131, origin));
        }
        let impact = |material| set.impact(Link::new(FormId(material))).map(|impact| impact.id.0);
        assert_eq!([0x801, 0x803, 0x807, 0].map(impact), [Some(0x805), Some(0x804), None, None]);
    }
}
