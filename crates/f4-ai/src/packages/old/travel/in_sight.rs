//! Travelling where the player can see it.

use std::ops::ControlFlow::{self, Break, Continue};

use f4_navigation::Facing;
use glam::Vec3;

use super::{
    Destination, Errand, Exactness, Goal, GoalKind, Itinerary, Manner, Memory, Seated, TravelDeed, Traveler, Voyager,
    leave_seat,
};
use crate::{
    life::Flight,
    packages::{
        old::{
            deeds::Deed,
            follow::Pursuit,
            going::{Landing, Move, Pace, Way},
        },
        rules::kind::Kind,
        tree::walk::order::{Aim, Order, Where},
    },
};

/// A frame of somebody who travels.
pub(super) struct Journey<'a> {
    pub me: &'a Traveler,
    pub package: &'a Itinerary,
    pub manner: Manner,
    pub destination: Destination,
    /// What they go to.
    pub goal: Option<Goal>,
    /// How near is near enough.
    radius: f32,
    /// Whether they are where the package leads.
    pub is_there: bool,
    /// Whether they are on no way.
    pub stands: bool,
}

/// Whether the frame is over.
pub(super) type Next = ControlFlow<()>;

impl Traveler {
    /// Goes on for a frame.
    ///
    /// The package leads to `first`, or else to `second`. `found` is what they go to if the package does not say it, which
    /// they [remember](Memory::found).
    pub fn travel(
        &self,
        package: &Itinerary,
        [first, second]: [Destination; 2],
        found: Option<Goal>,
        manner: Manner,
        memory: &mut Memory,
        them: &mut impl Voyager,
    ) {
        let on_way = them.on_way();
        if on_way.has_failed && !self.is_player {
            them.act(Deed::EndInterruption);
            return;
        }
        if self.is_idle_done {
            return;
        }
        let Continue(follows) = self.begin(package, them) else { return };
        let mut destination = if follows || manner.to_second { second } else { first };
        // The radius of the second place is asked for, but where they are is always measured from the first at first.
        let goal = match (destination.goal, found) {
            (None, Some(found)) if !self.is_interrupted => Some(found),
            (goal, _) => {
                memory.found = None;
                goal
            }
        };
        let is_there = first.is_there;
        if package.kind == Kind::Wander && first.is_indoors {
            /// How near to a place somebody goes who wanders in a room, in game units.
            const INDOORS: f32 = 20.0;
            destination.radius = INDOORS;
        }
        let person = first.goal.or(found.filter(|_| memory.found.is_some() && package.has_place));
        let mut journey = Journey {
            me: self,
            package,
            manner,
            radius: destination.radius,
            destination,
            goal,
            is_there,
            stands: self.is_player && !self.is_led || !on_way.walks,
        };
        // Who is done says so by ending the frame.
        let _ = journey.go_on(&first, person, memory, them);
    }

    /// Whether they go to the second place, because they follow somebody there. The frame is over if the package leads
    /// nowhere.
    fn begin(&self, package: &Itinerary, them: &mut impl Voyager) -> ControlFlow<(), bool> {
        match package.kind {
            Kind::Follow if package.follows_to_place => {
                them.act(Deed::TakeTarget(self.key));
                return Continue(true);
            }
            Kind::Follow => them.act(Deed::GoOn(1)),
            Kind::Dialogue | Kind::InGameDialogue
                if !package.has_place || package.is_own_place && !package.is_first_place =>
            {
                them.act(Deed::GoOn(1));
                return Break(());
            }
            _ => {}
        }
        Continue(false)
    }
}

