//! How a person does what does not depend on the inputs of their package: to walk, to flee, to keep watch.

use f4_core::random::Random;
use f4_forms::{Link, cell::Cell, keyword::Keyword, quest::Quest, world::World as Land};
use f4_navigation::{Path, PathPoint, follow::track::Mark};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    deeds::{Deed, Warp},
    journey::{Journey, Leads},
    person::{Errand, Settings, Somebody, World},
};
use crate::{
    detection::Awareness,
    life::{Flight, Movement, Weapon},
    packages::{
        choose::Closeness,
        places::{Area, Presence, Space, Spot, Surroundings},
        rules::flags::{Flags, Manner, Speed},
        tree::{
            Outcome, Turn,
            behavior::{Person, Request},
            guard::{
                self, Asked, Doer, Maneuver, Route, Way,
                flee::{Doorway, Fugitive},
                watch::Watcher,
            },
            live::Posture,
            walk::{
                escort::{Escorted, Escorter, Guide, Lead},
                follow::{Companion, Follower, Leader, Next},
                order::{OnWay, Order, Walker, WayKey, Where},
                route::Posts,
                start::Newcomer,
                travel::{self, Guest, Haste, Travel, Traveler},
                wander::{Search, Wanderer},
                warp::Patience,
            },
        },
    },
};

/// Lets calls of these functions go to a part of a struct.
macro_rules! pass {
    ($($part:ident).+ => ) => {};
    ($($part:ident).+ =>
        fn $name:ident(&$this:ident $(, $argument:ident: $type:ty)*) $(-> $result:ty)?; $($rest:tt)*
    ) => {
        fn $name(&$this $(, $argument: $type)*) $(-> $result)? {
            $this.$($part).+.$name($($argument),*)
        }
        pass! { $($part).+ => $($rest)* }
    };
    ($($part:ident).+ =>
        fn $name:ident(&mut $this:ident $(, $argument:ident: $type:ty)*) $(-> $result:ty)?; $($rest:tt)*
    ) => {
        fn $name(&mut $this $(, $argument: $type)*) $(-> $result)? {
            $this.$($part).+.$name($($argument),*)
        }
        pass! { $($part).+ => $($rest)* }
    };
}

/// Asks the world instead of this struct where everything is.
macro_rules! surroundings {
    ($type:ident, $($part:ident).+) => {
        impl<W: World, P> Surroundings for $type<'_, W, P> {
            pass! { $($part).+ =>
                fn reference(&self, id: f4_forms::FormId) -> Option<ReferenceKey>;
                fn id(&self, reference: ReferenceKey) -> Option<f4_forms::FormId>;
                fn presence(&self, reference: ReferenceKey) -> Option<Presence>;
                fn linked(&self, reference: ReferenceKey, keyword: Option<Link<Keyword>>) -> Option<ReferenceKey>;
                fn origin(&self, reference: ReferenceKey) -> Option<Spot>;
                fn package_start(&self, reference: ReferenceKey) -> Spot;
                fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey>;
                fn alias_member(&self, quest: Link<Quest>, alias: u32, index: u32) -> Option<ReferenceKey>;
                fn alias_marker(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey>;
                fn space(&self, cell: Link<Cell>) -> Option<Space>;
                fn entrance(&self, cell: Link<Cell>) -> Vec3;
                fn land(&self, world: Link<Land>) -> Link<Land>;
                fn ground(&self, reference: ReferenceKey, position: Vec3, above: f32, below: f32) -> Option<Vec3>;
                fn is_in_trigger(&self, trigger: ReferenceKey, reference: ReferenceKey) -> Option<bool>;
            }
        }
    };
}
pub(super) use {pass, surroundings};

/// A person who does a procedure, without the inputs of it.
pub(super) struct Limbs<'a, W, P> {
    /// The person.
    pub me: ReferenceKey,
    /// Everything around them.
    pub world: &'a W,
    /// What they know, do and have.
    pub person: &'a mut P,
    /// All settings.
    pub settings: &'a Settings,
    /// What the record of the package says by its flags. Steps change those that count now, but not these.
    pub record_flags: Flags,
}

surroundings!(Limbs, world);

