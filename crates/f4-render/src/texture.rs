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

/// How many steps a table of colors has for red, green and blue.
const STEPS: u32 = 16;

/// The colors of a table from a file, with red, green, blue and an unused number each: red changes first, then green. In
/// the file, the squares for the steps of blue are next to each other. Nothing if the file has another size.
pub fn table_colors(texture: &Texture) -> Option<Vec<[u8; 4]>> {
    let is_table = (texture.width, texture.height, texture.format) == (STEPS * STEPS, STEPS, Format::Bgra8);
    let pixels = is_table.then(|| texture.level(0, 0).as_chunks().0)?;
    let places = (0..STEPS).flat_map(|blue| (0..STEPS).map(move |green| (green * STEPS + blue) * STEPS));
    let rows = places.flat_map(|start| &pixels[start as usize..][..STEPS as usize]);
    Some(rows.map(|&[blue, green, red, _]| [red, green, blue, 0]).collect())
}

/// The colors of a table that changes nothing.
pub fn plain_colors() -> Vec<[u8; 4]> {
    let steps = || (0..=u8::MAX).step_by(usize::from(u8::MAX) / (STEPS as usize - 1));
    let greens = move |blue| steps().flat_map(move |green| steps().map(move |red| [red, green, blue, u8::MAX]));
    steps().flat_map(greens).collect()
}

/// Puts a table on the graphics card that has another color for each color. Without a file, or with one that is no such
/// table, colors stay as they are.
pub fn color_table(device: &Device, queue: &Queue, texture: Option<&Texture>) -> TextureView {
    let colors = texture.and_then(table_colors).unwrap_or_else(plain_colors);
    let descriptor = TextureDescriptor {
        label: None,
        size: Extent3d { width: STEPS, height: STEPS, depth_or_array_layers: STEPS },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D3,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    let on_card =
        device.create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, colors.as_flattened());
    on_card.create_view(&TextureViewDescriptor::default())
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
