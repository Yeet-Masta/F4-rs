//! Escorting where the player is not close.

use super::{Escort, Escorter, Order, Scene, company::call};
use crate::packages::{places::Surroundings, tree::Outcome};

impl Escort {
    pub(super) fn go_on_far<W: Surroundings, E: Escorter>(
        &mut self,
        scene: &Scene<'_, W>,
        begin: impl FnOnce(&mut Self, &mut E) -> Outcome,
        escorter: &mut E,
    ) -> Outcome {
        if !self.has_begun {
            begin(self, escorter);
        }
        let place = if self.goal(scene.world).is_some() { self.place_of_goal(scene.world) } else { None };
        let Some((goal, radius)) = place.filter(|_| !self.escorted.is_empty()) else {
            if !escorter.on_way().is_done {
                escorter.stop();
            }
            return Outcome::Failed;
        };
        let guide = escorter.guide();
        let is_own_way = escorter.way() == self.way;
        let own_distance = escorter.rough_distance(None, goal);
        self.distances = [own_distance, f32::MAX];
        let least = scene.inputs.wait_distance.unwrap_or(0.0);
        let mut waits = false;
        self.call_all(scene, escorter, |escort, person, escorted, escorter| {
            if !escorted.is_player {
                return;
            }
            let distance = escorter.rough_distance(Some(person), goal);
            let is_far = escorted.place.space != guide.place.space
                || escorted.place.position.distance_squared(guide.place.position) > least * least;
            if is_far && own_distance < distance {
                escort.distances[1] = escort.distances[1].min(distance);
                waits = true;
            }
        });
        if waits {
            escorter.stop();
            self.delay = scene.settings.delay;
        } else if is_own_way && self.is_at_goal(scene, scene.person) {
            if self.are_all_there(scene, escorter) {
                escorter.complete();
                escorter.stop();
                self.is_done = true;
                self.stop(escorter);
                return Outcome::Succeeded;
            }
        } else if (!is_own_way || escorter.on_way().is_done) && !escorter.mount(scene.inputs.rides) {
            let escorts_player =
                self.escorted.iter().any(|&person| escorter.escorted(person).is_some_and(|it| it.is_player));
            let order = Order { may_warp: !escorts_player, ..self.order(goal, radius, escorts_player, scene) };
            if let Some(way) = escorter.go(&order) {
                self.way = Some(way);
            }
            self.delay = scene.settings.delay;
        }
        Outcome::Continues
    }

    /// Whether everybody is at the goal, or disabled. Who has been left behind is called again.
    fn are_all_there<W: Surroundings>(&self, scene: &Scene<'_, W>, escorter: &mut impl Escorter) -> bool {
        let lead = self.lead(scene);
        let mut are_all_there = true;
        for &person in &self.escorted {
            let Some(escorted) = escorter.escorted(person) else {
                are_all_there = false;
                continue;
            };
            if escorted.is_disabled || self.is_at_goal(scene, person) {
                continue;
            }
            are_all_there = false;
            if !escorted.follows {
                call(person, &escorted, lead, escorter);
            }
        }
        are_all_there
    }
}
