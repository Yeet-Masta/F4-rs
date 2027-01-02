//! A model on somebody as it is drawn: loaded, moved by its animations, and with each part on its bone.

use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::{Link, Nif};

use super::super::{
    attach::{Found, Seat, seats},
    model::{Motion, SEQUENCE, Stage},
};
use crate::{
    mesh::{Place, parts},
    moving::{self, Moving, Start},
};

/// Whom a model hangs on.
pub trait Holder {
    /// What they have with a name.
    fn find(&self, name: &Name) -> Found;

    /// The [text of their race](super::super::attach::Technique::of_race) for one of the model, if it has one.
    fn race_text(&self, _text: &str) -> Option<String> {
        None
    }

    /// Where a bone is in the world, or the root of the body without a name.
    fn place(&self, bone: Option<&Name>) -> Option<Transform>;
}

/// A behavior graph that moves a model.
pub trait Graph {
    /// Begins at an age, in seconds.
    fn start(&mut self, age: f32);

    /// Lets time go on, and gives what has moved in the mesh.
    fn update(&mut self, seconds: f32) -> Vec<moving::Change>;

    /// Sends an event, and says whether the graph took it.
    fn send(&mut self, event: &str) -> bool;
}

/// A model without a behavior graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoGraph {}

impl Graph for NoGraph {
    fn start(&mut self, _: f32) {
        match *self {}
    }

    fn update(&mut self, _: f32) -> Vec<moving::Change> {
        match *self {}
    }

    fn send(&mut self, _: &str) -> bool {
        match *self {}
    }
}

/// A model with what moves it and where its parts sit.
#[derive(Clone, Debug)]
pub struct Puppet<G = NoGraph> {
    /// With everything where it is now.
    mesh: Nif,
    moving: Moving,
    graph: Option<G>,
    /// The [`SEQUENCE`], if it has one and no graph.
    sequence: Option<usize>,
    /// On which bones the parts are, once it hangs on somebody.
    seats: Vec<Seat>,
    /// How long it has been there, in seconds.
    now: f32,
    /// What has changed in the last step.
    changes: Vec<moving::Change>,
}

/// A shape of a model that is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// Which block of the mesh it is.
    pub block: usize,
    /// Where that is which `place` and `bones` are relative to.
    pub origin: Transform,
    /// Its place there.
    pub place: Place,
    /// The places that bones of the model give to what they move. Empty if there are none.
    pub bones: Vec<Transform>,
}

impl<G: Graph> Puppet<G> {
    /// A model that has just been loaded, with the behavior graph that it brings.
    pub fn new(mesh: Nif, graph: Option<G>) -> Self {
        let moving = Moving::new(&mesh);
        let sequence = moving.find(SEQUENCE).filter(|_| graph.is_none());
        Self { mesh, moving, graph, sequence, seats: Vec::new(), now: 0.0, changes: Vec::new() }
    }

    /// The mesh, with everything where it is now.
    pub fn mesh(&self) -> &Nif {
        &self.mesh
    }

    /// The place of its root, which [`Model::place`](super::super::model::Model::place) sets for what hangs on nothing,
    /// or turns. Nothing if the mesh is empty.
    pub fn root_mut(&mut self) -> Option<&mut Transform> {
        let root = self.mesh.roots.first()?.0?;
        Some(&mut self.mesh.blocks.get_mut(root)?.placed_mut()?.transform)
    }

    /// What has changed in the last step, such as looks. Particle systems [follow](crate::particles::System::follow) it.
    pub fn changes(&self) -> &[moving::Change] {
        &self.changes
    }

    /// What one sees of it, if it hangs on somebody or stands in `parent`, the node of its cell for effects.
    pub fn drawn(&mut self, holder: Option<&impl Holder>, parent: &Transform) -> Vec<Drawn> {
        let roots = self.mesh.roots.clone();
        let free = [(None, roots.clone())];
        let hanging = self.seats.iter().map(|seat| (Some(&seat.bone), vec![seat.node]));
        let mut drawn = Vec::new();
        for (bone, roots) in hanging.chain(free.into_iter().filter(|_| self.seats.is_empty())) {
            let origin = match (bone, holder) {
                (Some(bone), Some(holder)) => holder.place(bone.as_ref()).or_else(|| holder.place(None)),
                _ => Some(*parent),
            };
            let Some(origin) = origin else { continue };
            self.mesh.roots = roots;
            let parts = parts(&self.mesh).into_iter();
            drawn.extend(parts.map(|part| Drawn { block: part.block, origin, place: part.place, bones: part.bones }));
        }
        self.mesh.roots = roots;
        drawn
    }

