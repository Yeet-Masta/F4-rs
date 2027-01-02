//! Draws the reflections that bright lights make in the lens of a camera.
//!
//! A row of 16 pixels says how much one sees of up to 16 lights. Its four parts are from the last four pictures, and count
//! together: so a flare fades when something comes before its light.

use f4_core::settings::settings;
use f4_formats::shader::ShaderGroup;
use glam::{Vec2, Vec3};
use wgpu::*;

use super::screens::shapes::{Given, SQUARE, ShapePass};
use crate::{FrameBuffer, View, geometry_pass::depth_view, light::LIGHT_FORMAT, shader::Result};

settings! {
    /// Which lights make flares.
    pub struct FlareLook {
        /// Whether any does.
        is_on: bool = Preferences("bLensFlare:ImageSpace", true),
        /// Over what distance flares of lamps fade, in game units.
        fading: f32 = Ini("fLensFlareFalloffRange:ImageSpace", 256.0),
    }
}

/// The reflections of one light, from its record `LENS`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flare {
    /// How much the color of the light counts.
    pub color_influence: f32,
    /// How often the radius of a lamp one can be away before its flare begins to fade.
    pub reach: f32,
    /// The pictures.
    pub sprites: Vec<Sprite>,
}

/// One picture of a [`Flare`].
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    /// What it looks like.
    pub texture: TextureView,
    /// Its color.
    pub tint: [f32; 3],
    /// Its width and height, where the height of the whole picture is 1.
    pub size: [f32; 2],
    /// Where it is on the line from the light through the middle of the picture: 0 at the light, 0.5 in the middle.
    pub position: f32,
    /// How fast it fades when one does not look at the light, from 0 to 1.
    pub angular_fade: f32,
    /// How bright it is.
    pub strength: f32,
    /// What else it does.
    pub habits: Habits,
}

/// What a [`Sprite`] does when the light moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Habits {
    /// It turns so that it points to the middle of the picture.
    pub turns: bool,
    /// It gets smaller when one sees less of the light.
    pub shrinks: bool,
}

impl Habits {
    /// From the number in the record.
    pub fn from_bits(bits: u32) -> Self {
        Self { turns: bits & 1 != 0, shrinks: bits & 2 != 0 }
    }
}

/// A light that makes a flare.
#[derive(Clone, Copy, Debug)]
pub struct FlareLight<'a> {
    /// Its color. Each part goes from 0 to 1.
    pub color: Vec3,
    /// Its flare.
    pub flare: &'a Flare,
    /// Where it comes from.
    pub origin: Origin,
}

/// Where a [`FlareLight`] comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    /// The sun in the sky.
    Sun {
        /// Where it is, seen from the camera.
        place: Vec3,
        /// How much of it one sees through clouds.
        strength: f32,
        /// Another color by which its flares are multiplied, from the weather.
        sky_color: Vec3,
    },
    /// A lamp.
    Lamp {
        /// Something that only this lamp has, in all pictures.
        key: u64,
        /// Where it is in the world.
        place: Vec3,
        /// How far its light goes.
        radius: f32,
        /// Where it shines, if not to all sides.
        beam: Option<Beam>,
    },
}

/// The beam of a lamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// Where it goes, with length 1.
    pub direction: Vec3,
    /// The cosine of the angle between its middle and its border. At the border there is no flare any more.
    pub border: f32,
}

/// How many lights have a place in the row. The game has one more, but never gives it away.
const PLACES: usize = 15;
/// How many pixels the row has.
const ROW: u32 = 16;
/// How many of the last pictures count for how much one sees of a light.
const PICTURES: usize = 4;

/// Where a light is in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// To the right and up, from 0 to 1.
    pub place: Vec2,
    /// Its depth, which is 1 for the sun.
    pub depth: f32,
    /// How much one looks at it: the cosine of the angle between it and the middle of the picture.
    pub alignment: f32,
    /// How strong its flare is by its distance, from 0 to 1.
    pub strength: f32,
}

