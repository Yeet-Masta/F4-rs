//! What moves in a mesh, and who moves it.

use std::{collections::HashMap, iter::successors, mem::take};

use f4_core::name::Name;
use f4_formats::nif::{
    Block, Link, Nif,
    animation::{ControllerManager, MultiTargetController, SequenceItem, ShaderController},
    object::TextKey,
    particles::ModifierController,
    shape::Geometry,
};

use super::{
    Controller, Effect, Input, Mover, Moving,
    changes::{Color, EffectNumber, Number, ParticleNumber, SurfaceNumber},
    clock::{Clock, is_managed},
    mixing::Mixer,
    sequences::{Item, Sequence},
    sources::Source,
};

/// Everything that has controllers in a mesh, and what they do.
pub fn moving(mesh: &Nif) -> Moving {
    let mut builder = Builder { mesh, sources: HashMap::new(), moving: Moving::default() };
    let mut manager = None;
    for object in objects(mesh) {
        for (number, block) in controllers_of(mesh, object.controllers) {
            if let Block::NiControllerManager(block) = block {
                manager.get_or_insert((object.block, block));
            } else {
                builder.add_controller(number, object.block);
            }
        }
    }
    if let Some((root, manager)) = manager {
        builder.add_sequences(root, manager);
    }
    builder.moving
}

/// The block of a mesh with its sequences, and that of the object which has them.
pub(super) fn manager(mesh: &Nif) -> Option<(usize, usize)> {
    objects(mesh).iter().find_map(|object| {
        let mut controllers = controllers_of(mesh, object.controllers);
        let (number, _) = controllers.find(|(_, block)| matches!(block, Block::NiControllerManager(_)))?;
        Some((object.block, number))
    })
}

/// Adds the sequence in a block of a mesh to what moves in it already.
pub(super) fn add_sequence(moving: &mut Moving, mesh: &Nif, sequence: usize) {
    let Some((root, number)) = manager(mesh) else { return };
    let Some(Block::NiControllerManager(manager)) = mesh.blocks.get(number) else { return };
    let sources = moving.source_blocks.iter().enumerate().map(|(source, &block)| (block, source)).collect();
    let mut builder = Builder { mesh, sources, moving: take(moving) };
    let objects = builder.names(manager.names);
    builder.add_sequence(Link(Some(sequence)), root, &objects);
    *moving = builder.moving;
}

/// Something that can have controllers.
struct Object {
    block: usize,
    controllers: Link,
}

/// All objects from the roots down, in the order in which the original lets time go on for them. Shapes come before
/// their looks.
fn objects(mesh: &Nif) -> Vec<Object> {
    let mut objects = Vec::new();
    let mut is_done = vec![false; mesh.blocks.len()];
    let mut left: Vec<Link> = mesh.roots.iter().rev().copied().collect();
    while let Some(link) = left.pop() {
        let (Some(number), Some(block)) = (link.0, mesh.get(link)) else { continue };
        let Some(placed) = block.placed() else { continue };
        if std::mem::replace(&mut is_done[number], true) {
            continue;
        }
        objects.push(Object { block: number, controllers: placed.object.controller });
        for look in geometry(block).iter().flat_map(|geometry| [geometry.shader, geometry.alpha]) {
            if let (Some(block), Some(controllers)) = (look.0, mesh.get(look).and_then(controllers_of_look)) {
                objects.push(Object { block, controllers });
            }
        }
        // In these, time only goes on while something makes particles with them.
        if matches!(block, Block::BSMasterParticleSystem(_)) {
            continue;
        }
        left.extend(block.node().iter().flat_map(|node| node.children.iter().rev()));
    }
    objects
}

fn geometry(block: &Block) -> Option<&Geometry> {
    match block {
        Block::NiParticleSystem(system) => Some(&system.geometry),
        _ => block.shape().map(|shape| &shape.geometry),
    }
}

/// The first controller of a shader or of an alpha.
fn controllers_of_look(block: &Block) -> Option<Link> {
    Some(match block {
        Block::NiAlphaProperty(alpha) => alpha.object.controller,
        Block::BSLightingShaderProperty(shader) => shader.surface.shader.object.controller,
        Block::BSEffectShaderProperty(shader) => shader.shader.object.controller,
        Block::BSSkyShaderProperty(shader) => shader.shader.object.controller,
        Block::BSWaterShaderProperty(shader) => shader.shader.object.controller,
        _ => return None,
    })
}

