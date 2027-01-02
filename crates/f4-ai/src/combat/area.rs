//! Areas that fighters stay in, and places that they take.
//!
//! An [`Area`] says where a fighter may go. Everybody near the player has a [`Standard`] one around themselves and their
//! target. Somebody who has to [`Hold`] a position has up to three, and gives up the narrower ones first. If a fighter
//! has several areas, the one with the highest rank counts. [`Areas`] has those of everybody, by [`AreaKey`].
//!
//! [`Places`] says which places people have or go to, so that nobody else goes there or into somebody's line of fire.

mod hold;
mod places;
mod save;
mod standard;

use f4_core::{maths::Sphere, settings::settings};
use f4_forms::{Link, package::Package};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, Timer},
};
use glam::Vec3;
use slotmap::SlotMap;

pub use self::{
    hold::{HeldArea, Hold, HoldFacts, HoldSettings},
    places::{Arc, Crowd, LineOfFire, PlaceKeeper, Places, PlacesSettings, Purpose, TakenPlace, Way},
    standard::{Standard, StandardFacts, StandardSettings, TargetFacts},
};
use super::{
    controller::{AreaKey, Class, Fighter},
    events::{Event, EventKind, HoldArea, Listener},
    group::Target,
    shapes::{Member, Segment, Shape, Solid},
    state::Place,
};
use crate::packages::places::Space;

settings! {
    /// Who fights from afar.
    pub struct RangedSettings {
        /// Whose weapons reach farther than this does not fight hand to hand.
        distance: f32 = Game("fCombatRangedDistance", 1024.0),
    }
}

/// All settings that areas need.
#[derive(Clone, Copy, Debug, Default)]
pub struct AreaSettings {
    /// For those who fight as they like.
    pub standard: StandardSettings,
    /// For those who hold a position.
    pub hold: HoldSettings,
    /// Who fights from afar.
    pub ranged: RangedSettings,
}

/// The shape of an area, and what it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Nothing is in an area without a shape. The game never makes one.
    pub shape: Option<Shape>,
    /// The room or the world. Nothing anywhere else is in the area.
    pub space: Option<Space>,
}

/// An area that a fighter stays in.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// The package that wants it.
    pub package: Option<Link<Package>>,
    /// The one with the highest rank counts.
    pub rank: u32,
    /// Whether it counts at all. Who gave up everything that they held has an area for which this is no longer so.
    pub is_enabled: bool,
    /// Whether it counts for now.
    pub is_active: bool,
    /// Runs until the next update.
    timer: Timer,
    /// Where it is.
    pub bounds: Bounds,
    /// How it changes.
    pub kind: Kind,
}

/// How an area changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Not at all.
    Fixed,
    /// It goes with a reference.
    Around(Follow),
    /// It is large enough for a fighter and their target.
    Standard(Standard),
    /// It is a position that the fighter has to hold.
    Hold(Hold),
}

/// An area that goes with a reference, such as the one around a friend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow {
    /// What it goes with. Nothing if that is gone, or if the area is only around a position.
    pub reference: Option<ReferenceKey>,
    /// Runs until the next look at where the reference is.
    timer: Timer,
}

/// What has to be known for areas.
pub trait Grounds {
    /// Where a reference is, if it is still there.
    fn place(&self, reference: ReferenceKey) -> Option<Place>;
    /// What matters for a [`Standard`] area.
    fn standard_facts(&self, fighter: &Fighter) -> StandardFacts;
    /// What matters for a [`Hold`] area.
    fn hold_facts(&self, fighter: &Fighter) -> HoldFacts;
}

/// What came of an update of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaNews {
    /// It is somewhere else now, or has another size. If it is the one that counts, the fighter has to be
    /// [told](Fighter::tell).
    Moved,
    /// The fighter gave something up. The others of the group have to be [told](super::group::Squad::tell). What was held
    /// [until the fight began](HoldArea::UntilEngaged) also belongs into the
    /// [areas that are lost](super::board::keys::LOST_AREAS) of the group, if it has a reference.
    GivenUp {
        /// The reference in the middle of the area.
        area: Option<ReferenceKey>,
        /// What it was held for.
        purpose: HoldArea,
    },
}

impl AreaNews {
    /// What to tell about the area of a fighter.
    pub fn event(self, fighter: ActorKey) -> Event {
        match self {
            Self::Moved => Event::AreaChanged(fighter),
            Self::GivenUp { area, purpose } => Event::HoldAreaInvalidated { actor: fighter, area, purpose },
        }
    }
}

