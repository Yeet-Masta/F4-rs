//! Somebody flees.

use f4_core::settings;
use f4_navigation::{ClosedDoors, Hazard, HazardKind};
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};

use super::{
    Avoided, Deed, Doer, Given, Goal, Others, Route, Stage, Walk, Way, WayKey, distance, distance_squared,
    is_in_same_space, there,
};
use crate::{
    life::Interacting,
    packages::{
        choose::Closeness,
        places::{Area, Kind, Nearness, Presence, Space},
        tree::{Outcome, Turn},
    },
};

settings! {
    /// How far people flee, and how often they shout.
    pub struct Panic {
        /// From how far away somebody is no danger any more, in a room, if the package does not say it.
        danger_in_rooms: f32 = Game("fFleeDistanceInterior", 300.0),
        /// The same outdoors.
        danger_outdoors: f32 = Game("fFleeDistanceExterior", 2000.0),
        /// How far people run in a room, if the package does not say it.
        run_in_rooms: f32 = Game("fFleeDoneDistanceInterior", 600.0),
        /// The same outdoors.
        run_outdoors: f32 = Game("fFleeDoneDistanceExterior", 2500.0),
        /// The shortest time between two shouts, in seconds.
        least_silence: f32 = Game("fCombatDialogueFleeMinElapsedTime", 3.0),
        /// The longest time between two shouts.
        most_silence: f32 = Game("fCombatDialogueFleeMaxElapsedTime", 5.0),
    }
}

/// Somebody flees.
///
/// `T` is what is remembered of travelling, which they do if the package says where to flee.
#[derive(Clone, Debug, PartialEq)]
pub struct Flee<T> {
    /// Where to, if the package says it.
    pub goal: Option<Area>,
    /// How far they are with travelling there, once they have begun.
    pub travel: Option<T>,
    /// The way that they asked for last.
    pub way: Option<WayKey>,
    /// A position that only saves have. Nothing in the original reads or changes it.
    pub unused_position: Vec3,
    /// How far they flee, in game units.
    pub distance: f32,
    /// How near to the end of a way is enough.
    pub goal_radius: f32,
    /// How far they keep away from the danger on the way.
    pub avoided_radius: f32,
    /// How many seconds it takes until they can shout again. Below zero, they can.
    pub silence: f32,
    /// The longest distance that was left of their way.
    pub longest_distance: f32,
    /// Whom they flee from.
    pub avoided: Avoided,
    /// The door through which they flee.
    pub door: Option<ReferenceKey>,
    /// To whom or what they flee.
    pub refuge: Option<ReferenceKey>,
    /// Whether they have got away.
    pub has_escaped: bool,
    /// Whether they look for a place themselves.
    pub finds_own_goal: bool,
}

impl<T> Default for Flee<T> {
    fn default() -> Self {
        Self {
            goal: None,
            travel: None,
            way: None,
            unused_position: Vec3::ZERO,
            distance: 512.0,
            goal_radius: 256.0,
            avoided_radius: 256.0,
            silence: 0.0,
            longest_distance: 0.0,
            avoided: Avoided::default(),
            door: None,
            refuge: None,
            has_escaped: false,
            finds_own_goal: true,
        }
    }
}

/// What somebody who flees is like in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runner {
    /// How closely the game looks at them.
    pub closeness: Closeness,
    /// How many seconds the frame took.
    pub seconds: f32,
    /// Whether they use furniture.
    pub interacting: Interacting,
    /// Whether they sit on a mount.
    pub is_mounted: bool,
    /// Whether they carry too much to run.
    pub is_overburdened: bool,
    /// Whether the package is one that the game made to let them flee.
    pub flees_for_game: bool,
    /// Whether the game keeps them wherever they are. Only such people flee through doors.
    pub is_persistent: bool,
    /// Whether their race cannot open doors.
    pub cannot_open_doors: bool,
    /// How much room they need to walk, as a radius in game units.
    pub body_radius: f32,
}

/// What people have to know and do to flee.
pub trait Fugitive: Doer {
    /// What is remembered of travelling.
    type Travel;

    /// Begins to travel to an area. They do not go yet.
    fn begin_travel(&mut self, goal: &Area) -> Self::Travel;

    /// Travels for a frame.
    fn travel(&mut self, travel: &mut Self::Travel, rides: bool, turn: &mut Turn) -> Outcome;

    /// Ends to travel.
    fn stop_travel(&mut self, travel: Self::Travel);

