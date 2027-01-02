//! What changes with time in a cell: smoke, steam, dust, screens that flicker and so on.

use std::sync::Arc;

use f4_core::random::Random;
use f4_formats::{
    material::Tiling,
    nif::{Block, Link, Nif},
};
use f4_render::{
    FrameBuffer, View,
    effect_pass::{Look, Slot, Sprite, Squares},
    is_seen,
    mesh::Mesh,
};
use f4_scene::particles::{LookChanges, Particle, Surroundings, System};
use glam::{Vec3, Vec4};
use wgpu::{Device, TextureView};

use super::draw::Placed;

/// What changes with time in a cell: all particles, and other effects whose look changes.
pub struct Clouds {
    clouds: Vec<Cloud>,
    random: Random,
    /// How long they have moved.
    seconds: f32,
}

/// Something that changes with time, and how it looks.
pub struct Cloud {
    pub shape: Shape,
    pub look: Look,
    pub changes: LookChanges,
    pub textures: [(Slot, TextureView); 5],
    pub tiling: Tiling,
}

/// What a [`Cloud`] is made of.
pub enum Shape {
    /// The particles of a system.
    Particles {
        system: System,
        /// Where the mesh is that they come from.
        origin: Vec3,
        /// Whether each has a color of its own. The others are white.
        have_colors: bool,
    },
    /// Triangles that stay the same.
    Triangles { mesh: Arc<Mesh>, place: Placed },
}

impl Clouds {
    /// Nothing yet. What is random is the same each time, so that pictures are too.
    pub fn new() -> Self {
        const SEED: u32 = 1;
        Self { clouds: Vec::new(), random: Random::new(SEED), seconds: 0.0 }
    }

    /// Adds something that changes.
    pub fn add(&mut self, cloud: Cloud) {
        self.clouds.push(cloud);
    }

    /// How many particle systems there are.
    pub fn count(&self) -> usize {
        self.clouds.iter().filter(|cloud| matches!(cloud.shape, Shape::Particles { .. })).count()
    }

    /// Lets so much time go by that smoke has risen and as much is gone as is new.
    pub fn settle(&mut self, camera: Vec3, wind: Vec3) {
        const STEPS: usize = 300;
        const STEP: f32 = 1.0 / 30.0;
        for _ in 0..STEPS {
            self.go_on(STEP, camera, wind);
        }
    }

    /// Lets everything change for some seconds, which should be less than one. `wind` is how far it blows in a second.
    pub fn go_on(&mut self, seconds: f32, camera: Vec3, wind: Vec3) {
        self.seconds += seconds;
        for Cloud { shape, look, changes, .. } in &mut self.clouds {
            changes.apply(self.seconds, look);
            if let Shape::Particles { system, origin, .. } = shape {
                let surroundings = Surroundings { wind, distance: camera.distance(*origin) };
                system.update(self.seconds, &surroundings, &mut self.random);
            }
        }
    }

    /// What there is of them, turned to a camera.
    pub fn all(&self, view: &View, on: (&Device, &FrameBuffer)) -> impl Iterator<Item = (&Cloud, Squares)> {
        self.clouds.iter().filter_map(move |cloud| Some((cloud, cloud.squares(view, on)?)))
    }

    /// What a camera sees of them.
    pub fn seen_from(&self, view: &View, on: (&Device, &FrameBuffer)) -> Vec<(&Cloud, Squares)> {
        self.all(view, on).filter(|(_, Squares { mesh, place })| is_seen(view, mesh, place.into())).collect()
    }
}

impl Cloud {
    /// What there is to draw for a camera. Particles can all be gone.
    fn squares(&self, view: &View, on: (&Device, &FrameBuffer)) -> Option<Squares> {
        match &self.shape {
            Shape::Particles { system, have_colors, .. } => {
                let sprites: Vec<_> =
                    system.particles().iter().map(|particle| sprite(particle, *have_colors)).collect();
                let look = self.look.sprites.as_ref().filter(|_| !sprites.is_empty())?;
                Some(look.squares(on, &sprites, system.bound(), system.place(), view))
            }
            Shape::Triangles { mesh, place } => Some(Squares { mesh: mesh.clone(), place: place.seen_from(view) }),
        }
    }
}

/// What one sees of a particle.
fn sprite(particle: &Particle, has_color: bool) -> Sprite {
    let &Particle { position, velocity, color, radius, size, angle, frame, .. } = particle;
    Sprite {
        position,
        velocity,
        color: if has_color { color } else { Vec4::ONE },
        size: radius * size,
        angle,
        frame,
        part_of_life: particle.part_of_life(),
    }
}