impl<W: World, P: Somebody> Limbs<'_, W, P> {
    /// Does one thing that needs no answer.
    pub fn act(&mut self, deed: impl Into<Deed>) {
        self.person.act(deed.into());
    }

    /// Where a reference is, if it is still there.
    pub fn place(&self, reference: ReferenceKey) -> Option<Where> {
        let presence = self.world.presence(reference)?;
        Some(Where { position: presence.position, space: presence.space })
    }

    /// Moves like this to something at a distance, which is squared. `radius` is how close is close enough.
    pub fn approach(&mut self, distance: f32, radius: f32) {
        let movement = self.movement_to(distance, radius);
        self.act(Deed::Move { movement, as_package_says: true });
    }

    fn movement_to(&self, distance: f32, radius: f32) -> Movement {
        let limit = radius * radius;
        self.person.movement_for(Errand::Approach { distance, limits: [limit, limit * 4.0] })
    }

    /// Whether somebody sits or lies, and not on a mount.
    pub fn is_resting(&self, who: ReferenceKey) -> bool {
        self.world.posture(who).is_done() && !self.world.is_mounted(who)
    }

    /// The speed that the package wants, if it does.
    pub fn package_speed(&self) -> Option<Speed> {
        let manner = self.person.manner();
        manner.speed.filter(|_| manner.flags.contains(Flags::HAS_SPEED))
    }

    /// Goes on with a way for a frame. `area` gives where it leads, if that is not known yet.
    pub fn travel_as(
        &mut self,
        travel: &mut Travel,
        inputs: travel::Inputs,
        area: impl FnOnce() -> Option<(u8, Area)>,
    ) -> Outcome {
        let scene = travel::Scene {
            person: self.me,
            inputs,
            world: self.world,
            reconsiders: self.record_flags & (Flags::MUST_REACH_PLACE | Flags::ONCE_PER_DAY) == Flags::MUST_REACH_PLACE,
            disarms: self.person.manner().flags.contains(Flags::WEAPON_UNEQUIPPED),
            nearness: &self.settings.nearness,
            settings: &self.settings.travel,
        };
        travel.go_on(&scene, area, self)
    }

    /// Goes on with a way that another procedure needs.
    pub fn travel_for(&mut self, travel: &mut Travel, rides: bool) -> Outcome {
        self.travel_as(travel, travel::Inputs { rides, ..travel::Inputs::default() }, || None)
    }
}

impl<W: World, P: Somebody> Person for Limbs<'_, W, P> {
    fn manner(&mut self) -> &mut Manner {
        self.person.manner_mut()
    }

    fn reconsider_combat(&mut self) {
        self.act(Deed::ReconsiderCombat);
    }

    fn is_fighting(&mut self) -> bool {
        self.person.facts().is_fighting
    }

    fn has_weapon_drawn(&self) -> bool {
        self.person.facts().weapon == Weapon::Out
    }

    fn follows_player(&mut self) -> bool {
        self.person.facts().follows_player
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::TakeSpeed => self.act(Deed::Move { movement: Movement::WALKS, as_package_says: true }),
            Request::PutWeaponAway => self.act(Deed::DrawWeapon(false)),
            Request::FollowPlayer { distance } => {
                let leader = self.world.player();
                self.act(Deed::Join { leader, distance });
                self.act(Deed::Follow(Some(leader)));
            }
            Request::StopFollowing => self.act(Deed::Follow(None)),
            Request::StopMoving => self.act(Deed::Stop),
        }
    }
}

impl<W: World, P: Somebody> Walker for Limbs<'_, W, P> {
    pass! { person =>
        fn way(&self) -> Option<WayKey>;
        fn on_way(&self) -> OnWay;
        fn may_search(&mut self) -> bool;
        fn mount(&mut self, rides: bool) -> bool;
    }

    fn go(&mut self, order: &Order) -> Option<WayKey> {
        let (way, is_accepted) = self.person.go(Journey::from(*order), None);
        is_accepted.then_some(way)
    }

    fn stop(&mut self) {
        self.act(Deed::Stop);
    }

    fn get_up(&mut self) {
        self.act(Deed::GetUp);
    }

    fn set_movement(&mut self, movement: Movement, as_package_says: bool) {
        self.act(Deed::Move { movement, as_package_says });
    }
}

