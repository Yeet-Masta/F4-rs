//! Traveling over the map.

use glam::Vec3;

use super::{
    Carrier, Deed, Space, Stage, Travel, TravelSettings,
    arriving::Target,
    placing::Goal,
};

/// How far to the side of the player their horse is, in game units, if they do not sit on it and the place has no
/// marker for it.
const HORSE_DISTANCE: f32 = 128.0;

impl Travel {
    /// Brings the player and who travels with them to a marker, and lets the time for that go by. Nothing happens if
    /// the player carries too much.
    pub(super) fn travel_to(
        &mut self,
        target: &Target,
        hides_screen: bool,
        settings: &TravelSettings,
        carrier: &mut impl Carrier,
    ) {
        if carrier.is_overloaded() {
            return;
        }
        carrier.carry_out(Deed::EndHinderingEffects);
        self.is_traveling = true;
        if carrier.is_commanding() {
            carrier.carry_out(Deed::StopCommanding);
        }
        carrier.carry_out(Deed::StopSwimming);
        if carrier.has_to_get_up() {
            carrier.carry_out(Deed::GetUp);
        }
        let location = carrier.location_of(target.key);
        let speed = Some(carrier.walking_speed()).filter(|&speed| speed > 0.0).unwrap_or(1.0);
        let seconds = target.distance.unwrap_or(0.0) / (settings.speed * speed);
        carrier.carry_out(Deed::ShowLoading { location, is_loaded: false, is_hidden: hides_screen });
        pass_time(seconds, carrier);

        let (from, to) = (carrier.player_place().and_then(world), target.stand.place.and_then(world));
        self.last_mount = self.last_mount.filter(|&mount| carrier.is_own_mount(mount));
        let is_same_world = from.is_some() && from == to;
        let brings_others = target.stand.place.is_none_or(|place| carrier.admits_followers(place));
        let ridden = carrier.mount().filter(|_| brings_others);
        if let Some(mount) = ridden {
            let rides_on = is_same_world && carrier.is_in_cell(mount);
            carrier.carry_out(if rides_on { Deed::LeadAway(mount) } else { Deed::GetOff });
        }

        let goal = Goal { position: target.stand.position, angle: target.stand.angle, resets_weather: true };
        match target.stand.place.map(|place| (place, Space::from(place))) {
            Some((room, Space::Room(_))) => self.put(room, &goal, carrier),
            Some((_, Space::World(world))) => self.put_outside(world, &goal, carrier),
            None => {}
        }

        if brings_others {
            let location = carrier.location_of(target.key);
            let marker = location.map(|location| carrier.marker_of(location));
            carrier.carry_out(Deed::BringFollowers { to: target.key, location: marker });
            if from.is_some() && to.is_some() {
                self.bring_mounts(target, ridden, is_same_world, carrier);
            }
        }
        for deed in [Deed::SortPeople, Deed::SpreadOut, Deed::DecideAgain] {
            carrier.carry_out(deed);
        }
        self.is_traveling = false;
        carrier.carry_out(Deed::ShowChanges);
        carrier.carry_out(Deed::EndFights);
    }

    /// Brings what the player rides, and what they rode last.
    fn bring_mounts(
        &self,
        target: &Target,
        ridden: Option<f4_world::ReferenceKey>,
        is_same_world: bool,
        carrier: &mut impl Carrier,
    ) {
        if !is_same_world {
            if let Some(mount) = self.last_mount.or(ridden) {
                carrier.carry_out(Deed::BringToMountMarker(mount));
            }
            return;
        }
        let (position, heading) = (target.stand.position, target.stand.angle.z);
        if let Some(led) = self.last_mount.filter(|&led| Some(led) != ridden) {
            let location = carrier.location_of(target.key);
            if location.is_some_and(|location| carrier.marker_of(location).is_some()) {
                carrier.carry_out(Deed::BringToMountMarker(led));
            } else {
                let (sine, cosine) = heading.sin_cos();
                let beside = Vec3::new(cosine, -sine, 0.0) * HORSE_DISTANCE;
                carrier.carry_out(Deed::Bring { who: led, position: position + beside, heading });
            }
        }
        if let Some(who) = ridden {
            carrier.carry_out(Deed::Bring { who, position, heading });
        }
    }
}

/// Lets time go by on the way.
fn pass_time(seconds: f32, carrier: &mut impl Carrier) {
    /// For how many seconds the player gets better, however long the way is.
    const HEALING: f32 = 2.0;
    carrier.carry_out(Deed::Tell { stage: Stage::PassesTime, is_seamless: false });
    carrier.carry_out(Deed::PassTime(seconds));
    carrier.carry_out(Deed::SortPeople);
    carrier.carry_out(Deed::Heal(HEALING));
    carrier.carry_out(Deed::Tell { stage: Stage::HasPassedTime, is_seamless: false });
}

fn world(place: f4_world::cells::Place) -> Option<f4_forms::Link<f4_forms::world::World>> {
    match Space::from(place) {
        Space::World(world) => Some(world),
        Space::Room(_) => None,
    }
}
