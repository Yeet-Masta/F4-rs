//! Puts textures on the graphics card.

use f4_formats::texture::{Format, Texture};
use wgpu::{
    Device, Extent3d, Queue, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor, TextureViewDimension,
    util::{DeviceExt, TextureDataOrder},
};

/// Puts a texture on the graphics card.
///
/// Files do not say whether they contain colors, which graphics cards must convert, or other values. The game knows
/// it from what a texture is used for.
pub fn upload(device: &Device, queue: &Queue, texture: &Texture, has_colors: bool) -> TextureView {
    const SIDES_OF_CUBE: u32 = 6;
    let &Texture { width, height, levels, sides, .. } = texture;
    let format = format(texture.format);
    let descriptor = TextureDescriptor {
        label: None,
        size: Extent3d { width, height, depth_or_array_layers: sides },
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: if has_colors { format.add_srgb_suffix() } else { format },
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    let on_card = device.create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, &texture.data);
    let dimension = if sides == SIDES_OF_CUBE { TextureViewDimension::Cube } else { TextureViewDimension::D2 };
    on_card.create_view(&TextureViewDescriptor { dimension: Some(dimension), ..TextureViewDescriptor::default() })
}

fn format(format: Format) -> TextureFormat {
    match format {
        Format::R8 => TextureFormat::R8Unorm,
        Format::Bgra8 => TextureFormat::Bgra8Unorm,
        Format::Bc1 => TextureFormat::Bc1RgbaUnorm,
        Format::Bc2 => TextureFormat::Bc2RgbaUnorm,
        Format::Bc3 => TextureFormat::Bc3RgbaUnorm,
        Format::Bc5 => TextureFormat::Bc5RgUnorm,
        Format::Bc7 => TextureFormat::Bc7RgbaUnorm,
    }
}
