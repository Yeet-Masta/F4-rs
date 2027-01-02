//! Particle systems from meshes.

use std::{iter::successors, sync::Arc};

use f4_core::maths::Transform;
use f4_formats::nif::{
    Block, Link, Nif,
    animation::{Controller as ControllerBlock, Curve, Key, Keys, SequenceItem, ValueInterpolator},
    particles::{
        BombModifier, DragModifier, EmitterController, MeshEmitter, ModifierController, ParticleData, ParticleSystem,
    },
    shape::TriShape,
};
use glam::{Mat3, Vec3};
use half::f16;

use super::{
    Cloud, Controller, Effect, Origin, Step, System,
    body::{Body, BodyPose, BodySurface},
    change::{Axis, Change, Decay, Symmetry},
    clock::{Clock, OnOff, Rate, Switch, Timeline, Timetable, with_directions},
    collide::Collider,
    emit::{Choice, Counter, Source, Surface, Triangle},
    speed::{Carried, Inherited},
    ties::{Form, Frame, Places, Tie},
};
use crate::moving::changes::ParticleNumber;

/// Particles fly off at a right angle to a surface.
const ALONG_NORMALS: u32 = 0;

impl System {
    /// A particle system of a mesh that is at this place in the world.
    ///
    /// There is none if it does not run by itself: most wait for an animation that turns them on. See [`Self::in_scene`].
    pub fn new(mesh: &Nif, system: Link, place: &Transform) -> Option<Self> {
        let places = Places::new(mesh, place);
        Builder::new(mesh, system, &places)?.system(Runs::ByItself, None)
    }

    /// A particle system of a mesh whose objects are at these places. Animations turn its emitters on and off, and can
    /// change all else: see [`Self::follow`].
    ///
    /// There is none without an emitter.
    pub fn in_scene(mesh: &Nif, system: Link, places: &Places) -> Option<Self> {
        Builder::new(mesh, system, places)?.system(Runs::WithAnimations, None)
    }

    /// A particle system of an effect on somebody, as with [`Self::in_scene`], but particles that come from a surface come
    /// from the skin.
    pub(super) fn on_body(mesh: &Nif, system: Link, body: &BodySource, places: &Places) -> Option<Self> {
        Builder::new(mesh, system, places)?.system(Runs::WithAnimations, Some(body))
    }

    /// A particle system whose emitter goes from place to place. All else runs by itself.
    pub(super) fn shared(mesh: &Nif, system: Link, places: &Places) -> Option<Self> {
        Builder::new(mesh, system, places)?.system(Runs::WithMaster, None)
    }
}

/// What lets the emitters of a system work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs {
    /// Its own controllers.
    ByItself,
    /// The animations of its mesh.
    WithAnimations,
    /// Whatever visits all places that share it. All else runs by itself.
    WithMaster,
}

/// Somebody that an effect is on.
#[derive(Clone, Debug)]
pub struct BodySource {
    /// The skin.
    pub body: Arc<Body>,
    /// Where it is at first.
    pub pose: Arc<BodyPose>,
    /// Whether there are more and larger particles on a large body.
    pub by_size: bool,
}

struct Builder<'a> {
    mesh: &'a Nif,
    number: usize,
    block: &'a ParticleSystem,
    frame: Frame<'a>,
    /// Where the space of the particles is.
    space: Transform,
}

impl<'a> Builder<'a> {
    fn new(mesh: &'a Nif, system: Link, places: &'a Places) -> Option<Self> {
        let Some(Block::NiParticleSystem(block)) = mesh.get(system) else { return None };
        let number = system.0?;
        let (frame, space) = Frame::of(number, block.world_space, places)?;
        Some(Self { mesh, number, block, frame, space })
    }

