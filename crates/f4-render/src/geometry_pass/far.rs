//! What stays ready to be drawn for longer than a frame, and what all distant land shares.

use std::collections::HashMap;

use f4_core::maths::Sphere;
use f4_formats::shader::Shader;
use wgpu::{Buffer, Device, Queue};

use super::{GeometryPass, Object, Technique, draw::Stage};
use crate::{
    View,
    camera::sees,
    distant::Surroundings,
    mesh::{Drawing, Mesh},
    resources::{bytes, changing},
};

/// An object that has its mesh itself. It can be kept while others come and go.
pub struct Kept {
    depth: Option<Drawing>,
    drawing: Drawing,
    mesh: Mesh,
    stage: Stage,
    bound: Sphere,
}

impl Kept {
    /// What can be drawn.
    pub fn object(&self) -> Object<'_> {
        let Self { depth, drawing, mesh, stage, bound } = self;
        let (depth, drawing) = (depth.clone(), drawing.clone());
        Object { depth, drawing, mesh, patches: Vec::new(), copies: 1, stage: *stage, bound: *bound }
    }

    /// The same, if a camera sees it.
    pub fn seen_from(&self, view: &View) -> Option<Object<'_>> {
        sees(&view.planes(), self.bound).then(|| self.object())
    }
}

impl From<Object<'_>> for Kept {
    fn from(object: Object<'_>) -> Self {
        let Object { depth, drawing, mesh, stage, bound, .. } = object;
        Self { depth, drawing, mesh: mesh.clone(), stage, bound }
    }
}

/// The constants that are the same for all distant land, for each kind of it that there is.
#[derive(Default)]
pub(super) struct FarLand<'a> {
    surroundings: Surroundings,
    buffers: HashMap<Technique, ([&'a Shader<'a>; 2], [Buffer; 2])>,
}

impl<'a> FarLand<'a> {
    /// The buffers for corners and for pixels of land with a technique.
    pub fn buffers(&mut self, device: &Device, technique: Technique, shaders: [&'a Shader<'a>; 2]) -> [Buffer; 2] {
        let new = || (shaders, constants(&self.surroundings, shaders).map(|numbers| changing(device, &numbers)));
        self.buffers.entry(technique).or_insert_with(new).1.clone()
    }

    fn set(&mut self, queue: &Queue, surroundings: &Surroundings) {
        self.surroundings = *surroundings;
        for (shaders, buffers) in self.buffers.values() {
            for (numbers, buffer) in constants(surroundings, *shaders).iter().zip(buffers) {
                queue.write_buffer(buffer, 0, &bytes(numbers));
            }
        }
    }
}

/// The constants for corners and for pixels. A buffer cannot be empty.
fn constants(surroundings: &Surroundings, [vertex, pixel]: [&Shader<'_>; 2]) -> [Vec<f32>; 2] {
    const LEAST: usize = 4;
    [surroundings.of_corners(vertex), surroundings.of_pixels(pixel)].map(|mut numbers| {
        numbers.resize(numbers.len().max(LEAST), 0.0);
        numbers
    })
}

impl GeometryPass<'_> {
    /// Sets where the camera and the loaded cells are, for all distant land that is ready and for what will be. It counts
    /// for everything that is submitted after this.
    pub fn set_surroundings(&mut self, queue: &Queue, surroundings: &Surroundings) {
        self.far.set(queue, surroundings);
    }
}