impl FlareLight<'_> {
    /// Where it is in the picture, unless it is behind the camera or too far away.
    pub fn shown(&self, view: &View, look: &FlareLook) -> Option<Shown> {
        let away = match self.origin {
            Origin::Sun { place, .. } => place,
            Origin::Lamp { place, .. } => place - view.position,
        };
        let seen = view.combined() * away.extend(1.0);
        let distance = away.length();
        let alignment = (away / distance).dot(view.view.row(2).truncate());
        let (depth, strength) = match self.origin {
            Origin::Sun { strength, .. } => (1.0, strength),
            Origin::Lamp { radius, .. } => {
                let beyond = distance - radius * self.flare.reach;
                (seen.z / seen.w, 1.0 - (beyond / look.fading).clamp(0.0, 1.0))
            }
        };
        let place = Vec2::new(seen.x, seen.y) / seen.w * 0.5 + 0.5;
        (alignment > 0.0 && strength > 0.0).then_some(Shown { place, depth, alignment, strength })
    }

    /// How strong the flare is as one is in the beam of the light, from 0 to 1.
    fn in_beam(&self, view: &View) -> f32 {
        let Origin::Lamp { place, beam: Some(Beam { direction, border }), .. } = self.origin else { return 1.0 };
        let from_light = (view.position - place).normalize();
        let [middle, border] = [from_light.dot(direction), border].map(|cosine| cosine.clamp(0.0, 1.0));
        if border < 1.0 { 1.0 - ((1.0 - middle) / (1.0 - border)).clamp(0.0, 1.0) } else { 1.0 }
    }

    /// The color by which those of its pictures are multiplied.
    fn tint(&self) -> Vec3 {
        let own = Vec3::ONE.lerp(self.color, self.flare.color_influence);
        match self.origin {
            Origin::Sun { sky_color, .. } => own * sky_color,
            Origin::Lamp { .. } => own,
        }
    }

    fn key(&self) -> Key {
        match self.origin {
            Origin::Sun { .. } => Key::Sun,
            Origin::Lamp { key, .. } => Key::Lamp(key),
        }
    }
}

/// The constants for the shaders that draw one picture of a flare, in the order in which the shaders have them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteConstants {
    /// For corners: how to turn and scale a square, and where the light and the picture are.
    pub corners: [[f32; 4]; 2],
    /// For pixels: the color, the place of the light in the row, and how much each part there counts.
    pub pixels: [[f32; 4]; 3],
}

/// The constants for one picture of a flare. `aspect` is the width of the whole picture divided by its height, and `seen`
/// the place of the light in the row and how much each of its parts counts.
pub fn sprite(
    light: &FlareLight<'_>,
    sprite: &Sprite,
    shown: &Shown,
    view: &View,
    aspect: f32,
    (place, counts): (usize, [f32; PICTURES]),
) -> SpriteConstants {
    /// What the fading is relative to.
    const STEEPEST: f32 = 255.0;
    let Shown { place: on_screen, depth, alignment, strength } = *shown;
    let Habits { turns, shrinks } = sprite.habits;
    let from_middle = on_screen - 0.5;
    let angle = if turns { (from_middle.y / aspect).atan2(from_middle.x) } else { 0.0 };
    let (sine, cosine) = angle.sin_cos();
    let [width, height] = sprite.size;
    let fading = alignment.powf(STEEPEST.powf(sprite.angular_fade) - 1.0);
    let strength = sprite.strength * fading * strength * light.in_beam(view);
    let color = Vec3::from(sprite.tint) * light.tint() * strength;
    SpriteConstants {
        corners: [
            [width * cosine / aspect, width * sine, -height * sine / aspect, height * cosine],
            [on_screen.x, on_screen.y, depth, 1.0 - sprite.position * 2.0],
        ],
        pixels: [color.extend(f32::from(u8::from(shrinks))).to_array(), [place as f32, 0.0, 0.0, 0.0], counts],
    }
}