    fn system(&self, runs: Runs, body: Option<&BodySource>) -> Option<System> {
        let Some(Block::NiPSysData(data)) = self.mesh.get(self.block.data) else { return None };
        let mut modifiers: Vec<_> = self
            .block
            .modifiers
            .iter()
            .filter_map(|&link| {
                let block = self.mesh.get(link)?;
                Some((link.0?, block, block.modifier()?))
            })
            .collect();
        modifiers.sort_by_key(|(_, _, common)| common.order);

        // Controllers go by the name of what they change.
        let (mut origins, mut steps, mut names) = (Vec::new(), Vec::new(), Vec::new());
        for (number, modifier, common) in modifiers {
            if let Some(origin) = self.origin(number, modifier, body) {
                origins.push(origin);
                steps.push(Step { block: number, active: common.active, change: Change::Rest, tie: None });
                names.push((common.name, number));
            } else if let Some((change, tie)) = self.change(modifier, data) {
                steps.push(Step { block: number, active: common.active, change, tie });
                names.push((common.name, number));
            }
        }
        let named = |controller: &ModifierController| {
            names.iter().find(|(name, _)| *name == controller.modifier).map(|&(_, number)| number)
        };
        let mut controllers = Vec::new();
        // The first emitter says how long a stretch of time can be. Nothing if there is no emitter.
        let mut waits_for = None;
        for (common, block) in controllers_of(self.mesh, self.block.geometry.placed.object.controller) {
            let emission = emission(block);
            let origin = emission.and_then(|emission| {
                let modifier = named(&emission.controller)?;
                origins.iter().position(|origin| origin.block == modifier)
            });
            if let (Some(emission), Some(origin)) = (emission, origin) {
                origins[origin].timetable = self.timetable(emission);
            }
            let own_clock = Clock::new(common)
                .filter(|_| runs != Runs::WithAnimations || matches!(block, Block::NiPSysUpdateCtlr(_)))
                .and_then(|clock| Some(Controller { clock, effect: self.effect(block, origin, &origins, named)? }));
            let is_emission = origin.is_some() && (runs != Runs::ByItself || own_clock.is_some());
            if is_emission && waits_for.is_none() {
                waits_for = Some(Clock::of(common).repeats().then_some(origin).flatten());
            }
            controllers.extend(own_clock);
        }
        let waits_for = waits_for?;
        Some(System {
            controllers,
            waits_for,
            cloud: Cloud {
                block: self.number,
                world_space: self.block.world_space,
                place: self.space,
                shown: true,
                particles: Vec::new(),
                new: Vec::new(),
                capacity: data.parts.capacity.into(),
                frames: if data.parts.frames { data.frames.len() as u32 } else { 0 },
                origins,
                steps,
                last: None,
                share: 1.0,
                size: 1.0,
                camera: Mat3::IDENTITY,
                has_stopped: false,
            },
        })
    }

    /// What a controller does by itself. `origin` is the emitter that it lets work, if it does that.
    fn effect(
        &self,
        block: &Block,
        origin: Option<usize>,
        origins: &[Origin],
        named: impl Fn(&ModifierController) -> Option<usize>,
    ) -> Option<Effect> {
        Some(match block {
            Block::NiPSysUpdateCtlr(_) => Effect::Particles,
            Block::BSPSysMultiTargetEmitterCtlr(_) => Effect::Visits,
            Block::NiPSysEmitterCtlr(emitter) => {
                let origin = origin?;
                let (shown, rate) = (emitter.visibility.0?, emitter.controller.controller.interpolator.0?);
                let timetable = &origins[origin].timetable;
                (timetable.switches.contains_key(&shown) && timetable.rates.contains_key(&rate))
                    .then_some(Effect::Emission { origin, shown, rate })?
            }
            Block::NiPSysModifierActiveCtlr(controller) => Effect::Active {
                modifier: named(controller)?,
                values: on_off(self.mesh, controller.controller.interpolator)?,
            },
            Block::NiVisController(controller) => Effect::Shown(on_off(self.mesh, controller.interpolator)?),
            _ => {
                let (number, controller) = particle_number(block)?;
                let values = numbers(self.mesh, controller.controller.interpolator)?;
                Effect::Number { modifier: named(controller)?, number, values }
            }
        })
    }

