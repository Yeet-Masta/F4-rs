//! Draws movies with the game's own graphics card.
//!
//! Each movie that can be seen has a picture of its own, clear where the movie shows nothing. The movie says in each
//! frame what it shows, and that is kept here. It is drawn when somebody asks for the picture, and only if it is not in
//! the picture already.

use std::{any::Any, borrow::Cow, error::Error as StdError, fmt, mem, num::NonZeroU32, sync::Arc};

use ruffle_core::swf::{Color, Fixed8};
use ruffle_render::{
    backend::{
        BitmapCacheEntry, Context3D, Context3DProfile, PixelBenderOutput, PixelBenderTarget, RenderBackend,
        ShapeHandle, ViewportDimensions,
    },
    bitmap::{Bitmap, BitmapHandle, BitmapSource, PixelRegion, RgbaBufRead, SyncHandle},
    commands::{Command, CommandList, RenderBlendMode},
    error::Error,
    filters::Filter,
    pixel_bender::{PixelBenderShader, PixelBenderShaderHandle},
    pixel_bender_support::PixelBenderShaderArgument,
    quality::StageQuality,
    shape_utils::DistilledShape,
};
use ruffle_render_wgpu::{
    backend::WgpuRenderBackend,
    descriptors::Descriptors,
    target::{RenderTarget, RenderTargetFrame},
};
use wgpu::{
    Adapter, CommandBuffer, Device, Extent3d, Instance, Queue, SubmissionIndex, Texture, TextureDescriptor,
    TextureDimension, TextureFormat, TextureUsages, TextureView, TextureViewDescriptor,
};

/// What movies are drawn with: the graphics card, and the shaders of the player. All movies share one, and a clone is the
/// same.
#[derive(Clone, Debug)]
pub struct Canvas(Arc<Descriptors>);

impl Canvas {
    /// Prepares a graphics card for movies. This takes a while, so it is done once.
    ///
    /// The device needs no more than what the game's own pictures need.
    pub fn new(instance: &Instance, adapter: &Adapter, device: &Device, queue: &Queue) -> Self {
        Self(Arc::new(Descriptors::new(instance.clone(), adapter.clone(), device.clone(), queue.clone())))
    }
}

/// What a movie looks like.
#[derive(Clone, Debug)]
pub struct Drawn {
    /// Its pixels, as screens show them. Their colors are multiplied with how much they hide. It stays the same texture
    /// until the movie gets another size.
    pub image: Texture,
    /// This number changes when the pixels do.
    pub version: u64,
}

/// The texture that a movie is drawn into.
#[derive(Debug)]
struct Target(Texture);

impl Target {
    /// Colors are mixed as screens show them, as in the original, so the card must not convert them.
    const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

    fn new(device: &Device, [width, height]: [u32; 2]) -> Self {
        Self(device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: Self::FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }))
    }
}

/// A view of a [`Target`], through which one frame is drawn.
#[derive(Debug)]
struct TargetFrame(TextureView);

impl RenderTargetFrame for TargetFrame {
    fn into_view(self) -> TextureView {
        self.0
    }

    fn view(&self) -> &TextureView {
        &self.0
    }
}

impl RenderTarget for Target {
    type Frame = TargetFrame;

    /// Keeps the texture if it has the right size already.
    fn resize(&mut self, device: &Device, width: u32, height: u32) {
        if [self.width(), self.height()] != [width, height] {
            *self = Self::new(device, [width, height]);
        }
    }

    fn format(&self) -> TextureFormat {
        Self::FORMAT
    }

    fn width(&self) -> u32 {
        self.0.width()
    }

    fn height(&self) -> u32 {
        self.0.height()
    }

    fn get_next_texture(&mut self) -> Option<Self::Frame> {
        Some(TargetFrame(self.0.create_view(&TextureViewDescriptor::default())))
    }

    fn submit<I: IntoIterator<Item = CommandBuffer>>(
        &self,
        _: &Device,
        queue: &Queue,
        commands: I,
        _: Self::Frame,
    ) -> Option<SubmissionIndex> {
        queue.submit(commands)
    }
}

/// What Ruffle draws a movie on. It keeps what the movie shows until somebody looks.
pub struct Sheet {
    backend: WgpuRenderBackend<Target>,
    /// What the movie shows now, and the color behind it.
    shown: (Color, CommandList),
    /// Parts of the movie that it keeps as pictures of their own, and that have to be drawn again before the movie.
    parts: Vec<BitmapCacheEntry>,
    /// Whether the picture has something else than what the movie shows.
    is_outdated: bool,
    /// Whether the textures are still there that were needed on the way to the picture.
    has_scratch: bool,
    version: u64,
}