impl Bounds {
    /// A ball around a place.
    pub fn around(place: Place, radius: f32) -> Self {
        let ball = Sphere { center: place.position, radius };
        Self { shape: Some(Solid::Ball(ball).into()), space: place.space }
    }

    /// Whether a position is in it, or not farther away from it than `margin`. Nobody asks what it is in.
    pub fn contains_position(&self, position: Vec3, margin: f32) -> bool {
        let solid = if margin > 0.0 {
            Solid::Ball(Sphere { center: position, radius: margin })
        } else {
            Solid::Point(position)
        };
        self.shape.is_some_and(|shape| shape.overlaps(&solid.into()))
    }

    /// Whether a place is in it, or not farther away from it than `margin`.
    pub fn contains(&self, place: &Place, margin: f32) -> bool {
        place.space == self.space && self.contains_position(place.position, margin)
    }

    /// How far a position is away from it.
    pub fn distance(&self, position: Vec3) -> f32 {
        self.shape.map_or(f32::MAX, |shape| shape.distance(&Solid::Point(position).into()))
    }

    /// Where a straight way has to stop that would lead out of it. Nothing if the end is in it. A way that never comes
    /// into the area stops where it begins.
    pub fn cut_way(&self, start: Vec3, end: Vec3) -> Option<Vec3> {
        if self.contains_position(end, 0.0) {
            return None;
        }
        let way = Segment::between(start, end);
        let part = self.shape.and_then(|shape| match shape.solid {
            Solid::Ball(ball) => way.through_ball(&ball),
            Solid::AlignedBox(solid) => way.through_aligned_box(&solid),
            Solid::Box(solid) => way.through_box(&solid),
            Solid::HalfSpace(solid) => way.through_half_space(&solid),
            Solid::Point(_) | Solid::Capsule(_) | Solid::Cone(_) => None,
        });
        Some(part.map_or(start, |part| start + way.vector() * part.to))
    }

    /// Where it is.
    pub fn place(&self) -> Place {
        Place { position: self.shape.map_or(Vec3::ZERO, |shape| shape.solid.location()), space: self.space }
    }

    /// What limits the search for a way of somebody with a radius. Nothing does if they begin outside. It takes the place
    /// of whatever has the same number in the [search](super::shapes::Group).
    pub fn search_limit(&self, start: Vec3, radius: f32) -> Option<Member> {
        let shape = self.shape.filter(|_| self.contains_position(start, radius))?;
        // All areas have the same number: the lower half of the checksum of this name.
        let Class(number) = Class::named("Combat Area Shape");
        Some(Member { id: number as u16, shape, is_forbidden: false })
    }
}

impl Follow {
    const INTERVAL: f32 = 0.25;

    /// Goes with a reference from now on, or with nothing.
    pub fn new(reference: Option<ReferenceKey>) -> Self {
        Self { reference, timer: Timer::STOPPED }
    }

    /// Moves the area to where the reference is, if it is time for that. Says whether the reference is still there.
    fn update(
        &mut self,
        bounds: &mut Bounds,
        fighter: ActorKey,
        grounds: &impl Grounds,
        news: &mut Vec<AreaNews>,
        clock: Clock,
    ) -> bool {
        if !self.timer.is_over(clock) {
            return true;
        }
        self.timer = Timer::start(Self::INTERVAL, clock);
        let Some(reference) = self.reference else { return true };
        let Some(place) = grounds.place(reference) else {
            self.reference = None;
            return false;
        };
        // An area around the fighter stays where it was when they got it.
        if reference == fighter.into() {
            return true;
        }
        if let Some(shape) = bounds.shape.as_mut().filter(|shape| shape.solid.location() != place.position) {
            shape.solid.move_to(place.position);
            bounds.space = place.space;
            news.push(AreaNews::Moved);
        }
        true
    }
}

impl Area {
    /// The rank of most areas.
    const LOW: u32 = 1;
    /// The rank of a position that somebody holds.
    const HIGH: u32 = 3;
    /// The rank of an area that a command of the player made. Nobody gives it up.
    const COMMAND: u32 = 5;

    fn new(bounds: Bounds, kind: Kind) -> Self {
        Self { package: None, rank: Self::LOW, is_enabled: true, is_active: true, timer: Timer::STOPPED, bounds, kind }
    }

    /// One that never changes.
    pub fn fixed(bounds: Bounds) -> Self {
        Self::new(bounds, Kind::Fixed)
    }

