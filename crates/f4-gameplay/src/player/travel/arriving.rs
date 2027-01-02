//! Carrying out a request: what goes before and after the player's being put elsewhere.

use f4_forms::{Link, world_location::WorldLocation};
use f4_world::{ReferenceKey, cells::Place};

use super::{
    Carrier, Deed, Request, Space, Stage, Stand, Travel, TravelSettings,
    placing::Goal,
    square,
};

/// A marker on the map that the player travels to, or what stands for it.
pub(super) struct Target {
    pub key: ReferenceKey,
    pub stand: Stand,
    /// How long the way there is, if there is one.
    pub distance: Option<f32>,
}

impl Travel {
    /// Does what was asked for, if anything was. This is for the start of each frame. Says whether the player is
    /// somewhere else now.
    pub fn go_on(&mut self, settings: &TravelSettings, is_survival: bool, carrier: &mut impl Carrier) -> bool {
        if carrier.has_question_open() {
            return false;
        }
        if is_in_transition_room(carrier) && self.queued.as_ref().is_some_and(|request| request.marker.is_some()) {
            // Nobody travels over the map from an elevator.
            self.queued = None;
            return false;
        }
        if let Some(jail) = self.jail.take_if(|_| carrier.mount().is_none())
            && let Some(request) = carrier.serve(jail)
        {
            self.queued = Some(request);
        }
        if self.queued.is_some() {
            self.after_start = None;
        }
        if self.queued.is_some() || self.after_start.is_some() {
            carrier.carry_out(Deed::DryCamera);
            self.fly(settings, carrier);
        }
        let Some(request) = self.queued.take() else { return false };
        let has_moved = self.carry_out(request, settings, is_survival, carrier);
        if has_moved {
            settle_in(carrier);
        }
        has_moved
    }

    /// Lets the player land at a marker, if they fly and can. Who sits on something that could fly starts first.
    fn fly(&mut self, settings: &TravelSettings, carrier: &mut impl Carrier) {
        let request = self.queued.as_ref().or(self.after_start.as_ref());
        let Some(marker) = request.and_then(|request| request.marker).filter(|_| settings.lands) else { return };
        if !carrier.can_fly_to(marker) {
            return;
        }
        let Some(mount) = carrier.mount() else { return };
        if carrier.is_flying(mount) {
            if let Some(spot) = carrier.landing_spot(marker)
                && (!spot.is_furniture || carrier.reserve(mount, spot.at))
            {
                carrier.carry_out(Deed::Land(spot));
            }
            self.after_start = None;
            self.queued = None;
        } else if let Some(request) = self.queued.take()
            && self.after_start.is_none()
        {
            carrier.carry_out(Deed::TakeOff);
            self.after_start = Some(request);
        }
    }

    /// Says whether the player is somewhere else now.
    fn carry_out(
        &mut self,
        mut request: Request,
        settings: &TravelSettings,
        is_survival: bool,
        carrier: &mut impl Carrier,
    ) -> bool {
        carrier.carry_out(Deed::FinishTasks);
        carrier.carry_out(Deed::AllowControls);
        carrier.carry_out(Deed::EndWhatGoesOn);
        if carrier.mount().is_none() {
            carrier.carry_out(Deed::GetUp);
        }

        let is_seamless = is_in_transition_room(carrier)
            || request.room().is_some_and(|room| carrier.is_transition_room(Place::Room(room)));
        let hides_screen = is_seamless || request.is_seamless && request.room().is_some();
        let mut stays_dark = false;
        if !hides_screen && request.is_seamless {
            // There has to be a loading screen outside. The picture is usually dark already then.
            request.is_seamless = false;
            stays_dark = carrier.is_dark();
        }

        request.marker = request.marker.filter(|&marker| carrier.is_there(marker));
        request.furniture = request.furniture.filter(|&furniture| carrier.is_there(furniture));
        let saves = request.may_save && settings.saves && !is_survival;
        let (target, mut location, is_loaded) = find(&mut request, saves, carrier);
        carrier.carry_out(Deed::ShowLoading { location, is_loaded, is_hidden: hides_screen });
        if !hides_screen && !is_loaded && !is_in_transition_room(carrier) {
            carrier.carry_out(Deed::UnloadCells);
        }
        carrier.carry_out(Deed::StartQuests);
        carrier.carry_out(Deed::Tell { stage: Stage::Leaves, is_seamless });
        self.is_moving = true;
        if request.blends_sky {
            carrier.carry_out(Deed::UpdateSky);
            carrier.carry_out(Deed::BlendSky);
        }

        let has_moved = match &target {
            Some(target) if carrier.has_model() => {
                self.travel_to(target, hides_screen, settings, carrier);
                true
            }
            _ => {
                if let Some(Target { stand, .. }) = target {
                    let of_marker = stand.place.map(Space::from).filter(|space| matches!(space, Space::World(_)));
                    request.space = of_marker.or(request.room().map(Space::Room));
                    (request.position, request.angle) = (stand.position, stand.angle);
                    request.resets_weather = true;
                }
                let has_moved = self.stand_at(&request, &mut location, carrier);
                if let Some(furniture) = request.furniture
                    && carrier.is_furniture(furniture)
                    && carrier.take_seat(furniture)
                {
                    carrier.carry_out(Deed::Use(furniture));
                }
                has_moved
            }
        };
        for deed in [Deed::ForgetGreetings, Deed::SortPeople, Deed::FindQuests, Deed::AwaitPackages] {
            carrier.carry_out(deed);
        }
        self.is_moving = false;
        carrier.carry_out(Deed::Tell { stage: Stage::IsThere, is_seamless });
        self.arrive(&request, location, is_seamless, stays_dark, carrier);
        has_moved
    }

