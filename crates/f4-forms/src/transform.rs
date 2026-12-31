//! How menus show an object.

use f4_formats::plugin::Tag;
use glam::Vec3;

use crate::{FormType, record::Field};

/// How menus show an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    /// Where it is.
    pub position: Vec3,
    /// How it is turned around each axis, in radians.
    pub rotation: Vec3,
    /// How much larger it is than its model.
    pub scale: f32,
    /// How far the player can zoom out and in.
    pub zoom: [f32; 2],
}

impl Default for Transform {
    fn default() -> Self {
        Self { position: Vec3::ZERO, rotation: Vec3::ZERO, scale: 1.0, zoom: [-1.0, 1.0] }
    }
}

impl FormType for Transform {
    const TAG: Tag = Tag(*b"TRNS");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            self.position.as_mut().iter_mut().chain(self.rotation.as_mut()).for_each(|value| field.set(value));
            field.set(&mut self.scale);
            // Older versions end here.
            self.zoom.iter_mut().for_each(|value| field.set(value));
        }
    }
}
