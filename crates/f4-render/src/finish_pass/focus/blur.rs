//! Blurs a whole picture, in an image with a quarter of its width and height.

use f4_formats::shader::ShaderGroup;
use wgpu::*;

use crate::{
    FrameBuffer,
    finish_pass::{Step, quarter, square, view},
    geometry_pass::new_target,
    shader::Result,
};

/// How many pixels on each side of a pixel count for it at the most. The game has a shader for each number up to this.
const MOST: usize = 7;

/// The number of pixels on each side that count for an amount of blur.
fn radius(amount: f32) -> usize {
    (amount.ceil() as usize).clamp(1, MOST)
}

/// How much each pixel in a row around one counts for it, for an amount of blur from 0 to 7. Between two whole numbers, it
/// is a mix of both.
pub fn shares(amount: f32) -> Vec<f32> {
    let most = radius(amount);
    let least = (most - 1).max(1);
    let of = |radius: usize, distance: f32| {
        let weight = |distance: f32| {
            let part = distance / radius as f32;
            if part.abs() > 1.0 { 0.0 } else { (-2.0 * part * part).exp() }
        };
        let sum: f32 = (0..=2 * radius).map(|index| weight(index as f32 - radius as f32)).sum();
        weight(distance) / sum
    };
    let part = (amount - (most as f32 - 1.0)).clamp(0.0, 1.0);
    let share = |distance| of(least, distance) * (1.0 - part) + of(most, distance) * part;
    (0..=2 * most).map(|index| share(index as f32 - most as f32)).collect()
}

/// The constants with their numbers for the shader that blurs an image of this size, first up and down, then to the
/// sides.
pub fn blur(size: [u32; 2], amount: f32) -> [Vec<(usize, [f32; 4])>; 2] {
    let [right, down] = size.map(|pixels| 1.0 / pixels as f32);
    let middle = radius(amount) as f32;
    [[0.0, down], [right, 0.0]].map(|[right, down]| {
        let shares = shares(amount).into_iter().enumerate().map(|(index, share)| {
            let distance = index as f32 - middle;
            (1 + index, [distance * right, distance * down, share, 0.0])
        });
        [(0, [right, down, 0.0, 0.0])].into_iter().chain(shares).collect()
    })
}

/// The constants for the shader that makes a quarter of the width and height from an image of this size.
pub fn smaller([width, height]: [u32; 2]) -> impl Iterator<Item = [f32; 4]> {
    let [width, height] = [width, height].map(|pixels| pixels as f32);
    // The first two are the part of the image that the game draws into, which is less than all when it is slow.
    let first = [[1.0, 1.0, 2.0 / width, 2.0 / height], [1.0 / width, 1.0 / height, 0.0, 0.0]];
    first.into_iter().chain(square(2))
}

/// The constants for the same shader when it makes an image of this size from the small one, and how much that hides of
/// what was there.
pub fn larger([width, height]: [u32; 2], amount: f32) -> impl Iterator<Item = [f32; 4]> {
    let first = [[1.0, 1.0, 0.0, 0.0], [1.0 / width as f32, 1.0 / height as f32, amount.min(1.0), 0.0]];
    first.into_iter().chain(square(2))
}

/// Blurs pictures.
pub struct BlurPass<'a> {
    device: Device,
    frame: FrameBuffer,
    shrink: Step<'a>,
    /// For 1 to 7 pixels to each side.
    blur: Vec<Step<'a>>,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
}

/// What small images consist of. By then, no light is brighter than what a screen shows.
const FORMAT: TextureFormat = TextureFormat::Rgb10a2Unorm;

impl<'a> BlurPass<'a> {
    /// Takes all groups of the game's shaders.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const SHRINK: usize = 46;
        const BLUR: usize = 58;
        let step = |group| Step::new(device, groups, group, FORMAT);
        let sampler = |filter| {
            device.create_sampler(&SamplerDescriptor {
                mag_filter: filter,
                min_filter: filter,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            device: device.clone(),
            frame: frame.clone(),
            shrink: step(SHRINK)?,
            blur: (BLUR..BLUR + MOST).map(step).collect::<Result<_>>()?,
            point: sampler(FilterMode::Nearest),
            smooth: sampler(FilterMode::Linear),
        })
    }

    /// A small image of a picture that is blurred so much. 7 is the most.
    pub fn draw(&self, commands: &mut CommandEncoder, picture: &Texture, amount: f32) -> Result<TextureView> {
        let size = [picture.width(), picture.height()];
        let small = quarter(size);
        let [shrunk, half_blurred, blurred] =
            [(); 3].map(|()| view(&new_target(&self.device, small[0], small[1], FORMAT)));
        let picture = view(picture);
        let run = |commands: &mut CommandEncoder, step: &Step<'_>, to, constants, source| {
            step.run((&self.device, &self.frame, commands), to, constants, &[source], &self.point)
        };
        let constants: Vec<_> = smaller(size).enumerate().collect();
        run(commands, &self.shrink, &shrunk, constants, (0, &picture, &self.smooth))?;
        let [up_and_down, to_the_sides] = blur(small, amount);
        let step = &self.blur[radius(amount) - 1];
        run(commands, step, &half_blurred, up_and_down, (0, &shrunk, &self.point))?;
        run(commands, step, &blurred, to_the_sides, (0, &half_blurred, &self.point))?;
        Ok(blurred)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shares_together_are_everything() {
        for amount in [0.1, 1.0, 1.5, 3.0, 6.75, 7.0, 20.0] {
            let shares = shares(amount);
            assert_eq!(shares.len(), 2 * radius(amount) + 1);
            assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-5, "{amount}: {shares:?}");
        }
        // The outer ones count by how much of the way there is.
        assert!(shares(2.001)[0] < 1e-3 && shares(3.0)[0] > 0.03);
    }
}
