//! Escorting close to the player.

use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::{Escort, EscortSettings, Escorted, Escorter, Guide, Order, Scene};
use crate::{
    life::Movement,
    packages::{
        places::{Space, Surroundings},
        range::Moment,
        tree::{
            Outcome,
            walk::{running, walking},
        },
    },
};

impl Escort {
    pub(super) fn go_on_near<W: Surroundings, E: Escorter>(
        &mut self,
        scene: &Scene<'_, W>,
        begin: impl FnOnce(&mut Self, &mut E) -> Outcome,
        escorter: &mut E,
        random: &mut Random,
    ) -> Outcome {
        let guide = escorter.guide();
        if guide.is_on_furniture {
            escorter.get_up();
        } else if guide.is_busy_with_furniture {
            return Outcome::Continues;
        }
        let escorts_player =
            self.escorted.iter().any(|&person| escorter.escorted(person).is_some_and(|it| it.is_player));
        // Who goes on at the end of their way does not wait there.
        let goes_on = self.way.is_some_and(|way| escorter.end_pace(way) > 0.0) && escorter.on_way().is_done;
        let mut outcome = Outcome::Continues;
        if self.delay > 0.0 && !goes_on {
            self.delay -= scene.seconds;
        } else if escorter.on_way().waits {
            escorter.take_way();
        } else {
            if !self.has_begun {
                outcome = begin(self, escorter);
            }
            let is_ready = self.has_begun && !self.escorted.is_empty() && self.goal(scene.world).is_some();
            if !is_ready {
                outcome = Outcome::Failed;
                if !escorter.on_way().is_done && escorter.way() == self.way {
                    escorter.stop();
                }
            } else if self.advance(scene, &guide, escorts_player, escorter, random) {
                outcome = if self.is_done { Outcome::Succeeded } else { outcome };
            } else {
                return Outcome::Continues;
            }
        }
        escorter.set_movement(self.movement(scene, &guide, escorts_player), false);
        outcome
    }

    /// Goes on to the goal, or waits. Says whether it matters how fast they go.
    fn advance<W: Surroundings, E: Escorter>(
        &mut self,
        scene: &Scene<'_, W>,
        guide: &Guide,
        escorts_player: bool,
        escorter: &mut E,
        random: &mut Random,
    ) -> bool {
        escorter.take_way();
        let is_own_way = escorter.way() == self.way;
        escorter.look_ahead();
        self.look_after(scene, guide, escorter);
        if !self.has_arrived && is_own_way {
            let on_way = escorter.on_way();
            if on_way.is_done && !escorter.is_only_turning(self.way) {
                if self.is_at_goal(scene, scene.person) {
                    self.has_arrived = true;
                } else {
                    self.way = None;
                }
            } else if on_way.has_failed {
                self.way = None;
                escorter.be_blocked();
                return false;
            }
        }
        if self.has_arrived && !self.waits {
            self.stop(escorter);
            self.is_done = true;
            escorter.complete();
            return true;
        }
        escorter.end_idle();
        if self.waits && self.way.is_some() {
            self.wait(scene, escorter, random);
            return false;
        }
        escorter.set_escorts_player(escorts_player);
        if !self.has_arrived && !(is_own_way && escorter.on_way().walks) {
            if escorter.guide().is_on_furniture {
                escorter.get_up();
            } else if !self.waits && !escorter.mount(scene.inputs.rides) && escorter.may_search() {
                self.set_out(scene, guide, escorts_player, escorter);
            }
        }
        true
    }

    /// Stands still, and makes signs to the first of the others.
    fn wait<W: Surroundings>(&mut self, scene: &Scene<'_, W>, escorter: &mut impl Escorter, random: &mut Random) {
        let on_way = escorter.on_way();
        if on_way.walks {
            if !escorter.is_only_turning(self.way) {
                escorter.stop();
            }
        } else if on_way.is_done
            && let Some(&first) = self.escorted.first()
            && escorter.escorted(first).is_some()
            && self.next_wave.seconds_left(scene.now) <= 0.0
        {
            let [least, most] = scene.inputs.waves.map(|seconds| seconds.unwrap_or(0.0));
            self.next_wave = Moment::after(scene.now, random.between(least, most));
            escorter.wave(first);
        }
        self.delay = scene.settings.delay;
        self.way = escorter.way();
    }

