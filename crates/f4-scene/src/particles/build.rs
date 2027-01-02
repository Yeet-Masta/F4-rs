//! Particle systems from meshes.

use std::iter::successors;

use f4_core::maths::Transform;
use f4_formats::nif::{
    Block, Link, Nif,
    animation::{Controller as ControllerBlock, Curve, Key, Keys, ValueInterpolator},
    particles::{MeshEmitter, ModifierController, ParticleParts, ParticleSystem, PlanarCollider},
    shape::TriShape,
};
use glam::Vec3;
use half::f16;

use super::{
    Cloud, Controller, Effect, Origin, Step, System,
    change::{Axis, Change, Decay, Symmetry},
    clock::{Clock, Schedule, with_directions},
    collide::{Collider, Shape},
    emit::{Choice, Counter, Source, Surface, Triangle},
};
use crate::mesh::places;

impl System {
    /// A particle system of a mesh that is at this place in the world.
    ///
    /// There is none if it does not run by itself: most wait for an animation that turns them on.
    pub fn new(mesh: &Nif, system: Link, place: &Transform) -> Option<Self> {
        let Some(Block::NiParticleSystem(block)) = mesh.get(system) else { return None };
        let places = places(mesh, place);
        let mut space = places[system.0?]?;
        if block.world_space {
            space = Transform { scale: space.scale, ..Transform::IDENTITY };
        }
        Builder { mesh, places, to_particles: space.inverse() }.system(block, space)
    }
}

struct Builder<'a> {
    mesh: &'a Nif,
    /// Where each block is in the world.
    places: Vec<Option<Transform>>,
    to_particles: Transform,
}