impl fmt::Debug for Sheet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Sheet").field("version", &self.version).finish_non_exhaustive()
    }
}

impl Sheet {
    /// An empty one with this size in pixels. What the card cannot do becomes the next that it can.
    pub fn new(canvas: &Canvas, size: [u32; 2]) -> Result<Self, Box<dyn StdError>> {
        let Canvas(descriptors) = canvas;
        let size = size.map(|pixels| pixels.clamp(1, descriptors.limits.max_texture_dimension_2d));
        let target = Target::new(&descriptors.device, size);
        Ok(Self {
            backend: WgpuRenderBackend::new(Arc::clone(descriptors), target)?,
            shown: (Color::from_rgba(0), CommandList::new()),
            parts: Vec::new(),
            is_outdated: true,
            has_scratch: false,
            version: 0,
        })
    }

    /// The picture of the movie, after drawing what is new.
    pub fn look(&mut self) -> Drawn {
        if self.is_outdated {
            let (background, commands) = self.shown.clone();
            self.backend.submit_frame(background, commands, mem::take(&mut self.parts));
            self.is_outdated = false;
            self.has_scratch = true;
            self.version += 1;
        } else if self.has_scratch {
            // These are several times as large as the picture. A movie that stands still does not need them.
            let size = self.backend.viewport_dimensions();
            self.backend.set_viewport_dimensions(size);
            self.has_scratch = false;
        }
        Drawn { image: self.backend.target().0.clone(), version: self.version }
    }

    /// The one that a movie is drawn on, if it is.
    pub fn of(renderer: &mut dyn RenderBackend) -> Option<&mut Self> {
        <dyn Any>::downcast_mut(renderer)
    }
}

/// Leaves out what is clear, so that a movie that only changes such things is not drawn again. Some of the game's menus
/// make the same clear shape anew in each frame.
fn without_clear(mut commands: CommandList) -> CommandList {
    // The shapes of a mask count, whatever color they have.
    let mut is_mask = false;
    commands.commands.retain_mut(|command| {
        let transform = match command {
            Command::PushMask | Command::DeactivateMask => {
                is_mask = true;
                return true;
            }
            Command::ActivateMask | Command::PopMask => {
                is_mask = false;
                return true;
            }
            Command::Blend(commands, _) => {
                *commands = without_clear(mem::take(commands));
                return true;
            }
            Command::RenderAlphaMask { maskee_commands: commands, .. } => {
                *commands = without_clear(mem::take(commands));
                return true;
            }
            Command::RenderShape { transform, .. } | Command::RenderBitmap { transform, .. } => transform,
            Command::RenderStage3D { .. }
            | Command::DrawRect { .. }
            | Command::DrawLine { .. }
            | Command::DrawLineRect { .. } => return true,
        };
        let colors = &transform.color_transform;
        is_mask || colors.a_multiply != Fixed8::ZERO || colors.a_add > 0
    });
    commands
}

/// Whether two lists draw the same, if nothing that they use has changed.
fn draw_the_same(one: &CommandList, other: &CommandList) -> bool {
    one.commands.len() == other.commands.len()
        && one.commands.iter().zip(&other.commands).all(|(one, other)| draws_the_same(one, other))
}

