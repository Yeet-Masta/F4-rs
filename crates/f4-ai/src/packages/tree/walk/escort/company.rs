//! Those who are escorted.

use f4_world::ReferenceKey;

use super::{Escort, Escorted, Escorter, Scene, Targets};
use crate::packages::{places::Surroundings, tree::Outcome};

/// How somebody follows who is escorted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    /// How far behind they stay, at least and at most.
    pub range: [f32; 2],
    /// Whether they ride.
    pub rides: bool,
}

impl Escort {
    /// Finds the goal and those who are escorted. If that does not work, it fails.
    pub(in super::super) fn begin<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: impl FnOnce() -> Option<crate::packages::places::Area>,
        targets: impl FnOnce() -> Targets,
        escorter: &mut impl Escorter,
    ) -> Outcome {
        if self.goal(scene.world).is_none() {
            self.goal = goal();
            if self.goal(scene.world).is_none() {
                if !escorter.on_way().is_done {
                    escorter.stop();
                }
                return Outcome::Failed;
            }
        }
        self.prefers_roads = scene.inputs.prefers_roads.unwrap_or(true);
        self.gather(scene, targets, escorter);
        self.has_begun = true;
        if self.escorted.is_empty() { Outcome::Failed } else { Outcome::Continues }
    }

    /// Finds those who are escorted, as many as the package wants.
    fn gather<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        targets: impl FnOnce() -> Targets,
        escorter: &mut impl Escorter,
    ) {
        if escorter.gets_up_slowly(scene.is_near_player) {
            let guide = escorter.guide();
            if guide.is_on_furniture {
                escorter.get_up();
            } else if guide.is_busy_with_furniture {
                return;
            }
        } else {
            escorter.stand();
        }
        match targets() {
            Targets::One(target) => {
                let Some((target, escorted)) = target.and_then(|key| Some((key, escorter.escorted(key)?))) else {
                    return;
                };
                self.escorted.push(target);
                escorter.set_target(target);
                if escorted.is_player {
                    escorter.set_escorts_player(true);
                }
            }
            Targets::List(targets) => {
                let wanted = scene.inputs.count.unwrap_or(1) as usize;
                let lead = self.lead(scene);
                for target in targets.into_iter().flatten() {
                    if self.escorted.len() >= wanted {
                        break;
                    }
                    let Some(escorted) = escorter.escorted(target) else { continue };
                    let is_there = !escorted.is_disabled && !escorted.is_deleted;
                    if !is_there || target == scene.person || self.escorted.contains(&target) {
                        continue;
                    }
                    self.escorted.push(target);
                    if escorted.is_player {
                        escorter.set_escorts_player(true);
                    }
                    call(target, &escorted, lead, escorter);
                }
            }
        }
    }

    /// How the others follow.
    pub(super) fn lead<W: Surroundings>(&self, scene: &Scene<'_, W>) -> Lead {
        /// By how much they can be further behind than the goal is large, if the package says nothing else.
        const ROOM: f32 = 100.0;

        let radius = self.goal.as_ref().map_or(0.0, |area| area.radius(scene.world));
        let [least, most] = scene.inputs.range;
        Lead { range: [least.unwrap_or(radius), most.unwrap_or(radius + ROOM)], rides: scene.inputs.rides }
    }

    /// Calls those who do not follow, and forgets the first one who is gone. Gives the others, up to that one.
    ///
    /// Who is disabled is passed over.
    pub(super) fn call_all<W: Surroundings, E: Escorter>(
        &mut self,
        scene: &Scene<'_, W>,
        escorter: &mut E,
        mut visit: impl FnMut(&mut Self, ReferenceKey, &Escorted, &mut E),
    ) {
        let lead = self.lead(scene);
        for index in 0..self.escorted.len() {
            let person = self.escorted[index];
            let Some(escorted) = escorter.escorted(person) else {
                self.escorted.remove(index);
                return;
            };
            if escorted.is_disabled {
                continue;
            }
            if !escorted.follows {
                call(person, &escorted, lead, escorter);
            }
            visit(self, person, &escorted, escorter);
        }
    }
}

/// Lets somebody follow. Who sits has to get up first. The player does as they like.
pub(super) fn call(person: ReferenceKey, escorted: &Escorted, lead: Lead, escorter: &mut impl Escorter) {
    if escorted.is_player {
        return;
    }
    if escorted.is_on_furniture {
        escorter.let_get_up(person);
    } else {
        escorter.lead(person, lead);
    }
}
