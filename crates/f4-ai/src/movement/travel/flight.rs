//! Taking off, hovering, landing, and what else somebody does in the air once their way has led them there.

use f4_core::maths;
use f4_forms::FormId;
use f4_navigation::{
    Facing,
    walk::angles::{heading, wrapped},
};
use f4_save::Text;
use glam::Vec3;

use super::goer::{Goal, Goer};
use crate::{
    life::{Flight, Posture},
    movement::{body::is_airborne, controller::Errand},
};

/// What somebody does at the end of a way through the air. Each way can name the animation for it. Otherwise whoever
/// chooses animations finds one.
#[derive(Clone, Debug, PartialEq)]
pub enum Maneuver {
    /// They fly on, or stop.
    Cruise,
    /// They take off.
    TakeOff {
        /// The animation.
        animation: Option<Text>,
    },
    /// They hover.
    Hover {
        /// The animation.
        animation: Option<Text>,
        /// Where they hover.
        position: Vec3,
    },
    /// They land.
    Land {
        /// The animation.
        animation: Option<Text>,
        /// The place on the ground where they get down.
        ground: Vec3,
        /// How.
        landing: Landing,
    },
    /// They do something else, such as grabbing somebody.
    Act(Act),
}

/// How somebody lands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Landing {
    /// The way does not say it, or they do not land.
    #[default]
    Any,
    /// One of the other ways to land, by its number. What they mean is not known.
    Other(u32),
}

impl Landing {
    /// What a request means by a number.
    pub fn from_number(number: u32) -> Self {
        if number == 0 { Self::Any } else { Self::Other(number) }
    }

    /// Its number in requests.
    pub fn number(self) -> u32 {
        if let Self::Other(number) = self { number } else { 0 }
    }
}

/// Something that somebody does in the air.
#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    /// The action, by its place among the default objects.
    pub action: u32,
    /// To whom.
    pub target: Option<FormId>,
    /// Where, if the target is gone or there is none.
    pub position: Vec3,
    /// The animation with which it begins.
    pub approach: Text,
    /// The animation with which they do it.
    pub animation: Text,
    /// The one that they play instead if the conditions of that do not hold.
    pub failure: Text,
    /// The group of bodies that do not touch each other to which the target belongs while nobody holds it.
    pub target_group: u32,
}

impl Act {
    /// What they do once they are close. The conditions are those of the [animation](Self::animation).
    pub fn perform(&self, conditions_hold: bool) -> Deed {
        let animation = if conditions_hold { &self.animation } else { &self.failure };
        let (action, animation) = (Action::Other(self.action), Some(animation.clone()));
        Deed::Play { action, animation, target: self.target, or_else: None }
    }

    /// Lets the target go through whoever holds it, and gives the group in which it is from now on: that of who flies.
    pub fn hold(&mut self, own_group: u32, target_group: u32) -> u32 {
        self.target_group = target_group;
        own_group
    }

    /// Lets go of the target. It gets back the group that it had, which this gives.
    pub fn let_go(&self) -> u32 {
        self.target_group
    }
}

/// What somebody asks for, and what they do when they are there.
#[derive(Clone, Debug, PartialEq)]
pub struct Journey {
    /// The way.
    pub errand: Errand,
    /// What they do in the air at its end. Nothing for who goes on the ground.
    pub maneuver: Option<Maneuver>,
}

impl Journey {
    /// A way to a goal. Who flies goes through the air.
    pub fn to(goer: &Goer, goal: &Goal) -> Self {
        let maneuver = is_airborne(goer.flight).then_some(Maneuver::Cruise);
        Self { errand: goer.errand(goal, Vec::new()), maneuver }
    }

    /// A way that only says that they want to take off from where they are.
    pub fn take_off(goer: &Goer) -> Self {
        let here = Goal { radius: Some(f32::MAX), ..Goal::new(goer.position, goer.place) };
        Self { errand: goer.errand(&here, Vec::new()), maneuver: Some(Maneuver::TakeOff { animation: None }) }
    }

    /// Whether somebody who has this way wants to take off, if that has not `failed`.
    pub fn is_take_off(&self, has_failed: bool) -> bool {
        matches!(self.maneuver, Some(Maneuver::TakeOff { .. })) && !has_failed
    }

    /// How they are going to land.
    pub fn landing(&self) -> Landing {
        if let Some(Maneuver::Land { landing, .. }) = self.maneuver { landing } else { Landing::Any }
    }

    /// Which way they look at the goal, if that matters.
    fn heading_at_goal(&self) -> Option<f32> {
        let goal = &self.errand.search.request.goal;
        match goal.facing? {
            Facing::Heading(heading) => Some(heading),
            Facing::Toward(point) => maths::heading(point - goal.position).map(wrapped),
        }
    }