/// The particle systems of a mesh that one can see.
pub fn systems(mesh: &Nif) -> Vec<Link> {
    const HIDDEN: u32 = 1;
    let mut systems = Vec::new();
    let mut left: Vec<_> = mesh.roots.iter().rev().copied().collect();
    // A file whose nodes are in each other must not stop the program.
    for _ in 0..mesh.blocks.len() {
        let Some(link) = left.pop() else { break };
        let Some(block) = mesh.get(link) else { continue };
        if block.placed().is_none_or(|placed| placed.flags & HIDDEN != 0) {
            continue;
        }
        if let Block::NiParticleSystem(_) = block {
            systems.push(link);
        }
        let children = block.node().map_or(&[][..], |node| &node.children);
        let shown = match block {
            Block::NiSwitchNode(switch) => {
                usize::try_from(switch.index).ok().and_then(|index| children.get(index..=index))
            }
            _ => Some(children),
        };
        left.extend(shown.unwrap_or_default().iter().rev());
    }
    systems
}

/// How a mesh says that a texture goes on past its edges.
pub fn tiling(clamp: u8) -> Tiling {
    const TO_TOP_AND_BOTTOM: u8 = 1 << 0;
    const TO_THE_SIDES: u8 = 1 << 1;
    Tiling { u: clamp & TO_THE_SIDES != 0, v: clamp & TO_TOP_AND_BOTTOM != 0 }
}

#[cfg(test)]
mod tests {
    use f4_core::{
        maths::{Sphere, Transform},
        name::Name,
    };
    use f4_formats::nif::{
        object::{Node, Object, Placed, SwitchNode},
        particles::ParticleSystem,
        shape::{Geometry, VertexLayout},
    };

    use super::*;

    #[test]
    fn particles_are_seen_as_they_are() {
        let mut particle = Particle::default();
        (particle.position, particle.velocity) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(-4.0, 5.0, 6.0));
        particle.color = Vec4::new(0.1, 0.2, 0.3, 0.4);
        (particle.radius, particle.size) = (8.0, 0.75);
        (particle.angle, particle.frame) = (0.9, 7);
        (particle.age, particle.life_span) = (1.5, 6.0);
        let expected = Sprite {
            position: Vec3::new(1.0, 2.0, 3.0),
            velocity: Vec3::new(-4.0, 5.0, 6.0),
            color: Vec4::new(0.1, 0.2, 0.3, 0.4),
            size: 6.0,
            angle: 0.9,
            frame: 7,
            part_of_life: 0.25,
        };
        assert_eq!(sprite(&particle, true), expected);
        assert_eq!(sprite(&particle, false), Sprite { color: Vec4::ONE, ..expected });
    }

    fn placed(flags: u32) -> Placed {
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
        Placed { object, flags, transform: Transform::IDENTITY, collision: Link(None) }
    }

    fn node(flags: u32, children: &[usize]) -> Node {
        Node { placed: placed(flags), children: children.iter().map(|&child| Link(Some(child))).collect() }
    }

    fn system(flags: u32) -> Block {
        let geometry = Geometry {
            placed: placed(flags),
            bound: Sphere::default(),
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: 0 },
        };
        let (data, modifiers) = (Link(None), Vec::new());
        Block::NiParticleSystem(Box::new(ParticleSystem {
            geometry,
            fade: [0; 4],
            data,
            world_space: false,
            modifiers,
        }))
    }

    #[test]
    fn hidden_systems_are_not_there() {
        const HIDDEN: u32 = 1;
        let blocks = vec![
            Block::NiNode(Box::new(node(0, &[1, 2, 3, 4]))),
            system(0),
            system(HIDDEN),
            Block::NiNode(Box::new(node(HIDDEN, &[5]))),
            Block::NiSwitchNode(Box::new(SwitchNode { node: node(0, &[5, 6]), flags: 0, index: 1 })),
            system(0),
            system(0),
        ];
        let mut mesh = Nif { blocks, roots: vec![Link(Some(0))] };
        assert_eq!(systems(&mesh), [1, 6].map(|number| Link(Some(number))));
        // A switch can be off.
        let Block::NiSwitchNode(switch) = &mut mesh.blocks[4] else { panic!("no switch") };
        switch.index = -1;
        assert_eq!(systems(&mesh), [Link(Some(1))]);
    }

    #[test]
    fn nodes_in_each_other_end() {
        let blocks = vec![Block::NiNode(Box::new(node(0, &[0, 1]))), system(0)];
        systems(&Nif { blocks, roots: vec![Link(Some(0))] });
    }

    #[test]
    fn textures_go_on_as_the_mesh_says() {
        let all = [0, 1, 2, 3].map(tiling).map(|Tiling { u, v }| [u, v]);
        assert_eq!(all, [[false, false], [false, true], [true, false], [true, true]]);
    }
}