    /// Gets on their mount, or off it. Returns whether they are busy with that now.
    fn change_mount(&mut self, rides: bool) -> bool;

    /// Whether the game still has time for the search of a way in this frame. If so, it is counted.
    fn may_search_way(&mut self) -> bool;

    /// How many seconds are left until they look for a door again. The original uses the time for it that somebody lies
    /// on the ground who cannot die.
    fn door_timer(&mut self) -> &mut f32;

    /// Whether the player is in a conversation that nobody should disturb.
    fn is_player_talking(&self) -> bool;

    /// Whether somebody fights, or cannot move. Nobody flees to them then.
    fn is_no_refuge(&self, person: ReferenceKey) -> bool;

    /// Whether they can go straight to a position in the same space.
    fn can_go_straight_to(&self, position: Vec3) -> bool;

    /// The doors to other places around them, up to so far away, in the order in which the game has them. Doors that
    /// only exist in part are left out, and so is what marks a prison.
    fn doors_within(&self, reach: f32) -> Vec<Doorway>;

    /// Whether there is a way to the other side of a door.
    fn can_get_behind(&self, door: ReferenceKey) -> bool;
}

/// A door to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doorway {
    /// The door.
    pub door: ReferenceKey,
    /// Whether it is locked.
    pub is_locked: bool,
    /// Whether it belongs to them, so that locks do not count.
    pub is_own: bool,
    /// Whether they have the key.
    pub has_key: bool,
}

/// The places of the inputs.
mod input {
    pub(super) const AVOIDED: usize = 0;
    pub(super) const GOAL: usize = 1;
    pub(super) const FINDS_OWN_GOAL: usize = 2;
    pub(super) const GOAL_RADIUS: usize = 3;
    pub(super) const AVOIDED_RADIUS: usize = 4;
    pub(super) const DISTANCE: usize = 5;
    pub(super) const RIDES: usize = 6;
    pub(super) const FORGETS_DEAD: usize = 7;
    pub(super) const IS_QUIET: usize = 8;
    pub(super) const COUNTS_AS_FLEEING: usize = 9;
    pub(super) const FACES_DANGER: usize = 10;
}

/// The inputs that are not remembered.
#[derive(Clone, Copy, Debug)]
struct Habits {
    forgets_dead: bool,
    is_quiet: bool,
    faces_danger: bool,
    rides: bool,
}

/// All that stays the same while somebody flees for a frame.
struct Scene<'a, W> {
    world: &'a W,
    person: Presence,
    runner: &'a Runner,
    habits: Habits,
    panic: &'a Panic,
    nearness: &'a Nearness,
}

impl<W> Scene<'_, W> {
    /// The distance of the package. If it is too small, it depends on whether they are in a room.
    fn distance(&self, of_package: f32, in_rooms: f32, outdoors: f32) -> f32 {
        if of_package > self.nearness.least {
            of_package
        } else if matches!(self.person.space, Some(Space::Room(_))) {
            in_rooms
        } else {
            outdoors
        }
    }
}

impl<T> Flee<T> {
    /// Goes on for a frame.
    pub fn go_on<P: Fugitive<Travel = T>>(
        &mut self,
        given: &Given<'_, impl Others>,
        runner: &Runner,
        panic: &Panic,
        doer: &mut P,
        turn: &mut Turn,
    ) -> Outcome {
        let counts = given.value(input::COUNTS_AS_FLEEING).is_none_or(|_| given.is_on(input::COUNTS_AS_FLEEING));
        doer.act(Deed::CountAsFleeing(counts));
        let habits = self.look_up(given, panic);
        let (world, me) = (given.finder.world, given.finder.person);
        let goal = self.goal.filter(|goal| goal.is_valid(world));
        if runner.closeness != Closeness::High {
            let Some(goal) = goal.filter(|goal| !goal.contains(me, world)) else { return Outcome::Succeeded };
            let outcome = self.travel(&goal, habits, doer, turn);
            // Without a way now, the one from before stays.
            self.way = doer.way().map(|way| way.id).or(self.way);
            return outcome;
        }
        if runner.interacting == Interacting::Yes && !runner.is_mounted {
            doer.act(Deed::GetUp);
        } else if let Some(goal) = goal.filter(|goal| !is_in_same_space(goal, me, world)) {
            // Once they are in the same room or world, they run there.
            return self.travel(&goal, habits, doer, turn);
        } else if runner.interacting == Interacting::No
            && let Some(person) = given.person()
        {
            let nearness = given.finder.nearness;
            return self.run(&Scene { world, person, runner, habits, panic, nearness }, doer);
        }
        Outcome::Continues
    }

