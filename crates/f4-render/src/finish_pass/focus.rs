//! Pictures that are not sharp everywhere: what is out of focus, all of it, away from a point, and seen twice.

use std::f32::consts::TAU;

use f4_core::{maths::Sphere, settings::settings};
use f4_formats::shader::ShaderGroup;
use glam::{Vec2, Vec3, Vec4Swizzles};
use wgpu::*;

use super::{
    Step,
    screens::{
        look::{Change, Focus, RadialBlur},
        shapes::{Given, SQUARE, ShapePass},
    },
    view,
};
use crate::{
    FrameBuffer, View,
    blend::BlendMode,
    geometry_pass::{depth_view, new_target},
    light::LIGHT_FORMAT,
    shader::Result,
};

mod blur;
mod bokeh;

use blur::BlurPass;
pub use blur::{blur, larger, shares, smaller};
pub use bokeh::{BokehPass, bokeh};

settings! {
    /// Which pictures may be unsharp.
    pub struct Sharp {
        /// What is out of focus is blurred.
        has_focus: bool = Preferences("bDoDepthOfField:Imagespace", true),
        /// Bright things out of focus become six-sided spots, as in a camera. Otherwise, they are only blurred.
        has_bokeh: bool = Preferences("bScreenSpaceBokeh:ImageSpace", true),
        /// Pictures can be blurred away from a point.
        has_radial_blur: bool = Ini("bDoRadialBlur:Imagespace", true),
        /// How fine that is: with 5, 13 or 21 pixels for each.
        radial_level: i32 = Ini("iRadialBlurLevel:Imagespace", 0),
    }
}

/// What a [`Focus`] leaves sharp, and how soft the rest gets. The game packs this into a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    /// Whether what is nearer than the focus is blurred.
    pub near: bool,
    /// Whether what is farther away is blurred.
    pub far: bool,
    /// Whether the sky stays sharp.
    pub has_sharp_sky: bool,
    /// How many pixels to each side the blur reaches, in an image of a quarter of the size.
    pub radius: u32,
}

impl Parts {
    /// What the mode of a focus says.
    pub fn of(focus: &Focus) -> Self {
        const USUAL_RADIUS: u32 = 3;
        let mode = focus.mode as u32;
        let radius = mode >> 3;
        Self {
            near: mode & 3 <= 1,
            far: matches!(mode & 3, 0 | 2),
            has_sharp_sky: mode & 4 != 0,
            radius: if radius == 0 { USUAL_RADIUS } else { radius },
        }
    }
}

/// The fog in water, for somebody whose head is in it. It lies over what is blurred.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterFog {
    /// Red, green and blue, and how much it hides at the most.
    pub color: [f32; 4],
    /// Where it begins, and where it is as thick as it gets.
    pub range: [f32; 2],
}

impl WaterFog {
    /// The constants for the shaders that draw it.
    fn constants(&self) -> [[f32; 4]; 2] {
        let [start, end] = self.range;
        [self.color, [end, start, 0.0, 0.0]]
    }
}

/// The constants for the shader that mixes a picture with a blurred one by how far away things are.
pub fn focus(focus: &Focus, view: &View) -> [[f32; 4]; 4] {
    /// Nothing reads this one.
    const UNUSED: f32 = 0.0;
    /// The shader takes this for the part of the sky, which has no distance.
    const SKY: f32 = -1e8;
    let Parts { near, far, has_sharp_sky, .. } = Parts::of(focus);
    let [near, far, has_sharp_sky] = [near, far, has_sharp_sky].map(|is_on| f32::from(u8::from(is_on)));
    let [nearest, farthest] = view.depths;
    let &Focus { strength, distance, range, .. } = focus;
    [
        [range, range, distance, UNUSED],
        [strength, near, far, has_sharp_sky],
        [SKY, nearest, farthest - nearest, farthest * nearest],
        // The part of the image that the game draws into, which is less than all when it is slow.
        [1.0; 4],
    ]
}

/// The constants for the shader that blurs away from a point.
pub fn radial(blur: &RadialBlur) -> [[f32; 4]; 2] {
    let &RadialBlur { strength, ramp_up, start, ramp_down, down_start, center: [x, y] } = blur;
    [[strength, ramp_up, start, ramp_down], [x, y, down_start, 1.0]]
}

