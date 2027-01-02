//! What shaders get: numbers, textures and how to read these.

mod pages;
mod places;

use std::cell::Cell;

use f4_formats::{material::Tiling, shader::Shader};
use glam::{Mat4, Vec4};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, Buffer, BufferDescriptor, BufferUsages,
    CommandEncoder, Device, Queue, Sampler, Texture, TextureAspect, TextureView,
    util::{BufferInitDescriptor, DeviceExt},
};

use pages::Pages;
pub use pages::{Given, Group, Held, Stretch};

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

/// What does not change during a frame, on the graphics card. All passes have a clone, and with it they share the places
/// for what does change.
#[derive(Clone, Debug)]
pub struct FrameBuffer {
    /// What the game's shaders know.
    buffer: Buffer,
    /// What gives the depths of corners, see [`depths::from_place`].
    from_place: Buffer,
    pages: Pages,
}

impl FrameBuffer {
    /// A buffer without a frame yet.
    pub fn new(device: &Device) -> Self {
        Self::with(device, Pages::default())
    }

    fn with(device: &Device, pages: Pages) -> Self {
        Self { buffer: Self::buffer(device), from_place: changing(device, &depths::TURNED.to_array()), pages }
    }

    fn buffer(device: &Device) -> Buffer {
        new_buffer(
            device,
            &BufferDescriptor {
                label: None,
                size: (Frame::SIZE * size_of::<Vec4>()) as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        )
    }

    /// A buffer for another frame that goes with the same pictures, such as what a lamp sees.
    pub(crate) fn beside(&self, device: &Device) -> Self {
        Self::with(device, self.pages.clone())
    }

    /// Sets the frame for everything that is submitted after this, and begins a picture.
    ///
    /// Commands for the picture before have to be submitted by now: what only these needed is used again.
    pub fn set(&self, queue: &Queue, frame: &Frame) {
        self.pages.write_with(queue);
        self.pages.begin_picture();
        queue.write_buffer(&self.buffer, 0, &frame_bytes(frame));
        queue.write_buffer(&self.from_place, 0, &bytes(&depths::from_place(&frame.view).to_array()));
    }

    /// Lets all constants of a picture be written at once, when the result is dropped. That has to be before its commands
    /// are submitted. Without this, each is written when a pass first uses it, which costs more.
    pub fn hold(&self) -> Held {
        self.pages.hold()
    }

    /// Writes what is held so far, for commands that are submitted in the middle of a picture.
    pub fn write(&self) {
        self.pages.write();
    }

    /// Lets what is prepared before the first picture use the places of all pictures too.
    pub(crate) fn write_with(&self, queue: &Queue) {
        self.pages.write_with(queue);
    }

    /// Sets the frame for the commands that come after this.
    pub(crate) fn set_later(&self, device: &Device, commands: &mut CommandEncoder, frame: &Frame) {
        let from_place = bytes(&depths::from_place(&frame.view).to_array());
        for (contents, to) in [(frame_bytes(frame), &self.buffer), (from_place, &self.from_place)] {
            let new = self.pages.stretch(device, &contents);
            let from = new.slice();
            commands.copy_buffer_to_buffer(from.buffer(), from.offset(), to, 0, contents.len() as u64);
        }
    }

    /// Puts bytes on the graphics card, until the result is dropped.
    pub(crate) fn stretch(&self, device: &Device, bytes: &[u8]) -> Stretch {
        self.pages.stretch(device, bytes)
    }

    /// Gives a shader what it needs, with the numbers of its bindings. What was made before from the same things but for
    /// the bytes is used again.
    pub(crate) fn group(&self, device: &Device, layout: &BindGroupLayout, given: &[(u32, Given<'_>)]) -> Group {
        self.pages.group(device, layout, given)
    }

    /// A view of a texture, which is the same one in the next picture.
    pub(crate) fn view(&self, texture: &Texture) -> TextureView {
        self.pages.view(texture, TextureAspect::All)
    }

    /// The same for the depth of what is drawn.
    pub(crate) fn depth_view(&self, depth: &Texture) -> TextureView {
        self.pages.view(depth, TextureAspect::DepthOnly)
    }

    /// Reads textures as a material wants it.
    pub(crate) fn sampler(&self, device: &Device, tiling: Tiling) -> Sampler {
        self.pages.sampler(device, tiling)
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
    pub fn bind(&self, device: &Device, layout: &BindGroupLayout, translation: &Translation) -> Result<Group> {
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
    ) -> Result<Group> {
        /// The game keeps here what does not change during a frame.
        const FRAME: u32 = 12;
        let missing = |what: &str, slot| Error::Unsupported(format!("a surface without {what} {slot}"));
        let given = translation.bindings.iter().map(|binding| {
            let slot = binding.slot;
            let given = match binding.kind {
                BindingKind::Constants(_) if slot == FRAME => Given::Buffer(&self.frame.buffer),
                BindingKind::Constants(_) if slot == FROM_PLACE => Given::Buffer(&self.frame.from_place),
                BindingKind::Constants(size) => match shared.iter().find(|(place, _)| *place == slot) {
                    Some((_, buffer)) => Given::Buffer(buffer),
                    None => {
                        let numbers = self.constants.iter().find(|(place, _)| *place == slot);
                        let (_, numbers) = numbers
                            .filter(|(_, numbers)| !numbers.is_empty())
                            .ok_or_else(|| missing("constants", slot))?;
                        let mut contents = bytes(numbers);
                        contents.resize(contents.len().max(size as usize * size_of::<Vec4>()), 0);
                        Given::Bytes(contents)
                    }
                },
                BindingKind::Texture { .. } => {
                    let texture = self.textures.iter().find(|(place, _)| *place == slot);
                    Given::Texture(texture.ok_or_else(|| missing("texture", slot))?.1)
                }
                BindingKind::Sampler { .. } => Given::Sampler((self.sampler)(slot)),
                _ => return Err(missing("buffer", slot)),
            };
            Ok((binding.number, given))
        });
        Ok(self.frame.group(device, layout, &given.collect::<Result<Vec<_>>>()?))
    }
}

/// What the graphics card was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// Buffers. Each takes the longer to make and to drop, the more there are.
    pub buffers: u64,
    /// Groups of what shaders get.
    pub groups: u64,
}

thread_local! {
    static MADE: Cell<Made> = const { Cell::new(Made { buffers: 0, groups: 0 }) };
}

impl Made {
    /// All that this crate has made on this thread so far, but for a few that only computing shaders need.
    pub fn so_far() -> Self {
        MADE.get()
    }

    /// What was made since then.
    #[must_use]
    pub fn since(self, before: Self) -> Self {
        Self { buffers: self.buffers - before.buffers, groups: self.groups - before.groups }
    }
}

fn count_buffer() {
    MADE.update(|made| Made { buffers: made.buffers + 1, ..made });
}

/// Makes a group, and counts it.
fn new_group(device: &Device, layout: &BindGroupLayout, entries: &[BindGroupEntry<'_>]) -> BindGroup {
    MADE.update(|made| Made { groups: made.groups + 1, ..made });
    device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries })
}

/// Makes a buffer, and counts it.
pub fn new_buffer(device: &Device, descriptor: &BufferDescriptor<'_>) -> Buffer {
    count_buffer();
    device.create_buffer(descriptor)
}

/// Makes a buffer with these contents, and counts it.
pub fn buffer(device: &Device, contents: &[u8], usage: BufferUsages) -> Buffer {
    count_buffer();
    device.create_buffer_init(&BufferInitDescriptor { label: None, contents, usage })
}

/// A buffer for constants that change.
pub fn changing(device: &Device, numbers: &[f32]) -> Buffer {
    buffer(device, &bytes(numbers), BufferUsages::UNIFORM | BufferUsages::COPY_DST)
}

pub fn bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_ne_bytes()).collect()
}
