//! Makes the map from where the surfaces face that the camera sees.
//!
//! The colors of things are not on the map. It shows how much they face to the right and to the top, and light lines where
//! that changes. It is the clearer the darker it is, and quite clear around its edges and where the player has not been.

use f4_formats::shader::ShaderGroup;
use f4_render::{
    Features,
    shader::{BindingKind, Error, Program, Result, Stage, Translation, translate},
    surface::Look,
};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt},
    *,
};

use super::{Camera, Darkness};

/// What the picture consists of. The last part says how solid it is.
pub const PICTURE_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// What the image with the darkness consists of, which is as in the original.
const DARKNESS_FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;

/// Draws [`Darkness`] black, as solid as the player has seen it. So the image stays bright where they have not been.
const DARKNESS: &str = "\
struct Corner { @builtin(position) position: vec4<f32>, @location(0) seen: f32 }
@vertex fn corner(@location(0) place: vec2<f32>, @location(1) seen: f32) -> Corner {
    return Corner(vec4<f32>(place, 0.0, 1.0), seen);
}
@fragment fn pixel(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, corner.seen);
}";

/// One triangle that covers the whole picture. It tells where in the picture a pixel is, from 0 to 1.
const TRIANGLE: &str = "\
struct Corner { @builtin(position) position: vec4<f32>, @location(1) place: vec4<f32> }
@vertex fn main(@builtin(vertex_index) corner: u32) -> Corner {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    return Corner(vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), vec4<f32>(place, 0.0, 1.0));
}";

/// Whether something in a [`CellPart`](super::CellPart) is on the map. `radius` is that of the sphere around its mesh,
/// before it is made larger or smaller for its place.
///
/// Small things are not. Neither is what one sees through, unless it lies on another surface.
pub fn is_on_map(look: &Look, radius: f32) -> bool {
    const LEAST: f32 = 100.0;
    if radius < LEAST || look.features.contains(Features::HIDE_ON_LOCAL_MAP) {
        return false;
    }
    let is_flat = look.features.intersects(Features::DECAL | Features::DYNAMIC_DECAL);
    let is_clear = look.blend.is_some() || look.alpha == 0.0;
    is_flat || !is_clear
}

/// Makes pictures of the local map.
///
/// [`GeometryPass`](f4_render::geometry_pass::GeometryPass) has to draw what is on the map first, with [`Camera::view`].
pub struct PicturePass {
    device: Device,
    darkness: RenderPipeline,
    last: RenderPipeline,
    layout: BindGroupLayout,
    translation: Translation,
    sampler: Sampler,
}