    /// Goes to the goal.
    fn set_out<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        guide: &Guide,
        escorts_player: bool,
        escorter: &mut impl Escorter,
    ) {
        /// The way begins where they will be in so many seconds.
        const SECONDS_AHEAD: f32 = 1.0;

        let Some((goal, radius)) = self.place_of_goal(scene.world) else { return };
        let order = Order {
            is_soft: self.goal.as_ref().is_some_and(|area| area.prefers_soft_path()),
            curves: scene.inputs.curves,
            start_heading: guide.is_moving.then_some(guide.heading),
            ..self.order(goal, radius, escorts_player, scene)
        };
        self.delay = scene.settings.delay;
        if let Some(way) = escorter.go_soon(&order, SECONDS_AHEAD) {
            self.way = Some(way);
        }
    }

    /// Calls those who do not follow, and finds out whether somebody is too far behind.
    fn look_after<W: Surroundings, E: Escorter>(&mut self, scene: &Scene<'_, W>, guide: &Guide, escorter: &mut E) {
        let mut shortest = f32::MAX;
        let mut is_known = false;
        self.call_all(scene, escorter, |escort, person, escorted, escorter| {
            let Some((waits, distance)) = escort.compare_ways(scene, guide, (person, escorted), escorter) else {
                return;
            };
            (is_known, shortest) = (true, shortest.min(distance));
            if escort.waits != waits {
                if waits {
                    escort.next_wave = Moment::after(scene.now, 0.0);
                }
                escorter.tell_waits(waits);
                escort.waits = waits;
            }
        });
        if is_known {
            self.distances[1] = shortest;
            self.delay = scene.settings.delay;
        }
    }

    /// Finds out whether somebody else is too far behind, and how long their way to the goal is. Nothing if it is not
    /// known now.
    fn compare_ways<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        guide: &Guide,
        (person, escorted): (ReferenceKey, &Escorted),
        escorter: &mut impl Escorter,
    ) -> Option<(bool, f32)> {
        if !self.is_measuring {
            let (goal, radius) = self.place_of_goal(scene.world)?;
            escorter.measure(person, goal, Some(radius).filter(|&radius| radius > 0.0));
            self.is_measuring = true;
            return None;
        }
        let [own, other] = escorter.measured()?;
        self.is_measuring = false;
        let own = own?;
        let Some(other) = other else { return Some((true, f32::MAX)) };
        self.distances[0] = own;
        let mut limit = scene.settings.limit(scene.inputs.wait_distance, guide, escorted);
        if escorter.on_way().walks {
            limit += scene.settings.slack;
        }
        let distance = guide.place.position.distance_squared(escorted.place.position);
        Some((own < other && distance > limit * limit, other))
    }

    /// How they move: as their package says, but so that the player can keep up.
    fn movement<W: Surroundings>(&self, scene: &Scene<'_, W>, guide: &Guide, escorts_player: bool) -> Movement {
        /// How much further they have to go than the player before they run, if the package does not say it.
        const RUN_DISTANCE: f32 = 250.0;

        let [own, other] = self.distances;
        if escorts_player {
            if own - other > scene.inputs.run_distance.unwrap_or(RUN_DISTANCE) {
                return running(guide.usual_movement);
            }
            if scene.inputs.walk_distance.is_some_and(|distance| distance > 0.0 && other - own > distance) {
                return walking(guide.usual_movement);
            }
        }
        match guide.package_speed {
            Some(speed) => guide.movement.with_speed(speed),
            None if guide.must_run => running(guide.usual_movement),
            None => guide.usual_movement,
        }
    }

    /// Whether somebody is at the goal.
    pub(super) fn is_at_goal<W: Surroundings>(&self, scene: &Scene<'_, W>, person: ReferenceKey) -> bool {
        self.goal.as_ref().is_some_and(|area| area.contains(person, scene.world))
    }
}

impl EscortSettings {
    /// From how far away somebody waits for somebody else.
    fn limit(&self, wanted: Option<f32>, guide: &Guide, escorted: &Escorted) -> f32 {
        /// The distance of packages with steps. Older ones could say another one, but not less than 200.
        const OF_PACKAGE: f32 = 256.0;

        match wanted.filter(|&distance| distance != 0.0) {
            Some(distance) => distance,
            None if escorted.is_player => OF_PACKAGE,
            None if matches!(guide.place.space, Some(Space::Room(_))) => self.wait_indoors,
            None => OF_PACKAGE * self.wait_outdoors,
        }
    }
}