/// Around which point blur goes away from something in the world, and how far from there it begins. A thing behind the
/// camera is at the side of the picture that is closer to it.
pub fn around(view: &View, thing: Sphere) -> ([f32; 2], f32) {
    /// Where it begins if the thing is not in the picture.
    const ELSEWHERE: f32 = 0.3;
    const MOST: f32 = 0.5;
    let in_picture = |place: Vec3| view.combined() * (place - view.position).extend(1.0);
    let center = in_picture(thing.center);
    let is_behind = center.w < 0.0;
    let place = center.xy() / center.w.abs();
    let start = if is_behind && place.abs().max_element() > 1.0 {
        ELSEWHERE
    } else {
        let top = in_picture(thing.center + Vec3::Z * thing.radius);
        (place.distance(top.xy() / top.w) * 0.5).min(MOST)
    };
    let point = (place * Vec2::new(0.5, -0.5) + 0.5).clamp(Vec2::ZERO, Vec2::ONE);
    let x = if !is_behind {
        point.x
    } else if point.x > 0.0 {
        1.0
    } else {
        0.0
    };
    ([x, point.y], start)
}

/// The constants for the shader that shows everything twice, so far apart as parts of the picture. The two go around each
/// other once in an hour of the game. The hour is from 0 to 24.
pub fn twice(apart: f32, hour: f32) -> [[f32; 4]; 2] {
    // The game can mix it with a blurred picture towards the borders, but never does.
    const NO_BLUR: [f32; 4] = [0.0; 4];
    let (x, y) = (hour * TAU).sin_cos();
    [NO_BLUR, [x * apart, y * apart, 1.0, 1.0]]
}