impl<W: World, P: Somebody> Traveler for Limbs<'_, W, P> {
    fn guest(&self) -> Guest {
        let facts = self.person.facts();
        Guest {
            closeness: facts.closeness.unwrap_or(Closeness::Low),
            is_player: facts.is_player,
            is_immobile: facts.is_immobile,
            is_animated: facts.is_animated,
            is_passenger: facts.is_passenger,
            is_on_furniture: facts.is_resting(),
            flight: facts.flight,
            floats: facts.floats,
            may_turn: facts.turns_to_look
                && facts.posture == Posture::Up
                && !facts.is_turning
                && !facts.looks_at_something,
            haste: match facts {
                _ if facts.has_command => Haste::Command,
                _ if self.package_speed().is_some() => Haste::Package,
                _ => Haste::Nothing,
            },
        }
    }

    fn goal_of(&self, way: WayKey) -> Option<Vec3> {
        self.person.journey(way).map(|journey| journey.order.goal.position)
    }

    fn is_way_valid(&self) -> bool {
        self.person.on_way().is_found()
    }

    fn is_sky_marker(&self, reference: ReferenceKey) -> bool {
        self.world.is_sky_marker(reference)
    }

    fn has_time_to_search(&mut self) -> bool {
        self.person.has_time_to_search()
    }

    fn count_search(&mut self) {
        self.person.count_search();
    }

    fn noted_goal(&self) -> Option<Vec3> {
        self.person.facts().remembered
    }

    fn note_goal(&mut self, position: Vec3) {
        self.act(Deed::Remember(position));
    }

    fn movement_of_package(&self) -> Movement {
        // Without a speed they walk, but nobody asks then.
        Movement::default().with_speed(self.package_speed().unwrap_or(Speed::Walk))
    }

    fn movement_to_travel(&self) -> Movement {
        self.person.movement_for(Errand::Travel)
    }

    fn movement_within(&self, distance_squared: f32, limit: f32) -> Movement {
        self.person.movement_for(Errand::Approach { distance: distance_squared, limits: [limit; 2] })
    }

    fn be_blocked(&mut self, may_warp: Option<bool>) {
        if let Some(may_warp) = may_warp {
            self.act(Deed::AllowWarp(may_warp));
        }
        self.act(Deed::BeBlocked);
    }

    fn land_at(&mut self, target: ReferenceKey, searches: bool) {
        self.act(Deed::LandOn { target, searches });
    }

    fn land_in(&mut self, input: u8, searches: bool) {
        self.act(Deed::LandIn { input, searches });
    }

    fn fly(&mut self, order: &Order, perch: Option<ReferenceKey>) -> Option<WayKey> {
        let journey = Journey { leads: Leads::Landing(perch), ..Journey::from(*order) };
        let (way, is_accepted) = self.person.go(journey, None);
        is_accepted.then_some(way)
    }

    fn take_off(&mut self) {
        self.act(Deed::BeginFlight(Flight::Cruising));
    }

    fn stop_flying(&mut self) {
        self.act(Deed::StopFlying);
    }

    fn warp(&mut self, place: Where, heading: f32) {
        self.act(Deed::Warp { place, heading: Some(heading), kind: Warp::Together });
    }

    fn face(&mut self, heading: f32) {
        self.act(Deed::TurnAtOnce(heading));
    }

    fn turn(&mut self, heading: f32, tolerance: f32) {
        self.person.turn(heading, tolerance);
    }

    fn rest_idles(&mut self) {
        self.act(Deed::RestIdles);
    }

    fn reconsider_package(&mut self) {
        self.act(Deed::Reconsider);
    }

    fn disarm(&mut self) {
        self.act(Deed::Disarm);
    }
}

impl<W: World, P: Somebody> Wanderer for Limbs<'_, W, P> {
    fn search(&mut self, search: &Search) -> WayKey {
        self.person.search_place(search)
    }

    fn found(&self, search: WayKey) -> Option<Vec3> {
        self.person.found_place(search)
    }

    fn is_on_furniture(&self) -> bool {
        self.person.facts().is_resting()
    }

    fn avoids_roads(&self) -> bool {
        self.person.facts().avoids_roads
    }

    fn energy(&self) -> i32 {
        self.person.facts().energy.into()
    }

    fn is_bound_to_water(&self) -> bool {
        self.person.facts().is_bound_to_water
    }

    fn water_height(&self, position: Vec3) -> f32 {
        self.world.water_height(position)
    }

    fn space(&self) -> Option<Space> {
        self.person.facts().place.space
    }
}