/// What a light is known by from picture to picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Sun,
    Lamp(u64),
}

/// A light that has a place in the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placed {
    key: Key,
    place: usize,
    /// For how many pictures in a row it was there.
    pictures: usize,
}

/// Which light has which place in the row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    placed: Vec<Placed>,
    /// Which of the four parts is for this picture.
    part: usize,
}

impl Row {
    /// Gives places to the lights of a picture, in which each of them is at most once. Who was in the last one stays
    /// where it was. New ones get the first free places, and none if there is none.
    ///
    /// The game goes on to draw the flares of those without a place, by what is seen of another light.
    pub fn arrange<'l>(&mut self, lights: impl IntoIterator<Item = &'l FlareLight<'l>>) {
        self.arrange_keys(lights.into_iter().map(FlareLight::key));
    }

    /// The place of a light, and how much each part of the pixel there counts: all pictures the same in which it was there.
    pub fn find(&self, light: &FlareLight<'_>) -> Option<(usize, [f32; PICTURES])> {
        self.find_key(light.key())
    }

    fn arrange_keys(&mut self, lights: impl IntoIterator<Item = Key>) {
        self.part = (self.part + 1) % PICTURES;
        let last = std::mem::take(&mut self.placed);
        let mut new = Vec::new();
        for key in lights {
            match last.iter().find(|placed| placed.key == key) {
                Some(&placed) => self.placed.push(Placed { pictures: placed.pictures + 1, ..placed }),
                None => new.push(key),
            }
        }
        let free = (0..PLACES).filter(|&place| !self.placed.iter().any(|placed| placed.place == place));
        let new: Vec<_> = new.into_iter().zip(free).collect();
        self.placed.extend(new.into_iter().map(|(key, place)| Placed { key, place, pictures: 1 }));
    }

    fn find_key(&self, key: Key) -> Option<(usize, [f32; PICTURES])> {
        let placed = self.placed.iter().find(|placed| placed.key == key)?;
        Some((placed.place, self.counts(placed.pictures)))
    }

    /// How much each part counts for a light that was there for so many pictures.
    fn counts(&self, pictures: usize) -> [f32; PICTURES] {
        let pictures = pictures.min(PICTURES);
        std::array::from_fn(|part| {
            let age = (self.part + PICTURES - part) % PICTURES;
            if age < pictures { 1.0 / pictures as f32 } else { 0.0 }
        })
    }
}

/// Draws flares.
pub struct FlarePass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// Finds out how much one sees of each light, for each part of the row.
    look_for: [ShapePass<'a>; PICTURES],
    sprites: ShapePass<'a>,
    row: Row,
    seen: TextureView,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels and sizes.
    smooth: Sampler,
}