fn draws_the_same(one: &Command, other: &Command) -> bool {
    match (one, other) {
        (
            Command::RenderBitmap { bitmap, transform, smoothing, pixel_snapping, region },
            Command::RenderBitmap {
                bitmap: other_bitmap,
                transform: other_transform,
                smoothing: other_smoothing,
                pixel_snapping: other_snapping,
                region: other_region,
            },
        ) => {
            bitmap == other_bitmap
                && transform == other_transform
                && smoothing == other_smoothing
                && pixel_snapping == other_snapping
                && region == other_region
        }
        (
            Command::RenderShape { shape, transform },
            Command::RenderShape { shape: other_shape, transform: other_transform },
        ) => Arc::ptr_eq(&shape.0, &other_shape.0) && transform == other_transform,
        (
            Command::RenderAlphaMask { maskee_commands, mask_commands },
            Command::RenderAlphaMask { maskee_commands: other_maskee, mask_commands: other_mask },
        ) => draw_the_same(maskee_commands, other_maskee) && draw_the_same(mask_commands, other_mask),
        (Command::DrawRect { color, matrix }, Command::DrawRect { color: other_color, matrix: other_matrix })
        | (Command::DrawLine { color, matrix }, Command::DrawLine { color: other_color, matrix: other_matrix })
        | (
            Command::DrawLineRect { color, matrix },
            Command::DrawLineRect { color: other_color, matrix: other_matrix },
        ) => color == other_color && matrix == other_matrix,
        (Command::PushMask, Command::PushMask)
        | (Command::ActivateMask, Command::ActivateMask)
        | (Command::DeactivateMask, Command::DeactivateMask)
        | (Command::PopMask, Command::PopMask) => true,
        (
            Command::Blend(commands, RenderBlendMode::Builtin(mode)),
            Command::Blend(other_commands, RenderBlendMode::Builtin(other_mode)),
        ) => mode == other_mode && draw_the_same(commands, other_commands),
        // Scripts can change what a shader or a scene in space draws, and nobody says so here.
        _ => false,
    }
}

impl RenderBackend for Sheet {
    fn viewport_dimensions(&self) -> ViewportDimensions {
        self.backend.viewport_dimensions()
    }

    fn set_viewport_dimensions(&mut self, dimensions: ViewportDimensions) {
        self.backend.set_viewport_dimensions(dimensions);
        self.is_outdated = true;
    }

    fn register_shape(&mut self, shape: DistilledShape, bitmap_source: &dyn BitmapSource) -> ShapeHandle {
        self.backend.register_shape(shape, bitmap_source)
    }

    fn register_shape_with_scale(
        &mut self,
        shape: DistilledShape,
        bitmap_source: &dyn BitmapSource,
        scale: f32,
    ) -> ShapeHandle {
        self.backend.register_shape_with_scale(shape, bitmap_source, scale)
    }

    fn render_offscreen(
        &mut self,
        handle: BitmapHandle,
        commands: CommandList,
        quality: StageQuality,
        bounds: PixelRegion,
    ) -> Option<Box<dyn SyncHandle>> {
        self.is_outdated = true;
        self.backend.render_offscreen(handle, commands, quality, bounds)
    }

    fn apply_filter(
        &mut self,
        source: BitmapHandle,
        source_point: (u32, u32),
        source_size: (u32, u32),
        destination: BitmapHandle,
        destination_point: (i32, i32),
        filter: Filter,
    ) -> Option<Box<dyn SyncHandle>> {
        self.is_outdated = true;
        self.backend.apply_filter(source, source_point, source_size, destination, destination_point, filter)
    }

    fn is_filter_supported(&self, filter: &Filter) -> bool {
        self.backend.is_filter_supported(filter)
    }

    fn is_offscreen_supported(&self) -> bool {
        self.backend.is_offscreen_supported()
    }

    /// Only takes down what the movie shows.
    fn submit_frame(&mut self, background: Color, commands: CommandList, parts: Vec<BitmapCacheEntry>) {
        let commands = without_clear(commands);
        let (old_background, old_commands) = &self.shown;
        if !parts.is_empty() || background != *old_background || !draw_the_same(&commands, old_commands) {
            self.is_outdated = true;
        }
        self.shown = (background, commands);
        for part in parts {
            // Nobody has looked since, so the older picture of the same part is not needed any more. But what comes
            // later may show what came before, so the newer one goes to the end.
            self.parts.retain(|older| older.handle != part.handle);
            self.parts.push(part);
        }
    }

    fn create_empty_texture(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<BitmapHandle, Error> {
        self.backend.create_empty_texture(width, height)
    }

    fn register_bitmap(&mut self, bitmap: Bitmap<'_>) -> Result<BitmapHandle, Error> {
        self.backend.register_bitmap(bitmap)
    }

    fn update_texture(&mut self, handle: &BitmapHandle, bitmap: Bitmap<'_>, region: PixelRegion) -> Result<(), Error> {
        self.is_outdated = true;
        self.backend.update_texture(handle, bitmap, region)
    }

    fn create_context3d(&mut self, profile: Context3DProfile) -> Result<Box<dyn Context3D>, Error> {
        self.backend.create_context3d(profile)
    }

    fn debug_info(&self) -> Cow<'static, str> {
        self.backend.debug_info()
    }