impl<W: World, P: Somebody> Companion for Limbs<'_, W, P> {
    fn detects(&mut self, target: ReferenceKey) -> Option<bool> {
        self.person.notice(target).map(|awareness| awareness.in_sight)
    }

    /// Nobody has to be protected who does not fight.
    fn protect(&mut self, leader: ReferenceKey) -> bool {
        self.world.is_in_combat(leader) && self.person.protect(leader)
    }

    fn leader(&self, leader: ReferenceKey) -> Option<Leader> {
        let presence = self.world.presence(leader)?;
        let thing = self.world.thing(leader)?;
        let own = self.world.presence(self.me);
        let is_same_cell = own.is_some_and(|own| own.cell == presence.cell && own.space == presence.space);
        Some(Leader {
            place: Where { position: presence.position, space: presence.space },
            room: self.world.room_around(leader),
            distance_squared: own
                .filter(|own| own.space == presence.space)
                .map(|own| own.position.distance_squared(presence.position)),
            is_disabled: thing.is_disabled,
            is_deleted: thing.is_deleted,
            is_carried: self.world.holder(leader).is_some(),
            is_dead: thing.is_dead,
            is_unwelcome: is_same_cell && self.world.is_cell_private(leader),
            person: self.world.leading(leader, self.me),
        })
    }

    fn follower(&self) -> Follower {
        let facts = self.person.facts();
        let behind_others = self.person.behind_others();
        Follower {
            place: facts.place,
            body: facts.body,
            room: facts.room,
            path_radius: facts.path_radius,
            scale: facts.scale,
            is_on_furniture: facts.is_resting(),
            is_moving: facts.is_moving,
            is_stopping: facts.is_stopping,
            movement: facts.movement,
            can_run: facts.can_run,
            acceleration: facts.acceleration,
            stop_distance: facts.stop_distance,
            water: facts.water,
            behind_others,
        }
    }

    fn order_mut(&mut self) -> Option<&mut Order> {
        let way = self.person.way()?;
        self.person.journey_mut(way).map(|journey| &mut journey.order)
    }

    fn set_leader(&mut self, leader: Option<ReferenceKey>) {
        self.act(Deed::Follow(leader));
    }

    fn set_target(&mut self, target: ReferenceKey) {
        self.act(Deed::Target(Some(target)));
    }

    fn remember(&mut self, position: Vec3) {
        self.act(Deed::Remember(position));
    }

    fn join(&mut self, leader: ReferenceKey, distance: f32) {
        self.act(Deed::Join { leader, distance });
    }

    fn look_at(&mut self, target: ReferenceKey) {
        self.act(Deed::LookAt(target));
    }

    fn prepare(&mut self, order: &Order) -> WayKey {
        self.person.look_for(Journey::from(*order))
    }

    fn prepared(&mut self, search: WayKey) -> Option<Option<Path>> {
        let (_, found) = self.person.answer(Some(search))?;
        Some(found.map(|found| found.path))
    }

    fn change_to(&mut self, next: Next) -> WayKey {
        self.person.change_to(Journey::from(next.order), next.path, next.joins_at)
    }

    fn set_pace(&mut self, pace: f32) {
        self.act(Deed::SetPace(pace));
    }

    fn set_sprinting(&mut self, sprints: bool) {
        self.act(Deed::Sprint(sprints));
    }

    fn set_gait(&mut self, gait: Movement) {
        self.act(Deed::SetGait(gait));
    }

    pass! { person =>
        fn had_time(&self) -> bool;
        fn sees(&mut self, target: ReferenceKey) -> bool;
        fn closest_on_way(&self, position: Vec3) -> Option<(Mark, Vec3)>;
        fn place_on_way(&self) -> Mark;
        fn way_left(&self) -> Option<f32>;
        fn way_end(&self) -> Option<Vec3>;
        fn way_pace(&self) -> f32;
        fn points(&self) -> &[PathPoint];
        fn after(&self, distance: f32) -> Option<(Vec3, Vec3)>;
        fn may_warn(&self) -> bool;
        fn finds_warning(&mut self, leader: ReferenceKey) -> bool;
        fn warn(&mut self);
        fn stop_to_warn(&mut self);
        fn catch_up(&mut self, patience: &mut Patience) -> bool;
    }
}