    /// Takes over what the package says now. Whom to avoid is only looked up if nobody is left.
    fn look_up(&mut self, given: &Given<'_, impl Others>, panic: &Panic) -> Habits {
        if self.avoided.references().is_empty() {
            self.avoided = given.everybody(input::AVOIDED).into_iter().collect();
        }
        let least = given.finder.nearness.least;
        self.goal_radius = given.float(input::GOAL_RADIUS).unwrap_or(least).max(least);
        self.avoided_radius = given.float(input::AVOIDED_RADIUS).unwrap_or(least);
        self.distance = given.float(input::DISTANCE).unwrap_or(panic.danger_outdoors);
        self.finds_own_goal = given.is_on(input::FINDS_OWN_GOAL);
        if self.finds_own_goal {
            self.goal = None;
        } else if !self.goal.is_some_and(|goal| goal.is_valid(given.finder.world)) {
            self.goal = given.area(input::GOAL);
            let goal = self.goal.filter(|goal| goal.is_valid(given.finder.world));
            self.refuge = goal.and_then(|goal| goal.reference());
            self.finds_own_goal = goal.is_none();
        }
        Habits {
            forgets_dead: given.is_on(input::FORGETS_DEAD),
            is_quiet: given.is_on(input::IS_QUIET),
            faces_danger: given.is_on(input::FACES_DANGER),
            rides: given.is_on(input::RIDES),
        }
    }

    fn travel<P: Fugitive<Travel = T>>(
        &mut self,
        goal: &Area,
        habits: Habits,
        doer: &mut P,
        turn: &mut Turn,
    ) -> Outcome {
        let travel = self.travel.get_or_insert_with(|| doer.begin_travel(goal));
        doer.travel(travel, habits.rides, turn)
    }

    /// Runs away on their own.
    fn run<W: Others>(&mut self, scene: &Scene<'_, W>, doer: &mut impl Fugitive<Travel = T>) -> Outcome {
        let &Scene { world, person, runner, habits, panic, .. } = scene;
        self.avoided.forget(habits.forgets_dead, world);
        if runner.is_overburdened {
            self.has_escaped = false;
            return Outcome::Continues;
        }
        let danger = self.danger(scene);
        let refuge = there(self.refuge, world);
        let door = there(self.door, world);
        let way = doer.way().filter(|way| Some(way.id) == self.way);
        let has_arrived = way.is_some_and(|way| way.stage == Stage::Arrived);

        if habits.faces_danger
            && let Some((_, presence)) = refuge.or(danger)
        {
            doer.act(Deed::LookAt(presence.position));
        }
        let is_over = if refuge.is_some() { has_arrived && door.is_none() } else { danger.is_none() || has_arrived };
        if is_over {
            if !self.has_escaped {
                doer.act(Deed::StandAround);
            }
            self.has_escaped = true;
            if runner.flees_for_game {
                doer.act(Deed::EndInterruption);
            }
            return Outcome::Succeeded;
        }
        // To the original, whoever is in another space is as far away as can be.
        let far = |distance: Option<f32>| distance.unwrap_or(f32::MAX);
        if let Some((_, danger)) = danger
            && runner.flees_for_game
            && far(distance_squared(&danger, &person, world)) > self.distance * self.distance
        {
            doer.act(Deed::EndInterruption);
            return Outcome::Continues;
        }
        if self.silence >= 0.0 {
            self.silence -= runner.seconds;
        }
        let left = way.map_or(0.0, |way| way.distance_left);
        self.longest_distance = self.longest_distance.max(left);
        if way.is_some_and(|way| way.stage == Stage::Failed) {
            self.set_out(scene, doer);
            return Outcome::Continues;
        }
        if person.cell.is_some() {
            if let Some((reference, presence)) = refuge
                && (presence.is_absent
                    || (habits.forgets_dead && world.is_dead(reference))
                    || (presence.kind == Kind::Actor && doer.is_no_refuge(reference)))
            {
                self.refuge = None;
            }
            let safe = scene.distance(self.distance, panic.danger_in_rooms, panic.danger_outdoors);
            let is_near = |danger| far(distance_squared(&person, danger, world)) < safe * safe;
            if danger.as_ref().is_none_or(|(_, danger)| is_near(danger) && door.is_none()) {
                self.find_refuge(scene, danger, doer);
                if way.is_none() || has_arrived || self.is_nearly_there(left) {
                    self.set_out(scene, doer);
                }
                self.has_escaped = false;
            }
        }
        self.look_at_end(scene, door.is_some(), left, doer);
        Outcome::Continues
    }