/// The controllers of an object, with the numbers of their blocks.
fn controllers_of(mesh: &Nif, first: Link) -> impl Iterator<Item = (usize, &Block)> {
    let next = |&link: &Link| Some(mesh.get(link)?.controller()?.next);
    // A file with a circle of controllers must not stop the program.
    successors(Some(first), next).take(mesh.blocks.len()).filter_map(|link| Some((link.0?, mesh.get(link)?)))
}

struct Builder<'a> {
    mesh: &'a Nif,
    /// The number of the source of each interpolator. Several controllers can share one.
    sources: HashMap<usize, usize>,
    moving: Moving,
}

impl Builder<'_> {
    /// Adds the controller in a block, if it is one that changes something by itself or in sequences.
    fn add_controller(&mut self, number: usize, target: usize) -> Option<usize> {
        let block = self.mesh.blocks.get(number)?;
        let effect = self.effect(block, target)?;
        let controller = block.controller()?;
        self.moving.controllers.push(Controller {
            block: number,
            target,
            clock: Clock::of(controller),
            is_managed: is_managed(controller),
            effect,
        });
        Some(self.moving.controllers.len() - 1)
    }

    fn effect(&mut self, block: &Block, target: usize) -> Option<Effect> {
        Some(match block {
            Block::NiMultiTargetTransformController(group) => self.group(group),
            Block::NiTransformController(controller) => Effect::Place(self.input(controller.interpolator)),
            Block::NiVisController(controller) => Effect::Shown(self.input(controller.interpolator)),
            Block::NiLightDimmerController(controller) => {
                Effect::Number(Number::Brightness, self.input(controller.interpolator))
            }
            Block::NiLightRadiusController(controller) => {
                Effect::Number(Number::Reach, self.input(controller.interpolator))
            }
            Block::BSFrustumFOVController(controller) => {
                Effect::Number(Number::ViewWidth, self.input(controller.interpolator))
            }
            Block::BSNiAlphaPropertyTestRefController(controller) => {
                Effect::Number(Number::AlphaThreshold, self.input(controller.interpolator))
            }
            Block::NiLightColorController(light) => {
                const AMBIENT: u16 = 1;
                let color = if light.color & AMBIENT != 0 { Color::Ambient } else { Color::Diffuse };
                Effect::Color(color, self.input(light.controller.interpolator))
            }
            Block::BSEffectShaderPropertyFloatController(shader) => {
                Effect::Number(Number::Effect(EffectNumber::new(shader.variable)?), self.input_of(shader))
            }
            Block::BSLightingShaderPropertyFloatController(shader) => {
                Effect::Number(Number::Surface(SurfaceNumber::new(shader.variable)?), self.input_of(shader))
            }
            // An effect has only one color.
            Block::BSEffectShaderPropertyColorController(shader) if shader.variable == 0 => {
                Effect::Color(Color::Effect, self.input_of(shader))
            }
            Block::BSLightingShaderPropertyColorController(shader) => {
                let color = if shader.variable == 0 { Color::Specular } else { Color::Emissive };
                Effect::Color(color, self.input_of(shader))
            }
            Block::BSProceduralLightningController(lightning) => {
                Effect::Lightning(lightning.interpolators.map(|link| self.input(link)))
            }
            Block::NiPSysEmitterCtlr(emitter) => {
                let modifier = self.modifier(target, &emitter.controller)?;
                self.moving.life_spans.insert(modifier, life_span(self.mesh.blocks.get(modifier)?)?);
                let (rate, shown) =
                    (self.input(emitter.controller.controller.interpolator), self.input(emitter.visibility));
                Effect::Births { modifier, rate, shown }
            }
            Block::NiPSysModifierActiveCtlr(controller) => {
                let modifier = self.modifier(target, controller)?;
                Effect::Active { modifier, input: self.input(controller.controller.interpolator) }
            }
            _ => {
                let (number, controller) = particle_number(block)?;
                let modifier = self.modifier(target, controller)?;
                Effect::Particles { modifier, number, input: self.input(controller.controller.interpolator) }
            }
        })
    }

    fn input_of(&mut self, shader: &ShaderController) -> Input {
        self.input(shader.controller.interpolator)
    }

    fn input(&mut self, interpolator: Link) -> Input {
        /// Only the sequence with the largest share counts.
        const ONLY_STRONGEST: u8 = 1 << 1;
        let (flags, threshold) = match self.mesh.get(interpolator) {
            Some(Block::NiBlendFloatInterpolator(blend)) => (blend.flags, blend.threshold),
            Some(Block::NiBlendPoint3Interpolator(blend)) => (blend.flags, blend.threshold),
            Some(Block::NiBlendBoolInterpolator(blend)) => (blend.flags, blend.threshold),
            _ => return self.source(interpolator).map_or(Input::Nothing, Input::Source),
        };
        Input::Mixer(self.mixer(Mixer::new(threshold, flags & ONLY_STRONGEST != 0)))
    }

    fn mixer(&mut self, mixer: Mixer) -> usize {
        self.moving.mixers.push(mixer);
        self.moving.mixers.len() - 1
    }

    fn source(&mut self, interpolator: Link) -> Option<usize> {
        let block = interpolator.0?;
        if let Some(&source) = self.sources.get(&block) {
            return Some(source);
        }
        self.moving.sources.push(Source::new(self.mesh, interpolator)?);
        self.moving.source_blocks.push(block);
        let source = self.moving.sources.len() - 1;
        self.sources.insert(block, source);
        Some(source)
    }

    fn group(&mut self, group: &MultiTargetController) -> Effect {
        let targets = group.targets.iter().filter_map(|target| target.0);
        Effect::Group(targets.map(|target| self.mover(target)).collect())
    }

    fn mover(&mut self, target: usize) -> Mover {
        /// Only these are looked at while time goes on.
        const CAN_MOVE: u32 = 1 << 1;
        let placed = self.mesh.blocks.get(target).and_then(Block::placed);
        let can_move = placed.is_some_and(|placed| placed.flags & CAN_MOVE != 0);
        Mover { target, mixer: self.mixer(Mixer::new(0.0, false)), can_move }
    }

    /// The modifier that a controller of a particle system changes.
    fn modifier(&self, system: usize, controller: &ModifierController) -> Option<usize> {
        let Some(Block::NiParticleSystem(system)) = self.mesh.blocks.get(system) else { return None };
        let has_name = |link: &&Link| {
            let modifier = self.mesh.get(**link).and_then(Block::modifier);
            modifier.is_some_and(|modifier| modifier.name == controller.modifier)
        };
        system.modifiers.iter().find(has_name)?.0
    }

    fn add_sequences(&mut self, root: usize, manager: &ControllerManager) {
        self.moving.can_play = Clock::of(&manager.controller).is_running();
        let all = self.names(manager.names);
        for &link in &manager.sequences {
            // That of a part knows the objects of the part.
            let own = match self.mesh.get(link) {
                Some(Block::NiControllerSequence(sequence)) => match self.mesh.get(sequence.manager) {
                    Some(Block::NiControllerManager(own)) if own.names != manager.names => Some(self.names(own.names)),
                    _ => None,
                },
                _ => None,
            };
            self.add_sequence(link, root, own.as_ref().unwrap_or(&all));
        }
    }

    fn add_sequence(&mut self, link: Link, root: usize, objects: &HashMap<Name, usize>) {
        let Some(Block::NiControllerSequence(block)) = self.mesh.get(link) else { return };
        let items = block.items.iter().filter_map(|item| self.item(item, root, objects)).collect();
        let texts: &[TextKey] = match self.mesh.get(block.text_keys) {
            Some(Block::NiTextKeyExtraData(texts)) => &texts.keys,
            _ => &[],
        };
        self.moving.sequences.push(Sequence::new(block, texts, items));
    }

    /// The objects that sequences can find, by the names that they have in the scene.
    fn names(&self, names: Link) -> HashMap<Name, usize> {
        let Some(Block::NiDefaultAVObjectPalette(names)) = self.mesh.get(names) else { return HashMap::new() };
        let named = names.objects.iter().filter_map(|named| {
            let name = self.mesh.get(named.object)?.placed()?.object.name;
            Some((if name.is_empty() { Name::new(&named.name.0) } else { name }, named.object.0?))
        });
        named.collect()
    }

    /// One change of a sequence, if what it changes is there.
    fn item(&mut self, item: &SequenceItem, root: usize, objects: &HashMap<Name, usize>) -> Option<Item> {
        const NO_PRIORITY: u8 = u8::MAX;
        let source = self.source(item.interpolator)?;
        let &object = objects.get(&item.object).filter(|_| !item.object.is_empty())?;
        let mixer = if &*item.controller_kind == "NiTransformController" {
            self.place_mixer(object, root)
        } else {
            self.other_mixer(item, object)?
        };
        let priority = (item.priority != NO_PRIORITY).then_some(item.priority.cast_signed());
        Some(Item { source, mixer, priority, place: None })
    }

    /// The mixer for the place of an object. The controller that the object has for that gives way.
    fn place_mixer(&mut self, object: usize, root: usize) -> usize {
        let moves_object =
            |controller: &Controller| controller.target == object && matches!(controller.effect, Effect::Place(_));
        self.moving.controllers.retain(|controller| !moves_object(controller));
        let is_group = |controller: &Controller| matches!(controller.effect, Effect::Group(_));
        let group = self.moving.controllers.iter().position(is_group);
        if let Some(group) = group
            && let Effect::Group(movers) = &self.moving.controllers[group].effect
            && let Some(mover) = movers.iter().find(|mover| mover.target == object)
        {
            return mover.mixer;
        }
        let mover = self.mover(object);
        let mixer = mover.mixer;
        match group.map(|group| &mut self.moving.controllers[group].effect) {
            Some(Effect::Group(movers)) => movers.push(mover),
            _ => self.moving.controllers.insert(0, Controller::for_sequences(root, Effect::Group(vec![mover]))),
        }
        mixer
    }

    /// The mixer for anything else, in the controller that would change it without the sequence.
    fn other_mixer(&mut self, item: &SequenceItem, object: usize) -> Option<usize> {
        let look = geometry(self.mesh.blocks.get(object)?).and_then(|geometry| {
            let has_kind = |look: &Link| self.mesh.get(*look).is_some_and(|look| look.kind() == &*item.property);
            [geometry.shader, geometry.alpha].into_iter().find(has_kind)?.0
        });
        let target = look.unwrap_or(object);
        let is_it = |controller: &Controller| {
            let block = &self.mesh.blocks[controller.block];
            controller.target == target
                && block.kind() == &*item.controller_kind
                && controller_id(block).eq_ignore_ascii_case(&item.controller_id)
        };
        let found = self.moving.controllers.iter().position(is_it);
        let controller = match found {
            Some(found) => found,
            None => self.add_controller(item.controller.0?, target)?,
        };
        let input = self.moving.controllers[controller].effect.input(&item.interpolator_id)?;
        let mixer = match *input {
            Input::Mixer(mixer) => mixer,
            Input::Source(_) | Input::Nothing => {
                self.moving.mixers.push(Mixer::new(0.0, false));
                let mixer = self.moving.mixers.len() - 1;
                *input = Input::Mixer(mixer);
                mixer
            }
        };
        self.moving.controllers[controller].is_managed = true;
        Some(mixer)
    }
}

