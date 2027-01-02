//! Draws what was collected, with the game's shaders.

use std::{collections::HashSet, mem::replace};

use anyhow::Result;
use f4_core::maths::Transform;
use f4_formats::{
    material::{Common, Effect, Surface, Tiling},
    shader::ShaderGroup,
    visibility::Bounds,
};
use f4_render::{
    Features, Frame, FrameBuffer, Layer, View, draw_layers,
    effect_pass::{self, EffectPass, Prepared, Squares},
    finish_pass::FinishPass,
    forward_pass::{self, ForwardPass},
    geometry_pass::{self, GeometryPass, Kept, Object, Targets},
    light::{
        LightPass, LightTargets, Lights,
        focus::{Casters, Subject},
    },
    limb_cut::Ends,
    mark_pass::MarkPass,
    shader,
    shadow_pass::{Caster, ShadowPass},
    sky_pass::{SkyPass, glare_size},
    visibility::Visible,
    water_pass::{Water, WaterPass},
};
use f4_scene::{distant::LoadedCells, image};
use f4_world::weather::Downpour;
use glam::Vec3;
use wgpu::{CommandEncoder, CommandEncoderDescriptor, Device, Queue, Texture, TextureView};

use super::{
    card::{Card, Copied, Picture},
    cells::Scenery,
    clouds::{Cloud, Clouds},
    draw::{ClearLook, EffectLook, Land, SurfaceLook, Thing, Things},
    far::{Count, Far},
    hidden::{Hidden, LeftOut},
    library::Library,
    marks::Marked,
    scene::Moment,
    sky::SkyParts,
};

/// The passes of the game with the images that they draw into.
pub struct Canvas<'a> {
    device: Device,
    queue: Queue,
    frame: FrameBuffer,
    /// How much of what is far away and of grass was in the last picture.
    pub count: Count,
    /// How much walls have hidden of it, if it was known what they hide.
    pub left_out: Option<LeftOut>,
    geometry: GeometryPass<'a>,
    marks: MarkPass<'a>,
    ends: Ends<'a>,
    light: LightPass<'a>,
    effect: EffectPass<'a>,
    forward: ForwardPass<'a>,
    sky: SkyPass<'a>,
    water: WaterPass<'a>,
    finish: FinishPass<'a>,
    targets: Targets,
    lit: LightTargets,
    sun: SunSight,
}

/// How much of the sun one sees.
#[derive(Default)]
struct SunSight {
    /// How large its glare is.
    glare: f32,
    /// What the graphics card is still to say about one of the last pictures.
    coming: Option<Copied>,
    /// Room for the next answer.
    room: Option<Copied>,
}

impl SunSight {
    /// Takes an image that is black where one sees the sun.
    fn take(&mut self, seen: &Picture) {
        self.glare = glare_size(seen.pixels.iter().filter(|&&pixel| pixel == [0; 3]).count());
    }
}

/// Something solid that is ready to be drawn from anywhere.
pub struct Solid {
    object: Kept,
    /// The box around it in the world, if it is known.
    bounds: Option<Bounds>,
}

/// Something solid, as it was collected.
pub type SolidThing = Thing<Surface, SurfaceLook>;

/// Makes things ready beside the picture.
pub struct Preparer<'a> {
    frame: FrameBuffer,
    geometry: GeometryPass<'a>,
    shadows: ShadowPass<'a>,
    effect: EffectPass<'a>,
    forward: ForwardPass<'a>,
    /// Stands for the picture that effects are in.
    targets: Targets,
}