    /// Takes all parts off that have bones of their own, so that they can sit there.
    fn seat(&mut self, holder: &impl Holder) {
        // The parts are still in the root only the first time. Another body gets them at the same bones.
        if !self.seats.is_empty() {
            return;
        }
        self.seats = seats(&self.mesh, |name| holder.find(name), |text| holder.race_text(text));
        let parts: Vec<Link> = self.seats.iter().filter(|seat| seat.sits_exactly).map(|seat| seat.node).collect();
        for &root in &self.mesh.roots {
            let root = root.0.and_then(|root| self.mesh.blocks.get_mut(root)?.node_mut());
            root.into_iter().for_each(|root| root.children.retain(|child| !parts.contains(child)));
        }
        for part in parts {
            let part = part.0.and_then(|part| self.mesh.blocks.get_mut(part)?.placed_mut());
            part.into_iter().for_each(|part| part.transform = Transform::IDENTITY);
        }
    }

    fn take(&mut self, changes: Vec<moving::Change>) {
        changes.iter().for_each(|change| change.place(&mut self.mesh));
        self.changes = changes;
    }
}

/// A model and whom it hangs on, for [`Model::update`](super::super::model::Model::update).
#[derive(Debug)]
pub struct OnStage<'a, G, H> {
    /// The model, once it is loaded.
    pub puppet: Option<&'a mut Puppet<G>>,
    /// Whom it hangs on, if they are there. Nobody for what stands in its cell or hangs on the camera.
    pub holder: Option<&'a H>,
}

