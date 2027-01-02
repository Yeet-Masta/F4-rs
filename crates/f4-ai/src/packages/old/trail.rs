//! How companions follow the player into water and out of it again.
//!
//! Ways do not lead from land into water. So who follows the player remembers each place where the player got into the water
//! or out of it, goes to these one after the other, and does there what the player did.

use f4_forms::FormId;
use f4_save::extra::{SwimStep, SwimTrail};
use glam::Vec3;

/// On what the player moves, as far as it is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Footing {
    /// On the ground.
    Ground,
    /// In the water, or below it.
    Water,
}

/// A position on a navigation mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OnMesh {
    /// The position.
    pub position: Vec3,
    /// The navigation mesh that it is on, if it is known.
    pub mesh: Option<FormId>,
}

/// A place where the player got into the water or out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// The last place before.
    pub start: OnMesh,
    /// The first place after it.
    pub end: OnMesh,
    /// Where the player was from then on.
    pub to: Footing,
}

/// What somebody remembers of the player's way through water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trail {
    /// Where the player was last, if that was ever known, and on what.
    last: Option<(Footing, OnMesh)>,
    /// The places that are still ahead. The first one is next.
    steps: Vec<Step>,
}

impl Trail {
    /// Takes note of where the player is. Nothing happens as long as they are in the air.
    pub fn note(&mut self, footing: Option<Footing>, place: OnMesh) {
        let Some(footing) = footing else { return };
        if let Some((before, start)) = self.last
            && before != footing
        {
            self.steps.push(Step { start, end: place, to: footing });
        }
        self.last = Some((footing, place));
    }

    /// The next place to go to.
    pub fn next(&self) -> Option<&Step> {
        self.steps.first()
    }

    /// Goes on with the place after the next one.
    pub fn advance(&mut self) {
        if !self.steps.is_empty() {
            self.steps.remove(0);
        }
    }

    /// Forgets all places, because the player can be reached without them.
    pub fn clear(&mut self) {
        self.steps.clear();
    }

    /// What a save has of it.
    pub fn save(&self) -> SwimTrail {
        let mesh = |place: OnMesh| place.mesh.unwrap_or(FormId(0));
        let (state, leader) = self.last.map_or((0, OnMesh::default()), |(footing, place)| (number(footing), place));
        let steps = self.steps.iter().map(|step| SwimStep {
            start: step.start.position.to_array(),
            start_mesh: mesh(step.start),
            end: step.end.position.to_array(),
            end_mesh: mesh(step.end),
            enters_water: step.to == Footing::Water,
        });
        SwimTrail {
            leader: leader.position.to_array(),
            leader_mesh: mesh(leader),
            leader_state: state,
            steps: steps.collect(),
        }
    }

    /// What a save says. The places are the other way round afterwards, as in the original, which puts each that it reads
    /// in front of the others.
    pub fn load(saved: &SwimTrail) -> Self {
        let on_mesh = |position, mesh: FormId| OnMesh {
            position: Vec3::from_array(position),
            mesh: (mesh.0 != 0).then_some(mesh),
        };
        let footing = match saved.leader_state {
            0 => None,
            1 => Some(Footing::Ground),
            _ => Some(Footing::Water),
        };
        let steps = saved.steps.iter().rev().map(|step| Step {
            start: on_mesh(step.start, step.start_mesh),
            end: on_mesh(step.end, step.end_mesh),
            to: if step.enters_water { Footing::Water } else { Footing::Ground },
        });
        Self {
            last: footing.map(|footing| (footing, on_mesh(saved.leader, saved.leader_mesh))),
            steps: steps.collect(),
        }
    }
}

/// The number that saves have for it. 0 is not known.
fn number(footing: Footing) -> u32 {
    match footing {
        Footing::Ground => 1,
        Footing::Water => 2,
    }
}
