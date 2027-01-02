//! A spell that shows the player the way, with hazards along it.

use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Deed, Goal, Message, Spill, Step};
use crate::magic::active::{Affected, EffectKey, World};

/// The goal to which one has to walk least.
fn nearest(goals: &[Goal]) -> Option<ReferenceKey> {
    let mut nearest = None;
    let mut least = f32::MAX;
    for goal in goals {
        if goal.walk < least {
            (nearest, least) = (Some(goal.reference), goal.walk);
        }
    }
    nearest
}

impl<W: World> Affected<'_, W> {
    /// Shows the way to the nearest goal of a quest or to the marker on the map, whichever is closer as the crow flies.
    pub(super) fn start_guide(&mut self, step: &Step<'_>) {
        let marker = self.world.map_marker();
        let goal = nearest(&self.world.quest_goals());
        let to = match (goal, marker) {
            (Some(goal), Some(marker)) => {
                let Some(player) = self.world.player() else { return };
                let from = self.world.place(player.into());
                let distance = |to| (from - self.world.place(to)).length_squared();
                Some(if distance(marker) > distance(goal) { goal } else { marker })
            }
            (goal, marker) => goal.or(marker),
        };
        let Some(to) = to else {
            self.end(step.key, false);
            self.world.say(Message::NoGoal);
            return;
        };
        if !self.show_way(step, to) {
            self.end(step.key, false);
            self.world.say(Message::NoWay);
        }
    }

    /// Puts the hazards along the way. Gives whether there is one.
    fn show_way(&mut self, step: &Step<'_>, to: ReferenceKey) -> bool {
        let hazard = step.effect.base.data.associated;
        let Some(hazard) = hazard.filter(|hazard| self.rules.forms.hazards.get(hazard.id).is_some()) else {
            return false;
        };
        let (Some(player), Some(mut way)) = (self.world.player(), self.world.find_way(to)) else { return false };
        let limits = &self.rules.tuning.effects.limits;
        let mut before: Option<Vec3> = None;
        for _ in 0..limits.waypoints {
            let (place, direction) = way.advance(limits.waypoint_spacing);
            if before.is_some_and(|before| (place - before).length() < limits.waypoint_spacing) {
                continue;
            }
            before = Some(place);
            let placed = self.world.place_hazard(&Spill {
                hazard,
                at: player.into(),
                place,
                direction: Some(direction),
                owner: None,
                magnitude: 0.0,
                duration: 0.0,
                radius: 0.0,
                lasts: true,
            });
            if let (Some(placed), Some(Deed::Guide(hazards))) = (placed, self.deed(step.key)) {
                hazards.push(placed);
            }
        }
        true
    }

    pub(super) fn finish_guide(&mut self, key: EffectKey) {
        let hazards = if let Some(Deed::Guide(hazards)) = self.deed(key) { hazards.clone() } else { Vec::new() };
        for hazard in hazards {
            self.world.end_hazard(hazard);
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;
    use f4_world::{Reference, References};

    use super::{Goal, nearest};

    #[test]
    fn the_nearest_goal_is_the_one_with_the_shortest_way() {
        let mut references = References::default();
        let [far, near, unreachable] = [1, 2, 3].map(|id| references.add(Reference::object(FormId(id))).unwrap());
        let goals =
            [(far, 900.0), (near, 20.0), (unreachable, f32::MAX)].map(|(reference, walk)| Goal { reference, walk });
        assert_eq!(nearest(&goals), Some(near));
        assert_eq!(nearest(&goals[2..]), None);
        assert_eq!(nearest(&[]), None);
    }
}
