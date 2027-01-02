//! What the ground looks like and what grows there.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    finish::OBJECTS,
    material::TextureSet,
    model::{Model, SwappedModel},
    physics::MaterialType,
    record::Field,
    sound::Sound,
};

/// What the ground is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundTexture {
    /// Its pictures.
    pub textures: Option<Link<TextureSet>>,
    /// Its material.
    pub material: Option<Link<MaterialType>>,
    /// How much it slows things down.
    pub friction: u8,
    /// How much things jump off.
    pub restitution: u8,
    /// How sharp its reflections are.
    pub specular_exponent: u8,
    /// What grows there.
    pub grasses: Vec<Link<Grass>>,
}

impl Default for GroundTexture {
    fn default() -> Self {
        Self {
            textures: None,
            material: None,
            friction: 30,
            restitution: 30,
            specular_exponent: 30,
            grasses: Vec::new(),
        }
    }
}

impl FormType for GroundTexture {
    const TAG: Tag = Tag(*b"LTEX");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"TNAM" => self.textures = field.link(),
            b"MNAM" => self.material = field.link(),
            b"HNAM" => {
                field.set(&mut self.friction);
                field.set(&mut self.restitution);
            }
            b"SNAM" => field.set(&mut self.specular_exponent),
            b"GNAM" => self.grasses.extend(field.link()),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.grasses.retain(|&grass| forms.has(grass));
    }
}

/// A plant that is on the ground many times.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grass {
    /// What it looks like.
    pub model: Model,
    /// How many plants there are.
    pub density: u8,
    /// The least and the greatest slope of the ground, in degrees.
    pub slopes: [u8; 2],
    /// A distance from the water.
    pub water_distance: u16,
    /// How `water_distance` is meant: 0 for above the water and at least this far away, 1 for above and at most, 2 for
    /// below and at least, 3 for below and at most, 4 for both sides and at least, 5 for both sides and at most, 6 for
    /// both sides and above at most, 7 for both sides and below at most.
    pub water: u32,
    /// How far plants are from where they would be in even rows.
    pub position_range: f32,
    /// How much the heights of plants differ.
    pub height_range: f32,
    /// How much the colors of plants differ.
    pub color_range: f32,
    /// How long the wind takes to move them once.
    pub wave_period: f32,
    /// Bits for the light and the direction of the plants.
    pub flags: u8,
}

impl FormType for Grass {
    const TAG: Tag = Tag(*b"GRAS");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 != *b"DATA" {
            return self.model.read(field);
        }
        field.set(&mut self.density);
        field.set_all(&mut self.slopes);
        field.bytes(1);
        field.set(&mut self.water_distance);
        field.bytes(2);
        field.set(&mut self.water);
        let ranges = [&mut self.position_range, &mut self.height_range, &mut self.color_range, &mut self.wave_period];
        for range in ranges {
            field.set(range);
        }
        field.set(&mut self.flags);
        field.skip();
    }
}

/// A tree that the wind moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// What is heard when somebody takes something.
    pub harvest_sound: Option<Link<Sound>>,
    /// What one gets.
    pub product: Option<Link<Any>>,
    /// How likely one gets it in each season, in percent.
    pub chances: [u8; 4],
    /// How the wind moves it.
    pub movement: TreeMovement,
}

/// How the wind moves a [`Tree`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the original has only these names")]
pub struct TreeMovement {
    pub trunk_flexibility: f32,
    pub branch_flexibility: f32,
    pub trunk_amplitude: f32,
    pub front_amplitude: f32,
    pub back_amplitude: f32,
    pub side_amplitude: f32,
    pub front_frequency: f32,
    pub back_frequency: f32,
    pub side_frequency: f32,
    pub leaf_flexibility: f32,
    pub leaf_amplitude: f32,
    pub leaf_frequency: f32,
}

impl TreeMovement {
    /// The numbers in the order of the files.
    pub fn numbers(&self) -> [f32; 12] {
        let mut copy = *self;
        copy.places().map(|number| *number)
    }

    fn places(&mut self) -> [&mut f32; 12] {
        [
            &mut self.trunk_flexibility,
            &mut self.branch_flexibility,
            &mut self.trunk_amplitude,
            &mut self.front_amplitude,
            &mut self.back_amplitude,
            &mut self.side_amplitude,
            &mut self.front_frequency,
            &mut self.back_frequency,
            &mut self.side_frequency,
            &mut self.leaf_flexibility,
            &mut self.leaf_amplitude,
            &mut self.leaf_frequency,
        ]
    }
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            title: None,
            model: SwappedModel::default(),
            harvest_sound: None,
            product: None,
            chances: [0; 4],
            movement: TreeMovement {
                trunk_flexibility: 1.0,
                branch_flexibility: 1.0,
                trunk_amplitude: 0.03,
                front_amplitude: 0.6,
                back_amplitude: 0.2,
                side_amplitude: 0.4,
                front_frequency: 0.075,
                back_frequency: 0.025,
                side_frequency: 0.035,
                leaf_flexibility: 1.0,
                leaf_amplitude: 1.0,
                leaf_frequency: 1.0,
            },
        }
    }
}

impl FormType for Tree {
    const TAG: Tag = Tag(*b"TREE");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"SNAM" => self.harvest_sound = field.link(),
            b"PFIG" => self.product = field.link(),
            b"PFPC" => field.set(&mut self.chances),
            b"CNAM" if field.left() == 48 => {
                self.movement.places().into_iter().for_each(|number| field.set(number));
            }
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.harvest_sound);
        forms.only(&mut self.product, &OBJECTS);
    }
}