/// Takes the sharpness out of pictures before they get their colors.
pub struct FocusPass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// What may be unsharp.
    pub settings: Sharp,
    blur: BlurPass<'a>,
    /// Mix two pictures by distance, without and with the fog of water.
    focus: [Step<'a>; 2],
    /// Makes a small picture as large as the whole one, and mixes it with what is there.
    enlarge: ShapePass<'a>,
    /// With more and more pixels.
    radial: [Step<'a>; 3],
    twice: Step<'a>,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
}

impl<'a> FocusPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const TWICE: usize = 24;
        const FOCUS: [usize; 2] = [26, 147];
        const RADIAL: [usize; 3] = [35, 36, 37];
        const ENLARGE: usize = 46;
        const DEPTH_SLOT: u32 = 2;
        let step = |group| Step::new(device, groups, group, LIGHT_FORMAT);
        let focus = |group| Step::with_targets(device, groups, group, &[LIGHT_FORMAT], Some(DEPTH_SLOT));
        let sampler = |filter| {
            device.create_sampler(&SamplerDescriptor {
                mag_filter: filter,
                min_filter: filter,
                ..SamplerDescriptor::default()
            })
        };
        let over =
            ColorTargetState { format: LIGHT_FORMAT, blend: BlendMode::Standard.state(), write_mask: ColorWrites::ALL };
        Ok(Self {
            device: device.clone(),
            frame: frame.clone(),
            settings: Sharp::default(),
            blur: BlurPass::new(device, groups, frame)?,
            focus: [focus(FOCUS[0])?, focus(FOCUS[1])?],
            enlarge: ShapePass::new(device, frame, groups, ENLARGE, over, None)?,
            radial: [step(RADIAL[0])?, step(RADIAL[1])?, step(RADIAL[2])?],
            twice: step(TWICE)?,
            point: sampler(FilterMode::Nearest),
            smooth: sampler(FilterMode::Linear),
        })
    }

    /// Blurs what `change` says in the picture that [`super::FinishPass::light`] has made, and gives the new one back.
    /// What is out of focus stays sharp if [`BokehPass`] does that later.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        picture: Texture,
        depth: &Texture,
        (change, moment): (&Change, &Moment),
    ) -> Result<Texture> {
        let mut picture = picture;
        let Sharp { has_focus, has_bokeh, has_radial_blur, radial_level } = self.settings;
        if change.focus.strength > 0.0 && has_focus && !has_bokeh {
            picture = self.out_of_focus(commands, &picture, depth, (&change.focus, moment))?;
        }
        if change.radial_blur.strength > 0.0 && has_radial_blur {
            let step = &self.radial[radial_level.clamp(0, 2) as usize];
            picture = self.run(commands, step, &picture, &radial(&change.radial_blur))?;
        }
        if change.blur > 0.0 {
            self.blur_all(commands, &picture, change.blur)?;
        }
        if change.double_vision > 0.0 {
            picture = self.run(commands, &self.twice, &picture, &twice(change.double_vision, moment.hour))?;
        }
        Ok(picture)
    }

    /// Blurs what is nearer or farther away than the focus.
    fn out_of_focus(
        &self,
        commands: &mut CommandEncoder,
        picture: &Texture,
        depth: &Texture,
        (focus, moment): (&Focus, &Moment),
    ) -> Result<Texture> {
        let blurred = self.blur.draw(commands, picture, Parts::of(focus).radius as f32)?;
        let [without_fog, with_fog] = &self.focus;
        let step = if moment.water.is_some() { with_fog } else { without_fog };
        let fog = moment.water.iter().flat_map(WaterFog::constants);
        let constants = self::focus(focus, &moment.view).into_iter().chain(fog).enumerate();
        let (picture_view, depth) = (view(picture), depth_view(depth));
        let sources = [(0, &picture_view, &self.point), (1, &blurred, &self.smooth), (2, &depth, &self.point)];
        let mixed = new_target(&self.device, picture.width(), picture.height(), LIGHT_FORMAT);
        step.run((&self.device, &self.frame, commands), &view(&mixed), constants, &sources, &self.point)?;
        Ok(mixed)
    }

    /// Blurs a picture where it is. Below 1, the sharp one is still there under the blurred one.
    fn blur_all(&self, commands: &mut CommandEncoder, picture: &Texture, amount: f32) -> Result<()> {
        let blurred = self.blur.draw(commands, picture, amount)?;
        let constants: Vec<_> = larger([picture.width(), picture.height()], amount).enumerate().collect();
        let constants = [Given::Numbered(&[]), Given::Numbered(&constants)];
        let mut pass = resume_on(commands, &view(picture));
        self.enlarge.draw(&mut pass, &SQUARE, constants, &[(0, &blurred, &self.smooth)], &self.smooth)
    }

    /// Runs a shader that needs only the picture.
    fn run(
        &self,
        commands: &mut CommandEncoder,
        step: &Step<'_>,
        picture: &Texture,
        constants: &[[f32; 4]],
    ) -> Result<Texture> {
        let (source, constants) = (view(picture), constants.iter().copied().enumerate());
        let to = new_target(&self.device, picture.width(), picture.height(), LIGHT_FORMAT);
        // Some can read a blurred picture beside it.
        let sources = [(0, &source, &self.smooth), (1, &source, &self.smooth)];
        step.run((&self.device, &self.frame, commands), &view(&to), constants, &sources, &self.point)?;
        Ok(to)
    }
}

/// What blur has to know besides how strong it is.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// The camera.
    pub view: View,
    /// The hour of the game's day, from 0 to 24.
    pub hour: f32,
    /// The fog of the water that the camera is in.
    pub water: Option<WaterFog>,
}

/// Starts to draw over what is in an image.
fn resume_on<'a>(commands: &'a mut CommandEncoder, image: &TextureView) -> RenderPass<'a> {
    commands.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: image,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
        })],
        ..RenderPassDescriptor::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_say_what_is_blurred() {
        let parts = |mode| Parts::of(&Focus { mode, ..Focus::default() });
        let all = Parts { near: true, far: true, has_sharp_sky: false, radius: 3 };
        assert_eq!(parts(0.0), all);
        assert_eq!(parts(1.0), Parts { far: false, ..all });
        assert_eq!(parts(2.0), Parts { near: false, ..all });
        assert_eq!(parts(3.0), Parts { near: false, far: false, ..all });
        assert_eq!(parts(7.0 * 8.0 + 4.0), Parts { has_sharp_sky: true, radius: 7, ..all });
    }
}