    /// The keys of an emitter: its own, and those of each sequence that lets it work.
    fn timetable(&self, emitter: &EmitterController) -> Timetable {
        let common = &emitter.controller.controller;
        let mut timetable = Timetable::new(common.controller.end - common.controller.start);
        let mut links = vec![common.interpolator, emitter.visibility];
        for block in &self.mesh.blocks {
            let Block::NiControllerSequence(sequence) = block else { continue };
            let is_for_it = |item: &&SequenceItem| {
                item.controller_kind.eq_ignore_ascii_case("NiPSysEmitterCtlr")
                    && item.controller_id.eq_ignore_ascii_case(&emitter.controller.modifier)
            };
            links.extend(sequence.items.iter().filter(is_for_it).map(|item| item.interpolator));
        }
        for link in links {
            let Some(number) = link.0 else { continue };
            if let Some(switch) = emitter_switch(self.mesh, link) {
                timetable.switches.insert(number, switch);
            } else if let Some(rate) = rate(self.mesh, link) {
                timetable.rates.insert(number, rate);
            }
        }
        timetable
    }

    fn origin(&self, number: usize, modifier: &Block, body: Option<&BodySource>) -> Option<Origin> {
        let mut shapes = Vec::new();
        let (emitter, source, object) = match modifier {
            Block::NiPSysBoxEmitter(block) => (&block.emitter, Source::Box(block.size), block.node),
            Block::NiPSysSphereEmitter(block) => {
                (&block.emitter, Source::Sphere { radius: block.sphere_radius }, block.node)
            }
            Block::NiPSysCylinderEmitter(block) => {
                let source = Source::Cylinder { radius: block.cylinder_radius, height: block.height };
                (&block.emitter, source, block.node)
            }
            Block::NiPSysMeshEmitter(block) => {
                let source = if let Some(BodySource { body, pose, .. }) = body {
                    Source::Body(BodySurface {
                        body: body.clone(),
                        pose: pose.clone(),
                        to_particles: self.frame.to_particles,
                        along_normals: block.velocity == ALONG_NORMALS,
                    })
                } else {
                    shapes = self.shapes(block).map(|(link, _)| link).collect();
                    Source::Surface(self.surface(block)?)
                };
                (&block.emitter, source, Link(None))
            }
            _ => return None,
        };
        /// So that the number of particles is rounded, and not always down.
        const REST_AT_START: f32 = 0.5;
        let amount = match (&source, body) {
            (Source::Body(_), Some(body)) if body.by_size => body.body.amount(),
            _ => 1.0,
        };
        Some(Origin {
            block: number,
            emitter: emitter.clone(),
            source,
            object,
            shapes,
            place: self.frame.place(object).unwrap_or_default(),
            counter: Counter::default(),
            timetable: Timetable::default(),
            amount,
            rest: REST_AT_START,
        })
    }

    /// The shapes of an emitter that are there, with the size of each in the world.
    fn shapes(&self, block: &MeshEmitter) -> impl Iterator<Item = (Link, f32)> {
        let is_there = |&link: &Link| {
            self.mesh.get(link)?.shape()?;
            Some((link, self.frame.places.get(link.0?)?.scale))
        };
        block.shapes.iter().filter_map(is_there)
    }

    /// The triangles that particles come from. Starting at corners or edges is not ported, as no mesh has it.
    fn surface(&self, block: &MeshEmitter) -> Option<Surface> {
        const MIDDLE_OF_FACE: u32 = 1;
        const SURFACE_OF_FACE: u32 = 3;
        if !matches!(block.origin, MIDDLE_OF_FACE | SURFACE_OF_FACE) {
            return None;
        }
        let shape = |(link, scale)| {
            Some((self.frame.place(link)?, Choice::new(self.triangles(self.mesh.get(link)?.shape()?, scale))))
        };
        let shapes: Vec<_> = self.shapes(block).filter_map(shape).collect();
        let choice = Choice::new(shapes.iter().enumerate().map(|(index, (_, triangles))| (triangles.weight, index)));
        let (along_normals, anywhere) = (block.velocity == ALONG_NORMALS, block.origin == SURFACE_OF_FACE);
        Some(Surface { shapes, choice, along_normals, anywhere })
    }