    fn name(&self) -> &'static str {
        self.backend.name()
    }

    fn set_quality(&mut self, quality: StageQuality) {
        self.is_outdated = true;
        self.backend.set_quality(quality);
    }

    fn compile_pixelbender_shader(&mut self, shader: PixelBenderShader) -> Result<PixelBenderShaderHandle, Error> {
        self.backend.compile_pixelbender_shader(shader)
    }

    fn run_pixelbender_shader(
        &mut self,
        handle: PixelBenderShaderHandle,
        arguments: &[PixelBenderShaderArgument<'_>],
        target: &PixelBenderTarget,
    ) -> Result<PixelBenderOutput, Error> {
        self.is_outdated = true;
        self.backend.run_pixelbender_shader(handle, arguments, target)
    }

    fn resolve_sync_handle(&mut self, handle: Box<dyn SyncHandle>, with_rgba: RgbaBufRead) -> Result<(), Error> {
        self.backend.resolve_sync_handle(handle, with_rgba)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use ruffle_core::swf::{BlendMode, ColorTransform};
    use ruffle_render::{
        backend::ShapeHandleImpl,
        bitmap::{BitmapFormat, PixelSnapping},
        matrix::Matrix,
        transform::Transform,
    };

    use wgpu::{
        Backends, BufferDescriptor, BufferUsages, COPY_BYTES_PER_ROW_ALIGNMENT, CommandEncoderDescriptor,
        DeviceDescriptor, DeviceType, InstanceDescriptor, MapMode, PollType, TexelCopyBufferInfo,
        TexelCopyBufferLayout,
    };

    use super::*;

    #[derive(Debug)]
    struct Shape;

    impl ShapeHandleImpl for Shape {}

    fn shape() -> ShapeHandle {
        ShapeHandle(Arc::new(Shape))
    }

    /// Draws a shape to the right, more or less solid.
    fn at(shape: &ShapeHandle, right: f32, alpha: f32) -> Command {
        let color_transform = ColorTransform { a_multiply: Fixed8::from_f32(alpha), ..ColorTransform::IDENTITY };
        let matrix = Matrix { a: right, ..Matrix::IDENTITY };
        Command::RenderShape {
            shape: shape.clone(),
            transform: Transform { matrix, color_transform, ..Transform::default() },
        }
    }

    fn list(commands: impl Into<Vec<Command>>) -> CommandList {
        let mut list = CommandList::new();
        list.commands = commands.into();
        list
    }

    #[test]
    fn each_difference_counts() {
        let (shape, other) = (shape(), shape());
        let blend = |mode, command| Command::Blend(list([command]), RenderBlendMode::Builtin(mode));
        let first = || list([at(&shape, 1.0, 1.0), blend(BlendMode::Add, at(&shape, 1.0, 1.0)), Command::PopMask]);
        assert!(draw_the_same(&first(), &first()));
        let add = BlendMode::Add;
        for changed in [
            [at(&other, 1.0, 1.0), blend(add, at(&shape, 1.0, 1.0)), Command::PopMask],
            [at(&shape, 2.0, 1.0), blend(add, at(&shape, 1.0, 1.0)), Command::PopMask],
            [at(&shape, 1.0, 0.5), blend(add, at(&shape, 1.0, 1.0)), Command::PopMask],
            [at(&shape, 1.0, 1.0), blend(BlendMode::Screen, at(&shape, 1.0, 1.0)), Command::PopMask],
            [at(&shape, 1.0, 1.0), blend(add, at(&shape, 2.0, 1.0)), Command::PopMask],
            [at(&shape, 1.0, 1.0), blend(add, at(&shape, 1.0, 1.0)), Command::PushMask],
        ] {
            assert!(!draw_the_same(&first(), &list(changed.clone())), "{changed:?}");
        }
        let mut longer = first();
        longer.commands.push(Command::PushMask);
        assert!(!draw_the_same(&first(), &longer));
    }

    #[test]
    fn clear_shapes_only_count_in_masks() {
        let shape = shape();
        let (clear, solid) = (|| at(&shape, 1.0, 0.0), || at(&shape, 1.0, 1.0));
        let blend = |commands: Vec<Command>| Command::Blend(list(commands), RenderBlendMode::Builtin(BlendMode::Add));
        let (push, activate, deactivate, pop) =
            (Command::PushMask, Command::ActivateMask, Command::DeactivateMask, Command::PopMask);
        let shown = list([
            clear(),
            push.clone(),
            clear(),
            activate.clone(),
            clear(),
            solid(),
            deactivate.clone(),
            clear(),
            pop.clone(),
            clear(),
            blend(vec![solid(), clear()]),
        ]);
        let expected = list([push, clear(), activate, solid(), deactivate, clear(), pop, blend(vec![solid()])]);
        assert!(draw_the_same(&without_clear(shown), &expected));
    }
    /// A canvas on the processor.
    fn canvas() -> Canvas {
        fn wait<T>(future: impl Future<Output = T>) -> T {
            let mut future = pin!(future);
            loop {
                if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                    return value;
                }
            }
        }
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
        let is_processor = |adapter: &&Adapter| adapter.get_info().device_type == DeviceType::Cpu;
        let adapter = adapters.iter().find(is_processor).expect("no llvmpipe");
        let descriptor = DeviceDescriptor { required_limits: adapter.limits(), ..DeviceDescriptor::default() };
        let (device, queue) = wait(adapter.request_device(&descriptor)).unwrap();
        Canvas::new(&instance, adapter, &device, &queue)
    }

    /// The color of the first pixel, and the version.
    fn look(canvas: &Canvas, sheet: &mut Sheet) -> ([u8; 4], u64) {
        let Descriptors { device, queue, .. } = &*canvas.0;
        let Drawn { image, version } = sheet.look();
        let size = u64::from(COPY_BYTES_PER_ROW_ALIGNMENT);
        let usage = BufferUsages::MAP_READ | BufferUsages::COPY_DST;
        let buffer = device.create_buffer(&BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let layout = TexelCopyBufferLayout::default();
        let pixel = Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
        commands.copy_texture_to_buffer(image.as_image_copy(), TexelCopyBufferInfo { buffer: &buffer, layout }, pixel);
        queue.submit([commands.finish()]);
        buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        (*bytes.first_chunk().unwrap(), version)
    }

    #[test]
    #[ignore = "needs a driver for Vulkan"]
    fn pictures_within_a_movie_stay_up_to_date() {
        const SIDE: u32 = 4;
        const RED: [u8; 4] = [255, 0, 0, 255];
        const GREEN: [u8; 4] = [0, 255, 0, 255];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        let canvas = canvas();
        let mut sheet = Sheet::new(&canvas, [SIDE; 2]).unwrap();
        let all = PixelRegion::for_whole_size(SIDE, SIDE);
        let filled = |color: [u8; 4]| Bitmap::new(SIDE, SIDE, BitmapFormat::Rgba, color.repeat(16));
        let show = |bitmap: &BitmapHandle| {
            list([Command::RenderBitmap {
                bitmap: bitmap.clone(),
                transform: Transform::default(),
                smoothing: false,
                pixel_snapping: PixelSnapping::Never,
                region: all,
            }])
        };
        let clear = Color::from_rgba(0);

        let bitmap = sheet.register_bitmap(filled(RED)).unwrap();
        sheet.submit_frame(clear, show(&bitmap), Vec::new());
        assert_eq!(look(&canvas, &mut sheet), (RED, 1));
        sheet.submit_frame(clear, show(&bitmap), Vec::new());
        assert_eq!(look(&canvas, &mut sheet), (RED, 1));
        // The movie still shows the same one, which has other pixels now.
        sheet.update_texture(&bitmap, filled(GREEN), all).unwrap();
        sheet.submit_frame(clear, show(&bitmap), Vec::new());
        assert_eq!(look(&canvas, &mut sheet), (GREEN, 2));

        let part = sheet.create_empty_texture(NonZeroU32::MIN, NonZeroU32::MIN).unwrap();
        let entry = |color: [u8; 4]| {
            let [red, green, blue, alpha] = color;
            BitmapCacheEntry {
                handle: part.clone(),
                commands: CommandList::new(),
                clear: Color { r: red, g: green, b: blue, a: alpha },
                filters: Vec::new(),
            }
        };
        // Nobody looks at the first two frames. The last time that the part was drawn counts.
        sheet.submit_frame(clear, show(&part), vec![entry(RED)]);
        sheet.submit_frame(clear, show(&part), vec![entry(BLUE)]);
        sheet.submit_frame(clear, show(&part), Vec::new());
        assert_eq!(look(&canvas, &mut sheet), (BLUE, 3));
        sheet.submit_frame(clear, show(&part), vec![entry(RED)]);
        assert_eq!(look(&canvas, &mut sheet), (RED, 4));
    }
}
