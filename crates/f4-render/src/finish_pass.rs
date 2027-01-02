//! Finishes a picture: finds how bright it is, lets bright light spread, and makes the colors that a screen shows.

use std::iter::successors;

use f4_formats::shader::{Shader, ShaderGroup};
use wgpu::*;

use crate::{
    FrameBuffer,
    geometry_pass::new_target,
    light::LIGHT_FORMAT,
    resources::{Constants, Resources, group},
    screen_pass::{Area, ScreenPass, begin},
    shader::{Error, Result},
};

pub mod bend;
pub mod corners;
pub mod flares;
pub mod focus;
pub mod screens;
pub mod smooth;

/// What is done to the light in a picture before a screen shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// The greatest and the least factor for all light.
    pub exposure: [f32; 2],
    /// How bright the picture becomes on average, as far as the factor allows.
    pub average: f32,
    /// How much of the way to another brightness the eye gets in a 30th of a second, in percent.
    pub adapt_speed: f32,
    /// How dark the dark parts get. Above 1 it counts as 0.02.
    pub toe: f32,
    /// How bright light must be to spread.
    pub bloom_threshold: f32,
    /// How much of what is above that spreads.
    pub bloom_scale: f32,
    /// How strong colors are.
    pub saturation: f32,
    /// How bright all is.
    pub brightness: f32,
    /// How much light and dark differ.
    pub contrast: f32,
    /// How much of the tint there is, and its red, green and blue, all from 0 to 1.
    pub tint: [f32; 4],
}

/// Colors that lie over a whole picture: red, green and blue, and how much they hide, all from 0 to 1. Menus are not
/// under them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Covers {
    /// What an image space modifier (`IMAD`) fades to, such as when somebody is hit or goes through a door.
    pub fade: [f32; 4],
    /// What a menu puts there, such as black while the game loads. This comes after the other one.
    pub color: [f32; 4],
}

/// What the last image consists of.
pub const SCREEN_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// How many pixels on each side of a pixel light spreads to, in images of a quarter of the size.
const SPREAD: usize = 7;

/// The places and weights of samples in a square of 4 by 4 pixels, with this many samples on a side.
pub fn square(side: usize) -> impl Iterator<Item = [f32; 4]> {
    const PIXELS: f32 = 4.0;
    let place = move |index: usize| (index as f32 - (side as f32 - 1.0) * 0.5) * PIXELS / side as f32;
    (0..side * side).map(move |index| [place(index % side), place(index / side), 1.0 / (side * side) as f32, 0.0])
}

/// The constants with their numbers for the two shaders that let bright light spread in images with this size.
///
/// The first is for up and down, the second for the sides.
pub fn bloom(size: [u32; 2], finish: &Finish) -> [Vec<(usize, [f32; 4])>; 2] {
    let around = |first: usize, [right, down]: [f32; 2]| {
        focus::shares(SPREAD as f32).into_iter().enumerate().map(move |(index, weight)| {
            let distance = index as f32 - SPREAD as f32;
            (first + index, [distance * right, distance * down, weight, 0.0])
        })
    };
    let [right, down] = size.map(|size| 1.0 / size as f32);
    let bright = (0, [finish.bloom_threshold, finish.bloom_scale, 0.0, 0.0]);
    [[bright].into_iter().chain(around(2, [0.0, down])).collect(), around(1, [right, 0.0]).collect()]
}

/// The constants for the curve that makes colors from light, in the order in which the shader has them.
pub fn curve(finish: &Finish) -> [[f32; 4]; 4] {
    const USUAL_TOE: f32 = 0.02;
    let Finish { exposure: [most, least], average, toe, saturation, brightness, contrast, tint, .. } = *finish;
    let [amount, red, green, blue] = tint;
    let toe = if toe > 1.0 { USUAL_TOE } else { toe };
    // The last is the part of the image that the game draws into, which is less than all when it is slow.
    [[most, least, average, toe], [saturation, 0.0, contrast, brightness], [red, green, blue, amount], [1.0; 4]]
}

/// How much of the way to another brightness the eye gets in so many seconds, from 0 to 1.
pub fn adaptation(finish: &Finish, seconds: f32) -> f32 {
    1.0 - (1.0 - finish.adapt_speed * 0.01).powf(seconds * 30.0)
}

