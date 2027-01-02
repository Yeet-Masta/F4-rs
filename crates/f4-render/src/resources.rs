//! What shaders get: numbers, textures and how to read these.

use f4_formats::shader::Shader;
use glam::{Mat4, Vec4};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindingResource, Buffer, BufferDescriptor,
    BufferUsages, CommandEncoder, Device, Queue, Sampler, TextureView,
    util::{BufferInitDescriptor, DeviceExt},
};

use crate::{
    Frame,
    depths::{self, FROM_PLACE},
    frame::rows,
    shader::{BindingKind, Error, Result, Translation},
};

/// Which of a shader's buffers a constant is in.
pub mod group {
    pub const TECHNIQUE: u32 = 0;
    pub const MATERIAL: u32 = 1;
    pub const GEOMETRY: u32 = 2;
}

/// Constants for one shader. Each shader says itself where it has which, and leaves out what it does not use.
pub struct Constants<'a> {
    places: &'a [u8; 32],
    pub values: Vec<f32>,
}

impl<'a> Constants<'a> {
    pub fn new(shader: &'a Shader, group: u32) -> Self {
        Self { places: &shader.constants, values: vec![0.0; usize::from(shader.buffers[group as usize]) * 4] }
    }

    pub fn set(&mut self, constant: usize, values: &[f32]) {
        const UNUSED: u8 = 0xff;
        let place = self.places[constant];
        if place != UNUSED {
            let place = usize::from(place);
            self.values[place..place + values.len()].copy_from_slice(values);
        }
    }

    pub fn set_matrix(&mut self, constant: usize, matrix: Mat4) {
        self.set(constant, rows(matrix).map(|row| row.to_array()).as_flattened());
    }
}

/// What does not change during a frame, on the graphics card.
#[derive(Clone, Debug)]
pub struct FrameBuffer {
    /// What the game's shaders know.
    frame: Buffer,
    /// What gives the depths of corners, see [`depths::from_place`].
    from_place: Buffer,
}

impl FrameBuffer {
    /// A buffer without a frame yet.
    pub fn new(device: &Device) -> Self {
        let frame = device.create_buffer(&BufferDescriptor {
            label: None,
            size: (Frame::SIZE * size_of::<Vec4>()) as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { frame, from_place: changing(device, &depths::TURNED.to_array()) }
    }

    /// Sets the frame for everything that is submitted after this.
    pub fn set(&self, queue: &Queue, frame: &Frame) {
        queue.write_buffer(&self.frame, 0, &frame_bytes(frame));
        queue.write_buffer(&self.from_place, 0, &bytes(&depths::from_place(&frame.view).to_array()));
    }

    /// Sets the frame for the commands that come after this.
    pub(crate) fn set_later(&self, device: &Device, commands: &mut CommandEncoder, frame: &Frame) {
        let from_place = bytes(&depths::from_place(&frame.view).to_array());
        for (contents, to) in [(frame_bytes(frame), &self.frame), (from_place, &self.from_place)] {
            let new = buffer(device, &contents, BufferUsages::COPY_SRC);
            commands.copy_buffer_to_buffer(&new, 0, to, 0, contents.len() as u64);
        }
    }
}

fn frame_bytes(frame: &Frame) -> Vec<u8> {
    bytes(frame.constants().iter().map(glam::Vec4::to_array).collect::<Vec<_>>().as_flattened())
}

/// All that there is for a shader.
pub struct Resources<'a> {
    pub frame: &'a FrameBuffer,
    /// Constants with the numbers of their buffers.
    pub constants: Vec<(u32, Vec<f32>)>,
    /// Textures with their places.
    pub textures: &'a [(u32, &'a TextureView)],
    /// How to read the texture in a place.
    pub sampler: &'a dyn Fn(u32) -> &'a Sampler,
}

impl Resources<'_> {
    /// Gives a shader what it needs of these.
    pub fn bind(&self, device: &Device, layout: &BindGroupLayout, translation: &Translation) -> Result<BindGroup> {
        self.bind_with(&[], device, layout, translation)
    }

    /// The same with constants that are on the graphics card already and may still change, with the numbers of their
    /// buffers.
    pub fn bind_with(
        &self,
        shared: &[(u32, &Buffer)],
        device: &Device,
        layout: &BindGroupLayout,
        translation: &Translation,
    ) -> Result<BindGroup> {
        /// The game keeps here what does not change during a frame.
        const FRAME: u32 = 12;
        let missing = |what: &str, slot| Error::Unsupported(format!("a surface without {what} {slot}"));
        let buffers = translation.bindings.iter().map(|binding| {
            let BindingKind::Constants(size) = binding.kind else { return None };
            let (_, numbers) = self.constants.iter().find(|(place, _)| *place == binding.slot)?;
            let mut contents = bytes(numbers);
            contents.resize(contents.len().max(size as usize * size_of::<Vec4>()), 0);
            (!numbers.is_empty()).then(|| buffer(device, &contents, BufferUsages::UNIFORM))
        });
        let buffers: Vec<_> = buffers.collect();
        let entries = translation.bindings.iter().zip(&buffers).map(|(binding, buffer)| {
            let slot = binding.slot;
            let resource = match binding.kind {
                BindingKind::Constants(_) if slot == FRAME => self.frame.frame.as_entire_binding(),
                BindingKind::Constants(_) if slot == FROM_PLACE => self.frame.from_place.as_entire_binding(),
                BindingKind::Constants(_)
                    if let Some((_, buffer)) = shared.iter().find(|(place, _)| *place == slot) =>
                {
                    buffer.as_entire_binding()
                }
                BindingKind::Constants(_) => {
                    buffer.as_ref().ok_or_else(|| missing("constants", slot))?.as_entire_binding()
                }
                BindingKind::Texture { .. } => {
                    let texture = self.textures.iter().find(|(place, _)| *place == slot);
                    BindingResource::TextureView(texture.ok_or_else(|| missing("texture", slot))?.1)
                }
                BindingKind::Sampler { .. } => BindingResource::Sampler((self.sampler)(slot)),
                _ => return Err(missing("buffer", slot)),
            };
            Ok(BindGroupEntry { binding: binding.number, resource })
        });
        let entries = entries.collect::<Result<Vec<_>>>()?;
        Ok(device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries }))
    }
}

pub fn buffer(device: &Device, contents: &[u8], usage: BufferUsages) -> Buffer {
    device.create_buffer_init(&BufferInitDescriptor { label: None, contents, usage })
}

/// A buffer for constants that change.
pub fn changing(device: &Device, numbers: &[f32]) -> Buffer {
    buffer(device, &bytes(numbers), BufferUsages::UNIFORM | BufferUsages::COPY_DST)
}

pub fn bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_ne_bytes()).collect()
}