    /// The triangles of a shape with their sizes, from the copy for the processor.
    fn triangles(&self, shape: &TriShape, scale: f32) -> Vec<(f32, Triangle)> {
        let extra_data = &shape.geometry.placed.object.extra_data;
        let numbers = extra_data.iter().find_map(|&link| match self.mesh.get(link)? {
            Block::BSPositionData(data) => Some(&data.numbers[..]),
            _ => None,
        });
        let (vectors, _) = numbers.unwrap_or_default().as_chunks::<3>();
        let count = usize::from(shape.vertex_count);
        let vector = |index: usize| vectors.get(index).map(|v| Vec3::from_array(v.map(|n| f16::from_bits(n).to_f32())));
        let triangle = |corners: &[u16; 3]| {
            let [a, b, c] = corners.map(|corner| Some((vector(corner.into())?, vector(count + usize::from(corner))?)));
            let ((a, normal_a), (b, normal_b), (c, normal_c)) = (a?, b?, c?);
            let size = (b - a).cross(c - a).length() * scale;
            Some((size, Triangle { corners: [a, b, c], normal: normal_a + normal_b + normal_c }))
        };
        vectors.get(2 * count..).unwrap_or_default().iter().filter_map(triangle).collect()
    }

    /// What a modifier does, and where. Those that make particles out of others are not ported, as no mesh uses them.
    fn change(&self, modifier: &Block, data: &ParticleData) -> Option<(Change, Option<Tie>)> {
        let untied = |change| Some((change, None));
        let axis = |object, direction, world_aligned| {
            let tie = Tie::Axis { object, direction, world_aligned };
            Some((tie.axis(&self.frame)?, Some(tie)))
        };
        match modifier {
            Block::NiPSysAgeDeathModifier(_) => untied(Change::Age),
            Block::NiPSysPositionModifier(_) => untied(Change::Move),
            Block::NiPSysRotationModifier(block) => {
                const FOLLOWS_FLIGHT: u16 = 1 << 1;
                untied(Change::Turn {
                    turn: (**block).clone(),
                    has_axes: data.parts.axes,
                    follows_flight: data.aspect_flags & FOLLOWS_FLIGHT != 0,
                })
            }
            Block::BSPSysSimpleColorModifier(block) => untied(Change::Color((**block).clone())),
            Block::BSPSysScaleModifier(block) => untied(Change::Scale(block.scales.clone())),
            Block::BSPSysSubTexModifier(block) => untied(Change::Frames((**block).clone())),
            Block::BSWindModifier(block) => untied(Change::Wind(block.strength)),
            Block::BSPSysLODModifier(block) => untied(Change::Distance {
                range: [block.begin, block.end],
                number: block.emit_scale,
                size: block.size_scale,
            }),
            Block::NiPSysGravityModifier(block) => {
                const TO_POINT: u32 = 1;
                let (axis, tie) = axis(block.object, block.axis, block.world_aligned)?;
                let change = Change::Gravity {
                    axis,
                    to_point: block.kind == TO_POINT,
                    strength: block.strength,
                    turbulence: block.turbulence * block.turbulence_scale * 500.0,
                    decay: block.decay,
                };
                Some((change, tie))
            }
            Block::NiPSysDragModifier(block) => {
                let &DragModifier { percentage, range, falloff, .. } = &**block;
                let (axis, tie) = axis(block.object, block.axis, false)?;
                Some((Change::Drag { axis, percentage, range, falloff }, tie))
            }
            Block::NiPSysBombModifier(block) => {
                let (axis, tie) = axis(block.object, block.axis, false)?;
                Some((bomb(block, axis), tie))
            }
            Block::NiPSysColliderManager(block) => {
                let (colliders, forms) = self.colliders(block.collider);
                Some((Change::Collide(colliders), Some(Tie::Colliders(forms))))
            }
            Block::BSPSysInheritVelocityModifier(block) => {
                let tie = Tie::Speed(block.object);
                let place = tie.speed_place(&self.frame).unwrap_or_default();
                Some((Change::Inherit(Inherited::new(block, place)), Some(tie)))
            }
            Block::BSParentVelocityModifier(block) => {
                let tie = Tie::Speed(self.parent());
                let place = tie.speed_place(&self.frame)?;
                Some((Change::Carry(Carried::new(block.strength, place)), Some(tie)))
            }
            Block::BSPSysRecycleBoundModifier(block) => {
                let tie = Tie::Box { object: block.object, corner: block.offset };
                Some((Change::Recycle { corner: tie.corner(&self.frame)?, size: block.size }, Some(tie)))
            }
            _ => None,
        }
    }