impl<W: World, P: Somebody> Escorter for Limbs<'_, W, P> {
    fn guide(&self) -> Guide {
        /// How they move who have nowhere to go: the distance is 0, which is below any limit.
        const AT_EASE: Errand = Errand::Approach { distance: 0.0, limits: [1.0, 2.0] };

        let facts = self.person.facts();
        Guide {
            place: facts.place,
            heading: facts.body.angles.z,
            is_on_furniture: facts.is_resting(),
            is_busy_with_furniture: facts.posture != Posture::Up,
            is_moving: facts.is_moving,
            usual_movement: self.person.movement_for(AT_EASE),
            movement: facts.movement,
            package_speed: self.package_speed(),
            must_run: facts.must_run,
        }
    }

    fn escorted(&self, person: ReferenceKey) -> Option<Escorted> {
        let thing = self.world.thing(person)?;
        Some(Escorted {
            place: self.place(person)?,
            is_player: person == self.world.player(),
            is_disabled: thing.is_disabled,
            is_deleted: thing.is_deleted,
            follows: self.world.follows_escort(person, self.me),
            is_on_furniture: self.is_resting(person),
        })
    }

    fn let_get_up(&mut self, person: ReferenceKey) {
        self.act(Deed::LetGetUp(person));
    }

    fn lead(&mut self, person: ReferenceKey, lead: Lead) {
        self.act(Deed::Lead(person, lead));
    }

    fn release(&mut self, person: ReferenceKey) {
        self.act(Deed::Release(person));
    }

    fn set_target(&mut self, target: ReferenceKey) {
        self.act(Deed::Target(Some(target)));
    }

    fn set_escorts_player(&mut self, escorts: bool) {
        self.act(Deed::CountAsEscort(escorts));
    }

    fn tell_waits(&mut self, waits: bool) {
        self.act(Deed::TellWaits(waits));
    }

    fn complete(&mut self) {
        self.act(Deed::Complete);
    }

    fn go_soon(&mut self, order: &Order, seconds: f32) -> Option<WayKey> {
        let (way, is_accepted) = self.person.go_soon(Journey::from(*order), seconds);
        is_accepted.then_some(way)
    }

    fn take_way(&mut self) {
        self.person.take_late_way();
    }

    fn end_pace(&self, way: WayKey) -> f32 {
        self.person.journey(way).map_or(0.0, |journey| journey.order.end_pace)
    }

    fn gets_up_slowly(&self, _: bool) -> bool {
        self.person.facts().closeness.is_some_and(Closeness::is_near)
    }

    fn stand(&mut self) {
        self.act(Deed::Pose(Posture::Up));
    }

    fn look_ahead(&mut self) {
        self.act(Deed::StopLookingAround);
        self.act(Deed::LookAway);
        self.act(Deed::LookAhead);
    }

    fn end_idle(&mut self) {
        if self.person.facts().must_end_idle {
            self.act(Deed::StopIdle);
        }
    }

    fn be_blocked(&mut self) {
        self.act(Deed::BeBlocked);
    }

    fn wave(&mut self, person: ReferenceKey) {
        self.act(Deed::Wave(person));
    }

    fn rough_distance(&self, from: Option<ReferenceKey>, goal: Where) -> f32 {
        self.person.rough_distance(from.unwrap_or(self.me), goal)
    }

    pass! { person =>
        fn measure(&mut self, other: ReferenceKey, goal: Where, radius: Option<f32>);
        fn measured(&mut self) -> Option<[Option<f32>; 2]>;
        fn is_only_turning(&self, way: Option<WayKey>) -> bool;
    }
}

