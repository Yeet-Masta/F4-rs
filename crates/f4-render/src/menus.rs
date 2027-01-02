//! Lays menus over the finished picture.
//!
//! Each menu is a texture that its player has drawn, clear where it shows nothing. There are three ways into the picture:
//!
//! - **On the screen.** Such menus lie over everything, the lowest first. [`MenuPass::lay_over`] does it.
//! - **On glass**, as the HUD and most menus. All that are on the same glass are one picture, which gets a shadow and a
//!   glow. [`MenuPass::on_glass`] makes that, and `lay_over` puts it below the menus on the screen.
//! - **On the screen of a device**, such as the Pip-Boy. [`MenuPass::on_monitor`] makes the texture for its model.
//!
//! The color that the player chose for the HUD is in the movies already: the game sets it there. What is here is how
//! bright and how solid a glass is, and the dark [`Backdrop`]s behind parts of menus, in their own color.

pub mod monitor;

use f4_core::settings::settings;
use wgpu::{util::DeviceExt, *};

use crate::{
    blend::BlendMode,
    finish_pass::{
        SCREEN_FORMAT,
        screens::{
            ScreenEffects,
            glass::{GlassLook, GlassPass, Panel},
        },
    },
    geometry_pass::new_target,
    resources::bytes,
    shader::Result,
};

/// Lays one texture with menus over a picture, and backdrops between both.
///
/// The game has two shaders for what is here one: for backdrops, and for the glass over them.
const SHADER: &str = include_str!("menus/menus.wgsl");

/// What a player has drawn of a movie.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Its pixels, as screens show them, with colors that are multiplied with how much they hide.
    pub image: Texture,
    /// Another number whenever the pixels are others.
    pub version: u64,
    /// How many pixels right of and below the corner of the picture its own corner is. Some menus have only a part of it.
    pub corner: [u32; 2],
}

/// An area behind a part of a menu that is darker, or has another color. Places go from 0 at the left and the top of the
/// menu to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Backdrop {
    /// Its left and its right side.
    pub sides: [f32; 2],
    /// Its top and its bottom.
    pub ends: [f32; 2],
    /// Red, green and blue, as screens show them.
    pub color: [f32; 3],
    /// Whether it is clear at its top and gets solid towards its bottom.
    pub has_gradient: bool,
}

/// Where a menu is that has only a part of a picture, such as a terminal on the Pip-Boy: its corner, and its size. `sides`
/// and `ends` are shares of the picture with this size. Pixels that are covered in part do not count.
pub fn part_of(size: [u32; 2], sides: [f32; 2], ends: [f32; 2]) -> [[u32; 2]; 2] {
    let ([left, right], [top, bottom]) = (sides, ends);
    let pixels = |shares: [f32; 2]| [0, 1].map(|index| (shares[index] * size[index] as f32) as u32);
    [pixels([left, top]), pixels([right - left, bottom - top])]
}

/// How a glass with menus is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassView<'a> {
    /// How solid it is, with its backdrops: `fHUDOpacity` for the HUD, and 1 for other menus.
    pub opacity: f32,
    /// A factor for the colors of its menus. It is 1 but for the Pip-Boy in power armor.
    pub brightness: f32,
    /// What is behind its menus. Only the first [`MOST_BACKDROPS`] are drawn, as in the original.
    pub backdrops: &'a [Backdrop],
}

impl Default for GlassView<'_> {
    fn default() -> Self {
        Self { opacity: 1.0, brightness: 1.0, backdrops: &[] }
    }
}

settings! {
    /// How bright the screen of the Pip-Boy is, and those of terminals.
    pub struct ScreenLight {
        /// How much light of the world it throws back, on the arm.
        reflected: f32 = Ini("fPipboyScreenDiffuseIntensity:Display", 0.15),
        /// How much light it has itself, on the arm.
        own: f32 = Ini("fPipboyScreenEmitIntensity:Display", 1.25),
        /// How much light of the world it throws back in power armor.
        reflected_in_power_armor: f32 = Ini("fPipboyScreenDiffuseIntensityPA:Display", 1.0),
        /// How much light it has itself in power armor. This is its [brightness](GlassView::brightness) there.
        own_in_power_armor: f32 = Ini("fPipboyScreenEmitIntensityPA:Display", 3.0),
    }
}