    /// The node that the system is in.
    fn parent(&self) -> Link {
        let has_it = |block: &Block| block.node().is_some_and(|node| node.children.contains(&Link(Some(self.number))));
        Link(self.mesh.blocks.iter().position(has_it))
    }

    fn colliders(&self, first: Link) -> (Vec<Collider>, Vec<(Link, Form)>) {
        let get = |link: Link| {
            let (block, form) = match self.mesh.get(link)? {
                Block::NiPSysPlanarCollider(plane) => (&plane.collider, Form::Rectangle((**plane).clone())),
                Block::NiPSysSphericalCollider(sphere) => (&sphere.collider, Form::Sphere(sphere.radius)),
                _ => return None,
            };
            Some((block, form))
        };
        successors(get(first), |(block, _)| get(block.next))
            .take(self.mesh.blocks.len())
            .map(|(block, form)| {
                let shape = form.shape(block.object, &self.frame);
                (Collider { shape, bounce: block.bounce, removes: block.remove }, (block.object, form))
            })
            .unzip()
    }
}

fn bomb(block: &BombModifier, axis: Axis) -> Change {
    Change::Bomb {
        axis,
        speed: block.speed,
        decay: block.decay,
        decay_kind: match block.decay_kind {
            0 => Decay::None,
            1 => Decay::Linear,
            _ => Decay::Exponential,
        },
        symmetry: match block.symmetry {
            0 => Symmetry::Sphere,
            1 => Symmetry::Cylinder,
            _ => Symmetry::Plane,
        },
    }
}

/// What lets an emitter work, if a controller does that.
fn emission(block: &Block) -> Option<&EmitterController> {
    match block {
        Block::NiPSysEmitterCtlr(emission) => Some(emission),
        Block::BSPSysMultiTargetEmitterCtlr(shared) => Some(&shared.controller),
        _ => None,
    }
}

/// Which number of a modifier a controller changes.
fn particle_number(block: &Block) -> Option<(ParticleNumber, &ModifierController)> {
    Some(match block {
        Block::NiPSysEmitterSpeedCtlr(controller) => (ParticleNumber::Speed, controller),
        Block::NiPSysEmitterDeclinationCtlr(controller) => (ParticleNumber::Declination, controller),
        Block::NiPSysEmitterDeclinationVarCtlr(controller) => (ParticleNumber::DeclinationVariation, controller),
        Block::NiPSysEmitterPlanarAngleCtlr(controller) => (ParticleNumber::PlanarAngle, controller),
        Block::NiPSysEmitterInitialRadiusCtlr(controller) => (ParticleNumber::Radius, controller),
        Block::NiPSysEmitterLifeSpanCtlr(controller) => (ParticleNumber::LifeSpan, controller),
        Block::NiPSysGravityStrengthCtlr(controller) => (ParticleNumber::Gravity, controller),
        Block::NiPSysInitialRotSpeedCtlr(controller) => (ParticleNumber::RotationSpeed, controller),
        Block::NiPSysInitialRotSpeedVarCtlr(controller) => (ParticleNumber::RotationSpeedVariation, controller),
        _ => return None,
    })
}

/// When something is on, if it does without a sequence.
fn on_off(mesh: &Nif, interpolator: Link) -> Option<OnOff> {
    if let Some(Block::NiBoolTimelineInterpolator(block)) = mesh.get(interpolator)
        && let Some(Block::NiBoolData(keys)) = mesh.get(block.keys)
        && let Some(timeline) = Timeline::new(keys)
    {
        return Some(OnOff::Timeline(timeline));
    }
    emitter_switch(mesh, interpolator).map(OnOff::Switch)
}

