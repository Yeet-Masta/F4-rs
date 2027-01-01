//! The particles of a cell: smoke, steam, dust and so on.

use f4_core::random::Random;
use f4_formats::{
    material::Tiling,
    nif::{Block, Link, Nif},
};
use f4_render::{
    View,
    effect_pass::{Look, Slot, Sprite, Squares},
    is_seen,
};
use f4_scene::particles::{Particle, Surroundings, System};
use glam::{Vec3, Vec4};
use wgpu::{Device, TextureView};

/// All particles of a cell.
pub struct Clouds {
    clouds: Vec<Cloud>,
    random: Random,
    /// How long they have moved.
    seconds: f32,
}

/// The particles of a system and how they look.
pub struct Cloud {
    pub system: System,
    /// Where the mesh is that they come from.
    pub origin: Vec3,
    /// Whether each has a color of its own. The others are white.
    pub has_colors: bool,
    pub look: Look,
    pub textures: [(Slot, TextureView); 5],
    pub tiling: Tiling,
}

impl Clouds {
    /// Nothing yet. What is random is the same each time, so that pictures are too.
    pub fn new() -> Self {
        const SEED: u32 = 1;
        Self { clouds: Vec::new(), random: Random::new(SEED), seconds: 0.0 }
    }

    /// Adds the particles of a system.
    pub fn add(&mut self, cloud: Cloud) {
        self.clouds.push(cloud);
    }

    /// How many systems there are.
    pub fn count(&self) -> usize {
        self.clouds.len()
    }

    /// Lets so much time go by that smoke has risen and as much is gone as is new.
    pub fn settle(&mut self, camera: Vec3, wind: Vec3) {
        const STEPS: usize = 300;
        const STEP: f32 = 1.0 / 30.0;
        for _ in 0..STEPS {
            self.go_on(STEP, camera, wind);
        }
    }

    /// Lets particles move for some seconds, which should be less than one. `wind` is how far it blows in a second.
    pub fn go_on(&mut self, seconds: f32, camera: Vec3, wind: Vec3) {
        self.seconds += seconds;
        for Cloud { system, origin, .. } in &mut self.clouds {
            let surroundings = Surroundings { wind, distance: camera.distance(*origin) };
            system.update(self.seconds, &surroundings, &mut self.random);
        }
    }

    /// What a camera sees of them.
    pub fn seen_from(&self, view: &View, device: &Device) -> Vec<(&Cloud, Squares)> {
        let squares = self.clouds.iter().filter_map(|cloud| Some((cloud, cloud.squares(view, device)?)));
        squares.filter(|(_, Squares { mesh, place })| is_seen(view, mesh, place.into())).collect()
    }
}

impl Cloud {
    /// Its particles for a camera, if it has any.
    fn squares(&self, view: &View, device: &Device) -> Option<Squares> {
        let sprites: Vec<_> = self.system.particles().iter().map(|particle| self.sprite(particle)).collect();
        let look = self.look.sprites.as_ref().filter(|_| !sprites.is_empty())?;
        Some(look.squares(device, &sprites, self.system.bound(), self.system.place(), view))
    }

    fn sprite(&self, particle: &Particle) -> Sprite {
        let &Particle { position, velocity, color, radius, size, angle, frame, .. } = particle;
        Sprite {
            position,
            velocity,
            color: if self.has_colors { color } else { Vec4::ONE },
            size: radius * size,
            angle,
            frame,
            part_of_life: particle.part_of_life(),
        }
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