/// How many backdrops a glass can have.
pub const MOST_BACKDROPS: usize = 16;

/// Something to lay over the picture.
#[derive(Clone, Copy, Debug)]
pub enum Layer<'a> {
    /// A menu on the screen.
    Screen(&'a Sheet),
    /// What [`MenuPass::on_glass`] made.
    Glass(&'a Texture, GlassView<'a>),
}

/// A picture that is made of others, and made again only when one of them has changed.
#[derive(Debug)]
struct Kept<Sources> {
    made: Option<(Sources, Texture)>,
}

impl<Sources> Default for Kept<Sources> {
    fn default() -> Self {
        Self { made: None }
    }
}

impl<Sources: PartialEq> Kept<Sources> {
    fn get(&mut self, sources: Sources, make: impl FnOnce() -> Result<Texture>) -> Result<Texture> {
        if let Some((old, image)) = &self.made
            && *old == sources
        {
            return Ok(image.clone());
        }
        let image = make()?;
        self.made = Some((sources, image.clone()));
        Ok(image)
    }
}

/// The menus that are on one glass.
#[derive(Clone, Copy, Debug)]
pub struct OnGlass<'a> {
    /// What they show, the lowest first.
    pub sheets: &'a [Sheet],
    /// The parts of the picture in which they show something with a color of the game.
    pub panels: &'a [Panel],
    /// How the glass looks.
    pub look: GlassLook,
}

/// The menus that are on the screen of a device.
#[derive(Clone, Copy, Debug)]
pub struct OnMonitor<'a> {
    /// What they show, the lowest first.
    pub sheets: &'a [Sheet],
    /// What the screen does with it, from [`pip_boy`](crate::finish_pass::screens::pip_boy). Without this, one sees the
    /// menus as they are (`bPipboyDisableFX`).
    pub effect: Option<[[f32; 4]; 4]>,
}

/// Lays menus over pictures.
pub struct MenuPass {
    device: Device,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
    join: RenderPipeline,
}

