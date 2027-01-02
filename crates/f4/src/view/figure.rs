//! Somebody or something with bones, and all that one sees of it where these are.

use std::{collections::HashMap, sync::Arc};

use f4_core::maths::Transform;
use f4_render::mesh::Mesh;
use f4_scene::{
    actor::{Actor, Hold, Worn},
    mesh::Place,
    model::Appearance,
};

use super::{
    draw::{Painter, Placed, Thing, Things},
    library::Model,
    limbs::Shape,
};

/// How each mesh hangs on the bones.
pub type Holds = HashMap<*const Mesh, Hold>;

/// An actor with what hangs on them.
pub struct Figure<'a> {
    /// What there is to draw, where the bones had it when it last [followed](Self::follow) them.
    pub things: Things<'a>,
    pub actor: Actor,
    pub holds: Holds,
}

/// An actor who is given what one sees of them.
pub struct Dressing<'a> {
    pub painter: Painter<'a>,
    pub actor: Actor,
    pub holds: Holds,
}

impl<'a> Dressing<'a> {
    /// Nobody sees anything of the actor yet.
    pub fn new(painter: Painter<'a>, actor: Actor) -> Self {
        Self { painter, actor, holds: Holds::new() }
    }

    /// Hangs a model on the bones, and gives its shapes. With `is_own` it is the mesh that has the bones.
    pub fn put_on(&mut self, look: &Appearance<'_>, model: &Model, is_own: bool) -> Vec<Shape> {
        let worn = if is_own { self.actor.own(&model.file) } else { self.actor.wear(&model.file) };
        let mut shapes = Vec::new();
        for Worn { block, hold } in worn {
            let Some(part) = model.parts.iter().find(|part| part.block == block) else { continue };
            self.holds.insert(Arc::as_ptr(&part.mesh), hold);
            shapes.push(Shape { mesh: part.mesh.clone(), file: model.file.clone(), block });
        }
        self.painter.add(look, model, &Transform::IDENTITY);
        shapes
    }

    /// All that hangs on the bones. What hangs on nothing is not seen in the original either.
    pub fn finish(self) -> Figure<'a> {
        let Self { painter, actor, holds } = self;
        let (mut things, _) = painter.finish();
        things.solid.retain(|thing| holds.contains_key(&Arc::as_ptr(&thing.mesh)));
        things.clear.retain(|thing| holds.contains_key(&Arc::as_ptr(&thing.mesh)));
        things.effects.retain(|thing| holds.contains_key(&Arc::as_ptr(&thing.mesh)));
        Figure { things, actor, holds }
    }
}

impl Figure<'_> {
    /// Moves everything to where the bones are now.
    pub fn follow(&mut self) {
        let Self { things, actor, holds } = self;
        things.solid.iter_mut().for_each(|thing| hang(thing, actor, holds));
        things.clear.iter_mut().for_each(|thing| hang(thing, actor, holds));
        things.effects.iter_mut().for_each(|thing| hang(thing, actor, holds));
    }
}

/// Moves something to where the bones have it.
fn hang<M, L>(thing: &mut Thing<M, L>, actor: &Actor, holds: &Holds) {
    let Some(hold) = holds.get(&Arc::as_ptr(&thing.mesh)) else { return };
    let mut places = actor.places(hold);
    let mesh = match hold {
        Hold::Fixed(_) => places.next().unwrap_or_default(),
        Hold::Skin(_) => {
            thing.bones.clear();
            thing.bones.extend(places);
            actor.place()
        }
    };
    thing.place = Placed { mesh, part: Place::default(), bounds: None };
}
