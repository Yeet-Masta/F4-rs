//! The graphics card, and the pictures that come back from it.

use std::{
    pin::pin,
    task::{Poll, Waker},
};

use anyhow::{Context, Result};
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

impl Picture {
    /// Runs commands and gets an image that they have made.
    pub fn read(device: &Device, queue: &Queue, mut commands: CommandEncoder, image: &Texture) -> Result<Self> {
        const PIXEL: u32 = 4;
        let row = (image.width() * PIXEL).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(row * image.height()),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        let to = TexelCopyBufferInfo { buffer: &buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), to, image.size());
        queue.submit([commands.finish()]);
        buffer.slice(..).map_async(MapMode::Read, |_| {});
        device.poll(PollType::wait_indefinitely())?;
        let data = buffer.slice(..).get_mapped_range()?;
        let rows = data.chunks_exact(row as usize).map(|pixels| &pixels[..(image.width() * PIXEL) as usize]);
        let pixels = rows.flat_map(|row| row.as_chunks().0.iter().map(|&[red, green, blue, _]| [red, green, blue]));
        Ok(Self { size: [image.width(), image.height()], pixels: pixels.collect() })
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