impl MenuPass {
    /// `over` is the format of the pictures that menus lie over. It must take colors as screens show them, without
    /// converting them.
    pub fn new(device: &Device, over: TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = device
            .create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(SHADER.into()) });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let pipeline = |format| {
            let target =
                ColorTargetState { format, blend: BlendMode::Premultiplied.state(), write_mask: ColorWrites::ALL };
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: VertexState {
                    module: &module,
                    entry_point: None,
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: None,
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(target)],
                }),
                primitive: PrimitiveState::default(),
                depth_stencil: None,
                multisample: MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let [pipeline, join] = [over, SCREEN_FORMAT].map(pipeline);
        Self { device: device.clone(), layout, pipeline, join }
    }

    /// Lays menus over a picture, the lowest first. The game begins with its glasses, and then come the menus on the
    /// screen.
    pub fn lay_over(&self, commands: &mut CommandEncoder, picture: &TextureView, layers: &[Layer<'_>]) {
        if !layers.is_empty() {
            self.draw(commands, &self.pipeline, (picture, LoadOp::Load), layers);
        }
    }

    /// Makes the picture of a glass with this size. Nothing is drawn if it is the same as the last time.
    ///
    /// # Errors
    ///
    /// If a shader of the glass needs something that it did not need in the game.
    pub fn on_glass(
        &self,
        commands: &mut CommandEncoder,
        glass: &GlassPass<'_>,
        KeptGlass(kept): &mut KeptGlass,
        OnGlass { sheets, panels, look }: OnGlass<'_>,
        size: [u32; 2],
    ) -> Result<Texture> {
        let GlassLook { is_in_panels, border } = look;
        let sources = GlassSources { sheets: sheets.to_vec(), panels: panels.to_vec(), is_in_panels, border, size };
        kept.get(sources, || {
            let menus = self.join(commands, sheets, size);
            glass.draw(commands, &menus, panels, &look)
        })
    }

    /// Makes what one sees on the screen of a device, with this size. Nothing is drawn if it is the same as the last
    /// time.
    ///
    /// `textures` are those of [`ScreenEffects::draw_pip_boy`].
    ///
    /// # Errors
    ///
    /// If the shader of the screen needs something that it did not need in the game.
    pub fn on_monitor(
        &self,
        commands: &mut CommandEncoder,
        (effects, textures): (&ScreenEffects<'_>, [&TextureView; 2]),
        KeptMonitor { menus, shown }: &mut KeptMonitor,
        OnMonitor { sheets, effect }: OnMonitor<'_>,
        size: [u32; 2],
    ) -> Result<Texture> {
        let menus = menus.get((sheets.to_vec(), size), || Ok(self.join(commands, sheets, size)))?;
        let Some(effect) = effect else { return Ok(menus) };
        shown.get((menus.clone(), effect), || effects.draw_pip_boy(commands, &menus, textures, &effect))
    }

    /// One picture of several menus, which is clear where they all are.
    fn join(&self, commands: &mut CommandEncoder, sheets: &[Sheet], [width, height]: [u32; 2]) -> Texture {
        let joined = new_target(&self.device, width, height, SCREEN_FORMAT);
        let layers: Vec<_> = sheets.iter().map(Layer::Screen).collect();
        let view = joined.create_view(&TextureViewDescriptor::default());
        self.draw(commands, &self.join, (&view, LoadOp::Clear(Color::TRANSPARENT)), &layers);
        joined
    }

    fn draw(
        &self,
        commands: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        (view, load): (&TextureView, LoadOp<Color>),
        layers: &[Layer<'_>],
    ) {
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load, store: StoreOp::Store },
            })],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(pipeline);
        for layer in layers {
            pass.set_bind_group(0, &self.bind(layer), &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn bind(&self, layer: &Layer<'_>) -> BindGroup {
        let (Layer::Screen(Sheet { image, .. }) | Layer::Glass(image, _)) = *layer;
        let constants = self.device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: &bytes(constants(layer).as_flattened()),
            usage: BufferUsages::UNIFORM,
        });
        let view = image.create_view(&TextureViewDescriptor::default());
        self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: constants.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&view) },
            ],
        })
    }
}

/// The picture of [`MenuPass::on_glass`], one for each glass.
#[derive(Debug, Default)]
pub struct KeptGlass(Kept<GlassSources>);

/// All that the picture of a glass depends on.
#[derive(Debug, PartialEq)]
struct GlassSources {
    sheets: Vec<Sheet>,
    panels: Vec<Panel>,
    is_in_panels: bool,
    border: f32,
    size: [u32; 2],
}

/// The pictures of [`MenuPass::on_monitor`], one for each screen.
#[derive(Debug, Default)]
pub struct KeptMonitor {
    menus: Kept<(Vec<Sheet>, [u32; 2])>,
    shown: Kept<(Texture, [[f32; 4]; 4])>,
}

fn entry(binding: u32, ty: BindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty, count: None }
}

/// What the shader gets besides the texture: two vectors about all, and two for each backdrop.
fn constants(layer: &Layer<'_>) -> [[f32; 4]; 2 + 2 * MOST_BACKDROPS] {
    /// How solid backdrops are, by the material `Interface\ModMenuShadow.BGEM`.
    const SOLID: f32 = 0.75;
    let mut constants = [[0.0; 4]; 2 + 2 * MOST_BACKDROPS];
    match *layer {
        Layer::Screen(&Sheet { corner: [right, down], .. }) => constants[0] = [right as f32, down as f32, 0.0, 0.0],
        Layer::Glass(_, GlassView { opacity, brightness, backdrops }) => {
            let count = backdrops.len().min(MOST_BACKDROPS);
            constants[0] = [0.0, 0.0, 1.0, count as f32];
            constants[1] = [opacity, brightness, SOLID, 0.0];
            for (to, backdrop) in constants[2..].as_chunks_mut().0.iter_mut().zip(backdrops) {
                let &Backdrop { sides: [left, right], ends: [top, bottom], color: [red, green, blue], has_gradient } =
                    backdrop;
                *to = [[left, top, right, bottom], [red, green, blue, f32::from(u8::from(has_gradient))]];
            }
        }
    }
    constants
}