/// The size of an image with a quarter of the width and height.
fn quarter(size: [u32; 2]) -> [u32; 2] {
    size.map(|pixels| pixels.div_ceil(4).max(1))
}

/// The sizes of an image each time before it gets smaller, until it has one pixel.
fn sizes(size: [u32; 2]) -> impl Iterator<Item = [u32; 2]> {
    successors(Some(size), |&size| Some(quarter(size))).take_while(|&size| size != [1, 1])
}

/// One of the shaders that make an image from others.
struct Step<'a> {
    shader: &'a Shader<'a>,
    pass: ScreenPass,
}

/// Where these shaders find an image, and how they read it.
type Source<'a> = (u32, &'a TextureView, &'a Sampler);

impl<'a> Step<'a> {
    /// Takes the shader of a group, which makes images with this format.
    fn new(device: &Device, groups: &'a [ShaderGroup<'a>], group: usize, format: TextureFormat) -> Result<Self> {
        Self::with_targets(device, groups, group, &[format], None)
    }

    /// The same for a shader that makes several images at once. `depth_slot` is the texture with the depth, if it reads
    /// that.
    fn with_targets(
        device: &Device,
        groups: &'a [ShaderGroup<'a>],
        group: usize,
        formats: &[TextureFormat],
        depth_slot: Option<u32>,
    ) -> Result<Self> {
        let shader = groups.get(group).and_then(|group| group.pixel.first());
        let missing = || Error::Unsupported(format!("a package without shaders in group {group}"));
        let shader = shader.ok_or_else(missing)?;
        Ok(Step { shader, pass: ScreenPass::new(device, shader, formats, depth_slot, Area::Screen)? })
    }

    fn run(
        &self,
        (device, frame, commands): (&Device, &FrameBuffer, &mut CommandEncoder),
        to: &TextureView,
        constants: impl IntoIterator<Item = (usize, [f32; 4])>,
        sources: &[Source<'_>],
        usual: &Sampler,
    ) -> Result<()> {
        self.run_into((device, frame, commands), &[to], constants, sources, usual)
    }

    /// The same for a shader that makes several images at once.
    fn run_into(
        &self,
        (device, frame, commands): (&Device, &FrameBuffer, &mut CommandEncoder),
        to: &[&TextureView],
        constants: impl IntoIterator<Item = (usize, [f32; 4])>,
        sources: &[Source<'_>],
        usual: &Sampler,
    ) -> Result<()> {
        let mut values = Constants::new(self.shader, group::GEOMETRY);
        constants.into_iter().for_each(|(constant, numbers)| values.set(constant, &numbers));
        let textures: Vec<_> = sources.iter().map(|&(slot, image, _)| (slot, image)).collect();
        let sampler = |slot| sources.iter().find(|&&(place, ..)| place == slot).map_or(usual, |&(.., sampler)| sampler);
        let constants = vec![(group::GEOMETRY, values.values)];
        let resources = Resources { frame, constants, textures: &textures, sampler: &sampler };
        self.pass.draw(device, &mut begin(commands, to, None), None, &resources)
    }
}

/// Finishes pictures.
pub struct FinishPass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// Makes an image smaller.
    shrink: Step<'a>,
    /// Makes an image without colors smaller, and takes them out before that.
    gray: Step<'a>,
    /// Makes an image without colors smaller.
    shrink_gray: Step<'a>,
    /// Does the same for the last time, and mixes the result with what the eye is used to.
    adapt: Step<'a>,
    /// Spreads what is bright up and down.
    spread_bright: Step<'a>,
    /// Spreads light to the left and right.
    spread: Step<'a>,
    /// Makes colors from light.
    curve: Step<'a>,
    /// Exchanges colors.
    exchange: Step<'a>,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
    /// Makes colors from light, and mixes them with another one.
    curve_and_fade: Step<'a>,
    /// Mixes all with a color.
    cover: Step<'a>,
    /// What lies over the picture.
    pub covers: Covers,
    /// The brightness that the eye is used to, as an image with one pixel. It has seen nothing yet if there is none.
    used_to: Option<TextureView>,
}