    /// Puts the player where a request says, without time going by. Says whether it says where.
    fn stand_at(
        &mut self,
        request: &Request,
        location: &mut Option<Link<WorldLocation>>,
        carrier: &mut impl Carrier,
    ) -> bool {
        let Some(space) = request.space else { return false };
        let goal = Goal { position: request.position, angle: request.angle, resets_weather: request.resets_weather };
        let place = match space {
            Space::World(world) => {
                self.put_outside(world, &goal, carrier);
                square(world, request.position)
            }
            Space::Room(room) => {
                self.put(Place::Room(room), &goal, carrier);
                Place::Room(room)
            }
        };
        *location = carrier.location_at(place, request.position);
        if let Some(script) = request.waiting {
            carrier.carry_out(Deed::Wake(script));
        }
        true
    }

    /// Gets everything ready around the player.
    fn arrive(
        &mut self,
        request: &Request,
        location: Option<Link<WorldLocation>>,
        is_seamless: bool,
        stays_dark: bool,
        carrier: &mut impl Carrier,
    ) {
        if !request.is_seamless {
            carrier.carry_out(Deed::FinishReading);
        }
        if let Some(place) = request.next_door.and_then(|door| carrier.behind(door)) {
            carrier.carry_out(Deed::Preload(place));
        }
        carrier.carry_out(Deed::UpdateQuests);
        carrier.carry_out(Deed::Tell { stage: Stage::Arrives, is_seamless });
        if !is_in_transition_room(carrier) {
            carrier.carry_out(Deed::ShowPeople);
        }
        if self.saves_at_door && !request.blends_sky {
            carrier.carry_out(Deed::SaveAtDoor);
            self.saves_at_door = false;
        }
        if !request.is_seamless {
            carrier.carry_out(Deed::HideLoading { location, stays_dark });
        }
        if let Some(door) = request.walks_out_of {
            carrier.carry_out(Deed::WalkOutOf(door));
        }
        if !request.blends_sky {
            carrier.carry_out(Deed::SkipSkyChange);
        }
        carrier.carry_out(Deed::UpdateSky);
        carrier.carry_out(Deed::ForgetTrespass);
    }
}

/// Whether the player is in a small room that only joins two others, such as an elevator.
fn is_in_transition_room(carrier: &impl Carrier) -> bool {
    carrier.player_place().is_some_and(|place| carrier.is_transition_room(place))
}

/// What follows once the player is elsewhere.
fn settle_in(carrier: &mut impl Carrier) {
    if !carrier.is_loading_save() {
        carrier.carry_out(Deed::EndRest);
        carrier.carry_out(Deed::FindNeighbors);
    }
    for deed in [Deed::EndChatter, Deed::LeaveWater, Deed::ForgetAttacks, Deed::CheckGoals] {
        carrier.carry_out(deed);
    }
}

/// Finds out what a request leads to: the marker if there is one, the location, and whether all is loaded there.
fn find(
    request: &mut Request,
    saves: bool,
    carrier: &mut impl Carrier,
) -> (Option<Target>, Option<Link<WorldLocation>>, bool) {
    if let Some(marker) = request.marker {
        if saves {
            carrier.carry_out(Deed::Save);
        }
        let mut location = carrier.location_of(marker);
        let target = nearest_linked(marker, carrier);
        if target.key != marker {
            // The original does so, whatever for. The map remembers it as the place outside if a room follows.
            let position = carrier.stand(marker).position;
            carrier.carry_out(Deed::Count(position));
            location = location.or_else(|| carrier.location_of(target.key));
        }
        let is_loaded = target.stand.place.is_some_and(|place| carrier.is_loaded(place));
        return (Some(target), location, is_loaded);
    }
    match request.space {
        Some(Space::World(world)) => {
            if let Some([east, north]) = carrier.middle_if_outside(world, request.position) {
                const SQUARE: f32 = f4_forms::cell::Cell::SIZE;
                (request.position.x, request.position.y) = (f32::from(east) * SQUARE, f32::from(north) * SQUARE);
            }
            let place = square(world, request.position);
            (None, carrier.location_at(place, request.position), carrier.is_loaded(place))
        }
        Some(Space::Room(room)) => (None, carrier.location_at(Place::Room(room), request.position), true),
        None => (None, None, false),
    }
}

/// Of everything that a marker is linked to, one after the other, that with the shortest way from the player. Without
/// links, it is the marker itself.
fn nearest_linked(marker: ReferenceKey, carrier: &impl Carrier) -> Target {
    let target = |key, distance| Target { key, stand: carrier.stand(key), distance };
    let Some(first) = carrier.linked(marker) else { return target(marker, carrier.way_length(marker)) };
    let (mut nearest, mut shortest) = (first, None);
    let mut seen = vec![];
    let mut next = Some(first);
    // The original never ends if the links lead around in a circle.
    while let Some(key) = next.filter(|key| !seen.contains(key)) {
        seen.push(key);
        if let Some(length) = carrier.way_length(key)
            && shortest.is_none_or(|shortest| length < shortest)
        {
            (nearest, shortest) = (key, Some(length));
        }
        next = carrier.linked(key);
    }
    target(nearest, shortest)
}
