//! Smooth edges: in each picture by itself, or over several pictures, for which the camera shakes by less than a pixel.

use f4_core::settings::settings;
use f4_formats::shader::ShaderGroup;
use glam::{Mat4, Vec2};
use wgpu::*;

use super::{
    SCREEN_FORMAT, Step,
    screens::shapes::{Given, SQUARE, ShapePass},
    view,
};
use crate::{
    Frame, FrameBuffer, View,
    geometry_pass::{Targets, depth_view, new_target},
    screen_pass::begin,
    shader::Result,
};

mod sky;

use sky::SkyMovement;

/// How edges get smooth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Smoothing {
    /// They stay as they are.
    Off,
    /// In each picture by itself (FXAA). This is quick, but thin things still flicker when the camera moves.
    Alone,
    /// Over several pictures (TAA).
    #[default]
    OverTime,
    /// The same for a menu that shows things from near and fills the picture, such as the one to examine something. It
    /// needs no care for what is far away, and for water.
    OverTimeInMenu,
}

impl Smoothing {
    /// What `sAntiAliasing:Display` of the preferences asks for. Any other word turns it off.
    pub fn from_setting(name: &str) -> Self {
        let is = |word: &str| name.eq_ignore_ascii_case(word);
        if is("TAA") {
            Self::OverTime
        } else if is("FXAA") {
            Self::Alone
        } else {
            Self::Off
        }
    }

    /// Whether the camera shakes for it.
    fn shakes(self) -> bool {
        matches!(self, Self::OverTime | Self::OverTimeInMenu)
    }
}

settings! {
    /// How sharp pictures stay when edges get smooth over several of them.
    pub struct Sharpness {
        /// How much less the pixels next to one count for its color the further away they are.
        kernel: f32 = Ini("fTAASharpen:Display", 1.0),
        /// How much of the last pictures stays where something moves by 128 pixels or more in a picture.
        fast: f32 = Ini("fTAALowFreq:Display", 0.5),
        /// How much of them stays where nothing moves.
        still: f32 = Ini("fTAAHighFreq:Display", 0.8),
        /// How much the difference to a soft picture grows at the end.
        sharpen: f32 = Ini("fTAAPostSharpen:Display", 0.21),
        /// How much of the soft picture comes back after that.
        overlay: f32 = Ini("fTAAPostOverlay:Display", 0.21),
    }
}

/// How many places the camera has in a pixel. After that, they begin again.
const PLACES: u32 = 8;

/// The digits of a whole number behind the point, in reverse, so that numbers in a row are far from each other.
fn reversed_digits(base: u8, mut number: u32) -> f32 {
    let step = 1.0 / f32::from(base);
    let (mut sum, mut scale) = (0.0, step);
    while number > 0 {
        sum += (number % u32::from(base)) as f32 * scale;
        number /= u32::from(base);
        scale *= step;
    }
    sum
}

/// How far the picture of a camera moves to the right and up in the given picture of eight, for an image of this size.
/// The image is 2 wide and high, so this is at most half a pixel to each side.
pub fn shift(picture: u32, size: [u32; 2]) -> Vec2 {
    let number = picture % PLACES + 1;
    let along = |base, pixels: u32| (reversed_digits(base, number) * 2.0 - 1.0) / pixels as f32;
    Vec2::new(along(2, size[0]), along(3, size[1]))
}

/// The constants for the shader that smooths edges over several pictures, for an image of this size that has moved by
/// `shift`.
pub fn over_time(size: [u32; 2], shift: Vec2, sharpness: &Sharpness) -> [[f32; 4]; 6] {
    let &Sharpness { kernel, fast, still, sharpen, overlay } = sharpness;
    let pixels = Vec2::from(size.map(|pixels| pixels as f32));
    let pixel = pixels.recip();
    // The next pixels are those on the side to which everything has moved. The shader turns the first number around.
    let next = Vec2::from(shift.to_array().map(|shift| if shift > 0.0 { -1.0 } else { 1.0 }));
    let moved = shift * 0.5 * pixels;
    let share = |offset: Vec2| {
        let [x, y] = (moved + offset).to_array().map(|distance| (1.0 - (distance * kernel).abs()).max(0.0));
        x * y
    };
    let shares = [Vec2::ZERO, Vec2::new(0.0, next.y), Vec2::new(next.x, 0.0), next].map(share);
    let sum: f32 = shares.iter().sum();
    let [to_moved, to_next] = [shift * 0.5, next * pixel];
    [
        // The last two are the part of the image that the game draws into, which is less than all when it is slow.
        [pixel.x, pixel.y, 1.0, 1.0],
        [to_moved.x, to_moved.y, 0.0, 0.0],
        shares.map(|share| share / sum),
        [to_next.x, to_next.y, 0.0, 0.0],
        [fast, still, sharpen, overlay],
        // How much larger that part was in the last picture. The shader does not read the first two.
        [0.0, 0.0, 1.0, 1.0],
    ]
}