    /// One that goes with a reference.
    pub fn following(reference: ReferenceKey, bounds: Bounds, clock: Clock) -> Self {
        let timer = Timer::start(Follow::INTERVAL, clock);
        Self { timer, ..Self::new(bounds, Kind::Around(Follow::new(Some(reference)))) }
    }

    /// One for a fighter at a place who fights as they like.
    pub fn standard(place: Place, settings: &StandardSettings) -> Self {
        Self::new(Bounds::around(place, settings.least_radius), Kind::Standard(Standard::default()))
    }

    /// What it has to hear of: who holds a position hears that others [gave up one](Self::hear_given_up), that somebody
    /// [died](Self::hear_death), and that their group [became one with another](Self::hear_merge).
    fn events(&self) -> &'static [EventKind] {
        match self.kind {
            Kind::Hold(_) => &[EventKind::HoldAreaInvalidated, EventKind::Killed, EventKind::GroupMerged],
            Kind::Fixed | Kind::Around(_) | Kind::Standard(_) => &[],
        }
    }

    /// The number by which the one that counts is chosen, unless it does not count now.
    pub fn current_rank(&self) -> Option<u32> {
        (self.is_enabled && self.is_active).then_some(self.rank)
    }

    /// Brings it up to date, if it is time for that.
    ///
    /// `target` is what the group knows of the target.
    #[must_use]
    pub fn update(
        &mut self,
        fighter: &Fighter,
        target: Option<&Target>,
        grounds: &impl Grounds,
        settings: &AreaSettings,
        clock: Clock,
    ) -> Vec<AreaNews> {
        let mut news = Vec::new();
        if !self.timer.is_over(clock) || !self.is_enabled {
            return news;
        }
        match &mut self.kind {
            Kind::Fixed => {}
            Kind::Around(follow) => {
                self.is_enabled = follow.update(&mut self.bounds, fighter.actor, grounds, &mut news, clock);
            }
            Kind::Standard(standard) => {
                let facts = grounds.standard_facts(fighter);
                let was_active = std::mem::replace(&mut self.is_active, facts.is_near && !fighter.is_fleeing());
                if self.is_active
                    && standard.update(&mut self.bounds, &facts, target, was_active, &settings.standard, clock)
                {
                    news.push(AreaNews::Moved);
                }
                self.timer = Timer::start(settings.standard.interval, clock);
            }
            Kind::Hold(_) => self.update_hold(fighter, target, grounds, settings, &mut news, clock),
        }
        news
    }
}

/// The areas of all fighters.
#[derive(Clone, Debug, Default)]
pub struct Areas {
    all: SlotMap<AreaKey, Area>,
}

impl Areas {
    /// Adds one. It is not one of a fighter's yet.
    pub fn insert(&mut self, area: Area) -> AreaKey {
        self.all.insert(area)
    }

    /// Adds one for a fighter. It counts after the next [choice](Self::choose).
    pub fn add(&mut self, fighter: &mut Fighter, area: Area) -> AreaKey {
        let key = self.insert(area);
        fighter.areas.add(key);
        self.listen(key, fighter);
        key
    }

    fn listen(&self, area: AreaKey, fighter: &mut Fighter) {
        for &event in self.get(area).map_or(&[][..], Area::events) {
            fighter.listeners.listen(event, Listener::Area(area));
        }
    }

    /// Lets the areas of a fighter who comes out of a save hear of what happens again.
    pub fn finish_load(&self, fighter: &mut Fighter) {
        for area in fighter.areas.all().to_vec() {
            self.listen(area, fighter);
        }
    }

    /// Takes one away, as when the fight is over.
    pub fn remove(&mut self, area: AreaKey) -> Option<Area> {
        self.all.remove(area)
    }

    /// One of them.
    pub fn get(&self, area: AreaKey) -> Option<&Area> {
        self.all.get(area)
    }

    /// One of them, to change it.
    pub fn get_mut(&mut self, area: AreaKey) -> Option<&mut Area> {
        self.all.get_mut(area)
    }

    /// The one that counts for a fighter.
    pub fn of(&self, fighter: &Fighter) -> Option<&Area> {
        self.get(fighter.areas.best()?)
    }

    /// Whether a fighter may be at a place, or so near to it.
    pub fn allows(&self, fighter: &Fighter, place: &Place, margin: f32) -> bool {
        self.of(fighter).is_none_or(|area| area.bounds.contains(place, margin))
    }

    /// Whether a fighter may be at a position in the room or the world of their area.
    pub fn allows_position(&self, fighter: &Fighter, position: Vec3, margin: f32) -> bool {
        self.of(fighter).is_none_or(|area| area.bounds.contains_position(position, margin))
    }