impl<'a> FlarePass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const SPRITES: usize = 150;
        const LOOK_FOR: usize = 154;
        const SEEN_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
        const DEPTH: u32 = 0;
        let look_for = |write_mask| {
            let target = ColorTargetState { format: SEEN_FORMAT, blend: None, write_mask };
            ShapePass::new(device, groups, LOOK_FOR, target, Some(DEPTH))
        };
        let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, ..Default::default() };
        let target = ColorTargetState {
            format: LIGHT_FORMAT,
            blend: Some(BlendState { color: add, alpha: add }),
            write_mask: ColorWrites::COLOR,
        };
        let seen = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: ROW, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: SEEN_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Ok(Self {
            look_for: [
                look_for(ColorWrites::RED)?,
                look_for(ColorWrites::GREEN)?,
                look_for(ColorWrites::BLUE)?,
                look_for(ColorWrites::ALPHA)?,
            ],
            sprites: ShapePass::new(device, groups, SPRITES, target, None)?,
            row: Row::default(),
            seen: seen.create_view(&TextureViewDescriptor::default()),
            point: device.create_sampler(&SamplerDescriptor::default()),
            smooth: device.create_sampler(&SamplerDescriptor {
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..SamplerDescriptor::default()
            }),
            device: device.clone(),
            frame: frame.clone(),
        })
    }

    /// Adds the flares of lights to the light in a picture, after all else in the world is drawn. `depth` is that of the
    /// picture. Each light is in the list once.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &mut self,
        commands: &mut CommandEncoder,
        (image, depth): (&Texture, &Texture),
        view: &View,
        lights: &[FlareLight<'_>],
        look: &FlareLook,
    ) -> Result<()> {
        let shown = lights.iter().filter(|_| look.is_on).filter_map(|light| Some((light, light.shown(view, look)?)));
        let shown: Vec<_> = shown.collect();
        self.row.arrange(shown.iter().map(|&(light, _)| light));
        if shown.is_empty() {
            return Ok(());
        }
        let mut places = [[0.0; 4]; ROW as usize];
        for (light, Shown { place, depth, .. }) in &shown {
            if let Some((index, _)) = self.row.find(light) {
                places[index] = [place.x, 1.0 - place.y, *depth, 1.0];
            }
        }
        let depth = depth_view(depth);
        let mut pass = start(commands, &self.seen);
        let sources = [(0, &depth, &self.point)];
        let (device, frame) = (&self.device, &self.frame);
        self.look_for[self.row.part].draw(
            device,
            frame,
            &mut pass,
            &SQUARE,
            [Given::Numbered(&[]), Given::InOrder(&places)],
            &sources,
            &self.point,
        )?;
        drop(pass);

        let mut pass = start(commands, &image.create_view(&TextureViewDescriptor::default()));
        let aspect = image.width() as f32 / image.height() as f32;
        for (light, shown) in &shown {
            let Some(seen) = self.row.find(light) else { continue };
            for sprite in &light.flare.sprites {
                let SpriteConstants { corners: [square, place], pixels: [color, index, counts] } =
                    self::sprite(light, sprite, shown, view, aspect, seen);
                // The first constant for corners is one that the game gives all shaders for whole pictures.
                let constants = [&[(1, square), (2, place)][..], &[(0, color), (1, index), (2, counts)]];
                let constants = constants.map(Given::Numbered);
                let sources = [(0, &sprite.texture, &self.smooth), (1, &self.seen, &self.point)];
                self.sprites.draw(device, frame, &mut pass, &SQUARE, constants, &sources, &self.point)?;
            }
        }
        Ok(())
    }
}

/// Starts to draw over what is in an image.
fn start<'a>(commands: &'a mut CommandEncoder, view: &TextureView) -> RenderPass<'a> {
    let ops = Operations { load: LoadOp::Load, store: StoreOp::Store };
    commands.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops })],
        ..RenderPassDescriptor::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_keep_their_places() {
        let mut row = Row::default();
        let places = |row: &Row| row.placed.iter().map(|placed| (placed.key, placed.place)).collect::<Vec<_>>();
        let [a, b, c] = [1, 2, 3].map(Key::Lamp);
        row.arrange_keys([Key::Sun, a, b]);
        assert_eq!(places(&row), [(Key::Sun, 0), (a, 1), (b, 2)]);
        row.arrange_keys([c, b]);
        assert_eq!(places(&row), [(b, 2), (c, 0)]);
        assert_eq!(row.find_key(a), None);
        // This is the third picture, and the last two are in the parts before.
        row.arrange_keys([c]);
        assert_eq!(row.find_key(c), Some((0, [0.0, 0.0, 0.5, 0.5])));
    }

    #[test]
    fn there_are_places_for_fifteen() {
        let mut row = Row::default();
        row.arrange_keys((0..20).map(Key::Lamp));
        assert_eq!(row.placed.len(), PLACES);
        assert_eq!(row.find_key(Key::Lamp(14)).map(|(place, _)| place), Some(14));
        assert_eq!(row.find_key(Key::Lamp(15)), None);
    }
}