/// The constants for the shader that smooths edges in each picture by itself.
pub fn alone(size: [u32; 2]) -> [[f32; 4]; 4] {
    let [x, y] = size.map(|pixels| 1.0 / pixels as f32);
    let around = |low: f32, high: f32| [x * low, y * low, x * high, y * high];
    [[x, y, 0.0, 0.0], around(-0.5, 0.5), around(-2.0, 2.0), around(8.0, -4.0)]
}

/// What a picture leaves for the next one.
#[derive(Debug, Default)]
pub struct History {
    /// How edges get smooth in the picture that is drawn now.
    smoothing: Smoothing,
    /// How many pictures the camera has shaken for.
    pictures: u32,
    /// The camera of the last picture, without the shaking.
    last: Option<View>,
    /// What smoothing remembers of it: how bright each pixel was, how long it flickers, how fast it moved, and whether it
    /// was water.
    seen: Option<TextureView>,
}

impl History {
    /// Nothing that was there before is in the next picture. This is for a jump to another place, and for pictures that
    /// were not drawn for a while.
    pub fn forget(&mut self) {
        self.last = None;
        self.seen = None;
    }

    /// Begins a picture of this size. It needs the frame of a camera that stands still, and gives back the one to draw
    /// with: all passes need its `view`, which shakes.
    pub fn begin(&mut self, still: &Frame, size: [u32; 2], smoothing: Smoothing) -> Frame {
        self.smoothing = smoothing;
        let view = still.view;
        let previous_view = self.last.replace(view).unwrap_or(view);
        let mut frame = Frame { steady_projection: view.projection, previous_view, ..*still };
        if smoothing.shakes() {
            self.pictures = (self.pictures + 1) % PLACES;
            let shift = shift(self.pictures, size).extend(0.0);
            frame.view.projection = Mat4::from_translation(shift) * view.projection;
        } else {
            self.seen = None;
        }
        frame
    }
}

/// Makes edges smooth.
pub struct SmoothPass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// How sharp pictures stay.
    pub sharpness: Sharpness,
    alone: ShapePass<'a>,
    over_time: Step<'a>,
    over_time_in_menu: Step<'a>,
    sky: SkyMovement,
    /// A movement from outside of the picture, for pixels that were not there before.
    from_outside: TextureView,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
}

/// Where the image of materials is among those of the geometry pass. Its last part marks water.
const MATERIAL: usize = 3;
/// Where the image of movement is there.
const MOVEMENT: usize = 5;

