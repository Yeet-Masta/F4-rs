//! Putting the player into a cell.

use std::f32::consts::{PI, TAU};

use f4_forms::{Link, world::World};
use f4_world::cells::Place;
use glam::{Vec2, Vec3};

use super::{Carrier, Deed, Travel, carrier::Zone, square};

/// Where exactly the player gets to.
pub(super) struct Goal {
    pub position: Vec3,
    pub angle: Vec3,
    pub resets_weather: bool,
}

impl Travel {
    /// Puts the player somewhere in a world.
    pub(super) fn put_outside(&mut self, world: Link<World>, goal: &Goal, carrier: &mut impl Carrier) {
        let place = square(world, goal.position);
        carrier.carry_out(Deed::EnterZone(Zone::OfWorld(world)));
        if !carrier.is_shown(place) {
            if carrier.player_place().is_some() {
                carrier.carry_out(Deed::LeaveCell);
            }
            carrier.carry_out(Deed::UnloadCells);
        }
        self.put(place, goal, carrier);
    }

    /// Puts the player into a cell.
    pub(super) fn put(&mut self, place: Place, goal: &Goal, carrier: &mut impl Carrier) {
        for deed in [Deed::ReleaseButtons, Deed::StopAttack, Deed::EndGuides, Deed::ForgetSounds] {
            carrier.carry_out(deed);
        }
        self.leave(place, carrier);

        /// The player falls these last units, in order not to begin in the ground.
        const HEIGHT_ABOVE_GROUND: f32 = 10.0;
        let position = goal.position + Vec3::Z * HEIGHT_ABOVE_GROUND;
        carrier.carry_out(Deed::StandAt(position));
        carrier.carry_out(Deed::Turn(goal.angle));
        let ahead = Vec2::from(carrier.player_heading().sin_cos());
        carrier.carry_out(Deed::Listen { from: position + Vec3::Z * carrier.eye_height(), ahead });
        carrier.carry_out(Deed::EndWhatGoesOn);
        carrier.carry_out(Deed::ForgetTriangle);
        carrier.carry_out(Deed::Load(place));
        if goal.resets_weather {
            carrier.carry_out(Deed::ResetWeather);
        }
        carrier.carry_out(Deed::Enter(place));
        let is_loading_save = carrier.is_loading_save();
        if !is_loading_save {
            carrier.carry_out(Deed::FinishReading);
        }
        if carrier.has_model() {
            carrier.carry_out(Deed::Tilt(tilt(goal.angle)));
        }
        if carrier.has_body() {
            if !is_loading_save {
                find_ground(place, carrier);
            }
            carrier.carry_out(Deed::ShowPlayer);
        }
        if !is_loading_save {
            carrier.carry_out(Deed::AddLights);
        }
        // In other cells, followers find their own way, or traveled along.
        if carrier.is_transition_room(place) && carrier.admits_followers(place) {
            carrier.carry_out(Deed::GatherFollowers(place));
        }
    }

    /// Takes the player out of the cell that they are in, for one that they go to.
    fn leave(&mut self, to: Place, carrier: &mut impl Carrier) {
        let from = carrier.player_place();
        // Who is nowhere counts as being in a room.
        let world_outside = match from {
            Some(Place::Square(world, _)) => Some(world),
            Some(Place::Room(_)) | None => None,
        };
        let is_room = matches!(to, Place::Room(_));
        if is_room == world_outside.is_some() {
            carrier.carry_out(Deed::SwitchSky);
        }
        if let Some(world) = world_outside.filter(|_| is_room) {
            self.outside = carrier.on_map(world, carrier.player_position());
        }
        carrier.carry_out(Deed::EnterZone(Zone::OfCell(to)));
        if from.is_some() {
            carrier.carry_out(Deed::LeaveCell);
        }
    }
}

/// Puts the player onto the ground.
fn find_ground(place: Place, carrier: &mut impl Carrier) {
    /// How high above the land somebody is at least.
    const LEAST_HEIGHT: f32 = 32.0;
    let mut position = carrier.player_position();
    if matches!(place, Place::Square(..))
        && let Some(land) = carrier.land_height(place, position)
        && land + LEAST_HEIGHT > position.z
    {
        position.z = land + LEAST_HEIGHT;
        carrier.carry_out(Deed::StandAt(position));
    }
    if !carrier.settle() {
        carrier.carry_out(Deed::StandAt(position));
    }
}

/// How far the model of somebody is tilted who looks that way: up and down together with the tilt to the side.
///
/// The original computes the heading too, and then throws it away.
fn tilt(angle: Vec3) -> f32 {
    let mut heading = angle.z;
    if heading.abs() > PI {
        heading -= TAU * (heading / TAU).round();
    }
    if heading >= 0.0 { angle.x - angle.y } else { angle.x + angle.y }
}