    /// Whom they flee from first. If the package says where to flee, that does not matter.
    fn danger<W: Others>(&mut self, scene: &Scene<'_, W>) -> Option<(ReferenceKey, Presence)> {
        if !self.finds_own_goal {
            return None;
        }
        self.avoided.closest(&scene.person, scene.habits.forgets_dead, scene.world)
    }

    /// Whether only a small part of the way is left. Then they look for the next one without coming to a halt.
    fn is_nearly_there(&self, left: f32) -> bool {
        const PART: f32 = 0.25;
        left < self.longest_distance * PART
    }

    /// Looks for a door now and then, if they find their goal themselves and do not flee to somebody.
    fn find_refuge<W: Others>(
        &mut self,
        scene: &Scene<'_, W>,
        danger: Option<(ReferenceKey, Presence)>,
        doer: &mut impl Fugitive<Travel = T>,
    ) {
        /// In seconds.
        const TIME_BETWEEN_DOORS: f32 = 20.0;

        let timer = doer.door_timer();
        let is_time = *timer <= 0.0;
        *timer = if is_time { TIME_BETWEEN_DOORS } else { *timer - scene.runner.seconds };
        if !self.finds_own_goal {
            return;
        }
        match there(self.refuge, scene.world) {
            Some((refuge, _)) => {
                if refuge == scene.world.player() {
                    self.refuge = None;
                }
            }
            None if !is_time => self.door = None,
            None => {
                // Without any danger, the door from before stays.
                if let Some((_, danger)) = danger {
                    self.door = door_out(scene, &danger, doer);
                }
            }
        }
    }

    /// What they do once they are at the end of any way, or nearly so.
    fn look_at_end<W: Others>(
        &mut self,
        scene: &Scene<'_, W>,
        flees_through_door: bool,
        left: f32,
        doer: &mut impl Fugitive<Travel = T>,
    ) {
        let world = scene.world;
        // They can have another way by now.
        let is_at_end = doer.way().is_some_and(|Way { stage, .. }| match stage {
            Stage::Arrived => true,
            Stage::Going => !flees_through_door && self.is_nearly_there(left),
            Stage::Failed | Stage::Queued => false,
        });
        if !is_at_end {
            return;
        }
        let refuge = there(self.refuge, world);
        if flees_through_door {
            self.set_out(scene, doer);
        } else if refuge.is_some_and(|(refuge, _)| refuge == world.player()) {
            self.refuge = None;
        } else {
            let is_far = refuge.is_some_and(|(_, refuge)| {
                distance_squared(&scene.person, &refuge, world)
                    .is_none_or(|distance| distance > self.goal_radius * self.goal_radius)
            });
            if is_far && self.way.is_none() {
                self.set_out(scene, doer);
            } else {
                doer.act(Deed::StandAround);
                self.has_escaped = true;
            }
        }
    }

    /// Asks for a way, if the game has time for it.
    fn set_out<W: Others>(&mut self, scene: &Scene<'_, W>, doer: &mut impl Fugitive<Travel = T>) {
        let Scene { world, person, runner, habits, panic, .. } = scene;
        if doer.change_mount(habits.rides) || !doer.may_search_way() {
            return;
        }
        doer.act(Deed::TakeSpeed);
        self.longest_distance = 0.0;
        doer.act(Deed::EndMovement);
        doer.act(Deed::StopIdle);
        self.shout(habits.is_quiet, panic, doer);

        let door = there(self.door, *world).map(|(door, _)| door);
        let (goal, is_on_their_own) = if let Some(door) = door {
            self.door = None;
            (Goal::Behind(door), false)
        } else if let Some(area) = &mut self.goal {
            let Some(position) = area.find_position(*world) else { return };
            let heading =
                area.turns_at_end(*world).then(|| [area.heading(*world), area.angle_tolerance(scene.nearness)]);
            (Goal::Place { position, cell: area.cell(*world), world: area.world(*world), heading }, false)
        } else {
            // The original would crash without anybody to flee from.
            let Some((_, danger)) = self.danger(scene) else { return };
            let distance = scene.distance(self.distance, panic.run_in_rooms, panic.run_outdoors);
            let position = away_from(danger.position, person.position, distance);
            let is_free = doer.can_go_straight_to(position);
            (if is_free { Goal::Near(position) } else { Goal::Away(distance) }, true)
        };
        let passes_goal = match goal {
            Goal::Near(_) | Goal::Away(_) => true,
            Goal::Place { .. } => self.goal.is_some_and(|goal| goal.prefers_soft_path()),
            Goal::Behind(_) => false,
        };
        let walk = Walk {
            goal,
            radius: if self.goal_radius > 0.0 { self.goal_radius } else { f32::MAX },
            hazards: self.hazards(scene),
            closed_doors: if runner.cannot_open_doors { ClosedDoors::Avoid } else { ClosedDoors::IfAllowed },
            passes_goal,
            keeps_speed: is_on_their_own,
        };
        // They remember it also if they do not go it. Then the next frame asks again.
        self.way = Some(doer.set_out(Route::Walk(walk)).id);
    }