/// What tells controllers of one kind for the same object apart.
pub(super) fn controller_id(block: &Block) -> String {
    match block {
        Block::NiLightColorController(light) if light.color & 1 == 0 => "Diffuse".to_owned(),
        Block::NiLightColorController(_) => "Ambient".to_owned(),
        Block::BSProceduralLightningController(_) => "ProcLightningController".to_owned(),
        Block::BSEffectShaderPropertyFloatController(shader)
        | Block::BSEffectShaderPropertyColorController(shader)
        | Block::BSLightingShaderPropertyFloatController(shader)
        | Block::BSLightingShaderPropertyColorController(shader) => shader.variable.to_string(),
        Block::NiPSysEmitterCtlr(emitter) => emitter.controller.modifier.to_string(),
        Block::NiPSysModifierActiveCtlr(controller) => controller.modifier.to_string(),
        _ => particle_number(block).map(|(_, controller)| controller.modifier.to_string()).unwrap_or_default(),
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

/// How long the particles of an emitter last at least.
fn life_span(block: &Block) -> Option<f32> {
    Some(match block {
        Block::NiPSysBoxEmitter(emitter) => emitter.emitter.life_span[0],
        Block::NiPSysSphereEmitter(emitter) => emitter.emitter.life_span[0],
        Block::NiPSysCylinderEmitter(emitter) => emitter.emitter.life_span[0],
        Block::NiPSysMeshEmitter(emitter) => emitter.emitter.life_span[0],
        _ => return None,
    })
}
