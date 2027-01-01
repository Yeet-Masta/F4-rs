//! Draws what was collected, with the game's shaders.

use std::mem::replace;

use anyhow::Result;
use f4_core::maths::Transform;
use f4_formats::{
    material::{Common, Surface, Tiling},
    shader::ShaderGroup,
};
use f4_render::{
    Features, Frame, FrameBuffer, Layer, View, draw_layers,
    effect_pass::{self, EffectPass, Prepared, Squares},
    finish_pass::FinishPass,
    forward_pass::{self, ForwardPass},
    geometry_pass::{self, GeometryPass, Object, Targets},
    is_seen,
    light::{LightPass, LightTargets, Lights},
    shadow_pass::Caster,
    sky_pass::{SkyPass, glare_size},
    water_pass::{Water, WaterPass},
};
use f4_scene::{image, visibility::Sight};
use wgpu::{CommandEncoder, CommandEncoderDescriptor, Device, Queue, Texture, TextureView};

use super::{
    card::{Card, Picture},
    clouds::{Cloud, Clouds},
    draw::{ClearLook, EffectLook, Land, SurfaceLook, Thing, Things},
    hidden::{Hidden, LeftOut},
    library::Library,
    scene::Moment,
};

/// The passes of the game with the images that they draw into.
pub struct Canvas<'a> {
    device: Device,
    queue: Queue,
    frame: FrameBuffer,
    /// How much of the last picture walls have hidden.
    pub left_out: LeftOut,
    geometry: GeometryPass<'a>,
    light: LightPass<'a>,
    effect: EffectPass<'a>,
    forward: ForwardPass<'a>,
    sky: SkyPass<'a>,
    water: WaterPass<'a>,
    finish: FinishPass<'a>,
    targets: Targets,
    lit: LightTargets,
}

/// Things that are ready to be drawn.
#[derive(Default)]
pub struct Ready<'a> {
    /// What walls can hide, with the things that it belongs to.
    solid: Vec<(&'a Thing<Surface, SurfaceLook>, Object<'a>)>,
    /// What else there is to draw.
    objects: Vec<Object<'a>>,
    casters: Vec<Caster<'a>>,
}

/// Adds an effect to those that are drawn over the picture or to what is drawn before the light.
fn add_effect<'a>(effect: Option<Prepared<'a>>, layers: &mut Vec<Layer<'a>>, ready: &mut Ready<'a>) {
    match effect {
        Some(Prepared::OnSurface(object)) => ready.objects.push(object),
        Some(Prepared::Over(layer)) => layers.push(layer),
        None => {}
    }
}

/// A picture to draw.
pub struct Shot<'a> {
    pub view: &'a View,
    /// What walls hide, if it is known.
    pub sight: Option<&'a Sight<'a>>,
    pub lights: &'a Lights,
    pub moment: &'a Moment<'a>,
    /// How long waves and clouds have moved.
    pub seconds: f32,
    /// The time since the last picture, in which the eye gets used to another light.
    pub passed: f32,
    /// The particles at this moment.
    pub clouds: &'a Clouds,
    /// The colors that the picture gets in place of its own.
    pub colors: &'a TextureView,
}