impl Preparer<'_> {
    /// Prepares what is solid and does not turn to the camera, and what throws shadows. This can be drawn from anywhere.
    pub fn prepare(&mut self, library: &Library<'_>, things: &Things<'_>) -> (Vec<Solid>, Vec<Caster>) {
        let Self { geometry, shadows, .. } = self;
        let (mut solid, mut casters) = (Vec::new(), Vec::new());
        for thing in things.solid.iter().filter(|thing| !thing.place.turns()) {
            let place = thing.place.in_world();
            let (object, caster) = prepare_solid((geometry, shadows), library, thing, &place);
            solid.extend(object.map(|object| Solid { object: object.into(), bounds: thing.place.bounds(&place) }));
            casters.extend(caster);
        }
        for Land { mesh, place, look, technique, textures } in &things.lands {
            let textures = &textures.iter().map(|(slot, texture)| (*slot, texture)).collect::<Vec<_>>();
            let tiling = Tiling { u: true, v: true };
            let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided: false };
            let object = library.drawn(geometry.prepare(mesh, &material, [place.into(); 2]));
            // No wall is known to hide land.
            solid.extend(object.map(|object| Solid { object: object.into(), bounds: None }));
        }
        (solid, casters)
    }

    /// Makes the shaders ready that all other things need. These are prepared for each picture, but the first one that
    /// needs a shader would be late.
    pub fn prepare_shaders(&mut self, device: &Device, things: &Things<'_>, clouds: &Clouds, seen: (&View, &Lights)) {
        let Self { frame, effect, forward, targets, .. } = self;
        // Whatever does not work is noted when it is drawn.
        for thing in &things.clear {
            _ = prepare_clear(forward, thing, &thing.place.in_world(), seen);
        }
        for thing in &things.effects {
            _ = prepare_effect(effect, thing, &thing.place.in_world(), seen, &targets.depth);
        }
        for (cloud, squares) in clouds.all(seen.0, (device, frame)) {
            _ = prepare_squares(effect, cloud, &squares, seen, &targets.depth);
        }
    }
}

/// Prepares something that one can see through.
fn prepare_clear<'t>(
    pass: &mut ForwardPass<'_>,
    thing: &'t Thing<Surface, ClearLook>,
    place: &Transform,
    seen: (&View, &Lights),
) -> shader::Result<Layer<'t>> {
    let ClearLook { look, textures, environment } = &thing.look;
    let Common { tiling, two_sided, .. } = thing.material.common;
    let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
    let material = forward_pass::Material { look, textures, environment, tiling, two_sided };
    pass.prepare(&thing.mesh, &material, thing.pose(place), seen)
}

/// Prepares an effect whose look stays the same.
fn prepare_effect<'t>(
    pass: &mut EffectPass<'_>,
    thing: &'t Thing<Effect, EffectLook>,
    place: &Transform,
    seen: (&View, &Lights),
    depth: &Texture,
) -> shader::Result<Prepared<'t>> {
    let EffectLook { look, textures } = &thing.look;
    let Common { tiling, two_sided, .. } = thing.material.common;
    let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
    let material = effect_pass::Material { look, textures, tiling, two_sided };
    pass.prepare(&thing.mesh, &material, thing.pose(place), seen, depth)
}

/// Prepares particles, or an effect whose look changes.
fn prepare_squares<'s>(
    pass: &mut EffectPass<'_>,
    Cloud { look, textures, tiling, .. }: &Cloud,
    Squares { mesh, place }: &'s Squares,
    seen: (&View, &Lights),
    depth: &Texture,
) -> shader::Result<Prepared<'s>> {
    let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
    let two_sided = look.features.contains(Features::TWO_SIDED);
    let material = effect_pass::Material { look, textures, tiling: *tiling, two_sided };
    pass.prepare(mesh, &material, place.into(), seen, depth)
}

/// Things that are ready to be drawn.
#[derive(Default)]
struct Ready<'a> {
    objects: Vec<Object<'a>>,
    casters: Vec<Caster>,
}

/// Prepares something solid, and the shadow that it throws.
fn prepare_solid<'t>(
    (geometry, shadows): (&mut GeometryPass<'_>, &mut ShadowPass<'_>),
    library: &Library<'_>,
    thing: &'t SolidThing,
    place: &Transform,
) -> (Option<Object<'t>>, Option<Caster>) {
    let SurfaceLook { technique, look, textures } = &thing.look;
    let Common { tiling, two_sided, alpha_test, .. } = thing.material.common;
    let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
    let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided };
    let pose = thing.pose(place);
    let object = library.drawn(geometry.prepare(&thing.mesh, &material, [pose; 2]));
    (object, library.drawn(shadows.prepare(&thing.mesh, &material, alpha_test, pose)).flatten())
}