    /// The direction in which they look at the goal, if the way names one.
    fn given_heading(&self) -> Option<f32> {
        let facing = self.errand.search.request.goal.facing;
        if let Some(Facing::Heading(heading)) = facing { Some(heading) } else { None }
    }
}

/// An action of somebody who flies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `ActionFlyStart`.
    Start,
    /// `ActionFlyStop`.
    Stop,
    /// `ActionFlyStartHover`.
    StartHover,
    /// `ActionFlyStopHover`.
    StopHover,
    /// Another one, as [`Act::action`] says.
    Other(u32),
}

impl Action {
    /// Its place among the default objects.
    pub fn place(self) -> u32 {
        match self {
            Self::Start => 77,
            Self::Stop => 78,
            Self::StartHover => 79,
            Self::StopHover => 80,
            Self::Other(place) => place,
        }
    }
}

/// Something that comes of flying. Whoever gets a list of them does one after the other.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// They fly like this from now on.
    Fly(Flight),
    /// Who steers their body, and the physics, know that it is in the air, or not any more.
    SetAirborne(bool),
    /// Somebody belongs to the sky of the world from now on, and to none of its cells.
    EnterSky(Who),
    /// They belong to the cell below them again.
    LeaveSky(Who),
    /// They look there, as angles.
    Turn(Vec3),
    /// They do not die before they are on the ground.
    PutOffDeath,
    /// They can die again at once.
    AllowDeath,
    /// Others walk around where they stand.
    CutGround,
    /// Others can walk there again.
    FreeGround,
    /// Their animation ends at a place, and in this heading if it matters.
    EndAnimationAt(Vec3, Option<f32>),
    /// They use the furniture that they landed on.
    SitDown,
    /// They are at once at a place, and look in this heading.
    Appear(Vec3, f32),
    /// They play an animation.
    Play {
        /// For this action.
        action: Action,
        /// The animation, if the way names one.
        animation: Option<Text>,
        /// Who else is in it.
        target: Option<FormId>,
        /// How they fly from then on if there is no animation: [`Flying::change`] says what comes of it.
        or_else: Option<Flight>,
    },
    /// The player gets to where they wanted to fly to.
    EndFastTravel,
}

/// Who enters or leaves the sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// Who flies.
    Flyer,
    /// Who rides along. The player never counts, as they have their own way to change cells.
    Passenger(FormId),
}

/// Somebody who can fly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flying {
    /// Whether and how they fly.
    pub flight: Flight,
    /// Where they are.
    pub position: Vec3,
    /// Which way they look.
    pub heading: f32,
    /// Whether they are in a world, and not in a room.
    pub is_in_world: bool,
    /// Whether they belong to the sky of that world.
    pub is_in_sky: bool,
    /// How far their body in the physics is tilted, if they have one and think.
    pub pitch: Option<f32>,
    /// Whether their race does not die in the air.
    pub dies_on_ground: bool,
    /// Whether others walk around them once they have landed, as their keyword says.
    pub cuts_ground: bool,
    /// Whether others walk around them now.
    pub is_obstacle: bool,
    /// Whether they think, and have furniture that they land on.
    pub has_furniture: bool,
    /// Where the target of their [`Act`] is, if it is still there.
    pub target: Option<Vec3>,
    /// Whether the player rides on them.
    pub carries_player: bool,
    /// Who else rides along.
    pub passengers: Vec<FormId>,
}

impl Flying {
    /// Whether somebody can begin to fly: their race does, their animations do not show that they are hurt, they may,
    /// nothing is in the way, and they have some health left.
    pub fn can_fly(flies: bool, is_injured: bool, posture: &Posture, health: f32) -> bool {
        flies && !is_injured && posture.may_fly && !posture.is_flight_blocked && health > 0.0
    }

    /// Whether others walk around somebody of a race that flies, who is on the ground and has the keyword for that.
    pub fn is_in_the_way(flies: bool, has_keyword: bool, flight: Flight) -> bool {
        flies && has_keyword && flight == Flight::None
    }

    /// They fly in another way from now on, or not any more.
    pub fn change(&mut self, flight: Flight) -> Vec<Deed> {
        let before = std::mem::replace(&mut self.flight, flight);
        if flight == before {
            return Vec::new();
        }
        let mut deeds = vec![Deed::Fly(flight), Deed::SetAirborne(is_airborne(flight))];
        let is_up = flight != Flight::None;
        if self.is_in_world && is_up != self.is_in_sky {
            let passengers = self.passengers.iter().copied().map(Who::Passenger);
            let all = std::iter::once(Who::Flyer).chain(passengers);
            deeds.extend(all.map(if is_up { Deed::EnterSky } else { Deed::LeaveSky }));
            self.is_in_sky = is_up;
        }
        if let Some(pitch) = self.pitch.filter(|_| flight == Flight::TakingOff) {
            deeds.push(Deed::Turn(Vec3::new(pitch, 0.0, self.heading)));
        }
        if self.dies_on_ground {
            if before == Flight::None {
                deeds.push(Deed::PutOffDeath);
            } else if !is_up && before != Flight::Landing {
                deeds.push(Deed::AllowDeath);
            }
        }
        if self.cuts_ground {
            if !is_up {
                self.is_obstacle = true;
                deeds.push(Deed::CutGround);
            } else if before == Flight::None && self.is_obstacle {
                self.is_obstacle = false;
                deeds.push(Deed::FreeGround);
            }
        }
        deeds
    }