impl<W: World, P: Somebody> Posts for Limbs<'_, W, P> {
    fn is_there(&self, point: ReferenceKey) -> bool {
        self.world.presence(point).is_some()
    }

    fn next(&self, point: ReferenceKey) -> Option<ReferenceKey> {
        self.world.linked(point, None)
    }

    fn space(&self, point: ReferenceKey) -> Option<Space> {
        self.world.presence(point)?.space
    }

    fn keep(&mut self, point: ReferenceKey) {
        self.person.keep_post(point);
    }

    fn is_free(&mut self, point: ReferenceKey) -> bool {
        self.person.is_post_free(point)
    }

    fn take(&mut self, point: ReferenceKey) -> bool {
        self.person.take_post(point)
    }

    fn give_back(&mut self, point: ReferenceKey) {
        self.person.give_back_post(point);
    }
}

impl<W: World, P: Somebody> Newcomer for Limbs<'_, W, P> {
    fn ride_at_once(&mut self) {
        self.person.ride_at_once();
    }

    fn is_in_sky(&self) -> bool {
        !matches!(self.person.facts().flight, Flight::None | Flight::Perching)
    }

    fn take_seat(&mut self, furniture: ReferenceKey) -> Option<u32> {
        self.person.use_free_place(furniture)
    }

    fn sit_at_once(&mut self, furniture: ReferenceKey, seat: u32) {
        self.act(Deed::UseAtOnce { furniture, place: Some(seat) });
    }
}

impl<W: World, P: Somebody> Doer for Limbs<'_, W, P> {
    fn way(&self) -> Option<Way> {
        let id = self.person.way()?;
        let on_way = self.person.on_way();
        let stage = match on_way {
            OnWay { has_failed: true, .. } => guard::Stage::Failed,
            OnWay { is_done: true, .. } => guard::Stage::Arrived,
            OnWay { waits: true, .. } => guard::Stage::Queued,
            _ => guard::Stage::Going,
        };
        let is_grab =
            self.person.journey(id).is_some_and(|journey| matches!(journey.leads, Leads::Air(Maneuver::Grab { .. })));
        Some(Way { id, stage, distance_left: self.person.way_left().unwrap_or(0.0), is_grab })
    }

    fn count_search(&mut self) {
        self.person.count_search();
    }

    fn set_out(&mut self, route: Route) -> Asked {
        let facts = self.person.facts();
        let (id, is_accepted) = self.person.go(Journey::of_route(&route, facts.place, facts.body.angles.z), None);
        Asked { id, is_accepted }
    }

    fn act(&mut self, deed: guard::Deed) {
        self.person.act(deed.into());
    }

    fn random(&mut self) -> &mut Random {
        self.person.random()
    }
}

impl<W: World, P: Somebody> Fugitive for Limbs<'_, W, P> {
    type Travel = Travel;

    fn begin_travel(&mut self, goal: &Area) -> Travel {
        Travel::to(*goal)
    }

    fn travel(&mut self, travel: &mut Travel, rides: bool, _: &mut Turn) -> Outcome {
        self.travel_for(travel, rides)
    }

    /// Nothing is left to end: the way goes on until something else needs one.
    fn stop_travel(&mut self, _: Travel) {}

    fn change_mount(&mut self, rides: bool) -> bool {
        self.person.mount(rides)
    }

    fn may_search_way(&mut self) -> bool {
        self.person.may_search()
    }

    fn door_timer(&mut self) -> &mut f32 {
        self.person.door_timer()
    }

    fn is_player_talking(&self) -> bool {
        self.world.is_player_talking()
    }

    fn is_no_refuge(&self, person: ReferenceKey) -> bool {
        self.world.is_in_combat(person) || !self.world.can_move(person)
    }

    fn can_go_straight_to(&self, position: Vec3) -> bool {
        self.person.can_go_straight_to(position)
    }

    fn doors_within(&self, reach: f32) -> Vec<Doorway> {
        self.world.doors_near(self.person.facts().place.position, reach, self.me)
    }

    fn can_get_behind(&self, door: ReferenceKey) -> bool {
        self.person.can_get_behind(door)
    }
}

impl<W: World, P: Somebody> Watcher for Limbs<'_, W, P> {
    fn known(&self) -> Vec<ReferenceKey> {
        self.person.known()
    }

    fn notice(&mut self, person: ReferenceKey) -> Option<Awareness> {
        self.person.notice(person)
    }

    fn is_enemy(&mut self, person: ReferenceKey) -> bool {
        self.person.would_fight_back(person)
    }

    fn suspects_player(&self) -> bool {
        self.person.facts().suspects_player
    }
}