impl PicturePass {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If the shader for the map is missing or cannot be translated.
    pub fn new(device: &Device, groups: &[ShaderGroup<'_>]) -> Result<Self> {
        /// The next one is for the app on a phone.
        const LOCAL_MAP: usize = 96;
        let shader = groups.get(LOCAL_MAP).and_then(|group| group.pixel.first());
        let shader = shader.ok_or_else(|| Error::Unsupported("a package without the local map".into()))?;
        let translation = translate(&Program::read(shader.code)?, 0)?;
        let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(Stage::Pixel)).collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let last = {
            let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
                bind_group_layouts: &[None, Some(&layout)],
                ..PipelineLayoutDescriptor::default()
            });
            let target = ColorTargetState { format: PICTURE_FORMAT, blend: None, write_mask: ColorWrites::ALL };
            pipeline(device, Some(&layout), (TRIANGLE, &[]), (&translation.source, target))
        };
        let darkness = {
            let attributes = vertex_attr_array![0 => Float32x2, 1 => Float32];
            let corners = VertexBufferLayout {
                array_stride: (CORNER_NUMBERS * size_of::<f32>()) as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: &attributes,
            };
            let blend = Some(BlendState::ALPHA_BLENDING);
            let target = ColorTargetState { format: DARKNESS_FORMAT, blend, write_mask: ColorWrites::ALL };
            pipeline(device, None, (DARKNESS, &[Some(corners)]), (DARKNESS, target))
        };
        let sampler = device.create_sampler(&SamplerDescriptor::default());
        Ok(Self { device: device.clone(), darkness, last, layout, translation, sampler })
    }

    /// Makes a picture as large as `normals`, which is the second one of the
    /// [`Targets`](f4_render::geometry_pass::Targets). `darkness` is that over all cells that are loaded.
    ///
    /// # Errors
    ///
    /// If the shader wants something that there is not.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        normals: &Texture,
        camera: &Camera,
        darkness: &[Darkness],
    ) -> Result<Texture> {
        let size = normals.size();
        let dark = self.image(size, DARKNESS_FORMAT);
        self.draw_darkness(&mut begin(commands, &dark, Color::WHITE), camera, darkness);

        let picture = self.image(size, PICTURE_FORMAT);
        let group = self.resources(normals, &dark)?;
        let mut pass = begin(commands, &picture, Color::TRANSPARENT);
        pass.set_pipeline(&self.last);
        pass.set_bind_group(1, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        Ok(picture)
    }

    fn draw_darkness(&self, pass: &mut RenderPass<'_>, camera: &Camera, darkness: &[Darkness]) {
        let (view, position) = (camera.view().combined(), camera.place().translation);
        pass.set_pipeline(&self.darkness);
        for Darkness { corners, triangles } in darkness.iter().filter(|darkness| !darkness.triangles.is_empty()) {
            let corners = corners.iter().flat_map(|corner| {
                let place = view.project_point3(corner.place.extend(0.0) - position);
                let numbers: [f32; CORNER_NUMBERS] = [place.x, place.y, corner.seen];
                numbers.map(f32::to_ne_bytes)
            });
            let triangles = triangles.as_flattened();
            let corners = self.buffer(corners.flatten().collect(), BufferUsages::VERTEX);
            let indices = triangles.iter().flat_map(|index| index.to_ne_bytes()).collect();
            pass.set_vertex_buffer(0, corners.slice(..));
            pass.set_index_buffer(self.buffer(indices, BufferUsages::INDEX).slice(..), IndexFormat::Uint16);
            pass.draw_indexed(0..triangles.len() as u32, 0, 0..1);
        }
    }

    /// What the last shader gets.
    fn resources(&self, normals: &Texture, dark: &Texture) -> Result<BindGroup> {
        /// The places of both images in the shader.
        const DARK: u32 = 0;
        const NORMALS: u32 = 2;
        let pixel = [normals.width(), normals.height()].map(|pixels| 1.0 / pixels as f32);
        let constants = [pixel[0], pixel[1], 0.0, 0.0].into_iter().flat_map(f32::to_ne_bytes).collect();
        let constants = self.buffer(constants, BufferUsages::UNIFORM);
        let [dark, normals] = [dark, normals].map(|image| image.create_view(&TextureViewDescriptor::default()));
        let entries = self.translation.bindings.iter().map(|binding| {
            let resource = match (binding.kind, binding.slot) {
                (BindingKind::Constants(1), _) => constants.as_entire_binding(),
                (BindingKind::Texture { .. }, DARK) => BindingResource::TextureView(&dark),
                (BindingKind::Texture { .. }, NORMALS) => BindingResource::TextureView(&normals),
                (BindingKind::Sampler { .. }, _) => BindingResource::Sampler(&self.sampler),
                (kind, slot) => return Err(Error::Unsupported(format!("a local map with {kind:?} in {slot}"))),
            };
            Ok(BindGroupEntry { binding: binding.number, resource })
        });
        let entries = entries.collect::<Result<Vec<_>>>()?;
        Ok(self.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.layout, entries: &entries }))
    }

    fn buffer(&self, contents: Vec<u8>, usage: BufferUsages) -> Buffer {
        self.device.create_buffer_init(&BufferInitDescriptor { label: None, contents: &contents, usage })
    }

    fn image(&self, size: Extent3d, format: TextureFormat) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }
}

/// How many numbers the shader gets for a corner of the darkness.
const CORNER_NUMBERS: usize = 3;

/// A pipeline of shaders for corners and for pixels, without depth.
fn pipeline(
    device: &Device,
    layout: Option<&PipelineLayout>,
    (corners, buffers): (&str, &[Option<VertexBufferLayout<'_>>]),
    (pixels, target): (&str, ColorTargetState),
) -> RenderPipeline {
    let module = |source: &str| {
        device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(source.into()) })
    };
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout,
        vertex: VertexState {
            module: &module(corners),
            entry_point: None,
            compilation_options: PipelineCompilationOptions::default(),
            buffers,
        },
        fragment: Some(FragmentState {
            module: &module(pixels),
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
}

/// Starts to draw into an image that has one color at first.
fn begin<'a>(commands: &'a mut CommandEncoder, image: &Texture, color: Color) -> RenderPass<'a> {
    commands.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &image.create_view(&TextureViewDescriptor::default()),
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Clear(color), store: StoreOp::Store },
        })],
        ..RenderPassDescriptor::default()
    })
}

#[cfg(test)]
mod tests {
    use f4_formats::material::{Blend, Surface};

    use super::*;

    #[test]
    fn small_and_clear_things_are_not_on_the_map() {
        let surface = Surface::read(b"{}").unwrap();
        let wall = || Look::new(Features::empty(), &surface);
        assert!(is_on_map(&wall(), 100.0));
        assert!(!is_on_map(&wall(), 99.0));
        let mut window = Look { blend: Some(Blend { source: 6, destination: 7 }), ..wall() };
        assert!(!is_on_map(&window, 500.0));
        window.features = Features::DECAL;
        assert!(is_on_map(&window, 500.0));
        assert!(!is_on_map(&Look { features: Features::HIDE_ON_LOCAL_MAP, ..wall() }, 500.0));
    }
}