    /// Whether a fighter may take a way with these corners.
    pub fn allows_way(&self, fighter: &Fighter, corners: impl IntoIterator<Item = Place>) -> bool {
        corners.into_iter().all(|corner| self.allows(fighter, &corner, 0.0))
    }

    /// Whether a fighter can come so near to their target, who is at a place.
    pub fn can_reach_target(&self, fighter: &Fighter, place: &Place, distance: f32) -> bool {
        let known = fighter.target().map_or(0.0, |target| fighter.state.reach.distance(target));
        known <= distance && self.allows(fighter, place, distance)
    }

    /// Lets a fighter hold a position for a package: where they stay, where they would rather be, and where they stay
    /// until the fight begins. It counts after the next update.
    ///
    /// `lost` are the [areas that the group gave up](super::board::keys::LOST_AREAS).
    pub fn hold(
        &mut self,
        fighter: &mut Fighter,
        package: Option<Link<Package>>,
        areas: [Option<HeldArea>; 3],
        lost: &[ReferenceKey],
        player: ReferenceKey,
        clock: Clock,
    ) -> Option<AreaKey> {
        let area = Area { package, ..Area::hold(areas, lost, player, clock)? };
        Some(self.add(fighter, area))
    }

    /// Lets a fighter no longer hold a position for a package. Says whether that one counted. Then another area does now,
    /// or none, which the fighter has to be [told](Event::AreaChanged).
    pub fn stop_holding(&mut self, fighter: &mut Fighter, package: Option<Link<Package>>) -> bool {
        let is_meant = |area: &Area| area.package == package && matches!(area.kind, Kind::Hold(_));
        let Some(key) = fighter.areas.all().iter().copied().find(|&key| self.get(key).is_some_and(is_meant)) else {
            return false;
        };
        for &event in self.remove(key).as_ref().map_or(&[][..], Area::events) {
            fighter.listeners.leave(event, Listener::Area(key));
        }
        let was_best = fighter.areas.remove(key);
        if was_best {
            self.choose(fighter);
        }
        was_best
    }

    /// Lets the area with the highest rank count. Says whether it is another one than before.
    pub fn choose(&self, fighter: &mut Fighter) -> bool {
        fighter.areas.choose(|key| self.get(key)?.current_rank())
    }

    /// Makes it time to update all areas of a fighter, as after a new command.
    pub fn renew(&mut self, fighter: &Fighter) {
        for &key in fighter.areas.all() {
            if let Some(area) = self.all.get_mut(key) {
                area.timer = Timer::STOPPED;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, Areas, Bounds};
    use crate::combat::state::Place;
    use glam::Vec3;

    fn ball() -> Bounds {
        Bounds::around(Place { position: Vec3::new(10.0, 0.0, 0.0), space: None }, 5.0)
    }

    #[test]
    fn ways_end_where_an_area_does() {
        let (inside, outside) = (Vec3::new(10.0, 0.0, 0.0), Vec3::new(30.0, 0.0, 0.0));
        assert_eq!(ball().cut_way(outside, inside), None);
        assert_eq!(ball().cut_way(inside, outside), Some(Vec3::new(15.0, 0.0, 0.0)));
        // A way beside the area does not even begin.
        let beside = Vec3::new(0.0, 50.0, 0.0);
        assert_eq!(ball().cut_way(beside, beside + Vec3::X * 40.0), Some(beside));
    }

    #[test]
    fn who_is_near_an_area_can_count_as_in_it() {
        let beside = Vec3::new(18.0, 0.0, 0.0);
        assert_eq!([0.0, 2.0, 4.0].map(|margin| ball().contains_position(beside, margin)), [false, false, true]);
        assert!(!Bounds { shape: None, space: None }.contains_position(Vec3::ZERO, 9.0));
    }

    #[test]
    fn searches_are_only_limited_from_inside() {
        assert!(ball().search_limit(Vec3::new(10.0, 1.0, 0.0), 1.0).is_some());
        assert!(ball().search_limit(Vec3::ZERO, 1.0).is_none());
    }

    #[test]
    fn who_gave_an_area_up_has_none() {
        let mut area = Area::fixed(ball());
        assert_eq!(area.current_rank(), Some(1));
        area.is_active = false;
        assert_eq!(area.current_rank(), None);
        let mut areas = Areas::default();
        let key = areas.insert(area.clone());
        assert_eq!(areas.remove(key), Some(area));
        assert!(areas.get(key).is_none());
    }
}