impl<'a> FinishPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const EXCHANGE: usize = 18;
        const COVER: usize = 33;
        const CURVE: usize = 43;
        const CURVE_AND_FADE: usize = 44;
        const SHRINK: usize = 46;
        const SHRINK_GRAY: usize = 47;
        const GRAY: usize = 48;
        const ADAPT: usize = 51;
        const SPREAD: usize = 64;
        const SPREAD_BRIGHT: usize = 81;
        let step = |group, format| Step::new(device, groups, group, format);
        let [point, smooth] = samplers(device);
        Ok(Self {
            device: device.clone(),
            frame: frame.clone(),
            shrink: step(SHRINK, LIGHT_FORMAT)?,
            gray: step(GRAY, LIGHT_FORMAT)?,
            shrink_gray: step(SHRINK_GRAY, LIGHT_FORMAT)?,
            adapt: step(ADAPT, LIGHT_FORMAT)?,
            spread_bright: step(SPREAD_BRIGHT, LIGHT_FORMAT)?,
            spread: step(SPREAD, LIGHT_FORMAT)?,
            curve: step(CURVE, LIGHT_FORMAT)?,
            exchange: step(EXCHANGE, SCREEN_FORMAT)?,
            point,
            smooth,
            curve_and_fade: step(CURVE_AND_FADE, LIGHT_FORMAT)?,
            cover: step(COVER, LIGHT_FORMAT)?,
            covers: Covers::default(),
            used_to: None,
        })
    }

    /// Lets the eye get used to the light in the next picture at once, as after a jump to another place.
    pub fn forget(&mut self) {
        self.used_to = None;
    }

    /// Makes the image that a screen shows, so many seconds after the last one. The eye is used to the light in the
    /// first one. `colors` has another color for each color, see [`crate::texture::color_table`].
    ///
    /// # Errors
    ///
    /// If a shader for it is missing or cannot be translated.
    pub fn draw(
        &mut self,
        commands: &mut CommandEncoder,
        image: &Texture,
        (finish, seconds): (&Finish, f32),
        colors: &TextureView,
    ) -> Result<Texture> {
        let picture = self.light(commands, image, (finish, seconds))?;
        self.colors(commands, &picture, colors)
    }

    /// The first half of [`Self::draw`]: makes a picture of light that a screen can show. Whatever bends or blurs the
    /// picture comes between both halves.
    ///
    /// # Errors
    ///
    /// If a shader for it is missing or cannot be translated.
    pub fn light(
        &mut self,
        commands: &mut CommandEncoder,
        image: &Texture,
        (finish, seconds): (&Finish, f32),
    ) -> Result<Texture> {
        let size = [image.width(), image.height()];
        let light = view(image);
        let small = self.smaller(commands, &self.shrink, size, (0, &light, &self.smooth), square(2))?;
        let small_size = quarter(size);
        let brightness = self.brightness(commands, small_size, &small, adaptation(finish, seconds))?;
        self.used_to = Some(brightness.clone());
        let bloom = self.bloom(commands, small_size, &small, &brightness, finish)?;

        /// No shader paints over the picture with this in its fourth part.
        const NO_MASK: u32 = 3;
        let [width, height] = size;
        let curved = new_target(&self.device, width, height, LIGHT_FORMAT);
        let sources = [
            (0, &bloom, &self.smooth),
            (1, &light, &self.point),
            (2, &brightness, &self.point),
            (NO_MASK, &light, &self.point),
        ];
        let constants = curve(finish).into_iter().chain([self.covers.fade]).enumerate();
        let step = if self.covers.fade[3] > 0.0 { &self.curve_and_fade } else { &self.curve };
        self.run(commands, step, &view(&curved), constants, &sources)?;
        Ok(curved)
    }

    /// The second half of [`Self::draw`]: lays a color over the picture, and exchanges its colors.
    ///
    /// # Errors
    ///
    /// If a shader for it is missing or cannot be translated.
    pub fn colors(&self, commands: &mut CommandEncoder, picture: &Texture, colors: &TextureView) -> Result<Texture> {
        let [width, height] = [picture.width(), picture.height()];
        let mut curved = view(picture);
        if self.covers.color[3] > 0.0 {
            let covered = view(&new_target(&self.device, width, height, LIGHT_FORMAT));
            self.run(commands, &self.cover, &covered, [(0, self.covers.color)], &[(0, &curved, &self.smooth)])?;
            curved = covered;
        }

        let shown = new_target(&self.device, width, height, SCREEN_FORMAT);
        let tables = [3, 4, 5, 6].map(|slot| (slot, colors, &self.smooth));
        let sources: Vec<_> = [(0, &curved, &self.point)].into_iter().chain(tables).collect();
        // The game mixes up to four tables when the weather changes.
        self.run(commands, &self.exchange, &view(&shown), [(1, [1.0, 0.0, 0.0, 0.0])], &sources)?;
        Ok(shown)
    }

    /// How bright an image is on average for the eye, as an image with one pixel. It gets used to a part of the change.
    fn brightness(
        &self,
        commands: &mut CommandEncoder,
        size: [u32; 2],
        image: &TextureView,
        part: f32,
    ) -> Result<TextureView> {
        let mut average = image.clone();
        for (index, size) in sizes(size).enumerate() {
            let source = (0, &average, if index == 0 { &self.smooth } else { &self.point });
            average = match &self.used_to {
                Some(used_to) if quarter(size) == [1; 2] => {
                    let to = view(&new_target(&self.device, 1, 1, LIGHT_FORMAT));
                    let [right, down] = size.map(|size| 1.0 / size as f32);
                    let first = [(1, [0.0, 0.0, part, part]), (2, [right, down, 0.0, 0.0])];
                    let pixels = square(4).enumerate().map(|(index, pixel)| (3 + index, pixel));
                    let sources = [(0, &average, &self.smooth), (1, used_to, &self.point)];
                    self.run(commands, &self.adapt, &to, first.into_iter().chain(pixels), &sources)?;
                    to
                }
                _ if index == 0 => self.smaller(commands, &self.gray, size, source, square(2))?,
                _ => self.smaller(commands, &self.shrink_gray, size, source, square(4))?,
            };
        }
        Ok(average)
    }

    /// The light that spreads from bright places.
    fn bloom(
        &self,
        commands: &mut CommandEncoder,
        size: [u32; 2],
        image: &TextureView,
        brightness: &TextureView,
        finish: &Finish,
    ) -> Result<TextureView> {
        let [up_and_down, to_the_sides] = self::bloom(size, finish);
        let new = || view(&new_target(&self.device, size[0], size[1], LIGHT_FORMAT));
        let [half_done, done] = [new(), new()];
        let sources = [(0, image, &self.point), (1, brightness, &self.point)];
        self.run(commands, &self.spread_bright, &half_done, up_and_down, &sources)?;
        self.run(commands, &self.spread, &done, to_the_sides, &[(0, &half_done, &self.point)])?;
        Ok(done)
    }

    /// Makes an image with a quarter of the width and height. `size` is that of the source.
    fn smaller(
        &self,
        commands: &mut CommandEncoder,
        step: &Step<'_>,
        size: [u32; 2],
        source: Source<'_>,
        pixels: impl Iterator<Item = [f32; 4]>,
    ) -> Result<TextureView> {
        let [width, height] = quarter(size);
        let to = view(&new_target(&self.device, width, height, LIGHT_FORMAT));
        let [right, down] = size.map(|size| 1.0 / size as f32);
        let whole = [(0, [1.0; 4]), (1, [right, down, 0.0, 0.0])];
        let constants = whole.into_iter().chain(pixels.enumerate().map(|(index, pixel)| (2 + index, pixel)));
        self.run(commands, step, &to, constants, &[source])?;
        Ok(to)
    }

    fn run(
        &self,
        commands: &mut CommandEncoder,
        step: &Step<'_>,
        to: &TextureView,
        constants: impl IntoIterator<Item = (usize, [f32; 4])>,
        sources: &[Source<'_>],
    ) -> Result<()> {
        step.run((&self.device, &self.frame, commands), to, constants, sources, &self.point)
    }
}

fn view(image: &Texture) -> TextureView {
    image.create_view(&TextureViewDescriptor::default())
}

/// One that reads a pixel as it is, and one that reads between pixels.
fn samplers(device: &Device) -> [Sampler; 2] {
    [FilterMode::Nearest, FilterMode::Linear].map(|filter| {
        device.create_sampler(&SamplerDescriptor {
            mag_filter: filter,
            min_filter: filter,
            ..SamplerDescriptor::default()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_keep_their_borders_when_they_get_smaller() {
        // What is left over gets a pixel of its own.
        let expected = [[1366, 768], [342, 192], [86, 48], [22, 12], [6, 3], [2, 1]];
        assert_eq!(sizes([1366, 768]).collect::<Vec<_>>(), expected);
        assert_eq!(sizes([1, 1]).count(), 0);
    }
}