/// Adds an effect to those that are drawn over the picture or to what is drawn before the light.
fn add_effect<'a>(effect: Option<Prepared<'a>>, layers: &mut Vec<Layer<'a>>, ready: &mut Ready<'a>) {
    match effect {
        Some(Prepared::OnSurface(object)) => ready.objects.push(object),
        Some(Prepared::Over(layer)) => layers.push(layer),
        None => {}
    }
}

/// Somebody or something that moves with bones.
pub struct Moving<'a> {
    pub things: &'a Things<'a>,
    /// Where they stand, if they have a sharper shadow of the sun than others.
    pub focus: Option<Vec3>,
}

/// A picture to draw.
pub struct Shot<'a> {
    pub view: &'a View,
    /// What walls hide, if it is known.
    pub sight: Option<&'a Visible>,
    pub lights: &'a Lights,
    pub moment: &'a Moment<'a>,
    /// How long waves and clouds have moved.
    pub seconds: f32,
    /// The time since the last picture, in which the eye gets used to another light.
    pub passed: f32,
    /// Whether the last pictures were of another place, so that nothing can be taken from them.
    pub is_first: bool,
    /// What there is in the sky.
    pub sky: Option<&'a SkyParts>,
    /// The marks of hits.
    pub marks: Marked<'a>,
    /// Those who move with bones.
    pub movers: &'a [Moving<'a>],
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
            marks: MarkPass::new(device, groups)?.sharing(frame),
            ends: Ends::new(device, groups, frame)?,
            light: LightPass::new(device, groups, frame)?,
            effect: EffectPass::new(device, groups, frame)?,
            forward: ForwardPass::new(device, groups, frame)?,
            sky: SkyPass::new(device, queue, groups, frame)?,
            water: WaterPass::new(device, groups, frame, &lit.image)?,
            finish: FinishPass::new(device, groups, frame)?,
            targets: Targets::new(device, width, height),
            lit,
            sun: SunSight::default(),
            count: Count::default(),
            left_out: None,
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

    /// Somebody who makes things ready for this canvas beside it.
    pub fn preparer(&self) -> Preparer<'a> {
        Preparer {
            frame: self.frame.clone(),
            geometry: self.geometry.beside(),
            shadows: self.light.shadows.clone(),
            effect: self.effect.clone(),
            forward: self.forward.clone(),
            targets: Targets::new(&self.device, 1, 1),
        }
    }

    /// Prepares solid things that are not where they were in the last picture, and gives the shadows that they throw.
    fn prepare_moving<'t>(
        &mut self,
        library: &Library<'_>,
        things: impl IntoIterator<Item = &'t SolidThing>,
        view: &View,
        (objects, hidden): (&mut Vec<Object<'t>>, &mut Hidden<'_>),
    ) -> Vec<Caster> {
        let mut casters = Vec::new();
        for thing in things {
            let (passes, place) = ((&mut self.geometry, &mut self.light.shadows), thing.place.seen_from(view));
            let (object, caster) = prepare_solid(passes, library, thing, &place);
            objects.extend(object.filter(|_| hidden.shows_part(thing, &place)));
            casters.extend(caster);
        }
        casters
    }

    /// Prepares what is clear or an effect, if the camera sees it.
    fn prepare_layers<'t>(
        &mut self,
        library: &Library<'_>,
        things: &'t Things<'_>,
        seen: (&View, &Lights),
        (ready, hidden): (&mut Ready<'t>, &mut Hidden<'_>),
    ) -> Vec<Layer<'t>> {
        let mut layers = Vec::new();
        for thing in &things.clear {
            let place = thing.place.seen_from(seen.0);
            if hidden.shows_part(thing, &place) {
                layers.extend(library.drawn(prepare_clear(&mut self.forward, thing, &place, seen)));
            }
        }
        for thing in &things.effects {
            let place = thing.place.seen_from(seen.0);
            if hidden.shows_part(thing, &place) {
                let prepared = prepare_effect(&mut self.effect, thing, &place, seen, &self.targets.depth);
                add_effect(library.drawn(prepared), &mut layers, ready);
            }
        }
        layers
    }

    /// Makes room in what is far away for the real land and things of other cells.
    pub fn make_room(
        &mut self,
        library: &Library<'_>,
        far: &mut Far<'a>,
        view: &View,
        cells: (LoadedCells, HashSet<[i32; 2]>),
    ) {
        far.make_room(&mut self.geometry, library, view, cells);
    }

    /// Lets what is far away go on by a picture that took so many seconds. Without a number, this waits until all is there.
    pub fn go_on(&mut self, library: &Library<'_>, far: &mut Far<'a>, view: &View, passed: Option<f32>) {
        match passed {
            Some(passed) => far.go_on(&mut self.geometry, library, view, passed),
            None => far.settle(&mut self.geometry, library, view),
        }
    }

    /// Draws a picture of all that there is to see.
    pub fn draw(
        &mut self,
        library: &Library<'_>,
        scenery: &[&Scenery<'_>],
        far: Option<&mut Far<'a>>,
        shot: &Shot<'_>,
    ) -> Result<(CommandEncoder, Texture)> {
        let &Shot { view, sight, lights, moment, seconds, passed, marks, movers, colors, .. } = shot;
        let mut hidden = Hidden::new(view, sight);
        let Downpour { wetness, rain, .. } = moment.downpour;
        let frame = Frame { wetness, rain, ..Frame::still(view, moment.fog) };
        self.frame.set(&self.queue, &frame);
        // Whoever gets the commands submits them after this is gone.
        let _written_at_the_end = self.frame.hold();
        let mut turning = Ready::default();
        let solid = scenery.iter().flat_map(|scenery| &scenery.things.solid).filter(|thing| thing.place.turns());
        turning.casters = self.prepare_moving(library, solid, view, (&mut turning.objects, &mut hidden));
        let mut focused = Vec::new();
        for Moving { things, focus } in movers {
            let casters = self.prepare_moving(library, &things.solid, view, (&mut turning.objects, &mut hidden));
            match focus {
                Some(place) => focused.push((*place, casters)),
                None => turning.casters.extend(casters),
            }
        }
        for end in movers.iter().flat_map(|mover| &mover.things.ends) {
            turning.objects.extend(library.drawn(end.prepare(&mut self.ends, view)).into_iter().flatten());
        }
        let squares = scenery.iter().flat_map(|scenery| scenery.clouds.seen_from(view, (&self.device, &self.frame)));
        let squares: Vec<_> = squares.filter(|(cloud, _)| hidden.shows_cloud(cloud)).collect();
        let mut layers = Vec::new();
        for things in scenery.iter().map(|scenery| &scenery.things).chain(movers.iter().map(|mover| mover.things)) {
            layers.extend(self.prepare_layers(library, things, (view, lights), (&mut turning, &mut hidden)));
        }
        for (cloud, squares) in &squares {
            let prepared = prepare_squares(&mut self.effect, cloud, squares, (view, lights), &self.targets.depth);
            add_effect(library.drawn(prepared), &mut layers, &mut turning);
        }
        let outside = (moment.outside.as_ref(), seconds);
        let (mut far_objects, mut far_waters) = (Vec::new(), Vec::new());
        self.count = Count::default();
        if let Some(far) = far {
            let wind = (moment.gusts, seconds);
            let far = far.objects(&mut self.geometry, library, view, wind);
            (far_objects, far_waters, self.count) = far;
        }
        let waters = scenery.iter().flat_map(|scenery| &scenery.things.waters).chain(far_waters);
        let waters = waters.filter(|water| hidden.shows(&water.place));
        let waters = waters.filter_map(|water| {
            library.drawn(water.prepare(&mut self.water, (view, lights), outside, &self.targets)).flatten()
        });
        let waters: Vec<Water<'_>> = waters.collect();
        let solid = scenery.iter().flat_map(|scenery| &scenery.solid);
        let solid = solid.filter_map(|Solid { object, bounds }| {
            object.seen_from(view).filter(|_| hidden.shows_solid(bounds.as_ref()))
        });
        let solid: Vec<_> = solid.collect();

        let mut commands = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        let (targets, lit) = (&self.targets, &self.lit);
        let objects = solid.iter().chain(&turning.objects).chain(&far_objects);
        self.geometry.draw(&mut commands, targets, view, objects);
        let moving = scenery.iter().flat_map(|scenery| &scenery.things.solid).filter(|thing| !thing.bones.is_empty());
        let moving = moving.chain(movers.iter().flat_map(|mover| &mover.things.solid));
        marks.draw(&mut self.marks, &mut commands, (targets, &frame), moving, shot)?;
        let usual = scenery.iter().flat_map(|scenery| &scenery.casters).chain(&turning.casters).collect();
        let sharper = focused.iter().filter_map(|(place, casters)| Subject::new(*place, casters)).collect();
        let casters = Casters { usual, sharper };
        self.light.draw(&mut commands, targets, lit, view, &hidden.lights(lights), casters)?;
        self.left_out = sight.map(|_| hidden.left_out);
        let (clear, covering): (Vec<_>, Vec<_>) = layers.into_iter().partition(Layer::is_see_through);
        self.water.draw_below(&mut commands, &lit.image, targets, &waters);
        draw_layers(&mut commands, &lit.image, &targets.depth, &covering);
        commands = self.draw_sky(commands, shot)?;
        let (targets, lit) = (&self.targets, &self.lit);
        self.water.draw_surface(&mut commands, &lit.image, &targets.depth, &waters);
        draw_layers(&mut commands, &lit.image, &targets.depth, &clear);
        let finish = image::finish(&moment.image_space);
        let shown = self.finish.draw(&mut commands, &lit.image, (&finish, passed), colors)?;
        Ok((commands, shown))
    }

    /// Draws the sky behind everything else, and the glare of the sun as far as one sees the sun.
    fn draw_sky(&mut self, mut commands: CommandEncoder, shot: &Shot<'_>) -> Result<CommandEncoder> {
        let moment = shot.moment;
        let Some((parts, sky)) = shot.sky.zip(moment.sky) else { return Ok(commands) };
        let (view, depth) = (shot.view, &self.targets.depth);
        let strength = moment.image_space.light.sky_scale;
        let (mut layers, glare) = parts.prepare(&mut self.sky, view, &sky, (moment, strength))?;
        if let Some(glare) = &glare {
            let (sun, place) = glare.sun();
            if shot.is_first {
                let image = self.sky.draw_visible_sun(&mut commands, sun, place, view, depth)?;
                let next = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
                self.frame.write();
                self.sun.take(&Picture::read(&self.device, &self.queue, replace(&mut commands, next), &image)?);
                self.sun.coming = None;
            } else {
                // Waiting for the graphics card would take half of the time of a picture. Nobody sees that the glare is
                // that of a few pictures ago.
                match self.sun.coming.as_mut().map(|coming| coming.take(&self.device)).transpose()? {
                    Some(None) => {}
                    Some(Some(seen)) => {
                        self.sun.take(&seen);
                        self.sun.room = self.sun.coming.take();
                    }
                    None => {
                        let image = self.sky.draw_visible_sun(&mut commands, sun, place, view, depth)?;
                        self.sun.coming = Some(match self.sun.room.take() {
                            Some(room) => room.again(&self.device, &mut commands, &image),
                            None => Copied::new(&self.device, &mut commands, &image),
                        });
                    }
                }
            }
            if self.sun.glare > 0.0 {
                layers.push(glare.prepare(&mut self.sky, self.sun.glare, view)?);
            }
        }
        draw_layers(&mut commands, &self.lit.image, depth, &layers);
        Ok(commands)
    }
}