impl Builder<'_> {
    fn system(&self, block: &ParticleSystem, place: Transform) -> Option<System> {
        let Some(Block::NiPSysData(data)) = self.mesh.get(block.data) else { return None };
        let mut modifiers: Vec<_> =
            block.modifiers.iter().filter_map(|&link| Some((link, self.mesh.get(link)?))).collect();
        modifiers.sort_by_key(|(_, modifier)| modifier.modifier().map(|modifier| modifier.order));

        // Controllers go by the name of what they change.
        let (mut origins, mut steps) = (Vec::new(), Vec::new());
        let (mut origin_names, mut step_names) = (Vec::new(), Vec::new());
        for (_, modifier) in modifiers {
            let Some(common) = modifier.modifier() else { continue };
            if let Some(origin) = self.origin(modifier) {
                origins.push(origin);
                origin_names.push(common.name);
            } else if let Some(change) = self.change(modifier, &data.parts) {
                steps.push(Step { active: common.active, change });
                step_names.push(common.name);
            }
        }
        let named = |controller: &ModifierController| {
            let find = |names: &[_]| names.iter().position(|&name| name == controller.modifier);
            (find(&origin_names), find(&step_names))
        };
        let mut controllers = Vec::new();
        for (clock, block) in controllers_of(self.mesh, block.geometry.placed.object.controller) {
            if let (Some(clock), Some(effect)) = (Clock::new(clock), self.effect(block, named)) {
                controllers.push(Controller { clock, effect });
            }
        }
        let longest_gap = controllers.iter().find_map(|Controller { clock, effect }| match effect {
            Effect::Emission { origin, .. } => Some(clock.repeats().then_some(origins[*origin].emitter.life_span[0])),
            _ => None,
        })?;
        let cloud = Cloud {
            place,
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
        };
        Some(System { controllers, longest_gap, cloud })
    }

    /// What a controller does. Those that change something else are not ported.
    fn effect(
        &self,
        block: &Block,
        named: impl Fn(&ModifierController) -> (Option<usize>, Option<usize>),
    ) -> Option<Effect> {
        Some(match block {
            Block::NiPSysUpdateCtlr(_) => Effect::Particles,
            Block::NiPSysEmitterCtlr(emitter) => {
                let rate = numbers(self.mesh, emitter.controller.controller.interpolator)?;
                let shown = self.switch(emitter.visibility)?.keys;
                let (origin, _) = named(&emitter.controller);
                let schedule = Schedule { shown, rate, last: None };
                Effect::Emission { origin: origin?, schedule, counter: Counter::default() }
            }
            Block::NiPSysModifierActiveCtlr(controller) => {
                let (_, step) = named(controller);
                Effect::Active { step: step?, values: self.switch(controller.controller.interpolator)? }
            }
            Block::NiPSysEmitterSpeedCtlr(controller) => {
                let (origin, _) = named(controller);
                Effect::Speed { origin: origin?, values: numbers(self.mesh, controller.controller.interpolator)? }
            }
            Block::NiPSysGravityStrengthCtlr(controller) => {
                let (_, step) = named(controller);
                Effect::Strength { step: step?, values: numbers(self.mesh, controller.controller.interpolator)? }
            }
            Block::NiVisController(controller) => Effect::Shown(self.switch(controller.interpolator)?),
            _ => return None,
        })
    }

    fn switch(&self, interpolator: Link) -> Option<Keys<u8>> {
        const NO_VALUE: u8 = 2;
        let Some(Block::NiBoolInterpolator(interpolator)) = self.mesh.get(interpolator) else { return None };
        let &ValueInterpolator { value, keys } = &**interpolator;
        match self.mesh.get(keys) {
            Some(Block::NiBoolData(keys)) if !keys.keys.is_empty() => Some((**keys).clone()),
            _ => (value != NO_VALUE).then(|| constant(value)),
        }
    }

    /// Where an object is in the space of the particles.
    fn place(&self, object: Link) -> Option<Transform> {
        Some(self.to_particles * (*self.places.get(object.0?)?)?)
    }

    fn axis(&self, object: Link, direction: Vec3) -> Option<Axis> {
        let place = self.place(object)?;
        Some(Axis { origin: place.translation, direction: (place.rotation * direction).normalize_or_zero() })
    }

    fn origin(&self, modifier: &Block) -> Option<Origin> {
        let (emitter, source, node) = match modifier {
            Block::NiPSysBoxEmitter(block) => (&block.emitter, Source::Box(block.size), block.node),
            Block::NiPSysSphereEmitter(block) => {
                (&block.emitter, Source::Sphere { radius: block.sphere_radius }, block.node)
            }
            Block::NiPSysCylinderEmitter(block) => {
                let source = Source::Cylinder { radius: block.cylinder_radius, height: block.height };
                (&block.emitter, source, block.node)
            }
            Block::NiPSysMeshEmitter(block) => (&block.emitter, Source::Surface(self.surface(block)?), Link(None)),
            _ => return None,
        };
        Some(Origin { emitter: emitter.clone(), source, place: self.place(node).unwrap_or_default() })
    }

    /// The triangles that particles come from. Starting at corners or edges is not ported, as no mesh has it.
    fn surface(&self, block: &MeshEmitter) -> Option<Surface> {
        const MIDDLE_OF_FACE: u32 = 1;
        const SURFACE_OF_FACE: u32 = 3;
        const ALONG_NORMALS: u32 = 0;
        if !matches!(block.origin, MIDDLE_OF_FACE | SURFACE_OF_FACE) {
            return None;
        }
        let shapes: Vec<_> = block
            .shapes
            .iter()
            .filter_map(|&link| {
                let scale = (*self.places.get(link.0?)?)?.scale;
                Some((self.place(link)?, Choice::new(self.triangles(self.mesh.get(link)?.shape()?, scale))))
            })
            .collect();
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

    /// What a modifier does. Those that make particles out of others, or move them with the mesh, are not ported.
    fn change(&self, modifier: &Block, parts: &ParticleParts) -> Option<Change> {
        Some(match modifier {
            Block::NiPSysAgeDeathModifier(_) => Change::Age,
            Block::NiPSysPositionModifier(_) => Change::Move,
            Block::NiPSysRotationModifier(block) => Change::Turn { turn: (**block).clone(), has_axes: parts.axes },
            Block::BSPSysSimpleColorModifier(block) => Change::Color((**block).clone()),
            Block::BSPSysScaleModifier(block) => Change::Scale(block.scales.clone()),
            Block::BSPSysSubTexModifier(block) => Change::Frames((**block).clone()),
            Block::BSWindModifier(block) => Change::Wind(block.strength),
            Block::BSPSysLODModifier(block) => {
                Change::Distance { range: [block.begin, block.end], number: block.emit_scale, size: block.size_scale }
            }
            Block::NiPSysGravityModifier(block) => {
                const TO_POINT: u32 = 1;
                let mut axis = self.axis(block.object, block.axis)?;
                if block.world_aligned {
                    let rotation = self.mesh.get(block.object)?.placed()?.transform.rotation;
                    axis.direction = (rotation * block.axis).normalize_or_zero();
                }
                Change::Gravity {
                    axis,
                    to_point: block.kind == TO_POINT,
                    strength: block.strength,
                    turbulence: block.turbulence * block.turbulence_scale * 500.0,
                    decay: block.decay,
                }
            }
            Block::NiPSysDragModifier(block) => Change::Drag {
                axis: self.axis(block.object, block.axis)?,
                percentage: block.percentage,
                range: block.range,
                falloff: block.falloff,
            },
            Block::NiPSysBombModifier(block) => Change::Bomb {
                axis: self.axis(block.object, block.axis)?,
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
            },
            Block::NiPSysColliderManager(block) => Change::Collide(self.colliders(block.collider)),
            _ => return None,
        })
    }

    fn colliders(&self, first: Link) -> Vec<Collider> {
        let get = |link: Link| {
            let (block, shape) = match self.mesh.get(link)? {
                Block::NiPSysPlanarCollider(plane) => (&plane.collider, self.rectangle(plane)),
                Block::NiPSysSphericalCollider(sphere) => {
                    let place = self.place(sphere.collider.object).unwrap_or_default();
                    (&sphere.collider, Shape::Sphere { center: place.translation, radius: sphere.radius * place.scale })
                }
                _ => return None,
            };
            Some((block.next, Collider { shape, bounce: block.bounce, removes: block.remove }))
        };
        let all = successors(get(first), |&(next, _)| get(next)).take(self.mesh.blocks.len());
        all.map(|(_, collider)| collider).collect()
    }

    fn rectangle(&self, plane: &PlanarCollider) -> Shape {
        let place = self.place(plane.collider.object).unwrap_or_default();
        let side = |axis: Vec3, length: f32| {
            let half = length * place.scale * 0.5;
            (place.rotation * axis, half * half)
        };
        let normal = place.rotation * plane.x_axis.cross(plane.y_axis);
        Shape::Rectangle {
            center: place.translation,
            normal: normal.normalize_or_zero(),
            sides: [side(plane.x_axis, plane.width), side(plane.y_axis, plane.height)],
        }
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
