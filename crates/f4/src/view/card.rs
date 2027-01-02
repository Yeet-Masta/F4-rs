//! The graphics card, and the pictures that come back from it.

use std::{
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Poll, Waker},
};

use anyhow::{Context, Result};
use f4_render::new_buffer;
use wgpu::*;

/// What runs the game's shaders.
pub struct Card {
    pub instance: Instance,
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
}

impl Card {
    /// Uses the first graphics card, or the processor if there is none.
    pub fn new(instance: InstanceDescriptor) -> Result<Self> {
        let instance = Instance::new(instance);
        let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
        let is_card = |adapter: &&Adapter| adapter.get_info().device_type != DeviceType::Cpu;
        let adapter =
            adapters.iter().find(is_card).or(adapters.first()).context("there is no graphics card with Vulkan")?;
        let (device, queue) = wait(adapter.request_device(&DeviceDescriptor {
            required_features: f4_render::NEEDED,
            required_limits: adapter.limits(),
            ..DeviceDescriptor::default()
        }))?;
        Ok(Self { adapter: adapter.clone(), instance, device, queue })
    }
}

/// A finished picture.
pub struct Picture {
    /// Its width and height.
    pub size: [u32; 2],
    /// Its pixels from the top left in rows, with red, green and blue as screens show them.
    pub pixels: Vec<[u8; 3]>,
}

/// An image on its way back from the graphics card.
pub struct Copied {
    buffer: Buffer,
    size: [u32; 2],
    /// How many bytes a row has.
    row: u32,
    /// Becomes true when it is there. Nobody has asked for it yet without this.
    has_arrived: Option<Arc<AtomicBool>>,
}

impl Copied {
    /// Lets commands copy an image that they have made.
    pub fn new(device: &Device, commands: &mut CommandEncoder, image: &Texture) -> Self {
        let size = [image.width(), image.height()];
        let row = (size[0] * Picture::PIXEL).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let descriptor = BufferDescriptor {
            label: None,
            size: u64::from(row * size[1]),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        };
        let new = Self { buffer: new_buffer(device, &descriptor), size, row, has_arrived: None };
        new.copy(commands, image);
        new
    }

    /// Does the same with the room of an image that was taken already.
    pub fn again(self, device: &Device, commands: &mut CommandEncoder, image: &Texture) -> Self {
        if self.size != [image.width(), image.height()] {
            return Self::new(device, commands, image);
        }
        self.buffer.unmap();
        self.copy(commands, image);
        Self { has_arrived: None, ..self }
    }

    fn copy(&self, commands: &mut CommandEncoder, image: &Texture) {
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.row), rows_per_image: None };
        let to = TexelCopyBufferInfo { buffer: &self.buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), to, image.size());
    }

    /// The picture, if it is there already. The commands have to be on the graphics card by now.
    pub fn take(&mut self, device: &Device) -> Result<Option<Picture>> {
        let has_arrived = self.ask();
        device.poll(PollType::Poll)?;
        has_arrived.load(Ordering::Acquire).then(|| self.read()).transpose()
    }

    /// Waits for the picture. The commands have to be on the graphics card by now.
    pub fn wait(mut self, device: &Device) -> Result<Picture> {
        self.ask();
        device.poll(PollType::wait_indefinitely())?;
        self.read()
    }

    fn ask(&mut self) -> Arc<AtomicBool> {
        let has_arrived = self.has_arrived.get_or_insert_with(|| {
            let here = Arc::new(AtomicBool::new(false));
            let arrived = Arc::clone(&here);
            // Whether it worked shows when it is read.
            self.buffer.slice(..).map_async(MapMode::Read, move |_| arrived.store(true, Ordering::Release));
            here
        });
        Arc::clone(has_arrived)
    }

    fn read(&self) -> Result<Picture> {
        let data = self.buffer.slice(..).get_mapped_range()?;
        let [width, _] = self.size;
        let rows = data.chunks_exact(self.row as usize).map(|pixels| &pixels[..(width * Picture::PIXEL) as usize]);
        let pixels = rows.flat_map(|row| row.as_chunks().0.iter().map(|&[red, green, blue, _]| [red, green, blue]));
        Ok(Picture { size: self.size, pixels: pixels.collect() })
    }
}

impl Picture {
    /// How many bytes a pixel has on the graphics card.
    const PIXEL: u32 = 4;

    /// Runs commands and gets an image that they have made.
    pub fn read(device: &Device, queue: &Queue, mut commands: CommandEncoder, image: &Texture) -> Result<Self> {
        let copied = Copied::new(device, &mut commands, image);
        queue.submit([commands.finish()]);
        copied.wait(device)
    }

    /// The contents of a `.bmp` file with 24 bits for each pixel.
    pub fn bitmap(&self) -> Vec<u8> {
        const HEAD: u32 = 54;
        const INFO: u32 = 40;
        const PLANES_AND_BITS: u32 = 24 << 16 | 1;
        let [width, height] = self.size;
        let row = (width * 3).next_multiple_of(4);
        let numbers = [HEAD + row * height, 0, HEAD, INFO, width, height, PLANES_AND_BITS, 0, row * height, 0, 0, 0, 0];
        let mut file = b"BM".to_vec();
        file.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        // The lowest row comes first.
        for pixels in self.pixels.chunks_exact(width as usize).rev() {
            let start = file.len();
            file.extend(pixels.iter().flat_map(|&[red, green, blue]| [blue, green, red]));
            file.resize(start + row as usize, 0);
        }
        file
    }
}

fn wait<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(result) = work.as_mut().poll(&mut std::task::Context::from_waker(Waker::noop())) {
            return result;
        }
        std::thread::yield_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmaps_have_their_rows_from_below() {
        let mut picture = Picture { size: [5, 3], pixels: vec![[0; 3]; 15] };
        picture.pixels[0] = [1, 2, 3];
        let file = picture.bitmap();
        // Rows have a multiple of 4 bytes.
        assert_eq!(file.len(), 54 + 16 * 3);
        assert_eq!(file[2..6], (file.len() as u32).to_le_bytes());
        assert_eq!(file[file.len() - 16..][..4], [3, 2, 1, 0]);
    }
}