/// What turns an emitter on and off. Without keys, it is always on or always off.
fn emitter_switch(mesh: &Nif, interpolator: Link) -> Option<Switch> {
    const NO_VALUE: u8 = 2;
    let (Some(Block::NiBoolInterpolator(block)) | Some(Block::NiBoolTimelineInterpolator(block))) =
        mesh.get(interpolator)
    else {
        return None;
    };
    let &ValueInterpolator { value, keys } = &**block;
    match mesh.get(keys) {
        Some(Block::NiBoolData(keys)) if !keys.keys.is_empty() => Some(Switch::Keys(keys.keys.clone())),
        _ => (value != NO_VALUE).then_some(Switch::Fixed(value != 0)),
    }
}

/// How many particles an emitter makes.
pub(super) fn rate(mesh: &Nif, interpolator: Link) -> Option<Rate> {
    let Some(Block::NiFloatInterpolator(block)) = mesh.get(interpolator) else { return None };
    let &ValueInterpolator { value, keys } = &**block;
    match mesh.get(keys) {
        Some(Block::NiFloatData(keys)) if !keys.keys.is_empty() => Some(Rate::Keys(with_directions(keys))),
        _ => (value != f32::MIN).then_some(Rate::Fixed(value)),
    }
}

/// The controllers of an object, and what all of them have.
pub fn controllers_of(mesh: &Nif, first: Link) -> impl Iterator<Item = (&ControllerBlock, &Block)> {
    let get = |link: Link| {
        let block = mesh.get(link)?;
        Some((block.controller()?, block))
    };
    // A file with a circle of controllers must not stop the program.
    successors(get(first), move |(controller, _)| get(controller.next)).take(mesh.blocks.len())
}

/// How an interpolator changes a number, if it does without a sequence.
pub fn numbers(mesh: &Nif, interpolator: Link) -> Option<Keys<f32>> {
    let Some(Block::NiFloatInterpolator(interpolator)) = mesh.get(interpolator) else { return None };
    let &ValueInterpolator { value, keys } = &**interpolator;
    match mesh.get(keys) {
        Some(Block::NiFloatData(keys)) if !keys.keys.is_empty() => Some(with_directions(keys)),
        _ => (value != f32::MIN).then(|| constant(value)),
    }
}

/// How an interpolator changes a color, if it does without a sequence.
pub fn colors(mesh: &Nif, interpolator: Link) -> Option<Keys<Vec3>> {
    let Some(Block::NiPoint3Interpolator(interpolator)) = mesh.get(interpolator) else { return None };
    let &ValueInterpolator { value, keys } = &**interpolator;
    match mesh.get(keys) {
        Some(Block::NiPosData(keys)) if !keys.keys.is_empty() => Some(with_directions(keys)),
        _ => (value != Vec3::MIN).then(|| constant(value)),
    }
}

/// A value that stays the same, as a key.
fn constant<T>(value: T) -> Keys<T> {
    Keys { keys: vec![Key { time: 0.0, value, tangents: None, tcb: None }], curve: Curve::Step }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timelines_do_not_miss_keys_between_two_looks() {
        let key = |(time, value)| Key { time, value, tangents: None, tcb: None };
        // It is off for a tenth of a second.
        let keys = [(0.0, 1), (1.0, 0), (1.1, 1)].map(key).to_vec();
        let interpolator = || Box::new(ValueInterpolator { value: 2, keys: Link(Some(0)) });
        let blocks = vec![
            Block::NiBoolData(Box::new(Keys { curve: Curve::Step, keys })),
            Block::NiBoolInterpolator(interpolator()),
            Block::NiBoolTimelineInterpolator(interpolator()),
        ];
        let mesh = Nif { blocks, roots: Vec::new() };
        let look = |block| {
            let mut on_off = on_off(&mesh, Link(Some(block))).unwrap();
            [0.5, 0.9, 1.2, 1.3].map(|time| on_off.at(time))
        };
        assert_eq!(look(1), [true; 4]);
        assert_eq!(look(2), [true, true, false, true]);
    }
}