impl<G: Graph, H: Holder> Stage for OnStage<'_, G, H> {
    fn is_loaded(&mut self) -> bool {
        self.puppet.is_some()
    }

    fn start(&mut self, scale: f32, age: f32) {
        let Some(puppet) = &mut self.puppet else { return };
        if let Some(root) = puppet.root_mut() {
            // As in the original, this takes the place of the size that the file has, if it is not the usual one.
            root.scale = if scale == 1.0 { root.scale } else { scale };
        }
        puppet.now = 0.0;
        if let Some(graph) = &mut puppet.graph {
            graph.start(age);
        } else if let Some(sequence) = puppet.sequence {
            // It goes on where it would be by now.
            puppet.moving.set_phase(sequence, age);
            puppet.moving.start(sequence, &Start { from_beginning: false, ..Start::default() });
        }
        let changes = puppet.moving.update(0.0);
        puppet.take(changes);
    }

    fn attach(&mut self) -> bool {
        let (Some(puppet), Some(holder)) = (&mut self.puppet, self.holder) else { return false };
        puppet.seat(holder);
        true
    }

    fn change_body(&mut self, _: bool) {
        // Bones are asked for by name in each picture, and `holder` is the other body already.
    }

    fn animate(&mut self, seconds: f32) -> Motion {
        let Some(puppet) = &mut self.puppet else { return Motion::Graph };
        puppet.now += seconds;
        let mut changes = puppet.moving.update(puppet.now);
        changes.extend(puppet.graph.iter_mut().flat_map(|graph| graph.update(seconds)));
        puppet.take(changes);
        match puppet.sequence.and_then(|sequence| puppet.moving.sequences().get(sequence)) {
            Some(sequence) if sequence.repeats => Motion::Repeats,
            Some(_) => Motion::Ends,
            None => Motion::Graph,
        }
    }

    fn stop_sequence(&mut self) {
        let Some(puppet) = &mut self.puppet else { return };
        if let Some(sequence) = puppet.sequence {
            puppet.moving.stop(sequence, 0.0);
        }
    }

    fn finish(&mut self) -> bool {
        let graph = self.puppet.as_mut().and_then(|puppet| puppet.graph.as_mut());
        graph.is_some_and(|graph| graph.send(super::super::model::LAST_EVENT))
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_formats::nif::{
        Block,
        object::{Node, Object, Placed, Text, TextListData},
        shape::{Geometry, TriShape, VertexLayout},
    };
    use glam::Vec3;

    use super::*;

    fn at(x: f32) -> Transform {
        Transform { translation: Vec3::X * x, ..Transform::IDENTITY }
    }

    fn placed(text: Option<usize>, x: f32) -> Placed {
        let extra_data = text.into_iter().map(|text| Link(Some(text))).collect();
        let object = Object { name: Name::new("Part"), extra_data, controller: Link(None) };
        Placed { object, flags: 0, transform: at(x), collision: Link(None) }
    }

    fn node(text: Option<usize>, x: f32, children: &[usize]) -> Block {
        let children = children.iter().map(|&child| Link(Some(child))).collect();
        Block::NiNode(Box::new(Node { placed: placed(text, x), children }))
    }

    fn shape(x: f32) -> Block {
        let geometry = Geometry {
            placed: placed(None, x),
            bound: Sphere::default(),
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: 0 },
        };
        Block::BSTriShape(Box::new(TriShape { geometry, vertex_count: 0, triangles: Vec::new(), vertices: Vec::new() }))
    }

    fn text(text: &str) -> Block {
        Block::NiStringsExtraData(Box::new(TextListData { name: Name::new("AttachT"), texts: vec![Text(text.into())] }))
    }

    /// Two parts, one for the head and one for a tail. The places of their shapes are 1 and 2 in them.
    fn mesh() -> Nif {
        let texts = ["MultiTechnique", "NamedNode&Head", "NamedNode&Tail"].map(text);
        let mut blocks = vec![
            node(Some(5), 50.0, &[1, 2]),
            node(Some(6), 7.0, &[3]),
            node(Some(7), 7.0, &[4]),
            shape(1.0),
            shape(2.0),
        ];
        blocks.extend(texts);
        Nif { blocks, roots: vec![Link(Some(0))] }
    }

    /// Somebody at 1000, whose head is at 1100. They have no tail.
    struct Person;

    impl Holder for Person {
        fn find(&self, name: &Name) -> Found {
            if name.eq_ignore_ascii_case("Head") { Found::Node } else { Found::Nothing }
        }

        fn place(&self, bone: Option<&Name>) -> Option<Transform> {
            Some(at(if bone.is_some() { 1100.0 } else { 1000.0 }))
        }
    }

    fn places(puppet: &mut Puppet, holder: Option<&Person>) -> Vec<(usize, f32)> {
        let drawn = puppet.drawn(holder, &at(20.0)).into_iter();
        drawn.map(|drawn| (drawn.block, (drawn.origin * drawn.place.in_mesh()).translation.x)).collect()
    }

    #[test]
    fn parts_sit_on_their_bones() {
        let mut puppet = Puppet::new(mesh(), None);
        // In a cell: that of effects is at 20, the root at 50, each part at 7.
        assert_eq!(places(&mut puppet, None), [(3, 78.0), (4, 79.0)]);
        assert!(OnStage { puppet: Some(&mut puppet), holder: Some(&Person) }.attach());
        // What has no bone is at the root of the body.
        assert_eq!(places(&mut puppet, Some(&Person)), [(3, 1101.0), (4, 1002.0)]);
        // Again, as for another body.
        assert!(OnStage { puppet: Some(&mut puppet), holder: Some(&Person) }.attach());
        assert_eq!(places(&mut puppet, Some(&Person)), [(3, 1101.0), (4, 1002.0)]);
        assert_eq!(puppet.mesh().roots, [Link(Some(0))]);
    }

    /// Somebody who has lost their head since the model sits on it.
    struct Headless;

    impl Holder for Headless {
        fn find(&self, name: &Name) -> Found {
            Person.find(name)
        }

        fn place(&self, bone: Option<&Name>) -> Option<Transform> {
            bone.is_none().then(|| at(1000.0))
        }
    }

    #[test]
    fn parts_without_their_bone_go_to_the_root() {
        let mut puppet = Puppet::<NoGraph>::new(mesh(), None);
        OnStage { puppet: Some(&mut puppet), holder: Some(&Headless) }.attach();
        let drawn = puppet.drawn(Some(&Headless), &at(20.0));
        assert_eq!(drawn.iter().map(|drawn| drawn.origin).collect::<Vec<_>>(), [at(1000.0); 2]);
    }

    #[test]
    fn models_wait_until_they_are_loaded() {
        let mut stage = OnStage::<NoGraph, Person> { puppet: None, holder: Some(&Person) };
        assert!(!stage.is_loaded() && !stage.attach());
        let mut puppet = Puppet::<NoGraph>::new(mesh(), None);
        let mut stage = OnStage::<_, Person> { puppet: Some(&mut puppet), holder: None };
        assert!(stage.is_loaded() && !stage.attach() && !stage.finish());
        stage.start(2.0, 0.0);
        assert_eq!(stage.animate(1.0), Motion::Graph);
        assert_eq!(puppet.root_mut().map(|root| root.scale), Some(2.0));
        // The usual size leaves that of the file, and another one takes its place.
        let mut size_of_file_and = |scale| {
            puppet.root_mut().unwrap().scale = 3.0;
            OnStage::<_, Person> { puppet: Some(&mut puppet), holder: None }.start(scale, 0.0);
            puppet.root_mut().map(|root| root.scale)
        };
        assert_eq!([1.0, 2.0].map(&mut size_of_file_and), [Some(3.0), Some(2.0)]);
    }
}