impl Journey<'_> {
    /// Does all of it. `person` is whom they go after, if it is somebody.
    fn go_on(
        &mut self,
        first: &Destination,
        person: Option<Goal>,
        memory: &mut Memory,
        them: &mut impl Voyager,
    ) -> Next {
        self.stay_seated(memory, them)?;
        let furniture = self.goal.filter(Goal::is_furniture);
        if furniture.is_some() && !self.stands && memory.seat.furniture.is_none() && memory.seat.marker.is_some() {
            leave_seat(&mut memory.seat, them);
        }
        let mut is_done = Continue(());
        if self.stands || furniture.is_some_and(|furniture| memory.seat.furniture != Some(furniture.key)) {
            is_done = match self.goal {
                Some(goal) if goal.is_furniture() => self.go_to_seat(&goal, memory, them)?,
                Some(Goal { kind: GoalKind::Mount { is_down: false }, .. })
                    if self.me.command != Some(Errand::Other) =>
                {
                    self.go_to_mount(memory, them)
                }
                Some(_) => {
                    self.is_there = first.is_there;
                    Continue(())
                }
                None => {
                    self.is_there = self.destination.is_there || self.me.can_fly && self.me.flight == Flight::Landing;
                    Continue(())
                }
            };
        }
        self.correct_player(memory, them);
        is_done?;
        if self.is_there && self.stands || them.on_way().has_failed {
            self.arrive(memory, them)?;
        }
        if self.is_there && self.stands {
            them.act(Deed::GoOn(1));
            return Break(());
        }
        if !self.is_there && self.stands {
            self.set_out(first, memory, them)?;
        }
        if first.place.space.is_none()
            || them.on_way().has_failed && !self.package.must_complete && !self.package.keeps_speed
        {
            them.travel(TravelDeed::SkipToEnd);
            return Break(());
        }
        if self.is_there {
            if !them.on_way().walks {
                them.act(Deed::GoOn(1));
            }
            return Break(());
        }
        if self.me.seated == Seated::No && !them.on_way().walks {
            self.keep_moving(person, memory, them)?;
        }
        if self.me.is_on_furniture {
            them.act(Deed::GetUp);
        }
        Break(())
    }

    /// The package uses furniture. Who only looks around, or wanders, does not.
    fn uses_furniture(&self) -> bool {
        !matches!(self.package.kind, Kind::Sandbox | Kind::Wander)
    }

    /// The frame is over, and so is the step if there is a next one.
    pub fn end_step(&self, them: &mut impl Voyager) -> Next {
        if self.manner.ends {
            them.act(Deed::GoOn(1));
        }
        Break(())
    }

    /// What happens if they use furniture already, or wait beside some that somebody else has.
    fn stay_seated(&self, memory: &Memory, them: &mut impl Voyager) -> Next {
        let Some(goal) = self.goal.filter(|goal| goal.is_furniture() && self.uses_furniture()) else {
            return Continue(());
        };
        let current = memory.seat.furniture;
        if self.me.seated == Seated::Sits && current == Some(goal.key) || self.me.seated == Seated::Sleeps {
            self.choose_soon(them);
            return self.end_step(them);
        }
        let Some(current) = current else { return Continue(()) };
        if self.me.seated == Seated::No
            && self.stands
            && !self.me.is_player
            && them.is_taken(current, memory.seat.marker)
        {
            return self.end_step(them);
        }
        if self.me.seated == Seated::Sits && current != goal.key {
            them.act(Deed::GetUp);
            return Break(());
        }
        Continue(())
    }

    /// Who has done what has to be done looks for something else, if the package is only about a place.
    fn choose_soon(&self, them: &mut impl Voyager) {
        if self.package.must_complete && !self.package.has_target {
            them.travel(TravelDeed::ChooseSoon);
        }
    }

    /// Goes to where they get on a mount, or gets on it. Gives back whether that is all for this frame.
    fn go_to_mount(&mut self, memory: &mut Memory, them: &mut impl Voyager) -> Next {
        let Some(mount) = self.goal else { return Continue(()) };
        let exactness = Exactness::default();
        let seat = &mut memory.seat;
        let way = seat.beside_mount - self.me.place.position;
        let is_far = way.truncate().length_squared().sqrt() > exactness.entry;
        if !self.me.is_player && is_far && !them.on_way().has_failed {
            let goal = Where { position: seat.beside_mount, ..mount.place };
            self.stands = false;
            them.go(Move::Go(entry_way(goal, seat.heading, &exactness)));
            return Continue(());
        }
        them.act(Deed::Halt);
        them.travel(TravelDeed::Stand { position: seat.beside_mount, heading: seat.heading });
        them.travel(TravelDeed::TakeSeat(mount.key));
        seat.furniture = Some(mount.key);
        (self.is_there, self.stands) = (true, true);
        them.act(Deed::GoOn(1));
        Break(())
    }

    /// The player who stands but is not at the furniture is put there.
    fn correct_player(&mut self, memory: &Memory, them: &mut impl Voyager) {
        let seat = &memory.seat;
        if !self.me.is_player || !self.stands || self.is_there || seat.entry == Vec3::ZERO {
            return;
        }
        them.act(Deed::Halt);
        self.is_there = true;
        them.travel(TravelDeed::Stand { position: seat.entry, heading: seat.heading });
        them.travel(TravelDeed::Lead(false));
        them.travel(TravelDeed::Face(None));
    }

    /// What they do once they are there, or there is no way. They go on if they try it again.
    fn arrive(&mut self, memory: &mut Memory, them: &mut impl Voyager) -> Next {
        them.travel(TravelDeed::RestartIdling);
        let furniture = self.goal.filter(|goal| self.is_there && goal.is_furniture());
        if self.package.kind == Kind::Eat && furniture.is_some() && !self.me.has_food {
            them.act(Deed::GoOn(1));
            return Break(());
        }
        let is_sky = self.goal.is_some_and(|goal| goal.kind == GoalKind::SkyMarker);
        if self.me.can_fly && self.is_there && is_sky && matches!(self.me.flight, Flight::None | Flight::Perching) {
            them.act(Deed::GetUp);
            return Break(());
        }
        match furniture.filter(|_| self.uses_furniture()) {
            Some(furniture) => self.sit_down(&furniture, memory, them)?,
            None => self.stop_there(memory, them),
        }
        if them.on_way().has_failed && self.manner.is_new { Continue(()) } else { Break(()) }
    }

    /// Begins to use furniture that they have reached.
    fn sit_down(&self, furniture: &Goal, memory: &mut Memory, them: &mut impl Voyager) -> Next {
        let current = them.furniture(*memory.seat.furniture.get_or_insert(furniture.key));
        if self.me.place.space.is_some() && !self.can_reach(&current) {
            return Continue(());
        }
        if self.me.seated.is_settled() {
            self.choose_soon(them);
            let _ = self.end_step(them);
        } else if memory.seat_worked {
            them.travel(TravelDeed::Sit);
        } else {
            them.act(Deed::GoOn(1));
            (memory.found, memory.seat_worked) = (None, true);
            return Break(());
        }
        Continue(())
    }

    /// Ends their way at a place that is no furniture.
    fn stop_there(&mut self, memory: &mut Memory, them: &mut impl Voyager) {
        let has_failed = them.on_way().has_failed;
        them.travel(TravelDeed::DropWay);
        if !has_failed {
            self.turn(them);
        }
        let package = self.package;
        if has_failed && (package.must_complete || package.keeps_speed && package.kind == Kind::Travel) {
            self.manner.is_new = true;
        } else if self.manner.ends {
            them.act(Deed::GoOn(1));
        }
        if !package.is_daily {
            self.choose_soon(them);
        } else if !package.has_hours && package.kind == Kind::Travel {
            them.act(Deed::RememberDay);
        }
        if package.disarms && !memory.has_disarmed {
            memory.has_disarmed = true;
            them.travel(TravelDeed::Disarm);
        }
    }

    /// Turns as the marker says, or as the editor put them there.
    fn turn(&self, them: &mut impl Voyager) {
        let is_marked = self.goal.is_some_and(|goal| goal.kind == GoalKind::HeadingMarker);
        let may_turn = self.me.seated == Seated::No && !self.me.is_turned && !them.on_way().has_failed;
        if !may_turn || !is_marked && !(self.package.has_place && self.package.is_first_place) {
            return;
        }
        them.travel(match self.goal {
            Some(goal) => TravelDeed::Turn {
                heading: goal.heading,
                tolerance: Some(Exactness::default().heading_angle.to_radians()),
            },
            None => TravelDeed::Turn { heading: self.me.first_heading, tolerance: None },
        });
    }

    /// Looks for a way to where they are not yet.
    fn set_out(&mut self, first: &Destination, memory: &mut Memory, them: &mut impl Voyager) -> Next {
        if self.me.is_on_furniture {
            them.act(Deed::GetUp);
            return Break(());
        }
        match self.goal {
            Some(Goal { kind: GoalKind::Mount { .. }, .. }) => {
                them.act(Deed::GoOn(1));
                return Break(());
            }
            Some(goal) if goal.is_furniture() => {
                let Some(way) = self.way_to_seat(&goal, first.place.space, &mut memory.seat, them) else {
                    them.travel(TravelDeed::SkipToEnd);
                    return Break(());
                };
                return ask(way, them);
            }
            _ => {}
        }
        if self.me.seated != Seated::No {
            return Continue(());
        }
        let is_airborne = !matches!(self.me.flight, Flight::None | Flight::Perching);
        let lands = is_airborne && self.goal.is_none_or(|goal| goal.kind != GoalKind::SkyMarker);
        if lands && them.is_landing() {
            return Break(());
        }
        let mut order = Order::new(self.destination.place, self.radius);
        order.flies = is_airborne;
        order.aim = self.aim(lands);
        let mut way = Way::new(order);
        way.runs = self.package.speed.is_some();
        way.landing = lands.then(|| Landing {
            at: self.goal.map(|goal| goal.key),
            crashes: self.goal.is_some_and(|goal| goal.kind == GoalKind::CrashMarker),
            ..Landing::default()
        });
        ask(way, them)
    }

    /// Where they look at the end of their way.
    fn aim(&self, lands: bool) -> Option<Aim> {
        let goal = self.goal?;
        let tolerance = match goal.kind {
            GoalKind::HeadingMarker => lands.then_some(0.0),
            GoalKind::IdleMarker => Some(Exactness::default().idle_angle.to_radians()),
            GoalKind::Marker => return None,
            _ if lands => Some(0.0),
            _ => return None,
        };
        Some(Aim { at: Facing::Heading(goal.heading), tolerance })
    }

    /// Goes after somebody who moves on, and walks or runs.
    fn keep_moving(&mut self, person: Option<Goal>, memory: &mut Memory, them: &mut impl Voyager) -> Next {
        let person = person.filter(|goal| match goal.kind {
            GoalKind::Person => true,
            GoalKind::Mount { .. } => self.me.command.is_some(),
            _ => false,
        });
        let squared = self.me.place.position.distance_squared(self.destination.place.position);
        let radius_squared = self.radius * self.radius;
        if let Some(person) = person {
            let most = Pursuit::default().new_way_distance;
            let has_gone = memory.last_seen.distance_squared(person.place.position);
            if has_gone > most * most || squared > radius_squared && self.stands {
                ask(Way::new(Order::new(person.place, self.radius)), them)?;
                memory.last_seen = person.place.position;
            }
        }
        if self.me.is_player {
            if !self.goal.is_some_and(|goal| goal.is_furniture()) && self.me.is_on_furniture {
                them.act(Deed::GetUp);
            }
            return Continue(());
        }
        let pace = match (self.package.speed, self.manner.movement) {
            (Some(speed), _) => Pace::As(self.me.movement.with_speed(speed)),
            (None, Some(movement)) => Pace::As(movement),
            (None, None) => Pace::ByDistance {
                distance: squared,
                near: radius_squared,
                far: radius_squared * 4.0,
                is_alarmed: self.package.is_alarm,
                only_travels: true,
            },
        };
        them.go(Move::Move { pace, may_always_run: false });
        Continue(())
    }
}

/// Asks for a way. The frame is over if there is none.
pub(super) fn ask(way: Way, them: &mut impl Voyager) -> Next {
    them.go(Move::Go(way));
    if them.on_way().has_failed { Break(()) } else { Continue(()) }
}

/// A way to exactly where somebody sits down or gets on.
pub(super) fn entry_way(goal: Where, heading: f32, exactness: &Exactness) -> Way {
    let aim = Aim { at: Facing::Heading(heading), tolerance: Some(exactness.furniture_angle.to_radians()) };
    let order = Order { aim: Some(aim), is_soft: true, ..Order::new(goal, exactness.entry) };
    Way { is_whole: true, ..Way::new(order) }
}