impl<'a> Canvas<'a> {
    /// A canvas for pictures of a size. It takes all groups of the game's shaders.
    pub fn new(card: &Card, groups: &'a [ShaderGroup<'a>], [width, height]: [u32; 2]) -> Result<Self> {
        let (device, queue) = (&card.device, &card.queue);
        let frame = &FrameBuffer::new(device);
        let lit = LightTargets::new(device, width, height);
        Ok(Self {
            geometry: GeometryPass::new(device, queue, groups, frame)?,
            light: LightPass::new(device, groups, frame)?,
            effect: EffectPass::new(device, groups, frame)?,
            forward: ForwardPass::new(device, groups, frame)?,
            sky: SkyPass::new(device, queue, groups, frame)?,
            water: WaterPass::new(device, groups, frame, &lit.image)?,
            finish: FinishPass::new(device, groups, frame)?,
            targets: Targets::new(device, width, height),
            lit,
            left_out: LeftOut::default(),
            device: device.clone(),
            queue: queue.clone(),
            frame: frame.clone(),
        })
    }

    /// Changes the size of the pictures.
    pub fn resize(&mut self, [width, height]: [u32; 2]) {
        self.targets = Targets::new(&self.device, width, height);
        self.lit = LightTargets::new(&self.device, width, height);
        self.water.resize(&self.lit.image);
    }

    /// Prepares what does not turn to the camera. This can be drawn from anywhere.
    pub fn prepare<'t>(&mut self, library: &mut Library<'_>, things: &'t Things<'_>) -> Ready<'t> {
        let mut ready = Ready::default();
        for thing in things.solid.iter().filter(|thing| !thing.place.turns()) {
            self.add_solid(library, thing, &thing.place.in_world(), &mut ready);
        }
        for Land { mesh, place, look, technique, textures } in &things.lands {
            let textures = &textures.iter().map(|(slot, texture)| (*slot, texture)).collect::<Vec<_>>();
            let tiling = Tiling { u: true, v: true };
            let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided: false };
            ready.objects.extend(library.drawn(self.geometry.prepare(mesh, &material, [place.into(); 2])));
        }
        ready
    }

    fn add_solid<'t>(
        &mut self,
        library: &mut Library<'_>,
        thing: &'t Thing<Surface, SurfaceLook>,
        place: &Transform,
        ready: &mut Ready<'t>,
    ) {
        let SurfaceLook { technique, look, textures } = &thing.look;
        let Common { tiling, two_sided, alpha_test, .. } = thing.material.common;
        let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
        let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided };
        let pose = thing.pose(place);
        let object = library.drawn(self.geometry.prepare(&thing.mesh, &material, [pose; 2]));
        ready.solid.extend(object.map(|object| (thing, object)));
        let caster = self.light.shadows.prepare(&thing.mesh, &material, alpha_test, pose);
        ready.casters.extend(library.drawn(caster).flatten());
    }

    /// Prepares what is clear or an effect, if the camera sees it.
    fn prepare_layers<'t>(
        &mut self,
        library: &mut Library<'_>,
        things: &'t Things<'_>,
        seen: (&View, &Lights),
        (ready, hidden): (&mut Ready<'t>, &mut Hidden<'_>),
    ) -> Vec<Layer<'t>> {
        let mut layers = Vec::new();
        for thing in &things.clear {
            let place = thing.place.seen_from(seen.0);
            if !is_seen(seen.0, &thing.mesh, thing.pose(&place)) {
                continue;
            }
            if !hidden.shows(thing, &place) {
                continue;
            }
            let ClearLook { look, textures, environment } = &thing.look;
            let Common { tiling, two_sided, .. } = thing.material.common;
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = forward_pass::Material { look, textures, environment, tiling, two_sided };
            layers.extend(library.drawn(self.forward.prepare(&thing.mesh, &material, thing.pose(&place), seen)));
        }
        for thing in &things.effects {
            let place = thing.place.seen_from(seen.0);
            if !is_seen(seen.0, &thing.mesh, thing.pose(&place)) {
                continue;
            }
            if !hidden.shows(thing, &place) {
                continue;
            }
            let EffectLook { look, textures } = &thing.look;
            let Common { tiling, two_sided, .. } = thing.material.common;
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = effect_pass::Material { look, textures, tiling, two_sided };
            let pose = thing.pose(&place);
            let prepared = self.effect.prepare(&thing.mesh, &material, pose, seen, &self.targets.depth);
            add_effect(library.drawn(prepared), &mut layers, ready);
        }
        layers
    }

    /// Prepares particles.
    fn prepare_particles<'s>(
        &mut self,
        library: &mut Library<'_>,
        squares: &'s [(&Cloud, Squares)],
        seen: (&View, &Lights),
        (layers, ready): (&mut Vec<Layer<'s>>, &mut Ready<'s>),
    ) {
        for (Cloud { look, textures, tiling, .. }, Squares { mesh, place }) in squares {
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let two_sided = look.features.contains(Features::TWO_SIDED);
            let material = effect_pass::Material { look, textures, tiling: *tiling, two_sided };
            let prepared = self.effect.prepare(mesh, &material, place.into(), seen, &self.targets.depth);
            add_effect(library.drawn(prepared), layers, ready);
        }
    }

    /// Draws a picture. `ready` is what [`prepare`](Self::prepare) has made of the same things.
    pub fn draw(
        &mut self,
        library: &mut Library<'_>,
        things: &Things<'_>,
        ready: &Ready<'_>,
        shot: &Shot<'_>,
    ) -> Result<(CommandEncoder, Texture)> {
        let &Shot { view, sight, lights, moment, seconds, passed, clouds, colors } = shot;
        let mut hidden = Hidden::new(view, sight);
        self.frame.set(&self.queue, &Frame::still(view, moment.fog));
        let mut turning = Ready::default();
        for thing in things.solid.iter().filter(|thing| thing.place.turns()) {
            self.add_solid(library, thing, &thing.place.seen_from(view), &mut turning);
        }
        let mut squares = clouds.seen_from(view, &self.device);
        squares.retain(|(cloud, _)| hidden.shows_cloud(cloud));
        let mut layers = self.prepare_layers(library, things, (view, lights), (&mut turning, &mut hidden));
        self.prepare_particles(library, &squares, (view, lights), (&mut layers, &mut turning));
        let outside = (moment.outside.as_ref(), seconds);
        let waters = things.waters.iter().filter(|water| hidden.shows_water(water.bounds(view).as_ref()));
        let waters = waters.filter_map(|water| {
            library.drawn(water.prepare(&mut self.water, (view, lights), outside, &self.targets)).flatten()
        });
        let waters: Vec<Water<'_>> = waters.collect();

        let mut commands = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        let (targets, lit) = (&self.targets, &self.lit);
        let solid = ready.solid.iter().chain(&turning.solid);
        let solid = solid.filter(|(thing, _)| hidden.shows(thing, &thing.place.seen_from(view)));
        let objects = solid.map(|(_, object)| object).chain(&ready.objects).chain(&turning.objects);
        self.geometry.draw(&mut commands, targets, view, objects);
        let casters = ready.casters.iter().chain(&turning.casters);
        self.light.draw(&mut commands, targets, lit, view, &hidden.lights(lights), casters)?;
        self.left_out = hidden.left_out;
        let (clear, solid): (Vec<_>, Vec<_>) = layers.into_iter().partition(Layer::is_see_through);
        self.water.draw_below(&mut commands, &lit.image, targets, &waters);
        draw_layers(&mut commands, &lit.image, &targets.depth, &solid);
        commands = self.draw_sky(commands, things, shot)?;
        let (targets, lit) = (&self.targets, &self.lit);
        self.water.draw_surface(&mut commands, &lit.image, &targets.depth, &waters);
        draw_layers(&mut commands, &lit.image, &targets.depth, &clear);
        let finish = image::finish(moment.image_space);
        let shown = self.finish.draw(&mut commands, &lit.image, (&finish, passed), colors)?;
        Ok((commands, shown))
    }

    /// Draws the sky behind everything else, and the glare of the sun as far as one sees the sun.
    fn draw_sky(
        &mut self,
        mut commands: CommandEncoder,
        things: &Things<'_>,
        shot: &Shot<'_>,
    ) -> Result<CommandEncoder> {
        let Some((parts, sky)) = things.sky.as_ref().zip(shot.moment.sky) else { return Ok(commands) };
        let (view, depth) = (shot.view, &self.targets.depth);
        let strength = shot.moment.image_space.light.sky_scale;
        let (mut layers, glare) = parts.prepare(&mut self.sky, view, &sky, (shot.seconds, strength))?;
        if let Some(glare) = &glare {
            let (sun, place) = glare.sun();
            let image = self.sky.draw_visible_sun(&mut commands, sun, place, view, depth)?;
            let next = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
            let seen = Picture::read(&self.device, &self.queue, replace(&mut commands, next), &image)?;
            let size = glare_size(seen.pixels.iter().filter(|&&pixel| pixel == [0; 3]).count());
            if size > 0.0 {
                layers.push(glare.prepare(&mut self.sky, size, view)?);
            }
        }
        draw_layers(&mut commands, &self.lit.image, depth, &layers);
        Ok(commands)
    }
}