impl<'a> SmoothPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(device: &Device, queue: &Queue, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const ALONE: usize = 19;
        const OVER_TIME: usize = 136;
        const OVER_TIME_IN_MENU: usize = 138;
        const DEPTH_SLOT: u32 = 3;
        let over_time = |group| {
            let formats = [HISTORY_FORMAT, SCREEN_FORMAT];
            Step::with_targets(device, groups, group, &formats, Some(DEPTH_SLOT))
        };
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
            sharpness: Sharpness::default(),
            alone: ShapePass::new(device, frame, groups, ALONE, SCREEN_FORMAT.into(), None)?,
            over_time: over_time(OVER_TIME)?,
            over_time_in_menu: over_time(OVER_TIME_IN_MENU)?,
            sky: SkyMovement::new(device),
            from_outside: sky::from_outside(device, queue),
            point: sampler(FilterMode::Nearest),
            smooth: sampler(FilterMode::Linear),
        })
    }

    /// Writes how the sky has moved into what the geometry pass has drawn. Smoothing over time and blur of movement need
    /// it, and only solid things have said it themselves.
    pub fn move_sky(&self, commands: &mut CommandEncoder, drawn: &Targets, frame: &Frame) {
        self.sky.draw(&self.device, commands, drawn, frame);
    }

    /// Smooths the edges of a finished picture, as [`History::begin`] was told.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        history: &mut History,
        picture: &Texture,
        drawn: &Targets,
    ) -> Result<Texture> {
        let size = [picture.width(), picture.height()];
        let source = view(picture);
        let new = |format| new_target(&self.device, size[0], size[1], format);
        let step = match history.smoothing {
            Smoothing::Off => return Ok(picture.clone()),
            Smoothing::Alone => {
                let smoothed = new(SCREEN_FORMAT);
                let constants: Vec<_> = alone(size).into_iter().enumerate().collect();
                let constants = [Given::Numbered(&[]), Given::Numbered(&constants)];
                let mut pass = begin(commands, &[&view(&smoothed)], None);
                self.alone.draw(&mut pass, &SQUARE, constants, &[(0, &source, &self.smooth)], &self.point)?;
                drop(pass);
                return Ok(smoothed);
            }
            Smoothing::OverTime => &self.over_time,
            Smoothing::OverTimeInMenu => &self.over_time_in_menu,
        };
        let [material, movement] = [MATERIAL, MOVEMENT].map(|image| view(&drawn.images[image]));
        // What was outside of the picture has no past, and the shader leaves its color as it is.
        let (seen, movement) = match &history.seen {
            Some(seen) => (seen, &movement),
            None => (&source, &self.from_outside),
        };
        let depth = depth_view(&drawn.depth);
        let sources = [
            (0, &source, &self.point),
            (1, seen, &self.smooth),
            (2, movement, &self.point),
            (3, &depth, &self.point),
            (4, &material, &self.point),
        ];
        let [remembered, smoothed] = [HISTORY_FORMAT, SCREEN_FORMAT].map(new);
        let to = [&remembered, &smoothed].map(view);
        let constants = over_time(size, shift(history.pictures, size), &self.sharpness).into_iter().enumerate();
        let on = (&self.device, &self.frame, commands);
        step.run_into(on, &to.each_ref(), constants, &sources, &self.point)?;
        let [remembered, _] = to;
        history.seen = Some(remembered);
        Ok(smoothed)
    }
}

/// What the image consists of that the next picture needs.
const HISTORY_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::frame::Fog;

    #[test]
    fn places_are_spread_over_a_pixel() {
        // Halves and quarters to the sides, thirds and ninths up and down.
        let places = [0, 1, 2, 7].map(|picture| shift(picture, [1, 1]));
        let expected = [[0.0, -1.0 / 3.0], [-0.5, 1.0 / 3.0], [0.5, -7.0 / 9.0], [-0.875, 7.0 / 9.0]];
        for (place, expected) in places.into_iter().zip(expected) {
            assert!(place.abs_diff_eq(Vec2::from(expected), 1e-6), "{place} is not {expected:?}");
        }
        assert_eq!(shift(8, [1, 1]), shift(0, [1, 1]));
        assert_eq!(shift(2, [100, 10]), places[2] / Vec2::new(100.0, 10.0));
    }

    #[test]
    fn settings_say_how() {
        use Smoothing::{Alone, Off, OverTime};
        let names = ["TAA", "taa", "FXAA", "", "MSAA"];
        assert_eq!(names.map(Smoothing::from_setting), [OverTime, OverTime, Alone, Off, Off]);
    }

    fn still(ahead: f32) -> Frame {
        let projection = Mat4::from_diagonal(glam::Vec4::new(1.0, 2.0, 1.0, 1.0));
        let view = View { view: Mat4::IDENTITY, projection, position: Vec3::X * ahead, depths: [1.0, 100.0] };
        Frame::still(&view, Fog::default())
    }

    #[test]
    fn cameras_shake_and_are_remembered_without_it() {
        let mut history = History::default();
        let mut begin = |ahead, smoothing| history.begin(&still(ahead), [64, 64], smoothing);
        let first = begin(1.0, Smoothing::OverTime);
        assert_eq!(first.previous_view, still(1.0).view);
        assert_ne!(first.view, first.previous_view);
        let second = begin(2.0, Smoothing::OverTime);
        assert_eq!(second.previous_view, still(1.0).view);
        assert_eq!(second.steady_projection, still(2.0).view.projection);
        assert_ne!(second.view.projection, first.view.projection);
        let off = begin(3.0, Smoothing::Off);
        assert_eq!((off.view, off.previous_view), (still(3.0).view, still(2.0).view));
        history.forget();
        assert_eq!(history.begin(&still(4.0), [64, 64], Smoothing::Alone).previous_view, still(4.0).view);
    }
}