    /// What they do when they are at the end of a way.
    pub fn arrive(&mut self, journey: &Journey) -> Vec<Deed> {
        match &journey.maneuver {
            Some(Maneuver::TakeOff { .. }) => match self.flight {
                Flight::None | Flight::Perching => self.start(Flight::TakingOff, Some(journey)),
                Flight::Hovering => self.stop_hover(Some(journey)),
                Flight::TakingOff | Flight::Cruising | Flight::Landing | Flight::Acting => Vec::new(),
            },
            Some(Maneuver::Hover { .. }) => self.start_hover(Some(journey)),
            Some(Maneuver::Land { .. }) => self.stop(false, Some(journey)),
            Some(Maneuver::Act(act)) => self.begin_act(act, journey),
            Some(Maneuver::Cruise) | None => Vec::new(),
        }
    }

    /// They begin to fly. The animation makes those who take off change how they fly, so that does not happen here.
    pub fn start(&mut self, flight: Flight, journey: Option<&Journey>) -> Vec<Deed> {
        let mut deeds = if flight == Flight::TakingOff { Vec::new() } else { self.change(flight) };
        deeds.extend([Deed::EndAnimationAt(self.position, Some(self.heading)), play(Action::Start, take_off(journey))]);
        deeds
    }

    /// They stop flying: they land, or are on the ground at once.
    pub fn stop(&mut self, at_once: bool, journey: Option<&Journey>) -> Vec<Deed> {
        let mut deeds = self.change(if at_once { Flight::None } else { Flight::Landing });
        let mut named = None;
        if let Some((journey, Maneuver::Land { animation, ground, .. })) = with_maneuver(journey) {
            named = animation.clone();
            let heading = journey.given_heading();
            deeds.push(Deed::EndAnimationAt(*ground, heading.or(Some(self.heading))));
            if self.has_furniture {
                deeds.push(Deed::SitDown);
                let goal = journey.errand.search.request.goal.position;
                deeds.extend(heading.map(|heading| Deed::Appear(goal, heading)));
            }
        }
        deeds.push(play(Action::Stop, named));
        deeds.extend(self.carries_player.then_some(Deed::EndFastTravel));
        deeds
    }

    /// They begin to hover. If there is no animation for it, they just do.
    pub fn start_hover(&self, journey: Option<&Journey>) -> Vec<Deed> {
        let mut deeds = Vec::new();
        let mut named = None;
        if let Some((journey, Maneuver::Hover { animation, position })) = with_maneuver(journey) {
            named = animation.clone();
            deeds.push(Deed::EndAnimationAt(*position, journey.heading_at_goal()));
        }
        let (action, or_else) = (Action::StartHover, Some(Flight::Hovering));
        deeds.push(Deed::Play { action, animation: named, target: None, or_else });
        deeds
    }

    /// They fly on after hovering.
    pub fn stop_hover(&self, journey: Option<&Journey>) -> Vec<Deed> {
        vec![Deed::EndAnimationAt(self.position, Some(self.heading)), play(Action::StopHover, take_off(journey))]
    }

    /// They get close to do something in the air.
    fn begin_act(&mut self, act: &Act, journey: &Journey) -> Vec<Deed> {
        let mut deeds = self.change(Flight::Acting);
        let end = act.target.and(self.target).map_or_else(
            || (act.position, journey.heading_at_goal()),
            |target| (target, Some(self.heading_over(target))),
        );
        deeds.push(Deed::EndAnimationAt(end.0, end.1));
        deeds.push(play(Action::Other(act.action), Some(act.approach.clone())));
        deeds
    }

    /// Which way they look at a target. Right above it, the original takes their height for that angle.
    fn heading_over(&self, target: Vec3) -> f32 {
        const CLOSE: f32 = 0.1;
        let way = (target - self.position).with_z(0.0);
        if way.length() > CLOSE { heading(way) } else { self.position.z }
    }
}

fn play(action: Action, animation: Option<Text>) -> Deed {
    Deed::Play { action, animation, target: None, or_else: None }
}

/// The animation that a way names for taking off.
fn take_off(journey: Option<&Journey>) -> Option<Text> {
    if let Some(Maneuver::TakeOff { animation }) = &journey?.maneuver { animation.clone() } else { None }
}

fn with_maneuver(journey: Option<&Journey>) -> Option<(&Journey, &Maneuver)> {
    journey.and_then(|journey| Some((journey, journey.maneuver.as_ref()?)))
}