    /// Shouts, unless it is too early, somebody talks to the player, or the package wants them to be quiet.
    fn shout(&mut self, is_quiet: bool, panic: &Panic, doer: &mut impl Fugitive<Travel = T>) {
        if self.silence > 0.0 || doer.is_player_talking() {
            return;
        }
        let (least, most) = (panic.least_silence.min(panic.most_silence), panic.least_silence.max(panic.most_silence));
        self.silence = if least == most { least } else { doer.random().between(least, most) };
        if !is_quiet {
            doer.act(Deed::ShoutInFlight);
        }
    }

    /// The places around those whom they avoid. It reaches less far if they are in it already.
    fn hazards<W: Others>(&mut self, scene: &Scene<'_, W>) -> Vec<Hazard> {
        const LEAST_COST: f32 = 100.0;

        self.avoided.forget(scene.habits.forgets_dead, scene.world);
        let hazard = |presence: Presence| {
            let free = distance(scene.person.position, presence.position) - scene.runner.body_radius;
            let radius = free.min(self.avoided_radius);
            let cost = (self.avoided_radius * self.avoided_radius).max(LEAST_COST);
            (radius > 0.0).then_some(Hazard { position: presence.position, radius, cost, kind: HazardKind::Sphere })
        };
        let presences = self.avoided.references().iter().filter_map(|&reference| scene.world.presence(reference));
        presences.filter_map(hazard).collect()
    }

    /// Ends it, whether they got away or not.
    pub fn stop(self, doer: &mut impl Fugitive<Travel = T>) {
        doer.act(Deed::StopIdle);
        doer.act(Deed::CountAsFleeing(false));
        if let Some(travel) = self.travel {
            doer.stop_travel(travel);
        }
    }
}

/// The position so far behind somebody who looks at the danger, as high as they are.
fn away_from(danger: Vec3, person: Vec3, distance: f32) -> Vec3 {
    /// Who is closer than this has no direction to flee in, and stays.
    const LEAST_DISTANCE: f32 = 1e-6;

    let offset = (person - danger).truncate();
    let length = offset.length();
    let direction = if length > LEAST_DISTANCE { offset * (1.0 / length) } else { Vec2::ZERO };
    (direction * distance + danger.truncate()).extend(person.z)
}

/// The first door through which somebody can flee.
///
/// The danger has to be farther from it than they are, or so far away that it does not matter.
fn door_out<W: Others>(scene: &Scene<'_, W>, danger: &Presence, doer: &impl Fugitive) -> Option<ReferenceKey> {
    const REACH: f32 = 4000.0;
    const FAR_IN_ROOMS: f32 = 128.0;
    const FAR_OUTDOORS: f32 = 800.0;

    if !scene.runner.is_persistent {
        return None;
    }
    let far = if matches!(danger.space, Some(Space::Room(_))) { FAR_IN_ROOMS } else { FAR_OUTDOORS };
    let leads_out = |doorway: &Doorway| {
        let Some(door) = scene.world.presence(doorway.door).filter(|door| !door.is_absent) else { return false };
        let distance_of = |other: &Presence| distance_squared(&door, other, scene.world).unwrap_or(f32::MAX);
        let (own, theirs) = (distance_of(&scene.person), distance_of(danger));
        (theirs > far * far || theirs > own)
            && (!doorway.is_locked || doorway.is_own || doorway.has_key)
            && doer.can_get_behind(doorway.door)
    };
    doer.doors_within(REACH).into_iter().find(leads_out).map(|doorway| doorway.door)
}
